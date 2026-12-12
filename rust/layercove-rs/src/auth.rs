//! Authentication for the v1 API. Sessions identify users, never privileges.
//! Revocations, group membership and API-key scopes come from the shared DB.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use laravel::routing::Router;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use subtle::ConstantTimeEq;

mod accounts;
mod credentials;
mod directory;
mod groups;
mod keys;
mod mail;
mod permissions;
mod sessions;
mod tokens;

pub(crate) use accounts::{queue_calibration_cleanup, retry_calibration_cleanup};
pub use credentials::{hash_password, verify_password};
pub use keys::bootstrap_kiosk;
pub(crate) use keys::is_kiosk;
pub use mail::send_email;
pub use permissions::seed;
pub(crate) use sessions::fingerprint as key_fingerprint;
pub(crate) use sessions::{https, set_cookie};
pub use sessions::{login_response, oidc_login_response, verified_login_response};
pub use tokens::{camera_stream_token, consume_slicer_download, slicer_download_token};

pub fn routes(r: &mut Router) {
    sessions::routes(r);
    accounts::routes(r);
    groups::routes(r);
    keys::routes(r);
    tokens::routes(r);
    mail::routes(r);
    directory::routes(r);
}

fn invalid_credentials() -> ApiError {
    ApiError::unauthorized("Could not validate credentials")
}

fn enabled(value: Option<String>) -> bool {
    value.is_some_and(|s| s.eq_ignore_ascii_case("true"))
}

fn datetime(value: &Value) -> ApiResult<DateTime<Utc>> {
    let s = value
        .as_str()
        .ok_or_else(|| ApiError::invalid("Expected timestamp"))?;
    if let Ok(date) = DateTime::parse_from_rfc3339(s) {
        return Ok(date.to_utc());
    }
    NaiveDateTime::parse_from_str(&s.replace(' ', "T"), "%Y-%m-%dT%H:%M:%S%.f")
        .map(|t| t.and_utc())
        .map_err(|_| ApiError::invalid("Invalid timestamp"))
}

fn bounded<'a>(input: &'a Value, key: &str, max: usize) -> ApiResult<&'a str> {
    input[key]
        .as_str()
        .filter(|v| !v.trim().is_empty() && v.chars().count() <= max && !v.contains('\0'))
        .ok_or_else(|| ApiError::invalid(format!("Invalid {key}")))
}

fn optional_text(input: &Value, key: &str, max: usize) -> ApiResult<()> {
    if !input[key].is_null() {
        bounded(input, key, max)?;
    }
    Ok(())
}

fn account(row: &Value, groups: &[Value]) -> ApiResult<Actor> {
    if row["is_active"] != true {
        return Err(invalid_credentials());
    }
    let mut actor = anonymous(true);
    actor.user_id = Some(id(row)?);
    actor.username = Some(required(row, "username")?.into());
    actor.is_admin = row["role"] == "admin" || groups.iter().any(|g| g["name"] == "Administrators");
    actor.permissions = permissions_for(groups)
        .into_iter()
        .map(str::to_owned)
        .collect();
    Ok(actor)
}

fn permissions_for(groups: &[Value]) -> BTreeSet<&str> {
    groups
        .iter()
        .flat_map(|g| g["permissions"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

async fn user_groups(app: &App, uid: i64) -> ApiResult<Vec<Value>> {
    let memberships = app.db.find("user_groups", json!({"user_id":uid})).await?;
    let mut groups = Vec::with_capacity(memberships.len());
    for m in memberships {
        let gid = m["group_id"]
            .as_i64()
            .ok_or_else(|| ApiError::internal("Invalid group reference"))?;
        groups.push(app.db.get("groups", gid).await?);
    }
    Ok(groups)
}

fn present_user(user: &Value, groups: &[Value]) -> Value {
    let mut out = fields(
        user,
        &[
            "id",
            "username",
            "email",
            "role",
            "is_active",
            "auth_source",
            "created_at",
        ],
    );
    out["is_admin"] =
        json!(user["role"] == "admin" || groups.iter().any(|g| g["name"] == "Administrators"));
    out["groups"] = json!(
        groups
            .iter()
            .map(|g| fields(g, &["id", "name"]))
            .collect::<Vec<_>>()
    );
    out["permissions"] = json!(permissions_for(groups));
    out
}

pub async fn user_response(app: &App, user: &Value) -> ApiResult<Value> {
    Ok(present_user(user, &user_groups(app, id(user)?).await?))
}

fn anonymous(auth_enabled: bool) -> Actor {
    Actor {
        user_id: None,
        username: None,
        is_admin: false,
        auth_enabled,
        permissions: HashSet::new(),
        api_key_id: None,
        printer_ids: None,
    }
}

fn public(method: &Method, parts: &[&str]) -> bool {
    match *method {
        Method::GET | Method::HEAD => matches!(
            parts,
            ["auth","status"]|["auth","advanced-auth"|"ldap","status"]|
            ["auth","oidc","providers"|"callback"]|["auth","oidc","providers",_,"icon"]|["auth","oidc","authorize",_]|
            ["settings","ui-preferences"|"default-sidebar-order"]|["system","appliance"]|["updates","version"]|
            ["slicer","printer-models"]|["makerworld","thumbnail"]|["health"]|
            // The route verifies its own one-shot URL, nonce or metrics credential.
            ["archives",_,"dl"|"source-dl",_,_]|["library","files",_,"dl",_,_]|["obico","cached-frame",_]|["metrics"]
        ),
        Method::POST => matches!(
            parts,
            ["auth", "setup" | "login" | "logout" | "forgot-password"]
                | ["auth", "forgot-password", "confirm"]
                | ["auth", "2fa", "email", "send"]
                | ["auth", "2fa", "verify"]
                | ["auth", "oidc", "exchange"]
        ),
        _ => false,
    }
}

fn media(parts: &[&str]) -> bool {
    matches!(
        parts,
        [
            "archives",
            _,
            "thumbnail" | "timelapse" | "qrcode" | "plate-preview"
        ] | ["archives", _, "photos" | "plate-thumbnail", _]
            | ["archives", _, "project-image", _, ..]
            | ["library", "files", _, "thumbnail"]
            | ["library", "files", _, "plate-thumbnail", _]
            | ["printers", _, "cover"]
            | ["printers", _, "files", "plate-thumbnail", _]
            | ["projects", _, "cover-image"]
            | ["external-links", _, "icon"]
            | ["print-log", _, "thumbnail"]
    )
}

fn camera(parts: &[&str]) -> Option<bool> {
    match parts {
        ["printers", _, "camera", "stream" | "snapshot"]
        | ["printers", _, "cameras", _, "stream" | "snapshot"] => Some(true),
        [
            "printers",
            _,
            "camera",
            "plate-detection",
            "references",
            _,
            "thumbnail",
        ] => Some(false),
        _ => None,
    }
}

fn header_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = header_value(headers, "authorization")?.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then_some(token.trim())
}

pub(crate) fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|s| s.to_str().ok())
        .flat_map(|s| s.split(';'))
        .filter_map(|s| s.trim().split_once('='))
        .find_map(|(k, v)| (k == name).then_some(v))
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    bearer(headers).or_else(|| cookie(headers, "layercove_session"))
}

fn check_printer(actor: Actor, parts: &[&str]) -> ApiResult<Actor> {
    if actor.printer_ids.is_some() {
        for pair in parts.windows(2) {
            if matches!(pair[0], "printer" | "printers") {
                // Match the router's decoded integer even when the path is percent encoded.
                let decoded = url::form_urlencoded::parse(pair[1].as_bytes())
                    .next()
                    .map(|(k, _)| k);
                if let Some(pid) = decoded.and_then(|s| s.parse::<i64>().ok()) {
                    actor.printer(pid)?;
                }
            }
        }
    }
    Ok(actor)
}

/// Resolve credentials at the HTTP boundary. Only explicitly named read
/// routes accept scoped URL credentials. An API key never inherits its owner’s role.
pub async fn authenticate(
    app: &App,
    headers: &HeaderMap,
    uri: &Uri,
    method: &Method,
) -> ApiResult<Actor> {
    let path = uri
        .path()
        .strip_prefix("/api/v1/")
        .unwrap_or_else(|| uri.path().trim_start_matches('/'));
    let parts: Vec<_> = path.trim_end_matches('/').split('/').collect();
    let parts = parts.as_slice();
    let active = enabled(app.db.setting("auth_enabled").await?);
    let read = matches!(*method, Method::GET | Method::HEAD);
    let webhook = matches!(parts, ["webhook", ..]);
    let raw_key = header_value(headers, "x-api-key")
        .or_else(|| bearer(headers).filter(|s| s.starts_with("bb_")));
    if !read
        && !matches!(*method, Method::OPTIONS)
        && raw_key.is_none()
        && bearer(headers).is_none()
    {
        sessions::guard_csrf(app, headers, active)?;
    }
    if public(method, parts) {
        return Ok(anonymous(active));
    }
    if let Some(raw) = raw_key {
        if matches!(
            parts,
            [
                "auth",
                "2fa" | "oidc" | "disable" | "tokens" | "long-lived-tokens",
                ..
            ] | ["users", "me", ..]
        ) {
            return Err(ApiError::forbidden("User session required"));
        }
        let actor = keys::authenticate(app, raw).await?;
        return check_printer(actor, parts);
    }
    if !active && !webhook && parts != ["auth", "me"] && parts != ["users", "me", "change-password"]
    {
        return Ok(anonymous(false));
    }
    if webhook {
        return Err(ApiError::unauthorized("API key required"));
    }
    if read
        && !headers.contains_key(header::AUTHORIZATION)
        && let Some((_, token)) =
            url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
                .find(|(k, _)| k == "token")
    {
        let actor = if parts == ["ws"] {
            tokens::websocket_actor(app, &token).await?
        } else if let Some(long_lived) = camera(parts) {
            tokens::camera_actor(app, &token, long_lived).await?
        } else if media(parts) {
            sessions::media_actor(app, &token).await?
        } else {
            return Err(invalid_credentials());
        };
        return check_printer(actor, parts);
    }
    if headers.contains_key(header::AUTHORIZATION) && bearer(headers).is_none() {
        return Err(invalid_credentials());
    }
    let raw =
        session_token(headers).ok_or_else(|| ApiError::unauthorized("Authentication required"))?;
    sessions::session_actor(app, raw).await
}

/// Rehydrate a queued job's original authority without promoting a key to
/// the permissions of its owner or granting enabled-mode access anonymously.
pub async fn reload_actor(
    app: &App,
    user_id: Option<i64>,
    api_key_id: Option<i64>,
) -> ApiResult<Actor> {
    if let Some(kid) = api_key_id {
        return keys::by_id(app, kid).await;
    }
    if !enabled(app.db.setting("auth_enabled").await?) {
        return Ok(anonymous(false));
    }
    let uid = user_id.ok_or_else(invalid_credentials)?;
    let user = app
        .db
        .one("users", json!({"id":uid}))
        .await?
        .ok_or_else(invalid_credentials)?;
    account(&user, &user_groups(app, uid).await?)
}
