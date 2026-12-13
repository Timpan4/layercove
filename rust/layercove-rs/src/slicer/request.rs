use super::*;
use std::collections::HashSet;

pub(super) fn preset(v: &Value, max: usize) -> ApiResult<Value> {
    if !matches!(
        string(&v["source"]),
        "standard" | "local" | "cloud" | "orca_cloud"
    ) || required(v, "id")?.chars().count() > max
    {
        return Err(invalid("Invalid slicer profile reference"));
    }
    Ok(fields(v, &["source", "id"]))
}

fn overrides(v: &Value, limit: usize) -> ApiResult<()> {
    let obj = v
        .as_object()
        .ok_or_else(|| invalid("Invalid setting overrides"))?;
    if obj.len() > limit || v.to_string().len() > limit * 256 {
        return Err(invalid("Too many setting overrides"));
    }
    for (key, value) in obj {
        if key.is_empty()
            || key.len() > 128
            || !key.bytes().enumerate().all(|(i, c)| {
                c.is_ascii_alphanumeric() || c == b'_' || i > 0 && matches!(c, b'.' | b'-')
            })
            || value.is_object()
            || array(value)
                .iter()
                .any(|a| a.is_object() || a.is_null() || a.is_array())
        {
            return Err(invalid("Invalid setting key or value"));
        }
    }
    Ok(())
}

fn model(v: &Value) -> ApiResult<Value> {
    if !v.is_object() || v.to_string().len() > 256 * 1024 {
        return Err(invalid("Invalid or oversized model state"));
    }
    let mut ids = HashSet::new();
    let mut objects = Vec::new();
    for key in ["objects", "lay_flat_object_ids", "hidden_object_ids"] {
        if v.get(key)
            .is_some_and(|x| !x.is_array() || array(x).len() > 256)
        {
            return Err(invalid("Invalid model object list"));
        }
    }
    for obj in array(&v["objects"]) {
        let key = required(obj, "id")?;
        if !ids.insert(key)
            || key.len() > 128
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        {
            return Err(invalid("Invalid or duplicate model object ID"));
        }
        let mut row = json!({"id":key,"overrides":{},"transform":null});
        if let Some(settings) = obj.get("overrides") {
            overrides(settings, 128)?;
            row["overrides"] = settings.clone();
        }
        let t = &obj["transform"];
        if !t.is_null() {
            if !t.is_object() {
                return Err(invalid("Invalid transform"));
            }
            let mut transform =
                json!({"position":[0.,0.,0.],"rotation":[0.,0.,0.],"scale":[1.,1.,1.]});
            for prop in ["position", "rotation", "scale"] {
                if let Some(values) = t.get(prop) {
                    if array(values).len() != 3
                        || array(values)
                            .iter()
                            .any(|n| n.as_f64().is_none_or(|x| prop == "scale" && x <= 0.))
                    {
                        return Err(invalid("Invalid transform vector"));
                    }
                    transform[prop] = values.clone();
                }
            }
            row["transform"] = transform;
        }
        objects.push(row);
    }
    let mut state =
        json!({"objects":objects,"hidden_object_ids":[],"lay_flat_object_ids":[],"arrange":false});
    for key in ["hidden_object_ids", "lay_flat_object_ids"] {
        let mut seen = HashSet::new();
        for entry in array(&v[key]) {
            if !ids.contains(string(entry)) || !seen.insert(string(entry)) {
                return Err(invalid("Unknown or duplicate object ID"));
            }
        }
        if v[key].is_array() {
            state[key] = v[key].clone();
        }
    }
    if let Some(b) = v.get("arrange") {
        state["arrange"] = json!(b.as_bool().ok_or_else(|| invalid("Invalid arrange"))?);
    }
    if state.to_string().len() > 256 * 1024 {
        return Err(invalid("Oversized model state"));
    }
    Ok(state)
}

pub(super) fn normalize(input: &Value) -> ApiResult<Value> {
    let mut req = fields(
        input,
        &[
            "printer_preset_id",
            "process_preset_id",
            "filament_preset_id",
            "plate",
            "export_3mf",
            "destination_artifact_kind",
            "arrange",
            "bed_type",
            "schema_hash",
            "process_overrides",
            "catalog_printer_id",
            "catalog_binding_id",
            "catalog_process_profile_id",
            "catalog_filament_profile_ids",
            "catalog_acknowledgement",
            "catalog_selection_evidence",
            "catalog_history_job_id",
            "catalog_history_mode",
            "catalog_tombstone_acknowledgement",
        ],
    );
    if let Some(obj) = req.as_object_mut() {
        obj.retain(|_, v| !v.is_null());
    }
    if input
        .get("filament_presets")
        .is_some_and(|v| !v.is_array() || array(v).len() > 64)
    {
        return Err(invalid("Invalid filament preset list"));
    }
    let mut filaments = array(&input["filament_presets"])
        .iter()
        .map(|f| preset(f, 512))
        .collect::<ApiResult<Vec<_>>>()?;
    for kind in ["printer", "process", "filament"] {
        let slot = format!("{kind}_preset");
        let legacy = &input[format!("{slot}_id")];
        req[&slot] = if !input[&slot].is_null() {
            preset(&input[&slot], 512)?
        } else if kind == "filament" && !filaments.is_empty() {
            filaments[0].clone()
        } else if !legacy.is_null() {
            json!({"source":"local","id":positive(legacy)?.to_string()})
        } else {
            return Err(ApiError::invalid(format!("{kind} preset is required")));
        };
        if !legacy.is_null() {
            positive(legacy)?;
        }
    }
    if filaments.is_empty() {
        filaments.push(req["filament_preset"].clone());
    }
    req["filament_presets"] = Value::Array(filaments);
    if req.get("plate").is_some_and(|x| x.as_u64().is_none())
        || req
            .get("bed_type")
            .is_some_and(|v| !v.is_string() || string(v).chars().count() > 64)
        || ["export_3mf", "arrange"]
            .iter()
            .any(|key| req.get(key).is_some_and(|v| !v.is_boolean()))
        || req
            .get("destination_artifact_kind")
            .is_some_and(|x| !matches!(string(x), "bambu_3mf" | "klipper_gcode"))
    {
        return Err(invalid("Invalid slice options"));
    }
    if !input["model_state"].is_null() {
        req["model_state"] = model(&input["model_state"])?;
    }
    if let Some(v) = req.get("process_overrides") {
        overrides(v, 256)?;
    }
    let needs_schema = !req["schema_hash"].is_null()
        || !req["model_state"].is_null()
        || req["process_overrides"]
            .as_object()
            .is_some_and(|m| !m.is_empty());
    if needs_schema && !is_digest(string(&req["schema_hash"])) {
        return Err(invalid(
            "A valid schema_hash is required for workbench settings",
        ));
    }
    let keys = [
        "catalog_binding_id",
        "catalog_printer_id",
        "catalog_process_profile_id",
    ];
    let ids = &req["catalog_filament_profile_ids"];
    if !ids.is_null() && !ids.is_array() {
        return Err(invalid("Invalid catalog filament IDs"));
    }
    if keys.iter().any(|k| !req[k].is_null()) || !array(ids).is_empty() {
        for key in keys {
            positive(&req[key])?;
        }
        if array(ids).len() != array(&req["filament_presets"]).len() {
            return Err(invalid("Filament slot count mismatch"));
        }
        for item in array(ids) {
            positive(item)?;
        }
    }
    for k in [
        "catalog_acknowledgement",
        "catalog_tombstone_acknowledgement",
        "catalog_selection_evidence",
    ] {
        if let Some(v) = req.get(k)
            && (!v.is_object() || v.to_string().len() > 64 * 1024)
        {
            return Err(invalid("Invalid catalog evidence"));
        }
    }
    if !req["catalog_history_job_id"].is_null() || !req["catalog_history_mode"].is_null() {
        positive(&req["catalog_history_job_id"])?;
        if !matches!(string(&req["catalog_history_mode"]), "exact" | "upgrade") {
            return Err(invalid("Invalid history mode"));
        }
    }
    if !req["catalog_tombstone_acknowledgement"].is_null() && req["catalog_history_mode"] != "exact"
    {
        return Err(invalid(
            "Only exact re-slices accept a tombstone acknowledgement",
        ));
    }
    Ok(req)
}

pub(super) fn validate_scope(settings: &Value, schema: &Value, scope: &str) -> ApiResult<()> {
    let Some(map) = settings.as_object() else {
        return Ok(());
    };
    for (key, value) in map {
        let Some(option) = array(&schema["options"]).iter().find(|o| o["key"] == *key) else {
            if scope == "global" && key == "curr_bed_type" && value.is_string() {
                continue;
            }
            return Err(ApiError::bad(format!("Unknown process setting: {key}")));
        };
        let scopes = &schema["scopes"][key];
        let allowed = scopes == scope || array(scopes).iter().any(|s| s == scope);
        let valid_type = match string(&option["type"]) {
            "bool" | "boolean" => value.is_boolean(),
            "int" | "integer" => value.is_i64() || value.is_u64(),
            "number" | "float" | "percent" => value.is_number(),
            "string" | "enum" => value.is_string(),
            _ => true,
        };
        let out_of_range = value.as_f64().is_some_and(|v| {
            option
                .get("min")
                .unwrap_or(&option["minimum"])
                .as_f64()
                .is_some_and(|m| v < m)
                || option
                    .get("max")
                    .unwrap_or(&option["maximum"])
                    .as_f64()
                    .is_some_and(|m| v > m)
        });
        if !allowed
            || !valid_type
            || out_of_range
            || option
                .get("choices")
                .unwrap_or(&option["enum"])
                .as_array()
                .is_some_and(|a| !a.contains(value))
        {
            return Err(ApiError::bad(format!("Invalid {scope} setting: {key}")));
        }
    }
    Ok(())
}
