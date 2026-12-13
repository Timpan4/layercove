use super::*;
use tokio::fs;

const PENDING: &str = "pending_uploads";

fn stem(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for suffix in [".gcode.3mf", ".3mf", ".gcode"] {
        if lower.ends_with(suffix) {
            return &name[..name.len() - suffix.len()];
        }
    }
    DiskPath::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}
async fn prefer_filename(app: &App) -> ApiResult<bool> {
    Ok(app
        .db
        .setting("virtual_printer_archive_name_source")
        .await?
        .as_deref()
        == Some("filename"))
}
fn display_name(row: &Value, prefer: bool) -> &str {
    let meta = string(row, "metadata_print_name").trim();
    if prefer || meta.is_empty() {
        stem(string(row, "filename"))
    } else {
        meta
    }
}
fn output(row: &Value, prefer: bool) -> Value {
    let mut result = fields(
        row,
        &[
            "id",
            "filename",
            "file_size",
            "source_ip",
            "status",
            "tags",
            "notes",
            "project_id",
            "uploaded_at",
        ],
    );
    result["display_name"] = json!(display_name(row, prefer));
    result
}
async fn rows(app: &App) -> ApiResult<Vec<Value>> {
    app.db.find(PENDING, json!({"status":"pending"})).await
}
pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    require_scope(&actor, "queue:read")?;
    let prefer = prefer_filename(&app).await?;
    let mut uploads = rows(&app).await?;
    uploads.sort_by(|a, b| string(b, "uploaded_at").cmp(string(a, "uploaded_at")));
    Ok(Json(Value::Array(
        uploads.iter().map(|r| output(r, prefer)).collect(),
    )))
}
pub(super) async fn count(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    require_scope(&actor, "queue:read")?;
    let count = app.db.count(PENDING, json!({"status":"pending"})).await?;
    Ok(Json(json!({"count":count})))
}
pub(super) async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
) -> Reply {
    require_scope(&actor, "queue:read")?;
    Ok(Json(output(
        &app.db.get(PENDING, uid).await?,
        prefer_filename(&app).await?,
    )))
}

// None means a confirmed missing upload. Invalid paths and I/O failures
// must remain retryable and must never be treated as missing by bulk archive.
async fn pending_path(app: &App, row: &Value) -> ApiResult<Option<PathBuf>> {
    let app = app.clone();
    let name = required(row, "file_path")?.to_owned();
    blocking(move || {
        let path = app.file(&name)?;
        let root = app.data_dir.canonicalize()?.join("virtual_printer/uploads");
        if !path.starts_with(&root) {
            return Err(ApiError::bad("Invalid upload path"));
        }
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() => Ok(Some(path)),
            Ok(_) => Err(ApiError::bad("Invalid upload file")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    })
    .await
}

async fn process(
    app: &App,
    actor: &Actor,
    row: Value,
    request: &Value,
    prefer: bool,
    path: PathBuf,
) -> ApiResult<Value> {
    let name = required(&row, "filename")?;
    check_name(name)?;
    let parent = storage::directory(app, "archive/unassigned").await?;
    let prefix = format!(
        "{}_{}",
        chrono::Utc::now().format("%Y%m%d_%H%M%S"),
        stem(name)
    );
    let dir = tempfile::Builder::new()
        .prefix(&format!("{}_", &prefix[..prefix.floor_char_boundary(210)]))
        .tempdir_in(&parent)?;
    let file = storage::stage_copy(fs::File::open(&path).await?, dir.path()).await?;
    let dest = dir.path().join(name);
    file.path
        .persist_noclobber(&dest)
        .map_err(|e| ApiError::from(e.error))?;
    let (meta, thumb) = media::inspect(
        fs::File::open(&dest).await?.into_std().await,
        &classify(name),
        false,
    )
    .await?;
    let base = fs::canonicalize(&app.data_dir).await?;
    let relative = |p: &DiskPath| {
        p.strip_prefix(&base)
            .map(|p| json!(p))
            .map_err(|_| ApiError::bad("Invalid archive location"))
    };
    let mut archive = fields(
        &meta,
        &[
            "print_time_seconds",
            "filament_used_grams",
            "filament_type",
            "filament_color",
            "layer_height",
            "nozzle_diameter",
            "sliced_for_model",
            "bed_type",
        ],
    );
    if let Some(bytes) = thumb {
        let target = dir.path().join("thumbnail.png");
        fs::write(&target, bytes).await?;
        archive["thumbnail_path"] = relative(&target)?;
    }
    let time = now();
    archive["filename"] = json!(name);
    archive["print_name"] = json!(display_name(&row, prefer));
    archive["file_path"] = relative(&dest)?;
    archive["file_size"] = json!(file.size);
    archive["content_hash"] = json!(file.hash);
    archive["status"] = json!("archived");
    archive["completed_at"] = json!(time);
    archive["created_by_id"] = json!(actor.user_id);
    let mut extra = if meta.is_object() { meta } else { json!({}) };
    extra["source"] = json!("virtual_printer");
    extra["source_ip"] = row["source_ip"].clone();
    archive["extra_data"] = extra;
    let mut changes = json!({"status":"archived","archived_at":time});
    for key in ["tags", "notes", "project_id"] {
        if let Some(value) = request.get(key) {
            if key != "project_id" && !value.is_string() && !value.is_null() {
                return Err(ApiError::invalid("Invalid archive notes or tags"));
            }
            archive[key] = value.clone();
            changes[key] = value.clone();
        }
    }
    let mut tx = app.db.begin().await?;
    let uid = id(&row)?;
    if tx.get(PENDING, uid).await? != row {
        return Err(ApiError::bad("Upload already processed"));
    }
    if let Some(pid) = as_id(&request["project_id"])? {
        tx.get("projects", pid).await?;
    }
    let saved = tx.insert("print_archives", archive).await?;
    changes["archived_id"] = saved["id"].clone();
    tx.update(PENDING, uid, changes).await?;
    let _ = dir.keep();
    tx.commit().await?;
    if fs::remove_file(path).await.is_err() {
        tracing::warn!(uid, "Archived temporary upload could not be removed");
    }
    Ok(fields(&saved, &["id", "filename", "print_name"]))
}

pub(super) async fn archive(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
    request: Option<Json<Value>>,
) -> Reply {
    actor.require("queue:create")?;
    let row = app.db.get(PENDING, uid).await?;
    if row["status"] != "pending" {
        return Err(ApiError::bad("Upload already processed"));
    }
    let path = pending_path(&app, &row)
        .await?
        .ok_or_else(|| ApiError::not_found("Upload file not found on disk"))?;
    let input = request.map(|Json(v)| v).unwrap_or_default();
    Ok(Json(
        process(
            &app,
            &actor,
            row,
            &input,
            prefer_filename(&app).await?,
            path,
        )
        .await?,
    ))
}
pub(super) async fn archive_all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("queue:create")?;
    let prefer = prefer_filename(&app).await?;
    let (mut archived, mut failed) = (0, 0);
    for row in rows(&app).await? {
        match pending_path(&app, &row).await {
            Ok(None) => {
                app.db
                    .update_where(
                        PENDING,
                        json!({"id":row["id"],"status":"pending","file_path":row["file_path"]}),
                        json!({"status":"discarded"}),
                    )
                    .await?;
                failed += 1;
            }
            Ok(Some(path)) => {
                if process(&app, &actor, row, &Value::Null, prefer, path)
                    .await
                    .is_ok()
                {
                    archived += 1
                } else {
                    failed += 1
                }
            }
            Err(_) => failed += 1,
        }
    }
    Ok(Json(json!({"archived":archived,"failed":failed})))
}
async fn discard_row(app: &App, row: &Value) -> ApiResult<bool> {
    let uid = id(row)?;
    if app
        .db
        .update_where(
            PENDING,
            json!({"id":uid,"status":"pending"}),
            json!({"status":"discarded"}),
        )
        .await?
        != 1
    {
        return Ok(false);
    }
    if let Ok(Some(path)) = pending_path(app, row).await
        && fs::remove_file(path).await.is_err()
    {
        tracing::warn!(uid, "Discarded temporary upload could not be removed");
    }
    Ok(true)
}
pub(super) async fn discard(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
) -> Reply {
    actor.require("queue:delete_all")?;
    if !discard_row(&app, &app.db.get(PENDING, uid).await?).await? {
        return Err(ApiError::bad("Upload already processed"));
    }
    Ok(Json(json!({"success":true})))
}
pub(super) async fn discard_all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("queue:delete_all")?;
    let mut discarded = 0;
    for row in rows(&app).await? {
        if discard_row(&app, &row).await? {
            discarded += 1
        }
    }
    Ok(Json(json!({"discarded":discarded})))
}
