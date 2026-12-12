//! Daemon updates run only in the elected worker. The API records intent and
//! progress on the existing device, and never starts detached SSH processes.
use super::*;
use std::{net::IpAddr, path::Path as FilePath, process::Stdio};
use tokio::{fs, process::Command};

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/spoolbuddy/ssh/public-key", key);
    r.get("/spoolbuddy/devices/{device_id}/update-check", check);
    r.post("/spoolbuddy/devices/{device_id}/update", trigger);
    r.post("/spoolbuddy/devices/{device_id}/update-status", report);
}

const PUBLIC: &str = "_spools:ssh_public";
const PRIVATE: &str = "_spools:ssh_private";
fn failure() -> ApiError {
    ApiError::internal("Failed to retrieve SSH public key")
}

async fn execute(mut cmd: Command, timeout: u64) -> ApiResult<()> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    match tokio::time::timeout(Duration::from_secs(timeout), child.wait()).await {
        Ok(Ok(s)) if s.success() => Ok(()),
        Ok(_) => Err(ApiError::unavailable("SpoolBuddy SSH command failed")),
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(ApiError::unavailable("SpoolBuddy SSH command timed out"))
        }
    }
}

pub(super) async fn public_key(app: &App) -> ApiResult<String> {
    if let Some(key) = app.db.setting(PUBLIC).await? {
        return Ok(key);
    }
    // Import pre-port material if present. Otherwise generate into an isolated
    // temporary directory. Concurrent first registrations elect one keypair.
    let temp = tempfile::tempdir()?;
    let private = app.file("spoolbuddy/ssh/id_ed25519")?;
    let public = app.file("spoolbuddy/ssh/id_ed25519.pub")?;
    let (private, public) = match (
        fs::try_exists(&private).await?,
        fs::try_exists(&public).await?,
    ) {
        (true, true) => (private, public),
        (false, false) => {
            let path = temp.path().join("id_ed25519");
            let mut cmd = Command::new("ssh-keygen");
            cmd.args([
                "-q",
                "-t",
                "ed25519",
                "-C",
                "bambuddy-spoolbuddy",
                "-N",
                "",
                "-f",
            ])
            .arg(&path);
            execute(cmd, 10).await.map_err(|_| failure())?;
            (path, temp.path().join("id_ed25519.pub"))
        }
        _ => return Err(failure()),
    };
    let public = fs::read_to_string(public).await?.trim().to_owned();
    if !public.starts_with("ssh-ed25519 ") || public.contains(['\n', '\r']) {
        return Err(failure());
    }
    let encrypted = app.encrypt(&fs::read_to_string(private).await?)?;
    let mut tx = app.db.begin().await?;
    if let Some(existing) = tx.setting(PUBLIC).await? {
        return Ok(existing);
    }
    tx.set_setting(PRIVATE, &encrypted).await?;
    tx.set_setting(PUBLIC, &public).await?;
    tx.commit().await?;
    Ok(public)
}

async fn key(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    Ok(Json(
        json!({"public_key":public_key(&app).await.map_err(|_|failure())?}),
    ))
}
fn version(raw: &str) -> ([u64; 4], bool, u64) {
    let raw = raw
        .trim_start_matches('v')
        .split("-daily.")
        .next()
        .unwrap_or_default();
    let (base, pre) = raw.split_at(
        raw.find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(raw.len()),
    );
    let mut numbers = [0; 4];
    for (n, value) in numbers
        .iter_mut()
        .zip(base.trim_end_matches('-').split('.'))
    {
        *n = value.parse().unwrap_or(0);
    }
    (
        numbers,
        pre.is_empty(),
        pre.trim_start_matches(|c: char| !c.is_ascii_digit())
            .parse()
            .unwrap_or(0),
    )
}
async fn check(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(device): Path<String>,
) -> Reply {
    actor.require(READ)?;
    buddy::operator(&app, &actor, &device).await?;
    let row = buddy::device(&app, &device).await?;
    let current = nonempty(string(&row["firmware_version"])).unwrap_or("0.0.0");
    Ok(Json(
        json!({"current_version":current,"latest_version":crate::VERSION,"update_available":version(crate::VERSION)>version(current)}),
    ))
}
async fn trigger(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(device): Path<String>,
) -> Reply {
    actor.require(UPDATE)?;
    buddy::operator(&app, &actor, &device).await?;
    let mut tx = app.db.begin().await?;
    let row = buddy::locked(&mut tx, &device).await?;
    if !buddy::online(&row) {
        return Err(ApiError::conflict("Device is offline"));
    }
    if row["update_status"] == "pending" || active_claim(&mut tx, &row).await? {
        return Ok(Json(
            json!({"status":"already_updating","message":"Update already in progress"}),
        ));
    }
    tx.update(
        DEVICES,
        id(&row)?,
        json!({"update_status":"pending","update_message":"Starting SSH update..."}),
    )
    .await?;
    tx.commit().await?;
    app.publish(json!({"type":"spoolbuddy_update","device_id":device,"update_status":"pending"}))
        .await?;
    Ok(Json(json!({"status":"ok","message":"SSH update started"})))
}
async fn report(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(device): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, &[("status", 20), ("message", 255)])?;
    if !matches!(string(&v["status"]), "updating" | "complete" | "error") {
        return Err(ApiError::invalid("Invalid update status"));
    }
    let (mut tx, row) = buddy::station(&app, &actor, &device).await?;
    if active_claim(&mut tx, &row).await? {
        return Err(ApiError::conflict("SSH worker owns this update"));
    }
    let mut changes = json!({"update_status":v["status"],"update_message":v["message"]});
    if v["status"] == "complete" && row["pending_command"] == "update" {
        changes["pending_command"] = Value::Null;
    }
    tx.update(DEVICES, id(&row)?, changes).await?;
    tx.commit().await?;
    app.publish(json!({"type":"spoolbuddy_update","device_id":device,"update_status":v["status"],"update_message":v["message"]})).await?;
    ok()
}

fn lease(row: &Value) -> String {
    format!("_spools:update:{}", row["id"])
}

async fn active_claim(tx: &mut Tx, row: &Value) -> ApiResult<bool> {
    Ok(row["update_status"] == "updating"
        && tx
            .setting(&lease(row))
            .await?
            .and_then(|v| v.split_once(':')?.0.parse::<i64>().ok())
            .is_some_and(|deadline| deadline > Utc::now().timestamp()))
}

async fn claim(app: &App, device: &str) -> ApiResult<Option<Value>> {
    let mut tx = app.db.begin().await?;
    let mut row = buddy::locked(&mut tx, device).await?;
    if !matches!(string(&row["update_status"]), "pending" | "updating")
        || active_claim(&mut tx, &row).await?
    {
        return Ok(None);
    }
    // Five SSH steps are each bounded to two minutes. Fence stale workers
    // with an independent owner token even if the same station re-registers.
    let token = format!("{}:{}", Utc::now().timestamp() + 900, uuid::Uuid::new_v4());
    tx.set_setting(&lease(&row), &token).await?;
    tx.update(DEVICES, id(&row)?, json!({"update_status":"updating"}))
        .await?;
    tx.commit().await?;
    row["claim"] = json!(token);
    Ok(Some(row))
}

async fn progress(app: &App, row: &Value, state: &str, message: &str) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    if tx.setting(&lease(row)).await?.as_deref() != row["claim"].as_str()
        || tx
            .update_where(
                DEVICES,
                json!({"id":row["id"],"device_id":row["device_id"],"update_status":"updating"}),
                json!({"update_status":state,"update_message":message}),
            )
            .await?
            != 1
    {
        return Err(ApiError::conflict("Update no longer active"));
    }
    if state != "updating" {
        tx.delete_where("settings", json!({"key":lease(row)}))
            .await?;
    }
    tx.commit().await?;
    app.publish(json!({"type":"spoolbuddy_update","device_id":row["device_id"],"update_status":state,"update_message":message})).await
}

async fn ssh(dir: &FilePath, ip: IpAddr, first: bool, operation: &str) -> ApiResult<()> {
    let mut cmd = Command::new("ssh");
    cmd.current_dir(dir)
        .args([
            "-F",
            "/dev/null",
            "-oBatchMode=yes",
            "-oIdentitiesOnly=yes",
            "-oIdentityAgent=none",
            "-oConnectTimeout=10",
            "-oGlobalKnownHostsFile=/dev/null",
            "-oUserKnownHostsFile=known_hosts",
            "-oHashKnownHosts=no",
            "-oUpdateHostKeys=no",
            if first {
                "-oStrictHostKeyChecking=accept-new"
            } else {
                "-oStrictHostKeyChecking=yes"
            },
            "-i",
            "id_ed25519",
            "-l",
            "spoolbuddy",
        ])
        .arg(ip.to_string())
        .arg(operation);
    execute(cmd, 120).await
}

async fn perform(app: &App, row: &Value) -> ApiResult<()> {
    let ip = string(&row["ip_address"])
        .parse::<IpAddr>()
        .map_err(|_| ApiError::bad("Invalid device IP"))?;
    crate::network::peers(&ip.to_string(), 22).await?;
    public_key(app).await?;
    let encrypted = app.db.setting(PRIVATE).await?.ok_or_else(failure)?;
    let private = app.decrypt(&encrypted)?;
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(dir.join("id_ed25519")).await?;
    use tokio::io::AsyncWriteExt;
    file.write_all(private.as_bytes()).await?;
    file.flush().await?;
    drop(file);
    let pinned = string(&row["ssh_host_key"]).trim();
    if !pinned.is_empty() {
        if pinned.contains(['\n', '\r']) {
            return Err(ApiError::bad("Invalid SpoolBuddy host key"));
        }
        fs::write(dir.join("known_hosts"), format!("{ip} {pinned}\n")).await?;
    }
    progress(app, row, "updating", "Connecting via SSH...").await?;
    ssh(dir, ip, pinned.is_empty(), "echo ok").await?;
    if pinned.is_empty() {
        let known = fs::read_to_string(dir.join("known_hosts")).await?;
        let key = known
            .trim()
            .split_once(' ')
            .map(|(_, key)| key)
            .filter(|key| !key.contains(['\n', '\r']) && !key.is_empty())
            .ok_or_else(failure)?;
        if app
            .db
            .update_where(
                DEVICES,
                fields(row, &["id", "ip_address", "ssh_host_key"]),
                json!({"ssh_host_key":key}),
            )
            .await?
            != 1
        {
            return Err(ApiError::conflict("Device identity changed"));
        }
    }
    let branch = std::env::var("GIT_BRANCH").unwrap_or_else(|_| "main".into());
    if branch.is_empty()
        || branch.starts_with('-')
        || branch.len() > 120
        || !branch
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._/-".contains(&c))
    {
        return Err(ApiError::bad("Invalid deployment branch"));
    }
    progress(app, row, "updating", "Fetching latest code...").await?;
    let helper = "/usr/local/bin/spoolbuddy-update-checkout";
    ssh(dir, ip, false, &format!("{helper} fetch {branch}")).await?;
    progress(app, row, "updating", "Applying update...").await?;
    ssh(dir, ip, false, &format!("{helper} apply {branch}")).await?;
    progress(app, row, "updating", "Restarting daemon...").await?;
    ssh(
        dir,
        ip,
        false,
        "sudo -n /usr/bin/systemctl restart spoolbuddy.service",
    )
    .await?;
    if ssh(
        dir,
        ip,
        false,
        "sudo -n /usr/bin/systemctl restart getty@tty1.service",
    )
    .await
    .is_err()
    {
        tracing::warn!("SpoolBuddy kiosk restart failed after daemon update");
    }
    Ok(())
}

pub(super) async fn process_pending(app: &App) -> ApiResult<()> {
    for candidate in app.db.list(DEVICES).await? {
        if !matches!(string(&candidate["update_status"]), "pending" | "updating") {
            continue;
        }
        let Some(row) = claim(app, required(&candidate, "device_id")?).await? else {
            continue;
        };
        let (state, message) = if !buddy::online(&row) {
            ("error", "Device is offline")
        } else if perform(app, &row).await.is_ok() {
            ("complete", "Update complete")
        } else {
            (
                "error",
                "SSH update failed. Check connectivity, host identity and installation.",
            )
        };
        progress(app, &row, state, message).await?;
    }
    Ok(())
}
