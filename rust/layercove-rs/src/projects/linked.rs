use super::*;

#[derive(Deserialize)]
pub(super) struct Page {
    limit: Option<usize>,
    #[serde(default)]
    offset: usize,
}

pub(super) fn newest(rows: &mut [Value]) {
    rows.sort_by(|a, b| text(b, "created_at").cmp(text(a, "created_at")));
}

async fn rows(app: &App, actor: &Actor, pid: i64, table: &str) -> ApiResult<Vec<Value>> {
    let mut rows = app.db.find(table, json!({"project_id":pid})).await?;
    rows.retain(|r| r["deleted_at"].is_null() && allowed_printer(actor, r));
    Ok(rows)
}

pub(super) async fn archives(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(page): Query<Page>,
) -> Reply {
    actor.require("projects:read")?;
    project(&app, pid).await?;
    let mut archives = rows(&app, &actor, pid, ARCHIVES).await?;
    newest(&mut archives);
    let slice = archives
        .into_iter()
        .skip(page.offset)
        .take(page.limit.unwrap_or(100))
        .collect();
    Ok(Json(Value::Array(
        crate::archives::responses(&app, &actor, slice).await?,
    )))
}

pub(super) async fn queue(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    actor.require("projects:read")?;
    project(&app, pid).await?;
    let mut items = rows(&app, &actor, pid, QUEUE).await?;
    items.sort_by_key(|r| r["position"].as_i64());
    Ok(Json(Value::Array(items)))
}

pub(super) async fn add_archives(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    link(&app, &actor, pid, ARCHIVES, &input["archive_ids"], false).await
}

pub(super) async fn add_queue(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    link(&app, &actor, pid, QUEUE, &input["queue_item_ids"], false).await
}

pub(super) async fn remove_archives(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    link(&app, &actor, pid, ARCHIVES, &input["archive_ids"], true).await
}

async fn link(app: &App, actor: &Actor, pid: i64, table: &str, ids: &Value, remove: bool) -> Reply {
    actor.require("projects:update")?;
    let ids = ids
        .as_array()
        .ok_or_else(|| ApiError::invalid("Expected a list of IDs"))?;
    let mut tx = app.db.begin().await?;
    if !remove {
        current(&mut tx, pid).await?;
    }
    let mut changed = 0;
    for key in ids {
        let key = key
            .as_i64()
            .ok_or_else(|| ApiError::invalid("Invalid ID"))?;
        let Some(row) = tx.one(table, json!({"id":key})).await? else {
            continue;
        };
        if remove && row["project_id"] != pid {
            continue;
        }
        if let Some(printer) = row["printer_id"].as_i64() {
            actor.printer(printer)?;
        }
        tx.update(table, key, json!({"project_id":(!remove).then_some(pid)}))
            .await?;
        changed += 1;
    }
    tx.commit().await?;
    let message = if remove {
        format!("Removed {changed} archives from project")
    } else if table == QUEUE {
        format!("Added {changed} queue items to project")
    } else {
        format!("Added {changed} archives to project")
    };
    Ok(Json(json!({"message":message})))
}

fn timestamp<'a>(row: &'a Value, field: &str) -> &'a Value {
    if row[field].is_null() {
        &row["created_at"]
    } else {
        &row[field]
    }
}

pub(super) async fn timeline(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(page): Query<Page>,
) -> Reply {
    actor.require("projects:read")?;
    let p = project(&app, pid).await?;
    let limit = page.limit.unwrap_or(50);
    let mut events = vec![
        json!({"event_type":"project_created","timestamp":p["created_at"],"title":"Project created",
        "description":format!("Project '{}' was created",text(&p,"name")),"metadata":null}),
    ];
    let mut archives = rows(&app, &actor, pid, ARCHIVES).await?;
    newest(&mut archives);
    let mut names = HashMap::new();
    for a in &archives {
        names.insert(id(a)?, a["print_name"].clone());
    }
    for a in archives.iter().take(limit) {
        let (kind, title) = match text(a, "status") {
            "completed" => ("print_completed", "Print completed"),
            "failed" => ("print_failed", "Print failed"),
            _ => continue,
        };
        let mut metadata = json!({"archive_id":a["id"]});
        if a["status"] == "completed" {
            metadata["print_time_hours"] = json!(stats::round(
                number(a, "print_time_seconds") / 3600.0,
                100.0
            ));
            metadata["filament_grams"] =
                json!(stats::round(number(a, "filament_used_grams"), 10.0));
        }
        events.push(json!({
            "event_type":kind, "title":title, "timestamp":timestamp(a,"completed_at"),
            "description":a["print_name"], "metadata":metadata
        }));
    }
    let mut queue = rows(&app, &actor, pid, QUEUE).await?;
    newest(&mut queue);
    for item in queue.iter().take(limit) {
        let (kind, title, time) = match text(item, "status") {
            "pending" => ("queued", "Added to queue", &item["created_at"]),
            "printing" => (
                "print_started",
                "Print started",
                timestamp(item, "started_at"),
            ),
            _ => continue,
        };
        // print_queue stores references to the source, not a print_name.
        let name = if let Some(aid) = item["archive_id"].as_i64() {
            if !names.contains_key(&aid)
                && let Some(a) = app.db.one(ARCHIVES, json!({"id":aid})).await?
                && allowed_printer(&actor, &a)
            {
                names.insert(aid, a["print_name"].clone());
            }
            names.get(&aid).cloned()
        } else if let Some(fid) = item["library_file_id"].as_i64() {
            app.db
                .one("library_files", json!({"id":fid}))
                .await?
                .map(|mut f| f["filename"].take())
        } else {
            None
        };
        events.push(json!({
            "event_type":kind, "title":title, "timestamp":time,
            "description":name, "metadata":{"queue_item_id":item["id"]}
        }));
    }
    events.sort_by(|a, b| text(b, "timestamp").cmp(text(a, "timestamp")));
    events.truncate(limit);
    Ok(Json(Value::Array(events)))
}
