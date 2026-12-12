//! Git hosting APIs. Credentials belong only in the Authorization header of
//! the validated origin. No provider response bodies enter logs or errors.
use super::collect::Files;
use crate::{ApiError, ApiResult};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{
    Method,
    header::{AUTHORIZATION, HeaderValue},
};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{collections::HashMap, time::Duration};
use url::Url;

type Remote<T> = Result<T, String>;
type Tree = HashMap<String, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Github,
    Gitlab,
    Gitea,
    Forgejo,
}

pub(super) struct Target {
    kind: Kind,
    api: Url,
    repo: String,
    name: String,
}

pub(super) fn valid_branch(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with('-')
        && !s.ends_with('.')
        && !s.contains("..")
        && !s.contains("@{")
        && s != "@"
        && s.split('/').all(|segment| {
            !segment.is_empty() && !segment.starts_with('.') && !segment.ends_with(".lock")
        })
        && s.chars()
            .all(|c| !c.is_control() && !" ~^:?*[\\".contains(c) && c != '%' && c != '#')
}

impl Target {
    pub fn parse(raw: &str, provider: &str, allow_http: bool) -> ApiResult<Self> {
        let kind = match provider {
            "github" => Kind::Github,
            "gitlab" => Kind::Gitlab,
            "gitea" => Kind::Gitea,
            "forgejo" => Kind::Forgejo,
            _ => return Err(ApiError::invalid("Unknown Git provider")),
        };
        let invalid = || ApiError::invalid("Invalid Git repository URL");
        let raw = raw.trim().trim_end_matches('/');
        if raw.len() > 500 {
            return Err(invalid());
        }
        let (scheme, host, path) = if let Some(ssh) = raw.strip_prefix("git@") {
            let (host, path) = ssh.split_once(':').ok_or_else(invalid)?;
            ("https", host, path)
        } else {
            let (scheme, rest) = raw.split_once("://").ok_or_else(invalid)?;
            let (host, path) = rest.split_once('/').ok_or_else(invalid)?;
            (scheme, host, path)
        };
        let path = path.strip_suffix(".git").unwrap_or(path);
        let valid = |segment: &str| {
            !matches!(segment, "" | "." | "..")
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        };
        let parts = path.split('/').count();
        let host_name = host.split_once(':').map_or(host, |(name, _)| name);
        if !matches!(scheme, "http" | "https")
            || !valid(host_name)
            || host
                .split_once(':')
                .is_some_and(|(_, port)| port.parse::<u16>().is_err() || port == "0")
            || parts < 2
            || (parts != 2 && kind != Kind::Gitlab)
            || !path.split('/').all(valid)
        {
            return Err(invalid());
        }
        if scheme == "http" && !allow_http {
            return Err(ApiError::invalid(
                "This URL uses HTTP instead of HTTPS. Enable 'Allow insecure HTTP' if your instance does not use TLS.",
            ));
        }
        let (api, repo) = match kind {
            Kind::Github if host.eq_ignore_ascii_case("github.com") => (
                "https://api.github.com".to_owned(),
                format!("/repos/{path}"),
            ),
            Kind::Github => (
                format!("{scheme}://{host}/api/v3"),
                format!("/repos/{path}"),
            ),
            Kind::Gitlab => (
                format!("{scheme}://{host}/api/v4"),
                format!("/projects/{}", path.replace('/', "%2F")),
            ),
            Kind::Gitea | Kind::Forgejo => (
                format!("{scheme}://{host}/api/v1"),
                format!("/repos/{path}"),
            ),
        };
        let api = Url::parse(&api).map_err(|_| invalid())?;
        Ok(Self {
            kind,
            api,
            repo,
            name: path.to_owned(),
        })
    }

    pub fn same_origin(&self, other: &Self) -> bool {
        self.api.origin() == other.api.origin()
    }

    pub async fn connect(&self, token: &str) -> Remote<Repository<'_>> {
        let prefix = if self.kind == Kind::Gitlab {
            "Bearer"
        } else {
            "token"
        };
        if token.trim().is_empty() {
            return Err("No access token configured".into());
        }
        let mut auth = HeaderValue::from_str(&format!("{prefix} {token}"))
            .map_err(|_| "Invalid access token")?;
        auth.set_sensitive(true);
        let http = crate::network::client(&self.api)
            .await
            .map_err(|_| "Cannot connect to Git provider")?;
        Ok(Repository {
            target: self,
            http,
            auth,
        })
    }
}

pub(super) struct Repository<'a> {
    target: &'a Target,
    http: crate::network::Client,
    auth: HeaderValue,
}

pub(super) struct Probe {
    pub response: Value,
    default_branch: String,
}

impl Probe {
    pub fn require_private(&self) -> Remote<()> {
        if self.response["success"] != true {
            return Err(self.response["message"]
                .as_str()
                .unwrap_or("Connection test failed")
                .to_owned());
        }
        match self.response["is_private"].as_bool() {
            Some(true) => Ok(()),
            Some(false) => Err(
                "The target repository is not private. Make it private before backing up.".into(),
            ),
            None => Err("Could not confirm the target repository is private.".into()),
        }
    }
}

pub(super) struct Commit {
    pub sha: Option<String>,
    pub changed: usize,
}

fn sha(value: &Value) -> Remote<&str> {
    value
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| "Malformed commit, tree or blob SHA in provider response".into())
}

pub(super) async fn bounded_json(mut resp: reqwest::Response) -> Remote<Value> {
    // GitHub truncates recursive tree listings at 7 MB. Also bound chunked
    // responses from self-hosted services before parsing any untrusted JSON.
    const MAX: usize = 16 * 1024 * 1024;
    let mut body = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|_| "Failed to read provider response")?
    {
        if chunk.len() > MAX - body.len() {
            return Err("Provider response exceeded size limit".into());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| "Malformed provider response".into())
}

impl Repository<'_> {
    async fn request(
        &self,
        method: Method,
        suffix: &str,
        body: Option<Value>,
    ) -> Remote<reqwest::Response> {
        let api = self.target.api.as_str().trim_end_matches('/');
        let url = if suffix == "/user" {
            format!("{api}/user")
        } else {
            format!("{api}{}{suffix}", self.target.repo)
        };
        let mut req = self
            .http
            .request(method, url)
            .map_err(|_| "Invalid Git provider endpoint")?
            .header(AUTHORIZATION, self.auth.clone())
            .header("Accept", "application/json")
            .header("User-Agent", "Layercove-Backup")
            .timeout(Duration::from_secs(60));
        if let Some(data) = body {
            req = req.json(&data)
        }
        req.send()
            .await
            .map_err(|_| "Git provider connection failed".into())
    }

    async fn get(&self, path: &str) -> Remote<Value> {
        let result = self.request(Method::GET, path, None).await?;
        if result.status() != 200 {
            return Err(format!(
                "Git provider read failed (HTTP {})",
                result.status().as_u16()
            ));
        }
        bounded_json(result).await
    }

    async fn write(&self, method: Method, path: &str, data: Value) -> Remote<Value> {
        let response = self.request(method, path, Some(data)).await?;
        match response.status().as_u16() {
            200 | 201 => bounded_json(response).await,
            403 => Err("Git provider denied write access (HTTP 403)".into()),
            404 if path == "/contents" => Err(
                "Contents API unavailable (HTTP 404). Check the Gitea or Forgejo version.".into(),
            ),
            404 if path == "/git/blobs" => Err(
                "Git blob creation failed (HTTP 404). Check repository visibility and token scope."
                    .into(),
            ),
            409 => {
                Err("Conflict committing files (HTTP 409). The branch may have advanced.".into())
            }
            code => Err(format!("Git provider write failed (HTTP {code})")),
        }
    }

    pub async fn probe(&self) -> Remote<Probe> {
        let kind = self.target.kind;
        if kind == Kind::Forgejo {
            match self
                .request(Method::GET, "/user", None)
                .await?
                .status()
                .as_u16()
            {
                200 => {}
                401 => return Err("Invalid access token".into()),
                403 => return Err("Token requires read:user scope to validate identity".into()),
                code => return Err(format!("Forgejo user lookup failed (HTTP {code})")),
            }
        }
        let resp = self.request(Method::GET, "", None).await?;
        match resp.status().as_u16() {
            200 => {}
            401 => return Err("Invalid access token".into()),
            404 if kind == Kind::Forgejo => {
                return Err(
                    "Repository not found. On Forgejo v15+, check token repository scope.".into(),
                );
            }
            404 => return Err("Repository not found. Check URL and token permissions.".into()),
            code => return Err(format!("Repository lookup failed (HTTP {code})")),
        }
        let data = bounded_json(resp).await?;
        let source = &data["permissions"];
        let mut permissions = json!({});
        let (writable, private, reason) = if kind == Kind::Gitlab {
            let mut max = 0;
            for scope in ["project_access", "group_access"] {
                if let Some(level) = source[scope]["access_level"].as_i64() {
                    max = max.max(level);
                    permissions[scope] = json!({"access_level":level});
                }
            }
            (
                max >= 30,
                data["visibility"].as_str().map(|s| s == "private"),
                "Token requires Developer access or higher to push",
            )
        } else {
            for key in ["admin", "push", "pull", "maintain", "triage"] {
                if let Some(value) = source[key].as_bool() {
                    permissions[key] = json!(value)
                }
            }
            let private = match data.get("visibility") {
                Some(v) if v != "private" => Some(false),
                _ => data["private"].as_bool(),
            };
            (
                source["push"] == true,
                private,
                "Token does not have push permission to this repository",
            )
        };
        let response = json!({"success":writable,"message":if writable{"Connection successful"}else{reason},
            "repo_name":self.target.name,"permissions":permissions,"is_private":private});
        let default_branch = data["default_branch"].as_str().unwrap_or("main").to_owned();
        Ok(Probe {
            response,
            default_branch,
        })
    }

    async fn head(&self, branch: &str) -> Remote<Option<String>> {
        if !valid_branch(branch) {
            return Err("Invalid Git branch".into());
        }
        let gitlab = self.target.kind == Kind::Gitlab;
        let path = if gitlab {
            format!("/repository/branches/{}", branch.replace('/', "%2F"))
        } else {
            format!("/git/refs/heads/{branch}")
        };
        let response = self.request(Method::GET, &path, None).await?;
        match response.status().as_u16() {
            404 => return Ok(None),
            200 => {}
            code => return Err(format!("Failed to get branch ref (HTTP {code})")),
        }
        let data = bounded_json(response).await?;
        let id = if gitlab {
            &data["commit"]["id"]
        } else {
            // Gitea and Forgejo may return a list of matching refs.
            let entry = if let Some(refs) = data.as_array() {
                let name = format!("refs/heads/{branch}");
                refs.iter()
                    .find(|r| r["ref"] == name)
                    .or_else(|| {
                        refs.first()
                            .filter(|r| refs.len() == 1 && r.get("ref").is_none())
                    })
                    .ok_or("Malformed branch ref response")?
            } else {
                &data
            };
            &entry["object"]["sha"]
        };
        Ok(Some(sha(id)?.to_owned()))
    }

    async fn branch(&self, branch: &str, default: &str) -> Remote<Option<String>> {
        if let Some(head) = self.head(branch).await? {
            return Ok(Some(head));
        }
        if branch == default {
            return Ok(None);
        }
        let Some(base) = self.head(default).await? else {
            return Ok(None);
        };
        let (path, body) = match self.target.kind {
            Kind::Github => (
                "/git/refs",
                json!({"ref":format!("refs/heads/{branch}"),"sha":base}),
            ),
            Kind::Gitlab => (
                "/repository/branches",
                json!({"branch":branch,"ref":default}),
            ),
            _ => (
                "/branches",
                json!({"new_branch_name":branch,"old_ref_name":default}),
            ),
        };
        self.write(Method::POST, path, body).await?;
        let head = self
            .head(branch)
            .await?
            .ok_or("Created branch is not visible yet. Retry later.")?;
        Ok(Some(head))
    }

    async fn tree(&self, head: &str) -> Remote<(Option<String>, Tree)> {
        let mut existing = HashMap::new();
        if self.target.kind == Kind::Gitlab {
            // Read a stable revision across pages, fail closed on partial results.
            for page in 1..=1000 {
                let data = self
                    .get(&format!(
                        "/repository/tree?recursive=true&ref={head}&per_page=100&page={page}"
                    ))
                    .await?;
                let entries = data.as_array().ok_or("Malformed repository tree")?;
                read_entries(&mut existing, entries, "id")?;
                if entries.len() < 100 {
                    return Ok((None, existing));
                }
            }
            return Err("Repository exceeds GitLab backup listing limit".into());
        }
        let commit = self.get(&format!("/git/commits/{head}")).await?;
        let tree = sha(commit
            .pointer("/tree/sha")
            .unwrap_or(&commit["commit"]["tree"]["sha"]))?;
        let data = self.get(&format!("/git/trees/{tree}?recursive=1")).await?;
        if data["truncated"] == true {
            return Err("Repository tree exceeds the API listing limit (truncated=true)".into());
        }
        read_entries(
            &mut existing,
            data["tree"].as_array().ok_or("Malformed repository tree")?,
            "sha",
        )?;
        Ok((Some(tree.to_owned()), existing))
    }

    pub async fn push(&self, branch: &str, probe: &Probe, files: Files) -> Remote<Commit> {
        probe.require_private()?;
        let head = self.branch(branch, &probe.default_branch).await?;
        let (tree, existing) = match &head {
            Some(head) => self.tree(head).await?,
            None => (None, Tree::new()),
        };
        let mut items = vec![];
        let kind = self.target.kind;
        for (path, value) in files {
            let bytes =
                serde_json::to_vec_pretty(&value).map_err(|_| "Cannot encode backup data")?;
            let old = existing.get(&path);
            if let Some(previous) = old {
                let digest = Sha1::new()
                    .chain_update(format!("blob {}\0", bytes.len()))
                    .chain_update(&bytes)
                    .finalize();
                if *previous == hex::encode(digest) {
                    continue;
                }
            }
            let content = STANDARD.encode(bytes);
            let item = match kind {
                Kind::Github => {
                    let blob = self
                        .write(
                            Method::POST,
                            "/git/blobs",
                            json!({"content":content,"encoding":"base64"}),
                        )
                        .await?;
                    json!({"path":path,"mode":"100644","type":"blob","sha":sha(&blob["sha"])?})
                }
                Kind::Gitlab => {
                    json!({"action":if old.is_some(){"update"}else{"create"},"file_path":path,"content":content,"encoding":"base64"})
                }
                _ => match old {
                    Some(old) => {
                        json!({"operation":"update","path":path,"content":content,"sha":old})
                    }
                    None => json!({"operation":"create","path":path,"content":content}),
                },
            };
            items.push(item);
        }
        let changed = items.len();
        if changed == 0 {
            return Ok(Commit { sha: None, changed });
        }
        let message = format!(
            "Bambuddy backup - {}",
            chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC")
        );
        let commit = match kind {
            Kind::Github => {
                let mut payload = json!({"tree":items});
                if let Some(tree) = tree {
                    payload["base_tree"] = json!(tree)
                }
                let created = self.write(Method::POST, "/git/trees", payload).await?;
                let body = json!({"tree":sha(&created["sha"])?,"message":message,"parents":head.iter().collect::<Vec<_>>()});
                let commit = self.write(Method::POST, "/git/commits", body).await?;
                let id = sha(&commit["sha"])?;
                if head.is_some() {
                    self.write(
                        Method::PATCH,
                        &format!("/git/refs/heads/{branch}"),
                        json!({"sha":id,"force":false}),
                    )
                    .await?;
                } else {
                    self.write(
                        Method::POST,
                        "/git/refs",
                        json!({"ref":format!("refs/heads/{branch}"),"sha":id}),
                    )
                    .await?;
                }
                Some(id.to_owned())
            }
            Kind::Gitlab => {
                let mut payload = json!({"branch":branch,"commit_message":message,"actions":items});
                if head.is_none() {
                    payload["start_branch"] = json!(branch)
                }
                let result = self
                    .write(Method::POST, "/repository/commits", payload)
                    .await?;
                Some(sha(&result["id"])?.to_owned())
            }
            Kind::Gitea | Kind::Forgejo => {
                let mut payload = json!({"branch":branch,"message":message,"files":items});
                if head.is_none() {
                    payload["new_branch"] = json!(branch)
                }
                let result = self.write(Method::POST, "/contents", payload).await?;
                result["commit"]
                    .get("sha")
                    .filter(|s| !s.is_null())
                    .map(sha)
                    .transpose()?
                    .map(String::from)
            }
        };
        Ok(Commit {
            sha: commit,
            changed,
        })
    }
}

fn read_entries(tree: &mut Tree, entries: &[Value], key: &str) -> Remote<()> {
    for item in entries.iter().filter(|row| row["type"] == "blob") {
        let path = item["path"]
            .as_str()
            .ok_or("Malformed repository tree entry")?;
        tree.insert(path.to_owned(), sha(&item[key])?.to_owned());
    }
    Ok(())
}
