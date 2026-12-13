use super::*;
mod handles;
pub(super) use handles::{Directory, Upload};
use rustix::fs::FileType;
use tokio::fs;

async fn allowed(app: &App, path: &DiskPath) -> ApiResult<PathBuf> {
    let roots = std::env::var("LAYERCOVE_EXTERNAL_ROOTS")
        .or_else(|_| std::env::var("BAMBUDDY_EXTERNAL_ROOTS"))
        .unwrap_or_default();
    if roots.trim().is_empty() {
        return Err(ApiError::bad(
            "External folders are not enabled on this deployment",
        ));
    }
    if !path.is_absolute() {
        return Err(ApiError::bad("Path must be absolute"));
    }
    let path = fs::canonicalize(path)
        .await
        .map_err(|_| ApiError::bad("External folder is not accessible"))?;
    let data = fs::canonicalize(&app.data_dir).await?;
    if path.starts_with(&data) || data.starts_with(&path) || !fs::metadata(&path).await?.is_dir() {
        return Err(ApiError::bad("Invalid external directory"));
    }
    for raw in roots.split(':').map(str::trim) {
        let dir = DiskPath::new(raw);
        if dir.is_absolute()
            && let Ok(root) = fs::canonicalize(dir).await
            && path.starts_with(root)
        {
            return Ok(path);
        }
    }
    Err(ApiError::bad("Path is not within an allowed external root"))
}
pub(super) async fn root(app: &App, folder: &Value) -> ApiResult<PathBuf> {
    if !external(folder) {
        return Err(ApiError::bad("Not an external folder"));
    }
    let path = DiskPath::new(required(folder, "external_path")?);
    let canonical = allowed(app, path).await?;
    if path != canonical {
        return Err(ApiError::bad("External path has changed"));
    }
    Ok(canonical)
}
pub(super) async fn source(
    app: &App,
    folder: &Value,
    stored: &str,
) -> ApiResult<(Directory, String, std::fs::File)> {
    let dir = root(app, folder).await?;
    let path = DiskPath::new(stored);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|_| path.parent() == Some(&dir))
        .ok_or_else(|| ApiError::not_found("External file not found"))?
        .to_owned();
    blocking(move || {
        let missing = |_| ApiError::not_found("External file not found");
        let parent = Directory::open(&dir).map_err(missing)?;
        let file = parent.file(&name).map_err(missing)?;
        Ok((parent, name, file))
    })
    .await
}
#[derive(Deserialize)]
pub(super) struct Link {
    name: String,
    external_path: String,
    #[serde(default = "yes")]
    readonly: bool,
    #[serde(default)]
    show_hidden: bool,
    parent_id: Option<i64>,
}
pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Link>,
) -> Reply {
    actor.require("settings:update")?;
    check_name(&input.name)?;
    let dir = allowed(&app, DiskPath::new(&input.external_path)).await?;
    if dir.to_str().is_none_or(|s| s.chars().count() > 500) {
        return Err(ApiError::bad("External directory name is too long"));
    }
    let candidate = dir.clone();
    blocking(move || Ok(Directory::open(&candidate)?))
        .await
        .map_err(|_| ApiError::bad("External directory is not readable"))?;
    let mut tx = app.db.begin().await?;
    folders::validate_parent(&mut tx, None, input.parent_id).await?;
    if tx
        .one(FOLDERS, json!({"external_path":dir,"is_external":true}))
        .await?
        .is_some()
    {
        return Err(ApiError::conflict(
            "An external folder already exists for this path",
        ));
    }
    let folder=tx.insert(FOLDERS,json!({"name":input.name,"parent_id":input.parent_id,"is_external":true,
        "external_readonly":input.readonly,"external_show_hidden":input.show_hidden,"external_path":dir})).await?;
    tx.commit().await?;
    folders::one(&app, &actor, folder).await
}

fn scannable(kind: &str) -> bool {
    matches!(
        kind,
        "3mf"
            | "gcode.3mf"
            | "gcode"
            | "stl"
            | "obj"
            | "step"
            | "stp"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "svg"
    )
}
struct ScanFile {
    path: PathBuf,
    fields: Value,
    thumbnail: Option<tempfile::TempPath>,
}

pub(super) async fn scan(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    actor.require("library:upload")?;
    let folder = app.db.get(FOLDERS, fid).await?;
    let root = root(&app, &folder).await?;
    let show_hidden = folder["external_show_hidden"] == true;
    let all = app.db.find(FOLDERS, json!({"is_external":true})).await?;
    let ids = folders::descendants(&all, [fid]);
    let mut existing = HashMap::new();
    for row in app
        .db
        .find(FILES, json!({"is_external":true,"deleted_at":null}))
        .await?
    {
        if row["folder_id"]
            .as_i64()
            .is_some_and(|id| ids.contains(&id))
        {
            let path = PathBuf::from(string(&row, "file_path"));
            if path.starts_with(&root) {
                existing.insert(path, row);
            }
        }
    }
    // Complete the filesystem pass before entering the write transaction.
    // An unreadable directory must never look like an empty successful scan.
    let mut dirs = vec![root.clone()];
    let mut new_files = Vec::new();
    let mut backfill = Vec::new();
    let mut index = 0;
    let mut height = 0;
    while index < dirs.len() {
        let dir = dirs[index].clone();
        let (dir, handle, entries) = blocking(move || {
            let handle = Directory::open(&dir)?;
            let entries = handle.entries()?;
            Ok((dir, std::sync::Arc::new(handle), entries))
        })
        .await?;
        for (name, ty) in entries {
            let path = dir.join(&name);
            if (!show_hidden && name.starts_with('.'))
                || check_name(&name).is_err()
                || path.as_os_str().len() > 500
            {
                continue;
            }
            if ty == FileType::Directory {
                let depth = path
                    .components()
                    .count()
                    .saturating_sub(root.components().count());
                height = height.max(depth);
                if depth > folders::MAX_DEPTH {
                    return Err(ApiError::bad("External folder nesting is too deep"));
                }
                dirs.push(path);
                continue;
            }
            if ty != FileType::RegularFile {
                continue;
            }
            let kind = classify(&name);
            if let Some(row) = existing.remove(&path) {
                if kind == "stl" && row["thumbnail_path"].is_null() {
                    backfill.push(row);
                }
                continue;
            }
            if !scannable(&kind) {
                continue;
            }
            let parent = handle.clone();
            let leaf = name.clone();
            let (file, size) = blocking(move || {
                let file = parent.file(&leaf)?;
                let size = file.metadata()?.len();
                Ok((file, size))
            })
            .await?;
            let (metadata, thumb) = match media::inspect(file, &kind, true).await {
                Ok(v) => v,
                Err(e) if e.status.is_client_error() => (Value::Null, None),
                Err(e) => return Err(e),
            };
            let thumbnail = storage::thumbnail_file(&app, thumb).await?;
            let fields = json!({"filename":name,"file_path":path,"file_type":kind,"file_size":size,"is_external":true,
                "file_metadata":metadata,"thumbnail_path":thumbnail.as_ref().map(|(name,_)|name)});
            new_files.push(ScanFile {
                path,
                fields,
                thumbnail: thumbnail.map(|(_, path)| path),
            });
        }
        index += 1;
    }
    let mut tx = app.db.begin().await?;
    if tx.get(FOLDERS, fid).await? != folder {
        return Err(ApiError::conflict("Folder changed during scan"));
    }
    folders::check_height(&mut tx, Some(fid), height).await?;
    let mut cache = HashMap::from([(root.clone(), fid)]);
    for path in dirs.iter().skip(1) {
        let parent = path
            .parent()
            .and_then(|p| cache.get(p))
            .ok_or_else(|| ApiError::bad("Invalid scan path"))?;
        let row = if let Some(row) = tx
            .one(
                FOLDERS,
                json!({"parent_id":parent,"external_path":path,"is_external":true}),
            )
            .await?
        {
            row
        } else {
            tx.insert(FOLDERS,json!({"name":path.file_name().and_then(|s|s.to_str()),"parent_id":parent,"external_path":path,
                "is_external":true,"external_readonly":folder["external_readonly"],"external_show_hidden":show_hidden})).await?
        };
        cache.insert(path.clone(), id(&row)?);
    }
    let mut thumbnails = Vec::new();
    let mut added = 0;
    for mut item in new_files {
        let parent = item
            .path
            .parent()
            .and_then(|p| cache.get(p))
            .ok_or_else(|| ApiError::bad("Invalid scan path"))?;
        if tx
            .one(FILES, json!({"folder_id":parent,"file_path":item.path}))
            .await?
            .is_some()
        {
            continue;
        }
        item.fields["folder_id"] = json!(parent);
        tx.insert(FILES, item.fields).await?;
        if let Some(thumb) = item.thumbnail {
            thumbnails.push(thumb);
        }
        added += 1;
    }
    let mut removed = Vec::new();
    for (path, row) in existing {
        if blocking(move || Ok(Directory::exists(&path)?)).await? {
            continue;
        }
        if tx
            .delete_where(
                FILES,
                fields(&row, &["id", "file_path", "folder_id", "is_external"]),
            )
            .await?
            == 1
        {
            removed.push(row);
        }
    }
    let mut missing = Vec::new();
    for row in all {
        let path = DiskPath::new(string(&row, "external_path"));
        if ids.contains(&id(&row)?) && path.starts_with(&root) && !cache.contains_key(path) {
            missing.push((path.components().count(), id(&row)?));
        }
    }
    missing.sort_unstable();
    for (_, dir) in missing.into_iter().rev() {
        if tx.one(FILES, json!({"folder_id":dir})).await?.is_none()
            && tx.one(FOLDERS, json!({"parent_id":dir})).await?.is_none()
        {
            tx.delete_where(FOLDERS, json!({"id":dir})).await?;
        }
    }
    for thumb in thumbnails {
        storage::keep(thumb)?;
    }
    tx.commit().await?;
    for row in &removed {
        storage::remove_managed(&app, row).await;
    }
    for row in backfill {
        if app.shutdown.is_cancelled() {
            break;
        }
        if stl::regenerate(&app, &row).await.is_err() {
            tracing::debug!(id=?row["id"],"Skipped external STL thumbnail");
        }
    }
    Ok(Json(
        json!({"status":"success","added":added,"removed":removed.len()}),
    ))
}
