//! Moonraker discovery and user-owned overrides.
use super::*;
use chrono::{DateTime, NaiveDateTime, Utc};
use std::collections::HashSet;
const TABLE: &str = "printer_cameras";

fn history(row: &Value) -> bool {
    row["missing_since"]
        .as_str()
        .and_then(|s| {
            DateTime::parse_from_rfc3339(s)
                .map(|d| d.naive_utc())
                .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f"))
                .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f"))
                .ok()
        })
        .is_some_and(|then| Utc::now().naive_utc() - then >= chrono::Duration::hours(24))
}
fn available(row: &Value) -> bool {
    row["source_enabled"] == true && row["missing_since"].is_null()
}
pub(super) fn capture_type(row: &Value) -> &str {
    match row["camera_type"].as_str() {
        Some("unsupported") if row["snapshot_url"].is_string() => "snapshot",
        Some(s) => s,
        None => "unsupported",
    }
}
fn usable(row: &Value) -> bool {
    available(row)
        && row["enabled"] == true
        && capture_type(row) != "unsupported"
        && (row["stream_url"].is_string() || row["snapshot_url"].is_string())
}

fn response(row: &Value) -> Value {
    let mut out = fields(
        row,
        &[
            "id",
            "printer_id",
            "source",
            "source_uid",
            "name",
            "location",
            "service",
            "camera_type",
            "source_enabled",
            "enabled",
            "is_primary",
            "rotation",
            "sort_order",
            "first_seen_at",
            "last_seen_at",
            "missing_since",
        ],
    );
    out["available"] = json!(available(row));
    out["supported_live"] = json!(matches!(
        row["camera_type"].as_str(),
        Some("mjpeg" | "rtsp")
    ));
    out["snapshot_available"] = json!(row["snapshot_url"].as_str().is_some_and(|s| !s.is_empty()));
    out["history"] = json!(history(row));
    out
}

fn sort(rows: &mut [Value]) {
    rows.sort_by_key(|r| {
        (
            r["is_primary"] != true,
            r["sort_order"].as_i64().unwrap_or_default(),
            r["id"].as_i64(),
        )
    });
}

pub(super) async fn select(app: &App, pid: i64, cid: Option<i64>) -> ApiResult<Value> {
    if let Some(cid) = cid {
        let row = app
            .db
            .one(TABLE, json!({"printer_id":pid,"id":cid}))
            .await?
            .ok_or_else(|| ApiError::not_found("Camera not found"))?;
        if !usable(&row) {
            return Err(ApiError::unavailable("Camera is unavailable"));
        }
        return Ok(row);
    }
    let mut rows = app.db.find(TABLE, json!({"printer_id":pid})).await?;
    sort(&mut rows);
    rows.into_iter()
        .find(usable)
        .ok_or_else(|| ApiError::unavailable("No compatible Moonraker camera is available"))
}

#[derive(Deserialize)]
pub(super) struct List {
    #[serde(default)]
    include_history: bool,
}
pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(q): Query<List>,
) -> JsonResult {
    actor.require("printers:read")?;
    actor.printer(pid)?;
    app.db.get("printers", pid).await?;
    if q.include_history {
        actor.require("printers:update")?;
    }
    let mut rows = app.db.find(TABLE, json!({"printer_id":pid})).await?;
    sort(&mut rows);
    Ok(Json(
        rows.iter()
            .filter(|r| q.include_history || !history(r))
            .map(response)
            .collect(),
    ))
}

async fn editable(app: &App, actor: &Actor, (pid, cid): (i64, i64)) -> ApiResult<(Tx, Value)> {
    actor.require("printers:update")?;
    actor.printer(pid)?;
    let mut tx = app.db.begin().await?;
    let row = tx
        .one(TABLE, json!({"printer_id":pid,"id":cid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Camera not found"))?;
    Ok((tx, row))
}
async fn mirror(tx: &mut Tx, pid: i64, primary: Option<&Value>) -> ApiResult<()> {
    let changes = match primary {
        Some(row) => {
            json!({"external_camera_url":row["stream_url"],"external_camera_snapshot_url":row["snapshot_url"],"external_camera_type":capture_type(row),"external_camera_enabled":row["enabled"],"camera_rotation":row["rotation"]})
        }
        None => {
            json!({"external_camera_url":null,"external_camera_snapshot_url":null,"external_camera_type":null,"external_camera_enabled":false,"camera_rotation":0})
        }
    };
    tx.update("printers", pid, changes).await?;
    Ok(())
}

pub(super) fn validated(raw: &str) -> ApiResult<Url> {
    let fail = || ApiError::bad("Invalid camera URL");
    let mut url = Url::parse(raw).map_err(|_| fail())?;
    if !matches!(url.scheme(), "http" | "https" | "rtsp")
        || url.host().is_none()
        || url.port() == Some(0)
        || raw.len() > 1000
        || raw.chars().any(char::is_control)
    {
        return Err(fail());
    }
    url.set_fragment(None);
    Ok(url)
}

fn sanitized(raw: &str) -> ApiResult<Url> {
    let mut url = validated(raw)?;
    url.set_password(None).map_err(|_| no_frame())?;
    url.set_username("").map_err(|_| no_frame())?;
    Ok(url)
}

pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(ids): Path<(i64, i64)>,
    Json(input): Json<Value>,
) -> JsonResult {
    let (pid, cid) = ids;
    let (mut tx, row) = editable(&app, &actor, ids).await?;
    let mut patch = fields(
        &input,
        &[
            "enabled",
            "rotation",
            "is_primary",
            "name",
            "stream_url",
            "snapshot_url",
            "camera_type",
        ],
    );
    if row["source"] != "manual"
        && ["name", "stream_url", "snapshot_url", "camera_type"]
            .iter()
            .any(|k| patch.get(k).is_some())
    {
        return Err(ApiError::bad(
            "Moonraker owns camera name, URLs, service, and type",
        ));
    }
    if !input.is_object()
        || patch
            .get("rotation")
            .is_some_and(|v| !matches!(v.as_i64(), Some(0 | 90 | 180 | 270)))
        || patch.get("name").is_some_and(|v| {
            !v.as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 100)
        })
        || patch
            .get("camera_type")
            .is_some_and(|v| !matches!(v.as_str(), Some("mjpeg" | "rtsp" | "snapshot")))
        || ["enabled", "is_primary"]
            .iter()
            .any(|k| patch.get(k).is_some_and(|v| !v.is_boolean()))
    {
        return Err(ApiError::invalid("Invalid camera settings"));
    }
    for k in ["stream_url", "snapshot_url"] {
        if !patch[k].is_null() {
            let url = sanitized(
                patch[k]
                    .as_str()
                    .ok_or_else(|| ApiError::invalid("Invalid camera URL"))?,
            )?;
            if k == "snapshot_url" && url.scheme() == "rtsp" {
                return Err(ApiError::bad("Invalid snapshot_url"));
            }
            patch[k] = json!(url.as_str());
        }
    }
    if patch["is_primary"] == true {
        tx.update_where(
            TABLE,
            json!({"printer_id":pid,"is_primary":true}),
            json!({"is_primary":false}),
        )
        .await?;
    } else if let Some(map) = patch.as_object_mut() {
        map.remove("is_primary");
    }
    let updated = if patch == json!({}) {
        row
    } else {
        tx.update(TABLE, cid, patch).await?
    };
    if updated["is_primary"] == true {
        mirror(&mut tx, pid, Some(&updated)).await?;
    }
    tx.commit().await?;
    Ok(Json(response(&updated)))
}

fn equivalent(a: &Value, b: &Value, base: Option<&Url>) -> bool {
    let keys = |row: &Value| {
        ["stream_url", "snapshot_url"]
            .into_iter()
            .filter_map(|k| validated(row[k].as_str()?).ok())
            .map(|url| {
                let host = url.host_str().unwrap_or_default();
                let host = base
                    .and_then(Url::host_str)
                    .filter(|_| local_alias(host))
                    .unwrap_or(host);
                (
                    url.scheme().to_owned(),
                    host.to_ascii_lowercase(),
                    url.port_or_known_default().unwrap_or(554),
                    url.path().trim_end_matches('/').to_owned(),
                    url.query().map(str::to_owned),
                )
            })
            .collect::<Vec<_>>()
    };
    let urls = keys(a);
    keys(b).iter().any(|k| urls.contains(k))
}

pub(super) async fn restore(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(ids): Path<(i64, i64)>,
) -> JsonResult {
    let (mut tx, row) = editable(&app, &actor, ids).await?;
    if row["source"] != "moonraker" || !history(&row) {
        return Err(ApiError::conflict(
            "Only inactive Moonraker cameras can be restored",
        ));
    }
    let base = tx
        .one("moonraker_printer_configs", json!({"printer_id":ids.0}))
        .await?
        .and_then(|config| moonraker_base(&config));
    for existing in tx
        .find(TABLE, json!({"printer_id":ids.0,"source":"manual"}))
        .await?
    {
        if equivalent(&row, &existing, base.as_ref()) {
            return Ok(Json(response(&existing)));
        }
    }
    let mut manual = fields(
        &row,
        &[
            "printer_id",
            "location",
            "service",
            "stream_url",
            "snapshot_url",
            "enabled",
            "rotation",
        ],
    );
    manual["source"] = json!("manual");
    manual["source_uid"] = json!(Uuid::new_v4());
    manual["name"] = json!(format!(
        "{} (manual)",
        row["name"]
            .as_str()
            .unwrap_or("Camera")
            .chars()
            .take(91)
            .collect::<String>()
    ));
    manual["camera_type"] = json!(capture_type(&row));
    manual["source_enabled"] = json!(true);
    let restored = tx.insert(TABLE, manual).await?;
    tx.commit().await?;
    Ok(Json(response(&restored)))
}

pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(ids): Path<(i64, i64)>,
) -> ApiResult<StatusCode> {
    let (mut tx, row) = editable(&app, &actor, ids).await?;
    if row["source"] == "moonraker" && !history(&row) {
        return Err(ApiError::conflict(
            "Disable active Moonraker cameras instead of deleting them",
        ));
    }
    tx.delete(TABLE, ids.1).await?;
    if row["is_primary"] == true {
        choose_primary(&mut tx, ids.0).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn choose_primary(tx: &mut Tx, pid: i64) -> ApiResult<Vec<Value>> {
    let mut rows = tx.find(TABLE, json!({"printer_id":pid})).await?;
    sort(&mut rows);
    if !rows.iter().any(|r| r["is_primary"] == true)
        && let Some(row) = rows.iter_mut().find(|r| usable(r))
    {
        *row = tx
            .update(TABLE, id(row)?, json!({"is_primary":true}))
            .await?;
        sort(&mut rows);
    }
    mirror(tx, pid, rows.iter().find(|r| r["is_primary"] == true)).await?;
    Ok(rows)
}

fn moonraker_base(config: &Value) -> Option<Url> {
    Url::parse(config["base_url"].as_str()?).ok()
}

fn local_alias(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']);
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

fn resolve(base: &Url, raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut url = if let Ok(mut url) = Url::parse(raw) {
        if local_alias(url.host_str()?) {
            url.set_host(base.host_str()).ok()?;
        }
        url
    } else {
        let mut origin = base.clone();
        origin.set_port(None).ok()?;
        origin.join(raw).ok()?
    };
    url.set_fragment(None);
    Some(sanitized(url.as_str()).ok()?.to_string())
}

fn invalid() -> ApiError {
    ApiError::coded(
        502,
        "invalid_response",
        "Moonraker returned an invalid webcam response.",
    )
}

async fn webcams(req: reqwest::RequestBuilder) -> ApiResult<Value> {
    let resp = req
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| ApiError::coded(502, "unavailable", "Could not contact Moonraker."))?;
    if !resp.status().is_success() {
        return Err(ApiError::coded(
            502,
            "http_status",
            &format!("Moonraker returned HTTP {}.", resp.status().as_u16()),
        ));
    }
    let bytes = body(resp, 1024 * 1024).await.map_err(|_| invalid())?;
    let mut reply: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if !reply["result"].is_object() {
        return Err(invalid());
    }
    Ok(reply["result"].take())
}

async fn discover(app: &App, config: &Value) -> ApiResult<Vec<Value>> {
    let mut url = moonraker_base(config).ok_or_else(invalid)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.password().is_some()
        || !url.username().is_empty()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    let client = crate::klipper::http_client(&url, config["tls_verify"] != false).await?;
    let request = |method, url: &Url| -> ApiResult<reqwest::RequestBuilder> {
        let mut req = client.request(method, url.clone())?;
        for (k, h) in [
            ("api_key_ciphertext", "X-Api-Key"),
            ("authorization_ciphertext", "Authorization"),
        ] {
            if let Some(s) = config[k].as_str() {
                req = req.header(h, app.decrypt(s)?);
            }
        }
        Ok(req)
    };
    url.set_path("/server/webcams/list");
    let result = webcams(request(reqwest::Method::GET, &url)?).await?;
    let list = result["webcams"]
        .as_array()
        .filter(|list| list.len() <= 128)
        .ok_or_else(invalid)?;
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    url.set_path("/server/webcams/test");
    for (order, cam) in list.iter().enumerate() {
        let uid = cam["uid"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 100 && seen.insert(*s))
            .ok_or_else(invalid)?;
        let probe = webcams(request(reqwest::Method::POST, &url)?.query(&[("uid", uid)]))
            .await
            .unwrap_or_default();
        let endpoint = |field: &str| {
            resolve(
                &url,
                probe[field]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| cam[field].as_str()),
            )
        };
        let stream = endpoint("stream_url");
        let snapshot = endpoint("snapshot_url");
        let service = cam["service"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let kind = match service.as_str() {
            _ if stream.as_deref().is_some_and(|s| s.starts_with("rtsp:")) => "rtsp",
            "mjpegstreamer" | "adaptive" | "uv4l-mjpeg" | "ipstream" if stream.is_some() => "mjpeg",
            "webrtc-camerastreamer"
            | "webrtc-go2rtc"
            | "hlsstream"
            | "jmuxer-stream"
            | "iframe" => "unsupported",
            _ if snapshot.is_some() => "snapshot",
            _ => "unsupported",
        };
        rows.push(json!({"source_uid":uid,"name":cam["name"].as_str().filter(|s|!s.is_empty()).unwrap_or("Camera").chars().take(100).collect::<String>(),
            "location":cam["location"].as_str().map(|s|s.chars().take(100).collect::<String>()),
            "service":(!service.is_empty()).then(||service.chars().take(50).collect::<String>()),
            "camera_type":kind,"stream_url":stream,"snapshot_url":snapshot,
            "source_enabled":cam["enabled"].as_bool().unwrap_or(true),"sort_order":order,"last_seen_at":now(),"missing_since":null}));
    }
    Ok(rows)
}

pub(super) async fn sync(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> JsonResult {
    actor.require("printers:update")?;
    actor.printer(pid)?;
    Ok(Json(super::sync_moonraker_cameras(&app, pid).await?))
}

// Discover once per connected configuration. The explicit sync endpoint can
// retry a failed discovery without making a down device block other cameras.
pub(super) async fn run(app: &App) -> ApiResult<()> {
    use futures_util::{StreamExt, stream};
    use std::collections::HashMap;
    let mut previous = HashMap::new();
    loop {
        let mut connected = HashMap::new();
        let mut changed = Vec::new();
        for config in app.db.list("moonraker_printer_configs").await? {
            let Some(pid) = config["printer_id"].as_i64() else {
                continue;
            };
            if app.status(pid).await?["connected"] != true {
                continue;
            }
            if previous.get(&pid) != Some(&config) {
                changed.push(pid);
            }
            connected.insert(pid, config);
        }
        previous = connected;
        stream::iter(changed)
            .for_each_concurrent(4, |pid| async move {
                if sync_moonraker_cameras(app, pid).await.is_err() {
                    tracing::warn!(printer_id = pid, "Moonraker webcam discovery failed");
                }
            })
            .await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

pub async fn sync_moonraker_cameras(app: &App, pid: i64) -> ApiResult<Value> {
    if app.db.get("printers", pid).await?["provider"] != "moonraker" {
        return Err(ApiError::coded(
            400,
            "invalid_provider",
            "Camera discovery requires a Moonraker printer.",
        ));
    }
    let filters = json!({"printer_id":pid});
    let config = app
        .db
        .one("moonraker_printer_configs", filters.clone())
        .await?
        .ok_or_else(|| {
            ApiError::coded(
                400,
                "missing_config",
                "Printer does not have a Moonraker configuration.",
            )
        })?;
    let discovery = timeout(Duration::from_secs(45), discover(app, &config))
        .await
        .map_err(|_| ApiError::coded(502, "timeout", "Moonraker camera discovery timed out."))??;
    let mut tx = app.db.begin().await?;
    let printer = tx.get("printers", pid).await?;
    if printer["provider"] != "moonraker"
        || tx
            .one("moonraker_printer_configs", filters.clone())
            .await?
            .as_ref()
            != Some(&config)
    {
        return Err(ApiError::conflict(
            "Moonraker configuration changed during discovery",
        ));
    }
    let existing = tx.find(TABLE, filters).await?;
    let mut legacy = existing.is_empty() && printer["external_camera_url"].is_string();
    let old = json!({"stream_url":printer["external_camera_url"],"snapshot_url":printer["external_camera_snapshot_url"]});
    let base = moonraker_base(&config);
    // Discovery stores sanitized URLs. Keep a private legacy endpoint as a
    // manual camera instead of replacing it with an unauthenticated one.
    let private = ["stream_url", "snapshot_url"].iter().any(|&field| {
        old[field]
            .as_str()
            .and_then(|raw| Url::parse(raw).ok())
            .is_some_and(|url| !url.username().is_empty() || url.password().is_some())
    });
    let mut seen = HashSet::new();
    for mut row in discovery {
        let uid = row["source_uid"].take();
        seen.insert(uid.as_str().ok_or_else(invalid)?.to_owned());
        if legacy && !private && equivalent(&old, &row, base.as_ref()) {
            row["rotation"] = printer["camera_rotation"].clone();
            row["enabled"] = printer["external_camera_enabled"].clone();
            row["is_primary"] = json!(true);
            legacy = false;
        }
        row.as_object_mut()
            .ok_or_else(invalid)?
            .remove("source_uid");
        tx.upsert(
            TABLE,
            json!({"printer_id":pid,"source":"moonraker","source_uid":uid}),
            row,
        )
        .await?;
    }
    for row in existing {
        if row["source"] == "moonraker"
            && row["missing_since"].is_null()
            && !seen.contains(row["source_uid"].as_str().unwrap_or_default())
        {
            tx.update(TABLE, id(&row)?, json!({"missing_since":now()}))
                .await?;
        }
    }
    if legacy {
        tx.insert(TABLE,json!({"printer_id":pid,"source":"manual","source_uid":Uuid::new_v4(),"name":"Manual camera","stream_url":old["stream_url"],"snapshot_url":old["snapshot_url"],"camera_type":printer["external_camera_type"].as_str().unwrap_or("mjpeg"),"source_enabled":true,"enabled":printer["external_camera_enabled"],"is_primary":true,"rotation":printer["camera_rotation"]})).await?;
    }
    let rows = choose_primary(&mut tx, pid).await?;
    tx.commit().await?;
    Ok(rows.iter().map(response).collect())
}
