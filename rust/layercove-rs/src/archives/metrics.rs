use super::*;
use std::fmt::Write;
use subtle::ConstantTimeEq;

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('"', "\\\"")
}
fn state(s: &str) -> u8 {
    match s {
        "IDLE" => 1,
        "RUNNING" => 2,
        "PAUSE" => 3,
        "FINISH" => 4,
        "FAILED" => 5,
        "PREPARE" => 6,
        "SLICING" => 7,
        _ => 0,
    }
}
fn chamber(model: &str) -> bool {
    matches!(
        model.trim().to_ascii_uppercase().as_str(),
        "X1" | "X1C"
            | "X1E"
            | "X2D"
            | "P2S"
            | "H2C"
            | "H2D"
            | "H2DPRO"
            | "H2S"
            | "BL-P001"
            | "C13"
            | "N6"
            | "O1D"
            | "O1C"
            | "O1C2"
            | "O1S"
            | "O1E"
            | "O2D"
            | "N7"
    )
}
fn help(out: &mut String, k: &str, description: &str, kind: &str) {
    let _ = writeln!(
        out,
        "# HELP bambuddy_{k} {description}\n# TYPE bambuddy_{k} {kind}"
    );
}
const GAUGES: &[(&str, &str)] = &[
    (
        "printer_connected",
        "Printer connection status (1=connected, 0=disconnected)",
    ),
    (
        "printer_state",
        "Printer state (0=unknown, 1=idle, 2=running, 3=pause, 4=finish, 5=failed, 6=prepare, 7=slicing)",
    ),
    ("print_progress", "Current print progress (0-100)"),
    (
        "print_remaining_seconds",
        "Estimated remaining print time in seconds",
    ),
    ("print_layer_current", "Current layer number"),
    ("print_layer_total", "Total layers in current print"),
    ("bed_temp_celsius", "Current bed temperature"),
    ("bed_target_celsius", "Target bed temperature"),
    ("nozzle_temp_celsius", "Current nozzle temperature"),
    ("nozzle_target_celsius", "Target nozzle temperature"),
    ("chamber_temp_celsius", "Current chamber temperature"),
    ("fan_speed_percent", "Fan speed percentage"),
    ("wifi_signal_dbm", "WiFi signal strength in dBm"),
];
struct Printer {
    pid: i64,
    labels: String,
    model: String,
    status: Value,
}
impl Printer {
    fn emit(&self, out: &mut String, key: &str) {
        let s = &self.status;
        let t = &s["temperatures"];
        let labels = &self.labels;
        let mut sample = |extra: &str, v: f64| {
            let _ = writeln!(out, "bambuddy_{key}{{{labels}{extra}}} {v}");
        };
        match key {
            "printer_connected" => sample(
                &format!(",model=\"{}\"", escape(&self.model)),
                f64::from(s["connected"] == true),
            ),
            "printer_state" => sample("", f64::from(state(string(s, "state")))),
            "print_progress" => sample("", number(s, "progress")),
            "print_remaining_seconds" => sample("", number(s, "remaining_time") * 60.),
            "print_layer_current" => sample("", number(s, "layer_num")),
            "print_layer_total" => sample("", number(s, "total_layers")),
            "bed_temp_celsius" => sample("", number(t, "bed")),
            "bed_target_celsius" => sample("", number(t, "bed_target")),
            "nozzle_temp_celsius" | "nozzle_target_celsius" => {
                let (a, b) = if key == "nozzle_temp_celsius" {
                    ("nozzle", "nozzle_2")
                } else {
                    ("nozzle_target", "nozzle_2_target")
                };
                sample(",nozzle=\"0\"", number(t, a));
                if let Some(v) = t[b].as_f64() {
                    sample(",nozzle=\"1\"", v);
                }
            }
            "chamber_temp_celsius" if chamber(&self.model) => sample("", number(t, "chamber")),
            "fan_speed_percent" => {
                for (fan, field) in [
                    ("part", "cooling_fan_speed"),
                    ("aux", "big_fan1_speed"),
                    ("chamber", "big_fan2_speed"),
                ] {
                    if let Some(v) = s[field]
                        .as_f64()
                        .or_else(|| t[format!("{fan}_fan")].as_f64())
                    {
                        sample(&format!(",fan=\"{fan}\""), v);
                    }
                }
            }
            "wifi_signal_dbm" => {
                if let Some(v) = s["wifi_signal"].as_f64() {
                    sample("", v)
                }
            }
            _ => (),
        }
    }
}
pub(super) async fn show(
    Extension(app): Extension<App>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if !app
        .db
        .setting("prometheus_enabled")
        .await?
        .is_some_and(|s| s.eq_ignore_ascii_case("true"))
    {
        return Err(ApiError::not_found("Prometheus metrics not enabled"));
    }
    if let Some(token) = app
        .db
        .setting("prometheus_token")
        .await?
        .filter(|s| !s.is_empty())
    {
        let value = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| ApiError::unauthorized("Authorization required"))?;
        let supplied = value
            .strip_prefix("Bearer ")
            .ok_or_else(|| ApiError::unauthorized("Bearer token required"))?;
        let token = app.decrypt(&token)?;
        if !bool::from(token.as_bytes().ct_eq(supplied.as_bytes())) {
            return Err(ApiError::unauthorized("Invalid token"));
        }
    }
    let mut out = String::new();
    help(
        &mut out,
        "build_info",
        "Build and version information",
        "gauge",
    );
    let _ = writeln!(
        out,
        "bambuddy_build_info{{version=\"{}\",python_version=\"\",platform=\"{}\",architecture=\"{}\"}} 1",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let mut printers = vec![];
    for p in app.db.find("printers", json!({"is_active":true})).await? {
        let pid = id(&p)?;
        let mut labels = format!(
            "printer_id=\"{pid}\",printer_name=\"{}\"",
            escape(string(&p, "name"))
        );
        if let Some(serial) = p["serial_number"].as_str() {
            let _ = write!(labels, ",serial=\"{}\"", escape(serial));
        }
        printers.push(Printer {
            pid,
            labels,
            model: p["model"].as_str().unwrap_or("unknown").to_owned(),
            status: app.status(pid).await?,
        });
    }
    for &(k, description) in GAUGES {
        help(&mut out, k, description, "gauge");
        for p in &printers {
            p.emit(&mut out, k);
        }
    }
    let mut counts = BTreeMap::new();
    let mut per_printer = HashMap::new();
    let mut grams = 0.;
    let mut seconds = 0i128;
    for run in app.db.list(RUNS).await? {
        *counts
            .entry(escape(run["status"].as_str().unwrap_or("unknown")))
            .or_insert(0usize) += 1;
        if let Some(i) = run["printer_id"].as_i64() {
            *per_printer.entry(i).or_insert(0usize) += 1;
        }
        grams += number(&run, "filament_used_grams");
        seconds += i128::from(run["duration_seconds"].as_i64().unwrap_or_default());
    }
    help(
        &mut out,
        "prints_total",
        "Total number of prints by result",
        "counter",
    );
    for (status, n) in counts {
        let _ = writeln!(out, "bambuddy_prints_total{{result=\"{status}\"}} {n}");
    }
    help(
        &mut out,
        "printer_prints_total",
        "Total prints per printer",
        "counter",
    );
    for p in &printers {
        if let Some(n) = per_printer.get(&p.pid) {
            let _ = writeln!(out, "bambuddy_printer_prints_total{{{}}} {n}", p.labels);
        }
    }
    help(
        &mut out,
        "filament_used_grams",
        "Total filament used in grams",
        "counter",
    );
    let _ = writeln!(out, "bambuddy_filament_used_grams {grams:.1}");
    help(
        &mut out,
        "print_time_seconds",
        "Total print time in seconds",
        "counter",
    );
    let _ = writeln!(out, "bambuddy_print_time_seconds {seconds}");
    for (status, description) in [
        ("pending", "Number of pending queue items"),
        ("printing", "Number of currently printing queue items"),
    ] {
        help(&mut out, &format!("queue_{status}"), description, "gauge");
        let n = app
            .db
            .count("print_queue", json!({"status":status}))
            .await?;
        let _ = writeln!(out, "bambuddy_queue_{status} {n}");
    }
    help(
        &mut out,
        "printers_connected",
        "Number of connected printers",
        "gauge",
    );
    let _ = writeln!(
        out,
        "bambuddy_printers_connected {}",
        printers
            .iter()
            .filter(|p| p.status["connected"] == true)
            .count()
    );
    help(
        &mut out,
        "printers_total",
        "Total number of configured printers",
        "gauge",
    );
    let _ = writeln!(out, "bambuddy_printers_total {}", printers.len());
    Ok((
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        out,
    )
        .into_response())
}
