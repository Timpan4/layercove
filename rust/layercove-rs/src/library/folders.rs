use super::*;
use tokio::io::AsyncReadExt;

pub(super) const MAX_DEPTH: usize = 64;

pub(super) fn descendants(rows: &[Value], roots: impl IntoIterator<Item = i64>) -> HashSet<i64> {
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    for row in rows {
        if let (Some(parent), Some(fid)) = (row["parent_id"].as_i64(), row["id"].as_i64()) {
            children.entry(parent).or_default().push(fid);
        }
    }
    let mut stack: Vec<_> = roots.into_iter().collect();
    let mut result = HashSet::new();
    while let Some(fid) = stack.pop() {
        if result.insert(fid)
            && let Some(kids) = children.remove(&fid)
        {
            stack.extend(kids);
        }
    }
    result
}

pub(super) async fn target(tx: &mut Tx, folder: Option<i64>) -> ApiResult<Value> {
    let Some(fid) = folder else {
        return Ok(Value::Null);
    };
    let row = tx.get(FOLDERS, fid).await?;
    if external(&row) && row["external_readonly"] == true {
        return Err(ApiError::forbidden(
            "Cannot write to a read-only external folder",
        ));
    }
    Ok(row)
}

pub(super) async fn get_or_create(
    tx: &mut Tx,
    parent: Option<i64>,
    name: &str,
) -> ApiResult<(i64, bool)> {
    check_name(name)?;
    let fields = json!({"name":name,"parent_id":parent,"is_external":false});
    if let Some(row) = tx.one(FOLDERS, fields.clone()).await? {
        return Ok((id(&row)?, false));
    }
    Ok((id(&tx.insert(FOLDERS, fields).await?)?, true))
}

async fn enriched(app: &App, actor: &Actor, mut rows: Vec<Value>) -> ApiResult<Vec<Value>> {
    let projects = if actor.has("projects:read") && rows.iter().any(|r| !r["project_id"].is_null())
    {
        indexed(app.db.list("projects").await?, "name")?
    } else {
        HashMap::new()
    };
    let archives = if rows.iter().any(|r| !r["archive_id"].is_null()) {
        let mut archives = app
            .db
            .pick(
                "print_archives",
                &["id", "created_by_id", "print_name"],
                json!({"deleted_at":null}),
            )
            .await?;
        archives.retain(|r| actor.can_access("archives:read", owner(r)));
        indexed(archives, "print_name")?
    } else {
        HashMap::new()
    };
    let mut activity: HashMap<i64, (usize, String)> = HashMap::new();
    for f in visible_files(app, actor, &["folder_id", "updated_at"]).await? {
        if let Some(fid) = f["folder_id"].as_i64() {
            let (count, latest) = activity.entry(fid).or_default();
            *count += 1;
            if string(&f, "updated_at") > latest.as_str() {
                *latest = string(&f, "updated_at").to_owned();
            }
        }
    }
    for row in &mut rows {
        let (count, latest) = activity.remove(&id(row)?).unwrap_or_default();
        row["latest_activity_at"] = json!(latest.as_str().max(string(row, "updated_at")));
        row["file_count"] = json!(count);
        row["project_name"] = lookup(&projects, &row["project_id"]);
        row["archive_name"] = lookup(&archives, &row["archive_id"]);
    }
    rows.sort_by(|a, b| string(a, "name").cmp(string(b, "name")));
    Ok(rows)
}

pub(super) async fn tree(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Response> {
    require_scope(&actor, "library:read")?;
    let rows = enriched(&app, &actor, app.db.list(FOLDERS).await?).await?;
    let mut children: HashMap<Option<i64>, Vec<Value>> = HashMap::new();
    for row in rows {
        children
            .entry(row["parent_id"].as_i64())
            .or_default()
            .push(row);
    }
    fn branch(
        children: &mut HashMap<Option<i64>, Vec<Value>>,
        parent: Option<i64>,
        depth: usize,
    ) -> ApiResult<Value> {
        let mut nodes = children.remove(&parent).unwrap_or_default();
        if depth > MAX_DEPTH && !nodes.is_empty() {
            return Err(ApiError::bad("Folder nesting is too deep"));
        }
        for node in &mut nodes {
            node["children"] = branch(children, Some(id(node)?), depth + 1)?;
        }
        Ok(Value::Array(nodes))
    }
    Ok(no_cache(branch(&mut children, None, 0)?))
}

pub(super) async fn project(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    require_scope(&actor, "library:read")?;
    let rows = app.db.find(FOLDERS, json!({"project_id":pid})).await?;
    Ok(Json(Value::Array(enriched(&app, &actor, rows).await?)))
}
pub(super) async fn archive(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(aid): Path<i64>,
) -> Reply {
    require_scope(&actor, "library:read")?;
    let rows = app.db.find(FOLDERS, json!({"archive_id":aid})).await?;
    Ok(Json(Value::Array(enriched(&app, &actor, rows).await?)))
}
pub(super) async fn one(app: &App, actor: &Actor, row: Value) -> Reply {
    Ok(Json(
        enriched(app, actor, vec![row])
            .await?
            .pop()
            .ok_or_else(|| ApiError::not_found("Folder not found"))?,
    ))
}
pub(super) async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    require_scope(&actor, "library:read")?;
    one(&app, &actor, app.db.get(FOLDERS, fid).await?).await
}

pub(super) async fn validate_parent(
    tx: &mut Tx,
    folder: Option<i64>,
    mut parent: Option<i64>,
) -> ApiResult<usize> {
    let mut seen = HashSet::new();
    while let Some(pid) = parent {
        if Some(pid) == folder || !seen.insert(pid) {
            return Err(ApiError::bad("Cannot move folder into its own subtree"));
        }
        if seen.len() > MAX_DEPTH {
            return Err(ApiError::bad("Folder nesting is too deep"));
        }
        parent = tx.get(FOLDERS, pid).await?["parent_id"].as_i64();
    }
    Ok(seen.len())
}

pub(super) async fn check_height(tx: &mut Tx, parent: Option<i64>, levels: usize) -> ApiResult<()> {
    if levels > 0 && validate_parent(tx, None, parent).await? + levels > MAX_DEPTH + 1 {
        return Err(ApiError::bad("Folder nesting is too deep"));
    }
    Ok(())
}

async fn save(app: &App, actor: &Actor, folder: Option<i64>, input: Value) -> Reply {
    let mut tx = app.db.begin().await?;
    if let Some(fid) = folder {
        tx.get(FOLDERS, fid).await?;
    }
    let mut changes = json!({});
    if folder.is_none() || !input["name"].is_null() {
        let name = required(&input, "name")?;
        check_name(name)?;
        changes["name"] = json!(name);
    }
    if !input["parent_id"].is_null() {
        let parent = as_id(&input["parent_id"])?;
        let depth = validate_parent(&mut tx, folder, parent).await?;
        if let Some(fid) = folder {
            let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
            for row in tx.list(FOLDERS).await? {
                if let Some(parent) = row["parent_id"].as_i64() {
                    children.entry(parent).or_default().push(id(&row)?);
                }
            }
            let mut stack = vec![(fid, depth)];
            while let Some((id, level)) = stack.pop() {
                if level > MAX_DEPTH {
                    return Err(ApiError::bad("Folder nesting is too deep"));
                }
                if let Some(kids) = children.remove(&id) {
                    stack.extend(kids.into_iter().map(|child| (child, level + 1)));
                }
            }
        }
        changes["parent_id"] = json!(parent);
    }
    if !input["project_id"].is_null() {
        let pid = as_id(&input["project_id"])?;
        if let Some(pid) = pid {
            tx.get("projects", pid).await?;
        }
        changes["project_id"] = json!(pid);
    }
    if !input["archive_id"].is_null() {
        let aid = as_id(&input["archive_id"])?;
        if let Some(aid) = aid {
            let row = tx.get("print_archives", aid).await?;
            if !active(&row) || !actor.can_access("archives:read", owner(&row)) {
                return Err(ApiError::not_found("Archive not found"));
            }
        }
        changes["archive_id"] = json!(aid);
    }
    let saved = match folder {
        Some(fid) if changes == json!({}) => tx.get(FOLDERS, fid).await?,
        Some(fid) => tx.update(FOLDERS, fid, changes).await?,
        None => tx.insert(FOLDERS, changes).await?,
    };
    tx.commit().await?;
    one(app, actor, saved).await
}

pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("library:upload")?;
    save(&app, &actor, None, input).await
}
pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("library:update_all")?;
    save(&app, &actor, Some(fid), input).await
}

pub(super) async fn readme(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    require_scope(&actor, "library:read")?;
    app.db.get(FOLDERS, fid).await?;
    let markdown = app
        .db
        .find(FILES, json!({"folder_id":fid,"deleted_at":null}))
        .await?
        .into_iter()
        .filter(|f| visible(&actor, f) && string(f, "filename").to_lowercase().ends_with(".md"))
        .min_by_key(|f| {
            let name = string(f, "filename").to_lowercase();
            let priority = match name.as_str() {
                "readme.md" => 0,
                "description.md" => 1,
                _ => 2,
            };
            (priority, name)
        })
        .ok_or_else(|| ApiError::not_found("No markdown description in folder"))?;
    const MAX: usize = 512 * 1024;
    let file = storage::source(&app, &markdown).await?;
    let mut bytes = Vec::new();
    tokio::fs::File::from_std(file)
        .take(524_289)
        .read_to_end(&mut bytes)
        .await?;
    let truncated = bytes.len() > MAX;
    bytes.truncate(MAX);
    Ok(Json(
        json!({"filename":markdown["filename"],"content":String::from_utf8_lossy(&bytes),"truncated":truncated}),
    ))
}
