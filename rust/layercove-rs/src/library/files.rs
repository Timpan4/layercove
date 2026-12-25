use super::*;
use axum::extract::RawQuery;

#[derive(Deserialize)]
pub(super) struct Filter {
    folder_id: Option<i64>,
    project_id: Option<i64>,
    #[serde(default = "yes")]
    include_root: bool,
    #[serde(default)]
    recursive: bool,
    #[serde(default)]
    internal_only: bool,
    #[serde(default)]
    external_only: bool,
}

fn summary(row: &Value, users: &HashMap<i64, Value>, duplicates: usize) -> Value {
    let mut result = fields(
        row,
        &[
            "id",
            "folder_id",
            "is_external",
            "filename",
            "file_type",
            "file_size",
            "thumbnail_path",
            "print_count",
            "created_by_id",
            "created_at",
        ],
    );
    result["created_by_username"] = lookup(users, &row["created_by_id"]);
    result["duplicate_count"] = json!(duplicates);
    for k in [
        "print_name",
        "print_time_seconds",
        "filament_used_grams",
        "sliced_for_model",
    ] {
        result[k] = row["file_metadata"][k].clone();
    }
    result
}

pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Response> {
    require_scope(&actor, "library:read")?;
    if filter.internal_only && filter.external_only {
        return Err(ApiError::bad(
            "internal_only and external_only are mutually exclusive",
        ));
    }
    // The client repeats tag_ids for an AND query. Axum's Query does not
    // deserialize repeated fields into a Vec.
    let wanted = url::form_urlencoded::parse(raw.as_deref().unwrap_or_default().as_bytes())
        .filter(|(k, _)| k == "tag_ids")
        .map(|(_, v)| {
            v.parse::<i64>()
                .map_err(|_| ApiError::invalid("Invalid tag ID"))
        })
        .collect::<ApiResult<HashSet<_>>>()?;
    let folders = if !wanted.is_empty() {
        None
    } else if let Some(fid) = filter.folder_id {
        Some(if filter.recursive {
            folders::descendants(&app.db.list(FOLDERS).await?, [fid])
        } else {
            HashSet::from([fid])
        })
    } else if let Some(pid) = filter.project_id {
        Some(
            app.db
                .find(FOLDERS, json!({"project_id":pid}))
                .await?
                .iter()
                .map(id)
                .collect::<ApiResult<HashSet<_>>>()?,
        )
    } else {
        None
    };

    let columns = [
        "folder_id",
        "is_external",
        "filename",
        "file_type",
        "file_size",
        "file_hash",
        "file_metadata",
        "thumbnail_path",
        "print_count",
        "created_at",
    ];
    let files = visible_files(&app, &actor, &columns).await?;
    let mut hash_counts = HashMap::new();
    for row in &files {
        if let Some(hash) = row["file_hash"].as_str() {
            *hash_counts.entry(hash).or_insert(0usize) += 1;
        }
    }
    let users = indexed(app.db.list("users").await?, "username")?;
    let names = indexed(app.db.list(TAGS).await?, "name")?;
    let mut tags: HashMap<i64, HashSet<i64>> = HashMap::new();
    for link in app.db.list(LINKS).await? {
        if let (Some(file), Some(tag)) = (link["file_id"].as_i64(), link["tag_id"].as_i64()) {
            tags.entry(file).or_default().insert(tag);
        }
    }
    let mut results = Vec::new();
    for row in &files {
        let file_id = id(row)?;
        if (filter.internal_only && external(row)) || (filter.external_only && !external(row)) {
            continue;
        }
        let assigned = tags.remove(&file_id).unwrap_or_default();
        if !wanted.is_empty() {
            if !wanted.is_subset(&assigned) {
                continue;
            }
        } else if let Some(folders) = &folders {
            if !row["folder_id"]
                .as_i64()
                .is_some_and(|x| folders.contains(&x))
            {
                continue;
            }
        } else if filter.include_root && !row["folder_id"].is_null() {
            continue;
        }
        let count = row["file_hash"]
            .as_str()
            .and_then(|h| hash_counts.get(h))
            .copied()
            .unwrap_or(1);
        let mut item = summary(row, &users, count - 1);
        let mut labels: Vec<_> = assigned
            .into_iter()
            .filter_map(|tid| names.get(&tid).map(|name| json!({"id":tid,"name":name})))
            .collect();
        labels.sort_by(|a, b| string(a, "name").cmp(string(b, "name")));
        item["tags"] = Value::Array(labels);
        results.push(item);
    }
    results.sort_by(|a, b| string(a, "filename").cmp(string(b, "filename")));
    Ok(no_cache(Value::Array(results)))
}

async fn detail(app: &App, actor: &Actor, row: Value) -> Reply {
    let folders = indexed(app.db.list(FOLDERS).await?, "name")?;
    let mut duplicates = Vec::new();
    if let Some(hash) = row["file_hash"].as_str() {
        for file in app
            .db
            .find(FILES, json!({"file_hash":hash,"deleted_at":null}))
            .await?
        {
            if file["id"] == row["id"] || !visible(actor, &file) {
                continue;
            }
            let mut item = fields(&file, &["id", "filename", "folder_id", "created_at"]);
            item["folder_name"] = lookup(&folders, &file["folder_id"]);
            duplicates.push(item);
        }
    }
    let users = if let Some(uid) = owner(&row) {
        indexed(app.db.find("users", json!({"id":uid})).await?, "username")?
    } else {
        HashMap::new()
    };
    let mut item = summary(&row, &users, duplicates.len());
    for k in [
        "project_id",
        "file_path",
        "file_hash",
        "last_printed_at",
        "notes",
        "updated_at",
    ] {
        item[k] = row[k].clone();
    }
    item["metadata"] = row["file_metadata"].clone();
    item["folder_name"] = lookup(&folders, &row["folder_id"]);
    item["project_name"] = if actor.has("projects:read")
        && let Some(pid) = row["project_id"].as_i64()
    {
        app.db.get("projects", pid).await?["name"].clone()
    } else {
        Value::Null
    };
    item["duplicates"] = if duplicates.is_empty() {
        Value::Null
    } else {
        Value::Array(duplicates)
    };
    Ok(Json(item))
}

pub(super) async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    detail(&app, &actor, read_file(&app, &actor, fid).await?).await
}

pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    let mut tx = app.db.begin().await?;
    let row = tx.get(FILES, fid).await?;
    if !active(&row) {
        return Err(ApiError::not_found("File not found"));
    }
    actor.access("library:update", owner(&row))?;
    let mut changes = json!({});
    if !input["filename"].is_null() {
        let name = string(&input, "filename");
        check_name(name)?;
        changes["filename"] = json!(name);
    }
    if !input["notes"].is_null() {
        let notes = input["notes"]
            .as_str()
            .ok_or_else(|| ApiError::invalid("Invalid notes"))?;
        changes["notes"] = if notes.is_empty() {
            Value::Null
        } else {
            json!(notes)
        };
    }
    if !input["project_id"].is_null() {
        let pid = as_id(&input["project_id"])?;
        if let Some(pid) = pid {
            tx.get("projects", pid).await?;
        }
        changes["project_id"] = json!(pid);
    }
    if !input["folder_id"].is_null() {
        let folder_id = as_id(&input["folder_id"])?;
        if row["folder_id"] != json!(folder_id) {
            let folder = folders::target(&mut tx, folder_id).await?;
            if external(&row) || external(&folder) {
                return Err(ApiError::bad("Use files/move to move external files"));
            }
            changes["folder_id"] = json!(folder_id);
        }
    }
    let row = if changes == json!({}) {
        row
    } else {
        tx.update(FILES, fid, changes).await?
    };
    tx.commit().await?;
    detail(&app, &actor, row).await
}

#[derive(Deserialize)]
pub(super) struct Move {
    file_ids: Vec<i64>,
    folder_id: Option<i64>,
}

pub(super) async fn move_files(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Move>,
) -> Reply {
    require_scope(&actor, "library:update")?;
    let mut tx = app.db.begin().await?;
    let target = folders::target(&mut tx, input.folder_id).await?;
    tx.commit().await?;
    let mut moved = 0;
    let mut skipped = Vec::new();
    for fid in input.file_ids {
        let Some(row) = app
            .db
            .one(FILES, json!({"id":fid,"deleted_at":null}))
            .await?
        else {
            continue;
        };
        let result = if !actor.can_access("library:update", owner(&row)) {
            Err(("not_owner", "Not the file owner"))
        } else if !external(&row) && !external(&target) {
            let current = fields(&row, &["id", "deleted_at", "is_external", "created_by_id"]);
            let changes = json!({"folder_id":input.folder_id});
            if app.db.update_where(FILES, current, changes).await? == 0 {
                Err(("changed", "File has changed"))
            } else {
                Ok(())
            }
        } else {
            storage::relocate(&app, &row, &target).await?
        };
        match result {
            Ok(()) => moved += 1,
            Err((code, reason)) => skipped.push(json!({"file_id":fid,"code":code,"reason":reason})),
        }
    }
    Ok(Json(
        json!({"status":"success","moved":moved,"skipped":skipped.len(),"skipped_reasons":skipped}),
    ))
}

#[derive(Deserialize)]
pub(super) struct Enqueue {
    file_ids: Vec<i64>,
}

pub(super) async fn enqueue(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Enqueue>,
) -> Reply {
    actor.require("queue:create")?;
    require_scope(&actor, "library:read")?;
    if input.file_ids.is_empty() {
        return Err(ApiError::invalid("file_ids is required"));
    }
    let mut errors = Vec::new();
    let mut added = Vec::new();
    for fid in input.file_ids {
        let file = app
            .db
            .one(FILES, json!({"id":fid,"deleted_at":null}))
            .await?
            .filter(|f| visible(&actor, f));
        let Some(file) = file else {
            errors.push(json!({"file_id":fid,"filename":"(not found)","error":"File not found"}));
            continue;
        };
        let name = string(&file, "filename");
        let failure = if !matches!(classify(name).as_str(), "gcode" | "gcode.3mf") {
            "Not a sliced file. Only .gcode or .gcode.3mf files can be printed.".to_owned()
        } else if storage::source(&app, &file).await.is_err() {
            "File not found on disk".to_owned()
        } else {
            match crate::queue::enqueue(
                &app,
                &actor,
                json!({"library_file_id":fid,"printer_id":null}),
            )
            .await
            {
                Ok(item) => {
                    added.push(json!({"file_id":fid,"filename":name,"queue_item_id":id(&item)?}));
                    continue;
                }
                Err(err) => err.detail,
            }
        };
        errors.push(json!({"file_id":fid,"filename":name,"error":failure}));
    }
    Ok(Json(json!({"added":added,"errors":errors})))
}

pub(super) async fn retired(Extension(actor): Extension<Actor>) -> ApiResult<StatusCode> {
    actor.require("queue:create")?;
    Err(ApiError::new(
        410,
        "Direct library-file print has been removed. Create a print queue item with POST /queue/.",
    ))
}

pub(super) async fn slice(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.require("library:upload")?;
    let file = read_file(&app, &actor, fid).await?;
    if !matches!(
        classify(string(&file, "filename")).as_str(),
        "3mf" | "gcode.3mf" | "stl" | "step" | "stp"
    ) {
        return Err(ApiError::bad("Source file must be STL, 3MF, or STEP"));
    }
    storage::source(&app, &file).await?;
    // The shared slicer validates preset selection, overrides and job fields.
    let job = crate::slicer::slice(&app, &actor, "library", fid, input).await?;
    Ok((StatusCode::ACCEPTED, Json(job)))
}

fn disk_usage(path: &DiskPath) -> ApiResult<(u64, u64, u64)> {
    let path = path.canonicalize()?;
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let Some(disk) = disks
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count())
    else {
        return Ok((0, 0, 0));
    };
    let (total, free) = (disk.total_space(), disk.available_space());
    Ok((total, total.saturating_sub(free), free))
}

pub(super) async fn stats(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    require_scope(&actor, "library:read")?;
    let columns = ["file_type", "file_size", "print_count"];
    let files = visible_files(&app, &actor, &columns).await?;
    let mut counts = HashMap::new();
    let (mut size, mut prints) = (0u64, 0u64);
    for f in &files {
        *counts.entry(string(f, "file_type")).or_insert(0usize) += 1;
        size += f["file_size"].as_u64().unwrap_or(0);
        prints += f["print_count"].as_u64().unwrap_or(0);
    }
    let data_dir = app.data_dir.clone();
    let (total, used, free) = blocking(move || disk_usage(&data_dir)).await?;
    Ok(Json(
        json!({"total_files":files.len(),"total_folders":app.db.count(FOLDERS,json!({})).await?,"total_size_bytes":size,
        "files_by_type":counts,"total_prints":prints,"disk_free_bytes":free,"disk_total_bytes":total,"disk_used_bytes":used}),
    ))
}
