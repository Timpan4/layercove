use std::{net::IpAddr, time::Duration};

use axum::{
    Extension, Json,
    extract::Path,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::{Host, Url};

use super::{TOKENS, text};
use crate::{Actor, ApiError, ApiResult, App, fields};

pub(super) const TABLE: &str = "oidc_providers";
const OUTPUT: &[&str] = &[
    "id",
    "name",
    "issuer_url",
    "client_id",
    "scopes",
    "is_enabled",
    "auto_create_users",
    "auto_link_existing_accounts",
    "email_claim",
    "require_email_verified",
    "icon_url",
    "default_group_id",
    "is_autologin",
];
const ICON_FIELDS: &[&str] = &["icon_url", "icon_data", "icon_content_type", "icon_etag"];
const MAX_BYTES: usize = 1024 * 1024;
const MIME_TYPES: &[&str] = &["image/png", "image/jpeg", "image/webp", "image/gif"];

fn present(provider: &Value) -> Value {
    let mut result = fields(provider, OUTPUT);
    result["has_icon"] = json!(!provider["icon_content_type"].is_null());
    result
}

fn missing() -> ApiError {
    ApiError::not_found("Provider not found")
}

pub(super) async fn public(Extension(app): Extension<App>) -> ApiResult<Json<Vec<Value>>> {
    let rows = app.db.find(TABLE, json!({"is_enabled":true})).await?;
    Ok(Json(rows.iter().map(present).collect()))
}

pub(super) async fn all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Value>>> {
    actor.require("settings:read")?;
    Ok(Json(
        app.db.list(TABLE).await?.iter().map(present).collect(),
    ))
}

fn public_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(addr) => {
            let [a, b, c, _] = addr.octets();
            !(addr.is_private()
                || addr.is_loopback()
                || addr.is_link_local()
                || addr.is_documentation()
                || a == 0
                || a >= 224
                || matches!(
                    (a, b, c),
                    (100, 64..=127, _) | (192, 0, 0) | (192, 88, 99) | (198, 18 | 19, _)
                ))
        }
        IpAddr::V6(addr) => {
            let [a, b, ..] = addr.segments();
            // Global unicast, excluding special-purpose, documentation and 6to4.
            (0x2000..=0x3fff).contains(&a)
                && !matches!(
                    (a, b),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0xfff)
                )
        }
    }
}

fn https(value: &str, key: &str) -> ApiResult<Url> {
    if !value.starts_with("https://") {
        return Err(ApiError::invalid(format!("{key} must start with https://")));
    }
    // URL parsing canonicalizes numeric host encodings to a dotted IPv4
    // address. Preserve the icon policy's explicit rejection of those forms.
    let raw_host = value["https://".len()..]
        .split(['/', ':', '?', '#'])
        .next()
        .unwrap_or_default();
    if key == "icon_url"
        && (raw_host.bytes().all(|b| b.is_ascii_digit())
            || raw_host
                .to_ascii_lowercase()
                .strip_prefix("0x")
                .is_some_and(|s| s.bytes().all(|b| b.is_ascii_hexdigit())))
    {
        return Err(ApiError::invalid(
            "icon_url must not use numeric-encoded IP addresses",
        ));
    }
    let url = Url::parse(value).map_err(|_| ApiError::invalid(format!("Invalid {key}")))?;
    let allowed = match url.host() {
        Some(Host::Domain(host)) => host.trim_end_matches('.') != "localhost",
        Some(Host::Ipv4(ip)) => public_ip(ip.into()),
        Some(Host::Ipv6(ip)) => public_ip(ip.into()),
        None => false,
    };
    if !allowed || url.password().is_some() || !url.username().is_empty() {
        return Err(ApiError::invalid(format!(
            "{key} must point to a public HTTPS address"
        )));
    }
    Ok(url)
}

fn changes(app: &App, input: &Value, create: bool) -> ApiResult<Value> {
    if !input.is_object() {
        return Err(ApiError::invalid("Expected a JSON object"));
    }
    let mut data = if create {
        json!({"scopes":"openid email profile","email_claim":"email","require_email_verified":true,
            "auto_create_users":false,"auto_link_existing_accounts":false,"is_enabled":true,"is_autologin":false})
    } else {
        json!({})
    };
    for (field, max) in [
        ("name", 100),
        ("issuer_url", 500),
        ("client_id", 256),
        ("client_secret", 512),
        ("scopes", 256),
        ("email_claim", 64),
    ] {
        let omitted_default = input.get(field).is_none() && data.get(field).is_some();
        if omitted_default || (!create && input[field].is_null()) {
            continue;
        }
        let value = text(input, field, max)?;
        match field {
            "issuer_url" => {
                let url = https(value, field)?;
                if url.query().is_some() || url.fragment().is_some() {
                    return Err(ApiError::invalid("Invalid issuer_url"));
                }
                data[field] = json!(value);
            }
            "client_secret" => data[field] = json!(app.encrypt(value)?),
            "scopes" if !value.split_whitespace().any(|v| v == "openid") => {
                return Err(ApiError::invalid("scopes must include 'openid'"));
            }
            "email_claim"
                if !value
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphabetic)
                    || !value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) =>
            {
                return Err(ApiError::invalid("Invalid claim name"));
            }
            _ => data[field] = json!(value),
        }
    }
    for key in [
        "is_enabled",
        "is_autologin",
        "require_email_verified",
        "auto_create_users",
        "auto_link_existing_accounts",
    ] {
        if let Some(value) = input.get(key) {
            if value.is_null() && !create {
                continue;
            }
            if !value.is_boolean() {
                return Err(ApiError::invalid(format!("Invalid {key}")));
            }
            data[key] = value.clone();
        }
    }
    if let Some(group) = input.get("default_group_id") {
        if !group.is_null() && !group.is_i64() {
            return Err(ApiError::invalid("Invalid default_group_id"));
        }
        data["default_group_id"] = group.clone();
    }
    if let Some(icon) = input.get("icon_url") {
        if icon.is_null() {
            for field in ICON_FIELDS {
                data[*field] = Value::Null;
            }
        } else {
            https(text(input, "icon_url", 8192)?, "icon_url")?;
            data["icon_url"] = icon.clone();
        }
    }
    Ok(data)
}

fn check_link_policy(data: &Value, current: &Value) -> ApiResult<()> {
    let get = |key: &str| data.get(key).unwrap_or(&current[key]);
    if get("auto_link_existing_accounts") == true
        && (get("email_claim") != "email" || get("require_email_verified") != true)
    {
        return Err(ApiError::invalid(
            "auto_link_existing_accounts requires email_claim='email' and require_email_verified=True",
        ));
    }
    Ok(())
}

pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.require("settings:update")?;
    Ok((
        StatusCode::CREATED,
        Json(save(&app, None, &input, false).await?),
    ))
}

pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:update")?;
    Ok(Json(save(&app, Some(pid), &input, false).await?))
}

async fn save(app: &App, pid: Option<i64>, input: &Value, refresh: bool) -> ApiResult<Value> {
    let mut data = changes(app, input, pid.is_none())?;
    let previous = if let Some(pid) = pid {
        app.db
            .one(TABLE, json!({"id":pid}))
            .await?
            .ok_or_else(missing)?
    } else {
        Value::Null
    };
    check_link_policy(&data, &previous)?;
    if refresh {
        if previous["icon_url"].as_str().is_none_or(str::is_empty) {
            return Err(ApiError::bad("Provider has no icon_url to refresh"));
        }
        data["icon_url"] = previous["icon_url"].clone();
    }
    if let Some(icon) = data["icon_url"].as_str()
        && (refresh || previous["icon_url"] != icon || previous["icon_content_type"].is_null())
    {
        let (bytes, mime) = fetch_icon(icon).await?;
        data["icon_content_type"] = json!(mime);
        data["icon_etag"] = json!(hex::encode(Sha256::digest(&bytes)));
        data["icon_data"] = json!(STANDARD.encode(bytes));
    }
    let mut tx = app.db.begin().await?;
    if let Some(pid) = pid {
        let current = tx
            .one(TABLE, json!({"id":pid}))
            .await?
            .ok_or_else(missing)?;
        if data.get("icon_url").is_some() && current["icon_url"] != previous["icon_url"] {
            return Err(ApiError::conflict(
                "Provider icon changed. Please try again.",
            ));
        }
        check_link_policy(&data, &current)?;
        if data.get("issuer_url").is_some() && data["issuer_url"] != current["issuer_url"] {
            if tx
                .one("user_oidc_links", json!({"provider_id":pid}))
                .await?
                .is_some()
            {
                return Err(ApiError::conflict(
                    "Cannot change issuer while accounts are linked",
                ));
            }
            tx.delete_where(TOKENS, json!({"token_type":"oidc_state","provider_id":pid}))
                .await?;
        }
    }
    if let Some(group) = data["default_group_id"].as_i64()
        && tx.one("groups", json!({"id":group})).await?.is_none()
    {
        return Err(ApiError::invalid(
            "default_group_id references a non-existent group",
        ));
    }
    if data["is_autologin"] == true {
        tx.update_where(
            TABLE,
            json!({"is_autologin":true}),
            json!({"is_autologin":false}),
        )
        .await?;
    }
    let row = if let Some(pid) = pid {
        if data == json!({}) {
            tx.get(TABLE, pid).await?
        } else {
            tx.update(TABLE, pid, data).await?
        }
    } else {
        tx.insert(TABLE, data).await?
    };
    tx.commit().await?;
    Ok(present(&row))
}

pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    tx.delete_where("user_oidc_links", json!({"provider_id":pid}))
        .await?;
    tx.delete_where(TOKENS, json!({"token_type":"oidc_state","provider_id":pid}))
        .await?;
    if tx.delete_where(TABLE, json!({"id":pid})).await? == 0 {
        return Err(missing());
    }
    tx.commit().await?;
    Ok(Json(json!({"message":"Provider deleted"})))
}

pub(super) async fn delete_icon(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> ApiResult<StatusCode> {
    actor.require("settings:update")?;
    let mut clear = json!({});
    for field in ICON_FIELDS {
        clear[*field] = Value::Null;
    }
    if app.db.update_where(TABLE, json!({"id":pid}), clear).await? == 0 {
        return Err(missing());
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn refresh_icon(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:update")?;
    Ok(Json(save(&app, Some(pid), &json!({}), true).await?))
}

pub(super) async fn icon(
    Extension(app): Extension<App>,
    Path(pid): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let missing = || ApiError::not_found("Icon not found");
    let provider = app
        .db
        .one(TABLE, json!({"id":pid,"is_enabled":true}))
        .await?
        .ok_or_else(missing)?;
    let mime = provider["icon_content_type"]
        .as_str()
        .filter(|s| MIME_TYPES.contains(s))
        .ok_or_else(missing)?;
    let data = provider["icon_data"].as_str().ok_or_else(missing)?;
    let etag = format!(
        "\"{}\"",
        provider["icon_etag"].as_str().ok_or_else(missing)?
    );
    let cache = [
        (header::ETAG, etag.as_str()),
        (header::CACHE_CONTROL, "public, max-age=3600"),
    ];
    let matches = headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|s| s.to_str().ok())
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .any(|s| s == "*" || s.strip_prefix("W/").unwrap_or(s) == etag);
    if matches {
        return Ok((StatusCode::NOT_MODIFIED, cache).into_response());
    }
    let bytes = STANDARD.decode(data).map_err(|_| missing())?;
    Ok((cache, [(header::CONTENT_TYPE, mime)], bytes).into_response())
}

fn content_type(response: &reqwest::Response, url: &Url) -> ApiResult<String> {
    let raw = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if MIME_TYPES.contains(&raw.as_str()) {
        return Ok(raw);
    }
    if raw == "application/octet-stream" {
        let path = url.path().to_ascii_lowercase();
        let kind = match path.rsplit_once('.').map(|(_, ext)| ext) {
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("gif") => "image/gif",
            _ => {
                return Err(ApiError::bad(
                    "Icon URL returned application/octet-stream with no image extension",
                ));
            }
        };
        return Ok(kind.to_owned());
    }
    Err(ApiError::bad("Icon URL returned unsupported content-type"))
}

async fn fetch_icon(value: &str) -> ApiResult<(Vec<u8>, String)> {
    let url = https(value, "icon_url")?;
    let host = url
        .host_str()
        .ok_or_else(|| ApiError::bad("Invalid icon URL"))?;
    let timeout = Duration::from_secs(10);
    // Pin the checked DNS results while retaining the original TLS SNI and Host.
    let addresses = tokio::time::timeout(
        timeout,
        tokio::net::lookup_host((host.trim_matches(['[', ']']), url.port().unwrap_or(443))),
    )
    .await
    .map_err(|_| ApiError::bad("Icon fetch timed out"))?
    .map_err(|_| ApiError::bad("Icon host could not be resolved"))?
    .collect::<Vec<_>>();
    if addresses.is_empty() || addresses.iter().any(|a| !public_ip(a.ip())) {
        return Err(ApiError::bad(
            "icon URL must resolve only to public addresses",
        ));
    }
    let failed = |_: reqwest::Error| ApiError::bad("Icon fetch failed");
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .timeout(timeout)
        .build()
        .map_err(failed)?;
    let mut response = client.get(url.clone()).send().await.map_err(failed)?;
    if response.status() != StatusCode::OK {
        return Err(ApiError::bad(format!(
            "Icon URL returned HTTP {}",
            response.status().as_u16()
        )));
    }
    let mime = content_type(&response, &url)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if chunk.len() > MAX_BYTES - bytes.len() {
            return Err(ApiError::bad("Icon exceeds 1024 KB cap"));
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return Err(ApiError::bad("Icon URL returned an empty body"));
    }
    Ok((bytes, mime))
}
