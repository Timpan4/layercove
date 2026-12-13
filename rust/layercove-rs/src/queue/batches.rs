use super::*;
use std::collections::{BTreeSet, HashMap};

pub(super) fn item_ids(input: &Value) -> ApiResult<BTreeSet<i64>> {
    let values = input["item_ids"]
        .as_array()
        .ok_or_else(|| ApiError::invalid("Expected item_ids array"))?;
    values
        .iter()
        .map(|v| {
            v.as_i64()
                .ok_or_else(|| ApiError::invalid("Invalid item ID"))
        })
        .collect()
}

async fn response(app: &App, mut batch: Value, items: &[Value]) -> ApiResult<Value> {
    batch["created_by_username"] = username(app, owner(&batch)).await?;
    for status in ["pending", "printing", "completed", "failed", "cancelled"] {
        batch[format!("{status}_count")] =
            json!(items.iter().filter(|row| row["status"] == status).count());
    }
    Ok(batch)
}
pub(super) async fn members(tx: &mut Tx, actor: &Actor, batch_id: i64) -> ApiResult<Vec<Value>> {
    let rows = tx.find(QUEUE, json!({"batch_id":batch_id})).await?;
    for item in &rows {
        scope(actor, item)?;
    }
    Ok(rows)
}

pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("queue:create")?;
    let name = text(&input["name"])
        .trim()
        .chars()
        .take(255)
        .collect::<String>();
    if name.is_empty() {
        return Err(ApiError::bad("Batch name is required"));
    }
    let mut tx = app.db.begin().await?;
    let mut items = Vec::new();
    if !input["item_ids"].is_null() {
        for item_id in item_ids(&input)? {
            if let Some(item) = tx.one(QUEUE, json!({"id":item_id})).await? {
                scope(&actor, &item)?;
                if item["status"] == "pending"
                    && item["batch_id"].is_null()
                    && (actor.owns(owner(&item)) || actor.has("queue:update_all"))
                {
                    items.push(item);
                }
            }
        }
    }
    for (field, table, permission) in [
        ("archive_id", ARCHIVES, "archives:read"),
        ("library_file_id", LIBRARY, "library:read"),
    ] {
        if !input[field].is_null() {
            let row = tx
                .get(
                    table,
                    input[field]
                        .as_i64()
                        .ok_or_else(|| ApiError::invalid("Invalid source"))?,
                )
                .await?;
            if table == ARCHIVES {
                scope(&actor, &row)?;
            }
            if !actor.owns(owner(&row)) && !actor.can_access(permission, owner(&row)) {
                return Err(ApiError::not_found("Source not found"));
            }
        }
    }
    let batch=tx.insert(BATCHES,json!({"name":name,"archive_id":input["archive_id"],"library_file_id":input["library_file_id"],"quantity":items.len().max(1),"status":"active","created_by_id":actor.user_id})).await?;
    for item in &items {
        tx.update(QUEUE, id(item)?, json!({"batch_id":batch["id"]}))
            .await?;
    }
    tx.commit().await?;
    Ok(Json(response(&app, batch, &items).await?))
}

#[derive(Deserialize)]
pub(super) struct Filter {
    status: Option<String>,
}
pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Response {
    require_any(&actor, "queue:read")?;
    let mut batches = app.db.list(BATCHES).await?;
    batches.retain(|b| {
        actor.can_access("queue:read", owner(b))
            && filter
                .status
                .as_ref()
                .is_none_or(|s| s.is_empty() || b["status"] == *s)
    });
    batches.sort_by_cached_key(|b| {
        std::cmp::Reverse((timestamp(text(&b["created_at"])), b["id"].as_i64()))
    });
    let mut groups = HashMap::<i64, Vec<Value>>::new();
    if !batches.is_empty() {
        for item in app.db.list(QUEUE).await? {
            if let Some(key) = item["batch_id"].as_i64() {
                groups.entry(key).or_default().push(item);
            }
        }
    }
    let mut result = Vec::new();
    for batch in batches {
        let items = groups.remove(&id(&batch)?).unwrap_or_default();
        if items.iter().all(|i| scope(&actor, i).is_ok()) {
            result.push(response(&app, batch, &items).await?);
        }
    }
    Ok(Json(Value::Array(result)))
}
pub(super) async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(batch_id): Path<i64>,
) -> Response {
    require_any(&actor, "queue:read")?;
    let batch = app.db.get(BATCHES, batch_id).await?;
    if !actor.can_access("queue:read", owner(&batch)) {
        return Err(ApiError::not_found("Batch not found"));
    }
    let items = app.db.find(QUEUE, json!({"batch_id":batch_id})).await?;
    for row in &items {
        scope(&actor, row)?;
    }
    Ok(Json(response(&app, batch, &items).await?))
}
pub(super) async fn ungroup(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(batch_id): Path<i64>,
) -> Response {
    require_any(&actor, "queue:update")?;
    let mut tx = app.db.begin().await?;
    let batch = tx.get(BATCHES, batch_id).await?;
    if !actor.can_access("queue:update", owner(&batch)) {
        return Err(ApiError::not_found("Batch not found"));
    }
    let items = members(&mut tx, &actor, batch_id).await?;
    let mut count = 0;
    for item in &items {
        if actor.can_access("queue:update", owner(item)) {
            tx.update(QUEUE, id(item)?, json!({"batch_id":null}))
                .await?;
            count += 1;
        }
    }
    if count == items.len() {
        tx.delete(BATCHES, batch_id).await?;
    }
    tx.commit().await?;
    Ok(Json(
        json!({"ungrouped_count":count,"message":format!("Ungrouped {count} item(s)")}),
    ))
}

pub(super) async fn cancel(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(batch_id): Path<i64>,
) -> Response {
    actor.require("queue:delete_all")?;
    let mut tx = app.db.begin().await?;
    tx.get(BATCHES, batch_id).await?;
    members(&mut tx, &actor, batch_id).await?;
    let n = tx
        .update_where(
            QUEUE,
            json!({"batch_id":batch_id,"status":"pending"}),
            json!({"status":"cancelled","completed_at":now()}),
        )
        .await?;
    tx.update(BATCHES, batch_id, json!({"status":"cancelled"}))
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"message":format!("Batch cancelled, {n} pending items cancelled")}),
    ))
}
