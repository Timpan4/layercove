use super::jobs::Source;
use super::*;
mod runs;
use runs::{cancel, clear, get_run, list_all, list_for, retry};
pub(super) use runs::{dispatch, failed, linked, publish, reconcile, started};

const PIPE: &str = "slicer_pipelines";
const RUN: &str = "pipeline_runs";
const JOB: &str = "pipeline_jobs";
const QUEUE: &str = "print_queue";
type Reply = ApiResult<Json<Value>>;
type Created = ApiResult<(StatusCode, Json<Value>)>;

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/slicer-pipelines", list);
    r.post("/slicer-pipelines", create);
    r.get("/slicer-pipelines/{pipeline_id}", get);
    r.put("/slicer-pipelines/{pipeline_id}", update);
    r.delete("/slicer-pipelines/{pipeline_id}", delete);
    r.post("/slicer-pipelines/{pipeline_id}/check-eligibility", check);
    r.post("/slicer-pipelines/{pipeline_id}/run", run);
    r.get("/slicer-pipelines/{pipeline_id}/runs", list_for);
    r.get("/pipeline-runs", list_all);
    r.post("/pipeline-runs/clear", clear);
    r.get("/pipeline-runs/{run_id}", get_run);
    r.post("/pipeline-runs/{run_id}/cancel", cancel);
    r.post("/pipeline-runs/{run_id}/retry-failed", retry);
}

fn present(row: &Value) -> Value {
    let mut out = fields(
        row,
        &[
            "id",
            "name",
            "description",
            "bed_type",
            "target_kind",
            "target_printer_id",
            "target_model_class",
            "fanout_strategy",
            "created_by",
            "created_at",
            "updated_at",
        ],
    );
    for kind in ["printer", "process"] {
        out[format!("{kind}_preset")] = json!({"source":row[format!("{kind}_preset_source")],"id":row[format!("{kind}_preset_id")]});
    }
    out["filament_presets"] = serde_json::from_str::<Value>(string(&row["filament_presets_json"]))
        .ok()
        .filter(Value::is_array)
        .unwrap_or(json!([]));
    out
}
fn scope(actor: &Actor, row: &Value) -> ApiResult<()> {
    if let Some(pid) = row["target_printer_id"].as_i64() {
        actor.printer(pid)?;
    }
    Ok(())
}
async fn load(app: &App, actor: &Actor, key: i64) -> ApiResult<Value> {
    let p = app
        .db
        .one(PIPE, json!({"id":key,"is_deleted":false}))
        .await?
        .ok_or_else(|| ApiError::not_found("Pipeline not found"))?;
    scope(actor, &p)?;
    Ok(p)
}
fn changes(body: &Value, new: bool) -> ApiResult<Value> {
    if !body.is_object() {
        return Err(invalid("Expected a pipeline"));
    }
    let mut data = fields(body, &["description", "bed_type"]);
    if new || !body["name"].is_null() {
        data["name"] = json!(required(body, "name")?.trim());
    }
    for (field, limit) in [
        ("name", 200),
        ("description", 1000),
        ("bed_type", 64),
        ("target_model_class", 20),
    ] {
        if !body[field].is_null()
            && (!body[field].is_string() || string(&body[field]).chars().count() > limit)
        {
            return Err(invalid("Invalid pipeline field length"));
        }
    }
    for kind in ["printer", "process"] {
        let slot = format!("{kind}_preset");
        if new || !body[&slot].is_null() {
            let rf = request::preset(&body[&slot], 200)?;
            for k in ["source", "id"] {
                data[format!("{slot}_{k}")] = rf[k].clone();
            }
        }
    }
    if new || !body["filament_presets"].is_null() {
        let refs = array(&body["filament_presets"]);
        if refs.is_empty() || refs.len() > 64 {
            return Err(invalid("Choose one to 64 filament presets"));
        }
        data["filament_presets_json"] = json!(serde_json::to_string(
            &refs
                .iter()
                .map(|r| request::preset(r, 512))
                .collect::<ApiResult<Vec<_>>>()?
        )?);
    }
    if !body["target_kind"].is_null() {
        if !matches!(
            string(&body["target_kind"]),
            "specific_printer" | "printer_class"
        ) {
            return Err(invalid("Invalid target kind"));
        }
        data["target_kind"] = body["target_kind"].clone();
    }
    if !body["fanout_strategy"].is_null() {
        if !matches!(
            string(&body["fanout_strategy"]),
            "max_parallel" | "round_robin" | "fill_one_first"
        ) {
            return Err(invalid("Invalid fanout strategy"));
        }
        data["fanout_strategy"] = body["fanout_strategy"].clone();
    }
    if let Some(pid) = body.get("target_printer_id") {
        data["target_printer_id"] = if pid.is_null() || *pid == 0 {
            Value::Null
        } else {
            json!(positive(&body["target_printer_id"])?)
        };
    }
    if let Some(model) = body.get("target_model_class") {
        data["target_model_class"] = json!(model.as_str().filter(|s| !s.is_empty()));
    }
    match string(&data["target_kind"]) {
        "specific_printer" => data["target_model_class"] = Value::Null,
        "printer_class" => data["target_printer_id"] = Value::Null,
        _ => {}
    }
    data["updated_at"] = json!(now());
    Ok(data)
}
async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("pipelines:read")?;
    let mut tx = app.db.pipeline_snapshot().await?;
    let mut rows = tx.find(PIPE, json!({"is_deleted":false})).await?;
    rows.retain(|p| scope(&actor, p).is_ok());
    rows.sort_by_key(|r| std::cmp::Reverse(r["id"].as_i64()));
    let ids = rows.iter().map(id).collect::<ApiResult<Vec<_>>>()?;
    let latest = tx
        .latest_pipeline_runs(&ids, actor.printer_ids.as_deref())
        .await?;
    let mut by_pipeline = std::collections::HashMap::new();
    for run in runs::visible_page(&mut tx, &actor, latest).await? {
        by_pipeline.insert(positive(&run["pipeline_id"])?, run);
    }
    tx.commit().await?;
    let mut pipelines = Vec::with_capacity(rows.len());
    for row in rows {
        let mut pipeline = present(&row);
        pipeline["last_run"] = by_pipeline.remove(&id(&row)?).unwrap_or_default();
        pipelines.push(pipeline);
    }
    Ok(Json(json!({"pipelines":pipelines})))
}
async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Created {
    actor.require("pipelines:write")?;
    let mut data = changes(&input, true)?;
    scope(&actor, &data)?;
    data["created_by"] = json!(actor.user_id);
    Ok((
        StatusCode::CREATED,
        Json(present(&app.db.insert(PIPE, data).await?)),
    ))
}
async fn get(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    actor.require("pipelines:read")?;
    Ok(Json(present(&load(&app, &actor, key).await?)))
}
async fn edit(app: &App, actor: &Actor, key: i64, data: Value) -> ApiResult<Value> {
    actor.require("pipelines:write")?;
    let mut tx = app.db.begin().await?;
    let row = tx
        .one(PIPE, json!({"id":key,"is_deleted":false}))
        .await?
        .ok_or_else(|| ApiError::not_found("Pipeline not found"))?;
    scope(actor, &row)?;
    scope(actor, &data)?;
    let result = tx.update(PIPE, key, data).await?;
    tx.commit().await?;
    Ok(present(&result))
}
async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("pipelines:write")?;
    Ok(Json(
        edit(&app, &actor, key, changes(&input, false)?).await?,
    ))
}
async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> ApiResult<StatusCode> {
    edit(
        &app,
        &actor,
        key,
        json!({"is_deleted":true,"updated_at":now()}),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn material(s: &Value) -> String {
    let name = string(s).trim().to_uppercase();
    match name.as_str() {
        "PLA BASIC" | "PLA MATTE" | "PLA SILK" | "PLA PRO" | "PLA TOUGH" => "PLA".into(),
        "PETG HF" | "PETG BASIC" | "PETG TRANSLUCENT" => "PETG".into(),
        "TPU 95A" => "TPU".into(),
        "PA-CF" => "PA".into(),
        _ => name,
    }
}
fn color(s: &Value) -> String {
    string(s)
        .trim_start_matches('#')
        .chars()
        .take(6)
        .collect::<String>()
        .to_lowercase()
}
fn issue(kind: &str) -> Value {
    json!({"kind":kind,"expected":null,"actual":null,"slot_index":null})
}

async fn inspect(app: &App, printer: &Value, presets: &[Value]) -> ApiResult<Value> {
    let mut issues = vec![];
    if printer["is_active"] != true {
        issues.push(issue("printer_disabled"));
    }
    let status = app.status(id(printer)?).await?;
    if status["connected"] != true || status["telemetry_stale"] == true {
        issues.push(issue("printer_offline"));
    } else {
        let raw = status.get("raw_data").unwrap_or(&status);
        let ams = raw["ams"].get("ams").unwrap_or(&raw["ams"]);
        let slots: Vec<_> = array(ams)
            .iter()
            .flat_map(|u| array(&u["tray"]))
            .chain(array(&raw["vt_tray"]))
            .collect();
        for (i, preset) in presets.iter().enumerate() {
            let entry = if preset["source"] == "local"
                && let Ok(key) = string(&preset["id"]).parse::<i64>()
            {
                app.db
                    .one("local_presets", json!({"id":key,"preset_type":"filament"}))
                    .await?
            } else {
                None
            };
            let Some(entry) = entry else {
                issues.push(json!({"kind":"filament_unverified","slot_index":i,"expected":format!("{}:{}",string(&preset["source"]),string(&preset["id"])),"actual":null}));
                continue;
            };
            let kind = material(&entry["filament_type"]);
            let expected = color(&entry["default_filament_colour"]);
            let Some(slot) = slots.get(i) else {
                issues.push(
                    json!({"kind":"ams_slot_missing","slot_index":i,"expected":kind,"actual":null}),
                );
                continue;
            };
            let actual = material(&slot["tray_type"]);
            let actual_color = color(&slot["tray_color"]);
            if !kind.is_empty() && !actual.is_empty() && kind != actual {
                issues.push(json!({"kind":"filament_type_mismatch","slot_index":i,"expected":kind,"actual":actual}));
            } else if !expected.is_empty() && !actual_color.is_empty() && expected != actual_color {
                issues.push(json!({"kind":"filament_color_mismatch","slot_index":i,"expected":expected,"actual":actual_color}));
            }
        }
    }
    Ok(
        json!({"printer_id":printer["id"],"printer_name":printer["name"],"issues":issues,"ok":issues.iter().all(|i|i["kind"]=="filament_unverified")}),
    )
}

struct Target {
    report: Value,
    candidates: Vec<i64>,
    raw: bool,
    overridden: bool,
}
async fn eligibility(app: &App, actor: &Actor, p: &Value, force: bool) -> ApiResult<Target> {
    let fixed = p["target_printer_id"].is_i64() || p["target_kind"] == "specific_printer";
    let mut report = json!({"ok":false,"target_kind":if fixed{"specific_printer"}else{"printer_class"},"target_printer_id":p["target_printer_id"],"target_printer_name":null,
        "target_model_class":null,"issues":[],"printer_reports":[]});
    let presets = array(&p["filament_presets"]);
    let mut candidates = Vec::new();
    let mut raw = false;
    let mut overridden = false;
    if fixed {
        if let Some(key) = p["target_printer_id"].as_i64() {
            actor.printer(key)?;
            if let Some(printer) = app.db.one("printers", json!({"id":key})).await? {
                let r = inspect(app, &printer, presets).await?;
                report["target_printer_name"] = printer["name"].clone();
                report["ok"] = r["ok"].clone();
                report["issues"] = r["issues"].clone();
                raw = printer["provider"] == "moonraker";
                overridden = r["ok"] != true;
                candidates.push(key);
            } else {
                report["issues"] = json!([issue("printer_not_found")]);
            }
        } else {
            report["issues"] = json!([issue("printer_not_set")]);
        }
    } else if let Some(model) = p["target_model_class"].as_str() {
        if actor.printer_ids.is_some() {
            return Err(ApiError::forbidden(
                "Scoped keys require a specific printer",
            ));
        }
        report["target_model_class"] = json!(model);
        let mut reports = Vec::new();
        let mut printers = app.db.find("printers", json!({"model":model})).await?;
        printers.sort_by_key(|p| p["id"].as_i64());
        for printer in printers {
            let r = inspect(app, &printer, presets).await?;
            if r["ok"] == true {
                report["ok"] = json!(true);
            }
            if printer["is_active"] == true && (force || r["ok"] == true) {
                let klipper = printer["provider"] == "moonraker";
                if !candidates.is_empty() && klipper != raw {
                    return Err(ApiError::conflict(
                        "Printer class requires different artifact types",
                    ));
                }
                raw = klipper;
                overridden |= r["ok"] != true;
                candidates.push(id(&printer)?);
            }
            reports.push(r);
        }
        if reports.is_empty() {
            report["issues"] = json!([{"kind":"no_class_matches","slot_index":null,"expected":model,"actual":null}]);
        }
        report["printer_reports"] = json!(reports);
    } else {
        report["issues"] = json!([issue("class_not_set")]);
    }
    Ok(Target {
        report,
        candidates,
        raw,
        overridden,
    })
}
async fn source(app: &App, actor: &Actor, body: &Value) -> ApiResult<Source> {
    match (
        body["source_library_file_id"].as_i64(),
        body["source_archive_id"].as_i64(),
    ) {
        (Some(i), None) if body["source_archive_id"].is_null() => {
            Source::load(app, actor, "library", i).await
        }
        (None, Some(i)) if body["source_library_file_id"].is_null() => {
            Source::load(app, actor, "archive", i).await
        }
        _ => Err(invalid("Choose exactly one source file")),
    }
}
async fn check(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("pipelines:read")?;
    let p = present(&load(&app, &actor, key).await?);
    source(&app, &actor, &input).await?;
    Ok(Json(eligibility(&app, &actor, &p, false).await?.report))
}
async fn run(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Created {
    launch(&app, &actor, key, input, None).await
}
async fn launch(app: &App, actor: &Actor, key: i64, input: Value, parent: Option<i64>) -> Created {
    actor.require("pipelines:run")?;
    let row = load(app, actor, key).await?;
    let p = present(&row);
    let src = source(app, actor, &input).await?;
    let cap = app
        .db
        .setting("pipeline_max_copies")
        .await?
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(50)
        .min(1000);
    let count = input
        .get("copies")
        .map_or(Some(1), |n| {
            n.as_u64().and_then(|n| usize::try_from(n).ok())
        })
        .filter(|&n| n > 0 && n <= cap)
        .ok_or_else(|| ApiError::invalid(format!("copies must be between 1 and {cap}")))?;
    let target = eligibility(app, actor, &p, input["force"] == true).await?;
    if target.report["ok"] != true && input["force"] != true {
        return Err(ApiError::structured(409, target.report));
    }
    let fixed = target.report["target_kind"] == "specific_printer";
    if target.candidates.is_empty() {
        return Err(ApiError::bad("Pipeline has no target"));
    }
    let mut req = request::normalize(&p)?;
    req["destination_artifact_kind"] = json!(if target.raw {
        "klipper_gcode"
    } else {
        "bambu_3mf"
    });
    req["export_3mf"] = json!(!target.raw);
    let provenance = catalog::select(app, actor, &src, &mut req).await?;
    let mut tx = app.db.begin().await?;
    if tx.get(PIPE, key).await? != row {
        return Err(ApiError::conflict(
            "Pipeline changed. Check eligibility again.",
        ));
    }
    let run=tx.insert(RUN,json!({"pipeline_id":key,"source_library_file_id":input["source_library_file_id"],"source_archive_id":input["source_archive_id"],
        "target_kind":target.report["target_kind"],"target_printer_id":target.report["target_printer_id"],
        "target_model_class":target.report["target_model_class"],"fanout_strategy":p["fanout_strategy"],
        "parent_run_id":parent,"copies":count,"status":"queued","created_by":actor.user_id,
        "eligibility_overridden":target.overridden})).await?;
    let rid = id(&run)?;
    // The scheduler's model-wide queue cannot enforce preset eligibility.
    // Pin max-parallel copies to the least loaded eligible printer instead.
    let mut loads = std::collections::BTreeSet::new();
    if !fixed && p["fanout_strategy"] == "max_parallel" {
        let mut query = tx.select(QUEUE, &json!({"status":"pending"}))?;
        query.in_ids("printer_id", &target.candidates)?;
        let mut counts = std::collections::HashMap::new();
        for row in query.rows(&mut tx).await? {
            *counts
                .entry(positive(&row["printer_id"])?)
                .or_insert(0usize) += 1;
        }
        for &pid in &target.candidates {
            loads.insert((counts.get(&pid).copied().unwrap_or_default(), pid));
        }
    }
    for i in 0..count {
        let pid = if fixed || p["fanout_strategy"] == "fill_one_first" {
            target.candidates[0]
        } else if let Some((load, pid)) = loads.pop_first() {
            loads.insert((load + 1, pid));
            pid
        } else {
            target.candidates[i % target.candidates.len()]
        };
        tx.insert(JOB,json!({"pipeline_run_id":rid,"copy_index":i,"assigned_printer_id":pid,"status":"pending"})).await?;
    }
    // Snapshot target and preset choices now. Editing a pipeline while its
    // slice is running may never redirect the resulting print.
    req["_pipeline"] = json!({"id":key,"run_id":rid,"model":if fixed{Value::Null}else{p["target_model_class"].clone()},
        "class_queue":false});
    let job = jobs::insert(&mut tx, actor, &src, &req, &provenance).await?;
    tx.update(RUN, rid, json!({"slice_job_id":job})).await?;
    tx.commit().await?;
    let body = runs::materialize(app, rid).await?;
    runs::notify(app, &body).await;
    Ok((StatusCode::ACCEPTED, Json(body)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Server;

    #[tokio::test]
    async fn scoped_history_and_latest_skip_invisible_queues() {
        let s = Server::start().await;
        let db = &s.app.db;
        let a = db
            .insert("printers", json!({"name":"A","provider":"bambu"}))
            .await
            .unwrap();
        let b = db
            .insert("printers", json!({"name":"B","provider":"bambu"}))
            .await
            .unwrap();
        let p=db.insert(PIPE,json!({"name":"Class","printer_preset_source":"standard","printer_preset_id":"p","process_preset_source":"standard","process_preset_id":"d","filament_presets_json":"[]","target_kind":"printer_class","target_model_class":"X1C","fanout_strategy":"max_parallel"})).await.unwrap();
        let mut ids = Vec::new();
        for printer in [&a, &b] {
            let run=db.insert(RUN,json!({"pipeline_id":p["id"],"copies":1,"status":"dispatching","target_kind":"printer_class","target_model_class":"X1C"})).await.unwrap();
            let queue = db
                .insert(
                    QUEUE,
                    json!({"printer_id":printer["id"],"status":"printing","position":1}),
                )
                .await
                .unwrap();
            db.insert(JOB,json!({"pipeline_run_id":run["id"],"copy_index":0,"assigned_printer_id":a["id"],"queue_entry_id":queue["id"],"status":"queued"})).await.unwrap();
            ids.push(run["id"].clone());
        }
        let actor = Actor {
            user_id: None,
            username: None,
            api_key_id: None,
            printer_ids: Some(vec![id(&a).unwrap()]),
            is_admin: false,
            auth_enabled: true,
            permissions: ["pipelines:read".to_owned()].into_iter().collect(),
        };
        let Json(page) = list_all(
            Extension(s.app.clone()),
            Extension(actor.clone()),
            Query(
                serde_json::from_value(
                    json!({"limit":1,"status":"in_progress","target_model_class":"X1C"}),
                )
                .unwrap(),
            ),
        )
        .await
        .unwrap();
        assert_eq!(page["total"], 1);
        assert_eq!(page["runs"][0]["id"], ids[0]);
        let Json(pipelines) = list(Extension(s.app.clone()), Extension(actor))
            .await
            .unwrap();
        assert_eq!(pipelines["pipelines"][0]["last_run"], page["runs"][0]);
    }
}
