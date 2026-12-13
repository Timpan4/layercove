use super::*;
use axum::extract::multipart::Field;
use sha2::{Digest, Sha256};
use std::path::{Component, Path as DiskPath};
use tempfile::{NamedTempFile, TempPath};
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use uuid::Uuid;

pub(super) const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const THREE_MF: &str = "application/vnd.ms-package.3dmanufacturing-3dmodel+xml";
static WORK: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

pub(super) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let permit = WORK
        .acquire()
        .await
        .map_err(|_| ApiError::unavailable("Archive processing unavailable"))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        f()
    })
    .await
    .map_err(|_| ApiError::internal("Archive processing interrupted"))?
}
fn safe_name(s: &str) -> ApiResult<&str> {
    let name = s.rsplit(['\\', '/']).next().unwrap_or("");
    if matches!(name, "" | "." | "..") || name.len() > 255 || name.chars().any(char::is_control) {
        return Err(ApiError::bad("Invalid filename"));
    }
    Ok(name)
}
pub(super) fn relative(app: &App, path: &DiskPath) -> ApiResult<String> {
    path.strip_prefix(app.data_dir.canonicalize()?)
        .ok()
        .and_then(DiskPath::to_str)
        .map(str::to_owned)
        .ok_or_else(|| ApiError::bad("Invalid archive location"))
}
pub(super) fn archive_dir(app: &App, row: &Value) -> ApiResult<PathBuf> {
    let path = string(row, "file_path");
    if path.is_empty() {
        return app.file(&format!("archive/no_source/{}", id(row)?));
    }
    app.file(path)?
        .parent()
        .map(DiskPath::to_path_buf)
        .ok_or_else(|| ApiError::bad("Invalid archive location"))
}
async fn directory(app: &App, path: &DiskPath) -> ApiResult<()> {
    let mut current = app.data_dir.canonicalize()?;
    let rel = path
        .strip_prefix(&current)
        .map_err(|_| ApiError::bad("Invalid archive location"))?;
    for component in rel.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(ApiError::bad("Invalid archive location"));
        }
        current.push(component);
        if let Err(e) = fs::create_dir(&current).await {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.into());
            }
            if !fs::symlink_metadata(&current).await?.is_dir() {
                return Err(ApiError::bad("Invalid archive directory"));
            }
        }
    }
    Ok(())
}
pub(super) fn path(app: &App, a: &Value, key: &str) -> ApiResult<PathBuf> {
    let value = a[key]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| ApiError::not_found("File not found"))?;
    let path = app.file(value)?;
    if !path.is_file() {
        return Err(ApiError::not_found("File not found"));
    }
    Ok(path)
}
pub(super) fn raw(a: &Value) -> bool {
    ["filename", "file_path"]
        .iter()
        .all(|k| string(a, k).to_lowercase().ends_with(".gcode"))
}
pub(super) fn file_hash(path: &DiskPath) -> ApiResult<String> {
    let mut input = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut input, &mut hash)?;
    Ok(hex::encode(hash.finalize()))
}
struct Incoming {
    name: String,
    temp: TempPath,
    size: u64,
    hash: String,
}
async fn stage(app: &App, mut field: Field<'_>) -> ApiResult<Incoming> {
    let name = safe_name(field.file_name().unwrap_or(""))?.to_owned();
    let dir = app.data_dir.canonicalize()?.join("archive/temp");
    directory(app, &dir).await?;
    let (f, temp) = NamedTempFile::new_in(&dir)?.into_parts();
    let mut file = fs::File::from_std(f);
    let mut hash = Sha256::new();
    let mut size = 0u64;
    while let Some(chunk) = field.chunk().await? {
        size += chunk.len() as u64;
        if size > MAX_BYTES {
            return Err(ApiError::new(413, "Upload too large"));
        }
        hash.update(&chunk);
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    file.sync_all().await?;
    Ok(Incoming {
        name,
        temp,
        size,
        hash: hex::encode(hash.finalize()),
    })
}
async fn single(app: &App, mut form: Multipart) -> ApiResult<Incoming> {
    while let Some(field) = form.next_field().await? {
        if field.name() == Some("file") {
            return stage(app, field).await;
        }
    }
    Err(ApiError::invalid("file is required"))
}
fn stem(name: &str) -> &str {
    name.strip_suffix(".gcode.3mf")
        .or_else(|| name.strip_suffix(".3mf"))
        .unwrap_or(name)
}
async fn import(
    app: &App,
    actor: &Actor,
    printer: Option<i64>,
    file: Incoming,
) -> ApiResult<Value> {
    if !file.name.ends_with(".3mf") {
        return Err(ApiError::bad("File must be a .3mf file"));
    }
    let source = file.temp.to_path_buf();
    let (meta, thumb) = blocking(move || model::metadata(&source)).await?;
    let folder = printer
        .map(|p| p.to_string())
        .unwrap_or_else(|| "unassigned".into());
    let parent = app.data_dir.canonicalize()?.join("archive").join(folder);
    directory(app, &parent).await?;
    let name = stem(&file.name);
    let prefix = format!("{}_{}", Utc::now().format("%Y%m%d_%H%M%S"), name);
    let prefix = &prefix[..prefix.floor_char_boundary(230)];
    let dir = tempfile::Builder::new()
        .prefix(&format!("{prefix}_"))
        .tempdir_in(parent)?;
    let dest = dir.path().join(&file.name);
    file.temp
        .persist_noclobber(&dest)
        .map_err(|e| ApiError::from(e.error))?;
    let mut data = fields(&meta, model::COLUMNS);
    if let Some(bytes) = thumb {
        let target = dir.path().join("thumbnail.png");
        fs::write(&target, bytes).await?;
        data["thumbnail_path"] = json!(relative(app, &target)?);
    }
    data["printer_id"] = json!(printer);
    data["filename"] = json!(file.name);
    data["print_name"] = json!(
        meta["print_name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .unwrap_or(name)
    );
    data["file_path"] = json!(relative(app, &dest)?);
    data["file_size"] = json!(file.size);
    data["content_hash"] = json!(file.hash);
    data["quantity"] = json!(
        meta["printable_objects"]
            .as_object()
            .map_or(1, |m| m.len().max(1))
    );
    data["created_by_id"] = json!(actor.user_id);
    data["completed_at"] = json!(now());
    data["status"] = json!("archived");
    data["extra_data"] = meta;
    if let Some(cost) = base_cost(app, &data).await? {
        data["cost"] = json!(cost);
    }
    let row = app.db.insert(ARCHIVES, data).await?;
    let _ = dir.keep();
    Ok(row)
}
async fn check_upload(app: &App, actor: &Actor, printer: Option<i64>) -> ApiResult<()> {
    actor.require("archives:create")?;
    if let Some(p) = printer {
        actor.printer(p)?;
        if app.db.one("printers", json!({"id":p})).await?.is_none() {
            return Err(ApiError::bad("Printer not found"));
        }
    } else if actor.printer_ids.is_some() {
        return Err(ApiError::forbidden("Printer is required for this API key"));
    }
    Ok(())
}
pub(super) async fn upload(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
    form: Multipart,
) -> Data {
    check_upload(&app, &actor, f.printer_id).await?;
    let row = import(&app, &actor, f.printer_id, single(&app, form).await?).await?;
    response(&app, &actor, row).await
}
pub(super) async fn bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
    mut form: Multipart,
) -> Data {
    check_upload(&app, &actor, f.printer_id).await?;
    let mut results = vec![];
    let mut errors = vec![];
    while let Some(field) = form.next_field().await? {
        if field.name() != Some("files") {
            continue;
        }
        let name = field.file_name().unwrap_or("unknown").to_owned();
        if !name.ends_with(".3mf") {
            errors.push(json!({"filename":name,"error":"Not a .3mf file"}));
            continue;
        }
        let result =
            async { import(&app, &actor, f.printer_id, stage(&app, field).await?).await }.await;
        match result{
            Ok(row)=>results.push(json!({"filename":name,"id":row["id"],"status":"success"})),
            Err(e)=>errors.push(json!({"filename":name,"error":if e.status.is_server_error(){"Failed to process file"}else{&e.detail}}))
        }
    }
    if results.is_empty() && errors.is_empty() {
        return Err(ApiError::invalid("files are required"));
    }
    Ok(Json(
        json!({"uploaded":results.len(),"failed":errors.len(),"results":results,"errors":errors}),
    ))
}

pub(super) fn mime(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp4" => "video/mp4",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "3mf" => THREE_MF,
        "gcode" => "text/x-gcode",
        _ => "application/octet-stream",
    }
}
pub(super) fn encoded(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}
pub(super) fn bytes(data: Vec<u8>, mime: &str) -> Response {
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        data,
    )
        .into_response()
}
pub(super) async fn serve(
    path: PathBuf,
    headers: HeaderMap,
    mime: &str,
    name: Option<&str>,
    inline: bool,
) -> ApiResult<Response> {
    let meta = fs::metadata(&path)
        .await
        .map_err(|_| ApiError::not_found("File not found"))?;
    if !meta.is_file() {
        return Err(ApiError::not_found("File not found"));
    }
    let mut req = axum::http::Request::new(Body::empty());
    *req.headers_mut() = headers;
    let mut resp = tower_http::services::ServeFile::new(path)
        .oneshot(req)
        .await
        .map_err(|_| ApiError::internal("Unable to read file"))?
        .into_response();
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        mime.parse()
            .map_err(|_| ApiError::internal("Invalid media type"))?,
    );
    h.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("private, no-store"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    if let Ok(dt) = meta.modified()
        && let Ok(t) = dt.duration_since(std::time::UNIX_EPOCH)
        && let Ok(etag) = format!("\"{}\"", t.as_secs()).parse()
    {
        h.insert(header::ETAG, etag);
    }
    if let Some(name) = name {
        let kind = if inline { "inline" } else { "attachment" };
        let filename = safe_name(name)?;
        let fallback = filename
            .chars()
            .map(|c| if c.is_ascii() && c != '"' { c } else { '_' })
            .collect::<String>();
        h.insert(
            header::CONTENT_DISPOSITION,
            format!(
                "{kind}; filename=\"{fallback}\"; filename*=UTF-8''{}",
                encoded(filename)
            )
            .parse()
            .map_err(|_| ApiError::bad("Invalid filename"))?,
        );
    }
    Ok(resp)
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Download {
    inline: bool,
}
async fn primary(app: &App, a: &Value, h: HeaderMap, inline: bool) -> ApiResult<Response> {
    serve(
        path(app, a, "file_path")?,
        h,
        if raw(a) { "text/x-gcode" } else { THREE_MF },
        Some(string(a, "filename")),
        inline,
    )
    .await
}
pub(super) async fn download(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(q): Query<Download>,
    h: HeaderMap,
) -> ApiResult<Response> {
    primary(&app, &visible(&app, &actor, i).await?, h, q.inline).await
}
pub(super) async fn named(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((i, _)): Path<(i64, String)>,
    h: HeaderMap,
) -> ApiResult<Response> {
    primary(&app, &visible(&app, &actor, i).await?, h, false).await
}
async fn issue(app: &App, actor: &Actor, i: i64, resource: &str) -> Data {
    let a = visible(app, actor, i).await?;
    if resource == "source" && string(&a, "source_3mf_path").is_empty() {
        return Err(ApiError::not_found(
            "No source 3MF attached to this archive",
        ));
    }
    let token = crate::auth::slicer_download_token(app, resource, i).await?;
    Ok(Json(json!({"token":token})))
}
pub(super) async fn token(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    issue(&app, &actor, i, "archive").await
}
pub(super) async fn source_token(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    issue(&app, &actor, i, "source").await
}
async fn redeem_row(app: &App, i: i64, resource: &str, token: &str) -> ApiResult<Value> {
    crate::auth::consume_slicer_download(app, resource, i, token)
        .await
        .map_err(|error| {
            if error.status == StatusCode::UNAUTHORIZED {
                ApiError::forbidden("Invalid or expired download token")
            } else {
                error
            }
        })?;
    app.db
        .one(ARCHIVES, json!({"id":i,"deleted_at":null}))
        .await?
        .ok_or_else(absent)
}
pub(super) async fn redeem(
    Extension(app): Extension<App>,
    Path((i, t, _)): Path<(i64, String, String)>,
    h: HeaderMap,
) -> ApiResult<Response> {
    primary(&app, &redeem_row(&app, i, "archive", &t).await?, h, false).await
}
pub(super) async fn redeem_source(
    Extension(app): Extension<App>,
    Path((i, t, n)): Path<(i64, String, String)>,
    h: HeaderMap,
) -> ApiResult<Response> {
    send_source(&app, &redeem_row(&app, i, "source", &t).await?, h, Some(n)).await
}
pub(super) async fn named_source(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((i, n)): Path<(i64, String)>,
    h: HeaderMap,
) -> ApiResult<Response> {
    send_source(&app, &visible(&app, &actor, i).await?, h, Some(n)).await
}
async fn send_source(
    app: &App,
    a: &Value,
    h: HeaderMap,
    name: Option<String>,
) -> ApiResult<Response> {
    let file = path(app, a, "source_3mf_path")?;
    let mut name = name.unwrap_or_else(|| {
        file.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    if !name.ends_with(".3mf") {
        name.push_str(".3mf");
    }
    serve(file, h, THREE_MF, Some(&name), false).await
}
pub(super) async fn source(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    h: HeaderMap,
) -> ApiResult<Response> {
    send_source(&app, &visible(&app, &actor, i).await?, h, None).await
}
pub(super) async fn design(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    h: HeaderMap,
) -> ApiResult<Response> {
    let a = visible(&app, &actor, i).await?;
    serve(
        path(&app, &a, "f3d_path")?,
        h,
        "application/octet-stream",
        Some(string(&a, "f3d_path")),
        false,
    )
    .await
}
pub(super) async fn thumbnail(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    h: HeaderMap,
) -> ApiResult<Response> {
    let a = visible(&app, &actor, i).await?;
    serve(
        path(&app, &a, "thumbnail_path")?,
        h,
        mime(string(&a, "thumbnail_path")),
        None,
        true,
    )
    .await
}
pub(super) async fn video(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    h: HeaderMap,
) -> ApiResult<Response> {
    let a = visible(&app, &actor, i).await?;
    let p = path(&app, &a, "timelapse_path")?;
    let name = format!(
        "{}.{}",
        a["print_name"].as_str().unwrap_or("timelapse"),
        p.extension().and_then(|s| s.to_str()).unwrap_or("mp4")
    );
    serve(p, h, mime(&name), Some(&name), false).await
}
#[derive(Deserialize)]
pub(super) struct Qr {
    size: Option<u32>,
}
pub(super) async fn qr(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(q): Query<Qr>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    visible(&app, &actor, i).await?;
    let size = q.size.unwrap_or(200);
    if !(1..=2048).contains(&size) {
        return Err(ApiError::invalid("Invalid QR code size"));
    }
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
        .ok_or_else(|| ApiError::bad("Host required"))?;
    let scheme = if headers
        .get("x-forwarded-proto")
        .is_some_and(|p| p == "https")
    {
        "https"
    } else {
        "http"
    };
    let link = format!("{scheme}://{host}/api/v1/archives/{i}/download");
    let png = blocking(move || {
        let code = qrcode::QrCode::new(link).map_err(|_| ApiError::bad("Invalid URL"))?;
        let qr = code
            .render::<image::Luma<u8>>()
            .min_dimensions(size, size)
            .build();
        let image = image::imageops::resize(&qr, size, size, image::imageops::FilterType::Nearest);
        let mut png = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|_| ApiError::internal("Cannot generate QR code"))?;
        Ok(png.into_inner())
    })
    .await?;
    Ok(bytes(png, "image/png"))
}

#[derive(Clone, Copy, PartialEq)]
enum Attachment {
    Source,
    Design,
    Photo,
    Video,
}
impl Attachment {
    fn key(self) -> &'static str {
        match self {
            Self::Source => "source_3mf_path",
            Self::Design => "f3d_path",
            Self::Photo => "photos",
            Self::Video => "timelapse_path",
        }
    }
    fn dir(self, app: &App, row: &Value) -> ApiResult<PathBuf> {
        let base = archive_dir(app, row)?;
        Ok(match self {
            Self::Source if string(row, "file_path").is_empty() => base,
            Self::Source => base.join("source"),
            Self::Design => base.join("f3d"),
            Self::Photo => base.join("photos"),
            Self::Video => base,
        })
    }
    fn validate(self, name: &str) -> ApiResult<()> {
        match self {
            Self::Source if !name.ends_with(".3mf") => {
                Err(ApiError::bad("File must be a .3mf file"))
            }
            Self::Design if !name.ends_with(".f3d") => {
                Err(ApiError::bad("File must be a .f3d file"))
            }
            Self::Photo if !matches!(mime(name), "image/png" | "image/jpeg" | "image/webp") => Err(
                ApiError::bad("File must be an image (.jpg, .jpeg, .png, .webp)"),
            ),
            Self::Video if !mime(name).starts_with("video/") => Err(ApiError::bad(
                "File must be a video file (.mp4, .avi, .mkv)",
            )),
            _ => Ok(()),
        }
    }
}
// Move an old artifact aside while the DB write is serialized. Unlinking
// its original name after commit could remove the next writer's file.
pub(super) async fn commit_file(
    tx: Tx,
    old: Option<&DiskPath>,
    new: Option<(TempPath, &DiskPath)>,
) -> ApiResult<()> {
    // The writer transaction bounds admission. Dropping the request detaches
    // this task, so the file transition and commit still finish together.
    let old = old.map(DiskPath::to_owned);
    let new = new.map(|(temp, path)| (temp, path.to_owned()));
    tokio::spawn(async move {
        let backup = if let Some(path) = old.filter(|p| p.is_file()) {
            let temp = NamedTempFile::new_in(path.parent().ok_or_else(absent)?)?.into_temp_path();
            std::fs::rename(&path, &temp)?;
            Some((temp, path))
        } else {
            None
        };
        let result = async {
            if let Some((temp, dest)) = new {
                temp.persist_noclobber(dest)
                    .map_err(|e| ApiError::from(e.error))?;
            }
            tx.commit().await
        }
        .await;
        // A commit error can mean a lost acknowledgement. Keep the new
        // destination intact and never overwrite another writer's file.
        if result.is_err()
            && let Some((prior, original)) = backup
            && let Err(e) = prior.persist_noclobber(original)
        {
            let _ = e.path.keep();
            tracing::error!("Archive commit failed, retained prior artifact for recovery");
        }
        result
    })
    .await
    .map_err(|_| ApiError::internal("Archive commit interrupted"))?
}
async fn store(
    app: &App,
    actor: &Actor,
    i: i64,
    kind: Attachment,
    temp: TempPath,
    mut name: String,
) -> Data {
    kind.validate(&name)?;
    if kind == Attachment::Source {
        let p = temp.to_path_buf();
        blocking(move || model::validate(&p)).await?;
    }
    if kind == Attachment::Photo {
        let ext = name
            .rsplit('.')
            .next()
            .unwrap_or("png")
            .to_ascii_lowercase();
        name = format!("{}.{ext}", &Uuid::new_v4().simple().to_string()[..8]);
    }
    let mut tx = app.db.begin().await?;
    let row = writable(&mut tx, actor, i, "archives:update").await?;
    let dir = kind.dir(app, &row)?;
    directory(app, &dir).await?;
    let dest = dir.join(safe_name(&name)?);
    let rel = relative(app, &dest)?;
    let key = kind.key();
    let old = path(app, &row, key)
        .ok()
        .filter(|p| p.parent() == Some(&dir));
    if dest.exists() && old.as_ref() != Some(&dest) {
        return Err(ApiError::conflict(
            "A different file already uses this name",
        ));
    }
    let mut result = json!({"filename":name,"status":"uploaded"});
    let change = if kind == Attachment::Photo {
        let mut photos = row["photos"].as_array().cloned().unwrap_or_default();
        photos.push(json!(name));
        result["photos"] = json!(photos);
        Value::Array(photos)
    } else {
        if kind == Attachment::Video {
            result["status"] = json!("attached");
        } else {
            result[key] = json!(rel);
        }
        json!(rel)
    };
    tx.update(ARCHIVES, i, json!({(key):change})).await?;
    commit_file(tx, old.as_deref(), Some((temp, &dest))).await?;
    Ok(Json(result))
}
async fn attach(app: &App, actor: &Actor, i: i64, kind: Attachment, form: Multipart) -> Data {
    if kind == Attachment::Video {
        actor.require("archives:update_all")?;
    }
    authorize(actor, &app.db.get(ARCHIVES, i).await?, "archives:update")?;
    let file = single(app, form).await?;
    store(app, actor, i, kind, file.temp, file.name).await
}
pub(super) async fn add_source(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    form: Multipart,
) -> Data {
    attach(&app, &actor, i, Attachment::Source, form).await
}
pub(super) async fn add_design(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    form: Multipart,
) -> Data {
    attach(&app, &actor, i, Attachment::Design, form).await
}
pub(super) async fn add_photo(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    form: Multipart,
) -> Data {
    attach(&app, &actor, i, Attachment::Photo, form).await
}
pub(super) async fn add_video(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    form: Multipart,
) -> Data {
    attach(&app, &actor, i, Attachment::Video, form).await
}
pub(super) async fn remote_video(
    app: &App,
    actor: &Actor,
    i: i64,
    temp: TempPath,
    name: &str,
) -> Data {
    if safe_name(name)? != name {
        return Err(ApiError::bad("Invalid video filename"));
    }
    store(app, actor, i, Attachment::Video, temp, name.to_owned()).await
}
#[derive(Deserialize)]
pub(super) struct SourceQuery {
    print_name: Option<String>,
}
pub(super) async fn source_by_name(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<SourceQuery>,
    form: Multipart,
) -> Data {
    actor.require("archives:update_all")?;
    let file = single(&app, form).await?;
    Attachment::Source.validate(&file.name)?;
    let name = q
        .print_name
        .as_deref()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            file.name
                .trim_end_matches(".3mf")
                .trim_end_matches("_source")
        });
    if name.is_empty() {
        return Err(ApiError::invalid("Missing print name"));
    }
    let mut rows = app.db.find(ARCHIVES, json!({"deleted_at":null})).await?;
    rows.retain(|a| scoped(&actor, a));
    newest(&mut rows, "created_at");
    let lower = name.to_lowercase();
    let row = rows
        .iter()
        .find(|a| a["print_name"] == name)
        .or_else(|| {
            rows.iter()
                .find(|a| string(a, "filename").to_lowercase().starts_with(&lower))
        })
        .or_else(|| {
            rows.iter()
                .find(|a| string(a, "print_name").to_lowercase().contains(&lower))
        })
        .ok_or_else(absent)?;
    let Json(mut out) = store(
        &app,
        &actor,
        id(row)?,
        Attachment::Source,
        file.temp,
        file.name,
    )
    .await?;
    out["archive_id"] = row["id"].clone();
    out["archive_name"] = if row["print_name"].is_null() {
        row["filename"].clone()
    } else {
        row["print_name"].clone()
    };
    Ok(Json(out))
}
fn photo_path(app: &App, row: &Value, name: &str) -> ApiResult<PathBuf> {
    if safe_name(name)? != name
        || !row["photos"]
            .as_array()
            .is_some_and(|photos| photos.iter().any(|p| p == name))
    {
        return Err(ApiError::not_found("Photo not found"));
    }
    let path = Attachment::Photo.dir(app, row)?.join(name);
    let resolved = app.file(&relative(app, &path)?)?;
    if path != resolved {
        return Err(ApiError::not_found("Photo not found"));
    }
    Ok(path)
}
pub(super) async fn photo(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((i, n)): Path<(i64, String)>,
    h: HeaderMap,
) -> ApiResult<Response> {
    let a = visible(&app, &actor, i).await?;
    serve(photo_path(&app, &a, &n)?, h, mime(&n), None, true).await
}
async fn detach(app: &App, actor: &Actor, i: i64, kind: Attachment, photo: Option<String>) -> Data {
    let mut tx = app.db.begin().await?;
    let row = writable(&mut tx, actor, i, "archives:delete").await?;
    let key = kind.key();
    let mut result = json!({"status":"deleted"});
    let (to_remove, change) = if let Some(name) = photo {
        let path = photo_path(app, &row, &name)?;
        let mut photos = row["photos"].as_array().cloned().unwrap_or_default();
        photos.retain(|v| v != &name);
        result["photos"] = json!((!photos.is_empty()).then_some(photos));
        (Some(path), result["photos"].clone())
    } else {
        if string(&row, key).is_empty() {
            return Err(ApiError::not_found("No file attached to this archive"));
        }
        let dir = kind.dir(app, &row)?;
        (
            path(app, &row, key)
                .ok()
                .filter(|p| p.parent() == Some(&dir)),
            Value::Null,
        )
    };
    tx.update(ARCHIVES, i, json!({(key):change})).await?;
    commit_file(tx, to_remove.as_deref(), None).await?;
    Ok(Json(result))
}
pub(super) async fn delete_source(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    detach(&app, &actor, i, Attachment::Source, None).await
}
pub(super) async fn delete_design(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    detach(&app, &actor, i, Attachment::Design, None).await
}
pub(super) async fn delete_video(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    detach(&app, &actor, i, Attachment::Video, None).await
}
pub(super) async fn delete_photo(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((i, n)): Path<(i64, String)>,
) -> Data {
    detach(&app, &actor, i, Attachment::Photo, Some(n)).await
}

async fn rate(app: &App) -> ApiResult<f64> {
    Ok(app
        .db
        .setting("default_filament_cost")
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(25.))
}
async fn base_cost(app: &App, row: &Value) -> ApiResult<Option<f64>> {
    let grams = number(row, "filament_used_grams");
    let Some(t) = split(string(row, "filament_type"))
        .next()
        .filter(|_| grams > 0.)
    else {
        return Ok(None);
    };
    let cost = match app.db.one("filaments", json!({"type":t})).await? {
        Some(f) => number(&f, "cost_per_kg"),
        None => rate(app).await?,
    };
    Ok(Some(rounded(grams / 1000. * cost, 100.)))
}
fn usage_price(cost: f64, tracked: f64, grams: f64, default_rate: f64) -> f64 {
    rounded(
        cost + (grams - tracked).max(0.) / 1000. * default_rate.max(0.),
        100.,
    )
}
pub(super) async fn costs(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Data {
    actor.require("archives:update_all")?;
    let default = rate(&app).await?;
    let mut tx = app.db.begin().await?;
    let mut rates = HashMap::new();
    for f in tx.list("filaments").await? {
        rates.insert(string(&f, "type").to_owned(), number(&f, "cost_per_kg"));
    }
    let mut costs = HashMap::new();
    let mut by_name = HashMap::new();
    for u in tx.list("spool_usage_history").await? {
        if let Some(i) = u["archive_id"].as_i64() {
            let (cost, tracked) = costs.entry(i).or_insert((0., 0.));
            *cost += number(&u, "cost");
            *tracked += number(&u, "weight_used");
        } else {
            *by_name
                .entry(string(&u, "print_name").to_owned())
                .or_insert(0.) += number(&u, "cost");
        }
    }
    let mut updated = 0;
    for a in tx.list(ARCHIVES).await? {
        if !scoped(&actor, &a) {
            continue;
        }
        let i = id(&a)?;
        let grams = number(&a, "filament_used_grams");
        let cost = if let Some(&(price, tracked)) = costs.get(&i).filter(|(p, _)| *p > 0.) {
            usage_price(price, tracked, grams, default)
        } else if let Some(&price) = by_name.get(string(&a, "print_name")).filter(|p| **p > 0.) {
            rounded(price, 100.)
        } else if let Some(t) = split(string(&a, "filament_type"))
            .next()
            .filter(|_| grams > 0.)
        {
            rounded(
                grams / 1000. * rates.get(t).copied().unwrap_or(default),
                100.,
            )
        } else {
            continue;
        };
        if a["cost"].as_f64() != Some(cost) {
            tx.update(ARCHIVES, i, json!({"cost":cost})).await?;
            updated += 1;
        }
    }
    tx.commit().await?;
    Ok(Json(
        json!({"message":format!("Recalculated costs for {updated} archives"),"updated":updated}),
    ))
}
async fn refresh(app: &App, actor: &Actor, row: &Value, hash_only: bool) -> ApiResult<Value> {
    let i = id(row)?;
    let file = path(app, row, "file_path")?;
    let mut changes = if hash_only {
        let hash = blocking(move || file_hash(&file)).await?;
        json!({"content_hash":hash})
    } else {
        let (meta, _) = blocking(move || model::metadata(&file)).await?;
        let mut data = fields(&meta, model::COLUMNS);
        if let Some(obj) = data.as_object_mut() {
            obj.remove("print_name");
        }
        let usage = app
            .db
            .find("spool_usage_history", json!({"archive_id":i}))
            .await?;
        let price = usage.iter().map(|u| number(u, "cost")).sum::<f64>();
        let weight = usage.iter().map(|u| number(u, "weight_used")).sum::<f64>();
        if price > 0. {
            data["cost"] = json!(usage_price(
                price,
                weight,
                number(&meta, "filament_used_grams"),
                rate(app).await?
            ));
        } else if let Some(cost) = base_cost(app, &meta).await? {
            data["cost"] = json!(cost);
        }
        data["extra_data"] = meta;
        data
    };
    let mut tx = app.db.begin().await?;
    let current = writable(&mut tx, actor, i, "archives:update").await?;
    if current["file_path"] != row["file_path"] || current["content_hash"] != row["content_hash"] {
        return Err(ApiError::conflict("Archive changed during rescan"));
    }
    if let Some(previous) = current["extra_data"].as_object()
        && let Some(o) = changes["extra_data"].as_object_mut()
    {
        for (k, v) in previous {
            o.entry(k).or_insert_with(|| v.clone());
        }
    }
    let updated = tx.update(ARCHIVES, i, changes).await?;
    tx.commit().await?;
    Ok(updated)
}
pub(super) async fn rescan(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    actor.require("archives:update_all")?;
    let row = app.db.get(ARCHIVES, i).await?;
    authorize(&actor, &row, "archives:update")?;
    response(&app, &actor, refresh(&app, &actor, &row, false).await?).await
}
async fn refresh_all(app: &App, actor: &Actor, hash_only: bool) -> Data {
    actor.require("archives:update_all")?;
    let mut filter = json!({"deleted_at":null});
    if hash_only {
        filter["content_hash"] = Value::Null;
    }
    let mut updated = 0;
    let mut errors = vec![];
    for a in app.db.find(ARCHIVES, filter).await? {
        if !scoped(actor, &a) {
            continue;
        }
        match refresh(app,actor,&a,hash_only).await{
            Ok(_)=>updated+=1,
            Err(e)=>errors.push(json!({"id":a["id"],"error":if e.status.is_server_error(){"Failed to process file"}else{&e.detail}}))
        }
    }
    Ok(Json(json!({"updated":updated,"errors":errors})))
}
pub(super) async fn hashes(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Data {
    refresh_all(&app, &actor, true).await
}
pub(super) async fn rescan_all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Data {
    refresh_all(&app, &actor, false).await
}

#[cfg(test)]
mod tests {
    use super::*;
    // A deferred constraint makes commit fail after the old file has moved.
    // Dropping the request at this await must not destroy the only good copy.
    #[tokio::test]
    async fn cancelled_file_commit_preserves_old_artifact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.mp4");
        std::fs::write(&path, b"old").unwrap();
        let db = crate::Db::connect("sqlite::memory:").await.unwrap();
        let mut tx = db.begin().await.unwrap();
        let Tx::Sqlite(c) = &mut tx else {
            unreachable!()
        };
        sqlx::query("CREATE TABLE test_ref(id INTEGER REFERENCES printers(id) DEFERRABLE INITIALLY DEFERRED)").execute(&mut **c).await.unwrap();
        sqlx::query("INSERT INTO test_ref VALUES(999)")
            .execute(&mut **c)
            .await
            .unwrap();
        {
            let mut request = std::pin::pin!(commit_file(tx, Some(&path), None));
            assert!(futures_util::poll!(&mut request).is_pending());
        }
        let _writer = db.begin().await.unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"old");
    }
}
