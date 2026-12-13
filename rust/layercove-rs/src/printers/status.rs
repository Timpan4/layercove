use super::*;
use std::collections::HashSet;

pub(super) async fn get(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    let p = checked(&app, &actor, key, "printers:read").await?;
    let snapshot = app.status(key).await?;
    // Both providers may emit sparse snapshots. The original response model
    // supplied these defaults even before the first telemetry push.
    let mut status = json!({"id":key,"connected":false,"ams":[],"vt_tray":[],"hms_errors":[],
        "nozzles":[],"nozzle_rack":[],"stg":[],"stg_cur":-1,"speed_level":2,"ams_mapping":[],
        "ams_extruder_map":{},"tray_now":255,"last_ams_update":0.0});
    for (keys, default) in [
        (
            &[
                "sdcard",
                "store_to_sdcard",
                "timelapse",
                "ipcam",
                "wired_network",
                "door_open",
                "ams_exists",
                "chamber_light",
                "supports_drying",
                "supports_drying_while_printing",
                "supports_chamber_heater",
            ][..],
            json!(false),
        ),
        (
            &[
                "airduct_mode",
                "active_extruder",
                "ams_status_main",
                "ams_status_sub",
                "mc_print_sub_stage",
                "printable_objects_count",
            ][..],
            json!(0),
        ),
        (
            &[
                "state",
                "current_print",
                "subtask_name",
                "gcode_file",
                "progress",
                "remaining_time",
                "layer_num",
                "total_layers",
                "temperatures",
                "cover_url",
                "wifi_signal",
                "print_options",
                "stg_cur_name",
                "fila_switch",
                "cooling_fan_speed",
                "big_fan1_speed",
                "big_fan2_speed",
                "heatbreak_fan_speed",
                "firmware_version",
                "developer_mode",
                "ams_filament_backup",
                "current_archive_id",
                "current_plate_id",
            ][..],
            Value::Null,
        ),
    ] {
        for field in keys {
            status[field] = default.clone();
        }
    }
    if let Some(fields) = status.as_object_mut() {
        for (field, value) in fields {
            if let Some(live) = snapshot.get(field) {
                *value = live.clone();
            }
        }
    }
    if matches!(status["state"].as_str(), Some("RUNNING" | "PAUSE"))
        && status["gcode_file"].is_string()
    {
        status["cover_url"] = json!(format!("/api/v1/printers/{key}/cover"));
    }
    status["awaiting_plate_clear"] = p["awaiting_plate_clear"].clone();
    status["name"] = p["name"].clone();
    Ok(Json(status))
}
pub(super) async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    authorize(&actor, key, "printers:clear_plate")?;
    let status = app.status(key).await?;
    online(&status)?;
    let mut tx = app.db.begin().await?;
    let p = tx.get("printers", key).await?;
    if p["awaiting_plate_clear"] != true
        && !matches!(status["state"].as_str(), Some("FINISH" | "FAILED"))
    {
        return Err(ApiError::bad(format!(
            "Printer is not awaiting plate-clear acknowledgment (state={})",
            status["state"].as_str().unwrap_or("unknown")
        )));
    }
    tx.update("printers", key, json!({"awaiting_plate_clear":false}))
        .await?;
    tx.commit().await?;
    Ok(success("Plate cleared, next print will start shortly"))
}
pub(super) async fn current_user(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    checked(&app, &actor, key, "printers:read").await?;
    let status = app.status(key).await?;
    if let Some(user) = status.get("current_print_user").filter(|v| v.is_object()) {
        return Ok(Json(fields(user, &["user_id", "username"])));
    }
    if let Some(archive) = status["current_archive_id"].as_i64()
        && let Some(entry) = app
            .db
            .one("print_archives", json!({"id":archive,"printer_id":key}))
            .await?
        && let Some(uid) = entry["created_by_id"].as_i64()
        && let Some(user) = app.db.one("users", json!({"id":uid})).await?
    {
        return Ok(Json(json!({"user_id":uid,"username":user["username"]})));
    }
    Ok(Json(json!({})))
}
pub(super) async fn runtime(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    let p = checked(&app, &actor, key, "printers:read").await?;
    let status = app.status(key).await?;
    let hours = p["runtime_seconds"].as_f64().unwrap_or_default() / 3600.0;
    Ok(Json(
        json!({"printer_name":p["name"],"runtime_seconds":p["runtime_seconds"],"runtime_hours":hours,
        "print_hours_offset":p["print_hours_offset"],"total_hours":hours+p["print_hours_offset"].as_f64().unwrap_or_default(),
        "last_runtime_update":p["last_runtime_update"],"mqtt_state":fields(&status,&["connected","state","progress","gcode_file"]),"is_active":p["is_active"]}),
    ))
}
pub(super) async fn warnings(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("printers:read")?;
    let mut out = Vec::new();
    for p in app
        .db
        .find("printers", json!({"is_active":true,"provider":"bambu"}))
        .await?
    {
        let key = id(&p)?;
        if actor.printer(key).is_err() {
            continue;
        }
        let status = app.status(key).await?;
        if status["connected"] == true && status["developer_mode"] == false {
            out.push(json!({"printer_id":key,"name":p["name"]}));
        }
    }
    Ok(Json(Value::Array(out)))
}
pub(super) async fn usb(Extension(actor): Extension<Actor>) -> Reply {
    actor.require("printers:read")?;
    let mut cameras = Vec::new();
    // Read V4L2 metadata only. Opening a camera here would interrupt its stream.
    match tokio::fs::read_dir("/sys/class/video4linux").await {
        Ok(mut entries) => {
            while let Some(entry) = entries.next_entry().await? {
                let filename = entry.file_name();
                let Some(name) = filename.to_str().filter(|s| {
                    s.strip_prefix("video")
                        .is_some_and(|id| id.parse::<u32>().is_ok())
                }) else {
                    continue;
                };
                if let Ok(title) = tokio::fs::read_to_string(entry.path().join("name")).await {
                    cameras.push(json!({"device":format!("/dev/{name}"),"name":title.trim(),"capabilities":[]}));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    cameras.sort_by(|a, b| a["device"].as_str().cmp(&b["device"].as_str()));
    Ok(Json(json!({"cameras":cameras})))
}
fn model_key(model: &str) -> String {
    let name = model.trim().to_ascii_uppercase();
    let name = name.strip_prefix("BAMBU LAB ").unwrap_or(&name);
    match name {
        "X1 CARBON" | "X1-CARBON" | "C11" => "X1C",
        "C12" => "X1",
        "C13" => "X1E",
        "N6" => "X2D",
        "N9" => "A2L",
        "N2S" | "A11" => "A1",
        "A12" | "N1" | "A04" | "A1M" | "A1MINI" => "A1 MINI",
        "O1D" => "H2D",
        "O1E" | "O2D" => "H2D PRO",
        "O1C" | "O1C2" => "H2C",
        "O1S" => "H2S",
        other => other,
    }
    .into()
}
pub(super) async fn filaments(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Params>,
) -> Reply {
    actor.require("queue:create")?;
    let model = model_key(param(&q, "model")?);
    let mut filters = json!({"is_active":true});
    if let Some(location) = q.get("location").filter(|v| !v.is_empty()) {
        filters["location"] = json!(location);
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut add = |tray: &Value, extruder: Option<i64>| {
        let Some(kind) = tray["tray_type"].as_str().filter(|s| !s.is_empty()) else {
            return;
        };
        let color = tray["tray_color"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("808080")
            .replace('#', "");
        let rgb = color
            .chars()
            .take(6)
            .collect::<String>()
            .to_ascii_lowercase();
        let brand = tray["tray_sub_brands"].as_str().unwrap_or_default();
        if seen.insert((kind.to_uppercase(), rgb, brand.to_uppercase(), extruder)) {
            out.push(json!({"type":kind,"color":format!("#{color}"),"tray_info_idx":tray["tray_info_idx"].as_str().unwrap_or_default(),"tray_sub_brands":brand,"extruder_id":extruder}));
        }
    };
    for p in app.db.find("printers", filters).await? {
        let key = id(&p)?;
        if actor.printer(key).is_err()
            || model_key(p["model"].as_str().unwrap_or_default()) != model
        {
            continue;
        }
        let status = app.status(key).await?;
        let mapping = &status["ams_extruder_map"];
        for unit in array(&status["ams"]) {
            let ext = mapping[value_id(&unit["id"]).unwrap_or_default().to_string()].as_i64();
            for tray in array(&unit["tray"]) {
                add(tray, ext);
            }
        }
        for tray in array(&status["vt_tray"]) {
            let ext = if mapping.as_object().is_some_and(|m| !m.is_empty()) {
                255_i64.checked_sub(value_id(&tray["id"]).unwrap_or(254))
            } else {
                None
            };
            add(tray, ext);
        }
    }
    Ok(Json(Value::Array(out)))
}
pub(super) async fn inventory(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    authorize(&actor, key, "printers:read")?;
    let status = app.status(key).await?;
    let mut out = json!({});
    if status["connected"] == true && status["telemetry_stale"] != true {
        let external = app
            .db
            .setting("spoolman_enabled")
            .await?
            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let table = if external {
            "spoolman_slot_assignments"
        } else {
            "spool_assignment"
        };
        for slot in app.db.find(table, json!({"printer_id":key})).await? {
            let Some(unit) = array(&status["ams"])
                .iter()
                .find(|u| value_id(&u["id"]) == slot["ams_id"].as_i64())
            else {
                continue;
            };
            if !array(&unit["tray"]).iter().any(|t| {
                value_id(&t["id"]) == slot["tray_id"].as_i64()
                    && t["tray_type"].as_str().is_some_and(|s| !s.is_empty())
            }) {
                continue;
            }
            let grams = if external {
                let Some(spool) = slot["spoolman_spool_id"].as_i64() else {
                    continue;
                };
                config::spool(&app, spool)
                    .await
                    .ok()
                    .and_then(|v| v["remaining_weight"].as_f64())
            } else {
                app.db
                    .one("spool", json!({"id":slot["spool_id"]}))
                    .await?
                    .map(|s| {
                        s["label_weight"].as_f64().unwrap_or_default()
                            - s["weight_used"].as_f64().unwrap_or_default()
                    })
            };
            if let Some(g) = grams {
                out[profiles::slot_key(&slot)?] = json!(g.max(0.0));
            }
        }
    }
    Ok(Json(json!({"inventory_remain_g":out})))
}
pub(super) async fn simulate(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    authorize(&actor, key, "printers:control")?;
    let archive = app
        .db
        .find("print_archives", json!({"printer_id":key}))
        .await?
        .into_iter()
        .max_by(|a, b| a["created_at"].as_str().cmp(&b["created_at"].as_str()))
        .ok_or_else(|| ApiError::not_found("No archives found for this printer"))?;
    actor.access("archives:update", archive["created_by_id"].as_i64())?;
    let archive_id = id(&archive)?;
    app.db
        .update(
            "print_archives",
            archive_id,
            json!({"status":"completed","completed_at":crate::now()}),
        )
        .await?;
    app.publish(json!({"type":"print_complete","printer_id":key,"data":{"status":"completed","archive_id":archive_id,"filename":archive["filename"],"subtask_name":archive["print_name"],"timelapse_was_active":false}})).await?;
    Ok(Json(
        json!({"success":true,"archive_id":archive_id,"message":"Print completion simulated"}),
    ))
}
