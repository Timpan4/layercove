use super::*;
use axum::{body::Body, extract::Multipart};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use tempfile::{NamedTempFile, TempPath};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

pub(super) const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const FILE_DIR: &str = "archive/library/files";
const THUMB_DIR: &str = "archive/library/thumbnails";

pub(super) async fn directory(app: &App, relative: &str) -> ApiResult<PathBuf> {
    let mut path = fs::canonicalize(&app.data_dir).await?;
    for part in DiskPath::new(relative).components() {
        let std::path::Component::Normal(name) = part else {
            return Err(ApiError::bad("Invalid storage directory"));
        };
        path.push(name);
        match fs::create_dir(&path).await {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if !fs::symlink_metadata(&path).await?.is_dir() {
                    return Err(ApiError::bad("Invalid storage directory"));
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

/// Resolve an authorized library row, including an operator-approved external
/// mount. Callers must check visibility and active status before opening it.
pub async fn source(app: &App, row: &Value) -> ApiResult<PathBuf> {
    if external(row) {
        let fid = row["folder_id"]
            .as_i64()
            .ok_or_else(|| ApiError::bad("Missing external folder"))?;
        let folder = app.db.get(FOLDERS, fid).await?;
        return external::source(app, &folder, string(row, "file_path")).await;
    }
    let path = app.file(required(row, "file_path")?)?;
    if !fs::metadata(&path).await.is_ok_and(|m| m.is_file()) {
        return Err(ApiError::not_found("File not found on disk"));
    }
    Ok(path)
}

// Destructive operations are restricted to managed storage. External originals
// are retained even when a scan, unlink or folder deletion removes their rows.
pub(super) async fn remove_managed(app: &App, row: &Value) {
    for (column, dir) in [("file_path", FILE_DIR), ("thumbnail_path", THUMB_DIR)] {
        if column == "file_path" && external(row) {
            continue;
        }
        let Some(name) = row[column].as_str() else {
            continue;
        };
        let Ok(path) = app.file(name) else { continue };
        let Ok(base) = fs::canonicalize(&app.data_dir).await else {
            continue;
        };
        if path.parent() == Some(base.join(dir).as_path())
            && let Err(e) = fs::remove_file(&path).await
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(file_id=?row["id"],"Unable to remove library file");
        }
    }
}

pub(super) struct Staged {
    pub path: TempPath,
    pub size: u64,
    pub hash: String,
}
pub(super) struct Writer {
    file: fs::File,
    path: TempPath,
    size: u64,
    hash: Sha256,
    limit: u64,
}
impl Writer {
    pub(super) async fn new(app: &App, limit: u64) -> ApiResult<Self> {
        Self::at(&directory(app, FILE_DIR).await?, limit)
    }
    fn at(dir: &DiskPath, limit: u64) -> ApiResult<Self> {
        let (file, path) = NamedTempFile::new_in(dir)?.into_parts();
        Ok(Self {
            file: fs::File::from_std(file),
            path,
            size: 0,
            hash: Sha256::new(),
            limit,
        })
    }
    pub(super) async fn push(&mut self, chunk: &[u8]) -> ApiResult<()> {
        if chunk.len() as u64 > self.limit - self.size {
            return Err(ApiError::new(413, "File too large"));
        }
        self.file.write_all(chunk).await?;
        self.hash.update(chunk);
        self.size += chunk.len() as u64;
        Ok(())
    }
    pub(super) async fn finish(mut self) -> ApiResult<Staged> {
        self.file.flush().await?;
        self.file.sync_all().await?;
        Ok(Staged {
            path: self.path,
            size: self.size,
            hash: hex::encode(self.hash.finalize()),
        })
    }
}

pub(super) async fn stage_copy(path: &DiskPath, dir: &DiskPath) -> ApiResult<Staged> {
    let mut reader = fs::File::open(path).await?;
    let mut writer = Writer::at(dir, MAX_BYTES)?;
    let mut buf = vec![0; 128 * 1024];
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        writer.push(&buf[..n]).await?;
    }
    writer.finish().await
}

pub(super) fn publish(path: TempPath, dest: &DiskPath) -> ApiResult<TempPath> {
    path.persist_noclobber(dest).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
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

pub(super) async fn thumbnail_file(
    app: &App,
    bytes: Option<Vec<u8>>,
) -> ApiResult<Option<(String, TempPath)>> {
    let Some(bytes) = bytes else { return Ok(None) };
    let dir = directory(app, THUMB_DIR).await?;
    let ext = if bytes.starts_with(&[0xff, 0xd8]) {
        "jpg"
    } else {
        "png"
    };
    let name = format!("{}.{}", Uuid::new_v4().simple(), ext);
    let mut w = Writer::at(&dir, MAX_BYTES)?;
    w.push(&bytes).await?;
    let path = publish(w.finish().await?.path, &dir.join(&name))?;
    Ok(Some((format!("{THUMB_DIR}/{name}"), path)))
}

async fn destination(app: &App, folder: &Value, name: &str) -> ApiResult<(PathBuf, String)> {
    check_name(name)?;
    if external(folder) {
        let dir = external::root(app, folder).await?;
        let path = dir.join(name);
        let stored = path
            .to_str()
            .filter(|s| s.chars().count() <= 500)
            .ok_or_else(|| ApiError::bad("Invalid external path"))?
            .to_owned();
        Ok((path, stored))
    } else {
        let mut filename = Uuid::new_v4().simple().to_string();
        if let Some(ext) = DiskPath::new(name)
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() <= 10)
        {
            filename.push('.');
            filename.push_str(&ext.to_ascii_lowercase());
        }
        Ok((
            directory(app, FILE_DIR).await?.join(&filename),
            format!("{FILE_DIR}/{filename}"),
        ))
    }
}

pub(super) async fn folder(app: &App, folder_id: Option<i64>) -> ApiResult<Value> {
    let Some(fid) = folder_id else {
        return Ok(Value::Null);
    };
    let row = app.db.get(FOLDERS, fid).await?;
    if external(&row) && row["external_readonly"] == true {
        return Err(ApiError::forbidden(
            "Cannot upload to a read-only external folder",
        ));
    }
    Ok(row)
}

pub(super) struct Import<'a> {
    pub name: &'a str,
    pub folder_id: Option<i64>,
    pub stl: bool,
    pub makerworld: Option<&'a str>,
}

pub(super) async fn save(
    app: &App,
    actor: &Actor,
    mut file: Staged,
    input: Import<'_>,
) -> ApiResult<(Value, bool)> {
    let name = input.name;
    let kind = classify(name);
    let target = folder(app, input.folder_id).await?;
    let (dest, stored) = destination(app, &target, name).await?;
    let (metadata, thumb) = media::inspect(file.path.to_path_buf(), &kind, input.stl).await?;
    let thumbnail = thumbnail_file(app, thumb).await?;
    if external(&target) {
        file = stage_copy(
            &file.path,
            dest.parent().ok_or_else(|| ApiError::bad("Invalid path"))?,
        )
        .await?;
    }
    let mut tx = app.db.begin().await?;
    if folders::target(&mut tx, input.folder_id).await? != target {
        return Err(ApiError::conflict("Folder changed during upload"));
    }
    if let Some(url) = input.makerworld {
        let existing = tx
            .find(FILES, json!({"source_url":url,"deleted_at":null}))
            .await?
            .into_iter()
            .find(|row| visible(actor, row));
        if let Some(row) = existing {
            return Ok((row, true));
        }
    }
    let duplicate = tx
        .find(FILES, json!({"file_hash":file.hash,"deleted_at":null}))
        .await?
        .into_iter()
        .find(|row| visible(actor, row))
        .map(|r| r["id"].clone());
    let row = json!({"filename":name,"folder_id":input.folder_id,"file_type":kind,"file_size":file.size,
        "file_hash":file.hash,"file_path":stored,"is_external":external(&target),"created_by_id":actor.user_id,
        "thumbnail_path":thumbnail.as_ref().map(|(name,_)|name),"file_metadata":metadata,
        "source_type":input.makerworld.map(|_|"makerworld"),"source_url":input.makerworld});
    let mut row = tx.insert(FILES, row).await?;
    let saved = publish(file.path, &dest)?;
    tx.commit().await?;
    keep(saved)?;
    if let Some((_, thumb)) = thumbnail {
        keep(thumb)?;
    }
    row["duplicate_of"] = json!(duplicate);
    Ok((row, false))
}

async fn multipart(app: &App, mut form: Multipart) -> ApiResult<(String, Staged)> {
    while let Some(mut part) = form.next_field().await? {
        if part.name() != Some("file") {
            continue;
        }
        let filename = part
            .file_name()
            .ok_or_else(|| ApiError::bad("Filename is required"))?
            .to_owned();
        check_name(&filename)?;
        let mut writer = Writer::new(app, MAX_BYTES).await?;
        while let Some(chunk) = part.chunk().await? {
            writer.push(&chunk).await?;
        }
        return Ok((filename, writer.finish().await?));
    }
    Err(ApiError::invalid("File is required"))
}
#[derive(Deserialize)]
pub(super) struct UploadOptions {
    folder_id: Option<i64>,
    #[serde(default = "yes")]
    generate_stl_thumbnails: bool,
    #[serde(default = "yes")]
    preserve_structure: bool,
    #[serde(default)]
    create_folder_from_zip: bool,
}

pub(super) async fn upload(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(opts): Query<UploadOptions>,
    form: Multipart,
) -> Reply {
    actor.require("library:upload")?;
    let (name, file) = multipart(&app, form).await?;
    if classify(&name) == "gcode" {
        return Err(ApiError::bad(
            "Raw .gcode files can't be printed on Bambu printers in network mode. Export a .gcode.3mf ZIP container instead.",
        ));
    }
    let (row, _) = save(
        &app,
        &actor,
        file,
        Import {
            name: &name,
            folder_id: opts.folder_id,
            stl: opts.generate_stl_thumbnails,
            makerworld: None,
        },
    )
    .await?;
    let mut out = fields(
        &row,
        &[
            "id",
            "filename",
            "file_type",
            "file_size",
            "thumbnail_path",
            "duplicate_of",
        ],
    );
    out["metadata"] = row["file_metadata"].clone();
    Ok(Json(out))
}

pub(super) type Archive = zip::ZipArchive<std::fs::File>;
pub(super) fn archive(path: &DiskPath) -> ApiResult<Archive> {
    let zip = Archive::new(std::fs::File::open(path)?)
        .map_err(|_| ApiError::bad("Invalid or corrupted ZIP file"))?;
    crate::package::check_size(&zip, MAX_BYTES)?;
    Ok(zip)
}

struct Entry {
    names: Vec<String>,
    file: Staged,
}
fn unpack(file: Staged, dir: PathBuf) -> ApiResult<(Vec<Entry>, Vec<Value>)> {
    let mut zip = archive(&file.path)?;
    let (mut entries, mut errors) = (Vec::new(), Vec::new());
    let mut remaining = MAX_BYTES;
    let mut buf = vec![0; 128 * 1024];
    for index in 0..zip.len() {
        let mut item = zip
            .by_index(index)
            .map_err(|_| ApiError::bad("Invalid ZIP entry"))?;
        let name = item
            .name()
            .map_err(|_| ApiError::bad("Invalid ZIP filename"))?
            .into_owned();
        if item.is_dir()
            || name.starts_with("__MACOSX")
            || name.rsplit('/').next().is_some_and(|s| s.starts_with('.'))
        {
            continue;
        }
        let names: Vec<_> = name.split('/').map(str::to_owned).collect();
        if item.is_symlink() || names.len() > 64 || names.iter().any(|s| check_name(s).is_err()) {
            errors.push(json!({"filename":name,"error":"Unsafe ZIP entry"}));
            continue;
        }
        let mut out = NamedTempFile::new_in(&dir)?;
        let mut hash = Sha256::new();
        let mut size = 0u64;
        loop {
            let n = item
                .read(&mut buf)
                .map_err(|_| ApiError::bad("Corrupt ZIP data"))?;
            if n == 0 {
                break;
            }
            remaining = remaining
                .checked_sub(n as u64)
                .ok_or_else(|| ApiError::new(413, "ZIP too large"))?;
            size += n as u64;
            out.write_all(&buf[..n])?;
            hash.update(&buf[..n]);
        }
        entries.push(Entry {
            names,
            file: Staged {
                path: out.into_temp_path(),
                size,
                hash: hex::encode(hash.finalize()),
            },
        });
    }
    Ok((entries, errors))
}

pub(super) async fn extract(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(opts): Query<UploadOptions>,
    form: Multipart,
) -> Reply {
    actor.require("library:upload")?;
    let target = folder(&app, opts.folder_id).await?;
    if external(&target) {
        return Err(ApiError::bad(
            "Cannot extract ZIP directly into an external folder",
        ));
    }
    let (name, file) = multipart(&app, form).await?;
    if classify(&name) != "zip" {
        return Err(ApiError::bad("Only ZIP files are supported"));
    }
    let dir = directory(&app, FILE_DIR).await?;
    let (entries, mut errors) = blocking(move || unpack(file, dir)).await?;
    let mut created = 0;
    let mut folders = HashMap::new();
    let mut files = Vec::new();
    for mut entry in entries {
        let filename = entry
            .names
            .pop()
            .ok_or_else(|| ApiError::bad("Missing ZIP filename"))?;
        if !opts.preserve_structure {
            entry.names.clear()
        }
        if opts.create_folder_from_zip {
            entry.names.insert(0, name[..name.len() - 4].to_owned());
        }
        let mut parent = opts.folder_id;
        for part in entry.names {
            let key = (parent, part);
            if let Some(child) = folders.get(&key) {
                parent = Some(*child);
                continue;
            }
            let mut tx = app.db.begin().await?;
            let (child, new) = folders::get_or_create(&mut tx, parent, &key.1).await?;
            tx.commit().await?;
            folders.insert(key, child);
            if new {
                created += 1
            }
            parent = Some(child);
        }
        let input = Import {
            name: &filename,
            folder_id: parent,
            stl: opts.generate_stl_thumbnails,
            makerworld: None,
        };
        match save(&app, &actor, entry.file, input).await {
            Ok((row, _)) => {
                files.push(json!({"filename":filename,"file_id":row["id"],"folder_id":parent}))
            }
            Err(e) if e.status.is_client_error() => {
                errors.push(json!({"filename":filename,"error":e.detail}))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(Json(
        json!({"extracted":files.len(),"folders_created":created,"files":files,"errors":errors}),
    ))
}

pub(super) async fn relocate(
    app: &App,
    row: &Value,
    target: &Value,
) -> ApiResult<Result<(), (&'static str, &'static str)>> {
    let from = if external(row) {
        let Some(fid) = row["folder_id"].as_i64() else {
            return Ok(Err(("source_missing", "Source folder missing")));
        };
        let folder = app.db.get(FOLDERS, fid).await?;
        if folder["external_readonly"] == true {
            return Ok(Err(("source_readonly", "Source folder is read-only")));
        }
        Some(folder)
    } else {
        None
    };
    let Ok(src) = source(app, row).await else {
        return Ok(Err(("source_missing", "Source file missing on disk")));
    };
    let name = string(row, "filename");
    if check_name(name).is_err() {
        return Ok(Err(("invalid_filename", "Invalid filename")));
    }
    let Ok((dest, stored)) = destination(app, target, name).await else {
        return Ok(Err(("target_inaccessible", "Target is unavailable")));
    };
    let dir = dest
        .parent()
        .ok_or_else(|| ApiError::bad("Invalid target"))?;
    let Ok(copy) = stage_copy(&src, dir).await else {
        return Ok(Err(("copy_failed", "Copy failed")));
    };
    let mut tx = app.db.begin().await?;
    let fid = id(row)?;
    if tx.get(FILES, fid).await? != *row
        || folders::target(&mut tx, target["id"].as_i64()).await? != *target
    {
        return Ok(Err(("changed", "File or target changed during move")));
    }
    if let Some(folder) = from
        && tx.get(FOLDERS, id(&folder)?).await? != folder
    {
        return Ok(Err(("changed", "Source changed during move")));
    }
    let copy_path = match publish(copy.path, &dest) {
        Ok(path) => path,
        Err(e) if e.status == StatusCode::CONFLICT => {
            return Ok(Err((
                "name_collision",
                "A file with this name already exists",
            )));
        }
        Err(_) => return Ok(Err(("copy_failed", "Cannot write destination file"))),
    };
    tx.update(FILES,fid,json!({"folder_id":target["id"],"is_external":external(target),"file_path":stored,"file_size":copy.size,"file_hash":copy.hash})).await?;
    tx.commit().await?;
    keep(copy_path)?;
    if let Err(e) = fs::remove_file(src).await
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(fid, "Could not remove source after file move");
    }
    Ok(Ok(()))
}

pub(super) async fn stream(
    path: &DiskPath,
    mime: &str,
    download_name: Option<&str>,
) -> ApiResult<Response> {
    let file = fs::File::open(path)
        .await
        .map_err(|_| ApiError::not_found("File not found on disk"))?;
    let length = file.metadata().await?.len();
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, length)
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    if let Some(name) = download_name {
        check_name(name)?;
        let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
        response = response.header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename*=UTF-8''{}",
                encoded.replace('+', "%20")
            ),
        );
    }
    response
        .body(Body::from_stream(ReaderStream::with_capacity(
            file,
            128 * 1024,
        )))
        .map_err(|_| ApiError::bad("Invalid filename"))
}

async fn send(app: &App, row: &Value) -> ApiResult<Response> {
    stream(
        &source(app, row).await?,
        "application/octet-stream",
        Some(string(row, "filename")),
    )
    .await
}
pub(super) async fn download(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> ApiResult<Response> {
    send(&app, &read_file(&app, &actor, fid).await?).await
}

pub(super) async fn token(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    read_file(&app, &actor, fid).await?;
    let token = crate::auth::slicer_download_token(&app, "library", fid).await?;
    Ok(Json(json!({"token":token})))
}
pub(super) async fn token_download(
    Extension(app): Extension<App>,
    Path((fid, token, _)): Path<(i64, String, String)>,
) -> ApiResult<Response> {
    crate::auth::consume_slicer_download(&app, "library", fid, &token)
        .await
        .map_err(|err| {
            if err.status == StatusCode::UNAUTHORIZED {
                ApiError::forbidden("Invalid or expired download token")
            } else {
                err
            }
        })?;
    let row = app.db.get(FILES, fid).await?;
    if !active(&row) {
        return Err(ApiError::not_found("File not found"));
    }
    send(&app, &row).await
}
pub(super) async fn thumbnail(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> ApiResult<Response> {
    let row = read_file(&app, &actor, fid).await?;
    let name = row["thumbnail_path"]
        .as_str()
        .ok_or_else(|| ApiError::not_found("Thumbnail not found"))?;
    let path = app.file(name)?;
    let mime = match classify(name).as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "image/png",
    };
    stream(&path, mime, None).await
}
