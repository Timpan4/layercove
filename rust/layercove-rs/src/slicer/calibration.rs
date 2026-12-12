//! Versioned, owner-only calibration sessions. Every edit rechecks the
//! session and its associated queue items in a serialized transaction.
use super::*;
mod evidence;
mod filament;
mod generate;
use filament::{create, generic, save, switch};
use generate::{generate, print};

const SESSIONS: &str = "calibration_sessions";
const STEPS: [&str; 5] = [
    "temperature",
    "flow_rate",
    "pressure_advance",
    "retraction",
    "volumetric_flow",
];
const SETTINGS: [&str; 5] = [
    "nozzle_temperature",
    "filament_flow_ratio",
    "pressure_advance",
    "filament_retraction_length",
    "filament_max_volumetric_speed",
];
const CHANGED: &str = "Session changed in another tab. Reload before editing.";
const FILAMENT_CHANGED: &str =
    "The filament profile has a newer version. Switch this session to it before continuing.";
type Reply = ApiResult<Json<Value>>;
type Created = ApiResult<(StatusCode, Json<Value>)>;

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/calibration/generic-filaments", generic);
    r.get("/calibration/sessions", list);
    r.post("/calibration/sessions", create);
    r.get("/calibration/sessions/{session_id}", get);
    r.delete("/calibration/sessions/{session_id}", delete);
    r.post(
        "/calibration/sessions/{session_id}/filament-revision",
        switch,
    );
    r.put(
        "/calibration/sessions/{session_id}/parameters/{step}",
        parameters,
    );
    r.put("/calibration/sessions/{session_id}/results/{step}", result);
    r.post("/calibration/sessions/{session_id}/save", save);
    r.post(
        "/calibration/sessions/{session_id}/generate/{step}",
        generate,
    );
    r.post("/calibration/sessions/{session_id}/print/{step}", print);
    r.get(
        "/calibration/sessions/{session_id}/evidence",
        evidence::list,
    );
    r.post(
        "/calibration/sessions/{session_id}/evidence/{step}",
        evidence::upload,
    );
    r.get(
        "/calibration/sessions/{session_id}/evidence/{evidence_id}/image",
        evidence::image,
    );
}

fn authorize(actor: &Actor, write: bool) -> ApiResult<()> {
    actor.require("printers:read")?;
    if write {
        actor.require("settings:update")?;
    }
    if actor.api_key_id.is_some() {
        return Err(ApiError::forbidden(
            "Use a user login for calibration sessions",
        ));
    }
    Ok(())
}
fn present(row: &Value) -> Value {
    fields(
        row,
        &[
            "id",
            "printer_id",
            "filament_profile_id",
            "filament_revision_id",
            "nozzle_diameter",
            "tool_index",
            "parameters",
            "setting_limits",
            "results",
            "runs",
            "prints",
            "saved_profile_id",
            "version",
            "created_at",
            "updated_at",
        ],
    )
}
fn checked(row: Option<Value>, actor: &Actor) -> ApiResult<Value> {
    let s = row
        .filter(|r| r["owner_id"] == json!(actor.user_id))
        .ok_or_else(|| ApiError::not_found("Calibration session not found"))?;
    actor.printer(positive(&s["printer_id"])?)?;
    Ok(s)
}
async fn load(app: &App, actor: &Actor, key: i64, write: bool) -> ApiResult<Value> {
    authorize(actor, write)?;
    checked(app.db.one(SESSIONS, json!({"id":key})).await?, actor)
}
async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    authorize(&actor, false)?;
    let mut rows = app
        .db
        .find(SESSIONS, json!({"owner_id":actor.user_id}))
        .await?;
    rows.sort_by(|a, b| string(&b["updated_at"]).cmp(string(&a["updated_at"])));
    Ok(Json(Value::Array(rows.iter().map(present).collect())))
}
async fn get(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    Ok(Json(present(&load(&app, &actor, key, false).await?)))
}

fn validate_body(body: &Value, keys: &[&str]) -> ApiResult<()> {
    if body
        .as_object()
        .is_none_or(|o| o.keys().any(|k| !keys.contains(&k.as_str())))
    {
        return Err(invalid("Unexpected calibration field"));
    }
    for key in [
        "plate_clear",
        "use_ams",
        "acknowledge_compatibility",
        "share_local_copy",
        "update_profile",
    ] {
        if body.get(key).is_some_and(|v| !v.is_boolean()) {
            return Err(invalid("Expected a boolean option"));
        }
    }
    Ok(())
}
fn version(s: &Value, body: &Value) -> ApiResult<i64> {
    let v = positive(&body["version"])?;
    if s["version"] != v {
        return Err(ApiError::conflict(CHANGED));
    }
    if !s["saved_profile_id"].is_null() {
        return Err(ApiError::conflict(
            "This session is saved. Start a new calibration to change it.",
        ));
    }
    Ok(v)
}
async fn inactive(tx: &mut Tx, s: &Value) -> ApiResult<()> {
    if let Some(prints) = s["prints"].as_object() {
        for pid in prints.values() {
            if let Some(row) = tx.one("print_queue", json!({"id":pid})).await?
                && matches!(
                    string(&row["status"]),
                    "pending" | "printing" | "starting" | "queued"
                )
            {
                return Err(ApiError::conflict(
                    "Wait for the calibration print to finish or cancel it in the queue",
                ));
            }
        }
    }
    Ok(())
}
async fn edit(tx: &mut Tx, actor: &Actor, key: i64, body: &Value) -> ApiResult<Value> {
    authorize(actor, true)?;
    let s = checked(tx.one(SESSIONS, json!({"id":key})).await?, actor)?;
    version(&s, body)?;
    inactive(tx, &s).await?;
    Ok(s)
}
async fn commit(mut tx: Tx, s: Value) -> Reply {
    let mut changes = fields(
        &s,
        &[
            "filament_revision_id",
            "parameters",
            "setting_limits",
            "results",
            "runs",
            "prints",
            "saved_profile_id",
        ],
    );
    changes["version"] = json!(
        positive(&s["version"])?
            .checked_add(1)
            .ok_or_else(|| ApiError::conflict(CHANGED))?
    );
    changes["updated_at"] = json!(now());
    let row = tx.update(SESSIONS, id(&s)?, changes).await?;
    tx.commit().await?;
    Ok(Json(present(&row)))
}
async fn retire(tx: &mut Tx, s: &mut Value, steps: &[&str]) -> ApiResult<()> {
    for step in steps {
        if let Some(key) = s["runs"][step].as_i64()
            && let Some(job) = tx.one("slice_jobs", json!({"id":key})).await?
        {
            if matches!(
                string(&job["status"]),
                "pending" | "running" | "cancel-requested"
            ) {
                return Err(ApiError::conflict("Wait for test generation to finish"));
            }
            if job["result_artifact_kind"] == "library_file"
                && let Some(file) = job["result_artifact_id"].as_i64()
            {
                let queued = tx
                    .find("print_queue", json!({"library_file_id":file}))
                    .await?;
                if !queued.iter().any(|r| {
                    matches!(
                        string(&r["status"]),
                        "pending" | "printing" | "starting" | "queued"
                    )
                }) {
                    tx.update_where(
                        "library_files",
                        json!({"id":file,"deleted_at":null}),
                        json!({"deleted_at":now()}),
                    )
                    .await?;
                }
            }
        }
        for k in ["runs", "prints"] {
            if let Some(map) = s[k].as_object_mut() {
                map.remove(*step);
            }
        }
    }
    Ok(())
}
async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> ApiResult<StatusCode> {
    authorize(&actor, true)?;
    let mut tx = app.db.begin().await?;
    let mut s = checked(tx.one(SESSIONS, json!({"id":key})).await?, &actor)?;
    inactive(&mut tx, &s).await?;
    retire(&mut tx, &mut s, &STEPS).await?;
    tx.delete_where("calibration_evidence", json!({"session_id":key}))
        .await?;
    tx.delete(SESSIONS, key).await?;
    let path = app.file(&format!("calibration/{key}"))?;
    if path.exists() {
        tokio::fs::remove_dir_all(path).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

fn step_index(step: &str) -> ApiResult<usize> {
    STEPS
        .iter()
        .position(|k| *k == step)
        .ok_or_else(|| invalid("Unknown calibration step"))
}
fn validate(limits: &Value, step: &str, value: &Value) -> ApiResult<f64> {
    let v = value
        .as_f64()
        .ok_or_else(|| invalid("A numeric calibration value is required"))?;
    let bounds = &limits[step];
    if !bounds.is_object() {
        return Err(ApiError::conflict("Missing filament setting limits"));
    }
    if (bounds["item_type"] == "int" || step == "temperature") && v.fract() != 0. {
        return Err(invalid("This setting requires a whole number"));
    }
    if v < number(&bounds["min"]).unwrap_or(0.).max(0.)
        || number(&bounds["max"]).is_some_and(|max| v > max)
        || step == "temperature" && v > 500.
        || v == 0. && !matches!(step, "pressure_advance" | "retraction")
    {
        return Err(invalid("Value is outside this filament setting's limits"));
    }
    Ok(v)
}
fn validate_parameters(limits: &Value, step: &str, b: &Value) -> ApiResult<Value> {
    let baseline = validate(limits, step, &b["baseline"])?;
    if step == "flow_rate" {
        validate_body(b, &["version", "baseline", "flow_pattern"])?;
        let pattern = string(&b["flow_pattern"]);
        let modifiers = match pattern {
            "yolo" => [-0.05, 0.05],
            "yolo_perfectionist" => [-0.04, 0.035],
            "pass1" => [-20., 20.],
            "pass2" => [-9., 0.],
            _ => return Err(invalid("Select a flow pattern")),
        };
        for m in modifiers {
            validate(
                limits,
                step,
                &json!(if pattern.starts_with("yolo") {
                    baseline + m
                } else {
                    baseline * (1. + m / 100.)
                }),
            )?;
        }
        return Ok(fields(b, &["baseline", "flow_pattern"]));
    }
    validate_body(
        b,
        &["version", "baseline", "lowest", "highest", "increment"],
    )?;
    let low = validate(limits, step, &b["lowest"])?;
    let high = validate(limits, step, &b["highest"])?;
    let inc = b["increment"]
        .as_f64()
        .filter(|n| *n > 0. && *n <= high - low)
        .ok_or_else(|| invalid("Step size must fit inside the test range"))?;
    if step == "temperature"
        && (inc != 5. || low % 5. != 0. || high % 5. != 0. || low < 5. || high > 350.)
    {
        return Err(invalid(
            "Temperature requires multiples of 5 °C from 5 to 350 °C and 5 °C steps",
        ));
    }
    let n = (high - low) / inc;
    if !n.is_finite() || !(high.next_down()..=high.next_up()).contains(&(low + n.round() * inc)) {
        return Err(invalid(
            "Highest test value must be reached by the step size",
        ));
    }
    Ok(fields(b, &["baseline", "lowest", "highest", "increment"]))
}
async fn parameters(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, step)): Path<(i64, String)>,
    Json(body): Json<Value>,
) -> Reply {
    step_index(&step)?;
    let mut tx = app.db.begin().await?;
    let mut s = edit(&mut tx, &actor, key, &body).await?;
    let values = validate_parameters(&s["setting_limits"], &step, &body)?;
    if s["parameters"][&step] != values {
        retire(&mut tx, &mut s, &[&step]).await?;
    }
    s["parameters"][step] = values;
    commit(tx, s).await
}
fn previous(s: &Value, index: usize) -> ApiResult<Value> {
    let mut results = json!({});
    for k in &STEPS[..index] {
        if !s["results"][k].is_number() {
            return Err(ApiError::conflict(
                "Record the preceding calibration results first",
            ));
        }
        results[k] = s["results"][k].clone();
    }
    Ok(results)
}
async fn result(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, step)): Path<(i64, String)>,
    Json(body): Json<Value>,
) -> Reply {
    validate_body(&body, &["version", "value"])?;
    let index = step_index(&step)?;
    let mut tx = app.db.begin().await?;
    let mut s = edit(&mut tx, &actor, key, &body).await?;
    let v = validate(&s["setting_limits"], &step, &body["value"])?;
    let mut results = previous(&s, index)?;
    if s["results"][&step].as_f64() != Some(v) {
        retire(&mut tx, &mut s, &STEPS[index + 1..]).await?;
        results[step] = json!(v);
        s["results"] = results;
    }
    commit(tx, s).await
}
