use super::*;

fn output(tag: &Value, count: usize) -> Value {
    let mut tag = fields(tag, &["id", "name", "created_at", "updated_at"]);
    tag["file_count"] = json!(count);
    tag
}

pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    require_scope(&actor, "library:read")?;
    let ids = visible_files(&app, &actor, &[])
        .await?
        .iter()
        .map(id)
        .collect::<ApiResult<HashSet<_>>>()?;
    let mut counts = HashMap::new();
    for link in app.db.list(LINKS).await? {
        if link["file_id"].as_i64().is_some_and(|id| ids.contains(&id))
            && let Some(tid) = link["tag_id"].as_i64()
        {
            *counts.entry(tid).or_insert(0usize) += 1;
        }
    }
    let mut tags = app.db.list(TAGS).await?;
    tags.sort_by(|a, b| string(a, "name_key").cmp(string(b, "name_key")));
    let mut result = Vec::new();
    for tag in tags {
        result.push(output(&tag, counts.remove(&id(&tag)?).unwrap_or_default()));
    }
    Ok(Json(Value::Array(result)))
}

async fn save(app: &App, tid: Option<i64>, input: Value) -> Reply {
    let name = required(&input, "name")?;
    let key = name.to_lowercase();
    if name.chars().count() > 64 || key.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(ApiError::invalid("Invalid tag name"));
    }
    let mut tx = app.db.begin().await?;
    if let Some(tid) = tid {
        tx.get(TAGS, tid).await?;
    }
    if let Some(other) = tx.one(TAGS, json!({"name_key":key})).await?
        && Some(id(&other)?) != tid
    {
        return Err(ApiError::conflict("Tag with this name already exists"));
    }
    let changes = json!({"name":name,"name_key":key});
    let (row, count) = if let Some(tid) = tid {
        let row = tx.update(TAGS, tid, changes).await?;
        let count = tx.find(LINKS, json!({"tag_id":tid})).await?.len();
        (row, count)
    } else {
        (tx.insert(TAGS, changes).await?, 0)
    };
    tx.commit().await?;
    Ok(Json(output(&row, count)))
}
pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.require("library:update_all")?;
    Ok((StatusCode::CREATED, save(&app, None, input).await?))
}
pub(super) async fn rename(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("library:update_all")?;
    save(&app, Some(tid), input).await
}
pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
) -> ApiResult<StatusCode> {
    actor.require("library:update_all")?;
    let mut tx = app.db.begin().await?;
    tx.get(TAGS, tid).await?;
    tx.delete_where(LINKS, json!({"tag_id":tid})).await?;
    tx.delete(TAGS, tid).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub(super) struct Assignment {
    file_ids: HashSet<i64>,
    #[serde(default)]
    tag_ids: HashSet<i64>,
    action: Option<String>,
}
pub(super) async fn assign(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Assignment>,
) -> Reply {
    require_scope(&actor, "library:update")?;
    let action = input.action.as_deref().unwrap_or("add");
    if input.file_ids.is_empty() || !matches!(action, "add" | "remove" | "replace") {
        return Err(ApiError::invalid("Invalid bulk tag assignment"));
    }
    let mut tx = app.db.begin().await?;
    let mut tags = Vec::new();
    for tag in tx.list(TAGS).await? {
        let tid = id(&tag)?;
        if input.tag_ids.contains(&tid) {
            tags.push(tid);
        }
    }
    let mut updated = 0usize;
    let mut added = 0usize;
    let mut removed = 0u64;
    if !tags.is_empty() || action == "replace" {
        for fid in input.file_ids {
            let Some(file) = tx.one(FILES, json!({"id":fid,"deleted_at":null})).await? else {
                continue;
            };
            if !actor.can_access("library:update", owner(&file)) {
                continue;
            }
            updated += 1;
            if action == "replace" {
                removed += tx.delete_where(LINKS, json!({"file_id":fid})).await?;
            }
            let existing: HashSet<_> = if action == "add" {
                tx.find(LINKS, json!({"file_id":fid}))
                    .await?
                    .iter()
                    .filter_map(|row| row["tag_id"].as_i64())
                    .collect()
            } else {
                HashSet::new()
            };
            for tid in &tags {
                let link = json!({"file_id":fid,"tag_id":tid});
                if action == "remove" {
                    removed += tx.delete_where(LINKS, link).await?;
                } else if !existing.contains(tid) {
                    tx.insert(LINKS, link).await?;
                    added += 1;
                }
            }
        }
    }
    tx.commit().await?;
    Ok(Json(
        json!({"files_updated":updated,"associations_added":added,"associations_removed":removed}),
    ))
}
