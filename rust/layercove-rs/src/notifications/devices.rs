use super::*;
use reqwest::{
    Method, RequestBuilder,
    header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue},
};
use std::{collections::HashMap, net::Ipv4Addr};
use url::Url;

pub(super) fn url(raw: &str) -> ApiResult<Url> {
    let parsed = Url::parse(raw).map_err(|_| ApiError::invalid("Invalid device URL"))?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host().is_none()
        || parsed.password().is_some()
        || !parsed.username().is_empty()
    {
        return Err(ApiError::invalid("Invalid device URL"));
    }
    Ok(parsed)
}

pub(super) async fn client(raw: &str) -> ApiResult<crate::network::Client> {
    crate::network::client(&url(raw)?).await
}

fn unreachable() -> ApiError {
    ApiError::unavailable("Could not connect to device")
}

pub(super) async fn read_body(mut response: reqwest::Response) -> ApiResult<String> {
    // Bound device responses, including chunked responses with no advertised length.
    let mut buffer = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(|_| unreachable())? {
        if buffer.len() + bytes.len() > 8 * 1024 * 1024 {
            return Err(ApiError::unavailable("Device response too large"));
        }
        buffer.extend_from_slice(&bytes);
    }
    String::from_utf8(buffer).map_err(|_| ApiError::unavailable("Invalid device response"))
}

async fn checked(req: RequestBuilder) -> ApiResult<reqwest::Response> {
    let res = req
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| unreachable())?;
    if !res.status().is_success() {
        return Err(ApiError::new(
            res.status().as_u16(),
            format!("HTTP {}", res.status().as_u16()),
        ));
    }
    Ok(res)
}

async fn json_response(req: RequestBuilder) -> ApiResult<Value> {
    let body = read_body(checked(req).await?).await?;
    serde_json::from_str(&body).map_err(|_| ApiError::unavailable("Invalid device response"))
}

pub(super) fn headers(s: &str) -> ApiResult<HeaderMap> {
    let mut headers = HeaderMap::new();
    if s.is_empty() {
        return Ok(headers);
    }
    let invalid = || ApiError::invalid("Invalid REST headers");
    let values: HashMap<String, String> = serde_json::from_str(s).map_err(|_| invalid())?;
    for (name, value) in values {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| invalid())?;
        if matches!(
            name.as_str(),
            "host"
                | "connection"
                | "content-length"
                | "transfer-encoding"
                | "upgrade"
                | "proxy-authorization"
        ) {
            return Err(invalid());
        }
        headers.insert(name, HeaderValue::from_str(&value).map_err(|_| invalid())?);
    }
    Ok(headers)
}

async fn rest_request(
    raw: &str,
    method: &str,
    custom: &str,
    body: Option<&str>,
) -> ApiResult<RequestBuilder> {
    let method = match method {
        "GET" => Method::GET,
        "POST" => Method::POST,
        "PUT" => Method::PUT,
        "PATCH" => Method::PATCH,
        _ => return Err(ApiError::invalid("Invalid REST method")),
    };
    let mut h = headers(custom)?;
    let mut req = client(raw).await?.request(method, raw)?;
    if let Some(body) = body {
        if !h.contains_key(CONTENT_TYPE) && serde_json::from_str::<Value>(body).is_ok() {
            h.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        }
        req = req.body(body.to_owned());
    }
    Ok(req.headers(h))
}

pub(super) fn extract<'a>(data: &'a Value, path: &str) -> &'a Value {
    if path.is_empty() {
        return data;
    }
    path.split('.').fold(data, |v, k| &v[k])
}

pub(super) fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|v| v.is_finite())
}

pub(super) fn state_from(data: &Value, on: &str) -> Value {
    if data.is_object() || data.is_array() || data.is_null() {
        return Value::Null;
    }
    let s = data
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| data.to_string());
    if !on.is_empty() {
        return json!(if s.eq_ignore_ascii_case(on) {
            "ON"
        } else {
            "OFF"
        });
    }
    match s.to_ascii_uppercase().as_str() {
        "ON" | "TRUE" | "1" => json!("ON"),
        "OFF" | "FALSE" | "0" => json!("OFF"),
        _ => Value::Null,
    }
}

pub(super) fn reading(state: Value, reachable: bool, name: Value, mut energy: Value) -> Value {
    if let Some(obj) = energy.as_object_mut()
        && obj.values().any(|v| !v.is_null())
    {
        for k in [
            "power",
            "voltage",
            "current",
            "today",
            "yesterday",
            "total",
            "factor",
            "apparent_power",
            "reactive_power",
        ] {
            obj.entry(k).or_insert(Value::Null);
        }
    } else {
        energy = Value::Null;
    }
    json!({"state":state,"reachable":reachable,"device_name":name,"energy":energy})
}

async fn rest_data(raw: &str, h: &str) -> ApiResult<Value> {
    let req = rest_request(raw, "GET", h, None).await?;
    let text = read_body(checked(req).await?).await?;
    Ok(serde_json::from_str(&text).unwrap_or_else(|_| json!(text.trim())))
}

async fn rest_status(p: &Value) -> ApiResult<Value> {
    let h = string(p, "rest_headers");
    let shared = string(p, "rest_status_url");
    let mut data = HashMap::new();
    let mut state = Value::Null;
    if !shared.is_empty() {
        let status = rest_data(shared, h).await?;
        let path = string(p, "rest_status_path");
        let on = if path.is_empty() {
            string(p, "rest_status_on_value")
        } else {
            nonempty(p, "rest_status_on_value", "ON")
        };
        state = state_from(extract(&status, path), on);
        data.insert(shared, status);
    }
    let mut reachable = !data.is_empty();
    let mut energy = json!({});
    for (name, k) in [("power", "power"), ("energy", "today")] {
        let url_key = format!("rest_{name}_url");
        let raw = p[&url_key]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(shared);
        let path = &p[format!("rest_{name}_path")];
        if raw.is_empty() || path.as_str().is_none_or(str::is_empty) {
            continue;
        }
        if !data.contains_key(raw) {
            let sample = rest_data(raw, h).await;
            reachable |= sample.is_ok();
            data.insert(raw, sample.unwrap_or_default());
        }
        if let Some(value) = number(extract(&data[raw], path.as_str().unwrap_or_default())) {
            energy[k] = json!(value * p[format!("rest_{name}_multiplier")].as_f64().unwrap_or(1.0));
        }
    }
    Ok(reading(state, reachable, Value::Null, energy))
}

pub(super) async fn tasmota(p: &Value, command: &str) -> ApiResult<Value> {
    let ip = string(p, "ip_address")
        .parse::<Ipv4Addr>()
        .map_err(|_| ApiError::invalid("Invalid ip_address"))?;
    let raw = format!("http://{ip}/cm");
    let mut req = client(&raw).await?.get(&raw)?.query(&[("cmnd", command)]);
    let user = string(p, "username");
    let pass = string(p, "password");
    if !user.is_empty() && !pass.is_empty() {
        req = req.basic_auth(user, Some(pass));
    }
    json_response(req).await
}

fn power(data: &Value) -> Value {
    data.get("POWER").unwrap_or(&data["POWER1"]).clone()
}

async fn tasmota_status(p: &Value) -> ApiResult<Value> {
    let state = power(&tasmota(p, "Power").await?);
    let response = tasmota(p, "Status 8").await.unwrap_or_default();
    let energy = &response["StatusSNS"]["ENERGY"];
    Ok(reading(
        state,
        true,
        Value::Null,
        json!({"power":energy["Power"],"voltage":energy["Voltage"],"current":energy["Current"],"today":energy["Today"],"total":energy["Total"],"yesterday":energy["Yesterday"],"factor":energy["Factor"],"apparent_power":energy["ApparentPower"],"reactive_power":energy["ReactivePower"]}),
    ))
}

pub(super) async fn ha_settings(app: &App) -> ApiResult<(String, String)> {
    let base = setting(app, "ha_url")
        .await?
        .trim_end_matches('/')
        .to_owned();
    let token = setting(app, "ha_token").await?;
    if base.is_empty() || token.is_empty() {
        return Err(ApiError::bad(
            "Home Assistant not configured. Please set HA URL and token in Settings → Network → Home Assistant.",
        ));
    }
    Ok((base, token))
}

async fn ha_status(app: &App, p: &Value) -> ApiResult<Value> {
    let (base, token) = ha_settings(app).await?;
    let client = client(&base).await?;
    let fetch = async |id: &str| {
        json_response(
            client
                .get(format!("{base}/api/states/{id}"))?
                .bearer_auth(&token),
        )
        .await
    };
    let data = fetch(string(p, "ha_entity_id")).await?;
    let attrs = &data["attributes"];
    let mut energy = json!({"power":attrs.get("current_power_w").unwrap_or(&attrs["power"]),"today":attrs["today_energy_kwh"],"total":attrs["total_energy_kwh"]});
    for (field, key) in [
        ("ha_power_entity", "power"),
        ("ha_energy_today_entity", "today"),
        ("ha_energy_total_entity", "total"),
    ] {
        if let Some(sensor) = p[field].as_str()
            && !sensor.is_empty()
            && let Ok(result) = fetch(sensor).await
            && let Some(n) = number(&result["state"])
        {
            energy[key] = json!(n);
        }
    }
    Ok(reading(
        state_from(&data["state"], ""),
        true,
        attrs["friendly_name"].clone(),
        energy,
    ))
}

pub(crate) async fn status(app: &App, plug: &Value) -> ApiResult<Value> {
    let p = plugs::decrypted(app, plug)?;
    let data = match string(&p, "plug_type") {
        "tasmota" => tasmota_status(&p).await,
        "homeassistant" => ha_status(app, &p).await,
        "rest" => rest_status(&p).await,
        "mqtt" => return mqtt::status(app, id(plug)?).await,
        _ => return Err(ApiError::bad("Unsupported smart plug")),
    };
    Ok(data.unwrap_or_else(|_| reading(Value::Null, false, Value::Null, Value::Null)))
}

pub(super) async fn switch(app: &App, p: &Value, action: &str) -> ApiResult<Option<&'static str>> {
    let mut expected = match action {
        "on" => Some("ON"),
        "off" => Some("OFF"),
        _ => None,
    };
    match string(p, "plug_type") {
        "tasmota" => {
            let command = match action {
                "on" => "Power On",
                "off" => "Power Off",
                _ => "Power Toggle",
            };
            let actual = power(&tasmota(p, command).await?);
            if expected.is_some_and(|s| actual != s) || !(actual == "ON" || actual == "OFF") {
                return Err(unreachable());
            }
            expected = Some(if actual == "ON" { "ON" } else { "OFF" });
        }
        "homeassistant" => {
            let (base, token) = ha_settings(app).await?;
            let entity = string(p, "ha_entity_id");
            let (domain, _) = entity.split_once('.').ok_or_else(unreachable)?;
            let method = match action {
                "on" => "turn_on",
                "off" => "turn_off",
                _ => "toggle",
            };
            let req = client(&base)
                .await?
                .post(format!("{base}/api/services/{domain}/{method}"))?
                .bearer_auth(token)
                .json(&json!({"entity_id":entity}));
            checked(req).await?;
        }
        "rest" => {
            let on = if action == "toggle" {
                rest_status(p).await?["state"] != "ON"
            } else {
                action == "on"
            };
            let (raw, body) = if on {
                ("rest_on_url", "rest_on_body")
            } else {
                ("rest_off_url", "rest_off_body")
            };
            let req = rest_request(
                string(p, raw),
                nonempty(p, "rest_method", "POST"),
                string(p, "rest_headers"),
                p[body].as_str(),
            )
            .await?;
            checked(req).await?;
            expected = Some(if on { "ON" } else { "OFF" });
        }
        _ => return Err(ApiError::bad("Unsupported smart plug")),
    }
    Ok(expected)
}

pub(super) async fn test_tasmota(
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("smart_plugs:control")?;
    let state = power(
        &tasmota(&input, "Power")
            .await
            .map_err(|e| if e.status == 422 { e } else { unreachable() })?,
    );
    let details = tasmota(&input, "Status 0").await.unwrap_or_default();
    Ok(Json(
        json!({"success":true,"state":state,"device_name":details["Status"]["DeviceName"]}),
    ))
}

pub(super) async fn test_rest(
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("smart_plugs:control")?;
    let raw = required(&input, "status_url")?;
    if input.get("method").is_some_and(|method| method != "GET") {
        return Err(ApiError::invalid("Status checks require GET"));
    }
    let endpoint = |address: &str| -> ApiResult<Url> {
        let mut target = url(address)?;
        target.set_fragment(None);
        Ok(target)
    };
    let status = endpoint(raw)?;
    for action in ["on_url", "off_url"] {
        let control = string(&input, action).trim();
        if !control.is_empty() && endpoint(control)? == status {
            return Err(ApiError::invalid("Use a separate read-only status URL"));
        }
    }
    let result =
        async { checked(rest_request(raw, "GET", string(&input, "headers"), None).await?).await }
            .await;
    Ok(Json(
        json!({"success":result.is_ok(),"error":result.err().map(|e|if e.status==422{"Invalid URL or request".to_owned()}else{format!("HTTP {}",e.status.as_u16())})}),
    ))
}

pub(super) async fn test_ha(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("smart_plugs:control")?;
    let base = required(&input, "url")?.trim_end_matches('/');
    let token = if let Some(value) = input["token"].as_str().filter(|v| !v.is_empty()) {
        value.to_owned()
    } else {
        let (saved, token) = ha_settings(&app).await?;
        if saved != base {
            return Err(ApiError::invalid(
                "Supply a new token when testing a different server",
            ));
        }
        token
    };
    let result = async {
        json_response(
            client(base)
                .await?
                .get(format!("{base}/api/"))?
                .bearer_auth(token),
        )
        .await
    }
    .await;
    Ok(Json(match result {
        Ok(data) => {
            json!({"success":true,"message":nonempty(&data,"message","Connected"),"error":null})
        }
        Err(e) => {
            json!({"success":false,"message":null,"error":if e.status==401{"Invalid access token"}else{"Could not connect to Home Assistant"}})
        }
    }))
}

#[derive(Deserialize)]
pub(super) struct Search {
    search: Option<String>,
}

pub(super) async fn entities(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(search): Query<Search>,
) -> Response {
    actor.require("smart_plugs:read")?;
    ha_entities(&app, search.search.as_deref(), false).await
}

pub(super) async fn sensors(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Response {
    actor.require("smart_plugs:read")?;
    ha_entities(&app, None, true).await
}

async fn ha_entities(app: &App, search: Option<&str>, sensors: bool) -> Response {
    let (base, token) = ha_settings(app).await?;
    let data = async {
        json_response(
            client(&base)
                .await?
                .get(format!("{base}/api/states"))?
                .bearer_auth(token),
        )
        .await
    }
    .await
    .unwrap_or_default();
    let search = search.unwrap_or_default().trim().to_lowercase();
    let mut rows = vec![];
    for entity in data.as_array().into_iter().flatten() {
        let id = string(entity, "entity_id");
        let Some((domain, _)) = id.split_once('.') else {
            continue;
        };
        let attrs = &entity["attributes"];
        let name = nonempty(attrs, "friendly_name", id);
        let mut row = json!({"entity_id":id,"friendly_name":name,"state":entity["state"]});
        if sensors {
            let unit = string(attrs, "unit_of_measurement");
            if domain != "sensor"
                || !matches!(
                    unit.to_ascii_lowercase().as_str(),
                    "w" | "kw" | "mw" | "wh" | "kwh" | "mwh"
                )
            {
                continue;
            }
            row["unit_of_measurement"] = json!(unit);
        } else {
            if search.is_empty() {
                if !matches!(domain, "switch" | "light" | "input_boolean" | "script") {
                    continue;
                }
            } else if !id.to_lowercase().contains(&search) && !name.to_lowercase().contains(&search)
            {
                continue;
            }
            row["domain"] = json!(domain);
        }
        rows.push(row);
    }
    rows.sort_by_cached_key(|r| string(r, "friendly_name").to_lowercase());
    Ok(Json(Value::Array(rows)))
}
