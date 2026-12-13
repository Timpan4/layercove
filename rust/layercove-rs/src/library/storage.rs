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
pub(super) async fn source(app: &App, row: &Value) -> ApiResult<std::fs::File> {
    if external(row) {
        let fid = row["folder_id"]
            .as_i64()
            .ok_or_else(|| ApiError::bad("Missing external folder"))?;
        let folder = app.db.get(FOLDERS, fid).await?;
        return Ok(external::source(app, &folder, string(row, "file_path"))
            .await?
            .2);
    }
    let path = app.file(required(row, "file_path")?)?;
    if !fs::metadata(&path).await.is_ok_and(|m| m.is_file()) {
        return Err(ApiError::not_found("File not found on disk"));
    }
    Ok(fs::File::open(path).await?.into_std().await)
}

/// Keep a private copy for queue consumers that require a stable pathname.
pub async fn snapshot(app: &App, row: &Value) -> ApiResult<TempPath> {
    let file = source(app, row).await?;
    let dir = directory(app, FILE_DIR).await?;
    let ext = classify(required(row, "filename")?);
    check_name(&ext)?;
    blocking(move || {
        let mut out = tempfile::Builder::new()
            .suffix(&format!(".{ext}"))
            .tempfile_in(dir)?;
        if std::io::copy(&mut file.take(MAX_BYTES + 1), &mut out)? > MAX_BYTES {
            return Err(ApiError::new(413, "File too large"));
        }
        Ok(out.into_temp_path())
    })
    .await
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

pub(super) async fn stage_copy(mut reader: fs::File, dir: &DiskPath) -> ApiResult<Staged> {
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

enum Publication {
    Managed(TempPath, PathBuf),
    External(external::Upload),
}

impl Publication {
    async fn prepare(path: TempPath, dest: PathBuf, external: bool) -> ApiResult<Self> {
        if !external {
            return Ok(Self::Managed(path, dest));
        }
        blocking(move || {
            let parent = dest
                .parent()
                .ok_or_else(|| ApiError::bad("Invalid target"))?;
            Ok(Self::External(external::Upload::stage(
                parent,
                std::fs::File::open(path)?,
            )?))
        })
        .await
    }
    fn finish(self, name: &str) -> ApiResult<()> {
        match self {
            Self::Managed(path, dest) => keep(publish(path, &dest)?),
            Self::External(upload) => upload.publish(name),
        }
    }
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
    file: Staged,
    input: Import<'_>,
) -> ApiResult<(Value, bool)> {
    let name = input.name;
    let kind = classify(name);
    let target = folder(app, input.folder_id).await?;
    let (dest, stored) = destination(app, &target, name).await?;
    let (metadata, thumb) = media::inspect(
        fs::File::open(&file.path).await?.into_std().await,
        &kind,
        input.stl,
    )
    .await?;
    let thumbnail = thumbnail_file(app, thumb).await?;
    let publication = Publication::prepare(file.path, dest, external(&target)).await?;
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
    publication.finish(name)?;
    // After COMMIT is submitted even cancellation or a lost response may
    // mean success. Retain published files on that ambiguous boundary.
    if let Some((_, thumb)) = thumbnail {
        keep(thumb)?;
    }
    tx.commit().await?;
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
pub(super) fn archive(file: std::fs::File) -> ApiResult<Archive> {
    let zip = Archive::new(file).map_err(|_| ApiError::bad("Invalid or corrupted ZIP file"))?;
    crate::package::check_size(&zip, MAX_BYTES)?;
    Ok(zip)
}

struct Entry {
    names: Vec<String>,
    file: Staged,
}
fn unpack(file: Staged, dir: PathBuf) -> ApiResult<(Vec<Entry>, Vec<Value>)> {
    let mut zip = archive(std::fs::File::open(&file.path)?)?;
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
        if item.is_symlink()
            || names.len() > folders::MAX_DEPTH
            || names.iter().any(|s| check_name(s).is_err())
        {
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
    let height = entries
        .iter()
        .map(|e| {
            if opts.preserve_structure {
                e.names.len() - 1
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0)
        + usize::from(opts.create_folder_from_zip && !entries.is_empty());
    let mut tx = app.db.begin().await?;
    folders::check_height(&mut tx, opts.folder_id, height).await?;
    let mut prepared = Vec::new();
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
            let (child, new) = folders::get_or_create(&mut tx, parent, &key.1).await?;
            folders.insert(key, child);
            if new {
                created += 1
            }
            parent = Some(child);
        }
        prepared.push((filename, parent, entry.file));
    }
    tx.commit().await?;
    for (filename, parent, file) in prepared {
        let input = Import {
            name: &filename,
            folder_id: parent,
            stl: opts.generate_stl_thumbnails,
            makerworld: None,
        };
        match save(&app, &actor, file, input).await {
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
    let (src, original) = if let Some(folder) = &from {
        let Ok((dir, leaf, file)) = external::source(app, folder, string(row, "file_path")).await
        else {
            return Ok(Err(("source_missing", "Source file missing on disk")));
        };
        (file.try_clone()?, Some((dir, leaf, file)))
    } else {
        let Ok(file) = source(app, row).await else {
            return Ok(Err(("source_missing", "Source file missing on disk")));
        };
        (file, None)
    };
    let name = string(row, "filename");
    if check_name(name).is_err() {
        return Ok(Err(("invalid_filename", "Invalid filename")));
    }
    let Ok((dest, stored)) = destination(app, target, name).await else {
        return Ok(Err(("target_inaccessible", "Target is unavailable")));
    };
    let dir = directory(app, FILE_DIR).await?;
    let Ok(copy) = stage_copy(fs::File::from_std(src), &dir).await else {
        return Ok(Err(("copy_failed", "Copy failed")));
    };
    let Ok(publication) = Publication::prepare(copy.path, dest, external(target)).await else {
        return Ok(Err(("copy_failed", "Cannot stage destination file")));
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
    tx.update(FILES,fid,json!({"folder_id":target["id"],"is_external":external(target),"file_path":stored,"file_size":copy.size,"file_hash":copy.hash})).await?;
    match publication.finish(name) {
        Ok(()) => (),
        Err(e) if e.status == StatusCode::CONFLICT => {
            return Ok(Err((
                "name_collision",
                "A file with this name already exists",
            )));
        }
        Err(_) => return Ok(Err(("copy_failed", "Cannot write destination file"))),
    };

    tx.commit().await?;
    let removed = if let Some((dir, leaf, file)) = original {
        blocking(move || Ok(dir.remove(&leaf, &file)?)).await
    } else {
        fs::remove_file(app.file(required(row, "file_path")?)?)
            .await
            .map_err(ApiError::from)
    };
    if removed.is_err() {
        tracing::warn!(fid, "Could not remove source after file move");
    }
    Ok(Ok(()))
}

pub(super) async fn stream(
    file: std::fs::File,
    mime: &str,
    download_name: Option<&str>,
) -> ApiResult<Response> {
    let file = fs::File::from_std(file);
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
        source(app, row).await?,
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
    let file = fs::File::open(path)
        .await
        .map_err(|_| ApiError::not_found("File not found on disk"))?;
    stream(file.into_std().await, mime, None).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Server;
    use futures_util::task::{ArcWake, waker};
    use std::{sync::Arc, task::Context};

    struct Signal(tokio::sync::Notify);
    impl ArcWake for Signal {
        fn wake_by_ref(this: &Arc<Self>) {
            this.0.notify_one();
        }
    }

    // Stop polling the request as soon as another connection sees the commit.
    // The database worker can finish while the caller has yet to resume.
    async fn cancel_at_commit<T>(
        app: &App,
        request: impl Future<Output = ApiResult<T>>,
        column: &str,
    ) -> Value {
        let signal = Arc::new(Signal(tokio::sync::Notify::new()));
        let waker = waker(signal.clone());
        let mut request = Box::pin(request);
        loop {
            let poll = request.as_mut().poll(&mut Context::from_waker(&waker));
            let done = poll.is_ready();
            if let std::task::Poll::Ready(result) = poll {
                result.unwrap();
            } else {
                signal.0.notified().await;
            }
            if let Some(row) = app
                .db
                .list(FILES)
                .await
                .unwrap()
                .into_iter()
                .find(|r| !r[column].is_null())
            {
                return row;
            }
            assert!(!done, "request completed without publishing {column}");
        }
    }

    async fn upload(app: &App, stl: bool) -> ApiResult<(Value, bool)> {
        let actor = Actor {
            user_id: None,
            username: None,
            api_key_id: None,
            printer_ids: None,
            is_admin: true,
            auth_enabled: false,
            permissions: HashSet::new(),
        };
        let mut writer = Writer::new(app, MAX_BYTES).await?;
        writer.push(b"solid cube\nfacet normal 0 0 1\n outer loop\n  vertex 0 0 0\n  vertex 1 0 0\n  vertex 1 1 0\n endloop\nendfacet\nendsolid cube\n").await?;
        save(
            app,
            &actor,
            writer.finish().await?,
            Import {
                name: "part.stl",
                folder_id: None,
                stl,
                makerworld: None,
            },
        )
        .await
    }

    #[tokio::test]
    async fn cancelled_upload_keeps_committed_files() {
        let s = Server::start().await;
        let row = cancel_at_commit(&s.app, upload(&s.app, true), "file_path").await;
        for column in ["file_path", "thumbnail_path"] {
            assert!(
                s.app.file(row[column].as_str().unwrap()).unwrap().is_file(),
                "{column}"
            );
        }
    }

    #[tokio::test]
    async fn cancelled_regeneration_keeps_committed_thumbnail() {
        let s = Server::start().await;
        let (row, _) = upload(&s.app, false).await.unwrap();
        let saved = cancel_at_commit(&s.app, stl::regenerate(&s.app, &row), "thumbnail_path").await;
        assert!(
            s.app
                .file(saved["thumbnail_path"].as_str().unwrap())
                .unwrap()
                .is_file()
        );
    }
}
