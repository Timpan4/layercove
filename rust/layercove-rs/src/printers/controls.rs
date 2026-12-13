use super::*;

pub(super) fn routes(r: &mut Router) {
    // Bind operation names at registration time. A caller cannot select a worker
    // operation or pass arbitrary fields by adding query or body parameters.
    for op in [
        "test-connection",
        "connect",
        "disconnect",
        "refresh-status",
        "print/stop",
        "print/pause",
        "print/resume",
        "logging/enable",
        "logging/disable",
        "drying/start",
        "drying/stop",
        "print-options",
        "ams-backup",
        "calibration",
        "print-speed",
        "temperature/nozzle",
        "temperature/bed",
        "temperature/chamber",
        "fan-speed",
        "select-extruder",
        "airduct-mode",
        "chamber-light",
        "bed-jog",
        "xy-jog",
        "extruder-jog",
        "home-axes",
        "hms/clear",
        "ams/load",
        "ams/unload",
    ] {
        r.post(
            &format!("/printers/{{printer_id}}/{op}"),
            move |app, actor, key, q| command(app, actor, key, q, op),
        );
    }
    for op in ["logging", "print/objects", "diagnostic", "storage"] {
        r.get(
            &format!("/printers/{{printer_id}}/{op}"),
            move |app, actor, key, q| command(app, actor, key, q, op),
        );
    }
    r.delete("/printers/{printer_id}/logging", |app, actor, key, q| {
        command(app, actor, key, q, "logging/clear")
    });
    r.post("/printers/{printer_id}/emergency-stop", emergency);
    r.post("/printers/{printer_id}/print/skip-objects", skip);
    r.post("/printers/{printer_id}/hms/execute-action", hms);
    r.post(
        "/printers/{printer_id}/slots/{ams_id}/{tray_id}/configure",
        configure,
    );
    r.post(
        "/printers/{printer_id}/ams/{ams_id}/tray/{tray_id}/reset",
        reset,
    );
    r.post(
        "/printers/{printer_id}/ams/{ams_id}/slot/{slot_id}/refresh",
        refresh,
    );
}

fn decimal(q: &Params, key: &str, default: Option<f64>) -> ApiResult<f64> {
    let n = match q.get(key) {
        Some(raw) => raw.parse::<f64>().ok(),
        None => default,
    }
    .ok_or_else(|| ApiError::invalid(format!("Invalid {key}")))?;
    if !n.is_finite() {
        return Err(ApiError::bad("Value must be finite"));
    }
    Ok(n)
}
fn drying(q: &Params, state: &Value) -> ApiResult<Value> {
    let ams = number(q, "ams_id", None, 0, 255)?;
    let temp = number(q, "temp", Some(45), i32::MIN.into(), i32::MAX.into())?;
    let duration = number(q, "duration", Some(4), i32::MIN.into(), i32::MAX.into())?;
    if !(45..=85).contains(&temp) {
        return Err(ApiError::bad("Temperature must be 45-85°C"));
    }
    if !(1..=24).contains(&duration) {
        return Err(ApiError::bad("Duration must be 1-24 hours"));
    }
    if state["supports_drying"] != true {
        return Err(ApiError::bad(
            "Drying not supported for this printer model or firmware version",
        ));
    }
    let unit = array(&state["ams"])
        .iter()
        .find(|u| value_id(&u["id"]) == Some(ams))
        .unwrap_or(&Value::Null);
    let reasons = [
        "Printer is busy",
        "Insufficient power",
        "AMS is busy",
        "Filament is at the AMS outlet",
        "AMS is already starting a drying cycle",
        "Not supported in 2D mode",
        "AMS is already drying",
        "AMS firmware is upgrading",
        "Plug in the external AMS power adapter to start drying",
    ];
    for reason in array(&unit["dry_sf_reason"]) {
        if let Some(message) = value_id(reason)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| reasons.get(i))
        {
            return Err(ApiError::conflict(*message));
        }
    }
    let filament = q
        .get("filament")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            array(&unit["tray"])
                .iter()
                .find_map(|tray| tray["tray_type"].as_str().filter(|s| !s.is_empty()))
        })
        .unwrap_or("PLA");
    Ok(
        json!({"ams_id":ams,"temp":temp,"duration":duration,"filament":filament,"rotate_tray":flag(q,"rotate_tray",Some(false))?}),
    )
}
fn options(q: &Params) -> ApiResult<Value> {
    let name = param(q, "module_name")?;
    if !matches!(
        name,
        "spaghetti_detector"
            | "first_layer_inspector"
            | "printing_monitor"
            | "buildplate_marker_detector"
            | "allow_skip_parts"
            | "pileup_detector"
            | "clump_detector"
            | "airprint_detector"
            | "auto_recovery_step_loss"
    ) {
        return Err(ApiError::bad("Invalid module_name"));
    }
    let sensitivity = q.get("sensitivity").map_or("medium", String::as_str);
    if !matches!(sensitivity, "low" | "medium" | "high" | "never_halt") {
        return Err(ApiError::bad("Invalid sensitivity"));
    }
    Ok(
        json!({"module_name":name,"enabled":flag(q,"enabled",None)?,"print_halt":flag(q,"print_halt",Some(true))?,"sensitivity":sensitivity}),
    )
}
fn payload(op: &str, q: &Params, p: &Value, state: &Value) -> ApiResult<Value> {
    Ok(match op {
        "temperature/nozzle" => {
            json!({"target":number(q,"target",None,0,320)?,"nozzle":number(q,"nozzle",Some(0),0,1)?})
        }
        "temperature/bed" => json!({"target":number(q,"target",None,0,140)?}),
        "temperature/chamber" => {
            let target = number(q, "target", None, 0, 60)?;
            let model = p["model"].as_str().unwrap_or("unknown");
            if !matches!(
                model.trim().to_ascii_uppercase().as_str(),
                "H2C"
                    | "H2D"
                    | "H2DPRO"
                    | "H2S"
                    | "X2D"
                    | "O1C"
                    | "O1C2"
                    | "O1D"
                    | "O1E"
                    | "O2D"
                    | "O1S"
                    | "N6"
            ) {
                return Err(ApiError::bad(format!(
                    "Model {model} does not have an active chamber heater"
                )));
            }
            json!({"target":target})
        }
        "fan-speed" => {
            let fan = param(q, "fan")?;
            if !matches!(fan, "part" | "aux" | "chamber") {
                return Err(ApiError::bad("fan must be 'part', 'aux', or 'chamber'"));
            }
            json!({"fan":fan,"speed":number(q,"speed",None,0,100)?})
        }
        "print-speed" => json!({"mode":number(q,"mode",None,1,4)?}),
        "select-extruder" => json!({"extruder":number(q,"extruder",None,0,1)?}),
        "airduct-mode" => {
            let mode = param(q, "mode")?;
            if !matches!(mode, "cooling" | "heating") {
                return Err(ApiError::bad("Mode must be 'cooling' or 'heating'"));
            }
            json!({"mode":mode})
        }
        "chamber-light" => json!({"on":flag(q,"on",None)?}),
        "bed-jog" | "extruder-jog" => {
            let distance = decimal(q, "distance", None)?;
            let limit = if op == "bed-jog" { 200.0 } else { 100.0 };
            if distance == 0.0 || distance.abs() > limit {
                return Err(ApiError::bad(format!(
                    "Distance must be non-zero and ≤ {limit} mm"
                )));
            }
            let mut out = json!({"distance":distance});
            if op == "bed-jog" {
                out["force"] = json!(flag(q, "force", Some(false))?);
            }
            out
        }
        "xy-jog" => {
            let x = decimal(q, "x", Some(0.0))?;
            let y = decimal(q, "y", Some(0.0))?;
            if (x == 0.0 && y == 0.0) || x.abs() > 200.0 || y.abs() > 200.0 {
                return Err(ApiError::bad(
                    "X/Y movement must be non-zero and ≤ 200 mm per axis",
                ));
            }
            json!({"x":x,"y":y})
        }
        "home-axes" => {
            let axes = q.get("axes").map_or("all", String::as_str);
            if !matches!(axes, "z" | "xy" | "all") {
                return Err(ApiError::bad("axes must be 'z', 'xy', or 'all'"));
            }
            json!({"axes":axes})
        }
        "ams/load" => {
            let tray = number(q, "tray_id", None, i32::MIN.into(), i32::MAX.into())?;
            if !matches!(tray, 0..=15 | 254 | 255) {
                return Err(ApiError::bad(
                    "tray_id must be 0..15 (AMS slot), 254 (external / Ext-L), or 255 (Ext-R)",
                ));
            }
            json!({"tray_id":tray})
        }
        "ams-backup" => json!({"enabled":flag(q,"enabled",None)?}),
        "drying/start" => drying(q, state)?,
        "drying/stop" => json!({"ams_id":number(q,"ams_id",None,0,255)?}),
        "print-options" => options(q)?,
        "print/objects" => json!({"reload":flag(q,"reload",Some(false))?}),
        "calibration" => {
            let mut selected = false;
            let mut out = json!({});
            for key in [
                "bed_leveling",
                "vibration",
                "motor_noise",
                "nozzle_offset",
                "high_temp_heatbed",
            ] {
                let enabled = flag(q, key, Some(false))?;
                out[key] = json!(enabled);
                selected |= enabled;
            }
            if !selected {
                return Err(ApiError::bad(
                    "At least one calibration option must be selected",
                ));
            }
            out
        }
        _ => json!({}),
    })
}
async fn command(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
    op: &str,
) -> Reply {
    let permission = match op {
        "logging" | "print/objects" | "diagnostic" | "storage" | "refresh-status" => {
            "printers:read"
        }
        "test-connection" => "printers:update",
        _ => "printers:control",
    };
    let p = checked(&app, &actor, key, permission).await?;
    if p["provider"] == "moonraker" {
        match op {
            "connect" | "disconnect" | "print/stop" | "print/pause" | "print/resume"
            | "storage" | "test-connection" => {}
            "diagnostic" => return moon_diagnostic(&app, &p, key).await,
            "refresh-status" => {
                return Err(ApiError::bad(
                    "Status refresh is only supported for Bambu printers",
                ));
            }
            _ => return Err(ApiError::bad("Only supported for Bambu printers")),
        }
    } else if op == "test-connection" {
        return Err(ApiError::bad(
            "Printer does not have a Moonraker configuration",
        ));
    }
    let state = app.status(key).await?;
    let data = payload(op, &q, &p, &state)?;
    if !matches!(
        op,
        "connect"
            | "disconnect"
            | "diagnostic"
            | "test-connection"
            | "storage"
            | "logging"
            | "logging/clear"
    ) {
        online(&state)?;
    }
    let result = app.command(key, op, data).await?;
    if op == "test-connection" {
        return Ok(Json(fields(&result, &["success", "message"])));
    }
    Ok(Json(result))
}
async fn moon_diagnostic(app: &App, p: &Value, key: i64) -> Reply {
    let test = app.command(key, "test-connection", json!({})).await?;
    let api = if test["success"] == true {
        "pass"
    } else {
        "fail"
    };
    let params = if let Some(code) = test["code"].as_str() {
        json!({"reason":code})
    } else {
        json!({})
    };
    let state = app.status(key).await?;
    let raw = state["state"]
        .as_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    let normalized = match raw.as_str() {
        "running" => "printing",
        "pause" => "paused",
        "finish" => "completed",
        "failed" => "error",
        v => v,
    };
    let status = if state["connected"] != true
        || state["telemetry_stale"] == true
        || matches!(normalized, "offline" | "connecting" | "unknown")
    {
        "warn"
    } else if normalized == "error" {
        "fail"
    } else {
        "pass"
    };
    let overall = if api == "fail" || status == "fail" {
        "problems"
    } else if status == "warn" {
        "warnings"
    } else {
        "ok"
    };
    Ok(Json(
        json!({"printer_id":key,"ip_address":p["ip_address"].as_str().unwrap_or_default(),"overall":overall,"checks":[
            {"id":"moonraker_api","status":api,"params":params},{"id":"klipper_state","status":status,"params":{"state":normalized}}
        ]}),
    ))
}
async fn emergency(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    authorize(&actor, key, "printers:control")?;
    if input["confirmed"] != true {
        return Err(ApiError::bad("Emergency stop requires confirmed=true"));
    }
    if app.db.get("printers", key).await?["provider"] != "moonraker" {
        return Err(ApiError::bad("Moonraker printer is not connected"));
    }
    Ok(Json(
        app.command(key, "emergency-stop", json!({"confirmed":true}))
            .await?,
    ))
}
async fn state(app: &App, actor: &Actor, key: i64, permission: &str) -> ApiResult<Value> {
    bambu(&checked(app, actor, key, permission).await?)?;
    let status = app.status(key).await?;
    online(&status)?;
    Ok(status)
}
async fn skip(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    state(&app, &actor, key, "printers:control").await?;
    let ids = body
        .as_array()
        .filter(|v| v.iter().all(Value::is_i64))
        .ok_or_else(|| ApiError::invalid("Expected a list of object IDs"))?;
    if ids.is_empty() {
        return Err(ApiError::bad("No object IDs provided"));
    }
    // The provider validates membership against its current printable object set.
    Ok(Json(
        app.command(key, "print/skip-objects", json!({"object_ids":ids}))
            .await?,
    ))
}
async fn hms(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    authorize(&actor, key, "printers:control")?;
    let code = string(&body, "print_error", 16)?;
    if !matches!(code.len(), 8 | 16)
        || !code.bytes().all(|n| n.is_ascii_hexdigit())
        || string(&body, "action", 64)?.is_empty()
    {
        return Err(ApiError::invalid("Invalid HMS action"));
    }
    if !body["job_id"].is_null() {
        string(&body, "job_id", 64)?;
    }
    state(&app, &actor, key, "printers:control").await?;
    Ok(Json(
        app.command(
            key,
            "hms/execute-action",
            fields(&body, &["print_error", "action", "job_id"]),
        )
        .await?,
    ))
}
type Slot = Path<(i64, i32, i32)>;
async fn refresh(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit, slot)): Slot,
) -> Reply {
    state(&app, &actor, key, "printers:ams_rfid").await?;
    Ok(Json(
        app.command(key, &format!("ams/{unit}/slot/{slot}/refresh"), json!({}))
            .await?,
    ))
}
async fn reset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit, tray)): Slot,
) -> Reply {
    state(&app, &actor, key, "printers:control").await?;
    Ok(Json(
        app.command(key, &format!("ams/{unit}/tray/{tray}/reset"), json!({}))
            .await?,
    ))
}
async fn configure(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit, tray)): Slot,
    Query(q): Query<Params>,
) -> Reply {
    let status = state(&app, &actor, key, "printers:control").await?;
    let mut data = json!({});
    for key in [
        "tray_type",
        "tray_info_idx",
        "tray_sub_brands",
        "tray_color",
    ] {
        data[key] = json!(param(&q, key)?);
    }
    for key in ["nozzle_temp_min", "nozzle_temp_max"] {
        data[key] = json!(number(&q, key, None, 0, 320)?);
    }
    for key in ["setting_id", "kprofile_filament_id", "kprofile_setting_id"] {
        data[key] = json!(q.get(key).map_or("", String::as_str));
    }
    data["nozzle_diameter"] = json!(q.get("nozzle_diameter").map_or("0.4", String::as_str));
    data["k_value"] = json!(decimal(&q, "k_value", Some(0.0))?);
    data["cali_idx"] = json!(number(&q, "cali_idx", Some(-1), -1, i32::MAX.into())?);
    resolve_preset(&mut data, &status, unit, tray);
    let reply = app
        .command(key, &format!("slots/{unit}/{tray}/configure"), data.clone())
        .await?;
    if reply["success"] == true
        && let Err(e) = profiles::remember(&app, key, unit, tray, &status, &data).await
    {
        tracing::warn!(printer_id=key, status=%e.status,"Could not remember slot calibration");
    }
    Ok(Json(reply))
}
fn resolve_preset(data: &mut Value, status: &Value, unit: i32, tray: i32) {
    const IDS: &[(&str, &str)] = &[
        ("PLA", "GFL99"),
        ("PETG", "GFG99"),
        ("ABS", "GFB99"),
        ("ASA", "GFB98"),
        ("PC", "GFC99"),
        ("PA", "GFN99"),
        ("NYLON", "GFN99"),
        ("TPU", "GFU99"),
        ("PVA", "GFS99"),
        ("HIPS", "GFS98"),
        ("PLA-CF", "GFL98"),
        ("PETG-CF", "GFG98"),
        ("PA-CF", "GFN98"),
        ("PETG HF", "GFG96"),
    ];
    if data["tray_info_idx"] == "" {
        let material = data["tray_type"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_uppercase();
        let current = if unit == 255 {
            array(&status["vt_tray"])
                .iter()
                .find(|v| value_id(&v["id"]) == Some(254 + i64::from(tray)))
        } else {
            array(&status["ams"])
                .iter()
                .find(|v| v["id"] == unit)
                .and_then(|v| array(&v["tray"]).iter().find(|v| v["id"] == tray))
        };
        let matching = current
            .filter(|v| {
                v["tray_type"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(&material))
            })
            .and_then(|v| v["tray_info_idx"].as_str())
            .filter(|s| !s.is_empty() && !IDS.iter().any(|(_, id)| id == s));
        let generic = |kind: &str| IDS.iter().find(|(k, _)| *k == kind).map(|(_, id)| *id);
        data["tray_info_idx"] = json!(
            matching
                .or_else(|| generic(&material))
                .or_else(|| generic(material.split(['-', ' ']).next().unwrap_or_default()))
                .unwrap_or_default()
        );
    }
    if data["kprofile_filament_id"]
        .as_str()
        .is_some_and(|k| !k.is_empty() && !k.starts_with("PFUS"))
        && data["kprofile_filament_id"] != data["tray_info_idx"]
    {
        data["tray_info_idx"] = data["kprofile_filament_id"].clone();
        if data["kprofile_setting_id"] != "" {
            data["setting_id"] = data["kprofile_setting_id"].clone();
        }
    }
}
