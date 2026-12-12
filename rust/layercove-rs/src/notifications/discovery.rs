//! Tasmota discovery is requested over HTTP and executed only by the elected worker.
use super::*;
use futures_util::{StreamExt, stream};
use std::net::Ipv4Addr;

const KEY: &str = "tasmota:discovery";

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.post("/smart-plugs/discover/scan", scan);
    r.get("/smart-plugs/discover/status", status);
    r.post("/smart-plugs/discover/stop", stop);
    r.get("/smart-plugs/discover/devices", devices);
}

fn progress(data: &Value) -> Value {
    json!({"running":data["running"]==true,"scanned":data["scanned"].as_i64().unwrap_or_default(),"total":data["total"].as_i64().unwrap_or_default()})
}

async fn status(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("smart_plugs:read")?;
    Ok(Json(progress(&state(&app, KEY).await?)))
}

async fn devices(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("smart_plugs:read")?;
    let mut scan = state(&app, KEY).await?;
    Ok(Json(if scan["devices"].is_array() {
        scan["devices"].take()
    } else {
        json!([])
    }))
}

async fn stop(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("smart_plugs:read")?;
    let mut tx = app.db.begin().await?;
    let mut data = tx
        .one(STATE, json!({"key":KEY}))
        .await?
        .map(|mut row| row["value"].take())
        .unwrap_or_default();
    if data["running"] == true {
        data["running"] = json!(false);
        tx.upsert(
            STATE,
            json!({"key":KEY}),
            json!({"value":data,"updated_at":now()}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(progress(&data)))
}

async fn local_network() -> ApiResult<Ipv4Addr> {
    // UDP connect asks the kernel to select the interface without sending a datagram.
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
    socket.connect("192.0.2.1:80").await?;
    match socket.local_addr()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() => Ok(ip),
        _ => Err(ApiError::bad("No local device network found")),
    }
}

async fn scan(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    body: bytes::Bytes,
) -> Response {
    actor.require("smart_plugs:read")?;
    // The frontend sends an empty POST with application/json.
    let input = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice::<Value>(&body)
            .map_err(|_| ApiError::invalid("Invalid discovery request"))?
    };
    let timeout = input["timeout"].as_f64().unwrap_or(1.0);
    if !(0.1..=5.).contains(&timeout) {
        return Err(ApiError::invalid("Invalid scan timeout"));
    }
    let [a, b, c, _] = local_network().await?.octets();
    let mut tx = app.db.begin().await?;
    if let Some(row) = tx.one(STATE, json!({"key":KEY})).await?
        && row["value"]["running"] == true
    {
        return Ok(Json(progress(&row["value"])));
    }
    let data = json!({"id":uuid::Uuid::new_v4(),"running":true,"network":format!("{a}.{b}.{c}"),"timeout":timeout,"total":254,"scanned":0,"devices":[]});
    tx.upsert(
        STATE,
        json!({"key":KEY}),
        json!({"value":data,"updated_at":now()}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(progress(&data)))
}

#[cfg(test)]
#[tokio::test]
async fn metadata_timeout_keeps_a_confirmed_outlet() {
    let device = identify(
        "127.0.0.1".into(),
        Duration::from_millis(20),
        async { Ok(json!({"POWER":"ON"})) },
        std::future::pending(),
    )
    .await
    .unwrap();
    assert_eq!(device["name"], "Tasmota (127.0.0.1)");
    assert_eq!(device["state"], "ON");
}

async fn identify(
    ip: String,
    timeout: Duration,
    power: impl Future<Output = ApiResult<Value>>,
    details: impl Future<Output = ApiResult<Value>>,
) -> Option<Value> {
    let power = tokio::time::timeout(timeout, power).await.ok()?.ok()?;
    let state = power
        .get("POWER")
        .or_else(|| power.get("POWER1"))?
        .as_str()?;
    if !matches!(state, "ON" | "OFF") {
        return None;
    }
    let details = tokio::time::timeout(timeout, details)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let status = &details["Status"];
    let name = status["DeviceName"]
        .as_str()
        .or_else(|| status["FriendlyName"][0].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Tasmota ({ip})"));
    Some(
        json!({"ip_address":ip,"name":name,"module":status["Module"],"state":state,"discovered_at":now()}),
    )
}

async fn batch(app: &App, data: Value) -> ApiResult<()> {
    let start = data["scanned"].as_u64().unwrap_or_default();
    let end = (start + 16).min(254);
    let timeout = Duration::from_secs_f64(data["timeout"].as_f64().unwrap_or(1.).clamp(0.1, 5.));
    let network = string(&data, "network");
    let found: Vec<_> = stream::iter(start + 1..=end)
        .map(|host| async move {
            let ip = format!("{network}.{host}");
            let p = json!({"ip_address":ip});
            identify(
                ip,
                timeout,
                devices::tasmota(&p, "Power"),
                devices::tasmota(&p, "Status 0"),
            )
            .await
        })
        .buffer_unordered(16)
        .filter_map(std::future::ready)
        .collect()
        .await;
    let mut tx = app.db.begin().await?;
    let Some(row) = tx.one(STATE, json!({"key":KEY})).await? else {
        return Ok(());
    };
    if row["value"] != data {
        return Ok(());
    }
    let mut updated = data;
    updated["scanned"] = json!(end);
    updated["running"] = json!(end < 254);
    if let Some(devices) = updated["devices"].as_array_mut() {
        devices.extend(found);
    }
    tx.update(
        STATE,
        id(&row)?,
        json!({"value":updated,"updated_at":now()}),
    )
    .await?;
    tx.commit().await
}

pub(super) async fn run(app: &App) {
    loop {
        match state(app, KEY).await {
            Ok(data) if data["running"] == true => {
                if batch(app, data).await.is_ok() {
                    continue;
                }
                tracing::warn!("Failed to update Tasmota discovery");
            }
            Err(_) => tracing::warn!("Failed to load Tasmota discovery"),
            _ => {}
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
