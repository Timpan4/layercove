use super::*;
use tokio::fs::File;
use uuid::Uuid;

// The printer clamps IDs above signed int32. Derive a stable positive ID
// before submission so a restart between publish and PUBACK can reconcile it.
pub(super) fn job_id(correlation: &str) -> Option<String> {
    let uuid = Uuid::parse_str(correlation).ok()?;
    Some((uuid.as_u128() % 2_147_483_647).max(1).to_string())
}

pub(super) fn remote_name(correlation: &str) -> Option<String> {
    let uuid = Uuid::parse_str(correlation).ok()?;
    Some(format!("lc-{uuid}.3mf"))
}

fn display_name(input: &str) -> ApiResult<String> {
    let mut stem = ftp::filename(input)?;
    while let Some(s) = stem
        .strip_suffix(".gcode.3mf")
        .or_else(|| stem.strip_suffix(".3mf"))
    {
        stem = s
    }
    if stem.is_empty() || stem.len() > 251 || stem.contains(['<', '>', '"', '|', '*']) {
        return Err(ApiError::bad("Invalid print filename"));
    }
    Ok(stem.to_owned())
}

fn indices(raw: &Value) -> ApiResult<Option<Vec<i64>>> {
    if raw.is_null() {
        return Ok(None);
    }
    let parsed;
    let value = if let Some(s) = raw.as_str() {
        parsed = serde_json::from_str::<Value>(s).map_err(|_| ApiError::bad("Invalid mapping"))?;
        &parsed
    } else {
        raw
    };
    let entries = value
        .as_array()
        .filter(|v| v.len() <= 256)
        .ok_or_else(|| ApiError::bad("Invalid mapping"))?;
    entries
        .iter()
        .map(|v| {
            if v.is_null() {
                Ok(-1)
            } else {
                int(v)
                    .filter(|n| (-1..=255).contains(n))
                    .ok_or_else(|| ApiError::invalid("Invalid mapping entry"))
            }
        })
        .collect::<ApiResult<Vec<_>>>()
        .map(Some)
}

fn project(
    model: &str,
    dual: bool,
    name: &str,
    display: &str,
    id: &str,
    options: &Value,
) -> ApiResult<Value> {
    let plate = match &options["plate_id"] {
        Value::Null => 1,
        n => n
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or_else(|| ApiError::invalid("Invalid plate number"))?,
    };
    let bed = flag(&options["bed_levelling"], true)?;
    let flow = flag(&options["flow_cali"], false)?;
    let vibration = flag(&options["vibration_cali"], true)? && !matches!(model, "P2S" | "N7");
    let offset = dual && flag(&options["nozzle_offset_cali"], false)?;
    let mut body = json!({"sequence_id":"20000","command":"project_file","param":format!("Metadata/plate_{plate}.gcode"),
        "url":format!("ftp://{name}"),"file":name,"md5":"","bed_type":"auto","timelapse":flag(&options["timelapse"],false)?,
        "bed_leveling":bed,"auto_bed_leveling":u8::from(bed),"flow_cali":flow,"vibration_cali":vibration,
        "layer_inspect":flag(&options["layer_inspect"],false)?,"use_ams":flag(&options["use_ams"],true)?,
        "cfg":"0","extrude_cali_flag":u8::from(flow),"extrude_cali_manual_mode":0,"nozzle_offset_cali":u8::from(offset),
        "subtask_name":display,"profile_id":"0","project_id":id,"task_id":id,"subtask_id":id});
    if let Some(mapping) = indices(&options["ams_mapping"])? {
        let mut flat = Vec::new();
        let mut detail = Vec::new();
        for tray in mapping {
            let (index, ams, slot) = match tray {
                -1 => (-1, 255, 255),
                254 | 255 => (-1, if dual { tray } else { 255 }, 0),
                128..=253 => (tray, tray, 0),
                _ => (tray, tray / 4, tray % 4),
            };
            flat.push(index);
            detail.push(json!({"ams_id":ams,"slot_id":slot}));
        }
        if !dual && !flat.is_empty() && flat.iter().all(|i| *i < 0) {
            body["use_ams"] = json!(false);
        }
        body["ams_mapping"] = json!(flat);
        body["ams_mapping2"] = json!(detail);
    }
    if dual && let Some(mapping) = indices(&options["nozzle_mapping"])? {
        body["nozzle_mapping"] = json!(mapping);
    }
    Ok(json!({"print":body}))
}

async fn check_start(
    app: &App,
    device: &Device,
    options: &Value,
    correlation: &str,
) -> ApiResult<()> {
    let printer = app.db.get("printers", device.id).await?;
    if printer["is_active"] != true || Device::from_row(app, &printer)? != *device {
        return Err(ApiError::conflict(
            "Printer configuration changed before start",
        ));
    }
    let status = app.status(device.id).await?;
    let blocked = printer["awaiting_plate_clear"] == true
        && app
            .db
            .setting("require_plate_clear")
            .await?
            .is_some_and(|s| s.eq_ignore_ascii_case("true"));
    if status["connected"] != true
        || !matches!(text(&status["state"]), "IDLE" | "FINISH" | "FAILED")
        || blocked
    {
        return Err(ApiError::conflict("Printer is not ready to start"));
    }
    if let Some(id) = options["id"].as_i64() {
        let row = app.db.get("print_queue", id).await?;
        if row["printer_id"] != device.id
            || row["status"] != "printing"
            || row["provider_correlation_id"] != correlation
            || !row["cancel_requested_at"].is_null()
        {
            return Err(ApiError::conflict(
                "Queue item cancelled or changed before start",
            ));
        }
    }
    Ok(())
}

pub(super) async fn execute(
    app: &App,
    device: &Device,
    ports: Ports,
    payload: &Value,
    live_dual: bool,
) -> ApiResult<Value> {
    let options = &payload["options"];
    let display = display_name(text(&payload["filename"]))?;
    let start = match payload.get("start") {
        Some(Value::Bool(b)) => *b,
        None => false,
        _ => return Err(ApiError::invalid("Invalid start flag")),
    };
    let correlation = match &options["provider_correlation_id"] {
        Value::Null => Uuid::new_v4().to_string(),
        v => text(v).to_owned(),
    };
    let id = job_id(&correlation).ok_or_else(|| ApiError::invalid("Invalid dispatch identity"))?;
    let name =
        remote_name(&correlation).ok_or_else(|| ApiError::invalid("Invalid dispatch identity"))?;
    let command = project(
        &device.model,
        device.dual || live_dual,
        &name,
        &display,
        &id,
        options,
    )?;
    let path = app.file(crate::required(payload, "file_path")?)?;
    if start {
        check_start(app, device, options, &correlation).await?;
    }
    let file = File::open(path).await?;
    ftp::Ftp::connect(device, ports.ftp)
        .await?
        .upload(file, &name, None)
        .await?;
    let mut uncertain = false;
    if start {
        let mut session = mqtt::Session::connect(device, ports.mqtt).await?;
        check_start(app, device, options, &correlation).await?;
        // Never re-send after handing a physical command to the transport.
        uncertain = session.send(&command).await.is_err();
    }
    Ok(
        json!({"success":!uncertain,"started":start && !uncertain,"uncertain":uncertain,"filename":name,
        "path":format!("/{name}"),"provider_job_id":id,"subtask_id":id,"provider_correlation_id":correlation}),
    )
}
