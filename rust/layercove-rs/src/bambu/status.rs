//! Apply incremental reports to an allowlisted snapshot. Never persist the
//! original broker payload. File paths and credentials are not status fields.
use super::*;
use std::sync::LazyLock;

pub(super) fn bed_slinger(model: &str) -> bool {
    matches!(
        model,
        "A1" | "A1 MINI" | "A1-MINI" | "A1MINI" | "N1" | "N2S"
    )
}
pub(super) fn heater(model: &str) -> bool {
    matches!(
        model,
        "H2C"
            | "H2D"
            | "H2DPRO"
            | "H2D PRO"
            | "H2S"
            | "X2D"
            | "O1C"
            | "O1C2"
            | "O1D"
            | "O1E"
            | "O2D"
            | "O1S"
            | "N6"
    )
}
pub(super) fn drying(model: &str, fw: &str) -> bool {
    match model {
        "" | "O1S" => false,
        "H2D" => fw >= "01.02.30.00",
        "H2S" | "H2C" | "O1C" | "O1C2" | "P2S" | "N7" => fw >= "01.02.00.00",
        "X1" | "X1C" => fw >= "01.09.00.00",
        "P1P" | "P1S" => fw >= "01.08.00.00",
        _ => !bed_slinger(model),
    }
}
fn simultaneous(model: &str, fw: &str) -> bool {
    match model {
        "H2D" => fw >= "01.03.00.00",
        "H2D PRO" | "H2DPRO" | "O1E" | "O2D" | "H2C" | "O1C" | "O1C2" | "H2S" | "P2S" | "N7" => {
            fw >= "01.02.00.00"
        }
        "X2D" | "N6" | "A2L" | "N9" => fw >= "01.01.00.00",
        "X1C" | "BL-P001" => fw >= "01.11.02.00",
        _ => false,
    }
}

pub(super) fn hex(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| u64::from_str_radix(v.as_str()?.trim_start_matches("0x"), 16).ok())
}
fn active(state: &str) -> bool {
    matches!(state, "RUNNING" | "PAUSE")
}
fn is_job(state: &str) -> bool {
    active(state) || matches!(state, "PREPARE" | "SLICING")
}
fn identity(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
        .filter(|id| !id.is_empty() && id != "0")
}

async fn store(app: &App, id: i64, s: &Value, changed: bool) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    tx.store_status(id, s, changed).await?;
    tx.commit().await
}

pub(super) async fn offline(app: &App, id: i64) -> ApiResult<()> {
    let Some(row) = app
        .db
        .one("printer_snapshots", json!({"printer_id":id}))
        .await?
    else {
        return Ok(());
    };
    let prior = &row["status"];
    if prior["connected"] != true {
        return Ok(());
    }
    let mut snapshot = crate::fields(prior, &["id", "name", "provider", "awaiting_plate_clear"]);
    snapshot["connected"] = json!(false);
    snapshot["state"] = json!("offline");
    if is_job(text(&prior["state"])) {
        for k in [
            "provider_job_id",
            "provider_correlation_id",
            "filename",
            "subtask_name",
            "subtask_id",
            "gcode_file",
        ] {
            snapshot[k] = prior[k].clone();
        }
    }
    store(app, id, &snapshot, true).await
}

pub(super) struct State {
    snapshot: Value,
    persisted: Value,
    versions: HashMap<i64, Value>,
    print_error: Option<u32>,
    queued: bool,
    bootstrap: bool,
}

impl State {
    pub async fn new(app: &App, d: &Device) -> ApiResult<Self> {
        let mut s = json!({"id":d.id,"provider":"bambu","connected":false,"state":null,"progress":0,"remaining_time":0,"layer_num":0,"total_layers":0,
            "temperatures":{},"hms_errors":[],"ams":[],"ams_exists":false,"vt_tray":[],"sdcard":false,"store_to_sdcard":false,
            "timelapse":false,"ipcam":false,"wired_network":false,"door_open":false,"nozzles":[],"nozzle_rack":[],"print_options":{},
            "stg_cur":-1,"stg":[],"airduct_mode":0,"speed_level":2,"chamber_light":false,"active_extruder":0,"ams_mapping":[],"ams_extruder_map":{},
            "tray_now":255,"ams_status_main":0,"ams_status_sub":0,"mc_print_sub_stage":0,"last_ams_update":0.0,"printable_objects_count":0,
            "supports_chamber_heater":heater(&d.model)});
        s["nozzles"] = json!(vec![
            json!({"nozzle_type":"","nozzle_diameter":""});
            if d.dual { 2 } else { 1 }
        ]);
        let previous = app
            .db
            .one("printer_snapshots", json!({"printer_id":d.id}))
            .await?
            .unwrap_or_default();
        let prior = &previous["status"];
        // Only carry identity, never stale telemetry or a synthetic start.
        if prior["provider_correlation_id"].is_string() {
            for field in [
                "subtask_id",
                "provider_job_id",
                "provider_correlation_id",
                "filename",
                "subtask_name",
                "gcode_file",
            ] {
                s[field] = prior[field].clone();
            }
        }
        Ok(Self {
            snapshot: s,
            persisted: Value::Null,
            versions: HashMap::new(),
            print_error: None,
            queued: false,
            bootstrap: true,
        })
    }

    pub fn connected(&self) -> bool {
        self.snapshot["connected"] == true
    }
    pub fn changed(&self) -> bool {
        self.snapshot != self.persisted
    }

    pub fn apply(&mut self, report: &Value, device: &Device) -> bool {
        let d = &report["print"];
        let s = &mut self.snapshot;
        if d["command"] == "extrusion_cali_get" && d["filaments"].is_array() {
            let diameter = d["nozzle_diameter"].as_str().unwrap_or("0.4");
            s["kprofiles"] = commands::profiles(d, diameter)["profiles"].take();
            return false;
        }
        for module in list(&report["info"]["module"]) {
            let name = text(&module["name"]);
            if name == "ota" && module["sw_ver"].is_string() {
                s["firmware_version"] = module["sw_ver"].clone();
            } else if let Some((kind, id)) = name.split_once('/')
                && matches!(kind, "ams" | "n3f" | "n3s")
                && let Ok(id @ (0..=3 | 128..=135)) = id.parse::<i64>()
            {
                self.versions.insert(id,json!({"module_type":kind,"serial_number":text(&module["sn"]),"sw_ver":text(&module["sw_ver"])}));
            }
        }
        s["supports_drying"] = json!(drying(&device.model, text(&s["firmware_version"])));
        s["supports_drying_while_printing"] =
            json!(simultaneous(&device.model, text(&s["firmware_version"])));
        if let Some(state) = d["gcode_state"].as_str() {
            s["state"] = json!(state);
            s["connected"] = json!(true);
        }
        let job = identity(&d["subtask_id"]).or_else(|| identity(&d["task_id"]));
        if let Some(id) = job {
            if s["provider_job_id"] != id {
                for key in [
                    "provider_correlation_id",
                    "current_archive_id",
                    "current_plate_id",
                    "gcode_file",
                    "subtask_name",
                    "current_print",
                    "filename",
                    "progress",
                    "layer_num",
                    "total_layers",
                    "remaining_time",
                ] {
                    s[key] = Value::Null;
                }
            }
            s["provider_job_id"] = json!(id);
            s["subtask_id"] = json!(id);
        }
        for field in ["gcode_file", "subtask_name"] {
            if let Some(value) = d[field].as_str().filter(|v| !v.is_empty()) {
                s[field] = json!(value);
            }
        }
        if s["state"] == "IDLE" {
            for key in [
                "provider_job_id",
                "provider_correlation_id",
                "subtask_id",
                "gcode_file",
                "subtask_name",
                "filename",
                "current_print",
                "current_archive_id",
            ] {
                s[key] = Value::Null;
            }
        }
        s["current_print"] = if s["subtask_name"].is_string() {
            s["subtask_name"].clone()
        } else {
            s["gcode_file"].clone()
        };
        s["filename"] = s["current_print"].clone();
        let running = active(text(&s["state"]));
        if running {
            s["current_plate_id"] = json!(
                text(&s["gcode_file"])
                    .rsplit('/')
                    .next()
                    .and_then(|v| v.strip_prefix("plate_"))
                    .and_then(|v| v.strip_suffix(".gcode"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|n| *n > 0)
            );
            if s["gcode_file"].is_string() {
                s["cover_url"] = json!(format!("/api/v1/printers/{}/cover", device.id));
            }
        } else {
            for k in ["current_plate_id", "cover_url", "current_archive_id"] {
                s[k] = Value::Null;
            }
        }
        if let Some(progress) = number(&d["mc_percent"]).filter(|p| (0.0..=100.0).contains(p)) {
            s["progress"] = json!(progress);
        }
        for (src, dst) in [
            ("mc_remaining_time", "remaining_time"),
            ("layer_num", "layer_num"),
            ("total_layer_num", "total_layers"),
            ("mc_print_sub_stage", "mc_print_sub_stage"),
            ("spd_lvl", "speed_level"),
            ("stg_cur", "stg_cur"),
        ] {
            if let Some(value) = int(&d[src]) {
                s[dst] = json!(value);
            }
        }
        for field in ["stg", "ams_mapping"] {
            if d[field].is_array() {
                s[field] = json!(list(&d[field]).iter().filter_map(int).collect::<Vec<_>>());
            }
        }
        let stage = int(&s["stg_cur"]).unwrap_or(-1);
        let idle_bug = bed_slinger(&device.model)
            || matches!(device.model.as_str(), "P1S" | "P1P" | "C11" | "C12");
        s["stg_cur_name"] = if (0..255).contains(&stage) && !(idle_bug && !running && stage == 0) {
            json!(stages::name(stage))
        } else {
            Value::Null
        };
        sensors(s, d, report, &device.model);
        ams::apply(s, d, report, &self.versions, &device.model);
        errors(s, d, &device.serial, &mut self.print_error);
        d["command"] == "push_status"
            || d["gcode_state"].is_string()
            || [
                "nozzle_temper",
                "bed_temper",
                "mc_percent",
                "ams",
                "layer_num",
            ]
            .iter()
            .any(|k| d.get(*k).is_some())
    }

    pub async fn save(&mut self, app: &App, d: &Device) -> ApiResult<()> {
        let printer = app.db.get("printers", d.id).await?;
        if printer["is_active"] != true
            || printer["provider"] != "bambu"
            || printer["ip_address"] != d.host
            || printer["serial_number"] != d.serial
        {
            return Err(ApiError::conflict("Printer configuration changed"));
        }
        let s = &mut self.snapshot;
        s["name"] = printer["name"].clone();
        s["awaiting_plate_clear"] = printer["awaiting_plate_clear"].clone();
        if list(&s["nozzles"]).len() > 1 && printer["nozzle_count"] != 2 {
            app.db
                .update("printers", d.id, json!({"nozzle_count":2}))
                .await?;
        }
        let state = text(&s["state"]).to_owned();
        let previous = text(&self.persisted["state"]);
        let changed_job = s["provider_job_id"] != self.persisted["provider_job_id"]
            || (!s["provider_job_id"].is_string() && s["filename"] != self.persisted["filename"]);
        let mut event = None;
        let terminal = match state.as_str() {
            "FINISH" => Some("completed"),
            "FAILED" => Some("failed"),
            "STOPPED" => Some("cancelled"),
            _ => None,
        };
        if is_job(&state) || terminal.is_some() {
            if changed_job
                || self.bootstrap
                || !is_job(previous) && is_job(&state)
                || !active(previous) && active(&state)
            {
                let jobs = app
                    .db
                    .find(
                        "print_queue",
                        json!({"printer_id":d.id,"status":"printing"}),
                    )
                    .await?;
                let id = s["provider_job_id"].as_str();
                let queued = jobs.iter().find(|job| {
                    let expected = text(&job["provider_correlation_id"]);
                    id.is_some()
                        && (id == job["provider_job_id"].as_str()
                            || id == dispatch::job_id(expected).as_deref())
                });
                self.queued = queued.is_some();
                if let Some(job) = queued {
                    s["provider_correlation_id"] = job["provider_correlation_id"].clone();
                    if active(&state) {
                        s["current_archive_id"] = job["archive_id"].clone();
                    }
                } else if s["provider_correlation_id"].is_null() {
                    s["provider_correlation_id"] = json!(
                        id.map(|id| format!("bambu:{id}"))
                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
                    );
                }
                if active(&state)
                    && let Some(id) = s["subtask_id"].as_str()
                    && s["current_archive_id"].is_null()
                {
                    let archives = app
                        .db
                        .find("print_archives", json!({"printer_id":d.id,"subtask_id":id}))
                        .await?;
                    if let Some(a) = archives.iter().max_by_key(|a| int(&a["id"])) {
                        s["current_archive_id"] = a["id"].clone();
                    }
                }
            }
            if !self.queued && !self.bootstrap {
                if active(&state) && (!active(previous) || changed_job) && s["filename"].is_string()
                {
                    event = Some(("print_start", "printing"));
                } else if let Some(result) = terminal
                    && is_job(previous)
                    && !changed_job
                {
                    event = Some(("print_complete", result));
                }
            }
        }
        store(app, d.id, s, *s != self.persisted).await?;
        if let Some((kind, result)) = event {
            app.publish(json!({"type":kind,"printer_id":d.id,"data":{"status":result,"filename":s["filename"],"subtask_name":s["subtask_name"],
                "subtask_id":s["subtask_id"],"provider_job_id":s["provider_job_id"],"correlation_id":s["provider_correlation_id"],"progress":s["progress"]}})).await?;
        }
        self.persisted.clone_from(s);
        self.bootstrap = false;
        Ok(())
    }
}

fn sensors(s: &mut Value, d: &Value, report: &Value, model: &str) {
    let device = &d["device"];
    let extruders = list(&device["extruder"]["info"]);
    let dual = extruders.len() > 1
        || extruders.iter().any(|e| int(&e["id"]) == Some(1))
        || d["right_nozzle_diameter"].is_string()
        || list(&s["nozzles"]).len() > 1;
    if dual
        && list(&s["nozzles"]).len() < 2
        && let Some(nozzles) = s["nozzles"].as_array_mut()
    {
        nozzles.push(json!({"nozzle_type":"","nozzle_diameter":""}));
    }
    for (i, prefix, suffix) in [
        (0, "", ""),
        (0, "left_", ""),
        (1, "right_", ""),
        (1, "", "_2"),
    ] {
        if i >= list(&s["nozzles"]).len() {
            continue;
        }
        for field in ["nozzle_type", "nozzle_diameter"] {
            let value = &d[format!("{prefix}{field}{suffix}")];
            if value.is_string() || value.is_number() {
                s["nozzles"][i][field] = if value.is_number() {
                    json!(value.to_string())
                } else {
                    value.clone()
                };
            }
        }
    }
    if let Some(nozzles) = device["nozzle"]["info"].as_array() {
        let mut rack = vec![];
        for n in nozzles {
            let Some(id) = int(&n["id"]).filter(|n| (0..=21).contains(n)) else {
                continue;
            };
            let alias =
                |a: &str, b: &str| n[a].as_str().or_else(|| n[b].as_str()).unwrap_or_default();
            if let Some(index) = usize::try_from(id)
                .ok()
                .filter(|i| *i < list(&s["nozzles"]).len())
            {
                for (src, dst) in [("type", "nozzle_type"), ("diameter", "nozzle_diameter")] {
                    if n[src].is_string() {
                        s["nozzles"][index][dst] = n[src].clone();
                    }
                }
            }
            rack.push(json!({"id":id,"nozzle_type":text(&n["type"]),"nozzle_diameter":text(&n["diameter"]),
                "wear":int(&n["wear"]),"stat":int(&n["stat"]),"max_temp":int(&n["max_temp"]).or_else(||int(&n["tm"])).unwrap_or_default(),
                "serial_number":alias("serial_number","sn"),"filament_color":alias("filament_colour","color_m"),
                "filament_id":alias("filament_id","fila_id"),"filament_type":alias("tray_type","filament_type")}));
        }
        rack.sort_by_key(|n| int(&n["id"]));
        s["nozzle_rack"] = Value::Array(rack);
    }
    let t = &mut s["temperatures"];
    for (src, dst) in [
        ("bed_temper", "bed"),
        ("bed_target_temper", "bed_target"),
        ("nozzle_temper", if dual { "nozzle_2" } else { "nozzle" }),
        (
            "nozzle_target_temper",
            if dual {
                "nozzle_2_target"
            } else {
                "nozzle_target"
            },
        ),
        ("nozzle_temper_2", "nozzle_2"),
        ("nozzle_target_temper_2", "nozzle_2_target"),
        ("left_nozzle_temper", "nozzle"),
        ("left_nozzle_target_temper", "nozzle_target"),
        ("right_nozzle_temper", "nozzle_2"),
        ("right_nozzle_target_temper", "nozzle_2_target"),
    ] {
        if let Some(value) = number(&d[src]) {
            t[dst] = json!(value);
        }
    }
    fn packed(t: &mut Value, key: &str, v: &Value) {
        if let Some(temp) = int(v).filter(|n| (-50..=i64::from(u32::MAX)).contains(n)) {
            t[key] = json!(if temp > 500 { temp & 0xffff } else { temp });
            t[format!("{key}_target")] = json!(if temp > 500 { temp >> 16 } else { 0 });
        }
    }
    if dual {
        for (i, ext) in extruders.iter().enumerate() {
            let key = match int(&ext["id"]) {
                Some(0) => "nozzle_2",
                Some(1) => "nozzle",
                None if ext["id"].is_null() && i < 2 => ["nozzle_2", "nozzle"][i],
                _ => continue,
            };
            packed(t, key, &ext["temp"]);
        }
    }
    packed(t, "bed", &device["bed"]["info"]["temp"]);
    if heater(model)
        || matches!(
            model,
            "X1" | "X1C" | "X1E" | "P2S" | "N7" | "BL-P001" | "C13"
        )
    {
        let ctc = &device["ctc"]["info"];
        if let Some(temp) = number(&d["chamber_temper"]).filter(|v| *v <= 500.0) {
            t["chamber"] = json!(temp);
        } else if d["chamber_temper"].is_number() {
            packed(t, "chamber", &d["chamber_temper"]);
        } else if !ctc["temp"].is_null() {
            packed(t, "chamber", &ctc["temp"]);
        } else {
            packed(t, "chamber", &d["info"]["temp"]);
        }
        if let Some(value) = number(&ctc["target"]).or_else(|| number(&d["mc_target_cham"])) {
            t["chamber_target"] = json!(value);
        }
    }
    for key in ["nozzle", "nozzle_2", "bed", "chamber"] {
        if let (Some(current), Some(target)) =
            (number(&t[key]), number(&t[format!("{key}_target")]))
        {
            t[format!("{key}_heating")] = json!(target > 0.0 && current < target);
        }
    }
    for field in [
        "cooling_fan_speed",
        "big_fan1_speed",
        "big_fan2_speed",
        "heatbreak_fan_speed",
    ] {
        if let Some(speed) = int(&d[field]).filter(|v| (0..=255).contains(v)) {
            let max = if speed <= 15 { 15 } else { 255 };
            s[field] = json!((speed * 100 + max / 2) / max);
        }
    }
    if let Some(mode) = int(&device["airduct"]["modeCur"]) {
        s["airduct_mode"] = json!(mode);
    }
    if let Some(state) = int(&device["extruder"]["state"]) {
        s["active_extruder"] = json!((state >> 8) & 1);
    }
    if let Some(cfg) = d["cfg"].as_str().and_then(|_| hex(&d["cfg"])) {
        s["ams_filament_backup"] = json!(cfg & (1 << 18) != 0);
    }
    if let Some(fun) = hex(&d["fun"]).or_else(|| hex(&report["fun"])) {
        s["developer_mode"] = json!(fun & 0x20000000 == 0);
    }
    let home = int(&d["home_flag"]);
    if let Some(flag) = home {
        s["store_to_sdcard"] = json!(flag & (1 << 11) != 0);
    }
    let stat = if matches!(model, "X1" | "X1C" | "X1E") {
        home.and_then(|n| u64::try_from(n).ok())
    } else {
        hex(&d["stat"])
    };
    if let Some(stat) = stat {
        s["door_open"] = json!(stat & 0x00800000 != 0);
    }
    if let Some(card) = d.get("sdcard") {
        let word = text(card).to_ascii_uppercase();
        s["sdcard"] = json!(
            card == true
                || card == 1
                || word.contains("HAS_SDCARD")
                || matches!(word.as_str(), "TRUE" | "NORMAL" | "1")
        );
    }
    let wifi = d.get("wifi_signal").unwrap_or(&report["wifi_signal"]);
    if let Some(signal) =
        int(wifi).or_else(|| text(wifi).trim_end_matches("dBm").trim().parse().ok())
    {
        s["wifi_signal"] = json!(signal);
        s["wired_network"] = json!(
            signal == -90
                && (heater(model)
                    || matches!(model, "X1C" | "X1E" | "P2S" | "N7" | "BL-P001" | "C13"))
        );
    }
    for light in list(&d["lights_report"]) {
        if light["node"] == "chamber_light" {
            s["chamber_light"] = json!(light["mode"] == "on");
        }
    }
    let xcam = d.get("xcam").unwrap_or(&report["xcam"]);
    for (key, src) in [("ipcam", "ipcam_record"), ("timelapse", "timelapse")] {
        if let Some(v) = d["ipcam"]
            .get(src)
            .or_else(|| xcam.get(src))
            .or_else(|| d.get(key))
            .filter(|n| !n.is_object())
        {
            s[key] = json!(v == true || v == "enable");
        }
    }
    let opts = &mut s["print_options"];
    if let Some(mask) = int(&xcam["cfg"]) {
        for (offset, detector, sensitivity) in [
            (5, "spaghetti_detector", "halt_print_sensitivity"),
            (8, "pileup_detector", "pileup_sensitivity"),
            (
                11,
                "nozzle_clumping_detector",
                "nozzle_clumping_sensitivity",
            ),
            (14, "airprint_detector", "airprint_sensitivity"),
        ] {
            opts[detector] = json!(mask & (4_i64 << offset) != 0);
            opts[sensitivity] = json!(match (mask >> offset) & 3_i64 {
                0 => "low",
                2 => "high",
                _ => "medium",
            });
        }
    }
    for key in [
        "print_halt",
        "first_layer_inspector",
        "printing_monitor",
        "buildplate_marker_detector",
        "allow_skip_parts",
        "auto_recovery_step_loss",
        "filament_tangle_detect",
        "spaghetti_detector",
    ] {
        if xcam[key].is_boolean() {
            opts[key] = xcam[key].clone();
        }
    }
}

fn errors(s: &mut Value, d: &Value, serial: &str, print_error: &mut Option<u32>) {
    static CATALOG: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_str(include_str!("hms_actions.json")).expect("bundled HMS actions")
    });
    if !d["hms"].is_array() && d.get("print_error").is_none() {
        return;
    }
    let catalog = &CATALOG[serial.get(..3).unwrap_or_default()];
    let mut faults = if d["hms"].is_array() {
        vec![]
    } else {
        list(&s["hms_errors"])
            .iter()
            .filter(|e| text(&e["full_code"]).len() == 16)
            .cloned()
            .collect()
    };
    let mut add = |attr: u32, code: u32, print_error: bool| {
        let short = format!("{:04X}{:04X}", attr >> 16, code & 0xffff);
        if matches!(short.as_str(), "0300400C" | "0500400E") {
            return;
        }
        let full = if print_error {
            short.clone()
        } else {
            format!("{attr:08X}{code:08X}")
        };
        if print_error
            && faults.iter().any(|e| {
                let other = text(&e["full_code"]);
                other.get(..4) == short.get(..4) && other.get(12..) == short.get(4..)
            })
        {
            return;
        }
        let severity = match (attr >> 8) & 15 {
            _ if print_error => 3,
            0 => 2,
            n => n,
        };
        let actions = catalog[&full]
            .as_array()
            .or_else(|| catalog[&short].as_array())
            .map(Vec::as_slice)
            .unwrap_or_default();
        faults.push(json!({"code":format!("0x{code:x}"),"attr":attr,"module":attr>>24,"severity":severity,"actions":actions,"job_id":s["subtask_id"],"full_code":full}));
    };
    for h in list(&d["hms"]).iter().take(128) {
        if let (Some(a), Some(c)) = (
            hex(&h["attr"]).and_then(|n| u32::try_from(n).ok()),
            hex(&h["code"]).and_then(|n| u32::try_from(n).ok()),
        ) {
            add(a, c, false);
        }
    }
    if d.get("print_error").is_some() {
        *print_error = int(&d["print_error"])
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| n & 0xffff >= 0x4000);
    }
    if let Some(n) = *print_error {
        add(n, n & 0xffff, true);
    }
    s["hms_errors"] = Value::Array(faults);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_extruder_temperatures_follow_hardware_id() {
        let mut s = json!({"temperatures":{},"nozzles":[{},{}]});
        for info in [
            json!([{"id":1,"temp":210},{"id":0,"temp":190}]),
            json!([{"id":"1","temp":(225<<16)+211}]),
        ] {
            sensors(
                &mut s,
                &json!({"device":{"extruder":{"info":info}}}),
                &Value::Null,
                "H2D",
            );
        }
        let t = &s["temperatures"];
        assert_eq!(t["nozzle"], 211);
        assert_eq!(t["nozzle_target"], 225);
        assert_eq!(t["nozzle_2"], 190);
    }
    #[tokio::test]
    async fn print_error_survives_hms_refresh_and_temporary_duplicate() {
        let server = crate::testing::Server::start().await;
        let d = Device {
            id: 1,
            model: "H2D".into(),
            serial: "TEST01".into(),
            host: String::new(),
            code: String::new(),
            dual: true,
        };
        let mut state = State::new(&server.app, &d).await.unwrap();
        for report in [
            json!({"print_error":0x03004001}),
            json!({"hms":[{"attr":"03000000","code":"4001"}]}),
            json!({"hms":[]}),
        ] {
            state.apply(&json!({"print":report}), &d);
            assert_eq!(list(&state.snapshot["hms_errors"]).len(), 1);
        }
        assert_eq!(state.snapshot["hms_errors"][0]["full_code"], "03004001");
        state.apply(&json!({"print":{"print_error":0}}), &d);
        assert_eq!(state.snapshot["hms_errors"], json!([]));
    }
}
