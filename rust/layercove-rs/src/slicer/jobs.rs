use super::*;
use chrono::{DateTime, Utc};
use std::path::PathBuf;
use tokio::time::{MissedTickBehavior, interval};

pub(super) struct Source {
    pub kind: &'static str,
    pub id: i64,
    pub row: Value,
    pub filename: String,
    pub path: Option<PathBuf>,
    pub name: String,
}

impl Source {
    pub fn calibration(id: i64, step: &str) -> Self {
        Self {
            kind: "calibration_session",
            id,
            row: Value::Null,
            path: None,
            name: format!("{step} calibration"),
            filename: format!("{step}-calibration.drc"),
        }
    }
    pub async fn load(app: &App, actor: &Actor, kind: &str, key: i64) -> ApiResult<Self> {
        let (kind, table, action) = match kind {
            "archive" => ("archive", "print_archives", "archives:read"),
            "library" | "library_file" => ("library_file", "library_files", "library:read"),
            _ => return Err(invalid("Invalid source type")),
        };
        let row = app.db.get(table, key).await?;
        if !row["deleted_at"].is_null() {
            return Err(ApiError::not_found("Source was deleted"));
        }
        if !actor.can_access(action, row["created_by_id"].as_i64()) {
            return Err(ApiError::not_found("Source not found"));
        }
        if let Some(pid) = row["printer_id"].as_i64() {
            actor.printer(pid)?;
        }
        let source = row["source_3mf_path"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| string(&row["file_path"]));
        if source.is_empty() {
            return Err(ApiError::bad("No source file to slice"));
        }
        let path = app.file(source)?;
        if !path.is_file() {
            return Err(ApiError::not_found("Source file missing on disk"));
        }
        let raw = string(&row["filename"]);
        let ext = if kind == "archive" && row["source_3mf_path"].is_string() {
            path.extension()
                .and_then(|v| v.to_str())
                .unwrap_or("3mf")
                .to_ascii_lowercase()
        } else {
            raw.rsplit_once('.')
                .map(|(_, e)| e.to_ascii_lowercase())
                .unwrap_or_default()
        };
        if !matches!(ext.as_str(), "stl" | "step" | "stp" | "3mf") {
            return Err(ApiError::bad("Source file must be STL, 3MF, or STEP"));
        }
        let display = if kind == "archive" {
            string(&row["print_name"])
        } else {
            string(&row["file_metadata"]["print_name"])
        }
        .trim();
        let name = if kind == "archive" && !display.is_empty() {
            display
        } else {
            raw
        }
        .to_owned();
        let base = if display.is_empty() {
            raw.rsplit_once('.').map_or(raw, |(s, _)| s)
        } else {
            display
        };
        let safe = base
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .trim_matches([' ', '.']);
        if safe.is_empty() || safe.chars().any(char::is_control) {
            return Err(ApiError::bad("Invalid source name"));
        }
        let filename = format!("{safe}.{ext}");
        Ok(Self {
            kind,
            id: key,
            row,
            path: Some(path),
            filename,
            name,
        })
    }
}

fn expired(row: &Value) -> bool {
    row["expires_at"].as_str().is_some_and(|s| {
        DateTime::parse_from_rfc3339(s).map_or_else(|_| s < now().as_str(), |v| v <= Utc::now())
    })
}
pub(super) fn verified(job: &Value) -> Option<Value> {
    let snapshot = &job["request_snapshot"];
    if !matches!(string(&job["source_kind"]), "archive" | "library_file")
        || !snapshot.is_object()
        || job["request_fingerprint"] != digest(snapshot)
        || request::normalize(snapshot).is_err()
    {
        return None;
    }
    let mut public = snapshot.clone();
    public.as_object_mut()?.retain(|k, _| !k.starts_with('_'));
    Some(public)
}

pub(super) async fn visible(app: &App, actor: &Actor, key: i64) -> ApiResult<Value> {
    let job = app
        .db
        .one("slice_jobs", json!({"id":key}))
        .await?
        .filter(|r| !expired(r))
        .ok_or_else(not_found)?;
    let owner = job["owner_id"].as_i64();
    let action = match string(&job["source_kind"]) {
        "calibration_session" => {
            actor.require("printers:read")?;
            if actor.api_key_id.is_some() {
                return Err(ApiError::forbidden("API keys cannot read calibration jobs"));
            }
            if owner != actor.user_id {
                return Err(not_found());
            }
            return Ok(job);
        }
        "library_file" => "library:read",
        "archive" => "archives:read",
        _ => return Err(not_found()),
    };
    if !actor.has(&format!("{action}_all")) {
        actor.require(&format!("{action}_own"))?;
    }
    if !actor.can_access(action, owner) {
        return Err(not_found());
    }
    if let Some(pid) = job["request_snapshot"]["catalog_printer_id"].as_i64() {
        actor.printer(pid)?;
    }
    Ok(job)
}
pub(super) async fn get(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> ApiResult<Json<Value>> {
    let job = visible(&app, &actor, key).await?;
    let mut body = fields(
        &job,
        &[
            "status",
            "source_id",
            "source_name",
            "schema_hash",
            "request_fingerprint",
            "created_at",
            "started_at",
            "completed_at",
            "progress",
            "result",
            "error_status",
            "error_code",
            "error_detail",
        ],
    );
    body["job_id"] = json!(key);
    body["kind"] = job["source_kind"].clone();
    body["request_snapshot"] = json!(verified(&job));
    body["calibration_contract"] = job["request_snapshot"]["calibration_contract"].clone();
    body["provenance"] = if let Some(row) = app
        .db
        .one("slicer_job_provenance", json!({"slice_job_id":key}))
        .await?
    {
        let mut p = fields(
            &row,
            &[
                "printer_revision_id",
                "process_revision_id",
                "filament_revision_ids",
                "selection_evidence",
                "created_at",
            ],
        );
        p["state"] = row["provenance_state"].clone();
        p
    } else {
        Value::Null
    };
    Ok(Json(body))
}
pub(super) async fn reslice(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    let job = visible(&app, &actor, key).await?;
    Ok(Json(catalog::history(&app, &actor, &job, &input).await?))
}

pub(super) async fn insert(
    tx: &mut Tx,
    actor: &Actor,
    source: &Source,
    req: &Value,
    provenance: &Value,
) -> ApiResult<i64> {
    let mut req = req.clone();
    if let Some(key) = actor.api_key_id {
        req["_api_key_id"] = json!(key);
    }
    let job=tx.insert("slice_jobs",json!({
        "owner_id":actor.user_id,"source_kind":source.kind,"source_id":source.id,"source_name":source.name,
        "request_snapshot":req,"request_fingerprint":digest(&req),"schema_hash":req["schema_hash"],
        "status":"pending","created_at":now()
    })).await?;
    let key = id(&job)?;
    let mut prov = fields(
        provenance,
        &[
            "provenance_state",
            "printer_revision_id",
            "process_revision_id",
            "filament_revision_ids",
            "selection_evidence",
        ],
    );
    prov["slice_job_id"] = json!(key);
    if provenance["evaluation"].is_object() {
        let eval = fields(
            &provenance["evaluation"],
            &[
                "printer_id",
                "binding_id",
                "readiness_state",
                "selected_revision_ids",
                "compatibility_evidence",
                "nozzle_evidence",
                "acknowledgement",
            ],
        );
        prov["selection_evaluation_id"] =
            tx.insert("slicer_selection_evaluations", eval).await?["id"].clone();
    }
    tx.insert("slicer_job_provenance", prov).await?;
    Ok(key)
}

/// Accept a slice from either storage controller. The persisted snapshot is
/// sufficient to pick it up on the worker, even on a different replica.
pub async fn slice(
    app: &App,
    actor: &Actor,
    source: &str,
    id: i64,
    input: Value,
) -> ApiResult<Value> {
    actor.require("library:upload")?;
    let src = Source::load(app, actor, source, id).await?;
    let mut req = request::normalize(&input)?;
    let provenance = catalog::select(app, actor, &src, &mut req).await?;
    let mut tx = app.db.begin().await?;
    let key = insert(&mut tx, actor, &src, &req, &provenance).await?;
    tx.commit().await?;
    Ok(json!({"job_id":key,"status":"pending","status_url":format!("/api/v1/slice-jobs/{key}")}))
}

pub(super) async fn expiry(tx: &mut Tx, key: i64) -> ApiResult<Value> {
    if tx
        .one(
            "slicer_job_provenance",
            json!({"slice_job_id":key,"provenance_state":"resolved"}),
        )
        .await?
        .is_some()
    {
        Ok(Value::Null)
    } else {
        Ok(json!(
            (Utc::now() + chrono::Duration::minutes(30)).to_rfc3339()
        ))
    }
}

async fn fail(app: &App, key: i64, err: ApiError, code: &str) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let state = tx.get("slice_jobs", key).await?;
    if !matches!(string(&state["status"]), "running" | "cancel-requested") {
        return Ok(());
    }
    let expires = expiry(&mut tx, key).await?;
    let cancelled = state["status"] == "cancel-requested";
    let detail = if err.status == StatusCode::INTERNAL_SERVER_ERROR {
        "Slice job failed internally"
    } else {
        &err.detail
    };
    tx.update("slice_jobs",key,json!({"status":if cancelled{"cancelled"}else{"failed"},"completed_at":now(),
        "error_detail":detail,"error_status":err.status.as_u16(),"error_code":code,"expires_at":expires})).await?;
    let run = pipelines::failed(&mut tx, &state, detail).await?;
    tx.commit().await?;
    if let Some(run) = run {
        pipelines::publish(app, run).await;
    }
    Ok(())
}
pub(super) async fn authority(app: &App, job: &Value) -> ApiResult<Actor> {
    let req = &job["request_snapshot"];
    let actor =
        crate::auth::reload_actor(app, job["owner_id"].as_i64(), req["_api_key_id"].as_i64())
            .await?;
    if json!(actor.user_id) != job["owner_id"] {
        return Err(ApiError::forbidden("Job owner changed"));
    }
    if let Some(pid) = req["catalog_printer_id"].as_i64() {
        actor.printer(pid)?;
    }
    if req["_pipeline"].is_object() {
        actor.require("pipelines:run")?;
        let jobs = app
            .db
            .find(
                "pipeline_jobs",
                json!({"pipeline_run_id":req["_pipeline"]["run_id"]}),
            )
            .await?;
        for item in jobs {
            if let Some(pid) = item["assigned_printer_id"].as_i64() {
                actor.printer(pid)?;
            } else if actor.printer_ids.is_some() {
                return Err(ApiError::forbidden("Printer outside API key scope"));
            }
        }
    } else if job["source_kind"] == "calibration_session" {
        actor.require("printers:read")?;
        actor.require("settings:update")?;
    } else {
        actor.require("library:upload")?;
    }
    catalog::cloud_access(&actor, req)?;
    Ok(actor)
}
async fn perform(app: &App, job: &Value) -> ApiResult<()> {
    let req = &job["request_snapshot"];
    if !req.is_object() || digest(req) != job["request_fingerprint"] {
        return Err(ApiError::unavailable("Missing or invalid job snapshot"));
    }
    let actor = authority(app, job).await?;
    let source = if job["source_kind"] == "calibration_session" {
        let session = app
            .db
            .get("calibration_sessions", positive(&job["source_id"])?)
            .await?;
        let step = required(&req["calibration"], "step")?;
        if session["runs"][step] != job["id"]
            || session["owner_id"] != job["owner_id"]
            || req["calibration_contract"] != "3"
        {
            return Err(ApiError::conflict("Calibration session changed"));
        }
        Source::calibration(id(&session)?, step)
    } else {
        request::normalize(req)?;
        Source::load(
            app,
            &actor,
            string(&job["source_kind"]),
            positive(&job["source_id"])?,
        )
        .await?
    };
    let profiles = catalog::resolve(app, &actor, job).await?;
    let artifact = sidecar::execute(app, job, &source, profiles).await?;
    output::persist(app, job, source, artifact).await
}
async fn process(app: &App, job: Value) -> ApiResult<()> {
    let key = id(&job)?;
    let mut tx = app.db.begin().await?;
    let n = tx
        .update_where(
            "slice_jobs",
            json!({"id":key,"status":"pending"}),
            json!({"status":"running","started_at":now()}),
        )
        .await?;
    if n == 0 {
        return Ok(());
    }
    let run = pipelines::started(&mut tx, &job).await?;
    tx.commit().await?;
    if let Some(run) = run {
        pipelines::publish(app, run).await;
    }
    if let Err(e) = perform(app, &job).await {
        let code = match e.status.as_u16() {
            409 if job["schema_hash"].is_string() => "slicer_schema_mismatch",
            500 => "unexpected_error",
            _ => "slice_failed",
        };
        fail(app, key, e, code).await?;
    }
    Ok(())
}

/// The parent owns the cluster lock. A previously running HTTP request
/// cannot be resumed. Pending snapshots have not yet made external calls.
pub async fn worker(app: App) -> ApiResult<()> {
    for status in ["running", "cancel-requested"] {
        for job in app.db.find("slice_jobs", json!({"status":status})).await? {
            fail(
                &app,
                id(&job)?,
                ApiError::unavailable("Slicer worker restarted before the job completed"),
                "worker_restarted",
            )
            .await?;
        }
    }
    let mut tick = interval(Duration::from_millis(300));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut maintenance = interval(Duration::from_secs(60));
    let mut reconcile = interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            biased;
            _=app.shutdown.cancelled()=>return Ok(()),
            _=maintenance.tick()=>{
                for job in app.db.list("slice_jobs").await?.iter().filter(|j|expired(j)){
                    app.db.delete_where("slice_jobs",json!({"id":job["id"],"expires_at":job["expires_at"]})).await?;
                }
            },
            _=reconcile.tick()=>pipelines::reconcile(&app).await?,
            _=tick.tick()=>{
                let rows=app.db.find("slice_jobs",json!({"status":"pending"})).await?;
                if let Some(job)=rows.into_iter().min_by_key(|r|r["id"].as_i64()){
                    process(&app,job).await?;
                }
            }
        }
    }
}
