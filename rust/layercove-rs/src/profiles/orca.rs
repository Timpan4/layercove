use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use cloud::{endpoint, gate, send};
use sync::Item;
const AUTH: &str = "orca_cloud:auth";
const BASE: &str = "https://auth.orcaslicer.com";
const API: &str = "https://api.orcaslicer.com";
// Supabase's public client identifier, shared with the desktop integration.
const PUBLIC_CLIENT: &str = "sb_publishable_lvVe_whOi80SU9BPSxM1kA_tbt9AbR_";
const KEYS: [&str; 8] = [
    "orca_cloud_token",
    "orca_cloud_refresh_token",
    "orca_cloud_expires_at",
    "orca_cloud_email",
    "orca_cloud_user_id",
    "orca_cloud_pending_verifier",
    "orca_cloud_pending_state",
    "orca_cloud_pending_at",
];

pub(super) fn routes(r: &mut Router) {
    r.post("/orca-cloud/auth/start", start);
    r.post("/orca-cloud/auth/password", password);
    r.post("/orca-cloud/auth/finish", finish);
    r.get("/orca-cloud/status", status);
    r.post("/orca-cloud/logout", logout);
    r.get("/orca-cloud/profiles", profiles);
    r.get("/orca-cloud/profiles/{profile_id}", show);
}
fn date(v: &Value) -> Option<DateTime<Utc>> {
    let s = v.as_str()?;
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.to_utc())
        .or_else(|_| s.parse::<chrono::NaiveDateTime>().map(|dt| dt.and_utc()))
        .ok()
}
async fn status(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    gate(&a, AUTH, false)?;
    let v = cloud::load(&app, &a, &KEYS).await?;
    Ok(Json(json!({
        "connected": !string(&v["orca_cloud_token"]).is_empty(),
        "email": v["orca_cloud_email"],
        "user_id": v["orca_cloud_user_id"]
    })))
}
async fn logout(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    gate(&a, AUTH, true)?;
    let changes = Value::Object(KEYS.iter().map(|k| (k.to_string(), Value::Null)).collect());
    cloud::save(&app, &a, changes).await?;
    Ok(Json(json!({"success":true})))
}
async fn start(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    body: Option<Json<Value>>,
) -> Reply {
    gate(&a, AUTH, true)?;
    let provider = body
        .as_ref()
        .and_then(|b| b.get("provider"))
        .map(string)
        .unwrap_or("google");
    if !matches!(provider, "google" | "apple" | "github") {
        return Err(ApiError::invalid("Unknown OAuth provider"));
    }
    let verifier = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 16]>());
    let url = url::Url::parse_with_params(
        &format!("{BASE}/auth/v1/authorize"),
        &[
            ("provider", provider),
            (
                "redirect_to",
                &format!("http://localhost:41172/callback?state={state}"),
            ),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ],
    )
    .map_err(|_| ApiError::internal("Invalid OAuth URL"))?;
    cloud::save(
        &app,
        &a,
        json!({
            "orca_cloud_pending_verifier": verifier,
            "orca_cloud_pending_state": state,
            "orca_cloud_pending_at": now()
        }),
    )
    .await?;
    Ok(Json(json!({"auth_url":url.as_str()})))
}
async fn grant(app: &App, url: &str, kind: &str, input: &Value, old: &Value) -> ApiResult<Value> {
    let resp = send(
        app.http
            .post(url)
            .query(&[("grant_type", kind)])
            .header("apikey", PUBLIC_CLIENT)
            .json(input),
    )
    .await?;
    if matches!(resp.status().as_u16(), 400 | 401 | 403 | 422) {
        return Err(ApiError::new(
            if kind == "refresh_token" { 401 } else { 400 },
            "Orca Cloud rejected the sign-in",
        ));
    }
    if !resp.status().is_success() {
        return Err(ApiError::new(502, "Orca Cloud token exchange failed"));
    }
    let data = response_json(resp).await?;
    let token = data["access_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::new(502, "Orca Cloud returned no token"))?;
    let expires = data["expires_in"]
        .as_i64()
        .filter(|n| *n > 0)
        .and_then(Duration::try_seconds)
        .and_then(|d| Utc::now().checked_add_signed(d))
        .map(|d| d.to_rfc3339());
    Ok(json!({
        "orca_cloud_token": token,
        "orca_cloud_refresh_token": data["refresh_token"].as_str().filter(|s|!s.is_empty()).or_else(||old["orca_cloud_refresh_token"].as_str()),
        "orca_cloud_expires_at": expires
    }))
}
async fn login(app: &App, a: &Actor, kind: &str, input: Value) -> Reply {
    let token_url = endpoint(app, BASE, "/auth/v1/token").await?;
    let mut creds = grant(app, &token_url, kind, &input, &Value::Null).await?;
    let url = endpoint(app, BASE, "/auth/v1/user").await?;
    let mut user = Value::Null;
    if let Ok(resp) = send(
        app.http
            .get(url)
            .header("apikey", PUBLIC_CLIENT)
            .bearer_auth(string(&creds["orca_cloud_token"])),
    )
    .await
        && resp.status().is_success()
    {
        user = response_json(resp).await.unwrap_or_default();
    }
    merge(
        &mut creds,
        json!({
            "orca_cloud_email": user["email"].as_str(),
            "orca_cloud_user_id": scalar(&user["id"]),
            "orca_cloud_pending_at": null,
            "orca_cloud_pending_state": null,
            "orca_cloud_pending_verifier": null
        }),
    );
    let mut tx = app.db.begin().await?;
    if kind == "pkce"
        && cloud::read(&mut tx, app, a, &["orca_cloud_pending_verifier"]).await?["orca_cloud_pending_verifier"]
            != input["code_verifier"]
    {
        return Err(ApiError::conflict(
            "This sign-in attempt is no longer current",
        ));
    }
    cloud::write(&mut tx, app, a, creds.clone()).await?;
    tx.commit().await?;
    if run_sync(app, a, &creds).await.is_err() {
        tracing::warn!("Initial Orca catalog sync failed after connection");
    }
    Ok(Json(
        json!({"connected":true,"email":creds["orca_cloud_email"],"user_id":creds["orca_cloud_user_id"]}),
    ))
}
async fn password(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    gate(&a, AUTH, true)?;
    required(&body, "email")?;
    required(&body, "password")?;
    login(&app, &a, "password", fields(&body, &["email", "password"])).await
}
async fn finish(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    gate(&a, AUTH, true)?;
    let mut tx = app.db.begin().await?;
    let data = cloud::read(&mut tx, &app, &a, &KEYS).await?;
    let verifier = string(&data["orca_cloud_pending_verifier"]);
    if verifier.is_empty() || string(&data["orca_cloud_pending_state"]).is_empty() {
        return Err(ApiError::bad("No pending Orca Cloud sign-in"));
    }
    if date(&data["orca_cloud_pending_at"]).is_none_or(|d| Utc::now() - d > Duration::minutes(10)) {
        return Err(ApiError::bad("Orca Cloud sign-in expired"));
    }
    let url = url::Url::parse(required(&body, "callback_url")?)
        .map_err(|_| ApiError::bad("Invalid callback URL"))?;
    let invalid = || ApiError::bad("Invalid Orca callback");
    if url.scheme() != "http"
        || url.host_str() != Some("localhost")
        || url.port() != Some(41172)
        || url.path() != "/callback"
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    let mut state = None;
    let mut code = None;
    for (key, value) in url.query_pairs().chain(url::form_urlencoded::parse(
        url.fragment().unwrap_or_default().as_bytes(),
    )) {
        match key.as_ref() {
            "state" if state.is_none() => state = Some(value),
            "code" if code.is_none() => code = Some(value),
            "state" | "code" | "error" => return Err(invalid()),
            _ => (),
        }
    }
    if state.as_deref() != data["orca_cloud_pending_state"].as_str() {
        return Err(invalid());
    }
    let code = code.filter(|s| !s.trim().is_empty()).ok_or_else(invalid)?;
    // Claim the attempt before sending its one-use code. The verifier still
    // identifies this attempt when the response races with logout or a new login.
    cloud::write(&mut tx, &app, &a, json!({"orca_cloud_pending_state":null})).await?;
    tx.commit().await?;
    login(
        &app,
        &a,
        "pkce",
        json!({"auth_code":code,"code_verifier":verifier}),
    )
    .await
}

fn changed_session(creds: &Value, live: Value) -> ApiResult<Option<Value>> {
    if live["orca_cloud_refresh_token"] == creds["orca_cloud_refresh_token"]
        && live["orca_cloud_token"] == creds["orca_cloud_token"]
    {
        return Ok(None);
    }
    if !string(&live["orca_cloud_token"]).is_empty()
        && live["orca_cloud_user_id"] == creds["orca_cloud_user_id"]
    {
        return Ok(Some(live));
    }
    Err(ApiError::unauthorized("Orca Cloud session changed"))
}
async fn session(app: &App, a: &Actor, picker: bool) -> ApiResult<Value> {
    gate(a, AUTH, false)?;
    let mut creds = cloud::load(app, a, &KEYS).await?;
    if string(&creds["orca_cloud_token"]).is_empty() {
        return Err(ApiError::new(
            if picker { 400 } else { 401 },
            "Orca Cloud is not connected",
        ));
    }
    if date(&creds["orca_cloud_expires_at"]).is_some_and(|d| d > Utc::now() + Duration::minutes(5))
    {
        return Ok(creds);
    }
    let url = endpoint(app, BASE, "/auth/v1/token").await?;
    let mut tx = app.db.orca_refresh(a.user_id).await?;
    let current = cloud::read(&mut tx, app, a, &KEYS).await?;
    if let Some(session) = changed_session(&creds, current)? {
        return Ok(session);
    }
    let refresh = string(&creds["orca_cloud_refresh_token"]);
    if refresh.is_empty() {
        return Err(ApiError::unauthorized("Orca Cloud session expired"));
    }
    let result = grant(
        app,
        &url,
        "refresh_token",
        &json!({"refresh_token":refresh}),
        &creds,
    )
    .await;
    tx.lock_refresh_write().await?;
    let live = cloud::read(&mut tx, app, a, &KEYS).await?;
    if let Some(session) = changed_session(&creds, live)? {
        return Ok(session);
    }
    match result {
        Ok(rotated) => {
            cloud::write(&mut tx, app, a, rotated.clone()).await?;
            tx.commit().await?;
            merge(&mut creds, rotated);
            Ok(creds)
        }
        Err(err) => {
            if err.status == StatusCode::UNAUTHORIZED {
                cloud::write(
                    &mut tx,
                    app,
                    a,
                    json!({
                        "orca_cloud_token": null,
                        "orca_cloud_refresh_token": null,
                        "orca_cloud_expires_at": null
                    }),
                )
                .await?;
                tx.commit().await?;
            }
            Err(err)
        }
    }
}

struct Pull {
    rows: Vec<Value>,
    deletes: HashSet<String>,
    cursor: Option<String>,
    full: bool,
}
async fn pull(app: &App, creds: &Value, cursor: Option<&str>) -> ApiResult<Pull> {
    let url = endpoint(app, API, "/api/v1/sync/pull").await?;
    let get = || {
        app.http
            .get(&url)
            .header("apikey", PUBLIC_CLIENT)
            .bearer_auth(string(&creds["orca_cloud_token"]))
    };
    let mut full = cursor.is_none();
    let mut resp = send(if let Some(key) = cursor {
        get().query(&[("cursor", key)])
    } else {
        get()
    })
    .await?;
    if resp.status() == StatusCode::GONE && !full {
        resp = send(get()).await?;
        full = true
    }
    if resp.status() == StatusCode::UNAUTHORIZED {
        return Err(ApiError::unauthorized("Orca Cloud session expired"));
    }
    if !resp.status().is_success() {
        return Err(ApiError::new(502, "Orca Cloud profile list failed"));
    }
    let mut data = response_json(resp).await?;
    let err = || ApiError::new(502, "Invalid Orca profile list");
    let rows = if data.is_array() {
        full = true;
        data.take()
    } else if data["upserts"].is_array() {
        data["upserts"].take()
    } else if data["profiles"].is_array() {
        full = true;
        data["profiles"].take()
    } else {
        full = true;
        data["data"].take()
    };
    let Value::Array(rows) = rows else {
        return Err(err());
    };
    if rows.iter().any(|r| !r.is_object()) || data.get("deletes").is_some_and(|v| !v.is_array()) {
        return Err(err());
    }
    let deletes = list(&data["deletes"]).iter().filter_map(scalar).collect();
    let cursor =
        scalar(&data["next_cursor"]).or_else(|| if full { None } else { cursor.map(String::from) });
    Ok(Pull {
        rows,
        deletes,
        cursor,
        full,
    })
}
pub(super) async fn preset_rows(app: &App, a: &Actor) -> ApiResult<Vec<Value>> {
    let creds = session(app, a, true).await?;
    Ok(pull(app, &creds, None).await?.rows)
}
pub(super) async fn detail(app: &App, a: &Actor, key: &str) -> ApiResult<Value> {
    let creds = session(app, a, false).await?;
    let row = pull(app, &creds, None)
        .await?
        .rows
        .into_iter()
        .find(|r| scalar(&r["id"]).as_deref() == Some(key))
        .ok_or_else(|| ApiError::not_found("Orca profile not found"))?;
    validate_content(&row["content"])?;
    Ok(row)
}
async fn profiles(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    let creds = session(&app, &a, false).await?;
    let mut out = slots();
    for r in pull(&app, &creds, None).await?.rows {
        let data = &r["content"];
        if let Some(kind) = profile_kind(string(&data["type"]))
            && let Some(key) = scalar(&r["id"])
            && let Some(group) = out[kind].as_array_mut()
        {
            group.push(json!({
                "setting_id": key,
                "name": r["name"].as_str().unwrap_or(&key),
                "type": kind,
                "version": scalar(&data["version"]),
                "user_id": scalar(&data["user_id"]).or_else(||scalar(&data["from"])),
                "updated_time": scalar(&r["updated_time"]),
                "is_custom": true
            }));
        }
    }
    Ok(Json(out))
}
async fn show(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    let r = detail(&app, &a, &key).await?;
    let data = &r["content"];
    let kind = string(&data["type"]);
    Ok(Json(json!({
        "setting_id": key,
        "name": r["name"].as_str().unwrap_or(&key),
        "type": profile_kind(kind).unwrap_or(kind),
        "version": scalar(&data["version"]),
        "base_id": scalar(&data["inherits"]).or_else(||scalar(&data["base_id"])),
        "update_time": scalar(&r["updated_time"]),
        "setting": data
    })))
}
type Identity = (String, String);
fn identity(item: &Item) -> Identity {
    (item.kind.clone(), item.key.clone())
}
fn alias(item: &Item) -> Identity {
    (item.kind.clone(), item.name.clone())
}
fn parent(item: &Item) -> Option<Identity> {
    let name = string(&item.content["inherits"]).trim();
    (!name.is_empty()).then(|| (item.kind.clone(), name.into()))
}
fn source_item(key: String, name: String, data: Value, version: Value) -> ApiResult<Item> {
    let kind = profile_kind(string(&data["type"]))
        .ok_or_else(|| ApiError::invalid("Unknown Orca profile type"))?;
    let mut item = Item::new(key, name, kind, data, version)?;
    item.meta["inherits"] = json!(item.content["inherits"].as_str());
    Ok(item)
}
fn adapt(row: &Value) -> ApiResult<Item> {
    let key = scalar(&row["id"]).ok_or_else(|| ApiError::invalid("Missing Orca profile id"))?;
    let name = row["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&key)
        .to_owned();
    source_item(
        key,
        name,
        row["content"].clone(),
        json!(scalar(&row["revision_id"]).or_else(|| scalar(&row["updated_time"]))),
    )
}

async fn existing(app: &App, account: &Value) -> ApiResult<Option<Vec<Item>>> {
    let mut tx = app.db.begin().await?;
    let mut items = Vec::new();
    for p in tx
        .find(
            PROFILE,
            json!({"account_id":account["id"],"tombstoned_at":null}),
        )
        .await?
    {
        let Some(src) = tx.one(SOURCE, json!({"profile_id":p["id"]})).await? else {
            return Ok(None);
        };
        let r = tx.get(REV, positive(&src["revision_id"])?).await?;
        if r["profile_id"] != p["id"] {
            return Err(ApiError::invalid("Catalog source revision mismatch"));
        }
        items.push(Item {
            key: string(&p["remote_profile_id"]).into(),
            kind: string(&p["profile_type"]).into(),
            name: string(&p["display_name"]).into(),
            content: r["content"].clone(),
            meta: metadata(&r).clone(),
            version: r["remote_revision_id"].clone(),
        });
    }
    tx.commit().await?;
    Ok(Some(items))
}

// A delta changes descendants of a renamed, deleted or updated profile. Unrelated
// entries retain their source revision, even if an administrator rolled one back.
fn delta(
    old: Vec<Item>,
    updates: Vec<Item>,
    deletes: &HashSet<String>,
) -> ApiResult<(Vec<Item>, HashSet<Identity>)> {
    let mut items = updates;
    let mut changed: Vec<_> = items.iter().flat_map(|i| [identity(i), alias(i)]).collect();
    let mut retained = HashSet::new();
    let mut children: HashMap<Identity, Vec<(Identity, Identity)>> = HashMap::new();
    let keys: HashSet<_> = items.iter().map(identity).collect();
    for item in old {
        let key = identity(&item);
        if keys.contains(&key) || deletes.contains(&item.key) {
            changed.extend([key, alias(&item)]);
            continue;
        }
        if item.meta["source_content"].is_object() {
            let raw = source_item(
                item.key.clone(),
                item.name.clone(),
                item.meta["source_content"].clone(),
                item.version.clone(),
            )?;
            if let Some(name) = parent(&raw) {
                children
                    .entry(name)
                    .or_default()
                    .push((key.clone(), alias(&raw)))
            }
        }
        retained.insert(key);
        items.push(item);
    }
    while let Some(name) = changed.pop() {
        for (child, alias) in children.remove(&name).unwrap_or_default() {
            if retained.remove(&child) {
                changed.extend([child, alias])
            }
        }
    }
    for item in &mut items {
        if !retained.contains(&identity(item)) && item.meta["source_content"].is_object() {
            *item = source_item(
                item.key.clone(),
                item.name.clone(),
                item.meta["source_content"].clone(),
                item.version.clone(),
            )?;
        }
    }
    Ok((items, retained))
}

async fn external(
    app: &App,
    needed: &HashSet<Identity>,
) -> ApiResult<HashMap<Identity, Vec<Item>>> {
    let mut bundled: HashMap<Identity, Vec<Item>> = HashMap::new();
    if needed.is_empty() {
        return Ok(bundled);
    }
    let data = presets::bundled(app, true).await?;
    let mut rejected = HashSet::new();
    if let Some(acc) = app
        .db
        .one(
            ACCOUNT,
            json!({"source":"standard","remote_account_id":"bundled"}),
        )
        .await?
    {
        let profiles = by_id(
            app.db
                .find(PROFILE, json!({"account_id":acc["id"]}))
                .await?,
        )?;
        for r in app.db.find(REV, json!({"review_state":"rejected"})).await? {
            if let Some(p) = profiles.get(&positive(&r["profile_id"])?) {
                rejected.insert((string(&p["profile_type"]).to_owned(), digest(&r["content"])));
            }
        }
    }
    for kind in KINDS {
        for row in list(&data[kind]) {
            let key = (kind.to_owned(), string(&row["name"]).to_owned());
            if !needed.contains(&key) {
                continue;
            }
            let item = presets::standard(kind, row)?;
            if rejected.contains(&(kind.into(), digest(&item.content))) {
                return Err(ApiError::invalid("Bundled parent was rejected"));
            }
            if !string(&item.content["inherits"]).is_empty() {
                return Err(ApiError::invalid("Unresolved bundled parent"));
            }
            bundled.entry(key).or_default().push(item);
        }
    }
    Ok(bundled)
}

fn inherit(child: &mut Item, base: &Item, bundled: bool, remaining: &mut usize) -> ApiResult<()> {
    let raw = child.content.take();
    let mut merged = base.content.clone();
    merge(&mut merged, raw.clone());
    remove(&mut merged, "inherits");
    if child.kind == "printer" {
        for pair in [
            ["printable_area", "bed_shape"],
            ["printable_height", "max_print_height"],
        ] {
            if pair.iter().any(|k| raw.get(*k).is_some()) {
                for k in pair {
                    if raw.get(k).is_none() {
                        remove(&mut merged, k)
                    }
                }
            }
        }
    }
    child.meta["compatible_printers"] = string_list(&merged["compatible_printers"]);
    child.meta["source_inherits"] = json!(base.key);
    child.meta["source_content"] = raw;
    if bundled {
        child.meta["bundled_parent"] =
            json!({"name":base.name,"content_hash":digest(&base.content)})
    } else if !base.meta["bundled_parent"].is_null() {
        child.meta["bundled_parent"] = base.meta["bundled_parent"].clone()
    }
    child.content = merged;
    let bytes = child.content.to_string().len();
    *remaining = remaining
        .checked_sub(bytes)
        .ok_or_else(|| ApiError::invalid("Resolved Orca catalog too large"))?;
    if bytes > 8 * 1024 * 1024 {
        return Err(ApiError::invalid("Resolved profile too large"));
    }
    Ok(())
}

// Resolve parents before children without recursive calls on remote input.
async fn resolve(app: &App, items: &mut [Item], retained: HashSet<Identity>) -> ApiResult<()> {
    let mut by_key = HashMap::new();
    let mut by_name: HashMap<Identity, Vec<usize>> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        if by_key.insert(identity(item), i).is_some() {
            return Err(ApiError::invalid("Repeated Orca profile id"));
        }
        by_name.entry(alias(item)).or_default().push(i);
    }
    let mut needed = HashSet::new();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut ready = Vec::new();
    let mut missing = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if retained.contains(&identity(item)) {
            ready.push(i);
            continue;
        }
        let Some(key) = parent(item) else {
            ready.push(i);
            continue;
        };
        if let Some(&j) = by_key.get(&key) {
            children.entry(j).or_default().push(i)
        } else if let Some(indices) = by_name.get(&key) {
            if indices.len() != 1 {
                return Err(ApiError::invalid("Ambiguous Orca inheritance parent"));
            }
            children.entry(indices[0]).or_default().push(i);
        } else {
            needed.insert(key.clone());
            missing.push((i, key))
        }
    }
    let bundled = external(app, &needed).await?;
    // Charge each expansion immediately. A wide family can otherwise exhaust
    // memory before any of the newly resolved children leave the queue.
    let mut remaining = 64 * 1024 * 1024usize;
    for (i, key) in missing {
        let base = string(&items[i].content["base_id"]).trim();
        let mut candidates = bundled
            .get(&key)
            .into_iter()
            .flatten()
            .filter(|p| base.is_empty() || p.content["setting_id"] == base);
        let p = candidates
            .next()
            .ok_or_else(|| ApiError::invalid("Missing Orca inheritance parent"))?;
        if candidates.next().is_some() {
            return Err(ApiError::invalid("Ambiguous Orca inheritance parent"));
        }
        inherit(&mut items[i], p, true, &mut remaining)?;
        ready.push(i);
    }
    let mut done = 0;
    while let Some(i) = ready.pop() {
        done += 1;
        for j in children.remove(&i).unwrap_or_default() {
            let [child, base] = items
                .get_disjoint_mut([j, i])
                .map_err(|_| ApiError::invalid("Profile inheritance cycle"))?;
            inherit(child, base, false, &mut remaining)?;
            ready.push(j);
        }
    }
    if done != items.len() {
        return Err(ApiError::invalid("Profile inheritance cycle"));
    }
    Ok(())
}
async fn run_sync(app: &App, a: &Actor, creds: &Value) -> ApiResult<Value> {
    let remote = scalar(&creds["orca_cloud_user_id"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            a.user_id
                .map(|i| format!("layercove-user:{i}"))
                .unwrap_or_else(|| "layercove-installation".into())
        });
    let current = sync::before(app, "orca_cloud", &remote, a.user_id).await?;
    let result = async {
        let old = if let Some(acc) = &current
            && acc["sync_cursor"].is_string()
        {
            existing(app, acc).await?
        } else {
            None
        };
        let cursor = if old.is_some() {
            current.as_ref().and_then(|r| r["sync_cursor"].as_str())
        } else {
            None
        };
        let pull = pull(app, creds, cursor).await?;
        let updates = pull.rows.iter().map(adapt).collect::<ApiResult<Vec<_>>>()?;
        let (mut items, retained) = if pull.full {
            (updates, HashSet::new())
        } else {
            delta(old.unwrap_or_default(), updates, &pull.deletes)?
        };
        resolve(app, &mut items, retained).await?;
        let snapshot = sync::Snapshot {
            source: "orca_cloud",
            remote: &remote,
            name: creds["orca_cloud_email"].as_str().unwrap_or(&remote),
            owner: a.user_id,
            cursor: pull.cursor,
            items,
            partial: false,
        };
        sync::commit(app, a, snapshot, current.as_ref()).await
    }
    .await;
    if result.is_err() {
        sync::failed(app, current.as_ref()).await?
    }
    result
}
pub(super) async fn sync_catalog(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
) -> Reply {
    gate(&a, AUTH, true)?;
    let creds = session(&app, &a, false).await?;
    Ok(Json(run_sync(&app, &a, &creds).await?))
}
