//! LDAP reads and binds complete before any write transaction is acquired.
use super::*;
use ldap3::{
    Ldap, LdapConnAsync, LdapConnSettings, Scope, SearchEntry, SearchOptions, ldap_escape,
};
use std::{collections::HashMap, time::Duration as StdDuration};
use tokio_rustls::rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, pem::PemObject},
};

pub(super) fn routes(r: &mut Router) {
    r.get("/auth/ldap/status", status);
    r.post("/auth/ldap/test", test);
    r.get("/auth/ldap/search", search);
    r.post("/auth/ldap/provision", provision);
}

struct Directory {
    url: String,
    bind_dn: String,
    password: String,
    search_base: String,
    filter: String,
    start_tls: bool,
    ca: String,
    groups: HashMap<String, String>,
    default_group: String,
    provision: bool,
}

fn unavailable() -> ApiError {
    ApiError::unavailable("LDAP operation failed")
}

async fn config(app: &App, testing: bool) -> ApiResult<Directory> {
    if !testing && !enabled(app.db.setting("ldap_enabled").await?) {
        return Err(ApiError::bad("LDAP is not enabled"));
    }
    let mut url = app
        .db
        .setting("ldap_server_url")
        .await?
        .unwrap_or_default()
        .trim()
        .to_owned();
    if url.is_empty() {
        return Err(ApiError::bad("LDAP server URL is not configured"));
    }
    let security = app
        .db
        .setting("ldap_security")
        .await?
        .unwrap_or_else(|| "starttls".into());
    if !url.contains("://") {
        url = format!("ldap://{url}");
    }
    if security == "ldaps" {
        url = url.replacen("ldap://", "ldaps://", 1);
    }
    if !matches!(security.as_str(), "ldaps" | "starttls" | "none")
        || !(url.starts_with("ldaps://") || url.starts_with("ldap://"))
    {
        return Err(ApiError::bad("Invalid LDAP configuration"));
    }
    let start_tls = security == "starttls" && !url.starts_with("ldaps://");
    let mapping = app
        .db
        .setting("ldap_group_mapping")
        .await?
        .unwrap_or_default();
    let groups: HashMap<String, String> = if mapping.trim().is_empty() {
        HashMap::new()
    } else {
        serde_json::from_str(&mapping).map_err(|_| ApiError::bad("Invalid LDAP group mapping"))?
    };
    let password = app
        .db
        .setting("ldap_bind_password")
        .await?
        .unwrap_or_default();
    let password = if password.starts_with("fernet:") {
        app.decrypt(&password)?
    } else {
        password
    };
    Ok(Directory {
        url,
        start_tls,
        password,
        bind_dn: app.db.setting("ldap_bind_dn").await?.unwrap_or_default(),
        search_base: app
            .db
            .setting("ldap_search_base")
            .await?
            .unwrap_or_default(),
        filter: app
            .db
            .setting("ldap_user_filter")
            .await?
            .unwrap_or_else(|| "(sAMAccountName={username})".into()),
        ca: app
            .db
            .setting("ldap_ca_cert_path")
            .await?
            .unwrap_or_default(),
        groups: groups
            .into_iter()
            .map(|(key, value)| (key.to_lowercase(), value))
            .collect(),
        default_group: app
            .db
            .setting("ldap_default_group")
            .await?
            .unwrap_or_default(),
        provision: enabled(app.db.setting("ldap_auto_provision").await?),
    })
}

struct Entry {
    name: String,
    email: Option<String>,
    display: Option<String>,
    dn: String,
    groups: Vec<String>,
    gid: Option<String>,
}

impl Entry {
    fn parse(entry: SearchEntry, fallback: &str) -> Option<Self> {
        let attr = |name: &str| {
            entry
                .attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v)
        };
        let first = |name: &str| {
            attr(name)
                .and_then(|values| values.first())
                .filter(|v| !v.is_empty())
                .cloned()
        };
        let name = first("sAMAccountName")
            .or_else(|| first("uid"))
            .or_else(|| {
                if fallback.is_empty() {
                    first("cn")
                } else {
                    Some(fallback.into())
                }
            })?;
        if name.chars().count() > 100 || entry.dn.is_empty() {
            return None;
        }
        Some(Self {
            name,
            email: first("mail"),
            display: first("displayName"),
            groups: attr("memberOf").cloned().unwrap_or_default(),
            gid: first("gidNumber"),
            dn: entry.dn,
        })
    }
}

enum Operation<'a> {
    Test,
    Search(&'a str),
    Lookup(&'a str, Option<&'a str>),
}

impl Directory {
    async fn run(&self, op: Operation<'_>) -> ApiResult<Vec<Entry>> {
        let mut settings = LdapConnSettings::new()
            .set_conn_timeout(StdDuration::from_secs(10))
            .set_starttls(self.start_tls);
        if !self.ca.is_empty() {
            let pem = tokio::fs::read(&self.ca).await.map_err(|_| unavailable())?;
            let mut roots = RootCertStore::empty();
            for cert in CertificateDer::pem_slice_iter(&pem) {
                roots
                    .add(cert.map_err(|_| unavailable())?)
                    .map_err(|_| unavailable())?;
            }
            if roots.is_empty() {
                return Err(unavailable());
            }
            let provider = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider();
            let tls = ClientConfig::builder_with_provider(provider.into())
                .with_protocol_versions(tokio_rustls::rustls::DEFAULT_VERSIONS)
                .map_err(|_| unavailable())?
                .with_root_certificates(roots)
                .with_no_client_auth();
            settings = settings.set_config(tls.into());
        }
        let call = async {
            let (conn, mut ldap) = LdapConnAsync::with_settings(settings, &self.url)
                .await
                .map_err(|_| unavailable())?;
            tokio::select! {
                result=self.request(&mut ldap,op)=>result,
                _=conn.drive()=>Err(unavailable()),
            }
        };
        tokio::time::timeout(StdDuration::from_secs(15), call)
            .await
            .map_err(|_| unavailable())?
    }

    async fn request(&self, ldap: &mut Ldap, op: Operation<'_>) -> ApiResult<Vec<Entry>> {
        ldap.simple_bind(&self.bind_dn, &self.password)
            .await
            .and_then(|r| r.success())
            .map_err(|_| unavailable())?;
        let (filter, limit, fallback) = match op {
            Operation::Test => ("(objectClass=*)".to_owned(), 1, ""),
            Operation::Search(q) => {
                let q = ldap_escape(q);
                (
                    format!(
                        "(|(sAMAccountName=*{q}*)(uid=*{q}*)(mail=*{q}*)(displayName=*{q}*)(cn=*{q}*))"
                    ),
                    25,
                    "",
                )
            }
            Operation::Lookup(name, _) => {
                if !self.filter.contains("{username}") {
                    return Err(ApiError::bad("Invalid LDAP user filter"));
                }
                (
                    self.filter.replace("{username}", &ldap_escape(name)),
                    2,
                    name,
                )
            }
        };
        let attrs = [
            "sAMAccountName",
            "uid",
            "cn",
            "mail",
            "displayName",
            "memberOf",
            "gidNumber",
        ];
        let result = ldap
            .with_search_options(SearchOptions::new().sizelimit(limit))
            .search(&self.search_base, Scope::Subtree, &filter, attrs)
            .await
            .map_err(|_| unavailable())?;
        if result.1.rc != 0 && (result.1.rc != 4 || matches!(op, Operation::Lookup(..))) {
            return Err(unavailable());
        }
        if matches!(op, Operation::Test) {
            return Ok(vec![]);
        }
        if matches!(op, Operation::Lookup(..)) && result.0.len() > 1 {
            return Err(unavailable());
        }
        let mut entries: Vec<_> = result
            .0
            .into_iter()
            .filter_map(|raw| Entry::parse(SearchEntry::construct(raw), fallback))
            .collect();
        if let Operation::Lookup(_, password) = op
            && let Some(user) = entries.first_mut()
        {
            let member = ldap_escape(&user.name);
            let mut filters = vec![format!("(&(objectClass=posixGroup)(memberUid={member}))")];
            if let Some(gid) = &user.gid {
                filters.push(format!(
                    "(&(objectClass=posixGroup)(gidNumber={}))",
                    ldap_escape(gid.as_str())
                ))
            }
            for filter in filters {
                let (groups, _) = ldap
                    .search(&self.search_base, Scope::Subtree, &filter, ["cn"])
                    .await
                    .and_then(|r| r.success())
                    .map_err(|_| unavailable())?;
                user.groups
                    .extend(groups.into_iter().map(|g| SearchEntry::construct(g).dn));
            }
            if let Some(password) = password {
                if password.is_empty() {
                    return Ok(vec![]);
                }
                let result = ldap
                    .simple_bind(&user.dn, password)
                    .await
                    .map_err(|_| unavailable())?;
                if result.rc == 49 {
                    // LDAP invalidCredentials
                    return Ok(vec![]);
                }
                if result.rc != 0 {
                    return Err(unavailable());
                }
            }
        }
        Ok(entries)
    }

    async fn sync(&self, app: &App, entry: Entry, manual: bool) -> ApiResult<Option<Value>> {
        let mut tx = app.db.begin().await?;
        let name = entry.name.to_lowercase();
        let users = tx.list("users").await?;
        let existing = users.iter().find(|u| {
            u["username"]
                .as_str()
                .is_some_and(|s| s.to_lowercase() == name)
        });
        let user = if let Some(row) = existing {
            if manual {
                return Err(ApiError::conflict(if row["auth_source"] == "ldap" {
                    "LDAP user is already provisioned"
                } else {
                    "A local user with this username already exists"
                }));
            }
            if row["auth_source"] != "ldap" || row["is_active"] != true {
                return Ok(None);
            }
            row.clone()
        } else {
            if !manual && !self.provision {
                return Ok(None);
            }
            accounts::unique(&mut tx, None, Some(&entry.name), entry.email.as_deref()).await?;
            tx.insert("users",json!({"username":entry.name,"email":entry.email,"password_hash":null,"role":"user","auth_source":"ldap","is_active":true})).await?
        };
        let uid = id(&user)?;
        let mut names: HashSet<_> = entry
            .groups
            .iter()
            .filter_map(|dn| self.groups.get(&dn.to_lowercase()))
            .collect();
        if names.is_empty() && !self.default_group.is_empty() {
            names.insert(&self.default_group);
        }
        let mut new = BTreeSet::new();
        let mut previous = BTreeSet::new();
        for group in tx.list("groups").await? {
            let name = required(&group, "name")?;
            if names.iter().any(|n| n.as_str() == name) {
                new.insert(id(&group)?);
            }
            if self.default_group == name || self.groups.values().any(|v| v == name) {
                previous.insert(id(&group)?);
            }
        }
        if !user["ldap_applied_group_ids"].is_null() {
            previous = serde_json::from_value(user["ldap_applied_group_ids"].clone())?;
        }
        for gid in previous.difference(&new) {
            tx.delete_where("user_groups", json!({"group_id":gid,"user_id":uid}))
                .await?;
        }
        for gid in &new {
            let link = json!({"group_id":gid,"user_id":uid});
            if tx.one("user_groups", link.clone()).await?.is_none() {
                tx.insert("user_groups", link).await?;
            }
        }
        let mut change = json!({"ldap_applied_group_ids":new});
        if let Some(mail) = entry.email {
            let address = mail.to_lowercase();
            if !users.iter().any(|other| {
                other["id"] != user["id"]
                    && other["email"]
                        .as_str()
                        .is_some_and(|email| email.to_lowercase() == address)
            }) {
                change["email"] = json!(mail);
            }
        }
        let user = tx.update("users", uid, change).await?;
        tx.commit().await?;
        Ok(Some(user))
    }
}

pub(super) async fn login(app: &App, username: &str, password: &str) -> ApiResult<Option<Value>> {
    if !enabled(app.db.setting("ldap_enabled").await?) {
        return Ok(None);
    }
    let Ok(cfg) = config(app, false).await else {
        tracing::warn!("LDAP configuration failed during login");
        return Ok(None);
    };
    let Ok(mut rows) = cfg.run(Operation::Lookup(username, Some(password))).await else {
        tracing::warn!("LDAP operation failed during login");
        return Ok(None);
    };
    let Some(entry) = rows.pop() else {
        return Ok(None);
    };
    cfg.sync(app, entry, false).await
}

async fn status(Extension(app): Extension<App>) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({"ldap_enabled":enabled(app.db.setting("ldap_enabled").await?),"ldap_configured":app.db.setting("ldap_server_url").await?.is_some_and(|s|!s.is_empty())}),
    ))
}

async fn test(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:update")?;
    let Ok(cfg) = config(&app, true).await else {
        return Ok(Json(
            json!({"success":false,"message":"LDAP server URL is not configured"}),
        ));
    };
    let success = cfg.run(Operation::Test).await.is_ok();
    Ok(Json(
        json!({"success":success,"message":if success{"LDAP connection successful"}else{"LDAP connection failed"}}),
    ))
}

#[derive(Deserialize)]
struct Search {
    q: String,
}

async fn search(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<Search>,
) -> ApiResult<Json<Vec<Value>>> {
    actor.require("users:create")?;
    let q = query.q.trim();
    if q.chars().count() < 2 {
        return Err(ApiError::bad("Query must be at least 2 characters"));
    }
    let rows = config(&app, false).await?.run(Operation::Search(q)).await?;
    let names: HashSet<_> = app
        .db
        .list("users")
        .await?
        .iter()
        .filter_map(|u| u["username"].as_str().map(str::to_lowercase))
        .collect();
    Ok(Json(rows.into_iter().map(|e|json!({"username":e.name,"email":e.email,"display_name":e.display,"dn":e.dn,"already_provisioned":names.contains(&e.name.to_lowercase())})).collect()))
}

async fn provision(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.admin()?;
    actor.require("users:create")?;
    let username = input["username"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= 150)
        .ok_or_else(|| ApiError::bad("Username is required"))?;
    let cfg = config(&app, false).await?;
    let row = cfg
        .run(Operation::Lookup(username, None))
        .await?
        .pop()
        .ok_or_else(|| ApiError::not_found("User not found in LDAP directory"))?;
    let user = cfg.sync(&app, row, true).await?.ok_or_else(unavailable)?;
    Ok((StatusCode::CREATED, Json(user_response(&app, &user).await?)))
}
