use super::*;
use axum::{
    body::Body,
    extract::Multipart,
    http::header,
    response::{IntoResponse, Response},
};
use std::{
    io::ErrorKind,
    path::{Path as DiskPath, PathBuf},
};
use tempfile::{NamedTempFile, TempPath};
use tokio::{fs, io::AsyncWriteExt};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

pub(super) const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const ATTACHMENTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "ico", "pdf", "doc", "docx", "xls", "xlsx",
    "ppt", "pptx", "odt", "ods", "odp", "txt", "rtf", "csv", "md", "stl", "obj", "3mf", "step",
    "stp", "iges", "igs", "f3d", "scad", "zip", "rar", "7z", "tar", "gz", "py", "sh", "cfg",
    "conf", "gcode", "ini", "json", "xml", "yaml", "yml",
];

pub(super) fn extension(name: &str) -> String {
    DiskPath::new(name)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub(super) fn image_type(ext: &str) -> Option<&'static str> {
    match ext {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

pub(super) fn validate_name(name: &str) -> ApiResult<()> {
    if name.is_empty()
        || matches!(name, "." | "..")
        || name.contains(['/', '\\', '\0'])
        || name.chars().any(char::is_control)
    {
        return Err(ApiError::bad("Invalid filename"));
    }
    Ok(())
}

// Descend one component at a time. Never follow an existing symlink under
// the managed data directory when creating a folder or opening a file.
pub(super) async fn directory(app: &App, relative: &str, create: bool) -> ApiResult<PathBuf> {
    let mut path = fs::canonicalize(&app.data_dir).await?;
    for name in relative.split('/') {
        validate_name(name)?;
        path.push(name);
        if create
            && let Err(e) = fs::create_dir(&path).await
            && e.kind() != ErrorKind::AlreadyExists
        {
            return Err(e.into());
        }
        match fs::symlink_metadata(&path).await {
            Ok(m) if m.is_dir() => (),
            Ok(_) => return Err(ApiError::bad("Invalid storage directory")),
            Err(e) if e.kind() == ErrorKind::NotFound && !create => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

async fn dir(app: &App, pid: i64, create: bool) -> ApiResult<PathBuf> {
    directory(app, &format!("archive/projects/{pid}/attachments"), create).await
}

pub(super) async fn stage(
    mut multipart: Multipart,
    dir: &DiskPath,
    check: fn(&str) -> ApiResult<()>,
) -> ApiResult<(TempPath, String, u64)> {
    while let Some(mut field) = multipart.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }
        let name = field
            .file_name()
            .filter(|n| !n.is_empty())
            .ok_or_else(|| ApiError::bad("No filename provided"))?
            .to_owned();
        check(&extension(&name))?;
        let (file, path) = NamedTempFile::new_in(dir)?.into_parts();
        let mut file = fs::File::from_std(file);
        let mut size = 0;
        while let Some(chunk) = field.chunk().await? {
            if chunk.len() as u64 > MAX_BYTES - size {
                return Err(ApiError::new(413, "File too large"));
            }
            file.write_all(&chunk).await?;
            size += chunk.len() as u64;
        }
        file.flush().await?;
        return Ok((path, name, size));
    }
    Err(ApiError::invalid("File is required"))
}

fn attachment_ext(ext: &str) -> ApiResult<()> {
    if !ATTACHMENTS.contains(&ext) {
        let ext = if ext.is_empty() {
            String::new()
        } else {
            format!(".{ext}")
        };
        return Err(ApiError::bad(format!(
            "File type '{ext}' not supported. Allowed: images, PDFs, documents, STL, 3MF, archives."
        )));
    }
    Ok(())
}
fn cover_ext(ext: &str) -> ApiResult<()> {
    image_type(ext).ok_or_else(|| {
        ApiError::bad("Cover image must be one of ['.gif', '.jpeg', '.jpg', '.png', '.webp']")
    })?;
    Ok(())
}

pub(super) fn publish(path: TempPath, dest: &DiskPath) -> ApiResult<TempPath> {
    path.persist_noclobber(dest).map_err(|e| {
        if e.error.kind() == ErrorKind::AlreadyExists {
            ApiError::conflict("A file with this name already exists")
        } else {
            ApiError::from(e.error)
        }
    })?;
    Ok(TempPath::try_from_path(dest)?)
}
pub(super) fn keep(path: TempPath) -> ApiResult<()> {
    path.keep().map_err(|e| ApiError::from(e.error))?;
    Ok(())
}

pub(super) async fn upload(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    multipart: Multipart,
) -> Reply {
    save(&app, &actor, pid, multipart, false).await
}
pub(super) async fn upload_cover(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    multipart: Multipart,
) -> Reply {
    save(&app, &actor, pid, multipart, true).await
}

async fn save(app: &App, actor: &Actor, pid: i64, multipart: Multipart, cover: bool) -> Reply {
    actor.require("projects:update")?;
    project(app, pid).await?;
    let dir = dir(app, pid, true).await?;
    let (path, name, size) = stage(
        multipart,
        &dir,
        if cover { cover_ext } else { attachment_ext },
    )
    .await?;
    let prefix = if cover { "cover_" } else { "" };
    let filename = format!("{prefix}{}.{}", Uuid::new_v4().simple(), extension(&name));
    let published = publish(path, &dir.join(&filename))?;
    // Read-modify-write the latest metadata only after the upload finishes.
    let mut tx = app.db.begin().await?;
    let mut p = current(&mut tx, pid).await?;
    let response = if cover {
        tx.update(PROJECTS, pid, json!({"cover_image_filename":filename}))
            .await?;
        json!({"status":"success","filename":filename,"size":size})
    } else {
        let mut list = attachments(&mut p)?;
        list.push(
            json!({"filename":filename,"original_name":name,"size":size,"uploaded_at":now()}),
        );
        let updated = tx
            .update(PROJECTS, pid, json!({"attachments":list}))
            .await?;
        json!({"status":"success","filename":filename,"original_name":name,"attachments":updated["attachments"]})
    };
    tx.commit().await?;
    keep(published)?;
    if cover && let Some(old) = p["cover_image_filename"].as_str() {
        remove(&dir, old).await;
    }
    Ok(Json(response))
}

fn attachments(project: &mut Value) -> ApiResult<Vec<Value>> {
    match project["attachments"].take() {
        Value::Array(items) => Ok(items),
        Value::Null => Ok(Vec::new()),
        _ => Err(ApiError::internal("Invalid attachment metadata")),
    }
}

async fn remove(dir: &DiskPath, name: &str) {
    if validate_name(name).is_ok()
        && let Err(e) = fs::remove_file(dir.join(name)).await
        && e.kind() != ErrorKind::NotFound
    {
        tracing::warn!("Failed to remove project file");
    }
}

pub(super) fn disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && !matches!(c, '"' | '\\' | '/') || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

pub(super) async fn stream(file: fs::File, mime: &str, name: Option<&str>) -> ApiResult<Response> {
    let length = file.metadata().await?.len();
    let body = Body::from_stream(ReaderStream::new(file));
    let mut response = (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        body,
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_LENGTH, length.into());
    if let Some(name) = name {
        response.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            disposition(name)
                .parse()
                .map_err(|_| ApiError::bad("Invalid filename"))?,
        );
    }
    Ok(response)
}

async fn open(app: &App, pid: i64, name: &str) -> ApiResult<Option<fs::File>> {
    validate_name(name)?;
    let path = dir(app, pid, false).await?.join(name);
    match fs::symlink_metadata(&path).await {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(meta) if !meta.is_file() => return Err(ApiError::bad("Invalid filename")),
        _ => (),
    }
    match fs::File::open(path).await {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub(super) async fn download(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, name)): Path<(i64, String)>,
) -> ApiResult<Response> {
    actor.require("projects:read")?;
    validate_name(&name)?;
    let mut p = project(&app, pid).await?;
    let item = attachments(&mut p)?
        .into_iter()
        .find(|a| a["filename"] == name)
        .ok_or_else(|| ApiError::not_found("Attachment not found"))?;
    let f = open(&app, pid, &name)
        .await?
        .ok_or_else(|| ApiError::not_found("Attachment file not found"))?;
    stream(
        f,
        "application/octet-stream",
        Some(item["original_name"].as_str().unwrap_or(&name)),
    )
    .await
}

pub(super) async fn cover(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> ApiResult<Response> {
    actor.require("projects:read")?;
    let p = project(&app, pid).await?;
    let name = p["cover_image_filename"]
        .as_str()
        .ok_or_else(|| ApiError::not_found("No cover image set"))?;
    let Some(f) = open(&app, pid, name).await? else {
        app.db
            .update_where(
                PROJECTS,
                json!({"id":pid,"cover_image_filename":name}),
                json!({"cover_image_filename":null}),
            )
            .await?;
        return Err(ApiError::not_found("Cover image file not found"));
    };
    stream(
        f,
        image_type(&extension(name)).unwrap_or("application/octet-stream"),
        None,
    )
    .await
}

pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, name)): Path<(i64, String)>,
) -> Reply {
    actor.require("projects:update")?;
    validate_name(&name)?;
    let dir = dir(&app, pid, false).await?;
    let mut tx = app.db.begin().await?;
    let mut p = current(&mut tx, pid).await?;
    let mut list = attachments(&mut p)?;
    let count = list.len();
    list.retain(|a| a["filename"] != name);
    if list.len() == count {
        return Err(ApiError::not_found("Attachment not found"));
    }
    let updated = tx
        .update(
            PROJECTS,
            pid,
            json!({"attachments":(!list.is_empty()).then_some(list)}),
        )
        .await?;
    tx.commit().await?;
    remove(&dir, &name).await;
    Ok(Json(
        json!({"status":"success","message":"Attachment deleted","attachments":updated["attachments"]}),
    ))
}

pub(super) async fn delete_cover(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    actor.require("projects:update")?;
    let dir = dir(&app, pid, false).await?;
    let mut tx = app.db.begin().await?;
    let p = current(&mut tx, pid).await?;
    if let Some(old) = p["cover_image_filename"].as_str() {
        tx.update(PROJECTS, pid, json!({"cover_image_filename":null}))
            .await?;
        tx.commit().await?;
        remove(&dir, old).await;
    }
    Ok(Json(json!({"status":"success"})))
}
