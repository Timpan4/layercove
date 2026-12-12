//! Administration, operational diagnostics and preferences for the v1 API.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id};
use axum::{Extension, Json, extract::Query, http::HeaderMap};
use chrono::{DateTime, NaiveDateTime, Utc};
use laravel::routing::Router;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

mod backup;
mod links;
mod logs;
mod sponsor;
mod support;
mod system;
pub(crate) use system::network as network_interfaces;
mod updates;

pub(crate) use backup::journal::{recover_restore, storage_guard};
pub use backup::{create_backup_zip, restore_backup_zip};
pub use logs::{log_layer, worker};

pub fn routes(r: &mut Router) {
    r.get("/settings", read);
    r.put("/settings", update);
    r.patch("/settings", update);
    r.post("/settings/reset", reset);
    r.post("/settings/electricity-price", electricity_price);
    r.get("/settings/default-sidebar-order", sidebar);
    r.get("/settings/ui-preferences", preferences);
    r.get("/settings/spoolman", spoolman);
    r.put("/settings/spoolman", save_spoolman);
    r.get("/settings/virtual-printer/models", models);
    r.get("/settings/virtual-printer", virtual_printer);
    r.put("/settings/virtual-printer", save_virtual_printer);
    r.get("/settings/mqtt/status", mqtt_status);
    r.get("/settings/backup", backup::download);
    r.post("/settings/restore", backup::restore);
    r.get("/settings/check-ffmpeg", system::ffmpeg);
    r.get("/settings/network-interfaces", system::interfaces);
    r.get("/system/info", system::info);
    r.get("/system/storage-usage", system::storage);
    r.get("/system/health", logs::health);
    r.get("/system/appliance", system::appliance);
    r.get("/support/logs", logs::read);
    r.delete("/support/logs", logs::clear);
    r.get("/support/debug-logging", logs::debug);
    r.post("/support/debug-logging", logs::toggle);
    r.get("/support/bundle", support::bundle);
    r.post("/bug-report/start-logging", logs::start);
    r.post("/bug-report/stop-logging", logs::stop);
    r.post("/bug-report/submit", support::submit);
    r.get("/updates/version", updates::version);
    r.get("/updates/check", updates::check);
    r.get("/sponsor-prompt/check", sponsor::check);
    r.post("/sponsor-prompt/dismiss", sponsor::dismiss);
    links::routes(r);
}

type Reply = ApiResult<Json<Value>>;

fn timestamp(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.to_utc())
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(&s.replace(' ', "T"), "%Y-%m-%dT%H:%M:%S%.f")
                .ok()
                .map(|d| d.and_utc())
        })
}

fn configured(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

// The default value also specifies the wire type. Only these keys belong to
// this API. The same table holds authentication policy and worker state.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("settings/defaults.json")).expect("built-in settings schema")
});
const SECRETS: &[&str] = &[
    "mqtt_password",
    "ha_token",
    "prometheus_token",
    "virtual_printer_access_code",
    "ldap_bind_password",
];
const SPOOLMAN: &[&str] = &[
    "spoolman_enabled",
    "spoolman_url",
    "spoolman_sync_mode",
    "spoolman_disable_weight_sync",
    "spoolman_report_partial_usage",
    "auto_add_unknown_rfid",
];
const PREFERENCES: &[&str] = &[
    "require_plate_clear",
    "check_printer_firmware",
    "camera_view_mode",
    "time_format",
    "date_format",
    "drying_presets",
    "ams_humidity_thresholds",
    "ams_humidity_good",
    "ams_humidity_fair",
    "ams_temp_good",
    "ams_temp_fair",
    "bed_cooled_threshold",
    "nozzle_temp_presets",
    "bed_temp_presets",
    "chamber_temp_presets",
    "fan_speed_presets",
];

fn redact_secrets(actor: &Actor, headers: &HeaderMap) -> bool {
    !actor.has("settings:update") || key_caller(actor, headers)
}

fn key_caller(actor: &Actor, headers: &HeaderMap) -> bool {
    actor.api_key_id.is_some()
        || headers.contains_key("x-api-key")
        || headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split_once(' '))
            .is_some_and(|(scheme, key)| {
                scheme.eq_ignore_ascii_case("bearer") && key.trim().starts_with("bb_")
            })
}

fn require_update(actor: &Actor) -> ApiResult<()> {
    if actor.api_key_id.is_some() {
        return Err(ApiError::forbidden(
            "API keys cannot perform administrative actions",
        ));
    }
    actor.require("settings:update")
}

fn boolean(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "on" | "1" | "yes" | "y" | "t" => Some(true),
        "false" | "off" | "0" | "no" | "n" | "f" => Some(false),
        _ => None,
    }
}

fn encode(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

fn typed(key: &str, default: &Value, raw: &Value) -> ApiResult<Value> {
    let invalid = || ApiError::invalid(format!("Invalid {key}"));
    if default.is_null() && (raw.is_null() || matches!(raw.as_str(), Some("" | "None"))) {
        return Ok(Value::Null);
    }
    if raw.is_null() {
        return Err(invalid());
    }
    if default.is_string() || key == "open_in_slicer" {
        return raw
            .as_str()
            .filter(|s| !s.contains('\0'))
            .map(Value::from)
            .ok_or_else(invalid);
    }
    let text = encode(raw);
    if default.is_boolean() {
        return boolean(&text).map(Value::Bool).ok_or_else(invalid);
    }
    if default.is_f64() {
        return text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .map(Value::from)
            .ok_or_else(invalid);
    }
    text.trim()
        .parse::<i64>()
        .map(Value::from)
        .map_err(|_| invalid())
}

fn validate(key: &str, v: &Value) -> ApiResult<()> {
    let bad = || ApiError::invalid(format!("Invalid {key}"));
    let range = match key {
        "stagger_group_size" => Some(1..=50),
        "stagger_interval_minutes" => Some(1..=60),
        "session_max_hours" => Some(1..=720),
        "pipeline_max_copies" => Some(1..=1000),
        "preheat_max_wait_seconds" => Some(60..=3600),
        "preheat_soak_seconds" => Some(0..=1800),
        "obico_poll_interval" => Some(5..=120),
        "forecast_global_lead_time_days" => Some(0..=i64::MAX),
        "mqtt_port" => Some(1..=65535),
        _ => None,
    };
    if range.is_some_and(|bounds| !v.as_i64().is_some_and(|n| bounds.contains(&n)))
        || (key == "low_stock_threshold" && !v.as_f64().is_some_and(|x| (0.1..=99.9).contains(&x)))
    {
        return Err(bad());
    }
    let Some(s) = v.as_str() else { return Ok(()) };
    let parse = || serde_json::from_str::<Value>(s).map_err(|_| bad());
    let strings = |arr: &Value| {
        arr.as_array()
            .is_some_and(|a| a.iter().all(Value::is_string))
    };
    let valid = match key {
        "obico_action" => matches!(s, "notify" | "pause" | "pause_and_off"),
        "obico_sensitivity" => matches!(s, "low" | "medium" | "high"),
        _ if s.is_empty() => true,
        "gcode_snippets" | "ldap_group_mapping" => parse()?.is_object(),
        "obico_enabled_printers" => parse()?
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_i64)),
        "default_sidebar_order" => {
            let p = parse()?;
            strings(&p)
                || (strings(&p["order"]) && p.get("hiddenSystemItemIds").is_none_or(strings))
        }
        "nozzle_temp_presets"
        | "bed_temp_presets"
        | "chamber_temp_presets"
        | "fan_speed_presets" => {
            let max = match key {
                "nozzle_temp_presets" => 320,
                "bed_temp_presets" => 140,
                "chamber_temp_presets" => 60,
                _ => 100,
            };
            parse()?.as_array().is_some_and(|a| {
                a.len() == 3 && a.iter().all(|n| n.as_u64().is_some_and(|v| v <= max))
            })
        }
        _ => true,
    };
    if valid { Ok(()) } else { Err(bad()) }
}

async fn settings(app: &App, redact: bool) -> ApiResult<Value> {
    let mut values = DEFAULTS.clone();
    const INDICATORS: [&str; 3] = ["ha_token", "mqtt_password", "prometheus_token"];
    for key in INDICATORS {
        values.insert(format!("{key}_set"), json!(false));
    }
    for row in app.db.list("settings").await? {
        let Some(key) = row["key"].as_str() else {
            continue;
        };
        if INDICATORS.contains(&key) {
            values.insert(
                format!("{key}_set"),
                json!(row["value"].as_str().is_some_and(|s| !s.is_empty())),
            );
        }
        if let Some(default) = values.get_mut(key) {
            if key == "ldap_bind_password" || (redact && SECRETS.contains(&key)) {
                continue;
            }
            // Invalid historical scalar data should not take down UI bootstrap.
            if SECRETS.contains(&key)
                && let Some(s) = row["value"].as_str().filter(|s| s.starts_with("fernet:"))
            {
                *default = Value::String(app.decrypt(s)?);
            } else if let Ok(value) = typed(key, default, &row["value"]) {
                *default = value;
            }
        }
    }
    let url = configured("HA_URL");
    let token = configured("HA_TOKEN");
    let managed = url.is_some() && token.is_some();
    values.insert("ha_env_managed".into(), json!(managed));
    values.insert("ha_url_from_env".into(), json!(url.is_some()));
    values.insert("ha_token_from_env".into(), json!(token.is_some()));
    if token.is_some() {
        values.insert("ha_token_set".into(), json!(true));
    }
    if managed {
        values.insert("ha_enabled".into(), json!(true));
    }
    if let Some(url) = url {
        values.insert("ha_url".into(), json!(url));
    }
    if let Some(token) = token.filter(|_| !redact) {
        values.insert("ha_token".into(), json!(token));
    }
    Ok(Value::Object(values))
}

async fn read(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
) -> Reply {
    actor.require("settings:read")?;
    Ok(Json(
        settings(&app, redact_secrets(&actor, &headers)).await?,
    ))
}

async fn preferences(Extension(app): Extension<App>) -> Reply {
    Ok(Json(fields(&settings(&app, true).await?, PREFERENCES)))
}

async fn sidebar(Extension(app): Extension<App>) -> Reply {
    Ok(Json(
        json!({"default_sidebar_order":app.db.setting("default_sidebar_order").await?.unwrap_or_default()}),
    ))
}

async fn toggle_inventory(tx: &mut Tx, enabled: bool) -> ApiResult<()> {
    let previous = tx
        .setting("spoolman_enabled")
        .await?
        .as_deref()
        .and_then(boolean)
        .unwrap_or_default();
    if enabled != previous {
        tx.delete_where(
            if enabled {
                "spool_assignment"
            } else {
                "spoolman_slot_assignments"
            },
            json!({}),
        )
        .await?;
    }
    Ok(())
}

async fn save(app: &App, actor: &Actor, input: &Value) -> ApiResult<()> {
    require_update(actor)?;
    let mut values = Map::new();
    for (key, raw) in input
        .as_object()
        .ok_or_else(|| ApiError::invalid("Expected settings object"))?
    {
        let Some(default) = DEFAULTS.get(key) else {
            continue;
        };
        if matches!(
            key.as_str(),
            "ha_env_managed" | "ha_url_from_env" | "ha_token_from_env"
        ) {
            continue;
        }
        let value = typed(key, default, raw)?;
        validate(key, &value)?;
        values.insert(key.clone(), value);
    }
    let mut tx = app.db.begin().await?;
    if values.get("local_login_enabled") == Some(&Value::Bool(false)) {
        let providers = tx
            .find("oidc_providers", json!({"is_enabled":true}))
            .await?;
        if providers.is_empty() {
            return Err(ApiError::bad(
                "Cannot disable local login: no OIDC provider is enabled.",
            ));
        }
        if let Some(user_id) = actor.user_id {
            let links = tx
                .find("user_oidc_links", json!({"user_id":user_id}))
                .await?;
            if !links
                .iter()
                .any(|link| providers.iter().any(|p| p["id"] == link["provider_id"]))
            {
                return Err(ApiError::bad(
                    "Cannot disable local login: your account has no OIDC link, so you would lock yourself out.",
                ));
            }
        }
    }
    if let Some(enabled) = values.get("spoolman_enabled").and_then(Value::as_bool) {
        toggle_inventory(&mut tx, enabled).await?;
    }
    for (key, value) in values {
        let mut stored = encode(&value);
        if SECRETS.contains(&key.as_str()) && !stored.is_empty() {
            stored = app.encrypt(&stored)?;
        }
        tx.set_setting(&key, &stored).await?;
    }
    tx.commit().await
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> Reply {
    save(&app, &actor, &input).await?;
    Ok(Json(
        settings(&app, redact_secrets(&actor, &headers)).await?,
    ))
}

async fn reset(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    require_update(&actor)?;
    let mut tx = app.db.begin().await?;
    toggle_inventory(&mut tx, false).await?;
    for row in tx.list("settings").await? {
        if row["key"]
            .as_str()
            .is_some_and(|k| DEFAULTS.contains_key(k) || k.starts_with("virtual_printer_"))
        {
            tx.delete("settings", id(&row)?).await?;
        }
    }
    tx.commit().await?;
    Ok(Json(Value::Object(DEFAULTS.clone())))
}

async fn electricity_price(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> Reply {
    if actor.api_key_id.is_none() {
        actor.require("settings:update")?;
    }
    let key = "energy_cost_per_kwh";
    let price = typed(key, &DEFAULTS[key], &input[key])?;
    if !price.as_f64().is_some_and(|p| p >= 0.) {
        return Err(ApiError::invalid("Energy cost cannot be negative"));
    }
    let mut tx = app.db.begin().await?;
    if let Some(id) = actor.api_key_id {
        let api_key = tx.get("api_keys", id).await?;
        if api_key["enabled"] != true || api_key["can_update_energy_cost"] != true {
            return Err(ApiError::forbidden("API key cannot update energy cost"));
        }
    }
    tx.set_setting(key, &encode(&price)).await?;
    tx.commit().await?;
    Ok(Json(
        settings(&app, redact_secrets(&actor, &headers)).await?,
    ))
}

async fn spoolman_response(app: &App) -> Reply {
    let mut output = fields(&settings(app, true).await?, SPOOLMAN);
    for &key in SPOOLMAN {
        output[key] = Value::from(encode(&output[key]));
    }
    Ok(Json(output))
}

async fn spoolman(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    spoolman_response(&app).await
}

async fn save_spoolman(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    save(&app, &actor, &fields(&input, SPOOLMAN)).await?;
    if (input.get("spoolman_enabled").is_some() || input.get("spoolman_url").is_some())
        && let Err(error) = sync_locations(&app).await
    {
        tracing::warn!(status=?error.status,"Unable to import Spoolman locations");
    }
    spoolman_response(&app).await
}

async fn sync_locations(app: &App) -> ApiResult<()> {
    let Some(remote) = crate::spools::Spoolman::optional(app).await? else {
        return Ok(());
    };
    let names = remote.rows("location").await?;
    let mut tx = app.db.begin().await?;
    // The configuration may have changed during the network request.
    if tx.setting("spoolman_enabled").await?.as_deref() != Some("true")
        || !tx
            .setting("spoolman_url")
            .await?
            .as_deref()
            .is_some_and(|s| s.trim().trim_end_matches('/') == remote.base)
    {
        return Ok(());
    }
    let mut keys = std::collections::HashSet::new();
    for row in names {
        let Some(name) = row
            .as_str()
            .or_else(|| row["name"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= 255)
        else {
            continue;
        };
        if keys.insert(name.to_lowercase()) {
            crate::inventory::locations::resolve(&mut tx, &mut json!({"storage_location":name}))
                .await?;
        }
    }
    tx.commit().await
}

// The relay opens an on-demand connection for publications. Only the
// subscription worker maintains a persistent socket. Report recent confirmed
// broker activity using the same five-minute freshness window as that worker.
async fn mqtt_connected(app: &App) -> ApiResult<bool> {
    let cutoff = Utc::now() - chrono::Duration::minutes(5);
    for plug in app
        .db
        .find("smart_plugs", json!({"plug_type":"mqtt","enabled":true}))
        .await?
    {
        let key = format!("mqtt:{}", id(&plug)?);
        if let Some(reading) = app.db.one("notification_state", json!({"key":key})).await?
            && reading["value"]["seen"]
                .as_str()
                .and_then(timestamp)
                .is_some_and(|t| t > cutoff)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn mqtt_status(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    let s = settings(&app, true).await?;
    let enabled = s["mqtt_enabled"] == true;
    let connected = enabled && mqtt_connected(&app).await?;
    Ok(Json(json!({"enabled":enabled,"connected":connected,
        "broker":if enabled{s["mqtt_broker"].clone()}else{json!("")},
        "port":if enabled{s["mqtt_port"].clone()}else{json!(0)},
        "topic_prefix":s["mqtt_topic_prefix"]})))
}

async fn models(Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    Ok(Json(
        json!({"models":crate::virtual_printers::models(),"default":"BL-P001"}),
    ))
}

fn mode(raw: &str) -> &str {
    match raw {
        "immediate" => "archive",
        "print_queue" => "queue",
        other => other,
    }
}

async fn virtual_printer(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("settings:read")?;
    vp_response(&app).await
}

async fn vp_response(app: &App) -> Reply {
    let mut data = Map::new();
    for row in app.db.list("settings").await? {
        if let Some(key) = row["key"]
            .as_str()
            .and_then(|k| k.strip_prefix("virtual_printer_"))
        {
            data.insert(key.to_owned(), row["value"].clone());
        }
    }
    let value = |k: &str| {
        data.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    Ok(Json(json!({
        "enabled":value("enabled")==Some("true"),"access_code_set":value("access_code").is_some(),
        "mode":mode(value("mode").unwrap_or("archive")),"model":value("model").unwrap_or("BL-P001"),
        "target_printer_id":value("target_printer_id").and_then(|v|v.parse::<i64>().ok()),
        "remote_interface_ip":value("remote_interface_ip").unwrap_or(""),
        "tailscale_disabled":value("tailscale_disabled").is_none_or(|v|v=="true"),
        "archive_name_source":if value("archive_name_source")==Some("filename"){"filename"}else{"metadata"},
        "status":crate::virtual_printers::status(app).await?
    })))
}

#[derive(Deserialize)]
struct VirtualPrinterUpdate {
    enabled: Option<bool>,
    access_code: Option<String>,
    mode: Option<String>,
    model: Option<String>,
    target_printer_id: Option<i64>,
    remote_interface_ip: Option<String>,
    tailscale_disabled: Option<bool>,
    archive_name_source: Option<String>,
}

async fn save_virtual_printer(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(input): Query<VirtualPrinterUpdate>,
) -> Reply {
    require_update(&actor)?;
    let mut tx = app.db.begin().await?;
    let previous = tx.setting("virtual_printer_mode").await?;
    let mode = mode(
        input
            .mode
            .as_deref()
            .or(previous.as_deref())
            .unwrap_or("archive"),
    );
    if !matches!(mode, "archive" | "review" | "queue" | "proxy") {
        return Err(ApiError::bad(
            "Mode must be one of: archive, review, queue, proxy",
        ));
    }
    if let Some(model) = &input.model {
        let models = crate::virtual_printers::models();
        if models.get(model).is_none() {
            return Err(ApiError::bad("Invalid model"));
        }
    }
    if input
        .archive_name_source
        .as_deref()
        .is_some_and(|s| !matches!(s, "metadata" | "filename"))
    {
        return Err(ApiError::bad(
            "archive_name_source must be 'metadata' or 'filename'",
        ));
    }
    if input
        .remote_interface_ip
        .as_deref()
        .is_some_and(|s| !s.is_empty() && s.parse::<std::net::Ipv4Addr>().is_err())
    {
        return Err(ApiError::bad("Invalid interface IP"));
    }
    let mut enabled = input
        .enabled
        .unwrap_or(tx.setting("virtual_printer_enabled").await?.as_deref() == Some("true"));
    let target = input.target_printer_id.or(tx
        .setting("virtual_printer_target_printer_id")
        .await?
        .and_then(|s| s.parse().ok()));
    let missing = if mode == "proxy" {
        if let Some(pid) = target.filter(|id| *id != 0) {
            if tx.one("printers", json!({"id":pid})).await?.is_none() {
                return Err(ApiError::bad(format!("Printer with ID {pid} not found")));
            }
            None
        } else {
            Some("Target printer is required for proxy mode")
        }
    } else {
        let saved = tx.setting("virtual_printer_access_code").await?;
        let saved = saved.map(|s| app.decrypt(&s)).transpose()?;
        let code = input
            .access_code
            .as_deref()
            .or(saved.as_deref())
            .unwrap_or_default();
        if !code.is_empty() && code.chars().count() != 8 {
            return Err(ApiError::bad("Access code must be exactly 8 characters"));
        }
        code.is_empty()
            .then_some("Access code is required when enabling virtual printer")
    };
    if enabled && let Some(message) = missing {
        if input.enabled.is_some() {
            return Err(ApiError::bad(message));
        }
        enabled = false;
    }
    for (key, value) in [
        ("enabled", Some(enabled.to_string())),
        ("mode", Some(mode.to_owned())),
        ("model", input.model),
        (
            "access_code",
            input
                .access_code
                .map(|s| if s.is_empty() { Ok(s) } else { app.encrypt(&s) })
                .transpose()?,
        ),
        (
            "target_printer_id",
            input.target_printer_id.map(|v| v.to_string()),
        ),
        ("remote_interface_ip", input.remote_interface_ip),
        (
            "tailscale_disabled",
            input.tailscale_disabled.map(|v| v.to_string()),
        ),
        ("archive_name_source", input.archive_name_source),
    ] {
        if let Some(value) = value {
            tx.set_setting(&format!("virtual_printer_{key}"), &value)
                .await?;
        }
    }
    if let Some(disabled) = input.tailscale_disabled
        && let Some(vp) = tx
            .list("virtual_printers")
            .await?
            .iter()
            .min_by_key(|r| r["position"].as_i64())
    {
        tx.update(
            "virtual_printers",
            id(vp)?,
            json!({"tailscale_disabled":disabled}),
        )
        .await?;
    }
    tx.commit().await?;
    vp_response(&app).await
}
