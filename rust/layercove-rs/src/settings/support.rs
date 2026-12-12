use super::*;
use axum::response::IntoResponse;
use std::{
    io::{Cursor, Write},
    time::Duration,
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Server;
    use axum::{Router, routing::post};

    #[tokio::test]
    async fn relay_quota_and_audit_are_shared_without_leaking_credentials() {
        let s = Server::start().await;
        s.app
            .db
            .set_setting("mqtt_password", "demo-hidden-password")
            .await
            .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let routes=Router::new().route("/",post(|Json(data):Json<Value>|async move{
            assert_eq!(data["description"],"test report");
            assert_eq!(data["reporter_email"],"test@example.invalid");
            assert_eq!(data["support_info"]["settings"]["mqtt_password"],"[REDACTED]");
            assert!(!data.to_string().contains("demo-hidden-password"));
            Json(json!({"success":true,"issue_number":123,"issue_url":"https://example.invalid/issues/123"}))
        }));
        let verify = async {
            let report = || Report {
                description: "test report".into(),
                email: Some("test@example.invalid".into()),
                include_support_info: true,
                screenshot_base64: None,
                debug_logs: Some("demo-hidden-password".into()),
            };
            let response = send_report(&s.app, report(), Some(&base)).await.unwrap();
            assert_eq!(response["issue_number"], 123);
            assert_eq!(
                s.app.db.list("bug_reports").await.unwrap()[0]["status"],
                "submitted"
            );
            for _ in 0..4 {
                let result = send_report(&s.app, report(), Some(&format!("{base}/fail")))
                    .await
                    .unwrap();
                assert_eq!(result["success"], false);
            }
            assert_eq!(
                s.app
                    .db
                    .count("bug_reports", json!({"status":"failed"}))
                    .await
                    .unwrap(),
                4
            );
            let limit = send_report(&s.app, report(), Some(&base)).await.unwrap();
            assert_eq!(
                limit["message"],
                "Rate limit exceeded. Please try again later."
            );
        };
        tokio::select! {_ = verify=>{},_ = axum::serve(listener,routes)=>panic!("mock relay stopped")}
    }
}

fn scrub(value: &mut Value, redactor: &logs::Redactor) {
    match value {
        Value::Array(values) => {
            for v in values {
                scrub(v, redactor)
            }
        }
        Value::Object(object) => object.retain(|key, value| {
            let k = key.to_ascii_lowercase();
            if matches!(
                k.as_str(),
                "subtask_name"
                    | "gcode_file"
                    | "gcode_file_prepare_percent"
                    | "subtask_id"
                    | "task_id"
                    | "project_id"
                    | "gcode_state"
                    | "design_id"
                    | "profile_id"
                    | "model_id"
                    | "current_print"
                    | "filename"
                    | "serial"
                    | "sn"
                    | "mac"
                    | "name"
                    | "user_id"
                    | "tray_uuid"
                    | "tag_uid"
            ) || [
                "access_code",
                "password",
                "secret",
                "api_key",
                "token",
                "ssid",
                "url",
                "authorization",
                "credential",
                "passphrase",
            ]
            .iter()
            .any(|label| k.contains(label))
            {
                return false;
            }
            if key == "ip" {
                *value = json!("[IP]");
            } else {
                scrub(value, redactor);
            }
            true
        }),
        Value::String(s) => *s = redactor.clean(s),
        _ => {}
    }
}

struct Support {
    info: Value,
    snapshots: Vec<(usize, Value)>,
}

fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

async fn collect(app: &App, redactor: &logs::Redactor, snapshots: bool) -> ApiResult<Support> {
    let mut support = Support {
        info: json!({}),
        snapshots: Vec::new(),
    };
    let mut database = system::counts(app).await?;
    let (engine, version, size) = app.db.engine_info().await?;
    let mut printers = Vec::new();
    let mut diagnostics = Vec::new();
    let mut prefs = json!({});
    for row in app.db.list("settings").await? {
        let Some(k) = row["key"].as_str() else {
            continue;
        };
        if !DEFAULTS.contains_key(k)
            && !matches!(
                k,
                "auth_enabled" | "debug_logging_enabled" | "smtp_enabled" | "setup_completed"
            )
        {
            continue;
        }
        let value = row["value"].as_str().unwrap_or_default();
        let sensitive = [
            "password",
            "token",
            "url",
            "path",
            "secret",
            "username",
            "access_code",
            "broker",
            "ldap_bind",
            "ldap_search",
            "ldap_user_filter",
            "group_mapping",
            "snippets",
            "topic_prefix",
            "sidebar_order",
        ];
        prefs[k] = if !value.is_empty()
            && (sensitive.iter().any(|s| k.contains(s))
                || value.starts_with("tskey-")
                || value.starts_with("fernet:"))
        {
            json!("[REDACTED]")
        } else {
            json!(redactor.clean(value))
        };
    }
    let obico = prefs["obico_enabled_printers"]
        .as_str()
        .and_then(|s| serde_json::from_str::<Vec<i64>>(s).ok())
        .unwrap_or_default();
    for (i, p) in app.db.list("printers").await?.into_iter().enumerate() {
        let index = i + 1;
        let pid = id(&p)?;
        let s = app.status(pid).await?;
        let connected = s["connected"] == true;
        let mut summary = json!({"index":index,"model":p["model"].as_str().unwrap_or("Unknown"),"nozzle_count":p["nozzle_count"],
            "is_active":p["is_active"],"state":s["state"].as_str().unwrap_or("unknown")});
        let mut checks = Vec::new();
        let mut check = |id: &str, pass: bool| {
            checks.push(json!({"id":id,"status":if pass{"pass"}else{"fail"}}))
        };
        if p["provider"] == "moonraker" {
            summary["provider"] = json!("moonraker");
            summary["connected"] = json!(connected);
            summary["telemetry_stale"] = s["telemetry_stale"].clone();
            check("moonraker_api", connected);
            check("klipper_state", connected && s["telemetry_stale"] != true);
        } else {
            // Use existing provider snapshots. Generating support material
            // must never start a connection or send a command to a device.
            check("mqtt_connected", connected);
            let mut raw = if s["raw_data"].is_object() {
                s["raw_data"].clone()
            } else {
                fields(
                    &s,
                    &[
                        "ams",
                        "vt_tray",
                        "tray_now",
                        "ams_filament_backup",
                        "nozzles",
                        "print_options",
                        "nozzle_rack",
                    ],
                )
            };
            let units = if raw["ams"].is_object() {
                array(&raw["ams"]["ams"])
            } else {
                array(&raw["ams"])
            };
            let trays = units
                .iter()
                .flat_map(|u| array(&u["tray"]))
                .filter(|t| t["tray_type"].as_str().is_some_and(|v| !v.is_empty()))
                .count();
            summary["mqtt_connected"] = json!(connected);
            summary["reachable"] = json!(connected);
            for k in ["firmware_version", "wifi_signal", "developer_mode"] {
                summary[k] = s[k].clone();
            }
            summary["ams_unit_count"] = json!(units.len());
            summary["ams_tray_count"] = json!(trays);
            summary["has_vt_tray"] = json!(
                raw["vt_tray"].as_object().is_some_and(|o| !o.is_empty())
                    || !array(&raw["vt_tray"]).is_empty()
            );
            summary["external_camera_configured"] = json!(
                p["external_camera_url"]
                    .as_str()
                    .is_some_and(|u| !u.is_empty())
            );
            summary["plate_detection_enabled"] = p["plate_detection_enabled"].clone();
            summary["obico_enabled"] = json!(obico.contains(&pid));
            summary["hms_error_count"] = json!(array(&s["hms_errors"]).len());
            summary["nozzle_rack_count"] = json!(array(&s["nozzle_rack"]).len());
            if snapshots && raw.as_object().is_some_and(|o| !o.is_empty()) {
                scrub(&mut raw, redactor);
                support.snapshots.push((index,json!({"model":redactor.clean(summary["model"].as_str().unwrap_or("Unknown")),
                    "firmware_version":s["firmware_version"].as_str().map(|v|redactor.clean(v)),"captured_at":crate::now(),"raw_data":raw})));
            }
        }
        scrub(&mut summary, redactor);
        printers.push(summary);
        diagnostics.push(json!({"index":index,"source":"snapshot","result":{"checks":checks}}));
    }
    for key in ["archives", "filaments", "projects", "smart_plugs"] {
        database[format!("{key}_total")] = database[key].take();
    }
    database["printers_total"] = json!(printers.len());
    let mut providers = Vec::new();
    for row in app.db.list("notification_providers").await? {
        providers.push(json!({"type":row["provider_type"],"enabled":row["enabled"],"has_last_error":row["last_error"].as_str().is_some_and(|s|!s.is_empty())}));
    }
    let mut virtual_printers = Vec::new();
    for row in app.db.list("virtual_printers").await? {
        let mut vp = fields(&row, &["enabled", "mode", "model"]);
        vp["index"] = row["id"].clone();
        vp["has_target_printer"] = json!(!row["target_printer_id"].is_null());
        vp["has_bind_ip"] = json!(row["bind_ip"].as_str().is_some_and(|s| !s.is_empty()));
        scrub(&mut vp, redactor);
        virtual_printers.push(vp);
    }
    let size_log = tokio::fs::symlink_metadata(app.data_dir.join("logs/bambuddy.log"))
        .await
        .map_or(0, |m| m.len());
    let mqtt_enabled = prefs["mqtt_enabled"] == "true";
    let mqtt_connected = mqtt_enabled && super::mqtt_connected(app).await?;
    let mut info = json!({
        "generated_at":crate::now(),"app":{"version":crate::VERSION,"debug_mode":logs::enabled(app).await?},
        "system":system::platform(),"environment":{"docker":tokio::fs::try_exists("/.dockerenv").await.unwrap_or_default(),
            "data_dir":"[DATA_DIR]","log_dir":"[LOG_DIR]","timezone":configured("TZ").unwrap_or_default()},
        "database":database,"database_health":{"backend":engine.to_lowercase(),"version":version,"db_size_bytes":size},
        "printers":printers,"virtual_printers":virtual_printers,"diagnostics":{"connection_diagnostics":diagnostics},
        "log_file":{"size_bytes":size_log,"size_formatted":system::format_bytes(size_log)},
        "integrations":{"notification_providers":providers,"spoolman":{"enabled":prefs["spoolman_enabled"]=="true"},
           "mqtt_relay":{"enabled":mqtt_enabled,"connected":mqtt_connected,"broker":"[REDACTED]"},
           "homeassistant":{"enabled":prefs["ha_enabled"]=="true"},
           "slicer_api":{"enabled":prefs["use_slicer_api"]=="true","preferred":prefs["preferred_slicer"]}},
        "settings":prefs
    });
    for (section, key, table, filter) in [
        ("auth", "users_total", "users", json!({})),
        ("auth", "groups_total", "groups", json!({})),
        ("library", "library_files_total", "library_files", json!({})),
        (
            "library",
            "library_folders_total",
            "library_folders",
            json!({}),
        ),
        (
            "library",
            "external_folders_total",
            "library_folders",
            json!({"is_external":true}),
        ),
        (
            "library",
            "external_links_total",
            "external_links",
            json!({}),
        ),
        ("inventory", "spools_internal", "spool", json!({})),
        (
            "inventory",
            "k_profiles_internal",
            "spool_k_profile",
            json!({}),
        ),
        (
            "inventory",
            "k_profiles_spoolman",
            "spoolman_k_profile",
            json!({}),
        ),
        (
            "queue",
            "pending_total",
            "print_queue",
            json!({"status":"pending"}),
        ),
        (
            "queue",
            "manual_start_pending",
            "print_queue",
            json!({"status":"pending","manual_start":true}),
        ),
        (
            "maintenance",
            "items_total",
            "printer_maintenance",
            json!({}),
        ),
        (
            "integrations",
            "spoolbuddy_device_count",
            "spoolbuddy_devices",
            json!({}),
        ),
    ] {
        info[section][key] = json!(app.db.count(table, filter).await?);
    }
    support.info = info;
    Ok(support)
}

fn archive(support: Support, logs: String) -> ApiResult<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let error = |_| ApiError::internal("Cannot generate support bundle");
    zip.start_file("support-info.json", options)
        .map_err(error)?;
    serde_json::to_writer_pretty(&mut zip, &support.info)?;
    for (index, data) in support.snapshots {
        zip.start_file(format!("push-status/printer-{index}.json"), options)
            .map_err(error)?;
        serde_json::to_writer_pretty(&mut zip, &data)?;
    }
    zip.start_file("bambuddy.log", options).map_err(error)?;
    zip.write_all(logs.as_bytes())?;
    Ok(zip.finish().map_err(error)?.into_inner())
}

pub(super) async fn bundle(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
) -> ApiResult<axum::response::Response> {
    actor.require("settings:read")?;
    if key_caller(&actor, &headers) {
        return Err(ApiError::forbidden(
            "API keys cannot generate support bundles",
        ));
    }
    if !logs::enabled(&app).await? {
        return Err(ApiError::bad(
            "Debug logging must be enabled before generating a support bundle. Please enable debug logging, reproduce the issue, then generate the bundle.",
        ));
    }
    let redactor = logs::Redactor::load(&app).await?;
    let support = collect(&app, &redactor, true).await?;
    let content = logs::read_sanitized(app.data_dir.clone(), redactor)
        .await?
        .unwrap_or_else(|| "Log file not found".into());
    let data = tokio::task::spawn_blocking(move || archive(support, content))
        .await
        .map_err(|_| ApiError::internal("Cannot create support bundle"))??;
    let filename = format!(
        "attachment; filename=bambuddy-support-{}.zip",
        Utc::now().format("%Y%m%d-%H%M%S")
    );
    Ok((
        [
            ("content-type", "application/zip".to_owned()),
            ("content-disposition", filename),
            ("cache-control", "private, no-store".to_owned()),
        ],
        data,
    )
        .into_response())
}

#[derive(Deserialize)]
pub(super) struct Report {
    description: String,
    email: Option<String>,
    screenshot_base64: Option<String>,
    debug_logs: Option<String>,
    #[serde(default = "include_support")]
    include_support_info: bool,
}
fn include_support() -> bool {
    true
}

async fn reserve(app: &App) -> ApiResult<bool> {
    let mut tx = app.db.begin().await?;
    let key = "_settings:bug_report_times";
    let now = Utc::now().timestamp();
    let mut times = tx
        .setting(key)
        .await?
        .and_then(|s| serde_json::from_str::<Vec<i64>>(&s).ok())
        .unwrap_or_default();
    times.retain(|&t| t > now - 3600);
    if times.len() >= 5 {
        return Ok(false);
    }
    times.push(now);
    tx.set_setting(key, &serde_json::to_string(&times)?).await?;
    tx.commit().await?;
    Ok(true)
}

fn failure(message: &str) -> Value {
    json!({"success":false,"message":message,"issue_url":null,"issue_number":null})
}

async fn relay(app: &App, url: &str, payload: Value) -> ApiResult<Value> {
    let response = app
        .http
        .post(url)
        .timeout(Duration::from_secs(60))
        .json(&payload)
        .send()
        .await?;
    if response.status() != 200 {
        return Ok(failure(
            "Bug report relay is not available. Please try again later.",
        ));
    }
    let data: Value = serde_json::from_slice(&updates::bounded_body(response, 64 * 1024).await?)?;
    if data["success"] == true
        && data["issue_number"].is_u64()
        && data["issue_url"]
            .as_str()
            .is_some_and(|s| s.starts_with("https://") && s.len() <= 500)
    {
        return Ok(
            json!({"success":true,"message":"Bug report submitted successfully!","issue_url":data["issue_url"],"issue_number":data["issue_number"]}),
        );
    }
    Ok(failure(
        data["message"]
            .as_str()
            .unwrap_or("Failed to create bug report."),
    ))
}

async fn send_report(app: &App, report: Report, url: Option<&str>) -> ApiResult<Value> {
    if report.description.trim().is_empty()
        || report.description.len() > 65536
        || report
            .email
            .as_ref()
            .is_some_and(|s| s.len() > 255 || s.contains(['\n', '\r']))
        || report
            .screenshot_base64
            .as_ref()
            .is_some_and(|s| s.len() > 10 * 1024 * 1024)
        || report
            .debug_logs
            .as_ref()
            .is_some_and(|s| s.len() > 10 * 1024 * 1024)
    {
        return Err(ApiError::invalid("Invalid report"));
    }
    let Some(url) = url else {
        return Ok(failure(
            "Bug reporting is not configured. BUG_REPORT_RELAY_URL is not set.",
        ));
    };
    if !reserve(app).await? {
        return Ok(failure("Rate limit exceeded. Please try again later."));
    }
    let mut payload = json!({"description":report.description});
    if let Some(email) = report.email.as_ref().filter(|s| !s.is_empty()) {
        payload["reporter_email"] = json!(email);
    }
    if let Some(screenshot) = report.screenshot_base64.filter(|s| !s.is_empty()) {
        payload["screenshot_base64"] = Value::String(screenshot);
    }
    if report.include_support_info {
        let redactor = logs::Redactor::load(app).await?;
        let mut info = collect(app, &redactor, false).await?.info;
        if let Some(logs) = report.debug_logs {
            info["recent_logs"] = json!(redactor.clean(&logs));
        }
        payload["support_info"] = info;
    }
    let result = relay(app, url, payload)
        .await
        .unwrap_or_else(|_| failure("Failed to submit bug report. Please try again later."));
    let mut row = json!({"description":report.description,"reporter_email":report.email,"github_issue_number":result["issue_number"],"github_issue_url":result["issue_url"],
        "email_sent":result["success"],"status":if result["success"]==true{"submitted"}else{"failed"}});
    if result["success"] != true {
        row["error_message"] = result["message"].clone();
    }
    app.db.insert("bug_reports", row).await?;
    Ok(result)
}

pub(super) async fn submit(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(report): Json<Report>,
) -> Reply {
    actor.require("settings:read")?;
    if actor.api_key_id.is_some() && report.include_support_info {
        return Err(ApiError::forbidden(
            "API keys cannot generate support bundles",
        ));
    }
    Ok(Json(
        send_report(&app, report, configured("BUG_REPORT_RELAY_URL").as_deref()).await?,
    ))
}
