use super::super::jobs::Source;
use super::*;

fn test_request(s: &Value, step: &str) -> ApiResult<Value> {
    let prior = previous(s, step_index(step)?)?;
    let params = &s["parameters"][step];
    if params.is_null() {
        return Err(ApiError::conflict(
            "Save test values before generating a test",
        ));
    }
    let mut request = validate_parameters(&s["setting_limits"], step, params)
        .map_err(|_| ApiError::conflict("Re-enter test values for Orca calibration models"))?;
    request["step"] = json!(step);
    request["previous_results"] = prior;
    Ok(request)
}
fn temperature(s: &Value, step: &str, n: &Value) -> ApiResult<()> {
    let requested = if step == "temperature" {
        let p = &s["parameters"][step];
        number(&p["highest"])
            .zip(number(&p["baseline"]))
            .map(|(a, b)| a.max(b))
    } else {
        number(&s["results"]["temperature"])
    };
    let limit = number(&n["max_temperature"]).unwrap_or(500.).min(500.);
    if requested.is_none_or(|t| t <= 0. || t > limit) {
        return Err(ApiError::conflict(
            "Calibration exceeds the printer's nozzle temperature limit",
        ));
    }
    Ok(())
}
fn height(p: &Value, profile: &Value) -> ApiResult<()> {
    let Some(max) =
        number(&profile["printable_height"]).or_else(|| number(&profile["max_print_height"]))
    else {
        return Ok(());
    };
    if p["step"] == "flow_rate" {
        return Ok(());
    }
    let span = number(&p["highest"]).ok_or_else(|| invalid("Invalid range"))?
        - number(&p["lowest"]).ok_or_else(|| invalid("Invalid range"))?;
    let inc = number(&p["increment"]).ok_or_else(|| invalid("Invalid step size"))?;
    let required = match string(&p["step"]) {
        "temperature" => 10. * (span / 5. + 1.),
        "pressure_advance" => (span / inc).ceil() + 1.,
        "retraction" => 1.4 + span / inc,
        "volumetric_flow" => (span + 1.) / inc,
        _ => return Err(invalid("Invalid calibration step")),
    };
    if required > max {
        return Err(ApiError::conflict(format!(
            "This test needs {required} mm of height. The printer profile allows {max} mm."
        )));
    }
    Ok(())
}
pub(super) async fn generate(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, step)): Path<(i64, String)>,
    Json(body): Json<Value>,
) -> Reply {
    validate_body(
        &body,
        &[
            "version",
            "binding_id",
            "process_profile_id",
            "acknowledge_compatibility",
        ],
    )?;
    let mut tx = app.db.begin().await?;
    let session = edit(&mut tx, &actor, key, &body).await?;
    tx.commit().await?;
    let calibration = test_request(&session, &step)?;
    let pid = positive(&session["printer_id"])?;
    let n = nozzle(&app.status(pid).await?, &session["tool_index"]);
    temperature(&session, &step, &n)?;
    let binding = app
        .db
        .one(
            "printer_slicer_bindings",
            json!({"id":positive(&body["binding_id"])?,"printer_id":pid,"is_active":true}),
        )
        .await?
        .filter(|b| {
            b["tool_index"] == 0
                && session["tool_index"] == 0
                && number(&b["expected_nozzle_diameter"]) == number(&session["nozzle_diameter"])
        })
        .ok_or_else(|| {
            ApiError::conflict(
                "Choose the installed single-extruder binding for this printer and nozzle",
            )
        })?;
    let printer_id = positive(&binding["profile_id"])?;
    let printer_revision = catalog::revision(&app, printer_id).await?;
    height(&calibration, &printer_revision["content"])?;
    let url = orca_url(&app).await?;
    let caps = sidecar::contract(&app, &url)
        .await
        .map_err(|e| ApiError::unavailable(e.detail))?;
    if caps["calibration"]["available"] != true || caps["calibration"]["version"] != "3" {
        return Err(ApiError::unavailable(
            "The configured Orca sidecar needs calibration protocol 3",
        ));
    }
    let process = positive(&body["process_profile_id"])?;
    let filament = positive(&session["filament_profile_id"])?;
    let mut data = json!({"catalog_printer_id":pid,"catalog_binding_id":binding["id"],"catalog_process_profile_id":process,"catalog_filament_profile_ids":[filament],"arrange":true,"schema_hash":caps["schema_hash"]});
    if body["acknowledge_compatibility"] == true {
        data["catalog_acknowledgement"] = json!({"confirmed":true});
    }
    for (kind, key) in [
        ("printer", printer_id),
        ("process", process),
        ("filament", filament),
    ] {
        let p = app.db.get("slicer_profiles", key).await?;
        if p["profile_type"] != kind {
            return Err(ApiError::conflict(
                "Choose an available printer, process, and filament profile",
            ));
        }
        data[format!("{kind}_preset")] = catalog::reference(&app, &actor, &p).await?;
    }
    let source = Source::calibration(key, &step);
    let mut req = request::normalize(&data)?;
    let prov = catalog::select(&app, &actor, &source, &mut req).await?;
    if prov["filament_revision_ids"] != json!([session["filament_revision_id"]]) {
        return Err(ApiError::conflict(FILAMENT_CHANGED));
    }
    if prov["printer_revision_id"] != printer_revision["id"] {
        return Err(ApiError::conflict("Printer profile changed"));
    }
    req["calibration"] = calibration;
    req["calibration_contract"] = json!("3");
    let mut tx = app.db.begin().await?;
    let mut current = edit(&mut tx, &actor, key, &body).await?;
    retire(&mut tx, &mut current, &[&step]).await?;
    let job = jobs::insert(&mut tx, &actor, &source, &req, &prov).await?;
    current["runs"][&step] = json!(job);
    commit(tx, current).await
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| string(v).parse().ok())
}
fn tray_matches(status: &Value, slot: i64, material: &str) -> bool {
    let raw = status.get("raw_data").unwrap_or(status);
    let units = raw["ams"].get("ams").unwrap_or(&raw["ams"]);
    for unit in array(units) {
        let Some(uid) = int(&unit["id"]).filter(|n| (0..255).contains(n)) else {
            continue;
        };
        for tray in array(&unit["tray"]) {
            let Some(tid) = int(&tray["id"]).filter(|n| (0..4).contains(n)) else {
                continue;
            };
            let index = if uid >= 128 { uid } else { uid * 4 + tid };
            if slot == index
                && !material.is_empty()
                && !matches!(int(&tray["state"]), Some(9 | 10))
                && string(&tray["tray_type"]).eq_ignore_ascii_case(material)
            {
                return true;
            }
        }
    }
    false
}
pub(super) async fn print(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, step)): Path<(i64, String)>,
    Json(body): Json<Value>,
) -> Reply {
    validate_body(&body, &["version", "plate_clear", "use_ams", "ams_mapping"])?;
    step_index(&step)?;
    actor.require("queue:create")?;
    actor.require("printers:clear_plate")?;
    if body["plate_clear"] != true {
        return Err(invalid("Confirm the build plate is clear"));
    }
    let mut tx = app.db.begin().await?;
    let s = edit(&mut tx, &actor, key, &body).await?;
    let job=tx.one("slice_jobs",json!({"id":s["runs"][&step],"owner_id":actor.user_id,"source_kind":"calibration_session","source_id":key,"status":"completed","result_artifact_kind":"library_file"})).await?
        .ok_or_else(||ApiError::conflict("Generate this calibration test before printing"))?;
    tx.commit().await?;
    if job["request_snapshot"]["calibration_contract"] != "3"
        || job["request_snapshot"]["calibration"] != test_request(&s, &step)?
        || job["request_fingerprint"] != digest(&job["request_snapshot"])
    {
        return Err(ApiError::conflict("Generate the calibration test again"));
    }
    let pid = positive(&s["printer_id"])?;
    let status = app.status(pid).await?;
    if status["connected"] != true
        || status["telemetry_stale"] == true
        || !matches!(
            string(&status["state"]).to_ascii_lowercase().as_str(),
            "idle" | "completed" | "cancelled" | "finish"
        )
    {
        return Err(ApiError::conflict(
            "Wait for a connected idle printer with current telemetry",
        ));
    }
    let n = nozzle(&status, &s["tool_index"]);
    if n["status"] != "confirmed" || number(&n["diameter"]) != number(&s["nozzle_diameter"]) {
        return Err(ApiError::conflict(
            "Confirm that the installed nozzle matches this calibration",
        ));
    }
    temperature(&s, &step, &n)?;
    let ams = body["use_ams"] == true;
    if ams {
        let slots = array(&body["ams_mapping"]);
        if status["provider"] != "bambu"
            || slots.len() != 1
            || slots[0].as_i64().is_none_or(|n| n < 0)
        {
            return Err(invalid("Select one loaded AMS slot on a Bambu printer"));
        }
        let revision = app
            .db
            .get(
                "slicer_profile_revisions",
                positive(&s["filament_revision_id"])?,
            )
            .await?;
        if !tray_matches(
            &status,
            slots[0].as_i64().unwrap_or(-1),
            string(first(&revision["content"]["filament_type"])),
        ) {
            return Err(ApiError::conflict(
                "Load the calibrated filament type in the selected AMS slot",
            ));
        }
    } else if !body["ams_mapping"].is_null() {
        return Err(invalid("AMS mapping requires AMS printing"));
    }
    let item = json!({"printer_id":pid,"library_file_id":positive(&job["result_artifact_id"])?,"use_ams":ams,"ams_mapping":body["ams_mapping"],"flow_cali":false,"vibration_cali":false,"plate_clear":true});
    let updated =
        crate::queue::enqueue_calibration(&app, &actor, item, key, positive(&s["version"])?, &step)
            .await?;
    Ok(Json(present(&updated)))
}
