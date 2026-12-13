//! Project tracking and printer maintenance use the existing LayerCove tables.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Path, Query},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

mod bom;
mod files;
mod linked;
mod maintenance;
mod stats;
mod transfer;

type Reply = ApiResult<Json<Value>>;
const PROJECTS: &str = "projects";
const BOM: &str = "project_bom_items";
const ARCHIVES: &str = "print_archives";
const QUEUE: &str = "print_queue";

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/projects", list);
    r.post("/projects", create);
    r.get("/projects/templates", templates);
    r.post("/projects/from-template/{template_id}", from_template);
    r.post("/projects/import", transfer::import);
    r.post("/projects/import/file", transfer::import_file);
    r.get("/projects/{project_id}", show);
    r.patch("/projects/{project_id}", update);
    r.delete("/projects/{project_id}", delete);
    r.post("/projects/{project_id}/create-template", make_template);
    r.get("/projects/{project_id}/export", transfer::export);
    r.get("/projects/{project_id}/archives", linked::archives);
    r.get("/projects/{project_id}/queue", linked::queue);
    r.post("/projects/{project_id}/add-archives", linked::add_archives);
    r.post("/projects/{project_id}/add-queue", linked::add_queue);
    r.post(
        "/projects/{project_id}/remove-archives",
        linked::remove_archives,
    );
    r.get("/projects/{project_id}/timeline", linked::timeline);
    r.get("/projects/{project_id}/bom", bom::list);
    r.post("/projects/{project_id}/bom", bom::create);
    r.patch("/projects/{project_id}/bom/{item_id}", bom::update);
    r.delete("/projects/{project_id}/bom/{item_id}", bom::delete);
    r.post("/projects/{project_id}/attachments", files::upload);
    r.get(
        "/projects/{project_id}/attachments/{filename}",
        files::download,
    );
    r.delete(
        "/projects/{project_id}/attachments/{filename}",
        files::delete,
    );
    r.post("/projects/{project_id}/cover-image", files::upload_cover);
    r.get("/projects/{project_id}/cover-image", files::cover);
    r.delete("/projects/{project_id}/cover-image", files::delete_cover);
    maintenance::routes(r);
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}
fn number(row: &Value, key: &str) -> f64 {
    row[key].as_f64().unwrap_or_default()
}

fn validate_fields(data: &Value, keys: &[&str], valid: fn(&Value) -> bool) -> ApiResult<()> {
    if !data.is_object() {
        return Err(ApiError::invalid("Expected a JSON object"));
    }
    for key in keys {
        if !data[*key].is_null() && !valid(&data[*key]) {
            return Err(ApiError::invalid(format!("Invalid {key}")));
        }
    }
    Ok(())
}

fn not_found() -> ApiError {
    ApiError::not_found("Project not found")
}

async fn project(app: &App, pid: i64) -> ApiResult<Value> {
    app.db
        .one(PROJECTS, json!({"id":pid}))
        .await?
        .ok_or_else(not_found)
}

async fn current(tx: &mut Tx, pid: i64) -> ApiResult<Value> {
    tx.one(PROJECTS, json!({"id":pid}))
        .await?
        .ok_or_else(not_found)
}

fn allowed_printer(actor: &Actor, row: &Value) -> bool {
    row["printer_id"]
        .as_i64()
        .is_none_or(|pid| actor.printer(pid).is_ok())
}

#[derive(Deserialize)]
struct Filter {
    status: Option<String>,
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Reply {
    actor.require("projects:read")?;
    let mut rows = if let Some(status) = filter.status.filter(|s| !s.is_empty()) {
        app.db.find(PROJECTS, json!({"status":status})).await?
    } else {
        app.db.list(PROJECTS).await?
    };
    rows.sort_by(|a, b| text(b, "updated_at").cmp(text(a, "updated_at")));
    stats::cards(&app, &actor, rows, false).await
}

async fn templates(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("projects:read")?;
    let mut rows = app.db.find(PROJECTS, json!({"is_template":true})).await?;
    rows.sort_by(|a, b| text(a, "name").cmp(text(b, "name")));
    stats::cards(&app, &actor, rows, true).await
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    actor.require("projects:read")?;
    stats::detail(&app, &actor, project(&app, pid).await?).await
}

const CONTENT: &[&str] = &[
    "name",
    "description",
    "color",
    "target_count",
    "target_parts_count",
    "notes",
    "tags",
    "priority",
    "budget",
    "url",
];
const EXPORT_FIELDS: &[&str] = &[
    "name",
    "description",
    "color",
    "status",
    "target_count",
    "target_parts_count",
    "notes",
    "tags",
    "due_date",
    "priority",
    "budget",
];

fn validate_project(data: &Value) -> ApiResult<()> {
    validate_fields(
        data,
        &[
            "name",
            "description",
            "color",
            "notes",
            "tags",
            "priority",
            "url",
            "status",
            "due_date",
        ],
        Value::is_string,
    )?;
    validate_fields(
        data,
        &["target_count", "target_parts_count", "parent_id"],
        Value::is_i64,
    )?;
    validate_fields(data, &["budget"], Value::is_number)?;
    if let Some(date) = data["due_date"].as_str()
        && date.parse::<chrono::DateTime<chrono::Utc>>().is_err()
        && date.parse::<chrono::NaiveDateTime>().is_err()
        && date.parse::<chrono::NaiveDate>().is_err()
    {
        return Err(ApiError::invalid("Invalid due_date"));
    }
    Ok(())
}

async fn changes(tx: &mut Tx, data: &Value, project_id: Option<i64>) -> ApiResult<Value> {
    let mut values = fields(data, CONTENT);
    for key in ["parent_id", "due_date", "status"] {
        if !data[key].is_null() && (key != "status" || project_id.is_some()) {
            values[key] = data[key].clone();
        }
    }
    if let Some(map) = values.as_object_mut() {
        map.retain(|key, value| !value.is_null() || matches!(key.as_str(), "url" | "budget"));
    }
    if !data.is_object() {
        return Err(ApiError::invalid("Expected a JSON object"));
    }
    validate_project(&values)?;
    if project_id.is_none() || values.get("name").is_some() {
        required(&values, "name")?;
    }
    if let Some(url) = values["url"].as_str() {
        let url = url.trim();
        let lower = url.to_ascii_lowercase();
        if !url.is_empty() && !lower.starts_with("https://") && !lower.starts_with("http://") {
            return Err(ApiError::invalid("url must start with http:// or https://"));
        }
        values["url"] = json!((!url.is_empty()).then_some(url));
    }
    if project_id.is_some() {
        if let Some(status) = values["status"].as_str()
            && !matches!(status, "active" | "completed" | "archived")
        {
            return Err(ApiError::bad("Invalid status"));
        }
        if let Some(priority) = values["priority"].as_str()
            && !matches!(priority, "low" | "normal" | "high" | "urgent")
        {
            return Err(ApiError::bad("Invalid priority"));
        }
    }
    if let Some(parent) = values["parent_id"].as_i64() {
        if parent == 0 {
            values["parent_id"] = Value::Null;
        } else {
            // Check ancestors in the same transaction that changes the link.
            let mut seen = HashSet::new();
            let mut ancestor = Some(parent);
            while let Some(next) = ancestor {
                if Some(next) == project_id || !seen.insert(next) {
                    return Err(ApiError::bad("Project cannot be its own parent"));
                }
                ancestor = tx
                    .one(PROJECTS, json!({"id":next}))
                    .await?
                    .ok_or_else(|| ApiError::bad("Parent project not found"))?["parent_id"]
                    .as_i64();
            }
        }
    }
    Ok(values)
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("projects:create")?;
    let mut tx = app.db.begin().await?;
    let data = changes(&mut tx, &input, None).await?;
    let row = tx.insert(PROJECTS, data).await?;
    tx.commit().await?;
    stats::detail(&app, &actor, row).await
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("projects:update")?;
    let mut tx = app.db.begin().await?;
    let row = current(&mut tx, pid).await?;
    let data = changes(&mut tx, &input, Some(pid)).await?;
    let row = if data == json!({}) {
        row
    } else {
        tx.update(PROJECTS, pid, data).await?
    };
    tx.commit().await?;
    stats::detail(&app, &actor, row).await
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    actor.require("projects:delete")?;
    let mut tx = app.db.begin().await?;
    current(&mut tx, pid).await?;
    tx.update_where(
        PROJECTS,
        json!({"parent_id":pid}),
        json!({"parent_id":null}),
    )
    .await?;
    for table in [
        ARCHIVES,
        QUEUE,
        "library_files",
        "library_folders",
        "pending_uploads",
    ] {
        tx.update_where(table, json!({"project_id":pid}), json!({"project_id":null}))
            .await?;
    }
    tx.delete_where(BOM, json!({"project_id":pid})).await?;
    tx.delete(PROJECTS, pid).await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"Project deleted"})))
}

#[derive(Deserialize)]
struct TemplateName {
    name: Option<String>,
}

async fn make_template(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    copy(&app, &actor, pid, true, None).await
}

async fn from_template(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(query): Query<TemplateName>,
) -> Reply {
    copy(&app, &actor, pid, false, query.name).await
}

async fn copy(
    app: &App,
    actor: &Actor,
    pid: i64,
    as_template: bool,
    name: Option<String>,
) -> Reply {
    actor.require("projects:create")?;
    let mut tx = app.db.begin().await?;
    let source = tx.one(PROJECTS, json!({"id":pid})).await?.ok_or_else(|| {
        if as_template {
            not_found()
        } else {
            ApiError::not_found("Template not found")
        }
    })?;
    if !as_template && source["is_template"] != true {
        return Err(ApiError::bad("Project is not a template"));
    }
    let mut data = fields(&source, CONTENT);
    let old_name = text(&source, "name");
    data["name"] = json!(if as_template {
        format!("{old_name} (Template)")
    } else {
        name.filter(|n| !n.is_empty())
            .unwrap_or_else(|| old_name.replace(" (Template)", ""))
    });
    data["is_template"] = json!(as_template);
    data["template_source_id"] = json!(pid);
    let row = tx.insert(PROJECTS, data).await?;
    for item in tx.find(BOM, json!({"project_id":pid})).await? {
        let mut item = fields(&item, bom::COPY_FIELDS);
        item["project_id"] = row["id"].clone();
        item["quantity_acquired"] = json!(0);
        tx.insert(BOM, item).await?;
    }
    tx.commit().await?;
    stats::detail(app, actor, row).await
}
