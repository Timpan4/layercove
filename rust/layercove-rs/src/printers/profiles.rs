use super::*;

const PRESETS: &str = "slot_preset_mappings";
const NOTES: &str = "kprofile_notes";
const LABELS: &str = "ams_labels";
const PRESET_KEYS: &[&str] = &["ams_id", "tray_id", "preset_id", "preset_name"];
type Slot = Path<(i64, i32, i32)>;

pub(super) fn routes(r: &mut Router) {
    r.get("/printers/{printer_id}/slot-presets", presets);
    let slot = "/printers/{printer_id}/slot-presets/{ams_id}/{tray_id}";
    r.get(slot, preset);
    r.put(slot, save_preset);
    r.delete(slot, delete_preset);
    r.get("/printers/{printer_id}/ams-labels", labels);
    r.put("/printers/{printer_id}/ams-labels/{ams_id}", save_label);
    r.delete("/printers/{printer_id}/ams-labels/{ams_id}", delete_label);
    let profiles = "/printers/{printer_id}/kprofiles";
    r.get(profiles, get);
    r.post(profiles, set);
    r.delete(profiles, remove);
    r.post("/printers/{printer_id}/kprofiles/batch", batch);
    r.get("/printers/{printer_id}/kprofiles/notes", notes);
    r.put("/printers/{printer_id}/kprofiles/notes", save_note);
    r.delete(
        "/printers/{printer_id}/kprofiles/notes/{setting_id}",
        delete_note,
    );
}

pub(super) fn slot_key(row: &Value) -> ApiResult<String> {
    let invalid = || ApiError::invalid("Invalid slot");
    let unit = row["ams_id"].as_i64().ok_or_else(invalid)?;
    let tray = row["tray_id"].as_i64().ok_or_else(invalid)?;
    let key = if (128..=135).contains(&unit) {
        unit
    } else {
        unit.checked_mul(4)
            .and_then(|v| v.checked_add(tray))
            .ok_or_else(invalid)?
    };
    Ok(key.to_string())
}
fn slot(printer: i64, unit: i32, tray: i32) -> Value {
    json!({"printer_id":printer,"ams_id":unit,"tray_id":tray})
}
async fn presets(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    authorize(&actor, key, "printers:read")?;
    let mut out = json!({});
    for row in app.db.find(PRESETS, json!({"printer_id":key})).await? {
        out[slot_key(&row)?] = fields(&row, PRESET_KEYS);
    }
    Ok(Json(out))
}
async fn preset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit, tray)): Slot,
) -> Reply {
    authorize(&actor, key, "printers:read")?;
    let row = app.db.one(PRESETS, slot(key, unit, tray)).await?;
    Ok(Json(row.map_or(Value::Null, |v| fields(&v, PRESET_KEYS))))
}
async fn save_preset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit, tray)): Slot,
    Query(q): Query<Params>,
) -> Reply {
    checked(&app, &actor, key, "printers:update").await?;
    let mut input = json!(q);
    if !q.contains_key("preset_source") {
        input["preset_source"] = json!("cloud");
    }
    for (field, max) in [
        ("preset_id", 100),
        ("preset_name", 200),
        ("preset_source", 20),
    ] {
        string(&input, field, max)?;
    }
    let row = app
        .db
        .upsert(
            PRESETS,
            slot(key, unit, tray),
            fields(&input, &["preset_id", "preset_name", "preset_source"]),
        )
        .await?;
    let mut result = fields(&row, PRESET_KEYS);
    result["preset_source"] = row["preset_source"].clone();
    Ok(Json(result))
}
async fn delete_preset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit, tray)): Slot,
) -> Reply {
    authorize(&actor, key, "printers:update")?;
    app.db.delete_where(PRESETS, slot(key, unit, tray)).await?;
    Ok(Json(json!({"success":true})))
}
async fn labels(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    authorize(&actor, key, "printers:read")?;
    let status = app.status(key).await?;
    let labels = app.db.list(LABELS).await?;
    let by_serial: HashMap<_, _> = labels
        .iter()
        .filter_map(|row| Some((row["ams_serial_number"].as_str()?, &row["label"])))
        .collect();
    let mut out = json!({});
    for unit in array(&status["ams"]) {
        let Some(unit_id) = value_id(&unit["id"]) else {
            continue;
        };
        let serial = unit_serial(unit);
        if let Some(label) = serial
            .and_then(|s| by_serial.get(s))
            .or_else(|| by_serial.get(format!("p{key}a{unit_id}").as_str()))
        {
            out[unit_id.to_string()] = (*label).clone();
        }
    }
    Ok(Json(out))
}
fn unit_serial(unit: &Value) -> Option<&str> {
    ["serial_number", "sn"]
        .into_iter()
        .filter_map(|field| unit[field].as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
}
async fn serial_key(app: &App, printer: i64, unit: i32, input: &Value) -> ApiResult<Value> {
    let serial = if input.get("ams_serial").is_some() {
        string(input, "ams_serial", 50)?.trim()
    } else {
        ""
    };
    if serial.is_empty() {
        return Ok(json!({"ams_serial_number":format!("p{printer}a{unit}")}));
    }
    let status = app.status(printer).await?;
    let actual = array(&status["ams"])
        .iter()
        .find(|row| value_id(&row["id"]) == Some(i64::from(unit)))
        .and_then(unit_serial);
    if actual != Some(serial) {
        return Err(ApiError::forbidden(
            "AMS serial does not match this printer and unit",
        ));
    }
    Ok(json!({"ams_serial_number":serial}))
}
async fn save_label(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit)): Path<(i64, i32)>,
    Json(input): Json<Value>,
) -> Reply {
    checked(&app, &actor, key, "printers:update").await?;
    let label = string(&input, "label", 100)?;
    if label.is_empty() {
        return Err(ApiError::invalid("Label cannot be empty"));
    }
    let data = json!({"ams_id":unit,"label":label});
    app.db
        .upsert(
            LABELS,
            serial_key(&app, key, unit, &input).await?,
            data.clone(),
        )
        .await?;
    Ok(Json(data))
}
async fn delete_label(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, unit)): Path<(i64, i32)>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, key, "printers:update")?;
    app.db
        .delete_where(LABELS, serial_key(&app, key, unit, &json!(q)).await?)
        .await?;
    Ok(Json(json!({"success":true})))
}
async fn notes(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    checked(&app, &actor, key, "kprofiles:read").await?;
    let mut notes = json!({});
    for n in app.db.find(NOTES, json!({"printer_id":key})).await? {
        notes[string(&n, "setting_id", 100)?] = n["note"].clone();
    }
    Ok(Json(json!({"notes":notes})))
}
async fn save_note(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    checked(&app, &actor, key, "kprofiles:update").await?;
    let setting = string(&input, "setting_id", 100)?;
    let note = input["note"]
        .as_str()
        .ok_or_else(|| ApiError::invalid("Missing note"))?;
    let filter = json!({"printer_id":key,"setting_id":setting});
    if note.trim().is_empty() {
        app.db.delete_where(NOTES, filter).await?;
        return Ok(success("Note deleted"));
    }
    app.db.upsert(NOTES, filter, json!({"note":note})).await?;
    Ok(success("Note saved"))
}
async fn delete_note(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, setting)): Path<(i64, String)>,
) -> Reply {
    checked(&app, &actor, key, "kprofiles:delete").await?;
    app.db
        .delete_where(NOTES, json!({"printer_id":key,"setting_id":setting}))
        .await?;
    Ok(success("Note deleted"))
}

fn profile(input: &Value, deleting: bool) -> ApiResult<Value> {
    let mut out = json!({"extruder_id":0});
    for name in ["nozzle_id", "nozzle_diameter", "filament_id"] {
        out[name] = json!(string(input, name, 255)?);
    }
    if !deleting {
        for name in ["name", "k_value"] {
            out[name] = json!(string(input, name, 255)?);
        }
        out["slot_id"] = json!(0);
        out["ams_id"] = json!(0);
        out["tray_id"] = json!(-1);
        out["n_coef"] = json!(if input.get("n_coef").is_some() {
            string(input, "n_coef", 255)?
        } else {
            "0.000000"
        });
    }
    for key in ["slot_id", "extruder_id", "ams_id", "tray_id"] {
        if deleting && matches!(key, "ams_id" | "tray_id") {
            continue;
        }
        if let Some(v) = input.get(key) {
            let i = v
                .as_i64()
                .filter(|v| i32::try_from(*v).is_ok())
                .ok_or_else(|| ApiError::invalid("Invalid profile index"))?;
            out[key] = json!(i);
        }
    }
    if out["slot_id"].is_null() {
        return Err(ApiError::invalid("Missing slot_id"));
    }
    if !input["setting_id"].is_null() {
        string(input, "setting_id", 255)?;
    }
    out["setting_id"] = input["setting_id"].clone();
    Ok(out)
}
async fn send(
    app: &App,
    actor: &Actor,
    key: i64,
    permission: &str,
    op: &str,
    data: Value,
) -> Reply {
    bambu(&checked(app, actor, key, permission).await?)?;
    online(&app.status(key).await?)?;
    Ok(Json(app.command(key, op, data).await?))
}
async fn get(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    let diameter = q.get("nozzle_diameter").map_or("0.4", String::as_str);
    send(
        &app,
        &actor,
        key,
        "kprofiles:read",
        "kprofiles/get",
        json!({"nozzle_diameter":diameter}),
    )
    .await
}
fn profile_permission(input: &Value) -> &'static str {
    if input.get("slot_id").is_none() && input.get("setting_id").is_none() {
        "kprofiles:create"
    } else {
        "kprofiles:update"
    }
}
async fn set(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    send(
        &app,
        &actor,
        key,
        profile_permission(&input),
        "kprofiles/set",
        profile(&input, false)?,
    )
    .await
}
async fn batch(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    let items = input
        .as_array()
        .ok_or_else(|| ApiError::invalid("Expected a list of profiles"))?;
    let (first, rest) = items
        .split_first()
        .ok_or_else(|| ApiError::bad("No profiles provided"))?;
    // Check the original identifiers before profile() fills in device defaults.
    for item in rest {
        actor.require(profile_permission(item))?;
    }
    let parsed = items
        .iter()
        .map(|p| profile(p, false))
        .collect::<ApiResult<Vec<_>>>()?;
    send(
        &app,
        &actor,
        key,
        profile_permission(first),
        "kprofiles/batch",
        json!({"profiles":parsed}),
    )
    .await
}
async fn remove(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    send(
        &app,
        &actor,
        key,
        "kprofiles:delete",
        "kprofiles/delete",
        profile(&input, true)?,
    )
    .await
}

// Remember the calibration only after the provider confirms the slot was configured.
pub(super) async fn remember(
    app: &App,
    key: i64,
    unit: i32,
    tray: i32,
    state: &Value,
    data: &Value,
) -> ApiResult<()> {
    if data["cali_idx"].as_i64().is_none_or(|v| v < 0) {
        return Ok(());
    }
    let map = &state["ams_extruder_map"];
    let extruder = if unit == 255 && map.as_object().is_some_and(|v| !v.is_empty()) {
        1 - i64::from(tray)
    } else {
        map[unit.to_string()].as_i64().unwrap_or_default()
    };
    let mut tx = app.db.begin().await?;
    for (bindings, profiles, column) in [
        (
            "spoolman_slot_assignments",
            "spoolman_k_profile",
            "spoolman_spool_id",
        ),
        ("spool_assignment", "spool_k_profile", "spool_id"),
    ] {
        if let Some(binding) = tx.one(bindings, slot(key, unit, tray)).await? {
            let mut keys = json!({"printer_id":key,"extruder":extruder,"nozzle_diameter":data["nozzle_diameter"]});
            keys[column] = binding[column].clone();
            let nonempty = |key: &str| data[key].as_str().filter(|s| !s.is_empty());
            let mut values = json!({"k_value":data["k_value"],"cali_idx":data["cali_idx"],"name":nonempty("tray_sub_brands"),"setting_id":nonempty("kprofile_setting_id")});
            // Local rows predate the composite constraint. Update only the first.
            if let Some(row) = tx.one(profiles, keys.clone()).await? {
                tx.update(profiles, id(&row)?, values).await?;
            } else {
                for field in [column, "printer_id", "extruder", "nozzle_diameter"] {
                    values[field] = keys[field].take();
                }
                tx.insert(profiles, values).await?;
            }
            break;
        }
    }
    tx.commit().await
}
