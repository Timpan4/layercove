use super::*;

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.post("/webhook/queue/add", add);
    r.get("/webhook/queue", queue);
    r.get("/webhook/printer/{printer_id}/status", status);
    r.post("/webhook/printer/{printer_id}/start", start);
    r.post("/webhook/printer/{printer_id}/stop", stop);
    r.post("/webhook/printer/{printer_id}/cancel", cancel);
}

fn authorize(actor: &Actor, permission: &str, printer: Option<i64>) -> ApiResult<()> {
    if actor.api_key_id.is_none() {
        return Err(ApiError::unauthorized("API key required"));
    }
    actor.require(permission)?;
    if let Some(pid) = printer {
        actor.printer(pid)?
    }
    Ok(())
}

#[derive(Deserialize)]
struct QueueFilter {
    printer_id: Option<i64>,
}

async fn queue(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<QueueFilter>,
) -> Response {
    authorize(&actor, "printers:read", filter.printer_id)?;
    let mut result = vec![];
    for printer in app.db.list("printers").await? {
        let pid = id(&printer)?;
        if filter.printer_id.is_some_and(|id| id != pid) || actor.printer(pid).is_err() {
            continue;
        }
        let mut items = app
            .db
            .find("print_queue", json!({"printer_id":pid}))
            .await?;
        items.retain(|v| matches!(string(v, "status"), "printing" | "pending"));
        items.sort_by_key(|r| (r["position"].as_i64(), r["id"].as_i64()));
        let pending = items.iter().filter(|v| v["status"] == "pending").count();
        let items: Vec<_> = items
            .iter()
            .map(|item| fields(item, &["id", "archive_id", "position", "status"]))
            .collect();
        result.push(json!({"printer_id":pid,"printer_name":printer["name"],"pending":pending,"printing":items.len()-pending,"items":items}));
    }
    Ok(Json(Value::Array(result)))
}

async fn add(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    let pid = input["printer_id"]
        .as_i64()
        .ok_or_else(|| ApiError::invalid("printer_id is required"))?;
    authorize(&actor, "queue:create", Some(pid))?;
    let aid = input["archive_id"]
        .as_i64()
        .ok_or_else(|| ApiError::invalid("archive_id is required"))?;
    let archive = app.db.get("print_archives", aid).await?;
    if let Some(source) = archive["printer_id"].as_i64() {
        actor.printer(source)?;
    }
    if !input["scheduled_time"].is_null() && parse_time(&input["scheduled_time"]).is_none() {
        return Err(ApiError::bad("Invalid scheduled_time format"));
    }
    let payload = fields(
        &input,
        &[
            "archive_id",
            "printer_id",
            "project_id",
            "scheduled_time",
            "require_previous_success",
            "auto_off_after",
        ],
    );
    let item = crate::queue::enqueue(&app, &actor, payload).await?;
    let mut result = fields(
        &item,
        &["id", "archive_id", "printer_id", "position", "status"],
    );
    result["message"] = json!(format!("Added to queue at position {}", item["position"]));
    Ok(Json(result))
}

async fn start(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    authorize(&actor, "printers:control", Some(pid))?;
    let mut tx = app.db.begin().await?;
    tx.get("printers", pid).await?;
    let item = tx
        .find("print_queue", json!({"printer_id":pid,"status":"pending"}))
        .await?
        .into_iter()
        .min_by_key(|item| (item["position"].as_i64(), item["id"].as_i64()))
        .ok_or_else(|| ApiError::not_found("No pending prints in queue"))?;
    // The scheduler owns dispatch, options and uploads.
    tx.update("print_queue", id(&item)?, json!({"manual_start":false}))
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"accepted","message":"Start request accepted for scheduling","queue_item_id":item["id"]}),
    ))
}

pub(super) fn normalized(s: &Value) -> &'static str {
    if s["connected"] != true {
        return "offline";
    }
    match string(s, "state").to_ascii_uppercase().as_str() {
        "RUNNING" | "PRINTING" => "printing",
        "PAUSE" | "PAUSED" => "paused",
        "PREPARE" | "PREPARING" | "SLICING" => "preparing",
        "FINISH" | "FINISHED" | "COMPLETE" | "COMPLETED" => "completed",
        "FAILED" | "ERROR" => "error",
        "STOP" | "STOPPED" | "CANCELLED" | "CANCELED" => "cancelled",
        "IDLE" | "READY" | "STANDBY" => "idle",
        "CONNECTING" => "connecting",
        "OFFLINE" => "offline",
        _ => "unknown",
    }
}

async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    authorize(&actor, "printers:read", Some(pid))?;
    let printer = app.db.get("printers", pid).await?;
    let s = app.status(pid).await?;
    let state = if s["connected"] == true
        || (!s["state"].is_null()
            && app
                .db
                .one("printer_snapshots", json!({"printer_id":pid}))
                .await?
                .is_some())
    {
        Some(normalized(&s))
    } else {
        None
    };
    Ok(Json(
        json!({"id":pid,"name":printer["name"],"connected":s["connected"]==true,"state":state,
        "current_print":s["filename"].as_str().or(s["current_print"].as_str()),
        "progress":s["progress"],"remaining_time":s.get("remaining_seconds").unwrap_or(&s["remaining_time"])}),
    ))
}

async fn stop(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    halt(&app, &actor, pid, false).await
}

async fn cancel(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    halt(&app, &actor, pid, true).await
}

async fn halt(app: &App, actor: &Actor, pid: i64, cancel: bool) -> Response {
    authorize(actor, "printers:control", Some(pid))?;
    let s = app.status(pid).await?;
    if s["connected"] != true {
        return Err(ApiError::unavailable("Printer not connected"));
    }
    let state = normalized(&s);
    if state != "printing" && !(cancel && state == "paused") {
        return Err(ApiError::conflict(if cancel {
            "No print to cancel"
        } else {
            "No print in progress"
        }));
    }
    let result = app.command(pid, "stop", json!({})).await?;
    if result == false || result["success"] == false {
        return Err(ApiError::new(502, "Printer rejected stop command"));
    }
    Ok(Json(
        json!({"message":if cancel{"Print cancelled"}else{"Print stopped"}}),
    ))
}
