use super::*;
use axum::{
    body::Body,
    extract::{FromRequest, Multipart, Request, multipart::MultipartError},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use std::io::{Read, Seek};
use tempfile::TempPath;
use tokio::{fs::File, io::AsyncWriteExt};
use tokio_util::io::ReaderStream;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAX_FILE: u64 = 4 * 1024 * 1024 * 1024;
const MAX_BODY: u64 = MAX_FILE + 1024 * 1024;
const MAX_THUMBNAIL: u64 = 16 * 1024 * 1024;

pub(super) fn routes(r: &mut Router) {
    r.post("/printers/{printer_id}/moonraker/upload-gcode", upload);
    r.get("/printers/{printer_id}/files", list);
    r.delete("/printers/{printer_id}/files", delete);
    r.get("/printers/{printer_id}/files/download", download);
    r.get("/printers/{printer_id}/files/gcode", gcode);
    r.get("/printers/{printer_id}/files/plates", plates);
    r.get(
        "/printers/{printer_id}/files/plate-thumbnail/{plate_index}",
        thumbnail,
    );
    r.post("/printers/{printer_id}/files/download-zip", bundle);
    r.get("/printers/{printer_id}/cover", cover);
}
fn invalid() -> ApiError {
    ApiError::coded(400, "invalid_multipart", "Invalid Moonraker upload form.")
}
fn too_large() -> ApiError {
    ApiError::coded(
        413,
        "upload_too_large",
        "Moonraker upload exceeds the size limit.",
    )
}
fn multipart_error(err: MultipartError) -> ApiError {
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
        too_large()
    } else {
        invalid()
    }
}
fn validate_boundary(request: &Request) -> ApiResult<()> {
    if request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .is_some_and(|len| len > MAX_BODY)
    {
        return Err(too_large());
    }
    let mut parts = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(invalid)?
        .split(';');
    if !parts
        .next()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("multipart/form-data"))
    {
        return Err(invalid());
    }
    let value = parts
        .filter_map(|v| v.trim().split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case("boundary"))
        .ok_or_else(invalid)?
        .1;
    let boundary = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value);
    if !(1..=70).contains(&boundary.len())
        || boundary.ends_with(' ')
        || !boundary
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"'()+_,-./:=? ".contains(&b))
    {
        return Err(invalid());
    }
    Ok(())
}
fn filename(name: &str) -> ApiResult<()> {
    if !name.to_ascii_lowercase().ends_with(".gcode")
        || name.len() > 255
        || name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        || name.chars().any(char::is_control)
    {
        return Err(ApiError::coded(
            400,
            "invalid_filename",
            "Moonraker upload requires a single .gcode filename.",
        ));
    }
    Ok(())
}
async fn upload(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    request: Request,
) -> Reply {
    if checked(&app, &actor, key, "printers:files").await?["provider"] != "moonraker" {
        return Err(ApiError::bad("Moonraker printer is not connected"));
    }
    validate_boundary(&request)?;
    let mut multipart = Multipart::from_request(request, &())
        .await
        .map_err(|_| invalid())?;
    let mut start = None;
    let mut file = None;
    while let Some(mut part) = multipart.next_field().await.map_err(multipart_error)? {
        match (part.name(), part.file_name()) {
            (Some("file"), Some(name)) if file.is_none() => {
                filename(name)?;
                let name = name.to_owned();
                let (handle, path) = tempfile::Builder::new()
                    .suffix(".gcode")
                    .tempfile_in(&app.data_dir)?
                    .into_parts();
                let mut output = File::from_std(handle);
                let mut remaining = MAX_FILE;
                while let Some(chunk) = part.chunk().await.map_err(multipart_error)? {
                    remaining = remaining
                        .checked_sub(chunk.len() as u64)
                        .ok_or_else(too_large)?;
                    output.write_all(&chunk).await?;
                }
                output.flush().await?;
                file = Some((path, name));
            }
            (Some("start"), None) if start.is_none() => {
                let mut buf = Vec::new();
                while let Some(chunk) = part.chunk().await.map_err(multipart_error)? {
                    if chunk.len() > 16 - buf.len() {
                        return Err(invalid());
                    }
                    buf.extend_from_slice(&chunk);
                }
                start = Some(match buf.as_slice() {
                    b"true" => true,
                    b"false" => false,
                    _ => {
                        return Err(ApiError::coded(
                            400,
                            "invalid_start",
                            "start must be true or false.",
                        ));
                    }
                });
            }
            _ => return Err(invalid()),
        }
    }
    let (path, name) = file.ok_or_else(invalid)?;
    let start = start.unwrap_or(false);
    if start {
        actor.require("printers:control")?;
    }
    let result = app
        .command(
            key,
            "moonraker/upload-gcode",
            json!({"file_path":path.to_str(),"filename":name,"start":start}),
        )
        .await?;
    if result["success"] != true || result["started"] != start || !result["path"].is_string() {
        return Err(ApiError::coded(
            502,
            "invalid_response",
            "Moonraker did not confirm a safe upload path.",
        ));
    }
    Ok(Json(fields(&result, &["success", "started", "path"])))
}

fn validate_path(path: &str, root: bool) -> ApiResult<()> {
    if root && path == "/" {
        return Ok(());
    }
    if path.contains('\\')
        || path.chars().any(char::is_control)
        || !path.strip_prefix('/').is_some_and(|s| {
            s.split('/')
                .all(|segment| !matches!(segment, "" | "." | ".."))
        })
    {
        return Err(ApiError::bad("Printer file path is invalid."));
    }
    Ok(())
}
async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    checked(&app, &actor, key, "printers:files").await?;
    let path = q.get("path").map_or("/", String::as_str);
    validate_path(path, true)?;
    Ok(Json(app.command(key, "files", json!({"path":path})).await?))
}
async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    checked(&app, &actor, key, "printers:files").await?;
    let path = param(&q, "path")?;
    validate_path(path, false)?;
    Ok(Json(
        app.command(key, "files/delete", json!({"path":path}))
            .await?,
    ))
}
async fn stage(app: &App, key: i64, remote: &str) -> ApiResult<(TempPath, String)> {
    validate_path(remote, false)?;
    let result = app
        .command(key, "files/download", json!({"path":remote}))
        .await?;
    let path = app.file(crate::required(&result, "file_path")?)?;
    let guard = TempPath::try_from_path(path)?;
    let media = result["media_type"]
        .as_str()
        .unwrap_or("application/octet-stream")
        .to_owned();
    Ok((guard, media))
}
fn disposition(name: &str) -> String {
    let ascii = name
        .chars()
        .filter(|c| c.is_ascii() && !c.is_control() && !matches!(c, '"' | '\\'))
        .collect::<String>();
    let fallback = ascii.trim_matches([' ', '.', '_', '-']);
    let fallback = if fallback.is_empty() {
        "download"
    } else {
        fallback
    };
    let encoded = url::form_urlencoded::byte_serialize(name.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}
async fn send(file: File, media: &str, name: Option<&str>) -> ApiResult<Response> {
    let length = file.metadata().await?.len();
    let mut response = Response::new(Body::from_stream(ReaderStream::new(file)));
    let headers = response.headers_mut();
    let safe =
        |s: &str| HeaderValue::from_str(s).map_err(|_| ApiError::bad("Invalid file metadata"));
    headers.insert(header::CONTENT_LENGTH, length.into());
    headers.insert(header::CONTENT_TYPE, safe(media)?);
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(name) = name {
        headers.insert(header::CONTENT_DISPOSITION, safe(&disposition(name))?);
    }
    Ok(response)
}
async fn download(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> ApiResult<Response> {
    checked(&app, &actor, key, "printers:files").await?;
    let path = param(&q, "path")?;
    let (guard, media) = stage(&app, key, path).await?;
    // The open descriptor keeps the bytes alive after unlink, even if a download is cancelled.
    let file = File::open(&guard).await?;
    send(file, &media, path.rsplit('/').next()).await
}
fn invalid_zip<T>(_: T) -> ApiError {
    ApiError::bad("Invalid 3MF file")
}
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ApiError::internal("Printer file processing failed"))?
}
async fn gcode(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> ApiResult<Response> {
    checked(&app, &actor, key, "printers:files").await?;
    let path = param(&q, "path")?;
    let lower = path.to_ascii_lowercase();
    if !lower.ends_with(".gcode") && !lower.ends_with(".3mf") {
        return Err(ApiError::bad("Unsupported file type"));
    }
    let (guard, _) = stage(&app, key, path).await?;
    let file = if lower.ends_with(".gcode") {
        File::open(&guard).await?
    } else {
        blocking(move || {
            let mut archive = ZipArchive::new(std::fs::File::open(guard)?).map_err(invalid_zip)?;
            let entry = archive
                .file_names()
                .flatten()
                .find(|name| name.ends_with(".gcode"))
                .ok_or_else(|| ApiError::not_found("No gcode found in 3MF file"))?
                .into_owned();
            let member = archive.by_name(&entry).map_err(invalid_zip)?;
            if member.size() > MAX_FILE {
                return Err(too_large());
            }
            let mut out = tempfile::tempfile()?;
            if std::io::copy(&mut member.take(MAX_FILE + 1), &mut out)? > MAX_FILE {
                return Err(too_large());
            }
            out.rewind()?;
            Ok(File::from_std(out))
        })
        .await?
    };
    send(file, "text/plain", None).await
}
async fn bundle(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> ApiResult<Response> {
    let printer = checked(&app, &actor, key, "printers:files").await?;
    let paths = input["paths"]
        .as_array()
        .filter(|paths| !paths.is_empty())
        .ok_or_else(|| ApiError::bad("No files specified"))?;
    let mut validated = Vec::new();
    for path in paths {
        let path = path
            .as_str()
            .ok_or_else(|| ApiError::bad("File paths must be a list of strings"))?;
        validate_path(path, false)?;
        validated.push(path);
    }
    let mut writer = ZipWriter::new(tempfile::tempfile()?);
    let mut remaining = MAX_FILE;
    let mut added = 0;
    for path in validated {
        let (guard, _) = match stage(&app, key, path).await {
            Err(e) if printer["provider"] == "bambu" && e.status == StatusCode::NOT_FOUND => {
                continue;
            }
            result => result?,
        };
        let name = path.rsplit('/').next().unwrap_or_default().to_owned();
        (writer, remaining) = blocking(move || {
            let mut file = std::fs::File::open(guard)?;
            let remaining = remaining
                .checked_sub(file.metadata()?.len())
                .ok_or_else(|| ApiError::new(413, "Printer archive is too large"))?;
            writer
                .start_file(
                    name,
                    SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .map_err(|_| ApiError::bad("Invalid or duplicate archive filename"))?;
            std::io::copy(&mut file, &mut writer)?;
            Ok((writer, remaining))
        })
        .await?;
        added += 1;
    }
    if added == 0 {
        return Err(ApiError::not_found("No files could be downloaded"));
    }
    let file = blocking(move || {
        let mut file = writer
            .finish()
            .map_err(|_| ApiError::internal("Failed to finish printer archive"))?;
        file.rewind()?;
        Ok(File::from_std(file))
    })
    .await?;
    send(file, "application/zip", Some("printer-files.zip")).await
}
async fn plates(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    checked(&app, &actor, key, "printers:files").await?;
    let path = param(&q, "path")?;
    validate_path(path, false)?;
    let mut plates = if path.to_ascii_lowercase().ends_with(".3mf") {
        let (guard, _) = stage(&app, key, path).await?;
        blocking(move || crate::library::printer_plates(&guard)).await?
    } else {
        Vec::new()
    };
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("path", path)
        .finish();
    for plate in &mut plates {
        if let Some(obj) = plate.as_object_mut() {
            obj.remove("object_ids");
        }
        plate["thumbnail_url"] = json!(format!(
            "/api/v1/printers/{key}/files/plate-thumbnail/{}?{query}",
            plate["index"]
        ));
    }
    Ok(Json(
        json!({"printer_id":key,"path":path,"filename":path.rsplit('/').next(),"is_multi_plate":plates.len()>1,"plates":plates}),
    ))
}
fn image(path: &std::path::Path, candidates: &[String], fallback: bool) -> ApiResult<Vec<u8>> {
    let mut archive = ZipArchive::new(std::fs::File::open(path)?).map_err(invalid_zip)?;
    let name = candidates
        .iter()
        .find(|name| archive.index_for_name(name).is_some())
        .cloned()
        .or_else(|| {
            if fallback {
                archive
                    .file_names()
                    .flatten()
                    .find(|name| name.starts_with("Metadata/plate_") && name.ends_with(".png"))
                    .map(|name| name.into_owned())
            } else {
                None
            }
        })
        .ok_or_else(|| ApiError::not_found("Plate thumbnail not found"))?;
    let entry = archive.by_name(&name).map_err(invalid_zip)?;
    if entry.size() > MAX_THUMBNAIL {
        return Err(ApiError::bad("Plate thumbnail too large"));
    }
    let mut data = Vec::new();
    entry.take(MAX_THUMBNAIL + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_THUMBNAIL {
        return Err(ApiError::bad("Plate thumbnail too large"));
    }
    Ok(data)
}
fn png(data: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "private, max-age=60"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        data,
    )
        .into_response()
}
async fn thumbnail(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, idx)): Path<(i64, u32)>,
    Query(q): Query<Params>,
) -> ApiResult<Response> {
    checked(&app, &actor, key, "printers:files").await?;
    let (guard, _) = stage(&app, key, param(&q, "path")?).await?;
    Ok(png(blocking(move || {
        image(&guard, &[format!("Metadata/plate_{idx}.png")], false)
    })
    .await?))
}
async fn cover(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> ApiResult<Response> {
    let p = checked(&app, &actor, key, "printers:read").await?;
    let state = app.status(key).await?;
    let plate = state["current_plate_id"].as_u64().unwrap_or(1);
    let mut names = Vec::new();
    if q.get("view").is_some_and(|v| v == "top") {
        names.extend([
            format!("Metadata/top_{plate}.png"),
            "Metadata/top_1.png".into(),
        ]);
    }
    names.extend([
        format!("Metadata/plate_{plate}.png"),
        "Metadata/plate_1.png".into(),
        "Metadata/thumbnail.png".into(),
        format!("Metadata/plate_{plate}_small.png"),
        "Metadata/plate_1_small.png".into(),
        "Thumbnails/thumbnail.png".into(),
        "thumbnail.png".into(),
    ]);
    if let Some(archive) = state["current_archive_id"].as_i64()
        && let Some(row) = app
            .db
            .one("print_archives", json!({"id":archive,"printer_id":key}))
            .await?
        && let Some(path) = row["file_path"].as_str().and_then(|s| app.file(s).ok())
    {
        let candidates = names.clone();
        if let Ok(data) = blocking(move || image(&path, &candidates, true)).await {
            return Ok(png(data));
        }
    }
    let missing = || ApiError::not_found("Cover image not found");
    let title = state["subtask_name"]
        .as_str()
        .filter(|s| !s.is_empty() && !s.contains(['/', '\\']))
        .ok_or_else(missing)?;
    if p["provider"] != "bambu" {
        return Err(missing());
    }
    let mut variants = vec![title.to_owned()];
    if title.contains(' ') {
        variants.push(title.replace(' ', "_"))
    }
    for base in variants {
        let suffixes: &[&str] = if base.ends_with(".3mf") {
            &[""]
        } else {
            &[".gcode.3mf", ".3mf"]
        };
        for suffix in suffixes {
            for dir in ["/", "/cache/", "/model/", "/data/"] {
                let guard = match stage(&app, key, &format!("{dir}{base}{suffix}")).await {
                    Err(e) if e.status == StatusCode::NOT_FOUND => continue,
                    result => result?.0,
                };
                return Ok(png(blocking(move || image(&guard, &names, true)).await?));
            }
        }
    }
    Err(missing())
}
