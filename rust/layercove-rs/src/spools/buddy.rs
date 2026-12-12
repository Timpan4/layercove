use super::*;
use chrono::{DateTime, NaiveDateTime};

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.post("/spoolbuddy/devices/register", register);
    r.get("/spoolbuddy/devices", devices);
    r.delete("/spoolbuddy/devices/{device_id}", unregister);
    r.post("/spoolbuddy/devices/{device_id}/heartbeat", heartbeat);
    r.post("/spoolbuddy/devices/{device_id}/calibration/tare", tare);
    r.post(
        "/spoolbuddy/devices/{device_id}/calibration/set-tare",
        set_tare,
    );
    r.post(
        "/spoolbuddy/devices/{device_id}/calibration/set-factor",
        set_factor,
    );
    r.get("/spoolbuddy/devices/{device_id}/calibration", calibration);
    r.get("/spoolbuddy/devices/{device_id}/display", display);
    r.put("/spoolbuddy/devices/{device_id}/display", set_display);
    r.post("/spoolbuddy/devices/{device_id}/system/config", config);
    r.post("/spoolbuddy/devices/{device_id}/system/command", command);
    r.post(
        "/spoolbuddy/devices/{device_id}/system/command-result",
        command_result,
    );
    r.post("/spoolbuddy/diagnostics/{device_id}/run", run);
    r.get("/spoolbuddy/diagnostics/{device_id}/result", result);
    r.post("/spoolbuddy/diagnostics/{device_id}/result", report);
    r.post("/spoolbuddy/scale/reading", reading);
    r.post("/spoolbuddy/scale/update-spool-weight", weigh);
}

const META: &[(&str, usize)] = &[
    ("device_id", 50),
    ("hostname", 100),
    ("ip_address", 45),
    ("firmware_version", 20),
    ("nfc_reader_type", 20),
    ("nfc_connection", 20),
    ("backend_url", 255),
];
const CALIBRATION: &[&str] = &["tare_offset", "calibration_factor"];
const DIAGNOSTICS: [&str; 3] = ["scale", "nfc", "read_tag"];

fn missing() -> ApiError {
    ApiError::not_found("Device not registered")
}

pub(super) fn online(row: &Value) -> bool {
    let t = string(&row["last_seen"]);
    let seen = DateTime::parse_from_rfc3339(t)
        .map(|d| d.to_utc())
        .or_else(|_| {
            NaiveDateTime::parse_from_str(&t.replace('T', " "), "%Y-%m-%d %H:%M:%S%.f")
                .map(|d| d.and_utc())
        });
    seen.is_ok_and(|d| Utc::now() - d < chrono::Duration::seconds(30))
}

pub(super) async fn device(app: &App, key: &str) -> ApiResult<Value> {
    app.db
        .one(DEVICES, json!({"device_id":key}))
        .await?
        .ok_or_else(missing)
}
pub(super) async fn locked(tx: &mut Tx, key: &str) -> ApiResult<Value> {
    tx.one(DEVICES, json!({"device_id":key}))
        .await?
        .ok_or_else(missing)
}
pub(super) async fn save(app: &App, key: &str, changes: Value) -> ApiResult<Value> {
    let mut tx = app.db.begin().await?;
    let row = locked(&mut tx, key).await?;
    let saved = tx.update(DEVICES, id(&row)?, changes).await?;
    tx.commit().await?;
    Ok(saved)
}

const BINDINGS: &str = "app_metadata";

fn denied() -> ApiError {
    ApiError::forbidden("A kiosk key bound to this station is required")
}

fn binding(device: &str) -> Value {
    json!({"key":format!("spoolbuddy.station.{device}")})
}

async fn credential(app: &App, kid: i64) -> ApiResult<String> {
    let key = app.db.get("api_keys", kid).await?;
    if key["enabled"] != true || !crate::auth::is_kiosk(app, &key).await? {
        return Err(denied());
    }
    Ok(format!(
        "spoolbuddy.key.{}",
        crate::auth::key_fingerprint(&key)?
    ))
}

async fn bind(tx: &mut Tx, device: &str, value: &str) -> ApiResult<()> {
    let filter = binding(device);
    if let Some(other) = tx.one(BINDINGS, json!({"value":value})).await?
        && other["key"] != filter["key"]
    {
        return Err(denied());
    }
    tx.upsert(BINDINGS, filter, json!({"value":value})).await?;
    Ok(())
}

/// Explicit administrator migration. An existing station can never be claimed
/// simply by sending its device ID in a registration request.
pub async fn bind_station(app: &App, device_id: &str, key_id: i64) -> ApiResult<()> {
    crate::auth::reload_actor(app, None, Some(key_id))
        .await?
        .require(UPDATE)?;
    let value = credential(app, key_id).await?;
    let mut tx = app.db.begin().await?;
    locked(&mut tx, device_id).await?;
    bind(&mut tx, device_id, &value).await?;
    tx.commit().await
}

async fn verify(tx: &mut Tx, device: &str, value: &str) -> ApiResult<()> {
    if !tx
        .one(BINDINGS, binding(device))
        .await?
        .is_some_and(|r| r["value"] == value)
    {
        return Err(denied());
    }
    Ok(())
}

pub(super) async fn station(app: &App, actor: &Actor, device: &str) -> ApiResult<(Tx, Value)> {
    let value = credential(app, actor.api_key_id.ok_or_else(denied)?).await?;
    let mut tx = app.db.begin().await?;
    let row = locked(&mut tx, device).await?;
    verify(&mut tx, device, &value).await?;
    Ok((tx, row))
}

// Browser operators keep their existing inventory permissions. Kiosks can
// address only their own station, including on the operator-facing routes.
pub(super) async fn operator(app: &App, actor: &Actor, device: &str) -> ApiResult<()> {
    if let Some(kid) = actor.api_key_id {
        let key = app.db.get("api_keys", kid).await?;
        if crate::auth::is_kiosk(app, &key).await? {
            let (tx, _) = station(app, actor, device).await?;
            tx.commit().await?;
        }
    }
    Ok(())
}

fn response(row: &Value) -> Value {
    let mut out = fields(
        row,
        &[
            "id",
            "device_id",
            "hostname",
            "ip_address",
            "firmware_version",
            "has_nfc",
            "has_scale",
            "tare_offset",
            "calibration_factor",
            "nfc_reader_type",
            "nfc_connection",
            "backend_url",
            "display_brightness",
            "display_blank_timeout",
            "has_backlight",
            "last_calibrated_at",
            "last_seen",
            "pending_command",
            "nfc_ok",
            "scale_ok",
            "uptime_s",
            "update_status",
            "update_message",
            "created_at",
            "updated_at",
        ],
    );
    out["online"] = json!(online(row));
    out["ssh_public_key"] = Value::Null;
    out["system_stats"] = serde_json::from_str(string(&row["system_stats"])).unwrap_or(Value::Null);
    out
}
fn validate_url(url: &str) -> ApiResult<()> {
    if !url::Url::parse(url).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && u.has_host()
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
    }) {
        return Err(ApiError::bad(
            "backend_url must be a full HTTP or HTTPS URL without credentials",
        ));
    }
    Ok(())
}

async fn publish_online(app: &App, row: &Value) -> ApiResult<()> {
    app.publish(
        json!({"type":"spoolbuddy_online","device_id":row["device_id"],"hostname":row["hostname"]}),
    )
    .await
}

async fn register(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, META)?;
    let key = required(&v, "device_id")?;
    let mut changes = json!({"hostname":required(&v,"hostname")?,"ip_address":required(&v,"ip_address")?,
        "firmware_version":v["firmware_version"],"nfc_reader_type":v["nfc_reader_type"],"nfc_connection":v["nfc_connection"],
        "has_nfc":boolean(&v,"has_nfc",true)?,"has_scale":boolean(&v,"has_scale",true)?,"has_backlight":boolean(&v,"has_backlight",false)?,
        "last_seen":now()});
    if let Some(url) = nonempty(string(&v["backend_url"]).trim()) {
        validate_url(url)?;
        changes["backend_url"] = json!(url);
    }
    let tare = v
        .get("tare_offset")
        .map(int32)
        .transpose()?
        .unwrap_or_default();
    let factor = match v.get("calibration_factor") {
        Some(x) => bounded(x, -f64::MAX, f64::MAX)?,
        None => 1.0,
    };
    let value = credential(&app, actor.api_key_id.ok_or_else(denied)?).await?;
    let mut tx = app.db.begin().await?;
    let row = if let Some(row) = tx.one(DEVICES, json!({"device_id":key})).await? {
        verify(&mut tx, key, &value).await?;
        tx.update(DEVICES, id(&row)?, changes).await?
    } else {
        bind(&mut tx, key, &value).await?;
        changes["device_id"] = json!(key);
        changes["tare_offset"] = json!(tare);
        changes["calibration_factor"] = json!(factor);
        tx.insert(DEVICES, changes).await?
    };
    tx.set_setting(
        &format!("_spools:online:{key}"),
        &Utc::now().timestamp().to_string(),
    )
    .await?;
    tx.commit().await?;
    publish_online(&app, &row).await?;
    let mut out = response(&row);
    out["ssh_public_key"] = json!(updates::public_key(&app).await.ok());
    Ok(Json(out))
}

async fn devices(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require(READ)?;
    let mut rows = app.db.list(DEVICES).await?;
    if let Some(kid) = actor.api_key_id {
        let key = app.db.get("api_keys", kid).await?;
        if crate::auth::is_kiosk(&app, &key).await? {
            let value = credential(&app, kid).await?;
            let marker = app
                .db
                .one(BINDINGS, json!({"value":value}))
                .await?
                .ok_or_else(denied)?;
            rows.retain(|row| binding(string(&row["device_id"]))["key"] == marker["key"]);
        }
    }
    rows.sort_by(|a, b| string(&a["hostname"]).cmp(string(&b["hostname"])));
    Ok(Json(Value::Array(rows.iter().map(response).collect())))
}

async fn unregister(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    actor.require("inventory:delete")?;
    operator(&app, &actor, &key).await?;
    let mut tx = app.db.begin().await?;
    let row = locked(&mut tx, &key).await?;
    tx.delete(DEVICES, id(&row)?).await?;
    tx.delete_where(BINDINGS, binding(&key)).await?;
    for name in DIAGNOSTICS.into_iter().chain(["online"]) {
        tx.delete_where("settings", json!({"key":format!("_spools:{name}:{key}")}))
            .await?;
    }
    tx.commit().await?;
    app.publish(json!({"type":"spoolbuddy_unregistered","device_id":key}))
        .await?;
    Ok(Json(json!({"status":"deleted","device_id":key})))
}

async fn heartbeat(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, META)?;
    let mut changes = json!({"last_seen":now(),"nfc_ok":boolean(&v,"nfc_ok",false)?,"scale_ok":boolean(&v,"scale_ok",false)?,
        "uptime_s":v.get("uptime_s").map(int32).transpose()?.unwrap_or_default()});
    for field in [
        "firmware_version",
        "ip_address",
        "nfc_reader_type",
        "nfc_connection",
        "backend_url",
    ] {
        if let Some(value) = nonempty(string(&v[field]).trim()) {
            if field == "backend_url" {
                validate_url(value)?;
            }
            changes[field] = json!(value);
        }
    }
    if !v["system_stats"].is_null() {
        let stats = v["system_stats"].to_string();
        if !v["system_stats"].is_object() || stats.len() > 4096 {
            return Err(ApiError::invalid(
                "system_stats must be an object of at most 4096 bytes",
            ));
        }
        changes["system_stats"] = json!(stats);
    }
    let (mut tx, row) = station(&app, &actor, &key).await?;
    let mut reply = fields(
        &row,
        &[
            "pending_command",
            "tare_offset",
            "calibration_factor",
            "display_brightness",
            "display_blank_timeout",
        ],
    );
    reply["pending_write_payload"] = Value::Null;
    reply["pending_system_payload"] = Value::Null;
    match string(&row["pending_command"]) {
        "write_tag" if !row["pending_write_payload"].is_null() => {
            reply["pending_write_payload"] =
                serde_json::from_str(string(&row["pending_write_payload"]))?
        }
        "apply_system_config" if !row["pending_system_payload"].is_null() => {
            reply["pending_system_payload"] =
                serde_json::from_str(&app.decrypt(string(&row["pending_system_payload"]))?)?
        }
        cmd if cmd.starts_with("run_") && cmd.ends_with("_diag") => {}
        _ => changes["pending_command"] = Value::Null,
    }
    tx.update(DEVICES, id(&row)?, changes).await?;
    let clock = format!("_spools:online:{key}");
    let last = tx
        .setting(&clock)
        .await?
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or_default();
    let t = Utc::now().timestamp();
    let publish = !online(&row) || t.saturating_sub(last) >= 10;
    if publish {
        tx.set_setting(&clock, &t.to_string()).await?;
    }
    tx.commit().await?;
    if publish {
        publish_online(&app, &row).await?;
    }
    reply["ssh_public_key"] = json!(updates::public_key(&app).await.ok());
    Ok(Json(reply))
}

pub(super) async fn watchdog(app: &App) -> ApiResult<()> {
    for device in app.db.list(DEVICES).await? {
        if !device["last_seen"].is_null()
            && !online(&device)
            && app
                .db
                .update_where(
                    DEVICES,
                    fields(&device, &["id", "last_seen"]),
                    json!({"last_seen":null}),
                )
                .await?
                == 1
        {
            app.publish(json!({"type":"spoolbuddy_offline","device_id":device["device_id"]}))
                .await?;
        }
    }
    Ok(())
}

async fn tare(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    actor.require(UPDATE)?;
    operator(&app, &actor, &key).await?;
    queue(&app, &key, "tare", json!({}), false).await?;
    Ok(Json(json!({"status":"ok","message":"Tare command queued"})))
}
async fn set_tare(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    operator(&app, &actor, &key).await?;
    let row = save(
        &app,
        &key,
        json!({"tare_offset":int32(&v["tare_offset"])?,"last_calibrated_at":now()}),
    )
    .await?;
    Ok(Json(fields(&row, CALIBRATION)))
}
async fn set_factor(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    operator(&app, &actor, &key).await?;
    let raw = int32(&v["raw_adc"])?;
    let grams = bounded(&v["known_weight_grams"], f64::MIN_POSITIVE, f64::MAX)?;
    let mut tx = app.db.begin().await?;
    let row = locked(&mut tx, &key).await?;
    let tare = int32(if v["tare_raw_adc"].is_null() {
        &row["tare_offset"]
    } else {
        &v["tare_raw_adc"]
    })?;
    if raw == tare {
        return Err(ApiError::bad(
            "Raw ADC value equals tare offset. Place weight on scale",
        ));
    }
    let factor = grams / (f64::from(raw) - f64::from(tare));
    let out = json!({"tare_offset":tare,"calibration_factor":factor,"last_calibrated_at":now()});
    tx.update(DEVICES, id(&row)?, out.clone()).await?;
    tx.commit().await?;
    Ok(Json(fields(&out, CALIBRATION)))
}
async fn calibration(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    actor.require(READ)?;
    operator(&app, &actor, &key).await?;
    Ok(Json(fields(&device(&app, &key).await?, CALIBRATION)))
}
async fn display(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    actor.require(UPDATE)?;
    operator(&app, &actor, &key).await?;
    let row = device(&app, &key).await?;
    Ok(Json(
        json!({"brightness":row["display_brightness"],"blank_timeout":row["display_blank_timeout"]}),
    ))
}
async fn set_display(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    operator(&app, &actor, &key).await?;
    let brightness = int32(&v["brightness"])?;
    let timeout = int32(&v["blank_timeout"])?;
    if !(0..=100).contains(&brightness) || timeout < 0 {
        return Err(ApiError::invalid("Invalid display settings"));
    }
    save(
        &app,
        &key,
        json!({"display_brightness":brightness,"display_blank_timeout":timeout}),
    )
    .await?;
    Ok(Json(
        json!({"status":"ok","brightness":brightness,"blank_timeout":timeout}),
    ))
}

pub(super) async fn queue(
    app: &App,
    key: &str,
    cmd: &str,
    mut fields: Value,
    require_online: bool,
) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let row = locked(&mut tx, key).await?;
    if require_online && !online(&row) {
        return Err(ApiError::conflict("Device is offline"));
    }
    if !row["pending_command"].is_null() {
        return Err(ApiError::conflict("Device has a pending command"));
    }
    if let Some(name) = cmd
        .strip_prefix("run_")
        .and_then(|s| s.strip_suffix("_diag"))
    {
        tx.delete_where("settings", json!({"key":format!("_spools:{name}:{key}")}))
            .await?;
    }
    fields["pending_command"] = json!(cmd);
    tx.update(DEVICES, id(&row)?, fields).await?;
    tx.commit().await
}

async fn config(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    operator(&app, &actor, &key).await?;
    validate_text(&v, &[("backend_url", 255), ("api_key", 255)])?;
    let url = required(&v, "backend_url")?.trim();
    validate_url(url)?;
    let mut payload = json!({"backend_url":url});
    if let Some(token) = nonempty(string(&v["api_key"]).trim()) {
        payload["api_key"] = json!(token);
    }
    queue(
        &app,
        &key,
        "apply_system_config",
        json!({"pending_system_payload":app.encrypt(&payload.to_string())?}),
        false,
    )
    .await?;
    Ok(Json(
        json!({"status":"queued","message":"System config update queued"}),
    ))
}

async fn command(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    operator(&app, &actor, &key).await?;
    let cmd = required(&v, "command")?;
    if !matches!(
        cmd,
        "reboot" | "shutdown" | "restart_daemon" | "restart_browser"
    ) {
        return Err(ApiError::bad(
            "Invalid command. Must be one of: reboot, restart_browser, restart_daemon, shutdown",
        ));
    }
    queue(&app, &key, cmd, json!({}), true).await?;
    Ok(Json(json!({"status":"queued","command":cmd})))
}

async fn command_result(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, &[("command", 50), ("message", 500)])?;
    let cmd = required(&v, "command")?;
    if !v["success"].is_boolean() {
        return Err(ApiError::invalid("Expected boolean success"));
    }
    let (mut tx, row) = station(&app, &actor, &key).await?;
    if row["pending_command"].is_null() {
        return Ok(Json(json!({"status":"ok","message":"No pending command"})));
    }
    if row["pending_command"] != cmd || cmd == "write_tag" || cmd.starts_with("run_") {
        return Err(ApiError::conflict("Command mismatch"));
    }
    tx.update(
        DEVICES,
        id(&row)?,
        json!({"pending_command":null,"pending_system_payload":null}),
    )
    .await?;
    tx.commit().await?;
    ok()
}

#[derive(Deserialize)]
struct Diagnostic {
    diagnostic: String,
}
fn diagnostic(name: &str) -> ApiResult<&str> {
    if !DIAGNOSTICS.contains(&name) {
        return Err(ApiError::bad(
            "Unknown diagnostic. Must be 'scale', 'nfc', or 'read_tag'",
        ));
    }
    Ok(name)
}
async fn run(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Query(q): Query<Diagnostic>,
) -> Reply {
    actor.require(READ)?;
    operator(&app, &actor, &key).await?;
    let name = diagnostic(&q.diagnostic)?;
    queue(&app, &key, &format!("run_{name}_diag"), json!({}), false).await?;
    Ok(Json(
        json!({"status":"queued","diagnostic":name,"message":format!("Diagnostic '{name}' queued for device")}),
    ))
}
async fn result(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Query(q): Query<Diagnostic>,
) -> Reply {
    actor.require(READ)?;
    operator(&app, &actor, &key).await?;
    let name = diagnostic(&q.diagnostic)?;
    device(&app, &key).await?;
    let result = app
        .db
        .setting(&format!("_spools:{name}:{key}"))
        .await?
        .ok_or_else(|| {
            ApiError::not_found(format!("No {name} diagnostic results available yet"))
        })?;
    Ok(Json(serde_json::from_str(&result)?))
}
async fn report(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, &[("diagnostic", 50), ("output", 10_000)])?;
    let name = diagnostic(required(&v, "diagnostic")?)?;
    if !v["output"].is_string()
        || !v["success"].is_boolean()
        || !(-255..=255).contains(&int32(&v["exit_code"])?)
    {
        return Err(ApiError::invalid("Invalid diagnostic result"));
    }
    let (mut tx, row) = station(&app, &actor, &key).await?;
    if row["pending_command"] == format!("run_{name}_diag") {
        tx.update(DEVICES, id(&row)?, json!({"pending_command":null}))
            .await?;
    }
    let out = fields(&v, &["diagnostic", "success", "output", "exit_code"]);
    tx.set_setting(&format!("_spools:{name}:{key}"), &out.to_string())
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"ok","message":"Diagnostic result recorded"}),
    ))
}

async fn reading(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, &[("device_id", 50)])?;
    station(&app, &actor, required(&v, "device_id")?)
        .await?
        .0
        .commit()
        .await?;
    let grams = bounded(&v["weight_grams"], -f64::MAX, f64::MAX)?;
    if !v["raw_adc"].is_null() {
        int32(&v["raw_adc"])?;
    }
    app.publish(json!({"type":"spoolbuddy_weight","device_id":required(&v,"device_id")?,"weight_grams":grams,"stable":boolean(&v,"stable",false)?,"raw_adc":v["raw_adc"]})).await?;
    ok()
}

async fn weigh(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    let spool = input_id(&v["spool_id"])?;
    let grams = bounded(&v["weight_grams"], 0.0, 100_000.0)?;
    if let Some(sm) = Spoolman::optional(&app).await? {
        return Ok(Json(sm.weigh(spool, grams, true).await?));
    }
    let mut tx = app.db.begin().await?;
    let row = tx.get("spool", spool).await?;
    let net = (grams - number(&row["core_weight"]).unwrap_or(250.)).max(0.);
    let used = (number(&row["label_weight"]).unwrap_or(1000.) - net).max(0.);
    // The relational column stores whole grams, the consumption calculation retains fractions.
    tx.update("spool",spool,json!({"weight_used":used,"last_scale_weight":grams.round() as i32,"last_weighed_at":now()})).await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"ok","weight_used":used})))
}
