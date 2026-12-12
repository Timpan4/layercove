use super::*;
use std::collections::HashMap;

fn terminal(s: &Value) -> bool {
    matches!(
        string(s),
        "completed" | "failed" | "cancelled" | "partial_failure"
    )
}
fn permitted(actor: &Actor, row: &Value) -> bool {
    scope(actor, row).is_ok()
        && (actor.printer_ids.is_none()
            || !array(&row["jobs"]).is_empty()
                && array(&row["jobs"]).iter().all(|j| {
                    j["assigned_printer_id"]
                        .as_i64()
                        .is_some_and(|id| actor.printer(id).is_ok())
                }))
}
pub(super) async fn notify(app: &App, body: &Value) {
    if app
        .publish(json!({"type":"pipeline_run_updated","run":body,"_user_id":body["created_by"]}))
        .await
        .is_err()
    {
        tracing::warn!("Failed to publish pipeline run update");
    }
}
pub(in crate::slicer) async fn publish(app: &App, key: i64) {
    if let Ok(body) = materialize(app, key).await {
        notify(app, &body).await;
    }
}
pub(in crate::slicer) async fn linked(tx: &mut Tx, job: &Value) -> ApiResult<Option<Value>> {
    let req = &job["request_snapshot"];
    // Older runs carry the ID at the top level. slice_job_id is not an
    // FK, so matching on it alone could pick an expired job's old run.
    let Some(rid) = req["_pipeline"]["run_id"]
        .as_i64()
        .or(req["pipeline_run_id"].as_i64())
    else {
        return Ok(None);
    };
    tx.one(RUN, json!({"id":rid,"slice_job_id":job["id"]}))
        .await
}
pub(in crate::slicer) async fn started(tx: &mut Tx, job: &Value) -> ApiResult<Option<i64>> {
    let Some(run) = linked(tx, job).await? else {
        return Ok(None);
    };
    let rid = id(&run)?;
    if run["status"] != "queued" {
        return Err(ApiError::conflict("Run no longer queued"));
    }
    if tx
        .update_where(
            RUN,
            json!({"id":rid,"status":"queued"}),
            json!({"status":"slicing","started_at":now()}),
        )
        .await?
        != 1
    {
        return Err(ApiError::conflict("Run no longer queued"));
    }
    Ok(Some(rid))
}
pub(in crate::slicer) async fn failed(
    tx: &mut Tx,
    job: &Value,
    message: &str,
) -> ApiResult<Option<i64>> {
    let Some(run) = linked(tx, job).await? else {
        return Ok(None);
    };
    if terminal(&run["status"]) {
        return Ok(None);
    }
    let rid = id(&run)?;
    let fields = json!({"status":"failed","error_message":format!("Slice failed: {message}"),"completed_at":now()});
    if tx
        .update_where(
            RUN,
            json!({"id":rid,"status":run["status"]}),
            fields.clone(),
        )
        .await?
        != 1
    {
        return Err(ApiError::conflict("Run changed during failure"));
    }
    tx.update_where(
        JOB,
        json!({"pipeline_run_id":rid,"status":"pending"}),
        fields,
    )
    .await?;
    Ok(Some(rid))
}
pub(in crate::slicer) async fn dispatch(tx: &mut Tx, rid: i64, artifact: i64) -> ApiResult<()> {
    let run = tx.get(RUN, rid).await?;
    if run["status"] != "slicing" {
        return Err(ApiError::conflict("Run no longer slicing"));
    }
    if tx
        .update_where(
            RUN,
            json!({"id":rid,"status":"slicing"}),
            json!({"status":"dispatching","sliced_library_file_id":artifact}),
        )
        .await?
        != 1
    {
        return Err(ApiError::conflict("Run no longer slicing"));
    }
    let slice = tx
        .get("slice_jobs", positive(&run["slice_job_id"])?)
        .await?;
    let target = &slice["request_snapshot"]["_pipeline"];
    let mut copies = tx
        .find(JOB, json!({"pipeline_run_id":rid,"status":"pending"}))
        .await?;
    if target["run_id"] != rid || copies.is_empty() || run["copies"] != copies.len() {
        return Err(ApiError::conflict("Run assignments changed"));
    }
    copies.sort_by_key(|j| j["copy_index"].as_i64());
    let mut last: HashMap<Option<i64>, i64> = HashMap::new();
    for row in tx.find(QUEUE, json!({"status":"pending"})).await? {
        let n = last.entry(row["printer_id"].as_i64()).or_default();
        *n = (*n).max(row["position"].as_i64().unwrap_or_default());
    }
    let raw = slice["request_snapshot"]["destination_artifact_kind"] == "klipper_gcode";
    let mut checked = std::collections::HashSet::new();
    for copy in copies {
        let printer = copy["assigned_printer_id"].as_i64();
        if printer.is_none() && (target["class_queue"] != true || !target["model"].is_string()) {
            return Err(ApiError::conflict("Printer no longer available"));
        }
        if let Some(pid) = printer
            && checked.insert(pid)
        {
            let row = tx.get("printers", pid).await?;
            if row["is_active"] != true || raw != (row["provider"] == "moonraker") {
                return Err(ApiError::conflict("Printer disabled or changed provider"));
            }
        }
        let position = last.entry(printer).or_default();
        *position = position
            .checked_add(1)
            .filter(|n| i32::try_from(*n).is_ok())
            .ok_or_else(|| ApiError::conflict("Queue position limit exceeded"))?;
        let queue=tx.insert(QUEUE,json!({"printer_id":printer,"target_model":if printer.is_none(){target["model"].clone()}else{Value::Null},
            "library_file_id":artifact,"created_by_id":run["created_by"],"status":"pending","position":*position,"print_time_seconds":slice["result"]["print_time_seconds"]})).await?;
        tx.update(
            JOB,
            id(&copy)?,
            json!({"status":"queued","queue_entry_id":queue["id"],"dispatched_at":now()}),
        )
        .await?;
    }

    Ok(())
}

async fn selected(tx: &mut Tx, table: &str, field: &str, ids: Vec<i64>) -> ApiResult<Vec<Value>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut query = tx.select(table, &json!({}))?;
    query.in_ids(field, &ids)?;
    query.rows(tx).await
}

async fn indexed(tx: &mut Tx, table: &str, ids: Vec<i64>) -> ApiResult<HashMap<i64, Value>> {
    selected(tx, table, "id", ids)
        .await?
        .into_iter()
        .map(|r| Ok((id(&r)?, r)))
        .collect()
}

fn lookup<'a>(rows: &'a HashMap<i64, Value>, key: &Value) -> &'a Value {
    key.as_i64()
        .and_then(|i| rows.get(&i))
        .unwrap_or(&Value::Null)
}

// Fetch related rows once per page, including for the pipeline list's last runs.
async fn hydrate_many(tx: &mut Tx, rows: Vec<Value>, save: bool) -> ApiResult<Vec<(Value, bool)>> {
    let keys = |field: &str| rows.iter().filter_map(|r| r[field].as_i64()).collect();
    let pipelines = indexed(tx, PIPE, keys("pipeline_id")).await?;
    let archives = indexed(tx, "print_archives", keys("source_archive_id")).await?;
    let files = indexed(tx, "library_files", keys("source_library_file_id")).await?;
    let jobs = selected(tx, JOB, "pipeline_run_id", keys("id")).await?;
    let queues = indexed(
        tx,
        QUEUE,
        jobs.iter()
            .filter(|j| !terminal(&j["status"]))
            .filter_map(|j| j["queue_entry_id"].as_i64())
            .collect(),
    )
    .await?;
    let printers = indexed(
        tx,
        "printers",
        jobs.iter()
            .filter_map(|j| j["assigned_printer_id"].as_i64())
            .chain(queues.values().filter_map(|q| q["printer_id"].as_i64()))
            .collect(),
    )
    .await?;
    let mut grouped = HashMap::<i64, Vec<Value>>::new();
    for job in jobs {
        grouped
            .entry(positive(&job["pipeline_run_id"])?)
            .or_default()
            .push(job);
    }
    let mut result = Vec::with_capacity(rows.len());
    for mut run in rows {
        let rid = id(&run)?;
        run["pipeline_name"] = lookup(&pipelines, &run["pipeline_id"])["name"].clone();
        let src = if run["source_archive_id"].is_i64() {
            lookup(&archives, &run["source_archive_id"])
        } else {
            lookup(&files, &run["source_library_file_id"])
        };
        run["source_filename"] = src["print_name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map_or_else(|| src["filename"].clone(), |s| json!(s));
        let mut copies = grouped.remove(&rid).unwrap_or_default();
        copies.sort_by_key(|r| r["copy_index"].as_i64());
        let mut changed = false;
        let (mut complete, mut failed, mut cancelled, mut progress) =
            (0usize, 0usize, 0usize, 0usize);

        for copy in &mut copies {
            let prev = copy["status"].clone();
            if !terminal(&prev) {
                let q = lookup(&queues, &copy["queue_entry_id"]);
                if !q.is_null() {
                    if q["printer_id"].is_i64() {
                        copy["assigned_printer_id"] = q["printer_id"].clone();
                    }
                    copy["status"] = json!(match string(&q["status"]) {
                        "completed" => "completed",
                        "aborted" | "failed" => "failed",
                        "cancelled" | "skipped" => "cancelled",
                        "printing" => "printing",
                        _ => "queued",
                    });
                    if copy["status"] == "failed" {
                        copy["error_message"] = q["error_message"].clone();
                    }
                } else if !copy["dispatched_at"].is_null() || copy["queue_entry_id"].is_i64() {
                    copy["status"] = json!("cancelled");
                }
                if copy["status"] != prev {
                    if terminal(&copy["status"]) {
                        copy["completed_at"] = json!(now());
                    }
                    if save {
                        tx.update(
                            JOB,
                            id(copy)?,
                            fields(
                                copy,
                                &[
                                    "status",
                                    "assigned_printer_id",
                                    "error_message",
                                    "completed_at",
                                ],
                            ),
                        )
                        .await?;
                        changed = true;
                    }
                }
            }
            copy["assigned_printer_name"] =
                lookup(&printers, &copy["assigned_printer_id"])["name"].clone();
            match string(&copy["status"]) {
                "completed" => complete += 1,
                "cancelled" => cancelled += 1,
                "failed" => failed += 1,
                _ => progress += 1,
            }
        }
        let state = if copies.is_empty() || terminal(&run["status"]) {
            string(&run["status"])
        } else if progress > 0 {
            if run["status"] == "dispatching"
                && copies
                    .iter()
                    .any(|c| c["status"] == "printing" || terminal(&c["status"]))
            {
                "in_progress"
            } else {
                string(&run["status"])
            }
        } else if complete == copies.len() {
            "completed"
        } else if cancelled == copies.len() {
            "cancelled"
        } else if complete > 0 {
            "partial_failure"
        } else {
            "failed"
        }
        .to_owned();
        if run["status"] != state {
            run["status"] = json!(state);
            if terminal(&run["status"]) {
                run["completed_at"] = json!(now());
            }
            if save {
                tx.update(RUN, rid, fields(&run, &["status", "completed_at"]))
                    .await?;
                changed = true;
            }
        }
        merge(
            &mut run,
            json!({"jobs":copies,"copies_completed":complete,"copies_cancelled":cancelled,"copies_failed":failed,"copies_in_progress":progress}),
        );
        result.push((run, changed));
    }
    Ok(result)
}

async fn hydrate(tx: &mut Tx, run: Value, save: bool) -> ApiResult<(Value, bool)> {
    hydrate_many(tx, vec![run], save)
        .await?
        .pop()
        .ok_or_else(|| ApiError::internal("Missing pipeline run"))
}

pub(super) async fn visible_page(
    tx: &mut Tx,
    actor: &Actor,
    rows: Vec<Value>,
) -> ApiResult<Vec<Value>> {
    Ok(hydrate_many(tx, rows, false)
        .await?
        .into_iter()
        .map(|(r, _)| r)
        .filter(|r| permitted(actor, r))
        .collect())
}
pub(super) async fn materialize(app: &App, key: i64) -> ApiResult<Value> {
    let mut tx = app.db.pipeline_snapshot().await?;
    let row = tx.get(RUN, key).await?;
    let (body, _) = hydrate(&mut tx, row, false).await?;
    tx.commit().await?;
    Ok(body)
}
pub(in crate::slicer) async fn reconcile(app: &App) -> ApiResult<()> {
    for state in ["dispatching", "in_progress"] {
        for run in app.db.find(RUN, json!({"status":state})).await? {
            let mut tx = app.db.begin().await?;
            let Some(current) = tx.one(RUN, json!({"id":run["id"],"status":state})).await? else {
                continue;
            };
            let (body, changed) = hydrate(&mut tx, current, true).await?;
            tx.commit().await?;
            if changed {
                notify(app, &body).await;
            }
        }
    }
    Ok(())
}

#[derive(Default, Deserialize)]
pub(super) struct Filters {
    limit: Option<i64>,
    offset: Option<i64>,
    pipeline_id: Option<i64>,
    status: Option<String>,
    target_printer_id: Option<i64>,
    target_model_class: Option<String>,
}
async fn list(app: &App, actor: &Actor, q: Filters) -> Reply {
    actor.require("pipelines:read")?;
    let limit = q.limit.unwrap_or(25).clamp(1, 100) as usize;
    let offset = usize::try_from(q.offset.unwrap_or_default().max(0)).unwrap_or(usize::MAX);
    let mut filters = json!({});
    if let Some(pid) = q.pipeline_id {
        filters["pipeline_id"] = json!(pid);
    }
    if let Some(pid) = q.target_printer_id {
        filters["target_printer_id"] = json!(pid);
    }
    if let Some(model) = q.target_model_class {
        filters["target_model_class"] = json!(model);
    }
    let mut tx = app.db.pipeline_snapshot().await?;
    let (total, rows) = tx
        .pipeline_page(
            &filters,
            actor.printer_ids.as_deref(),
            q.status.as_deref(),
            limit,
            offset,
        )
        .await?;
    let runs = visible_page(&mut tx, actor, rows).await?;
    tx.commit().await?;
    Ok(Json(json!({"runs":runs,"total":total})))
}
pub(super) async fn list_all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Filters>,
) -> Reply {
    list(&app, &actor, q).await
}
pub(super) async fn list_for(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(mut q): Query<Filters>,
) -> Reply {
    q.pipeline_id = Some(pid);
    q.limit.get_or_insert(10);
    list(&app, &actor, q).await
}
pub(super) async fn get_run(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    actor.require("pipelines:read")?;
    let run = materialize(&app, key).await?;
    if !permitted(&actor, &run) {
        return Err(ApiError::not_found("Pipeline run not found"));
    }
    Ok(Json(run))
}
pub(super) async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("pipelines:write")?;
    reconcile(&app).await?;
    let mut tx = app.db.begin().await?;
    let mut deleted = 0;
    for run in tx.list(RUN).await? {
        if terminal(&run["status"])
            && permitted(&actor, &hydrate(&mut tx, run.clone(), false).await?.0)
        {
            tx.delete(RUN, id(&run)?).await?;
            deleted += 1;
        }
    }
    tx.commit().await?;
    Ok(Json(json!({"deleted":deleted})))
}
pub(super) async fn cancel(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    actor.require("pipelines:run")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(RUN, key).await?;
    let (run, _) = hydrate(&mut tx, row, true).await?;
    if !permitted(&actor, &run) {
        return Err(ApiError::not_found("Pipeline run not found"));
    }
    if terminal(&run["status"]) {
        tx.commit().await?;
        return Ok(Json(run));
    }
    let stamp = now();
    let mut active = 0;
    for job in array(&run["jobs"]) {
        if terminal(&job["status"]) {
            continue;
        }
        if let Some(qid) = job["queue_entry_id"].as_i64() {
            let mut cancelled = false;
            for status in ["pending", "queued"] {
                if tx
                    .update_where(
                        QUEUE,
                        json!({"id":qid,"status":status}),
                        json!({"status":"cancelled"}),
                    )
                    .await?
                    == 1
                {
                    cancelled = true;
                    break;
                }
            }
            if !cancelled {
                active += 1;
                continue;
            }
        }
        tx.update(
            JOB,
            id(job)?,
            json!({"status":"cancelled","completed_at":stamp}),
        )
        .await?;
    }
    if let Some(job) = run["slice_job_id"].as_i64()
        && let Some(slice) = tx.one("slice_jobs", json!({"id":job})).await?
        && !terminal(&slice["status"])
    {
        let expires = jobs::expiry(&mut tx, job).await?;
        let expected = json!({"id":job,"status":slice["status"]});
        let cancellation = json!({
            "status":"cancelled", "error_status":409, "error_code":"cancelled",
            "error_detail":"Cancelled by user", "completed_at":stamp, "expires_at":expires
        });
        if tx
            .update_where("slice_jobs", expected, cancellation)
            .await?
            != 1
        {
            return Err(ApiError::conflict("Slice changed during cancellation"));
        }
    }
    let changes = if active > 0 {
        json!({"status":"in_progress","error_message":format!("{active} active print(s) could not be cancelled")})
    } else {
        json!({"status":"cancelled","completed_at":stamp,"error_message":"Cancelled by user"})
    };
    if tx
        .update_where(RUN, json!({"id":key,"status":run["status"]}), changes)
        .await?
        != 1
    {
        return Err(ApiError::conflict("Run changed during cancellation"));
    }
    tx.commit().await?;
    let result = materialize(&app, key).await?;
    notify(&app, &result).await;
    Ok(Json(result))
}
pub(super) async fn retry(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Created {
    actor.require("pipelines:run")?;
    let row = materialize(&app, key).await?;
    if !permitted(&actor, &row) {
        return Err(ApiError::not_found("Pipeline run not found"));
    }
    let pid = row["pipeline_id"]
        .as_i64()
        .ok_or_else(|| ApiError::bad("Original pipeline was deleted"))?;
    let count = array(&row["jobs"])
        .iter()
        .filter(|j| matches!(string(&j["status"]), "failed" | "cancelled"))
        .count();
    if count == 0 {
        return Err(ApiError::bad("No failed copies to retry"));
    }
    let mut body = fields(&row, &["source_library_file_id", "source_archive_id"]);
    body["copies"] = json!(count);
    body["force"] = row["eligibility_overridden"].clone();
    launch(&app, &actor, pid, body, Some(key)).await
}
