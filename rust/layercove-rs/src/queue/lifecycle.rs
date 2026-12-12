use super::*;
use scheduler::Commands;

async fn notify(app: &App, event: Value) {
    if let Err(e) = app.publish(event).await {
        tracing::warn!(status=?e.status,"Queue event unavailable");
    }
}
// The same outbox as App::publish, included in the transition's commit so
// a restart cannot lose an acknowledgement or replay a completion.
async fn emit(tx: &mut Tx, event: Value) -> ApiResult<()> {
    tx.insert("app_events", json!({"event":event})).await?;
    Ok(())
}
fn event(item: &Value, kind: &str) -> Value {
    json!({"type":kind,"_user_id":attribution(item),"queue_item_id":item["id"],"printer_id":item["printer_id"]})
}
fn claimed(item: &Value) -> Value {
    json!({"id":item["id"],"printer_id":item["printer_id"],"status":"printing","provider_correlation_id":item["provider_correlation_id"]})
}

/// This is the only path which starts a physical print. A worker recovering
/// an existing claim calls observe, never send, even after an unknown result.
pub(super) async fn send(app: &App, pid: i64, payload: &Value) -> ApiResult<()> {
    let item = &payload["options"];
    let printer = app.db.get("printers", pid).await?;
    let archive = app
        .db
        .get(
            ARCHIVES,
            item["archive_id"]
                .as_i64()
                .ok_or_else(|| ApiError::bad("Missing print archive"))?,
        )
        .await?;
    let mut request = payload.clone();
    let staged = if printer["provider"] == "bambu" {
        let file = preparation::inject(app, item, &printer, &archive).await?;
        preparation::preheat(app, &printer, item, &archive).await?;
        file
    } else {
        None
    };
    let mut uploading = event(item, "queue_item_uploading");
    uploading["file_name"] = payload["filename"].clone();
    uploading["printer_name"] = printer["name"].clone();
    uploading["total_bytes"] = archive["file_size"].clone();
    if let Some(file) = &staged {
        request["file_path"] = json!(file.path());
        uploading["total_bytes"] = json!(file.as_file().metadata()?.len());
    }
    preparation::validated_status(app, pid, item).await?;
    notify(app, uploading).await;
    if app.shutdown.is_cancelled() {
        return Ok(());
    }
    let result = app.command(pid, "dispatch", request).await;
    drop(staged);
    let mut changes = json!({});
    let uncertain = match result {
        Ok(result)
            if result["provider_correlation_id"].is_null()
                || result["provider_correlation_id"] == item["provider_correlation_id"] =>
        {
            if result["provider_job_id"].is_string() {
                changes["provider_job_id"] = result["provider_job_id"].clone();
            }
            result["uncertain"] == true || result["started"] != true
        }
        _ => true,
    };
    if uncertain {
        changes["error_message"] =
            json!("Print start is uncertain. Waiting for printer confirmation. Do not resubmit.");
    }
    if printer["provider"] == "moonraker" {
        changes["start_reconcile_after"] = json!(Utc::now() + chrono::Duration::seconds(5));
    }
    let mut tx = app.db.begin().await?;
    if let Some(current) = tx.one(QUEUE, claimed(item)).await?
        && !current["start_reconcile_after"].is_null()
    {
        if changes != json!({}) {
            tx.update(QUEUE, id(item)?, changes).await?;
        }
        let mut stage = event(item, "queue_item_dispatch_stage");
        stage["stage"] = json!("awaiting_printer");
        stage["file_name"] = payload["filename"].clone();
        emit(&mut tx, stage).await?;
        tx.commit().await?;
    }
    Ok(())
}

fn observed_id(status: &Value) -> Option<&str> {
    status["provider_job_id"]
        .as_str()
        .or_else(|| status["subtask_id"].as_str())
        .filter(|s| !s.is_empty())
}
fn matches_job(item: &Value, status: &Value) -> bool {
    let expected = text(&item["provider_correlation_id"]);
    let correlation = text(&status["provider_correlation_id"]);
    if !correlation.is_empty() && !expected.is_empty() && expected != correlation {
        return false;
    }
    let identified = !expected.is_empty() && expected == correlation;
    let job = text(&item["provider_job_id"]);
    if !job.is_empty() {
        let path_match = job.starts_with("layercove/")
            && job == text(&status["filename"]).trim_start_matches('/');
        if let Some(observed) = observed_id(status) {
            return job == observed || path_match;
        }
        if path_match {
            return true;
        }
    }
    identified || (!expected.is_empty() && observed_id(status) == Some(expected))
}
fn active(state: &str) -> bool {
    matches!(
        state,
        "RUNNING" | "PREPARE" | "SLICING" | "PAUSE" | "PRINTING" | "PAUSED" | "PREPARING"
    )
}
fn terminal(state: &str) -> Option<&'static str> {
    match state {
        "FINISH" | "COMPLETED" | "COMPLETE" => Some("completed"),
        "FAILED" | "ERROR" => Some("failed"),
        "CANCELLED" | "CANCELED" | "STOPPED" | "ABORTED" => Some("cancelled"),
        _ => None,
    }
}

pub(super) async fn observe(
    app: &App,
    item: &Value,
    pid: i64,
    commands: &mut Commands,
) -> ApiResult<()> {
    let status = app.status(pid).await?;
    if !material::fresh(&status) {
        return Ok(());
    }
    let state = text(&status["state"]).to_ascii_uppercase();
    if matches_job(item, &status) {
        if active(&state) {
            if !item["start_reconcile_after"].is_null() {
                accept(app, item, pid, &status).await?;
            }
            if !item["cancel_requested_at"].is_null() && item["cancel_dispatched_at"].is_null() {
                stop(app, item, pid, commands).await?;
            }
            return Ok(());
        }
        if let Some(result) = terminal(&state) {
            return finish(app, item, pid, &status, result, true).await;
        }
    }
    // Never attribute another job's terminal, usage or progress to this one.
    // Wait for affirmative idle evidence and let in-flight uploads finish.
    if state != "IDLE" && terminal(&state).is_none() {
        return Ok(());
    }
    let due = timestamp(text(&item["start_reconcile_after"])).or_else(|| {
        timestamp(text(&item["started_at"]))
            .and_then(|t| t.checked_add_signed(chrono::Duration::seconds(270)))
    });
    if due.is_none_or(|t| t > Utc::now()) {
        return Ok(());
    }
    let commands = app
        .db
        .find(
            "device_commands",
            json!({"printer_id":pid,"operation":"dispatch"}),
        )
        .await?;
    if commands.iter().any(|c| {
        matches!(
            text(&c["status"]),
            "pending" | "running" | "processing" | "claimed"
        ) && c["payload"]["options"]["provider_correlation_id"] == item["provider_correlation_id"]
    }) {
        return Ok(());
    }
    finish(app, item, pid, &Value::Null, "failed", false).await
}

async fn accept(app: &App, item: &Value, pid: i64, status: &Value) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let Some(row) = tx.one(QUEUE, claimed(item)).await? else {
        return Ok(());
    };
    if row["start_reconcile_after"].is_null() || !matches_job(&row, status) {
        return Ok(());
    }
    let mut changes = json!({"start_reconcile_after":null,"error_message":null});
    if let Some(job) = observed_id(status) {
        changes["provider_job_id"] = json!(job);
    }
    tx.update(QUEUE, id(item)?, changes).await?;
    if let Some(aid) = row["archive_id"].as_i64()
        && let Some(subtask) = status["subtask_id"].as_str().filter(|s| s.len() <= 64)
    {
        tx.update(ARCHIVES, aid, json!({"subtask_id":subtask}))
            .await?;
    }
    emit(&mut tx, event(item, "queue_item_acked")).await?;
    let mut data = fields(
        status,
        &[
            "filename",
            "subtask_name",
            "subtask_id",
            "provider_job_id",
            "progress",
        ],
    );
    data["status"] = json!("printing");
    data["correlation_id"] = item["provider_correlation_id"].clone();
    data["archive_id"] = row["archive_id"].clone();
    data["queue_item_id"] = row["id"].clone();
    emit(
        &mut tx,
        json!({"type":"print_start","printer_id":pid,"data":data}),
    )
    .await?;
    tx.commit().await?;
    if let Some(aid) = row["archive_id"].as_i64() {
        let mut options = row;
        decode_arrays(&mut options);
        let mapping = options["ams_mapping"]
            .as_array()
            .map(|_| &options["ams_mapping"]);
        if let Err(e) = crate::spools::print_started(app, pid, aid, status, mapping).await {
            tracing::warn!(printer_id=pid,status=?e.status,"Spoolman start accounting failed");
        }
    }
    Ok(())
}

async fn stop(app: &App, item: &Value, pid: i64, commands: &mut Commands) -> ApiResult<()> {
    let status = app.status(pid).await?;
    if !material::fresh(&status)
        || !active(&text(&status["state"]).to_ascii_uppercase())
        || !matches_job(item, &status)
    {
        return Ok(());
    }
    let mut tx = app.db.begin().await?;
    let Some(current) = tx.one(QUEUE, claimed(item)).await? else {
        return Ok(());
    };
    let Some(job) = current["provider_job_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| observed_id(&status))
    else {
        return Ok(());
    };
    let correlation = text(&current["provider_correlation_id"]);
    let unique_path = job.starts_with(&format!("layercove/{correlation}/"))
        && text(&status["filename"]).trim_start_matches('/') == job;
    if correlation.is_empty()
        || status["provider_correlation_id"] != correlation
        || (observed_id(&status) != Some(job) && !unique_path)
    {
        return Ok(());
    }
    let mut filters = claimed(item);
    filters["cancel_dispatched_at"] = Value::Null;
    filters["cancel_requested_at"] = item["cancel_requested_at"].clone();
    if tx
        .update_where(QUEUE, filters, json!({"cancel_dispatched_at":now()}))
        .await?
        == 1
    {
        tx.commit().await?;
        let payload = json!({"queue_item_id":item["id"],"provider_correlation_id":correlation,"provider_job_id":job});
        let app = app.clone();
        commands.spawn(async move {
            app.command(pid, "print/stop", payload).await?;
            Ok(())
        });
    }
    Ok(())
}

fn duration(item: &Value, status: &Value, end: DateTime<Utc>) -> i64 {
    status["elapsed_time"]
        .as_i64()
        .filter(|n| *n >= 0)
        .or_else(|| timestamp(text(&item["started_at"])).map(|start| (end - start).num_seconds()))
        .unwrap_or_default()
        .clamp(0, i64::from(i32::MAX))
}

async fn finish(
    app: &App,
    item: &Value,
    pid: i64,
    status: &Value,
    result: &str,
    observed: bool,
) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let Some(row) = tx.one(QUEUE, claimed(item)).await? else {
        return Ok(());
    };
    if observed && !matches_job(&row, status) || !observed && row != *item {
        return Ok(());
    }
    let printer = tx.get("printers", pid).await?;
    let outcome = if !row["cancel_requested_at"].is_null() && result != "completed" {
        "cancelled"
    } else {
        result
    };
    let reason = match outcome {
        "cancelled" => Some("Print cancelled"),
        "failed" if !observed => {
            Some("Printer could not confirm the queued job. Check the printer before retrying.")
        }
        "failed" => Some("Print failed"),
        _ => None,
    };
    let end = Utc::now();
    let elapsed = duration(&row, status, end);
    let mut patch = json!({"status":outcome,"completed_at":end,"error_message":reason,"start_reconcile_after":null});
    if let Some(job) = observed_id(status) {
        patch["provider_job_id"] = json!(job);
    }
    tx.update(QUEUE, id(&row)?, patch).await?;
    let mut archive = Value::Null;
    if let Some(aid) = row["archive_id"].as_i64() {
        archive = tx
            .update(
                ARCHIVES,
                aid,
                json!({"status":outcome,"completed_at":end,"printer_id":pid}),
            )
            .await?;
        if observed {
            archive["ams_mapping"] = row["ams_mapping"].clone();
            archive["last_progress"] = status["progress"].clone();
            crate::inventory::record_usage(&mut tx, pid, &archive).await?;
            archive = tx.get(ARCHIVES, aid).await?;
        }
    }
    if outcome == "completed"
        && let Some(lid) = row["library_file_id"].as_i64()
    {
        let lib = tx.get(LIBRARY, lid).await?;
        let count = lib["print_count"]
            .as_i64()
            .unwrap_or_default()
            .saturating_add(1)
            .min(i64::from(i32::MAX));
        tx.update(
            LIBRARY,
            lid,
            json!({"print_count":count,"last_printed_at":end}),
        )
        .await?;
    }
    let runtime = printer["runtime_seconds"].as_i64().unwrap_or_default();
    let mut printer_changes = json!({});
    if observed {
        printer_changes["runtime_seconds"] =
            json!(runtime.saturating_add(elapsed).min(i64::from(i32::MAX)));
        printer_changes["last_runtime_update"] = json!(end);
    }
    if scheduler::plate_gate(&mut tx).await? {
        printer_changes["awaiting_plate_clear"] = json!(true);
    }
    if printer_changes != json!({}) {
        tx.update("printers", pid, printer_changes).await?;
    }
    let uid = attribution(&row);
    let username = if let Some(n) = uid {
        tx.get("users", n).await?["username"].take()
    } else {
        Value::Null
    };
    let filename = archive["filename"]
        .as_str()
        .or(status["filename"].as_str())
        .unwrap_or_default();
    let name = archive["print_name"]
        .as_str()
        .filter(|n| !n.is_empty())
        .unwrap_or(filename)
        .chars()
        .take(255)
        .collect::<String>();
    let mut entry = json!({"archive_id":row["archive_id"],"print_name":name,"printer_id":pid,"printer_name":printer["name"],
        "status":outcome,"started_at":row["started_at"],"completed_at":end,"duration_seconds":elapsed,
        "failure_reason":reason,"thumbnail_path":archive["thumbnail_path"],"created_by_id":uid,"created_by_username":username});
    for field in [
        "filament_type",
        "filament_color",
        "filament_used_grams",
        "cost",
        "energy_kwh",
        "energy_cost",
    ] {
        entry[field] = archive[field].clone();
    }
    if let Some(color) = entry["filament_color"].as_str() {
        entry["filament_color"] = json!(color.chars().take(50).collect::<String>());
    }
    tx.insert(LOG, entry).await?;
    if let Some(batch_id) = row["batch_id"].as_i64() {
        let members = tx.find(QUEUE, json!({"batch_id":batch_id})).await?;
        if !members
            .iter()
            .any(|i| matches!(text(&i["status"]), "pending" | "printing" | "skipped"))
        {
            tx.update_where(
                BATCHES,
                json!({"id":batch_id,"status":"active"}),
                json!({"status":"completed"}),
            )
            .await?;
        }
    }
    if let Some(reason) = reason {
        let mut failed = event(&row, "queue_item_failed");
        failed["reason"] = json!(reason);
        emit(&mut tx, failed).await?;
    } else if !row["start_reconcile_after"].is_null() {
        emit(&mut tx, event(&row, "queue_item_acked")).await?;
    }
    if let Some(aid) = row["archive_id"].as_i64() {
        emit(
            &mut tx,
            json!({"type":"archive_updated","data":{"id":aid,"status":outcome}}),
        )
        .await?;
    }
    let data = json!({"status":outcome,"filename":filename,"subtask_name":name,"archive_id":row["archive_id"],"queue_item_id":row["id"],"auto_off_after":row["auto_off_after"],"correlation_id":row["provider_correlation_id"],"progress":status["progress"]});
    emit(
        &mut tx,
        json!({"type":"print_complete","printer_id":pid,"data":data}),
    )
    .await?;
    if observed && row["auto_off_after"] == true && outcome != "completed" {
        emit(&mut tx, json!({"type":"queue_auto_off","printer_id":pid})).await?;
    }
    tx.commit().await?;
    if let Some(aid) = row["archive_id"].as_i64()
        && let Err(e) =
            crate::spools::print_finished(app, pid, aid, status, outcome == "completed").await
    {
        tracing::warn!(printer_id=pid,status=?e.status,"Spoolman completion accounting failed");
    }
    Ok(())
}
