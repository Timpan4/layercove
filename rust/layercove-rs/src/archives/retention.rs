use super::*;
use std::time::Duration;

const ENABLED: &str = "archive_auto_purge_enabled";
const DAYS: &str = "archive_auto_purge_days";
const STATS: &str = "archive_auto_purge_stats";
const LAST: &str = "archive_auto_purge_last_run";

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Purge {
    older_than_days: i64,
    purge_stats: bool,
}
impl Purge {
    fn cutoff(&self) -> ApiResult<DateTime<Utc>> {
        if !(1..=3650).contains(&self.older_than_days) {
            return Err(ApiError::invalid(
                "older_than_days must be between 1 and 3650",
            ));
        }
        Ok(Utc::now() - TimeDelta::days(self.older_than_days))
    }
}
#[derive(Deserialize, serde::Serialize)]
#[serde(default)]
pub(super) struct Settings {
    enabled: bool,
    days: i64,
    purge_stats: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            days: 365,
            purge_stats: false,
        }
    }
}
fn permission(actor: &Actor) -> ApiResult<()> {
    actor.require("archives:purge")?;
    if actor.api_key_id.is_some() {
        return Err(ApiError::forbidden("API keys cannot purge archives"));
    }
    Ok(())
}
async fn load(tx: &mut Tx) -> ApiResult<Settings> {
    let enabled = |s: Option<String>| s.is_some_and(|v| v.eq_ignore_ascii_case("true"));
    Ok(Settings {
        enabled: enabled(tx.setting(ENABLED).await?),
        days: tx
            .setting(DAYS)
            .await?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(365)
            .clamp(7, 3650),
        purge_stats: enabled(tx.setting(STATS).await?),
    })
}
pub(super) async fn settings(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Data {
    permission(&actor)?;
    let mut tx = app.db.begin().await?;
    let cfg = load(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(json!(cfg)))
}
pub(super) async fn save_settings(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(cfg): Json<Settings>,
) -> Data {
    permission(&actor)?;
    if !(7..=3650).contains(&cfg.days) {
        return Err(ApiError::invalid("days must be between 7 and 3650"));
    }
    let mut tx = app.db.begin().await?;
    tx.set_setting(ENABLED, &cfg.enabled.to_string()).await?;
    tx.set_setting(DAYS, &cfg.days.to_string()).await?;
    tx.set_setting(STATS, &cfg.purge_stats.to_string()).await?;
    tx.commit().await?;
    Ok(Json(json!(cfg)))
}

fn active(row: &Value) -> bool {
    matches!(
        string(row, "status"),
        "printing" | "dispatching" | "starting"
    )
}
pub(super) async fn impact(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    visible(&app, &actor, i).await?;
    let items = app.db.find("print_queue", json!({"archive_id":i})).await?;
    Ok(Json(
        json!({"related_queue_items":items.len(),"currently_printing":items.iter().filter(|r|active(r)).count()}),
    ))
}
fn last_activity(row: &Value) -> Option<DateTime<Utc>> {
    ["completed_at", "started_at", "created_at"]
        .iter()
        .find_map(|k| timestamp(string(row, k)))
}
fn expired(row: &Value, cutoff: DateTime<Utc>, hard: bool) -> bool {
    (hard || row["deleted_at"].is_null())
        && !active(row)
        && last_activity(row).is_some_and(|d| d < cutoff)
}
async fn candidates(
    app: &App,
    actor: Option<&Actor>,
    cutoff: DateTime<Utc>,
    hard: bool,
) -> ApiResult<Vec<Value>> {
    let columns = [
        "id",
        "printer_id",
        "filename",
        "file_size",
        "status",
        "started_at",
        "completed_at",
        "created_at",
        "deleted_at",
    ];
    let filter = if hard {
        json!({})
    } else {
        json!({"deleted_at":null})
    };
    let mut rows = app.db.pick(ARCHIVES, &columns, filter).await?;
    let busy = app
        .db
        .pick("print_queue", &["archive_id", "status"], json!({}))
        .await?
        .iter()
        .filter(|r| active(r))
        .filter_map(|r| r["archive_id"].as_i64())
        .collect::<HashSet<_>>();
    rows.retain(|a| {
        actor.is_none_or(|u| scoped(u, a))
            && expired(a, cutoff, hard)
            && a["id"].as_i64().is_some_and(|i| !busy.contains(&i))
    });
    rows.sort_by_cached_key(last_activity);
    Ok(rows)
}
pub(super) async fn preview(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(p): Query<Purge>,
) -> Data {
    permission(&actor)?;
    let rows = candidates(&app, Some(&actor), p.cutoff()?, p.purge_stats).await?;
    let samples = rows
        .iter()
        .take(5)
        .map(|r| &r["filename"])
        .collect::<Vec<_>>();
    let bytes = rows
        .iter()
        .filter_map(|r| r["file_size"].as_u64())
        .sum::<u64>();
    Ok(Json(
        json!({"count":rows.len(),"total_bytes":bytes,"sample_filenames":samples,"older_than_days":p.older_than_days}),
    ))
}

// Queue imports occupy a single directory. Regular uploads nest the print
// under the printer ID. In particular archive/library/files is shared.
fn dedicated(app: &App, dir: &std::path::Path) -> bool {
    let Ok(data) = app.data_dir.canonicalize() else {
        return false;
    };
    if !dir.canonicalize().is_ok_and(|resolved| resolved == dir) {
        return false;
    }
    let Ok(relative) = dir.strip_prefix(data.join("archive")) else {
        return false;
    };
    let mut parts = relative.iter().filter_map(|s| s.to_str());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(name), None, None) => name.starts_with("queue-"),
        (Some("unassigned" | "no_source"), Some(_), None) => true,
        (Some(printer), Some(_), None) => printer.parse::<i64>().is_ok(),
        _ => false,
    }
}

// Reacquire the writer lock after commit. A failed delete must leave all
// files intact, and no writer may add references between checking and rename.
async fn cleanup(app: &App, dir: &std::path::Path) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    if !dedicated(app, dir) {
        return Ok(());
    }
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(absent)?;
    for path in tx.archive_artifact_paths(name).await? {
        let path = std::path::Path::new(&path);
        let relative = path
            .strip_prefix(&app.data_dir)
            .or_else(|_| path.strip_prefix("/app/data"))
            .unwrap_or(path);
        if app.data_dir.join(relative).starts_with(dir) {
            return Ok(());
        }
    }
    // Move the tree atomically while the lock is held. Deleting its old
    // pathname asynchronously could race a writer reusing that directory.
    let trash = tempfile::tempdir_in(dir.parent().ok_or_else(absent)?)?;
    std::fs::rename(dir, trash.path().join("removed"))?;
    drop(tx);
    fs::remove_dir_all(trash.keep()).await?;
    Ok(())
}

// Selection is advisory. Recheck both the timestamps and the live queue
// inside the same serialized write as the row and history changes.
async fn remove(
    app: &App,
    actor: Option<&Actor>,
    i: i64,
    hard: bool,
    cutoff: Option<DateTime<Utc>>,
) -> ApiResult<bool> {
    let mut tx = app.db.begin().await?;
    let Some(row) = tx.one(ARCHIVES, json!({"id":i})).await? else {
        return Ok(false);
    };
    if let Some(user) = actor {
        if !scoped(user, &row) {
            return Err(absent());
        }
        if cutoff.is_none() {
            user.access("archives:delete", row["created_by_id"].as_i64())?;
        }
    }
    if cutoff.is_some_and(|d| !expired(&row, d, hard)) {
        return Ok(false);
    }
    let filter = json!({"archive_id":i});
    let busy = tx
        .find("print_queue", filter.clone())
        .await?
        .iter()
        .filter(|q| active(q))
        .count();
    if busy > 0 || active(&row) {
        if cutoff.is_some() {
            return Ok(false);
        }
        return Err(ApiError::conflict(format!(
            "Cannot delete archive. {busy} related queue item(s) are currently printing. Stop the print first, then retry."
        )));
    }
    if !hard && !row["deleted_at"].is_null() {
        return Ok(false);
    }
    let dir = files::archive_dir(app, &row).ok();
    tx.delete_where("print_queue", filter.clone()).await?;
    if hard {
        tx.delete_where(RUNS, filter.clone()).await?;
        tx.update_where("spool_usage_history", filter, json!({"archive_id":null}))
            .await?;
        tx.delete(ARCHIVES, i).await?;
    } else {
        tx.update_where(RUNS, filter, json!({"thumbnail_path":null}))
            .await?;
        tx.update(ARCHIVES, i, json!({"deleted_at":now()})).await?;
    }
    tx.commit().await?;
    if let Some(dir) = dir
        && let Err(e) = cleanup(app, &dir).await
    {
        tracing::warn!(archive_id=i,error=?e,"Archive directory cleanup failed");
    }
    Ok(true)
}
pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(p): Query<Purge>,
) -> Data {
    if p.purge_stats && actor.api_key_id.is_some() {
        return Err(ApiError::forbidden(
            "API keys cannot purge archives from statistics",
        ));
    }
    if !remove(&app, Some(&actor), i, p.purge_stats, None).await? {
        return Err(absent());
    }
    Ok(Json(
        json!({"status":"deleted","purged_from_stats":p.purge_stats}),
    ))
}
async fn sweep(app: &App, actor: Option<&Actor>, p: &Purge) -> ApiResult<usize> {
    let cutoff = p.cutoff()?;
    let mut deleted = 0;
    for row in candidates(app, actor, cutoff, p.purge_stats).await? {
        if app.shutdown.is_cancelled() {
            break;
        }
        if remove(app, actor, id(&row)?, p.purge_stats, Some(cutoff)).await? {
            deleted += 1;
        }
    }
    Ok(deleted)
}
pub(super) async fn purge(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(p): Json<Purge>,
) -> Data {
    permission(&actor)?;
    let n = sweep(&app, Some(&actor), &p).await?;
    Ok(Json(json!({"deleted":n,"purge_stats":p.purge_stats})))
}
async fn scheduled(app: &App) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let cfg = load(&mut tx).await?;
    let last = tx.setting(LAST).await?.as_deref().and_then(timestamp);
    tx.commit().await?;
    if cfg.enabled && last.is_none_or(|t| Utc::now() - t >= TimeDelta::days(1)) {
        sweep(
            app,
            None,
            &Purge {
                older_than_days: cfg.days,
                purge_stats: cfg.purge_stats,
            },
        )
        .await?;
        if !app.shutdown.is_cancelled() {
            app.db.set_setting(LAST, &now()).await?;
        }
    }
    Ok(())
}
pub async fn worker(app: App) -> ApiResult<()> {
    loop {
        tokio::select! {
            _=app.shutdown.cancelled()=>return Ok(()),
            _=tokio::time::sleep(Duration::from_secs(900))=>if let Err(e)=scheduled(&app).await{
                tracing::warn!(status=%e.status,"Automatic archive purge failed");
            }
        }
    }
}
