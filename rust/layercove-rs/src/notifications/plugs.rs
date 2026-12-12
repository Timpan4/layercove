use super::*;
use std::net::Ipv4Addr;

const FLAGS: &[&str] = &[
    "enabled",
    "auto_on",
    "auto_off",
    "auto_off_persistent",
    "auto_off_after_drying",
    "power_alert_enabled",
    "schedule_enabled",
    "show_in_switchbar",
    "show_on_printer_card",
];
const STRINGS: &[&str] = &[
    "name",
    "plug_type",
    "ip_address",
    "username",
    "password",
    "ha_entity_id",
    "ha_power_entity",
    "ha_energy_today_entity",
    "ha_energy_total_entity",
    "mqtt_topic",
    "mqtt_power_topic",
    "mqtt_power_path",
    "mqtt_energy_topic",
    "mqtt_energy_path",
    "mqtt_state_topic",
    "mqtt_state_path",
    "mqtt_state_on_value",
    "rest_on_url",
    "rest_on_body",
    "rest_off_url",
    "rest_off_body",
    "rest_method",
    "rest_headers",
    "rest_status_url",
    "rest_status_path",
    "rest_status_on_value",
    "rest_power_url",
    "rest_power_path",
    "rest_energy_url",
    "rest_energy_path",
    "off_delay_mode",
    "schedule_on_time",
    "schedule_off_time",
];
const NUMBERS: &[&str] = &[
    "mqtt_multiplier",
    "mqtt_power_multiplier",
    "mqtt_energy_multiplier",
    "rest_power_multiplier",
    "rest_energy_multiplier",
    "off_delay_minutes",
    "off_temp_threshold",
    "off_delay_after_drying_minutes",
    "power_alert_high",
    "power_alert_low",
    "printer_id",
];
const REST_URLS: &[&str] = &[
    "rest_on_url",
    "rest_off_url",
    "rest_status_url",
    "rest_power_url",
    "rest_energy_url",
];
const PRIVATE: &[&str] = &["password", "rest_headers", "rest_on_body", "rest_off_body"];

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/smart-plugs", list);
    r.post("/smart-plugs", create);
    r.get("/smart-plugs/by-printer/{printer_id}", main_plug);
    r.get("/smart-plugs/by-printer/{printer_id}/scripts", scripts);
    r.get("/smart-plugs/{plug_id}", show);
    r.patch("/smart-plugs/{plug_id}", update);
    r.delete("/smart-plugs/{plug_id}", delete);
    r.post("/smart-plugs/{plug_id}/control", control);
    r.get("/smart-plugs/{plug_id}/status", status);
    r.post("/smart-plugs/test-connection", devices::test_tasmota);
    r.post("/smart-plugs/rest/test-connection", devices::test_rest);
    r.post("/smart-plugs/ha/test-connection", devices::test_ha);
    r.get("/smart-plugs/ha/entities", devices::entities);
    r.get("/smart-plugs/ha/sensors", devices::sensors);
}

pub(crate) fn script(p: &Value) -> bool {
    p["plug_type"] == "homeassistant" && string(p, "ha_entity_id").starts_with("script.")
}

fn public(mut p: Value) -> Value {
    if let Some(obj) = p.as_object_mut() {
        obj.remove("auto_off_pending");
        obj.remove("auto_off_pending_since");
    }
    for &k in PRIVATE.iter().chain(REST_URLS) {
        let s = string(&p, k);
        if !s.is_empty() {
            p[k] = json!(MASK);
        }
    }
    p
}

/// Upgrade legacy plaintext before the worker starts polling or switching.
pub(super) async fn protect_legacy(app: &App) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    for row in tx.list(PLUGS).await? {
        let mut changes = json!({});
        for &key in PRIVATE.iter().chain(REST_URLS) {
            let value = string(&row, key);
            if !value.is_empty() && !value.starts_with("fernet:") {
                changes[key] = json!(app.encrypt(value)?);
            }
        }
        if changes.as_object().is_some_and(|fields| !fields.is_empty()) {
            tx.update(PLUGS, id(&row)?, changes).await?;
        }
    }
    tx.commit().await
}

pub(super) fn decrypted(app: &App, p: &Value) -> ApiResult<Value> {
    let mut plain = p.clone();
    for &k in PRIVATE.iter().chain(REST_URLS) {
        let s = string(p, k);
        if s.starts_with("fernet:") {
            plain[k] = json!(app.decrypt(s)?);
        }
    }
    Ok(plain)
}

fn allowed(input: &Value) -> Value {
    let mut changes = fields(input, FLAGS);
    merge(&mut changes, fields(input, STRINGS));
    merge(&mut changes, fields(input, NUMBERS));
    changes
}

fn validate(v: &mut Value) -> ApiResult<()> {
    text_field(v, "name", 100)?;
    for &key in FLAGS {
        if v.get(key).is_some_and(|x| !x.is_boolean()) {
            return Err(ApiError::invalid(format!("Invalid {key}")));
        }
    }
    for &key in STRINGS {
        if v[key].is_null() {
            continue;
        }
        let Some(value) = v[key].as_str() else {
            return Err(ApiError::invalid(format!("Invalid {key}")));
        };
        let max = match key {
            "username" | "mqtt_state_on_value" | "rest_status_on_value" => 50,
            "rest_headers" | "rest_on_body" | "rest_off_body" => 65536,
            _ if key.ends_with("_url") => 500,
            _ if key.ends_with("topic") || key.starts_with("rest_") && key.ends_with("path") => 200,
            _ => 100,
        };
        if value.chars().count() > max {
            return Err(ApiError::invalid(format!("{key} is too long")));
        }
        if key.starts_with("ha_") {
            let (domain, name) = value.split_once('.').unwrap_or_default();
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                || if key == "ha_entity_id" {
                    !matches!(domain, "switch" | "light" | "input_boolean" | "script")
                } else {
                    domain != "sensor"
                }
            {
                return Err(ApiError::invalid("Invalid Home Assistant entity"));
            }
        }
        if key.ends_with("_url") && !value.is_empty() {
            devices::url(value)?;
        }
    }
    for &key in NUMBERS {
        if v.get(key).is_none() || key == "printer_id" {
            continue;
        }
        let valid = match key {
            "power_alert_low" | "power_alert_high" => {
                v[key].is_null() || v[key].as_f64().is_some_and(|n| (0.0..=5000.0).contains(&n))
            }
            "off_delay_minutes" => matches!(v[key].as_u64(), Some(0..=60)),
            "off_delay_after_drying_minutes" => matches!(v[key].as_u64(), Some(0..=120)),
            "off_temp_threshold" => matches!(v[key].as_u64(), Some(30..=150)),
            _ => v[key]
                .as_f64()
                .is_some_and(|n| (0.0001..=10000.).contains(&n)),
        };
        if !valid {
            return Err(ApiError::invalid(format!("Invalid {key}")));
        }
    }
    for key in ["schedule_on_time", "schedule_off_time"] {
        time_field(v, key, true)?;
    }
    if !v["rest_method"].is_null()
        && !matches!(string(v, "rest_method"), "GET" | "POST" | "PUT" | "PATCH")
    {
        return Err(ApiError::invalid("Invalid REST method"));
    }
    if v.get("off_delay_mode").is_some()
        && !matches!(string(v, "off_delay_mode"), "time" | "temperature")
    {
        return Err(ApiError::invalid("Invalid off_delay_mode"));
    }
    if !v["ip_address"].is_null() && string(v, "ip_address").parse::<Ipv4Addr>().is_err() {
        return Err(ApiError::invalid("Invalid ip_address"));
    }
    if !string(v, "rest_headers").is_empty() {
        devices::headers(string(v, "rest_headers"))?;
    }
    match string(v, "plug_type") {
        "tasmota" => {
            required(v, "ip_address")?;
        }
        "homeassistant" => {
            required(v, "ha_entity_id")?;
        }
        "mqtt" => {
            if ![
                "mqtt_topic",
                "mqtt_state_topic",
                "mqtt_power_topic",
                "mqtt_energy_topic",
            ]
            .iter()
            .any(|k| !string(v, k).is_empty())
            {
                return Err(ApiError::invalid(
                    "At least one MQTT topic must be configured for power, energy, or state monitoring",
                ));
            }
        }
        "rest" => {
            if string(v, "rest_on_url").is_empty() && string(v, "rest_off_url").is_empty() {
                return Err(ApiError::invalid(
                    "At least one of ON URL or OFF URL is required for REST plugs",
                ));
            }
        }
        _ => return Err(ApiError::invalid("Invalid plug_type")),
    }
    Ok(())
}

async fn save(app: &App, actor: &Actor, plug_id: Option<i64>, input: Value) -> Response {
    if !input.is_object() {
        return Err(ApiError::invalid("Plug must be an object"));
    }
    let mut tx = app.db.begin().await?;
    let old = if let Some(pid) = plug_id {
        let row = tx.get(PLUGS, pid).await?;
        printer_scope(actor, &row)?;
        decrypted(app, &row)?
    } else {
        json!({"plug_type":"tasmota"})
    };
    let mut v = allowed(&old);
    let mut changes = allowed(&input);
    for &k in PRIVATE.iter().chain(REST_URLS) {
        if changes[k] == MASK {
            if old[k].is_null() {
                return Err(ApiError::invalid("Missing saved secret"));
            }
            changes[k] = old[k].clone();
        }
    }
    merge(&mut v, changes);
    validate(&mut v)?;
    if old["ip_address"] != v["ip_address"]
        && !string(&old, "password").is_empty()
        && (input.get("password").is_none() || input["password"] == MASK)
    {
        return Err(ApiError::invalid(
            "Re-enter the password for the new device",
        ));
    }
    for (key, changed) in [
        ("rest_headers", REST_URLS.iter().any(|k| v[*k] != old[*k])),
        ("rest_on_body", v["rest_on_url"] != old["rest_on_url"]),
        ("rest_off_body", v["rest_off_url"] != old["rest_off_url"]),
    ] {
        if changed
            && !string(&old, key).is_empty()
            && (input.get(key).is_none() || input[key] == MASK)
        {
            return Err(ApiError::invalid(
                "Re-enter credentials for the new REST endpoint",
            ));
        }
    }
    validate_printer(&mut tx, actor, &v).await?;
    if v["plug_type"] == "tasmota"
        && !v["printer_id"].is_null()
        && tx
            .find(
                PLUGS,
                json!({"printer_id":v["printer_id"],"plug_type":"tasmota"}),
            )
            .await?
            .iter()
            .any(|r| r["id"].as_i64() != plug_id)
    {
        return Err(ApiError::bad(
            "This printer already has a Tasmota plug assigned",
        ));
    }
    if v["plug_type"] == "homeassistant" && plug_id.is_none() {
        v["auto_on"] = json!(false);
        v["auto_off"] = json!(false);
    }
    if v["plug_type"] == "mqtt"
        && tx
            .setting("mqtt_broker")
            .await?
            .is_none_or(|b| b.trim().is_empty())
    {
        return Err(ApiError::bad(
            "MQTT broker not configured. Please set MQTT broker address in Settings → Network → MQTT Publishing.",
        ));
    }
    // Compare plaintext, since re-encryption uses a fresh nonce even on unrelated edits.
    let target_changed = [
        "printer_id",
        "plug_type",
        "ip_address",
        "ha_entity_id",
        "rest_off_url",
        "rest_off_body",
        "rest_method",
        "rest_headers",
    ]
    .iter()
    .any(|key| old[*key] != v[*key]);
    for &k in PRIVATE.iter().chain(REST_URLS) {
        let s = string(&v, k);
        if !s.is_empty() {
            v[k] = json!(app.encrypt(s)?);
        }
    }
    let saved = if let Some(pid) = plug_id {
        if old["auto_off_pending"] == true
            && (target_changed
                || v["enabled"] == false
                || input["auto_off"] == false
                || input["auto_off_after_drying"] == false)
        {
            automation::cancel(&mut tx, pid).await?;
        }
        if old["plug_type"] == "mqtt" {
            tx.delete_where(STATE, json!({"key":format!("mqtt:{pid}")}))
                .await?;
        }
        tx.update(PLUGS, pid, v).await?
    } else {
        tx.insert(PLUGS, v).await?
    };
    tx.commit().await?;
    Ok(Json(public(saved)))
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("smart_plugs:create")?;
    save(&app, &actor, None, input).await
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("smart_plugs:update")?;
    save(&app, &actor, Some(pid), input).await
}

async fn read(app: &App, actor: &Actor, pid: i64) -> ApiResult<Value> {
    let row = app
        .db
        .one(PLUGS, json!({"id":pid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Smart plug not found"))?;
    printer_scope(actor, &row)?;
    Ok(row)
}

async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("smart_plugs:read")?;
    let mut plugs = app.db.list(PLUGS).await?;
    plugs.sort_by(|a, b| string(a, "name").cmp(string(b, "name")));
    Ok(Json(Value::Array(
        plugs
            .into_iter()
            .filter(|row| printer_scope(&actor, row).is_ok())
            .map(public)
            .collect(),
    )))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("smart_plugs:read")?;
    Ok(Json(public(read(&app, &actor, pid).await?)))
}

async fn main_plug(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("smart_plugs:read")?;
    actor.printer(pid)?;
    let plugs = app.db.find(PLUGS, json!({"printer_id":pid})).await?;
    Ok(Json(
        plugs
            .into_iter()
            .min_by_key(|r| (script(r), r["id"].as_i64()))
            .map(public)
            .unwrap_or_default(),
    ))
}

async fn scripts(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("smart_plugs:read")?;
    actor.printer(pid)?;
    let rows = app
        .db
        .find(
            PLUGS,
            json!({"printer_id":pid,"plug_type":"homeassistant","show_on_printer_card":true}),
        )
        .await?;
    Ok(Json(Value::Array(
        rows.into_iter()
            .filter(|r| !r["ha_entity_id"].is_null())
            .map(public)
            .collect(),
    )))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("smart_plugs:delete")?;
    let mut tx = app.db.begin().await?;
    printer_scope(&actor, &tx.get(PLUGS, pid).await?)?;
    tx.delete(PLUGS, pid).await?;
    for key in ["mqtt", "schedule:on", "schedule:off", "energy"] {
        tx.delete_where(STATE, json!({"key":format!("{key}:{pid}")}))
            .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"message":"Smart plug deleted"})))
}

async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("smart_plugs:read")?;
    let plug = read(&app, &actor, pid).await?;
    let result = devices::status(&app, &plug).await?;
    if result["reachable"] == true {
        app.db
            .update(
                PLUGS,
                pid,
                json!({"last_checked":now(),"last_state":result["state"]}),
            )
            .await?;
        if plug["plug_type"] != "mqtt"
            && let Some(watts) = result["energy"]["power"].as_f64()
        {
            check_alerts(&app, &plug, watts).await?
        }
    }
    Ok(Json(result))
}

pub(super) async fn check_alerts(app: &App, plug: &Value, watts: f64) -> ApiResult<()> {
    if plug["power_alert_enabled"] != true {
        return Ok(());
    }
    let (label, direction, threshold) = if let Some(low) = plug["power_alert_low"].as_f64()
        && watts < low
    {
        ("Low", "below", low)
    } else if let Some(high) = plug["power_alert_high"].as_f64()
        && watts > high
    {
        ("High", "above", high)
    } else {
        return Ok(());
    };
    if parse_time(&plug["power_alert_last_triggered"])
        .is_some_and(|ts| ts > Utc::now() - chrono::Duration::minutes(5))
    {
        return Ok(());
    }
    let mut tx = app.db.begin().await?;
    let pid = id(plug)?;
    let current = tx.get(PLUGS, pid).await?;
    if current["power_alert_enabled"] != true
        || current["power_alert_last_triggered"] != plug["power_alert_last_triggered"]
    {
        return Ok(());
    }
    tx.update(PLUGS, pid, json!({"power_alert_last_triggered":now()}))
        .await?;
    tx.commit().await?;
    events::notify(app,"printer_error",&json!({
        "printer_id":plug["printer_id"],"printer_name":plug["name"],
        "error_type":format!("Power {label}"),
        "error_detail":format!("Power consumption is {watts:.1}W, {direction} threshold of {threshold:.1}W")
    })).await
}

async fn control(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("smart_plugs:control")?;
    let action = required(&input, "action")?;
    if !matches!(action, "on" | "off" | "toggle") {
        return Err(ApiError::invalid("Invalid action"));
    }
    let plug = read(&app, &actor, pid).await?;
    switch(&app, &plug, action, false).await?;
    Ok(Json(json!({"success":true,"action":action})))
}

pub(crate) async fn switch(
    app: &App,
    plug: &Value,
    action: &str,
    automatic: bool,
) -> ApiResult<()> {
    if plug["plug_type"] == "mqtt" {
        return Err(ApiError::bad(
            "MQTT plugs are monitor-only. Use your MQTT broker or home automation system to control them.",
        ));
    }
    let pid = id(plug)?;
    let state = devices::switch(app, &decrypted(app, plug)?, action)
        .await
        .map_err(|_| ApiError::unavailable("Failed to communicate with device"))?;
    let mut changes = json!({"last_checked":now()});
    if let Some(state) = state {
        changes["last_state"] = json!(state);
        changes["auto_off_executed"] = json!(false);
        if automatic && state == "OFF" && plug["auto_off_persistent"] != true {
            changes["auto_off"] = json!(false);
        }
    }
    let mut tx = app.db.begin().await?;
    if !automatic && plug["auto_off_pending"] == true {
        automation::cancel(&mut tx, pid).await?;
    }
    tx.update(PLUGS, pid, changes).await?;
    tx.commit().await?;
    if let Some(state) = state {
        app.publish(json!({"type":"smart_plug_state","plug_id":pid,"plug_name":plug["name"],"printer_id":plug["printer_id"],"state":state.to_ascii_lowercase()})).await?;
        if let Some(printer) = plug["printer_id"].as_i64()
            && !script(plug)
        {
            if state == "OFF" {
                let mut status = app.status(printer).await?;
                status["connected"] = json!(false);
                status["state"] = json!("OFFLINE");
                for key in [
                    "current_print",
                    "filename",
                    "progress",
                    "remaining_time",
                    "temperatures",
                ] {
                    status[key] = Value::Null;
                }
                let mut tx = app.db.begin().await?;
                tx.store_status(printer, &status, true).await?;
                tx.commit().await?;
            }
            for linked in app
                .db
                .find(
                    PLUGS,
                    json!({"printer_id":printer,"plug_type":"homeassistant","enabled":true}),
                )
                .await?
            {
                if script(&linked)
                    && linked[if state == "ON" { "auto_on" } else { "auto_off" }] == true
                    && devices::switch(app, &linked, "on").await.is_err()
                {
                    tracing::warn!(plug_id = pid, "Linked Home Assistant script failed");
                }
            }
        }
    }
    Ok(())
}
