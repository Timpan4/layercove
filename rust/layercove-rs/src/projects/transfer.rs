use super::*;
use axum::{
    extract::Multipart,
    response::{IntoResponse, Response},
};
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    path::{Path as DiskPath, PathBuf},
};
use tempfile::{NamedTempFile, TempPath};
use tokio::{fs, task};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const LIBRARY: &str = "archive/library";
const FOLDERS: &str = "library_folders";
const FILES: &str = "library_files";
// Same expansion and metadata limits as the other archive readers.
const MAX_METADATA: u64 = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 65_535;

#[derive(Deserialize)]
pub(super) struct Format {
    format: Option<String>,
}

fn relative(name: &str) -> ApiResult<()> {
    for part in name.split('/') {
        files::validate_name(part)?;
    }
    Ok(())
}

fn source(root: &DiskPath, stored: &str) -> ApiResult<PathBuf> {
    // Older rows are relative to the library. Newer rows include archive/library.
    if DiskPath::new(stored).is_absolute() {
        return Ok(PathBuf::from(stored));
    }
    let name = stored.strip_prefix("archive/library/").unwrap_or(stored);
    relative(name)?;
    Ok(root.join(name))
}

pub(super) async fn export(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(format): Query<Format>,
) -> ApiResult<Response> {
    actor.require("projects:read")?;
    let p = project(&app, pid).await?;
    let mut data = fields(&p, EXPORT_FIELDS);
    data["bom_items"] = Value::Array(
        bom::items(&app, pid)
            .await?
            .iter()
            .map(|row| fields(row, bom::EXPORT))
            .collect(),
    );
    let json_only = format.format.as_deref() == Some("json");
    let mut folders = app.db.find(FOLDERS, json!({"project_id":pid})).await?;
    folders.sort_by(|a, b| text(a, "name").cmp(text(b, "name")));
    let root = files::directory(&app, LIBRARY, false).await?;
    let mut entries = Vec::new();
    let mut linked = Vec::new();
    for folder in folders {
        let name = text(&folder, "name");
        files::validate_name(name)?;
        let mut rows = app
            .db
            .find(FILES, json!({"folder_id":folder["id"],"deleted_at":null}))
            .await?;
        rows.sort_by(|a, b| text(a, "filename").cmp(text(b, "filename")));
        let mut metadata = Vec::new();
        for row in rows {
            metadata.push(fields(&row, &["filename", "file_type", "notes"]));
            if json_only || row["is_external"] == true {
                continue;
            }
            let file = text(&row, "filename");
            relative(file)?;
            let path = source(&root, required(&row, "file_path")?)?;
            entries.push((path, format!("files/{name}/{file}")));
            if let Some(thumb) = row["thumbnail_path"].as_str().filter(|s| !s.is_empty()) {
                entries.push((
                    source(&root, thumb)?,
                    format!("files/{name}/.thumbnails/{file}.png"),
                ));
            }
        }
        linked.push(json!({"name":name,"files":metadata}));
    }
    data["linked_folders"] = Value::Array(linked);
    if json_only {
        return Ok(Json(data).into_response());
    }
    let safe: String = text(&p, "name")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_ ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = format!("{}_{}.zip", safe, chrono::Local::now().format("%Y-%m-%d"));
    let archive = task::spawn_blocking(move || write_zip(&root, &data, entries))
        .await
        .map_err(|_| ApiError::internal("Project export failed"))??;
    files::stream(
        fs::File::from_std(archive),
        "application/zip",
        Some(&filename),
    )
    .await
}

fn write_zip(root: &DiskPath, data: &Value, entries: Vec<(PathBuf, String)>) -> ApiResult<File> {
    let mut zip = ZipWriter::new(tempfile::tempfile()?);
    let error = |_| ApiError::internal("Could not write project archive");
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("project.json", options).map_err(error)?;
    zip.write_all(&serde_json::to_vec_pretty(data)?)?;
    let mut seen = HashSet::new();
    for (path, name) in entries {
        let path = match path.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if !path.starts_with(root) || !path.is_file() {
            continue;
        }
        if !seen.insert(name.clone()) {
            return Err(ApiError::conflict("Duplicate filename in project export"));
        }
        let mut file = File::open(path)?;
        zip.start_file(name, options).map_err(error)?;
        io::copy(&mut file, &mut zip)?;
    }
    let mut archive = zip.finish().map_err(error)?;
    archive.rewind()?;
    Ok(archive)
}

struct Entry {
    folder: String,
    name: String,
    path: TempPath,
    size: u64,
}

fn metadata(reader: impl Read) -> ApiResult<Value> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_METADATA + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ApiError::bad("Invalid project metadata"))?;
    if bytes.len() as u64 > MAX_METADATA {
        return Err(ApiError::new(413, "Project metadata too large"));
    }
    serde_json::from_slice(&bytes).map_err(|_| ApiError::bad("Invalid JSON file"))
}

fn list<'a>(data: &'a Value, key: &str) -> ApiResult<&'a [Value]> {
    match data.get(key) {
        None => Ok(&[]),
        Some(Value::Array(rows)) => Ok(rows),
        _ => Err(ApiError::invalid(format!("Invalid {key}"))),
    }
}

fn folder_names(data: &Value) -> ApiResult<Vec<&str>> {
    let mut names = Vec::new();
    for row in list(data, "linked_folders")? {
        let name = required(row, "name")?;
        files::validate_name(name)?;
        names.push(name);
    }
    Ok(names)
}

fn read_upload(
    actor: &Actor,
    path: TempPath,
    zip: bool,
    root: &DiskPath,
) -> ApiResult<(Value, Vec<Entry>)> {
    let file = File::open(&path)?;
    if !zip {
        return Ok((metadata(file)?, Vec::new()));
    }
    let invalid = |_| ApiError::bad("Invalid ZIP file");
    let mut zip = ZipArchive::new(file).map_err(invalid)?;
    if zip.len() > MAX_ENTRIES {
        return Err(ApiError::new(413, "Too many ZIP entries"));
    }
    let data = metadata(
        zip.by_name("project.json")
            .map_err(|_| ApiError::bad("ZIP must contain project.json"))?,
    )?;
    let names: HashSet<_> = folder_names(&data)?.into_iter().collect();
    if !names.is_empty() {
        actor.require("library:upload")?;
    }
    let mut entries = Vec::new();
    let mut remaining = files::MAX_BYTES;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(invalid)?;
        if entry.is_dir() {
            continue;
        }
        let entry_name = entry.name().map_err(invalid)?;
        let Some((folder, name)) = entry_name
            .strip_prefix("files/")
            .and_then(|s| s.split_once('/'))
        else {
            continue;
        };
        if !names.contains(folder) {
            continue;
        }
        relative(name)?;
        if name.split('/').any(|part| part == ".thumbnails") {
            continue;
        }
        let (folder, name) = (folder.to_owned(), name.to_owned());
        if entry.size() > remaining {
            return Err(ApiError::new(413, "Project archive too large"));
        }
        let mut out = NamedTempFile::new_in(root)?;
        let size = io::copy(&mut entry.by_ref().take(remaining + 1), &mut out)
            .map_err(|_| ApiError::bad("Invalid ZIP entry"))?;
        if size > remaining {
            return Err(ApiError::new(413, "Project archive too large"));
        }
        remaining -= size;
        entries.push(Entry {
            folder,
            name,
            path: out.into_temp_path(),
            size,
        });
    }
    Ok((data, entries))
}

pub(super) async fn import(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(data): Json<Value>,
) -> Reply {
    actor.require("projects:create")?;
    save(&app, &actor, data, Vec::new(), false).await
}

pub(super) async fn import_file(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    multipart: Multipart,
) -> Reply {
    actor.require("projects:create")?;
    let root = fs::canonicalize(&app.data_dir).await?;
    let (path, name, _) = files::stage(multipart, &root, |ext| match ext {
        "json" | "zip" => Ok(()),
        _ => Err(ApiError::bad("File must be .zip or .json")),
    })
    .await?;
    let caller = actor.clone();
    let (data, entries) = task::spawn_blocking(move || {
        read_upload(&caller, path, files::extension(&name) == "zip", &root)
    })
    .await
    .map_err(|_| ApiError::internal("Project import failed"))??;
    save(&app, &actor, data, entries, true).await
}

fn file_type(name: &str) -> &'static str {
    match files::extension(name).as_str() {
        "stl" | "3mf" | "obj" => "model",
        "gcode" => "gcode",
        ext if files::image_type(ext).is_some() => "image",
        _ => "other",
    }
}

async fn save(app: &App, actor: &Actor, data: Value, entries: Vec<Entry>, uploaded: bool) -> Reply {
    if !data.is_object() {
        return Err(ApiError::invalid("Expected a JSON object"));
    }
    let mut values = fields(&data, EXPORT_FIELDS);
    if uploaded && values.get("name").is_none() {
        values["name"] = json!("Imported Project");
    }
    required(&values, "name")?;
    validate_project(&values)?;
    let names = folder_names(&data)?;
    if uploaded && !names.is_empty() {
        actor.require("library:upload")?;
    }
    let mut items = Vec::new();
    for (order, item) in list(&data, "bom_items")?.iter().enumerate() {
        let mut value = fields(item, bom::EXPORT);
        if uploaded && value.get("name").is_none() {
            value["name"] = json!("Unnamed");
        }
        required(&value, "name")?;
        bom::validate(&value)?;
        value["sort_order"] = json!(order);
        items.push(value);
    }
    if uploaded {
        for name in &names {
            files::directory(app, &format!("{LIBRARY}/{name}"), true).await?;
        }
    }
    // Stage all contents before acquiring the writer. Each destination is
    // owned by a cleanup guard until the relational changes commit.
    let mut published = Vec::new();
    let mut imported = Vec::new();
    for entry in entries {
        let stored = format!("{LIBRARY}/{}/{}", entry.folder, entry.name);
        let (dir, name) = stored
            .rsplit_once('/')
            .ok_or_else(|| ApiError::bad("Invalid file path"))?;
        let target = files::directory(app, dir, true).await?.join(name);
        published.push(files::publish(entry.path, &target)?);
        imported.push((
            entry.folder,
            json!({"filename":entry.name,"file_path":stored,"file_size":entry.size,
            "file_type":file_type(&entry.name),"is_external":false,"created_by_id":actor.user_id}),
        ));
    }
    let mut tx = app.db.begin().await?;
    let project = tx.insert(PROJECTS, values).await?;
    let pid = id(&project)?;
    for mut item in items {
        item["project_id"] = json!(pid);
        tx.insert(BOM, item).await?;
    }
    let mut folders = HashMap::new();
    for name in names {
        let folder = if let Some(row) = tx
            .one(FOLDERS, json!({"name":name,"parent_id":null}))
            .await?
        {
            if row["is_external"] == true && uploaded {
                return Err(ApiError::bad("Cannot import into an external folder"));
            }
            tx.update(FOLDERS, id(&row)?, json!({"project_id":pid}))
                .await?
        } else {
            tx.insert(
                FOLDERS,
                json!({
                    "name":name, "project_id":pid,"is_external":false,
                    "external_readonly":false,"external_show_hidden":false
                }),
            )
            .await?
        };
        folders.insert(name, id(&folder)?);
    }
    for (name, mut file) in imported {
        file["folder_id"] = json!(
            folders
                .get(name.as_str())
                .ok_or_else(|| ApiError::bad("Unknown library folder"))?
        );
        tx.insert(FILES, file).await?;
    }
    tx.commit().await?;
    for path in published {
        files::keep(path)?;
    }
    stats::detail(app, actor, project).await
}
