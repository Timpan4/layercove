use super::*;
use std::net::IpAddr;
use url::{Host, Url};

const CONFIG: &str = "moonraker_printer_configs";
const COMMON: &[&str] = &[
    "name",
    "ip_address",
    "access_code",
    "model",
    "location",
    "network_site_id",
    "network_site_lan_ip",
    "auto_archive",
    "external_camera_url",
    "external_camera_type",
    "external_camera_enabled",
    "external_camera_snapshot_url",
    "camera_rotation",
];
const PUBLIC: &[&str] = &[
    "id",
    "name",
    "provider",
    "serial_number",
    "ip_address",
    "model",
    "location",
    "network_site_id",
    "network_site_lan_ip",
    "auto_archive",
    "external_camera_url",
    "external_camera_type",
    "external_camera_enabled",
    "external_camera_snapshot_url",
    "camera_rotation",
    "is_active",
    "nozzle_count",
    "print_hours_offset",
    "plate_detection_enabled",
    "created_at",
    "updated_at",
];
const CONFIG_PUBLIC: &[&str] = &[
    "base_url",
    "websocket_url_override",
    "tls_verify",
    "spoolman_accounting_owner",
    "spoolman_spool_id",
];

fn capabilities(p: &Value) -> Value {
    let b = p["provider"] == "bambu";
    let camera = p["external_camera_enabled"] == true
        && ["external_camera_type", "external_camera_url"]
            .iter()
            .all(|k| p[k].as_str().is_some_and(|s| !s.is_empty()));
    json!({"upload_3mf":b,"upload_gcode":!b,"start_print":true,"pause":true,"resume":true,"cancel":true,
       "emergency_stop":!b,"camera":b||camera,"bed_temperature":b,"extruder_temperature":b,"chamber_temperature":b,
       "ams":b,"plate_selection":b,"speed_control":b,"firmware_information":b,"object_cancellation":b})
}
fn serialize(
    app: &App,
    p: &Value,
    config: Option<&Value>,
    site: Option<&Value>,
    owner: Option<&Value>,
    secret: bool,
) -> ApiResult<Value> {
    let mut result = fields(p, PUBLIC);
    result["owner_id"] = owner.map_or(Value::Null, |v| v["user_id"].clone());
    result["network_site"] =
        site.map_or(Value::Null, |v| fields(v, &["id", "name", "site_number"]));
    result["capabilities"] = capabilities(p);
    result["moonraker_config"] = Value::Null;
    if p["provider"] == "moonraker" {
        if let Some(c) = config {
            let mut view = fields(c, CONFIG_PUBLIC);
            view["api_key_configured"] = json!(!c["api_key_ciphertext"].is_null());
            view["authorization_configured"] = json!(!c["authorization_ciphertext"].is_null());
            result["moonraker_config"] = view;
        }
    } else if secret && let Some(code) = p["access_code"].as_str() {
        result["access_code"] = json!(app.decrypt(code)?);
    }
    let mut roi = json!({});
    for (name, default) in [("x", 0.15), ("y", 0.35), ("w", 0.7), ("h", 0.55)] {
        let field = format!("plate_detection_roi_{name}");
        roi[name] = json!(p[field].as_f64().unwrap_or(default));
    }
    result["plate_detection_roi"] = if ["x", "y", "w", "h"]
        .iter()
        .any(|k| !p[format!("plate_detection_roi_{k}")].is_null())
    {
        roi
    } else {
        Value::Null
    };
    Ok(result)
}
fn privileged(actor: &Actor) -> bool {
    actor.api_key_id.is_none()
        && (!actor.auth_enabled || (actor.user_id.is_some() && actor.has("printers:update")))
}
async fn one(app: &App, p: Value, secret: bool) -> Reply {
    let key = json!({"printer_id":id(&p)?});
    let config = if p["provider"] == "moonraker" {
        app.db.one(CONFIG, key.clone()).await?
    } else {
        None
    };
    let owner = app.db.one("printer_owners", key).await?;
    let site = if let Some(site) = p["network_site_id"].as_i64() {
        Some(app.db.get("network_sites", site).await?)
    } else {
        None
    };
    Ok(Json(serialize(
        app,
        &p,
        config.as_ref(),
        site.as_ref(),
        owner.as_ref(),
        secret,
    )?))
}
pub(super) async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    one(
        &app,
        checked(&app, &actor, key, "printers:read").await?,
        privileged(&actor),
    )
    .await
}
fn index(rows: Vec<Value>, key: &str) -> HashMap<i64, Value> {
    rows.into_iter()
        .filter_map(|row| Some((row[key].as_i64()?, row)))
        .collect()
}
pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("printers:read")?;
    let mut printers = app.db.list("printers").await?;
    printers.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let configs = index(app.db.list(CONFIG).await?, "printer_id");
    let owners = index(app.db.list("printer_owners").await?, "printer_id");
    let sites = index(app.db.list("network_sites").await?, "id");
    let mut out = Vec::new();
    for p in printers {
        let key = id(&p)?;
        if actor.printer(key).is_err() {
            continue;
        }
        let site = p["network_site_id"].as_i64().and_then(|id| sites.get(&id));
        out.push(serialize(
            &app,
            &p,
            configs.get(&key),
            site,
            owners.get(&key),
            privileged(&actor),
        )?);
    }
    Ok(Json(Value::Array(out)))
}

fn validate_host(host: &str) -> ApiResult<()> {
    if host.len() > 253
        || !host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(ApiError::invalid("Invalid ip_address"));
    }
    Ok(())
}
fn serial(v: &Value) -> ApiResult<String> {
    let value = string(v, "serial_number", 50)?.trim().to_uppercase();
    if value.is_empty() || value.contains(['#', '+', '/']) || value.chars().any(char::is_control) {
        return Err(ApiError::invalid("Invalid serial_number"));
    }
    Ok(value)
}
fn connection_code(app: &App, input: &Value) -> ApiResult<Value> {
    let raw = string(input, "access_code", 20)?;
    if raw.is_empty() {
        return Err(ApiError::invalid("Invalid access_code"));
    }
    Ok(json!(app.encrypt(raw)?))
}
fn changes(app: &App, input: &Value, creating: bool) -> ApiResult<Value> {
    if !input.is_object() {
        return Err(ApiError::invalid("Expected printer details"));
    }
    let mut out = fields(input, COMMON);
    if (creating || input.get("name").is_some()) && string(input, "name", 100)?.trim().is_empty() {
        return Err(ApiError::invalid("Invalid name"));
    }
    for (key, max) in [
        ("model", 50),
        ("location", 100),
        ("external_camera_type", 20),
        ("external_camera_url", 500),
        ("external_camera_snapshot_url", 500),
        ("network_site_lan_ip", 15),
    ] {
        if !input[key].is_null() {
            string(input, key, max)?;
        }
    }
    if let Some(host) = input.get("ip_address").filter(|h| !h.is_null()) {
        validate_host(
            host.as_str()
                .ok_or_else(|| ApiError::invalid("Invalid ip_address"))?,
        )?;
    }
    if !input["access_code"].is_null() {
        out["access_code"] = connection_code(app, input)?;
    }
    for key in [
        "is_active",
        "auto_archive",
        "external_camera_enabled",
        "plate_detection_enabled",
        "assign_unowned_prints",
    ] {
        if let Some(v) = input.get(key) {
            if !v.is_boolean() {
                return Err(ApiError::invalid(format!("Invalid {key}")));
            }
            if !creating && key != "assign_unowned_prints" {
                out[key] = v.clone();
            }
        }
    }
    if input.get("camera_rotation").is_some()
        && !matches!(input["camera_rotation"].as_i64(), Some(0 | 90 | 180 | 270))
    {
        return Err(ApiError::invalid("Invalid camera_rotation"));
    }
    if !creating {
        if let Some(v) = input.get("print_hours_offset") {
            if !v.is_number() {
                return Err(ApiError::invalid("Invalid print_hours_offset"));
            }
            out["print_hours_offset"] = v.clone();
        }
        if let Some(roi) = input.get("plate_detection_roi") {
            for name in ["x", "y", "w", "h"] {
                if !roi.is_null() && !roi[name].as_f64().is_some_and(|v| (0.0..=1.0).contains(&v)) {
                    return Err(ApiError::invalid("Invalid plate_detection_roi"));
                }
                out[format!("plate_detection_roi_{name}")] = roi[name].clone();
            }
        }
    }
    Ok(out)
}

fn provider_url(value: &Value, ws: bool) -> ApiResult<Url> {
    let invalid = || ApiError::invalid("Invalid Moonraker URL");
    let raw = value
        .as_str()
        .filter(|s| s.len() <= 500 && !s.contains('\\') && !s.chars().any(char::is_control))
        .ok_or_else(invalid)?
        .trim();
    let url = Url::parse(raw).map_err(|_| invalid())?;
    let (_, authority) = raw.split_once("://").ok_or_else(invalid)?;
    let (host, path) = authority.split_once('/').unwrap_or((authority, ""));
    if host.is_empty() || host.contains('@') || (!ws && !path.is_empty()) {
        return Err(invalid());
    }
    if !matches!(
        (ws, url.scheme()),
        (true, "ws" | "wss") | (false, "http" | "https")
    ) || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || (!ws && url.path() != "/")
        || url.port() == Some(0)
    {
        return Err(invalid());
    }
    let ip = match url.host().ok_or_else(invalid)? {
        Host::Ipv4(v) => Some(IpAddr::V4(v)),
        Host::Ipv6(v) => Some(IpAddr::V6(v).to_canonical()),
        Host::Domain(_) => None,
    };
    if let Some(address) = ip
        && (address.is_loopback()
            || address.is_multicast()
            || address.is_unspecified()
            || match address {
                IpAddr::V4(v) => v.is_link_local() || v.octets() == [100, 100, 100, 200],
                IpAddr::V6(v) => {
                    v.is_unicast_link_local()
                        || v.segments() == [0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254]
                }
            })
    {
        return Err(invalid());
    }
    Ok(url)
}
fn normalized(mut url: Url, generated: Option<&str>) -> ApiResult<Value> {
    if let Some(host) = generated {
        url.set_host(Some(host))
            .map_err(|_| ApiError::invalid("Invalid network site host"))?;
    }
    Ok(json!(url.as_str().trim_end_matches('/')))
}
fn moon_config(
    app: &App,
    actor: &Actor,
    input: &Value,
    old: Option<&Value>,
    generated: Option<&str>,
) -> ApiResult<Value> {
    let base = provider_url(&input["base_url"], false)?;
    let mut result = old
        .map(|v| {
            fields(
                v,
                &[
                    "base_url",
                    "api_key_ciphertext",
                    "authorization_ciphertext",
                    "tls_verify",
                    "websocket_url_override",
                    "spoolman_accounting_owner",
                    "spoolman_spool_id",
                ],
            )
        })
        .unwrap_or_else(|| json!({"tls_verify":true,"spoolman_accounting_owner":"moonraker"}));
    let url = normalized(base.clone(), generated)?;
    if old.is_some() && result["base_url"] != url {
        for field in [
            "api_key_ciphertext",
            "authorization_ciphertext",
            "websocket_url_override",
        ] {
            result[field] = Value::Null;
        }
    }
    result["base_url"] = url;
    if let Some(ws) = input.get("websocket_url_override") {
        result["websocket_url_override"] = if ws.is_null() {
            Value::Null
        } else {
            let socket = provider_url(ws, true)?;
            if socket.host() != base.host()
                || socket.port_or_known_default() != base.port_or_known_default()
                || (base.scheme() == "https" && socket.scheme() != "wss")
            {
                return Err(ApiError::invalid(
                    "WebSocket must use the Moonraker host, port and security",
                ));
            }
            normalized(socket, generated)?
        };
    }
    if let Some(tls) = input.get("tls_verify") {
        if !tls.is_boolean() {
            return Err(ApiError::invalid("Invalid tls_verify"));
        }
        result["tls_verify"] = tls.clone();
    }
    if !input["api_key"].is_null() && !input["authorization"].is_null() {
        return Err(ApiError::invalid(
            "Select a single Moonraker authentication method",
        ));
    }
    for (key, other) in [("api_key", "authorization"), ("authorization", "api_key")] {
        if let Some(v) = input.get(key) {
            let column = format!("{key}_ciphertext");
            if v.is_null() {
                result[column] = Value::Null;
            } else {
                let secret = string(input, key, 1000)?;
                if secret.is_empty() || secret.chars().any(char::is_control) {
                    return Err(ApiError::invalid("Invalid Moonraker credential"));
                }
                let encrypted = app.encrypt(secret)?;
                if encrypted.len() > 1000 {
                    return Err(ApiError::invalid("Moonraker credential is too long"));
                }
                result[column] = json!(encrypted);
                result[format!("{other}_ciphertext")] = Value::Null;
            }
        }
    }
    for key in ["spoolman_accounting_owner", "spoolman_spool_id"] {
        if let Some(v) = input.get(key) {
            if old.is_none() || result[key] != *v {
                actor.require("inventory:read")?;
                actor.require("inventory:update")?;
            }
            result[key] = v.clone();
        }
    }
    let spool = &result["spoolman_spool_id"];
    match result["spoolman_accounting_owner"].as_str() {
        Some("layercove") if spool.as_i64().is_some_and(|id| id > 0) => {}
        Some("moonraker") if spool.is_null() => {}
        _ => {
            return Err(ApiError::invalid(
                "Invalid Spoolman accounting owner and spool selection",
            ));
        }
    }
    Ok(result)
}
pub(super) async fn spool(app: &App, key: i64) -> ApiResult<Value> {
    let base = app
        .db
        .setting("spoolman_url")
        .await?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::conflict("Connect Spoolman before selecting a spool"))?;
    let remote = crate::spools::Spoolman::at(&base).await?;
    let missing = || ApiError::bad("Selected Spoolman spool was not found");
    let mut response = remote
        .http
        .get(format!("{}/api/v1/spool/{key}", remote.base))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| missing())?;
    if !response.status().is_success() {
        return Err(missing());
    }
    let mut body = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(|_| missing())? {
        if bytes.len() > 1024 * 1024 - body.len() {
            return Err(missing());
        }
        body.extend_from_slice(&bytes);
    }
    let value: Value = serde_json::from_slice(&body).map_err(|_| missing())?;
    if value["id"] != key {
        return Err(missing());
    }
    Ok(value)
}
async fn site_host(tx: &mut Tx, data: &Value, creating: bool) -> ApiResult<Option<String>> {
    match (&data["network_site_id"], &data["network_site_lan_ip"]) {
        (Value::Null, Value::Null) => Ok(None),
        (Value::Null, _) | (_, Value::Null) => Err(ApiError::new(
            if creating { 422 } else { 400 },
            "Network site and LAN IP must be provided together",
        )),
        (v, lan) => {
            let key = v
                .as_i64()
                .filter(|v| *v > 0)
                .ok_or_else(|| ApiError::invalid("Invalid network_site_id"))?;
            let site = tx
                .one("network_sites", json!({"id":key}))
                .await?
                .ok_or_else(|| ApiError::bad("Network site not found"))?;
            sites::host(&site, lan).map(Some)
        }
    }
}
async fn duplicate(tx: &mut Tx, printer: &Value) -> ApiResult<()> {
    if printer["provider"] == "bambu"
        && tx
            .one(
                "printers",
                json!({"serial_number":printer["serial_number"]}),
            )
            .await?
            .is_some()
    {
        return Err(ApiError::bad(
            "Printer with this serial number already exists",
        ));
    }
    Ok(())
}
async fn test(app: &App, printer: &Value) -> ApiResult<Value> {
    if printer["provider"] == "bambu" {
        crate::bambu::execute(app, printer, "test-connection", &json!({})).await
    } else {
        crate::klipper::execute(app, printer, "test-connection", &json!({})).await
    }
}
pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("printers:create")?;
    let mut p = changes(&app, &input, true)?;
    let is_bambu = match input.get("provider").map(Value::as_str) {
        None | Some(Some("bambu")) => true,
        Some(Some("moonraker")) => false,
        _ => return Err(ApiError::invalid("Invalid printer provider")),
    };
    if is_bambu {
        if !input["moonraker_config"].is_null()
            || p["access_code"].is_null()
            || (p["ip_address"].is_null() && p["network_site_id"].is_null())
        {
            return Err(ApiError::invalid(
                "Bambu requires a serial number, address and access code",
            ));
        }
        p["serial_number"] = json!(serial(&input)?);
        p["provider"] = json!("bambu");
    } else {
        if ["serial_number", "ip_address", "access_code"]
            .iter()
            .any(|k| !input[k].is_null())
            || !input["moonraker_config"].is_object()
        {
            return Err(ApiError::invalid(
                "Moonraker requires only moonraker_config connection settings",
            ));
        }
        p["provider"] = json!("moonraker");
    }
    // Never hold the write lock across device I/O. Recheck routing and uniqueness
    // inside the write transaction so we persist exactly the endpoint we tested.
    let generated = {
        let mut tx = app.db.begin().await?;
        duplicate(&mut tx, &p).await?;
        let host = site_host(&mut tx, &p, true).await?;
        tx.commit().await?;
        host
    };
    if let Some(host) = &generated {
        p["ip_address"] = json!(host);
    }
    if !is_bambu {
        let config = moon_config(
            &app,
            &actor,
            &input["moonraker_config"],
            None,
            generated.as_deref(),
        )?;
        if let Some(key) = config["spoolman_spool_id"].as_i64() {
            spool(&app, key).await?;
        }
        p["moonraker_config"] = config;
    }
    let probe = test(&app, &p).await;
    if !matches!(&probe,Ok(v) if v["success"]==true) {
        if is_bambu {
            return Err(ApiError::coded(
                400,
                "printer_connection_failed",
                "Could not connect to the printer. Verify IP address, serial number, and access code, and confirm LAN-only mode is enabled. The printer was not added.",
            ));
        }
        // The provider exposes only sanitized, credential-free diagnostics.
        let detail = probe.unwrap_or_else(ApiError::into_detail);
        let code = detail["code"].as_str().unwrap_or("unavailable");
        let message = detail["message"]
            .as_str()
            .unwrap_or("Could not connect to Moonraker.");
        return Err(ApiError::coded(
            400,
            code,
            &format!("{message} The printer was not added."),
        ));
    }
    let config = p.as_object_mut().and_then(|v| v.remove("moonraker_config"));
    let mut tx = app.db.begin().await?;
    duplicate(&mut tx, &p).await?;
    if site_host(&mut tx, &p, true).await? != generated {
        return Err(ApiError::conflict(
            "Network site changed during connection test",
        ));
    }
    let row = tx.insert("printers", p).await?;
    if let Some(mut c) = config {
        c["printer_id"] = row["id"].clone();
        tx.insert(CONFIG, c).await?;
    }
    tx.commit().await?;
    one(&app, row, false).await
}
pub(super) async fn probe(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Params>,
) -> Reply {
    actor.require("printers:create")?;
    let host = param(&q, "ip_address")?;
    validate_host(host)?;
    let input = json!(q);
    let p = json!({"provider":"bambu","ip_address":host,"serial_number":serial(&input)?,"access_code":connection_code(&app,&input)?});
    Ok(Json(fields(
        &test(&app, &p).await?,
        &["success", "message", "model", "firmware_version"],
    )))
}
pub(super) async fn diagnostic(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("printers:create")?;
    let host = string(&input, "ip_address", 253)?;
    validate_host(host)?;
    let mut p = json!({"provider":"bambu","ip_address":host});
    if !input["serial_number"].is_null() && input["serial_number"] != "" {
        p["serial_number"] = json!(serial(&input)?);
    }
    if !input["access_code"].is_null() && input["access_code"] != "" {
        p["access_code"] = connection_code(&app, &input)?;
    }
    let report = crate::bambu::execute(&app, &p, "diagnostic", &json!({})).await?;
    Ok(Json(fields(
        &report,
        &["printer_id", "ip_address", "overall", "checks"],
    )))
}

async fn owner(tx: &mut Tx, actor: &Actor, printer: i64, input: &Value) -> ApiResult<()> {
    let Some(user) = input.get("owner_id") else {
        return Ok(());
    };
    let backfill = input["assign_unowned_prints"] == true;
    let key = json!({"printer_id":printer});
    let previous = tx.one("printer_owners", key.clone()).await?;
    if !backfill
        && previous
            .as_ref()
            .map_or(user.is_null(), |row| row["user_id"] == *user)
    {
        return Ok(());
    }
    actor.require("archives:update_all")?;
    if user.is_null() {
        tx.delete_where("printer_owners", key).await?;
        return Ok(());
    }
    let uid = user
        .as_i64()
        .filter(|v| *v > 0)
        .ok_or_else(|| ApiError::invalid("Invalid owner_id"))?;
    let owner = tx
        .one("users", json!({"id":uid,"is_active":true}))
        .await?
        .ok_or_else(|| ApiError::bad("Printer owner must be an active user"))?;
    tx.upsert("printer_owners", key, json!({"user_id":uid}))
        .await?;
    if backfill {
        let filter = json!({"printer_id":printer,"created_by_id":null});
        tx.update_where(
            "print_archives",
            filter.clone(),
            json!({"created_by_id":uid}),
        )
        .await?;
        tx.update_where(
            "print_log_entries",
            filter,
            json!({"created_by_id":uid,"created_by_username":owner["username"]}),
        )
        .await?;
    }
    Ok(())
}
pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    authorize(&actor, key, "printers:update")?;
    let mut patch = changes(&app, &input, false)?;
    let link = json!({"printer_id":key});
    let config = &input["moonraker_config"];
    if let Some(spool_id) = config["spoolman_spool_id"].as_i64() {
        if spool_id <= 0 {
            return Err(ApiError::invalid("Invalid spool selection"));
        }
        let old = app
            .db
            .one(CONFIG, link.clone())
            .await?
            .ok_or_else(|| ApiError::bad("Moonraker configuration missing"))?;
        moon_config(&app, &actor, config, Some(&old), None)?;
        spool(&app, spool_id).await?;
    }
    let mut tx = app.db.begin().await?;
    let mut row = tx.get("printers", key).await?;
    let site_changed =
        input.get("network_site_id").is_some() || input.get("network_site_lan_ip").is_some();
    let mut site_data = json!({});
    for field in ["network_site_id", "network_site_lan_ip"] {
        site_data[field] = input.get(field).unwrap_or(&row[field]).clone();
    }
    let host = site_host(&mut tx, &site_data, false).await?;
    if row["provider"] == "bambu" {
        if !config.is_null() {
            return Err(ApiError::bad(
                "Bambu printer must not include moonraker_config",
            ));
        }
        if ["ip_address", "access_code"]
            .iter()
            .any(|k| input.get(*k).is_some_and(Value::is_null))
        {
            return Err(ApiError::bad("Bambu connection fields must not be cleared"));
        }
        if let Some(host) = host
            && (site_changed || input.get("ip_address").is_some())
        {
            patch["ip_address"] = json!(host);
        }
        if let Some(code) = patch.get("access_code") {
            for vp in tx
                .find("virtual_printers", json!({"target_printer_id":key}))
                .await?
            {
                if vp["mode"] != "proxy" {
                    tx.update("virtual_printers", id(&vp)?, json!({"access_code":code}))
                        .await?;
                }
            }
        }
    } else {
        if input.get("ip_address").is_some() || input.get("access_code").is_some() {
            return Err(ApiError::bad(
                "Moonraker printer must not include Bambu connection fields",
            ));
        }
        if !config.is_null() || site_changed {
            let old = tx.one(CONFIG, link.clone()).await?;
            let mut effective = config.clone();
            if config.is_null() {
                let stored = old.as_ref().ok_or_else(|| {
                    ApiError::bad("Moonraker printer does not have connection settings")
                })?;
                effective = fields(stored, &["base_url", "websocket_url_override"]);
            }
            let updated = moon_config(&app, &actor, &effective, old.as_ref(), host.as_deref())?;
            tx.upsert(CONFIG, link.clone(), updated).await?;
            if site_changed {
                patch["ip_address"] = json!(host);
            }
        }
    }
    owner(&mut tx, &actor, key, &input).await?;
    if patch.get("ip_address").is_some()
        || patch.get("access_code").is_some()
        || patch.get("is_active").is_some()
        || !config.is_null()
    {
        tx.delete_where("printer_snapshots", link).await?;
    }
    if patch != json!({}) {
        row = tx.update("printers", key, patch).await?;
    }
    tx.commit().await?;
    one(&app, row, false).await
}

async fn retire_tests(tx: &mut Tx, printer: i64) -> ApiResult<Vec<i64>> {
    let mut sessions = Vec::new();
    for session in tx
        .find("calibration_sessions", json!({"printer_id":printer}))
        .await?
    {
        sessions.push(id(&session)?);
        if let Some(runs) = session["runs"].as_object() {
            for run in runs.values().filter_map(Value::as_i64) {
                let Some(job) = tx.one("slice_jobs", json!({"id":run})).await? else {
                    continue;
                };
                if matches!(
                    job["status"].as_str(),
                    Some("pending" | "running" | "cancel-requested")
                ) {
                    return Err(ApiError::conflict("Wait for the test generation to finish"));
                }
                if job["result_artifact_kind"] == "library_file"
                    && let Some(file) = job["result_artifact_id"].as_i64()
                {
                    let queued = tx
                        .find("print_queue", json!({"library_file_id":file}))
                        .await?
                        .iter()
                        .any(|q| {
                            q["printer_id"] != printer
                                && matches!(q["status"].as_str(), Some("pending" | "printing"))
                        });
                    if !queued {
                        tx.update_where(
                            "library_files",
                            json!({"id":file,"deleted_at":null}),
                            json!({"deleted_at":crate::now()}),
                        )
                        .await?;
                    }
                }
            }
        }
    }
    Ok(sessions)
}
pub(super) async fn remove(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, key, "printers:delete")?;
    let delete = flag(&q, "delete_archives", Some(true))?;
    let mut tx = app.db.begin().await?;
    tx.get("printers", key).await?;
    let sessions = retire_tests(&mut tx, key).await?;
    let filter = json!({"printer_id":key});
    if delete {
        tx.delete_where("print_archives", filter).await?;
    } else {
        tx.update_where("print_archives", filter, json!({"printer_id":null}))
            .await?;
    }
    tx.delete("printers", key).await?;
    for session in sessions {
        let path = app.data_dir.join("calibration").join(session.to_string());
        if path.try_exists()? {
            let expected = app
                .data_dir
                .canonicalize()?
                .join("calibration")
                .join(session.to_string());
            if path.canonicalize()? != expected {
                return Err(ApiError::conflict("Unexpected calibration photo directory"));
            }
            tokio::fs::remove_dir_all(path).await.map_err(|_| {
                ApiError::internal("Could not delete the calibration photos. Try again.")
            })?;
        }
    }
    tx.commit().await?;
    Ok(Json(json!({"status":"deleted","archives_deleted":delete})))
}
