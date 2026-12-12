//! Merge sparse unit and tray reports by hardware ID, including empty slots,
//! external spools, independent dryer firmware and dual-nozzle routing.
use super::*;

fn entry(values: &mut Vec<Value>, id: i64) -> &mut Value {
    let index = values
        .iter()
        .position(|v| v["id"] == id)
        .unwrap_or_else(|| {
            values.push(json!({"id":id}));
            values.len() - 1
        });
    &mut values[index]
}

fn update_tray(out: &mut Value, raw: &Value) {
    let state = int(&raw["state"]);
    if raw["tray_type"] == "" || (matches!(state, Some(9 | 10)) && raw.get("tray_type").is_none()) {
        *out = json!({"id":out["id"],"remain":0,"state":state});
        return;
    }
    for k in [
        "tray_type",
        "tray_color",
        "tray_sub_brands",
        "tray_id_name",
        "tray_info_idx",
        "tag_uid",
        "tray_uuid",
    ] {
        if let Some(value) = raw[k].as_str() {
            out[k] = if matches!(k, "tag_uid" | "tray_uuid") && value.trim_matches('0').is_empty() {
                Value::Null
            } else {
                json!(value)
            };
        }
    }
    for k in [
        "remain",
        "cali_idx",
        "nozzle_temp_min",
        "nozzle_temp_max",
        "drying_temp",
        "drying_time",
        "state",
    ] {
        if let Some(value) = int(&raw[k]) {
            out[k] = json!(value);
        }
    }
    if let Some(k) = number(&raw["k"]) {
        out["k"] = json!(k);
    }
    if out["remain"].is_null() {
        out["remain"] = json!(0);
    }
}

fn update_unit(unit: &mut Value, raw: &Value, map: &mut Value) {
    if let Some(h) = int(&raw["humidity_raw"]).or_else(|| int(&raw["humidity"])) {
        unit["humidity"] = json!(h);
    }
    if let Some(t) = number(&raw["temp"]) {
        unit["temp"] = json!(t);
    }
    if let Some(t) = int(&raw["dry_time"]) {
        unit["dry_time"] = json!(t);
    }
    if unit["dry_time"].is_null() {
        unit["dry_time"] = json!(0);
    }
    if let Some(info) = status::hex(&raw["info"]) {
        let ext = (info >> 8) & 15;
        if ext != 14 {
            map[unit["id"].to_string()] = json!(ext);
        }
        unit["dry_status"] = json!((info >> 4) & 15);
        unit["dry_sub_status"] = json!((info >> 22) & 15);
    }
    if let Some(reasons) = raw["dry_sf_reason"].as_array() {
        unit["dry_sf_reason"] = json!(reasons.iter().filter_map(int).collect::<Vec<_>>());
    }
    for (from, to) in [
        ("serial_number", "serial_number"),
        ("sn", "serial_number"),
        ("sw_ver", "sw_ver"),
        ("module_type", "module_type"),
    ] {
        if let Some(value) = raw[from].as_str().filter(|s| !s.is_empty()) {
            unit[to] = json!(value);
        }
    }
    let mut trays = list(&unit["tray"]).to_vec();
    for (i, t) in list(&raw["tray"]).iter().take(4).enumerate() {
        let id = int(&t["id"]).unwrap_or(i as i64);
        if (0..=3).contains(&id) {
            update_tray(entry(&mut trays, id), t);
        }
    }
    trays.sort_by_key(|t| int(&t["id"]));
    unit["is_ams_ht"] = json!(trays.len() == 1);
    unit["tray"] = Value::Array(trays);
}

pub(super) fn apply(
    s: &mut Value,
    d: &Value,
    report: &Value,
    versions: &HashMap<i64, Value>,
    model: &str,
) {
    let ams = d.get("ams").unwrap_or(&report["ams"]);
    if let Some(status) = int(&d["ams_status"]).or_else(|| int(&ams["ams_status"])) {
        s["ams_status_main"] = json!((status >> 8) & 255);
        s["ams_status_sub"] = json!(status & 255);
    }
    let switch = &d["device"]["fila_switch"];
    if switch.is_object() {
        let ints = |key: &str| {
            list(&switch[key])
                .iter()
                .filter_map(int)
                .collect::<Vec<_>>()
        };
        s["fila_switch"] = json!({"installed":true,"in_slots":ints("in"),"out_extruders":ints("out"),"stat":int(&switch["stat"]).unwrap_or(0),"info":int(&switch["info"]).unwrap_or(0)});
    }
    let slots = list(&d["vir_slot"]);
    let trays = if !slots.is_empty() {
        slots
    } else if d["vt_tray"].is_object() {
        std::slice::from_ref(&d["vt_tray"])
    } else {
        list(&d["vt_tray"])
    };
    let single = (status::bed_slinger(model)
        || matches!(
            model,
            "P1P"
                | "P1S"
                | "P2S"
                | "N7"
                | "X1"
                | "X1C"
                | "X1E"
                | "C11"
                | "C12"
                | "C13"
                | "H2S"
                | "O1S"
        ))
        && list(&s["nozzles"]).len() == 1
        && list(&s["vt_tray"]).len() < 2
        && trays.len() == 1;
    if !trays.is_empty()
        && let Some(external) = s["vt_tray"].as_array_mut()
    {
        for (i, raw) in trays.iter().take(2).enumerate() {
            let id = match int(&raw["id"]) {
                Some(255) if single => 254,
                Some(id @ (254 | 255)) => id,
                None if raw["id"].is_null() => {
                    if i == 0 {
                        254
                    } else {
                        255
                    }
                }
                _ => continue,
            };
            update_tray(entry(external, id), raw);
        }
        external.sort_by_key(|tray| int(&tray["id"]));
    }

    if let Some(now) = int(&ams["tray_now"]).filter(|n| (0..=255).contains(n)) {
        s["tray_now"] = json!(now);
    }
    if list(&s["nozzles"]).len() > 1 && int(&s["tray_now"]).is_some_and(|n| (0..4).contains(&n)) {
        for ext in list(&d["device"]["extruder"]["info"]) {
            if ext["id"] == s["active_extruder"]
                && let Some(snow) = int(&ext["snow"])
            {
                let unit = snow >> 8;
                if (0..4).contains(&unit) {
                    s["tray_now"] = json!(unit * 4 + (snow & 3));
                } else if (128..=135).contains(&unit) {
                    s["tray_now"] = json!(unit);
                }
            }
        }
    }
    if ams.is_null() && report["info"]["module"].is_null() {
        return;
    }
    if !ams.is_null() {
        s["last_ams_update"] = json!(chrono::Utc::now().timestamp_millis() as f64 / 1000.0);
    }
    let mut units = list(&s["ams"]).to_vec();
    let raw = if ams.is_array() { ams } else { &ams["ams"] };
    if raw.is_array() {
        s["ams_exists"] = json!(true);
        for u in list(raw) {
            if let Some(id @ (0..=3 | 128..=135)) = int(&u["id"]) {
                update_unit(entry(&mut units, id), u, &mut s["ams_extruder_map"]);
            }
        }
    }
    let bits =
        status::hex(&ams["tray_exist_bits"]).filter(|b| *b != 0 || ams["power_on_flag"] != false);
    for unit in &mut units {
        let Some(id) = int(&unit["id"]) else { continue };
        if let Some(version) = versions.get(&id) {
            for k in ["serial_number", "sw_ver", "module_type"] {
                if !text(&version[k]).is_empty() {
                    unit[k] = version[k].clone();
                }
            }
        }
        if let Some(mask) = bits
            && (0..=3).contains(&id)
            && let Some(trays) = unit["tray"].as_array_mut()
        {
            for t in trays {
                if let Some(slot @ 0..=3) = int(&t["id"])
                    && mask & (1 << (id * 4 + slot)) == 0
                {
                    *t = json!({"id":slot,"state":9,"remain":0});
                }
            }
        }
        if let Some(tray) = list(&unit["tray"])
            .iter()
            .find(|t| !text(&t["tray_type"]).is_empty())
        {
            let temp = tray["drying_temp"].clone();
            unit["dry_filament"] = tray["tray_type"].clone();
            unit["dry_target_temp"] = temp;
        }
    }
    units.sort_by_key(|u| int(&u["id"]));
    s["ams"] = Value::Array(units);
}
