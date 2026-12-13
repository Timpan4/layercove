//! Translate only named API operations. Never forward a client-supplied MQTT
//! document, command name, topic, or G-code string.
use super::*;

pub(super) type Plan = (Vec<Value>, Value);
fn invalid() -> ApiError {
    ApiError::bad("Invalid printer command or parameter")
}
fn range(v: &Value, min: i64, max: i64) -> ApiResult<i64> {
    int(v)
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(invalid)
}
fn option(v: &Value, default: i64, min: i64, max: i64) -> ApiResult<i64> {
    if v.is_null() {
        Ok(default)
    } else {
        range(v, min, max)
    }
}
fn required_flag(v: &Value) -> ApiResult<bool> {
    if v.is_null() {
        Err(invalid())
    } else {
        flag(v, false)
    }
}
fn input<'a>(v: &'a Value, k: &str) -> ApiResult<&'a str> {
    v[k].as_str()
        .filter(|s| s.len() <= 256 && !s.chars().any(char::is_control))
        .ok_or_else(invalid)
}
fn command(data: Value) -> Value {
    let mut body = data;
    if body["sequence_id"].is_null() {
        body["sequence_id"] = json!(sequence());
    }
    json!({"print":body})
}
fn success(message: impl Into<String>) -> Value {
    json!({"success":true,"message":message.into()})
}
fn one(message: Value, response: impl Into<String>) -> Plan {
    (vec![message], success(response))
}
fn gcode(line: String, message: String) -> Plan {
    one(
        command(json!({"command":"gcode_line","param":line})),
        message,
    )
}
fn distance(v: &Value, max: f64) -> ApiResult<f64> {
    number(v)
        .filter(|x| x.abs() <= max && *x != 0.0)
        .ok_or_else(invalid)
}

pub(super) fn build(op: &str, p: &Value, model: &str, status: &Value) -> ApiResult<Plan> {
    let plan = match op {
        "print/pause" | "print/resume" | "print/stop" => {
            let action = op.trim_start_matches("print/");
            one(
                command(json!({"command":action,"sequence_id":"0"})),
                format!("Print {action} command sent"),
            )
        }
        "refresh-status" => (
            vec![json!({"pushing":{"command":"pushall"}})],
            json!({"status":"refresh_requested"}),
        ),
        "print-speed" => {
            let mode = range(&p["mode"], 1, 4)?;
            let name = match mode {
                1 => "Silent",
                2 => "Standard",
                3 => "Sport",
                _ => "Ludicrous",
            };
            one(
                command(
                    json!({"command":"print_speed","param":mode.to_string(),"sequence_id":"0"}),
                ),
                format!("Print speed set to {name}"),
            )
        }
        "temperature/nozzle" => {
            let t = range(&p["target"], 0, 320)?;
            let nozzle = option(&p["nozzle"], 0, 0, 1)?;
            gcode(
                format!("M104 T{nozzle} S{t}"),
                format!("Nozzle temperature set to {t}°C"),
            )
        }
        "temperature/bed" => {
            let t = range(&p["target"], 0, 140)?;
            gcode(
                format!("M140 S{t}"),
                format!("Bed temperature set to {t}°C"),
            )
        }
        "temperature/chamber" => {
            if !status::heater(model) {
                return Err(ApiError::bad("This printer has no active chamber heater"));
            }
            let t = range(&p["target"], 0, 60)?;
            gcode(
                format!("M141 S{t}"),
                format!("Chamber temperature set to {t}°C"),
            )
        }
        "fan-speed" => {
            let (fan, name) = match text(&p["fan"]) {
                "part" => (1, "Part cooling"),
                "aux" => (2, "Auxiliary"),
                "chamber" => (3, "Chamber"),
                _ => return Err(invalid()),
            };
            let speed = range(&p["speed"], 0, 100)?;
            let pwm = (speed as f64 * 255.0 / 100.0).round_ties_even();
            gcode(
                format!("M106 P{fan} S{pwm}"),
                format!("{name} fan set to {speed}%"),
            )
        }
        "select-extruder" => {
            let extruder = range(&p["extruder"], 0, 1)?;
            one(
                command(json!({"command":"select_extruder","extruder_index":extruder})),
                if extruder == 1 {
                    "Left nozzle selected"
                } else {
                    "Right nozzle selected"
                },
            )
        }
        "airduct-mode" => {
            let mode = match text(&p["mode"]) {
                "cooling" => 0,
                "heating" => 1,
                _ => return Err(invalid()),
            };
            one(
                command(json!({"command":"set_airduct","modeId":mode,"submode":-1})),
                format!("Airduct mode set to {}", text(&p["mode"])),
            )
        }
        "chamber-light" => {
            let mode = if required_flag(&p["on"])? {
                "on"
            } else {
                "off"
            };
            let messages=["chamber_light","chamber_light2"].into_iter().map(|led|json!({"system":{"command":"ledctrl","led_node":led,"led_mode":mode,
                "led_on_time":500,"led_off_time":500,"loop_times":0,"interval_time":0,"sequence_id":sequence()}})).collect();
            (messages, success(format!("Chamber light {mode}")))
        }
        "home-axes" => {
            if !matches!(p["axes"].as_str().unwrap_or("all"), "z" | "xy" | "all") {
                return Err(invalid());
            }
            gcode("G28".into(), "Full auto-home sequence sent".into())
        }
        "bed-jog" => {
            let mm = distance(&p["distance"], 200.0)?;
            let z = if status::bed_slinger(model) { -mm } else { mm };
            let mut line = format!("G91\nG1 Z{z:.2} F600\nG90");
            if flag(&p["force"], false)? {
                line = format!("M211 S0\n{line}\nM211 S1");
            }
            gcode(line, format!("Bed jog {mm:+.1} mm sent"))
        }
        "xy-jog" => {
            let axis = |v: &Value| {
                if v.is_null() {
                    Ok(0.0)
                } else {
                    number(v).filter(|n| n.abs() <= 200.0).ok_or_else(invalid)
                }
            };
            let (x, y) = (axis(&p["x"])?, axis(&p["y"])?);
            if x == 0.0 && y == 0.0 {
                return Err(invalid());
            }
            let mut axes = vec![];
            if x != 0.0 {
                axes.push(format!("X{x:.2}"));
            }
            if y != 0.0 {
                axes.push(format!("Y{y:.2}"));
            }
            gcode(
                format!("G91\nG1 {} F6000\nG90", axes.join(" ")),
                format!("XY jog X{x:+.1} Y{y:+.1} mm sent"),
            )
        }
        "extruder-jog" => {
            let mm = distance(&p["distance"], 100.0)?;
            gcode(
                format!("M83\nG1 E{mm:.2} F300\nM82"),
                format!("Extruder jog {mm:+.1} mm sent"),
            )
        }
        "hms/clear" => one(
            command(json!({"command":"clean_print_error","sequence_id":"0"})),
            "HMS errors cleared",
        ),
        "hms/execute-action" => hms(p)?,
        "print/skip-objects" => {
            let ids = if p.is_array() {
                list(p)
            } else {
                list(&p["object_ids"])
            };
            if !matches!(text(&status["state"]), "RUNNING" | "PAUSE")
                || ids.is_empty()
                || ids.iter().any(|id| {
                    !id.is_u64() || !list(&status["objects"]).iter().any(|o| o["id"] == *id)
                })
            {
                return Err(ApiError::bad("Invalid object IDs"));
            }
            (
                vec![command(json!({"command":"skip_objects","obj_list":ids}))],
                json!({"success":true,"skipped_objects":ids,"message":format!("Skipped {} object(s)",ids.len())}),
            )
        }
        "print-options" => print_options(p)?,
        "calibration" => {
            let mut mask = 0;
            let mut result = json!({"success":true});
            for (i, key) in [
                "bed_leveling",
                "vibration",
                "motor_noise",
                "nozzle_offset",
                "high_temp_heatbed",
            ]
            .iter()
            .enumerate()
            {
                let set = flag(&p[*key], false)?;
                if set {
                    mask |= 2 << i;
                }
                result[*key] = json!(set);
            }
            if mask == 0 {
                return Err(ApiError::bad("Select at least one calibration option"));
            }
            (
                vec![command(json!({"command":"calibration","option":mask}))],
                result,
            )
        }
        "ams-backup" => {
            let enabled = required_flag(&p["enabled"])?;
            (
                vec![command(
                    json!({"command":"print_option","auto_switch_filament":enabled}),
                )],
                json!({"success":true,"ams_filament_backup":enabled}),
            )
        }
        "ams/load" | "ams/unload" => change_filament(op, p, status)?,
        "drying/start" | "drying/stop" => drying(op, p, status, model)?,
        "kprofiles/set" | "kprofiles/batch" | "kprofiles/delete" => kprofiles(op, p, status)?,
        _ => slot(op, p, status)?,
    };
    Ok(plan)
}

fn print_options(p: &Value) -> ApiResult<Plan> {
    let enabled = required_flag(&p["enabled"])?;
    let module = input(p, "module_name")?;
    let halt = flag(&p["print_halt"], true)? && p["sensitivity"] != "never_halt";
    let sensitivity = p["sensitivity"].as_str().unwrap_or("medium");
    if !matches!(sensitivity, "low" | "medium" | "high" | "never_halt") {
        return Err(invalid());
    }
    let message = match module {
        "auto_recovery_step_loss" => {
            command(json!({"command":"print_option","auto_recovery":enabled}))
        }
        "spaghetti_detector"
        | "first_layer_inspector"
        | "printing_monitor"
        | "buildplate_marker_detector"
        | "allow_skip_parts"
        | "pileup_detector"
        | "clump_detector"
        | "airprint_detector" => {
            let mut xcam = json!({"command":"xcam_control_set","sequence_id":sequence(),"module_name":module,"control":enabled,"enable":enabled,"print_halt":halt});
            if sensitivity != "never_halt" {
                xcam["halt_print_sensitivity"] = json!(sensitivity);
            }
            json!({"xcam":xcam})
        }
        _ => return Err(invalid()),
    };
    Ok((
        vec![message],
        json!({"success":true,"module_name":module,"enabled":enabled,"print_halt":halt,"sensitivity":sensitivity}),
    ))
}

fn change_filament(op: &str, p: &Value, s: &Value) -> ApiResult<Plan> {
    let temp = |key: &str, fallback: f64| {
        number(&s["temperatures"][key])
            .filter(|t| (180.0..=320.0).contains(t))
            .unwrap_or(fallback)
            .trunc() as i32
    };
    let (ams, slot, target, heat, message) = if op == "ams/unload" {
        let now = range(&s["tray_now"], 0, 255)?;
        (
            if now >= 254 { 255 } else { now / 4 },
            255,
            255,
            temp("nozzle", 210.0),
            "Unloading filament".into(),
        )
    } else {
        let tray = range(&p["tray_id"], 0, 255)?;
        match tray {
            0..=15 => (
                tray / 4,
                tray % 4,
                tray,
                -1,
                format!(
                    "Loading filament from AMS {} slot {}",
                    tray / 4,
                    tray % 4 + 1
                ),
            ),
            254 => (
                255,
                254,
                254,
                -1,
                "Loading filament from external spool".into(),
            ),
            255 => (
                255,
                0,
                255,
                temp("nozzle_2", 215.0),
                "Loading filament from Ext-R".into(),
            ),
            _ => return Err(invalid()),
        }
    };
    Ok(one(
        command(
            json!({"command":"ams_change_filament","ams_id":ams,"slot_id":slot,"target":target,"curr_temp":heat,"tar_temp":heat}),
        ),
        message,
    ))
}

fn unit(s: &Value, id: i64) -> &Value {
    list(&s["ams"])
        .iter()
        .find(|a| int(&a["id"]) == Some(id))
        .unwrap_or(&Value::Null)
}

fn drying(op: &str, p: &Value, s: &Value, model: &str) -> ApiResult<Plan> {
    let id = range(&p["ams_id"], 0, 135)?;
    if !matches!(id,0..=3|128..=135) {
        return Err(invalid());
    }
    let start = op == "drying/start";
    let unit = unit(s, id);
    let (temp, hours, filament, rotate, result) = if start {
        if !status::drying(model, text(&s["firmware_version"])) {
            return Err(ApiError::bad(
                "Drying not supported for this printer model or firmware version",
            ));
        }
        if list(&unit["dry_sf_reason"])
            .iter()
            .filter_map(int)
            .any(|n| (0..=8).contains(&n))
        {
            return Err(ApiError::conflict(
                "AMS cannot start drying in its current state",
            ));
        }
        let temp = option(&p["temp"], 45, 45, 85)?;
        let hours = option(&p["duration"], 4, 1, 24)?;
        let filament = p["filament"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                list(&unit["tray"])
                    .iter()
                    .find_map(|t| t["tray_type"].as_str().filter(|s| !s.is_empty()))
            })
            .unwrap_or("PLA");
        (
            temp,
            hours,
            filament,
            flag(&p["rotate_tray"], false)?,
            json!({"status":"drying_started","ams_id":id,"temp":temp,"duration":hours}),
        )
    } else {
        (
            0,
            0,
            "",
            false,
            json!({"status":"drying_stopped","ams_id":id}),
        )
    };
    let msg = command(
        json!({"command":"ams_filament_drying","ams_id":id,"temp":temp,"cooling_temp":if start{20}else{0},
        "duration":hours,"humidity":0,"mode":u8::from(start),"rotate_tray":rotate,"filament":filament,"close_power_conflict":false}),
    );
    Ok((vec![msg], result))
}

fn hms(p: &Value) -> ApiResult<Plan> {
    let code = input(p, "print_error")?;
    if !matches!(code.len(), 8 | 16)
        || !code.bytes().all(|b| b.is_ascii_hexdigit())
        || text(&p["job_id"]).len() > 64
    {
        return Err(invalid());
    }
    let err = u64::from_str_radix(code, 16)
        .map_err(|_| invalid())?
        .to_string();
    let action = input(p, "action")?;
    let mut body = match action {
        "RESUME_PRINTING"
        | "RESUME_PRINTING_DEFECTS"
        | "RESUME_PRINTING_PROBELM_SOLVED"
        | "PROBLEM_SOLVED_RESUME"
        | "FILAMENT_LOAD_RESUME"
        | "PROCEED"
        | "DBL_CHECK_RESUME" => json!({"command":"resume","param":""}),
        "STOP_PRINTING" => json!({"command":"stop","param":""}),
        "IGNORE_RESUME" | "IGNORE_NO_REMINDER_NEXT_TIME" | "DONT_REMIND_NEXT_TIME" => {
            json!({"command":"ignore","param":"reserve","err":err,"job_id":text(&p["job_id"])})
        }
        "NO_REMINDER_NEXT_TIME" => json!({"command":"idle_ignore","err":err,"type":0}),
        "FILAMENT_EXTRUDED" | "DBL_CHECK_DONE" => json!({"command":"ams_control","param":"done"}),
        "RETRY_FILAMENT_EXTRUDED" | "CONTINUE" | "RETRY_PROBLEM_SOLVED" | "DBL_CHECK_RETRY" => {
            json!({"command":"ams_control","param":"resume"})
        }
        "ABORT" => json!({"command":"ams_control","param":"abort"}),
        "OK_BUTTON" | "DBL_CHECK_OK" => json!({"command":"clean_print_error"}),
        "REFRESH_NOZZLE" => json!({"command":"refresh_nozzle"}),
        "TURN_OFF_FIRE_ALARM" => json!({"command":"buzzer_ctrl","mode":0}),
        "STOP_DRYING" => json!({"command":"auto_stop_ams_dry"}),
        "DISABLE_PURIFICATION" => json!({"command":"close_air_filt"}),
        "CHECK_ASSISTANT" | "JUMP_TO_LIVEVIEW" | "OK_JUMP_RACK" | "REMOVE_CLOSE_BTN"
        | "LOAD_VIRTUAL_TRAY" | "CANCLE" | "DBL_CHECK_CANCEL" => {
            return Ok((vec![], success("No printer command required")));
        }
        _ => return Err(invalid()),
    };
    body["sequence_id"] = json!("0");
    let refresh = json!({"pushing":{"command":"pushall","sequence_id":"0"}});
    let mut messages = vec![command(body), refresh.clone()];
    if action == "DBL_CHECK_OK" {
        messages.push(json!({"system":{"command":"uiop","name":"print_error","action":"close","source":1,"type":"dialog","err":code.to_ascii_uppercase(),"sequence_id":"0"}}));
        messages.push(refresh);
    }
    Ok((
        messages,
        json!({"success":true,"confirmed":false,"message":"Broker received HMS action. Printer execution unconfirmed."}),
    ))
}

const GENERIC: &[(&str, &str)] = &[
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

fn slot(op: &str, p: &Value, status: &Value) -> ApiResult<Plan> {
    let parts = op.split('/').collect::<Vec<_>>();
    let (a, t, action) = match parts.as_slice() {
        ["ams", a, "slot", t, "refresh"] => (a, t, "refresh"),
        ["ams", a, "tray", t, "reset"] => (a, t, "reset"),
        ["slots", a, t, "configure"] => (a, t, "configure"),
        _ => return Err(ApiError::bad("Unsupported Bambu printer operation")),
    };
    let ams = a.parse::<i64>().map_err(|_| invalid())?;
    let tray = t.parse::<i64>().map_err(|_| invalid())?;
    if !matches!((ams, tray), (0..=3, 0..=3) | (128..=135, 0) | (255, 0..=1)) {
        return Err(invalid());
    }
    if action == "refresh" {
        if ams == 255 || status["tray_now"] != 255 {
            return Err(ApiError::bad("Please unload filament first"));
        }
        return Ok(one(
            command(
                json!({"command":"ams_get_rfid","ams_id":ams,"slot_id":tray,"sequence_id":"0"}),
            ),
            format!("Refreshing AMS {ams} tray {tray}"),
        ));
    }
    let external = list(&status["vt_tray"]);
    let (address, wire_tray, slot) = match ams {
        255 if external.len() > 1 => (254 + tray, 0, 0),
        255 => (255, 254, 0),
        0..=3 => (ams, tray, tray),
        _ => (ams, tray, 0),
    };
    let mut setting = json!({"command":"ams_filament_setting","ams_id":address,"tray_id":wire_tray,"slot_id":slot,"sequence_id":"0",
        "tray_info_idx":"","tray_type":"","tray_sub_brands":"","tray_color":"00000000","nozzle_temp_min":0,"nozzle_temp_max":0});
    let refresh = json!({"pushing":{"command":"pushall"}});
    if action == "reset" {
        return Ok((
            vec![command(setting), refresh],
            success(format!("Reset AMS {ams} tray {tray}")),
        ));
    }
    let rfid = flag(&p["rfid_slot"], false)?;
    let mut messages = vec![];
    let material = text(&p["tray_type"]);
    let brand = text(&p["tray_sub_brands"]);
    let mut preset = text(&p["tray_info_idx"]);
    let mut setting_id = text(&p["setting_id"]);
    if preset.is_empty() {
        let (trays, id) = if ams == 255 {
            (external, 254 + tray)
        } else {
            (list(&unit(status, ams)["tray"]), tray)
        };
        let current = trays.iter().find(|t| t["id"] == id).unwrap_or(&Value::Null);
        let existing = text(&current["tray_info_idx"]);
        if !existing.is_empty()
            && !GENERIC.iter().any(|(_, v)| *v == existing)
            && text(&current["tray_type"]).eq_ignore_ascii_case(material)
        {
            preset = existing;
        } else {
            let key = material.trim().to_ascii_uppercase();
            let generic = |k: &str| {
                GENERIC
                    .iter()
                    .find(|(name, _)| *name == k)
                    .map(|(_, id)| *id)
            };
            preset = generic(&key)
                .or_else(|| generic(key.split(['-', ' ']).next()?))
                .unwrap_or_default();
        }
    }
    let profile_id = text(&p["kprofile_filament_id"]);
    let profile_setting = text(&p["kprofile_setting_id"]);
    if !profile_id.is_empty() && profile_id != preset && !profile_id.starts_with("PFUS") {
        preset = profile_id;
        if !profile_setting.is_empty() {
            setting_id = profile_setting;
        }
    }
    if !rfid {
        let min = range(&p["nozzle_temp_min"], 0, 500)?;
        let max = range(&p["nozzle_temp_max"], min, 500)?;
        let color = input(p, "tray_color")?;
        if !matches!(color.len(), 6 | 8) || !color.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        setting["tray_info_idx"] = json!(preset);
        setting["tray_type"] = json!(input(p, "tray_type")?);
        setting["tray_sub_brands"] = json!(input(p, "tray_sub_brands")?);
        setting["tray_color"] = json!(color);
        setting["nozzle_temp_min"] = json!(min);
        setting["nozzle_temp_max"] = json!(max);
        if !setting_id.is_empty() {
            setting["setting_id"] = json!(setting_id);
        }
        messages.push(command(setting));
    }
    let profile = if profile_id.is_empty() {
        preset
    } else {
        profile_id
    };
    let index = option(&p["cali_idx"], -1, -1, 65535)?;
    let diameter = diameter(p)?;
    let (cali_ams, cali_tray) = match ams {
        255 => {
            let id = if external.len() > 1 { 254 + tray } else { 254 };
            (id, id)
        }
        0..=3 => (ams, ams * 4 + tray),
        _ => (ams, tray),
    };
    messages.push(command(json!({"command":"extrusion_cali_sel","cali_idx":index,"filament_id":profile,"nozzle_diameter":diameter,
        "ams_id":cali_ams,"tray_id":cali_tray,"slot_id":slot,"sequence_id":"0"})));
    if let Some(k) = number(&p["k_value"]).filter(|k| *k > 0.0 && index < 0) {
        let global = match ams {
            0..=3 => ams * 4 + tray,
            128..=135 => (ams - 128) * 4 + tray,
            _ => tray,
        };
        messages.push(command(json!({"command":"extrusion_cali_set","nozzle_diameter":diameter,"filaments":[{"ams_id":0,"cali_idx":index,"extruder_id":0,
            "filament_id":profile,"k_value":format!("{k:.6}"),"n_coef":"1.400000","name":brand,"nozzle_diameter":diameter,
            "nozzle_id":format!("HS00-{diameter}"),"setting_id":profile_setting,"tray_id":global}]})));
    }
    messages.push(refresh);
    Ok((
        messages,
        success(format!("Configured AMS {ams} tray {tray} with {brand}")),
    ))
}

pub(super) fn diameter(p: &Value) -> ApiResult<&str> {
    let value = p["nozzle_diameter"].as_str().unwrap_or("0.4");
    if value.len() > 12 || !value.parse::<f64>().is_ok_and(|v| v > 0.0 && v.is_finite()) {
        return Err(invalid());
    }
    Ok(value)
}

fn kprofiles(op: &str, p: &Value, s: &Value) -> ApiResult<Plan> {
    let batch = op == "kprofiles/batch";
    let rows = if batch {
        list(&p["profiles"])
    } else {
        std::slice::from_ref(p)
    };
    let diameter = diameter(rows.first().ok_or_else(invalid)?)?;
    let dual = list(&s["nozzles"]).len() > 1;
    let mut messages = vec![];
    let mut entries = vec![];
    let mut edited = false;
    for row in rows {
        let index = option(&row["slot_id"], 0, 0, 65535)?;
        let extruder = option(&row["extruder_id"], 0, 0, 1)?;
        let filament = input(row, "filament_id")?;
        let nozzle = input(row, "nozzle_id")?;
        if !batch && (op == "kprofiles/delete" || index > 0 && !dual) {
            if row["slot_id"].is_null() {
                return Err(invalid());
            }
            let mut del = json!({"command":"extrusion_cali_del","extruder_id":extruder,"nozzle_id":nozzle,"filament_id":filament,"cali_idx":index,"nozzle_diameter":diameter});
            if !dual {
                del["setting_id"] = json!(text(&row["setting_id"]));
            }
            messages.push(command(del));
            if op == "kprofiles/delete" {
                return Ok((messages, success("K-profile deleted successfully")));
            }
        }
        let k = input(row, "k_value")?;
        if !number(&row["k_value"]).is_some_and(|v| v >= 0.0) {
            return Err(invalid());
        }
        let mut setting = if batch {
            text(&row["setting_id"]).to_string()
        } else {
            String::new()
        };
        if setting.is_empty() && (!batch || index == 0) {
            setting = format!(
                "PF{}",
                rand::random_range(10_000_000_000_000_000_u64..100_000_000_000_000_000)
            );
        }
        let cali = if index > 0 && (batch || dual) {
            index
        } else {
            -1
        };
        edited = index > 0;
        entries.push(json!({"ams_id":0,"cali_idx":cali,"extruder_id":extruder,"filament_id":filament,"nozzle_diameter":diameter,
            "k_value":k,"n_coef":"0.000000","name":input(row,"name")?,"nozzle_id":nozzle,"setting_id":setting,"tray_id":-1}));
    }
    messages.push(command(
        json!({"command":"extrusion_cali_set","filaments":entries,"nozzle_diameter":diameter}),
    ));
    let msg = if batch {
        format!("Added {} K-profiles", rows.len())
    } else if edited {
        "K-profile updated successfully".into()
    } else {
        "K-profile added successfully".into()
    };
    Ok((messages, success(msg)))
}

pub(super) fn profiles(data: &Value, diameter: &str) -> Value {
    let profiles=list(&data["filaments"]).iter().filter(|v|v.is_object()).enumerate().map(|(i,f)|{
        json!({"slot_id":int(&f["cali_idx"]).unwrap_or(i as i64),"extruder_id":int(&f["extruder_id"]).unwrap_or(0),
            "nozzle_id":text(&f["nozzle_id"]),"nozzle_diameter":f["nozzle_diameter"].as_str().unwrap_or(diameter),
            "filament_id":text(&f["filament_id"]),"name":text(&f["name"]),"k_value":text(&f["k_value"]),
            "n_coef":f["n_coef"].as_str().unwrap_or("0.000000"),"ams_id":int(&f["ams_id"]).unwrap_or(0),
            "tray_id":int(&f["tray_id"]).unwrap_or(-1),"setting_id":f["setting_id"].as_str()})
    }).collect::<Vec<_>>();
    json!({"nozzle_diameter":diameter,"profiles":profiles})
}
