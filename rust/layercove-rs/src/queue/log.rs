use super::*;
use axum::{body::Body, http::header, response::IntoResponse};
use std::cmp::Reverse;
use tokio_util::io::ReaderStream;

#[derive(Deserialize)]
pub(super) struct Filter {
    search: Option<String>,
    printer_id: Option<i64>,
    status: Option<String>,
    created_by_username: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}
fn date(value: Option<&str>) -> ApiResult<Option<DateTime<Utc>>> {
    value
        .map(|s| {
            timestamp(s)
                .or_else(|| timestamp(&format!("{s}T00:00:00")))
                .ok_or_else(|| ApiError::invalid("Invalid date"))
        })
        .transpose()
}
async fn may_see_thumbnail(app: &App, actor: &Actor, row: &Value) -> ApiResult<bool> {
    if !actor.can_access("archives:read", owner(row)) || scope(actor, row).is_err() {
        return Ok(false);
    }
    if !row["archive_id"].is_null()
        && (!actor.has("archives:read_all") || actor.printer_ids.is_some())
    {
        return Ok(app
            .db
            .one(ARCHIVES, json!({"id":row["archive_id"]}))
            .await?
            .is_some_and(|a| {
                actor.can_access("archives:read", owner(&a)) && scope(actor, &a).is_ok()
            }));
    }
    Ok(true)
}

pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Response {
    require_any(&actor, "archives:read")?;
    let limit = filter.limit.unwrap_or(50);
    if !(1..=500).contains(&limit) {
        return Err(ApiError::invalid("Limit must be between 1 and 500"));
    }
    let (from, to) = (
        date(filter.date_from.as_deref())?,
        date(filter.date_to.as_deref())?,
    );
    let mut query = json!({});
    if let Some(pid) = filter.printer_id {
        actor.printer(pid)?;
        query["printer_id"] = json!(pid);
    }
    if let Some(s) = filter.status.filter(|s| !s.is_empty()) {
        query["status"] = json!(s);
    }
    if let Some(s) = filter.created_by_username.filter(|s| !s.is_empty()) {
        query["created_by_username"] = json!(s);
    }
    if !actor.has("archives:read_all") {
        query["created_by_id"] = json!(actor.user_id);
    }
    let search = filter.search.map(|s| s.to_lowercase());
    let mut entries = app.db.find(LOG, query).await?;
    entries.retain(|row| {
        let created = timestamp(text(&row["created_at"]));
        scope(&actor, row).is_ok()
            && actor.can_access("archives:read", owner(row))
            && from.is_none_or(|d| created.is_some_and(|t| t >= d))
            && to.is_none_or(|d| created.is_some_and(|t| t <= d))
            && search
                .as_ref()
                .is_none_or(|s| text(&row["print_name"]).to_lowercase().contains(s))
    });
    let total = entries.len();
    entries.sort_by_cached_key(|row| {
        Reverse((timestamp(text(&row["created_at"])), row["id"].as_i64()))
    });
    let mut items = Vec::new();
    for mut row in entries
        .into_iter()
        .skip(filter.offset.unwrap_or_default())
        .take(limit)
    {
        if !row["thumbnail_path"].is_null() && !may_see_thumbnail(&app, &actor, &row).await? {
            row["thumbnail_path"] = Value::Null;
        }
        items.push(row);
    }
    Ok(Json(json!({"items":items,"total":total})))
}

pub(super) async fn thumbnail(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(entry_id): Path<i64>,
) -> ApiResult<axum::response::Response> {
    require_any(&actor, "archives:read")?;
    let missing = || ApiError::not_found("Thumbnail not found");
    let row = app.db.get(LOG, entry_id).await?;
    if !may_see_thumbnail(&app, &actor, &row).await? {
        return Err(missing());
    }
    let path = row["thumbnail_path"].as_str().ok_or_else(missing)?;
    let Some(path) = app.file(path).ok().filter(|p| p.is_file()) else {
        app.db
            .update_where(
                LOG,
                json!({"id":entry_id,"thumbnail_path":path}),
                json!({"thumbnail_path":null}),
            )
            .await?;
        return Err(missing());
    };
    let file = tokio::fs::File::open(path).await.map_err(|_| missing())?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        Body::from_stream(ReaderStream::new(file)),
    )
        .into_response())
}

pub(super) async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Response {
    actor.require("archives:delete_all")?;
    if actor.api_key_id.is_some() {
        return Err(ApiError::forbidden("API keys cannot clear the print log"));
    }
    let deleted = app.db.delete_where(LOG, json!({})).await?;
    Ok(Json(json!({"deleted":deleted})))
}

pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(entry_id): Path<i64>,
) -> Response {
    require_any(&actor, "archives:delete")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(LOG, entry_id).await?;
    scope(&actor, &row)?;
    actor.access("archives:delete", owner(&row))?;
    tx.delete(LOG, entry_id).await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"deleted","id":entry_id})))
}

pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(entry_id): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    require_any(&actor, "archives:update")?;
    let mut tx = app.db.begin().await?;
    let entry = tx.get(LOG, entry_id).await?;
    scope(&actor, &entry)?;
    actor.access("archives:update", owner(&entry))?;
    let mut changes = json!({});
    if let Some(reason) = input.get("failure_reason") {
        changes["failure_reason"] = match reason.as_str() {
            None if reason.is_null() => Value::Null,
            Some("") => Value::Null,
            Some(
                "adhesionFailure" | "spaghettiDetached" | "layerShift" | "cloggedNozzle"
                | "filamentRunout" | "warping" | "stringing" | "underExtrusion" | "powerFailure"
                | "userCancelled" | "other",
            ) => reason.clone(),
            _ => return Err(ApiError::bad("Unknown failure_reason")),
        };
    }
    if !input["status"].is_null() {
        if !matches!(
            text(&input["status"]),
            "completed" | "failed" | "stopped" | "cancelled" | "skipped"
        ) {
            return Err(ApiError::bad("Unknown status"));
        }
        changes["status"] = input["status"].clone();
    }
    let mut row = if changes == json!({}) {
        entry
    } else {
        tx.update(LOG, entry_id, changes).await?
    };
    tx.commit().await?;
    if !may_see_thumbnail(&app, &actor, &row).await? {
        row["thumbnail_path"] = Value::Null;
    }
    Ok(Json(row))
}
