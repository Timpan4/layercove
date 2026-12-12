//! Backup API round-trips with isolated storage and a loopback-only fake repository.
use axum::{
    Json, Router,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use layercove_rs::{backups, testing::Server};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::Notify, time::timeout};

const TOKEN: &str = "test-token-not-for-output";
async fn send(request: reqwest::RequestBuilder, expected: u16) -> Value {
    let resp = request.send().await.unwrap();
    let status = resp.status().as_u16();
    let body = resp.text().await.unwrap();
    assert!(!body.contains(TOKEN));
    assert_eq!(status, expected, "{body}");
    serde_json::from_str(&body).unwrap()
}
fn local(s: &Server, suffix: &str) -> String {
    s.url(&format!("/api/v1/local-backup/{suffix}"))
}
fn git(s: &Server, suffix: &str) -> String {
    s.url(&format!("/api/v1/github-backup/{suffix}"))
}

#[tokio::test]
async fn local_snapshot_restore_retention_and_shared_status() {
    let s = Server::start().await;
    let other = Server::with_app(s.app.clone()).await;
    let status = send(s.client.get(local(&s, "status")), 200).await;
    assert_eq!(status["retention"], 5);
    assert_eq!(status["enabled"], false);
    assert_eq!(status["next_run"], Value::Null);
    let dir = s.app.data_dir.join("backups");
    assert_eq!(status["default_path"], dir.to_str().unwrap());
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("layercove-backup-old.zip");
    fs::write(&old, b"old").unwrap();
    fs::write(dir.join("unrelated.zip"), b"keep").unwrap();
    let source = s.app.data_dir.join("archive");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("test.3mf"), b"original").unwrap();
    s.app
        .db
        .set_setting("local_backup_retention", "1")
        .await
        .unwrap();
    s.app.db.set_setting("currency", "SEK").await.unwrap();
    let result = send(s.client.post(local(&s, "run")), 200).await;
    assert_eq!(result["success"], true, "{result}");
    let file = result["filename"].as_str().unwrap();
    assert!(!old.exists());
    assert_eq!(fs::read(dir.join("unrelated.zip")).unwrap(), b"keep");
    assert_eq!(
        fs::metadata(dir.join(file)).unwrap().permissions().mode() & 0o077,
        0
    );
    let status = send(other.client.get(local(&other, "status")), 200).await;
    assert_eq!(status["last_status"], "success");
    assert_eq!(status["last_message"], file);
    assert_eq!(status["is_running"], false);
    let list = send(s.client.get(local(&s, "backups")), 200).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["filename"], file);
    let route = format!("backups/{file}");
    let download = s
        .client
        .get(local(&s, &format!("{route}/download")))
        .send()
        .await
        .unwrap();
    assert_eq!(download.headers()["content-type"], "application/zip");
    let bytes = download.bytes().await.unwrap();
    assert_eq!(list[0]["size"], bytes.len());
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert!(zip.by_name("layercove.db").unwrap().size() > 0);
    s.app.db.set_setting("currency", "EUR").await.unwrap();
    fs::write(source.join("test.3mf"), b"changed").unwrap();
    let restored = send(s.client.post(local(&s, &format!("{route}/restore"))), 200).await;
    assert_eq!(restored["success"], true, "{restored}");
    assert_eq!(
        s.app.db.setting("currency").await.unwrap().as_deref(),
        Some("SEK")
    );
    assert_eq!(fs::read(source.join("test.3mf")).unwrap(), b"original");
    assert_eq!(
        send(s.client.delete(local(&s, &route)), 200).await["success"],
        true
    );
    assert_eq!(
        send(s.client.get(local(&s, "backups")), 200).await,
        json!([])
    );
}

#[tokio::test]
async fn only_regular_backup_files_are_accessible() {
    let s = Server::start().await;
    let dir = s.app.data_dir.join("custom-backups");
    fs::create_dir(&dir).unwrap();
    s.app
        .db
        .set_setting("local_backup_path", dir.to_str().unwrap())
        .await
        .unwrap();
    let outside = s.app.data_dir.join("fixture");
    fs::write(&outside, b"keep").unwrap();
    symlink(&outside, dir.join("layercove-backup-link.zip")).unwrap();
    fs::hard_link(&outside, dir.join("layercove-backup-hard.zip")).unwrap();
    fs::write(dir.join("other.zip"), b"keep").unwrap();
    for file in [
        "layercove-backup-link.zip",
        "layercove-backup-hard.zip",
        "other.zip",
        "layercove-backup-..%2Ffixture.zip",
        "layercove-backup-missing.zip",
    ] {
        let prefix = format!("backups/{file}");
        assert_eq!(
            send(s.client.get(local(&s, &format!("{prefix}/download"))), 404).await["success"],
            false
        );
        assert_eq!(
            send(s.client.post(local(&s, &format!("{prefix}/restore"))), 404).await["success"],
            false
        );
        assert_eq!(
            send(s.client.delete(local(&s, &prefix)), 200).await["success"],
            false
        );
    }
    assert_eq!(
        send(s.client.get(local(&s, "backups")), 200).await,
        json!([])
    );
    assert_eq!(fs::read(&outside).unwrap(), b"keep");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
}

#[derive(Default)]
struct Repo {
    visibility: Mutex<Value>,
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    committed: Mutex<Option<Value>>,
    truncated: std::sync::atomic::AtomicBool,
    entered: Notify,
    release: Notify,
    block: std::sync::atomic::AtomicBool,
}

async fn fake(State(repo): State<Arc<Repo>>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let gitlab = path.starts_with("/api/v4/");
    let prefix = if gitlab { "Bearer" } else { "token" };
    if req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        != Some(&format!("{prefix} {TOKEN}"))
    {
        return (StatusCode::UNAUTHORIZED, TOKEN).into_response();
    }
    let method = req.method().clone();
    if path == "/api/v1/user" {
        return Json(json!({"login":"fixture"})).into_response();
    }
    let Some(suffix) = path
        .strip_prefix("/api/v1/repos/owner/repo")
        .or_else(|| path.strip_prefix("/api/v3/repos/owner/repo"))
        .or_else(|| path.strip_prefix("/api/v4/projects/owner%2Fgroup%2Frepo"))
    else {
        return (StatusCode::NOT_FOUND, TOKEN).into_response();
    };
    let value = match (method.as_str(), suffix) {
        ("GET", "") if gitlab => {
            json!({"visibility":if *repo.visibility.lock().unwrap()==true{"private"}else{"internal"},"permissions":{"group_access":{"access_level":30}}})
        }
        ("GET", "/repository/branches/main") => json!({"commit":{"id":"a".repeat(40)}}),
        ("GET", "/repository/tree") => json!([]),
        ("POST", "/repository/commits") => {
            let data = axum::body::to_bytes(req.into_body(), 1024 * 1024)
                .await
                .unwrap();
            *repo.committed.lock().unwrap() = Some(serde_json::from_slice(&data).unwrap());
            json!({"id":"d".repeat(40)})
        }
        ("GET", "") => {
            if repo.block.swap(false, std::sync::atomic::Ordering::SeqCst) {
                repo.entered.notify_one();
                repo.release.notified().await;
            }
            json!({"private":*repo.visibility.lock().unwrap(),"permissions":{"push":true,"secret":TOKEN},"full_name":"owner/repo","default_branch":"main"})
        }
        ("GET", "/git/refs/heads/main") => json!([{"object":{"sha":"a".repeat(40)}}]),
        ("GET", path) if path == format!("/git/commits/{}", "a".repeat(40)) => {
            json!({"commit":{"tree":{"sha":"b".repeat(40)}}})
        }
        ("GET", path) if path == format!("/git/trees/{}", "b".repeat(40)) => {
            let files = repo.files.lock().unwrap();
            let tree: Vec<_> = files
                .iter()
                .map(|(path, data)| {
                    let sha = Sha1::new()
                        .chain_update(format!("blob {}\0", data.len()))
                        .chain_update(data)
                        .finalize();
                    json!({"type":"blob","path":path,"sha":hex::encode(sha)})
                })
                .collect();
            json!({"tree":tree,"truncated":repo.truncated.load(std::sync::atomic::Ordering::SeqCst)})
        }
        ("POST", "/git/blobs") => json!({"sha":"1".repeat(40)}),
        ("POST", "/git/trees") => json!({"sha":"2".repeat(40)}),
        ("POST", "/git/commits") => json!({"sha":"3".repeat(40)}),
        ("PATCH", "/git/refs/heads/main") => {
            let data = axum::body::to_bytes(req.into_body(), 1024 * 1024)
                .await
                .unwrap();
            *repo.committed.lock().unwrap() = Some(serde_json::from_slice(&data).unwrap());
            json!({"ref":"refs/heads/main"})
        }
        ("POST", "/contents") => {
            let body = axum::body::to_bytes(req.into_body(), 1024 * 1024)
                .await
                .unwrap();
            let value: Value = serde_json::from_slice(&body).unwrap();
            let mut files = repo.files.lock().unwrap();
            for entry in value["files"].as_array().unwrap() {
                let path = entry["path"].as_str().unwrap();
                if files.contains_key(path)
                    != (entry["operation"] == "update" && entry["sha"].is_string())
                {
                    return (StatusCode::CONFLICT, TOKEN).into_response();
                }
                files.insert(
                    path.to_owned(),
                    STANDARD.decode(entry["content"].as_str().unwrap()).unwrap(),
                );
            }
            json!({"commit":{"sha":"c".repeat(40)}})
        }
        _ => return (StatusCode::NOT_FOUND, TOKEN).into_response(),
    };
    Json(value).into_response()
}

struct Fixture {
    repo: Arc<Repo>,
    url: String,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Fixture {
    async fn start() -> Self {
        let repo = Arc::new(Repo::default());
        *repo.visibility.lock().unwrap() = json!(true);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/owner/repo", listener.local_addr().unwrap());
        let router = Router::new().fallback(fake).with_state(repo.clone());
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { repo, url, task }
    }
    fn config(&self) -> Value {
        json!({"provider":"gitea","allow_insecure_http":true,"repository_url":self.url,"access_token":TOKEN,"backup_settings":true,"backup_spools":true,"schedule_enabled":true,"backup_kprofiles":false,"backup_cloud_profiles":false})
    }
}
#[tokio::test]
async fn git_validation_and_private_target_enforcement() {
    let s = Server::start().await;
    let config = git(&s, "config");
    assert_eq!(send(s.client.get(&config), 200).await, Value::Null);
    assert_eq!(
        send(s.client.get(git(&s, "status")), 200).await["configured"],
        false
    );
    let missing = send(
        s.client.post(git(&s, "test")).json(&json!({"token":TOKEN})),
        422,
    )
    .await;
    assert_eq!(missing["detail"][0]["loc"], json!(["body", "repo_url"]));
    send(s.client.post(git(&s, "test?token=redacted")), 422).await;
    send(s.client.post(git(&s, "run")), 404).await;
    let fixture = Fixture::start().await;
    let mut body = fixture.config();
    body["allow_insecure_http"] = json!(false);
    send(s.client.post(&config).json(&body), 422).await;
    for visibility in [json!(false), json!("true"), Value::Null] {
        *fixture.repo.visibility.lock().unwrap() = visibility;
        let error = send(s.client.post(&config).json(&fixture.config()), 400).await;
        assert!(error["detail"].as_str().unwrap().contains("private"));
        assert!(send(s.client.get(&config), 200).await.is_null());
    }
    *fixture.repo.visibility.lock().unwrap() = json!(true);
    let probe = send(
        s.client
            .post(git(&s, "test"))
            .json(&json!({"repo_url":fixture.url,"token":TOKEN,"provider":"gitea"})),
        200,
    )
    .await;
    assert_eq!(probe["is_private"], true);
    let saved = send(s.client.post(&config).json(&fixture.config()), 200).await;
    assert_eq!(saved["branch"], "main");
    assert_eq!(saved["has_token"], true);
    assert!(saved.get("access_token").is_none());
    assert!(saved["next_scheduled_run"].is_string());
    let raw = s.app.db.list("github_backup_config").await.unwrap();
    assert!(
        raw[0]["access_token"]
            .as_str()
            .unwrap()
            .starts_with("fernet:")
    );
    assert_eq!(
        send(s.client.post(git(&s, "test-stored")), 200).await["success"],
        true
    );
    send(
        s.client
            .patch(&config)
            .json(&json!({"allow_insecure_http":false})),
        422,
    )
    .await;
    let other = Fixture::start().await;
    send(
        s.client
            .patch(&config)
            .json(&json!({"repository_url":other.url})),
        400,
    )
    .await;
    *fixture.repo.visibility.lock().unwrap() = json!(false);
    let changed = send(
        s.client.patch(&config).json(
            &json!({"schedule_enabled":false,"backup_archives":true,"last_backup_status":"forged"}),
        ),
        200,
    )
    .await;
    assert_eq!(changed["backup_archives"], true);
    assert!(changed["last_backup_status"].is_null());
    assert!(changed["next_scheduled_run"].is_null());
    let failed = send(s.client.post(git(&s, "run")), 200).await;
    assert_eq!(failed["success"], false);
    assert!(fixture.repo.files.lock().unwrap().is_empty());
    assert_eq!(
        send(s.client.get(git(&s, "logs")), 200).await[0]["status"],
        "failed"
    );
    send(s.client.patch(&config).json(&json!({"enabled":false})), 200).await;
    send(s.client.post(git(&s, "run")), 400).await;
    send(s.client.delete(&config), 200).await;
    assert!(
        s.app
            .db
            .list("github_backup_logs")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn git_commit_deduplication_replica_exclusion_and_history() {
    let s = Server::start().await;
    let second = Server::with_app(s.app.clone()).await;
    let fixture = Fixture::start().await;
    send(
        s.client.post(git(&s, "config")).json(&fixture.config()),
        200,
    )
    .await;
    s.app.db.set_setting("currency", "SEK").await.unwrap();
    s.app.db.set_setting("mqtt_password", TOKEN).await.unwrap();
    s.app
        .db
        .insert("spool", json!({"material":"PETG","brand":"Fixture"}))
        .await
        .unwrap();
    fixture
        .repo
        .block
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let req = s.client.post(git(&s, "run"));
    let first = tokio::spawn(send(req, 200));
    timeout(Duration::from_secs(5), fixture.repo.entered.notified())
        .await
        .unwrap();
    let status = send(second.client.get(git(&second, "status")), 200).await;
    assert_eq!(status["is_running"], true);
    let concurrent = send(second.client.post(git(&second, "run")), 200).await;
    assert_eq!(concurrent["success"], false);
    assert!(concurrent["log_id"].is_null());
    fixture.repo.release.notify_one();
    let result = first.await.unwrap();
    assert_eq!(result["success"], true, "{result}");
    assert_eq!(result["files_changed"], 3);
    assert_eq!(result["commit_sha"], "c".repeat(40));
    {
        let files = fixture.repo.files.lock().unwrap();
        assert_eq!(files.len(), 3);
        let file = |path: &str| serde_json::from_slice::<Value>(&files[path]).unwrap();
        let settings = file("settings/app_settings.json");
        assert_eq!(settings["settings"]["currency"], "SEK");
        assert!(!settings.to_string().contains(TOKEN));
        assert_eq!(
            file("spools/inventory.json")["spools"][0]["material"],
            "PETG"
        );
        assert_eq!(file("backup_metadata.json")["contents"]["spools"], true);
    }
    let unchanged = send(s.client.post(git(&s, "run")), 200).await;
    assert_eq!(unchanged["success"], true);
    assert_eq!(unchanged["files_changed"], 0);
    s.app.db.set_setting("currency", "USD").await.unwrap();
    assert_eq!(
        send(s.client.post(git(&s, "run")), 200).await["files_changed"],
        1
    );
    let logs = send(s.client.get(git(&s, "logs?offset=1&limit=1")), 200).await;
    assert_eq!(logs.as_array().unwrap().len(), 1);
    assert_eq!(logs[0]["status"], "skipped");
    assert_eq!(
        send(s.client.delete(git(&s, "logs?keep_last=1")), 200).await["deleted"],
        2
    );
    send(s.client.get(git(&s, "logs?limit=0")), 422).await;
    send(s.client.delete(git(&s, "logs?keep_last=101")), 422).await;
}

#[tokio::test]
async fn due_git_job_runs_once_and_worker_stops() {
    let s = Server::start().await;
    let fixture = Fixture::start().await;
    let config = send(
        s.client.post(git(&s, "config")).json(&fixture.config()),
        200,
    )
    .await;
    s.app
        .db
        .update(
            "github_backup_config",
            config["id"].as_i64().unwrap(),
            json!({"next_scheduled_run":"2020-01-01T00:00:00"}),
        )
        .await
        .unwrap();
    *fixture.repo.visibility.lock().unwrap() = json!(false);
    let worker = tokio::spawn(layercove_rs::network::test_scope(backups::worker(
        s.app.clone(),
    )));
    timeout(Duration::from_secs(5), async {
        loop {
            if send(s.client.get(git(&s, "status")), 200).await["last_backup_status"] == "failed" {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    s.app.shutdown.cancel();
    timeout(Duration::from_secs(5), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let logs = s.app.db.list("github_backup_logs").await.unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["trigger"], "scheduled");
    assert!(
        logs[0]["error_message"]
            .as_str()
            .unwrap()
            .contains("private")
    );
    assert!(
        s.app.db.list("github_backup_config").await.unwrap()[0]["next_scheduled_run"]
            .as_str()
            .unwrap()
            > "2020-01-02"
    );
}

#[tokio::test]
async fn provider_commit_protocols_and_partial_tree_refusal() {
    let s = Server::start().await;
    let fixture = Fixture::start().await;
    let cfg = git(&s, "config");
    let run = git(&s, "run");
    let mut body = fixture.config();
    body["provider"] = json!("github");
    send(s.client.post(&cfg).json(&body), 200).await;
    fixture
        .repo
        .truncated
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let refused = send(s.client.post(&run), 200).await;
    assert_eq!(refused["success"], false);
    assert!(refused["message"].as_str().unwrap().contains("truncated"));
    assert!(fixture.repo.committed.lock().unwrap().is_none());
    fixture
        .repo
        .truncated
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let pushed = send(s.client.post(&run), 200).await;
    assert_eq!(pushed["commit_sha"], "3".repeat(40));
    let branch = fixture.repo.committed.lock().unwrap().take().unwrap();
    assert_eq!(branch["sha"], pushed["commit_sha"]);
    assert_ne!(branch["force"], true);

    body["provider"] = json!("forgejo");
    send(s.client.post(&cfg).json(&body), 200).await;
    assert_eq!(
        send(s.client.post(&run), 200).await["commit_sha"],
        "c".repeat(40)
    );
    body["provider"] = json!("gitlab");
    body["repository_url"] = json!(fixture.url.replace("/owner/repo", "/owner/group/repo.git"));
    *fixture.repo.visibility.lock().unwrap() = json!(false);
    send(s.client.post(&cfg).json(&body), 400).await;
    assert_eq!(send(s.client.get(&cfg), 200).await["provider"], "forgejo");
    *fixture.repo.visibility.lock().unwrap() = json!(true);
    send(s.client.post(&cfg).json(&body), 200).await;
    let result = send(s.client.post(&run), 200).await;
    assert_eq!(result["commit_sha"], "d".repeat(40));
    let commit = fixture.repo.committed.lock().unwrap().take().unwrap();
    assert_eq!(commit["branch"], "main");
    assert_eq!(commit["actions"].as_array().unwrap().len(), 2);
    assert_eq!(commit["actions"][0]["file_path"], "backup_metadata.json");
    assert_eq!(commit["actions"][0]["action"], "create");
}

#[tokio::test]
async fn local_snapshot_recovers_a_due_run() {
    let s = Server::start().await;
    let dir = s.app.data_dir.join("custom");
    fs::create_dir(&dir).unwrap();
    s.app
        .db
        .set_setting("local_backup_path", dir.to_str().unwrap())
        .await
        .unwrap();
    s.app
        .db
        .set_setting("local_backup_enabled", "true")
        .await
        .unwrap();
    s.app
        .db
        .set_setting("local_backup_schedule", "hourly")
        .await
        .unwrap();
    let status = send(s.client.get(local(&s, "status")), 200).await;
    assert!(status["next_run"].is_string());
    let state = json!({"schedule":["hourly",status["time"],status["timezone"]],"next_run":"2020-01-01T00:00:00Z"});
    fs::write(
        s.app.data_dir.join(".local-backup-state.json"),
        state.to_string(),
    )
    .unwrap();
    let worker = tokio::spawn(backups::worker(s.app.clone()));
    timeout(Duration::from_secs(10), async {
        loop {
            if fs::read_dir(&dir)
                .unwrap()
                .any(|e| e.unwrap().path().extension().is_some_and(|s| s == "zip"))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    s.app.shutdown.cancel();
    timeout(Duration::from_secs(5), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let entries = fs::read_dir(&dir)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(entries.len(), 1);
    let mut archive = zip::ZipArchive::new(fs::File::open(entries[0].path()).unwrap()).unwrap();
    assert!(archive.by_name("layercove.db").unwrap().size() > 0);
}

#[tokio::test]
async fn local_creation_failure_preserves_existing_backups() {
    let s = Server::start().await;
    let dir = s.app.data_dir.join("backups");
    fs::create_dir_all(&dir).unwrap();
    for file in ["layercove-backup-one.zip", "layercove-backup-two.zip"] {
        fs::write(dir.join(file), b"original").unwrap();
    }
    s.app
        .db
        .set_setting("local_backup_retention", "1")
        .await
        .unwrap();
    // Simulate an in-progress restore using the shared settings-service lease.
    let guard = fs::File::options()
        .create(true)
        .append(true)
        .open(s.app.data_dir.join(".layercove-backup.lock"))
        .unwrap();
    guard.try_lock().unwrap();
    assert_eq!(
        send(s.client.post(local(&s, "run")), 200).await["success"],
        false
    );
    assert_eq!(
        send(s.client.get(local(&s, "status")), 200).await["last_status"],
        "failed"
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    assert_eq!(
        fs::read(dir.join("layercove-backup-one.zip")).unwrap(),
        b"original"
    );
    assert_eq!(
        fs::read(dir.join("layercove-backup-two.zip")).unwrap(),
        b"original"
    );
}

#[tokio::test]
async fn local_backup_permission_does_not_grant_restore_or_git_access() {
    let s = Server::start().await;
    let login = |name: &str| {
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":name,"password":"Demo-123a"}))
    };
    send(
        s.client.post(s.url("/api/v1/auth/setup")).json(
            &json!({"auth_enabled":true,"admin_username":"Owner","admin_password":"Demo-123a"}),
        ),
        200,
    )
    .await;
    let owner = send(login("Owner"), 200).await;
    let token = owner["access_token"].as_str().unwrap();
    let group = send(
        s.client
            .post(s.url("/api/v1/groups"))
            .bearer_auth(token)
            .json(&json!({"name":"Backup operators","permissions":["settings:backup"]})),
        201,
    )
    .await;
    send(
        s.client
            .post(s.url("/api/v1/users"))
            .bearer_auth(token)
            .json(&json!({"username":"Operator","password":"Demo-123a","group_ids":[group["id"]]})),
        201,
    )
    .await;
    let operator = send(login("Operator"), 200).await;
    let token = operator["access_token"].as_str().unwrap();
    send(s.client.get(local(&s, "status")).bearer_auth(token), 200).await;
    send(
        s.client
            .post(local(&s, "backups/layercove-backup-missing.zip/restore"))
            .bearer_auth(token),
        403,
    )
    .await;
    send(s.client.get(git(&s, "config")).bearer_auth(token), 403).await;
    send(s.client.post(git(&s, "run")).bearer_auth(token), 403).await;
}
