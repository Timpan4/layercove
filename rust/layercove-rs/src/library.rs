//! File Manager, virtual-printer inbox and MakerWorld imports.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path as DiskPath, PathBuf};

mod external;
mod files;
mod folders;
mod makerworld;
mod media;
mod pending;
mod stl;
mod storage;
mod tags;
mod trash;

pub(crate) use media::apply_nozzles;
pub use media::printer_plates;
pub use storage::snapshot;
pub use trash::worker;

const FILES: &str = "library_files";
const FOLDERS: &str = "library_folders";
const TAGS: &str = "library_tags";
const LINKS: &str = "library_file_tags";
type Reply = ApiResult<Json<Value>>;

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/library/folders", folders::tree);
    r.get("/library/folders/by-project/{project_id}", folders::project);
    r.get("/library/folders/by-archive/{archive_id}", folders::archive);
    r.post("/library/folders", folders::create);
    r.get("/library/folders/{folder_id}", folders::show);
    r.get("/library/folders/{folder_id}/readme", folders::readme);
    r.put("/library/folders/{folder_id}", folders::update);
    r.delete("/library/folders/{folder_id}", trash::delete_folder);
    r.post("/library/folders/external", external::create);
    r.post("/library/folders/{folder_id}/scan", external::scan);

    r.get("/library/files", files::list);
    r.post("/library/files", storage::upload);
    r.post("/library/files/extract-zip", storage::extract);
    r.post("/library/generate-stl-thumbnails", stl::generate);
    r.post("/library/files/add-to-queue", files::enqueue);
    r.get("/library/files/{file_id}/plates", media::plates);
    r.get(
        "/library/files/{file_id}/plate-thumbnail/{plate_index}",
        media::plate_thumbnail,
    );
    r.get(
        "/library/files/{file_id}/filament-requirements",
        media::requirements,
    );
    r.post("/library/files/{file_id}/slice", files::slice);
    r.post("/library/files/{file_id}/print", files::retired);
    r.get("/library/files/{file_id}", files::show);
    r.put("/library/files/{file_id}", files::update);
    r.delete("/library/files/{file_id}", trash::delete);
    r.get("/library/files/{file_id}/download", storage::download);
    r.post("/library/files/{file_id}/slicer-token", storage::token);
    r.get(
        "/library/files/{file_id}/dl/{token}/{filename}",
        storage::token_download,
    );
    r.get("/library/files/{file_id}/thumbnail", storage::thumbnail);
    r.get("/library/files/{file_id}/gcode", media::gcode);
    r.post("/library/files/move", files::move_files);
    r.post("/library/bulk-delete", trash::bulk);
    r.get("/library/stats", files::stats);

    r.get("/library/tags", tags::list);
    r.post("/library/tags", tags::create);
    r.patch("/library/tags/{tag_id}", tags::rename);
    r.delete("/library/tags/{tag_id}", tags::delete);
    r.post("/library/tags/bulk-assign", tags::assign);

    r.get("/library/purge/preview", trash::preview);
    r.post("/library/purge", trash::purge);
    r.get("/library/trash", trash::list);
    r.post("/library/trash/{file_id}/restore", trash::restore);
    r.delete("/library/trash/{file_id}", trash::hard_delete);
    r.delete("/library/trash", trash::empty);
    r.get("/library/trash/settings", trash::settings);
    r.put("/library/trash/settings", trash::save_settings);

    r.get("/pending-uploads", pending::list);
    r.get("/pending-uploads/count", pending::count);
    r.post("/pending-uploads/archive-all", pending::archive_all);
    r.delete("/pending-uploads/discard-all", pending::discard_all);
    r.get("/pending-uploads/{upload_id}", pending::show);
    r.post("/pending-uploads/{upload_id}/archive", pending::archive);
    r.delete("/pending-uploads/{upload_id}", pending::discard);

    r.get("/makerworld/thumbnail", makerworld::thumbnail);
    r.get("/makerworld/status", makerworld::status);
    r.post("/makerworld/resolve", makerworld::resolve);
    r.post("/makerworld/import", makerworld::import);
    r.get("/makerworld/recent-imports", makerworld::recent);
}

fn yes() -> bool {
    true
}
fn string<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}
fn owner(row: &Value) -> Option<i64> {
    row["created_by_id"].as_i64()
}
fn external(row: &Value) -> bool {
    row["is_external"] == true
}
fn active(row: &Value) -> bool {
    row["deleted_at"].is_null()
}
fn visible(actor: &Actor, row: &Value) -> bool {
    active(row) && actor.can_access("library:read", owner(row))
}
fn require_scope(actor: &Actor, action: &str) -> ApiResult<()> {
    if actor.can_access(action, None) || actor.has(&format!("{action}_own")) {
        Ok(())
    } else {
        Err(ApiError::forbidden("Insufficient permissions"))
    }
}
async fn read_file(app: &App, actor: &Actor, file_id: i64) -> ApiResult<Value> {
    require_scope(actor, "library:read")?;
    let row = app.db.get(FILES, file_id).await?;
    if !visible(actor, &row) {
        return Err(ApiError::not_found("File not found"));
    }
    Ok(row)
}

fn check_name(name: &str) -> ApiResult<()> {
    if name.trim().is_empty()
        || name.len() > 255
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
    {
        return Err(ApiError::bad("Invalid filename"));
    }
    Ok(())
}
fn classify(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".gcode.3mf") {
        return "gcode.3mf".into();
    }
    DiskPath::new(name)
        .extension()
        .and_then(|v| v.to_str())
        .filter(|v| !v.is_empty() && v.chars().count() <= 10)
        .unwrap_or("unknown")
        .to_ascii_lowercase()
}
fn as_id(value: &Value) -> ApiResult<Option<i64>> {
    match value.as_i64() {
        _ if value.is_null() => Ok(None),
        Some(0) => Ok(None),
        Some(id) if id > 0 => Ok(Some(id)),
        _ => Err(ApiError::invalid("Invalid ID")),
    }
}

fn indexed(rows: Vec<Value>, key: &str) -> ApiResult<HashMap<i64, Value>> {
    rows.into_iter()
        .map(|mut row| Ok((id(&row)?, row[key].take())))
        .collect()
}
fn lookup(map: &HashMap<i64, Value>, key: &Value) -> Value {
    key.as_i64()
        .and_then(|id| map.get(&id))
        .cloned()
        .unwrap_or_default()
}
/// Every file the actor can read. Only the ID, access columns and requested
/// columns are present on the rows.
async fn visible_files(app: &App, actor: &Actor, columns: &[&str]) -> ApiResult<Vec<Value>> {
    let columns = [&["id", "created_by_id", "deleted_at"], columns].concat();
    let mut files = app
        .db
        .pick(FILES, &columns, json!({"deleted_at":null}))
        .await?;
    files.retain(|f| visible(actor, f));
    Ok(files)
}
fn no_cache(data: Value) -> Response {
    (
        [(header::CACHE_CONTROL, "no-cache, no-store, must-revalidate")],
        Json(data),
    )
        .into_response()
}

// Keep ZIP parsing and rasterization off Tokio's I/O threads. Hold the permit in
// the blocking closure even if the request is cancelled while it is running.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let permit = LIMIT
        .acquire()
        .await
        .map_err(|_| ApiError::unavailable("File processing unavailable"))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .map_err(|_| ApiError::internal("File processing failed"))?
}
