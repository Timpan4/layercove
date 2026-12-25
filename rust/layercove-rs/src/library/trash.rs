use super::*;
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::Serialize;

#[derive(Deserialize, Serialize)]
pub(super) struct Settings {
    retention_days: i64,
    #[serde(default)]
    auto_purge_enabled: bool,
    #[serde(default = "default_days")]
    auto_purge_days: i64,
    #[serde(default = "yes")]
    auto_purge_include_never_printed: bool,
}
fn default_days() -> i64 {
    90
}
const RETENTION: &str = "library_trash_retention_days";
const ENABLED: &str = "library_auto_purge_enabled";
const DAYS: &str = "library_auto_purge_days";
const INCLUDE: &str = "library_auto_purge_include_never_printed";
const LAST: &str = "library_auto_purge_last_run";

async fn config(app: &App) -> ApiResult<Settings> {
    let number = |raw: Option<String>, fallback: i64| {
        raw.and_then(|s| s.parse::<i64>().ok()).unwrap_or(fallback)
    };
    Ok(Settings {
        retention_days: number(app.db.setting(RETENTION).await?, 30).clamp(1, 365),
        auto_purge_enabled: app
            .db
            .setting(ENABLED)
            .await?
            .is_some_and(|s| s.eq_ignore_ascii_case("true")),
        auto_purge_days: number(app.db.setting(DAYS).await?, default_days()).clamp(7, 3650),
        auto_purge_include_never_printed: app
            .db
            .setting(INCLUDE)
            .await?
            .is_none_or(|s| s.eq_ignore_ascii_case("true")),
    })
}

pub(super) async fn settings(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("library:purge")?;
    Ok(Json(json!(config(&app).await?)))
}
pub(super) async fn save_settings(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Settings>,
) -> Reply {
    actor.require("library:purge")?;
    if !(1..=365).contains(&input.retention_days) || !(7..=3650).contains(&input.auto_purge_days) {
        return Err(ApiError::invalid(
            "Invalid retention or auto purge interval",
        ));
    }
    let mut tx = app.db.begin().await?;
    tx.set_setting(RETENTION, &input.retention_days.to_string())
        .await?;
    tx.set_setting(ENABLED, &input.auto_purge_enabled.to_string())
        .await?;
    tx.set_setting(DAYS, &input.auto_purge_days.to_string())
        .await?;
    tx.set_setting(INCLUDE, &input.auto_purge_include_never_printed.to_string())
        .await?;
    tx.commit().await?;
    Ok(Json(json!(input)))
}

fn timestamp(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f")
                .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f"))
                .ok()
                .map(|d| d.and_utc())
        })
}

#[derive(Deserialize)]
pub(super) struct Purge {
    older_than_days: i64,
    #[serde(default = "yes")]
    include_never_printed: bool,
}
impl Purge {
    fn select(&self, mut rows: Vec<Value>) -> ApiResult<Vec<Value>> {
        if !(1..=3650).contains(&self.older_than_days) {
            return Err(ApiError::invalid("Invalid age threshold"));
        }
        let cutoff = Utc::now() - Duration::days(self.older_than_days);
        rows.retain(|row| {
            if !active(row) || external(row) {
                return false;
            }
            let key = if !row["last_printed_at"].is_null() {
                "last_printed_at"
            } else if self.include_never_printed {
                "created_at"
            } else {
                return false;
            };
            timestamp(string(row, key)).is_some_and(|when| when < cutoff)
        });
        Ok(rows)
    }
    async fn execute(&self, tx: &mut Tx) -> ApiResult<usize> {
        let rows = self.select(
            tx.find(FILES, json!({"deleted_at":null,"is_external":false}))
                .await?,
        )?;
        let when = now();
        for row in &rows {
            tx.update(FILES, id(row)?, json!({"deleted_at":when}))
                .await?;
        }
        Ok(rows.len())
    }
}
pub(super) async fn preview(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Purge>,
) -> Reply {
    actor.require("library:purge")?;
    let mut rows = filter.select(
        app.db
            .pick(
                FILES,
                &[
                    "filename",
                    "file_size",
                    "is_external",
                    "created_at",
                    "last_printed_at",
                    "deleted_at",
                ],
                json!({"deleted_at":null,"is_external":false}),
            )
            .await?,
    )?;
    rows.sort_by(|a, b| string(a, "created_at").cmp(string(b, "created_at")));
    let bytes: u64 = rows.iter().filter_map(|r| r["file_size"].as_u64()).sum();
    let names: Vec<_> = rows.iter().take(5).map(|r| &r["filename"]).collect();
    Ok(Json(
        json!({"count":rows.len(),"total_bytes":bytes,"sample_filenames":names,
        "older_than_days":filter.older_than_days,"include_never_printed":filter.include_never_printed}),
    ))
}
pub(super) async fn purge(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(filter): Json<Purge>,
) -> Reply {
    actor.require("library:purge")?;
    let mut tx = app.db.begin().await?;
    let count = filter.execute(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(json!({"moved_to_trash":count})))
}

#[derive(Deserialize)]
pub(super) struct Pagination {
    limit: Option<usize>,
    #[serde(default)]
    offset: usize,
}
pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<Pagination>,
) -> Reply {
    require_scope(&actor, "library:delete")?;
    let limit = query.limit.unwrap_or(100);
    if !(1..=500).contains(&limit) {
        return Err(ApiError::invalid("Invalid limit"));
    }
    let retention = config(&app).await?.retention_days;
    let users = indexed(app.db.list("users").await?, "username")?;
    let folders = indexed(app.db.list(FOLDERS).await?, "name")?;
    let columns = [
        "id",
        "filename",
        "file_size",
        "thumbnail_path",
        "folder_id",
        "created_by_id",
        "deleted_at",
    ];
    let mut rows = app.db.pick(FILES, &columns, json!({})).await?;
    rows.retain(|r| !active(r) && actor.can_access("library:delete", owner(r)));
    rows.sort_by(|a, b| string(b, "deleted_at").cmp(string(a, "deleted_at")));
    let total = rows.len();
    let mut items = Vec::new();
    for row in rows.into_iter().skip(query.offset).take(limit) {
        let mut item = fields(
            &row,
            &[
                "id",
                "filename",
                "file_size",
                "thumbnail_path",
                "folder_id",
                "created_by_id",
                "deleted_at",
            ],
        );
        item["folder_name"] = lookup(&folders, &row["folder_id"]);
        item["created_by_username"] = lookup(&users, &row["created_by_id"]);
        item["auto_purge_at"] = json!(
            timestamp(string(&row, "deleted_at"))
                .and_then(|d| d.checked_add_signed(Duration::days(retention)))
        );
        items.push(item);
    }
    Ok(Json(
        json!({"items":items,"total":total,"retention_days":retention}),
    ))
}

async fn selected(tx: &mut Tx, actor: &Actor, fid: i64, trashed: bool) -> ApiResult<Value> {
    let row = tx.get(FILES, fid).await?;
    if active(&row) == trashed {
        return Err(ApiError::not_found("File not found"));
    }
    actor.access("library:delete", owner(&row))?;
    Ok(row)
}

pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    let mut tx = app.db.begin().await?;
    let row = selected(&mut tx, &actor, fid, false).await?;
    let trashed = !external(&row);
    let message = if trashed {
        tx.update(FILES, fid, json!({"deleted_at":now()})).await?;
        "File moved to trash"
    } else {
        tx.delete(FILES, fid).await?;
        "File deleted"
    };
    tx.commit().await?;
    if !trashed {
        storage::remove_managed(&app, &row).await;
    }
    Ok(Json(
        json!({"status":"success","message":message,"trashed":trashed}),
    ))
}

pub(super) async fn restore(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    let mut tx = app.db.begin().await?;
    selected(&mut tx, &actor, fid, true).await?;
    tx.update(FILES, fid, json!({"deleted_at":null})).await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"success","id":fid})))
}

pub(super) async fn hard_delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    let mut tx = app.db.begin().await?;
    let row = selected(&mut tx, &actor, fid, true).await?;
    tx.delete(FILES, fid).await?;
    tx.commit().await?;
    storage::remove_managed(&app, &row).await;
    Ok(Json(json!({"status":"success"})))
}
async fn remove_if(app: &App, filter: impl Fn(&Value) -> bool) -> ApiResult<usize> {
    let mut tx = app.db.begin().await?;
    let mut rows = tx.list(FILES).await?;
    rows.retain(|r| !active(r) && filter(r));
    for row in &rows {
        tx.delete(FILES, id(row)?).await?;
    }
    tx.commit().await?;
    for row in &rows {
        storage::remove_managed(app, row).await;
    }
    Ok(rows.len())
}
pub(super) async fn empty(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    require_scope(&actor, "library:delete")?;
    let count = remove_if(&app, |row| actor.can_access("library:delete", owner(row))).await?;
    Ok(Json(json!({"deleted":count})))
}

#[derive(Deserialize, Default)]
pub(super) struct Bulk {
    #[serde(default)]
    file_ids: HashSet<i64>,
    #[serde(default)]
    folder_ids: HashSet<i64>,
}
async fn remove_batch(
    app: &App,
    actor: &Actor,
    input: Bulk,
    strict: bool,
) -> ApiResult<(usize, usize)> {
    let mut tx = app.db.begin().await?;
    let folders = tx.list(FOLDERS).await?;
    let mut roots = Vec::new();
    if actor.has("library:delete_all") {
        for folder in &folders {
            let fid = id(folder)?;
            if input.folder_ids.contains(&fid) {
                roots.push(fid);
            }
        }
    }
    if strict && roots.is_empty() {
        return Err(ApiError::not_found("Folder not found"));
    }
    let affected = folders::descendants(&folders, roots.iter().copied());
    let mut removed = Vec::new();
    let mut deleted = 0;
    let time = now();
    for file in tx.list(FILES).await? {
        let fid = id(&file)?;
        let in_folder = file["folder_id"]
            .as_i64()
            .is_some_and(|id| affected.contains(&id));
        if !in_folder
            && (!active(&file)
                || !input.file_ids.contains(&fid)
                || !actor.can_access("library:delete", owner(&file)))
        {
            continue;
        }
        if active(&file) {
            deleted += 1;
        }
        if in_folder || external(&file) {
            tx.delete(FILES, fid).await?;
            removed.push(file);
        } else {
            tx.update(FILES, fid, json!({"deleted_at":time})).await?;
        }
    }
    for fid in &roots {
        tx.delete_where(FOLDERS, json!({"id":fid})).await?;
    }
    tx.commit().await?;
    for row in removed {
        storage::remove_managed(app, &row).await;
    }
    Ok((deleted, roots.len()))
}
pub(super) async fn bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Bulk>,
) -> Reply {
    require_scope(&actor, "library:delete")?;
    let (files, folders) = remove_batch(&app, &actor, input, false).await?;
    Ok(Json(
        json!({"deleted_files":files,"deleted_folders":folders}),
    ))
}
pub(super) async fn delete_folder(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    actor.require("library:delete_all")?;
    remove_batch(
        &app,
        &actor,
        Bulk {
            folder_ids: HashSet::from([fid]),
            ..Default::default()
        },
        true,
    )
    .await?;
    Ok(Json(json!({"status":"success","message":"Folder deleted"})))
}

async fn sweep(app: &App) -> ApiResult<()> {
    let settings = config(app).await?;
    let cutoff = Utc::now() - Duration::days(settings.retention_days);
    remove_if(app, |row| {
        timestamp(string(row, "deleted_at")).is_some_and(|time| time < cutoff)
    })
    .await?;
    if settings.auto_purge_enabled {
        let mut tx = app.db.begin().await?;
        let last = tx.setting(LAST).await?.and_then(|s| timestamp(&s));
        if last.is_none_or(|time| time <= Utc::now() - Duration::hours(24)) {
            Purge {
                older_than_days: settings.auto_purge_days,
                include_never_printed: settings.auto_purge_include_never_printed,
            }
            .execute(&mut tx)
            .await?;
            tx.set_setting(LAST, &now()).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

pub async fn worker(app: App) -> ApiResult<()> {
    loop {
        tokio::select! {
            _=app.shutdown.cancelled()=>return Ok(()),
            _=tokio::time::sleep(std::time::Duration::from_secs(900))=>{
                if let Err(e)=sweep(&app).await{tracing::error!(status=?e.status,"Library trash sweep failed");}
            }
        }
    }
}
