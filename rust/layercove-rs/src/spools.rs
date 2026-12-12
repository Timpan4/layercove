//! Spoolman integration and SpoolBuddy's HTTP protocol. Hardware stays on the station.
mod accounting;
mod buddy;
mod integration;
mod inventory;
mod layers;
mod nfc;
mod remote;
mod slots;
mod updates;

use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::StatusCode,
};
use chrono::Utc;
pub(crate) use remote::Spoolman;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

pub(crate) use accounting::{deliver, stage_finish};
pub use accounting::{print_finished, print_started};
pub use buddy::bind_station;

type Reply = ApiResult<Json<Value>>;
const UPDATE: &str = "inventory:update";
const READ: &str = "inventory:read";
const SLOTS: &str = "spoolman_slot_assignments";
const PROFILES: &str = "spoolman_k_profile";
const DEVICES: &str = "spoolbuddy_devices";

pub fn routes(r: &mut laravel::routing::Router) {
    integration::routes(r);
    inventory::routes(r);
    slots::routes(r);
    buddy::routes(r);
    nfc::routes(r);
    updates::routes(r);
}

pub async fn worker(app: App) -> ApiResult<()> {
    // Keep heartbeat expiry independent of network latency and long SSH steps.
    async fn repeat<F: Future<Output = ApiResult<()>>>(seconds: u64, job: impl Fn() -> F) {
        let mut timer = tokio::time::interval(Duration::from_secs(seconds));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            if let Err(e) = job().await {
                tracing::warn!(status=?e.status,"Spool management background operation failed");
            }
        }
    }
    tokio::select! {
        _=app.shutdown.cancelled()=>{},
        _=repeat(15,||buddy::watchdog(&app))=>{},
        _=repeat(5,||updates::process_pending(&app))=>{},
        _=repeat(5,||integration::automatic(&app))=>{},
        _=repeat(15,||accounting::resume(&app))=>{},
        _=repeat(3,||accounting::observe(&app))=>{},
    }
    Ok(())
}

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| string(v).parse().ok())
        .filter(|n: &f64| n.is_finite())
}
fn integer(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| string(v).parse().ok())
}
fn nonempty(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}
fn positive(n: i64) -> ApiResult<i64> {
    if n <= 0 {
        return Err(ApiError::invalid("Expected a positive ID"));
    }
    Ok(n)
}
fn input_id(v: &Value) -> ApiResult<i64> {
    positive(
        v.as_i64()
            .ok_or_else(|| ApiError::invalid("Expected an integer ID"))?,
    )
}
fn bounded(v: &Value, min: f64, max: f64) -> ApiResult<f64> {
    v.as_f64()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| ApiError::invalid("Number outside permitted range"))
}
fn int32(v: &Value) -> ApiResult<i32> {
    v.as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| ApiError::invalid("Expected an integer"))
}
fn validate_text(data: &Value, limits: &[(&str, usize)]) -> ApiResult<()> {
    if !data.is_object() {
        return Err(ApiError::invalid("Expected a JSON object"));
    }
    for (field, max) in limits {
        let v = &data[*field];
        if !v.is_null()
            && !v
                .as_str()
                .is_some_and(|s| s.chars().count() <= *max && !s.contains('\0'))
        {
            return Err(ApiError::invalid(format!("Invalid {field}")));
        }
    }
    Ok(())
}
fn boolean(v: &Value, field: &str, default: bool) -> ApiResult<bool> {
    match v.get(field) {
        None => Ok(default),
        Some(x) => x
            .as_bool()
            .ok_or_else(|| ApiError::invalid(format!("Expected boolean {field}"))),
    }
}

fn ok() -> Reply {
    Ok(Json(json!({"status":"ok"})))
}

async fn enabled(app: &App, key: &str) -> ApiResult<bool> {
    Ok(app
        .db
        .setting(key)
        .await?
        .is_some_and(|v| v.eq_ignore_ascii_case("true")))
}

async fn changed(app: &App) -> ApiResult<()> {
    app.publish(json!({"type":"inventory_changed"})).await
}

// External read/modify/write sequences cannot run in a database transaction.
// A short, token-owned reservation serializes competing replicas and expires
// after cancellation or a crash. Always bound the protected work below expiry.
async fn exclusive<T>(
    app: &App,
    key: &str,
    work: impl Future<Output = ApiResult<T>>,
) -> ApiResult<T> {
    let key = format!("_spools:{key}");
    // The DB is authoritative. A local notification only shortens the wait
    // when the competing request happens to finish on this same listener.
    static RELEASED: tokio::sync::Notify = tokio::sync::Notify::const_new();
    let reserve = async {
        loop {
            let released = RELEASED.notified();
            let mut tx = app.db.begin().await?;
            if tx
                .setting(&key)
                .await?
                .and_then(|s| s.split(':').next()?.parse::<i64>().ok())
                .is_none_or(|t| t <= Utc::now().timestamp())
            {
                let token = format!("{}:{}", Utc::now().timestamp() + 90, uuid::Uuid::new_v4());
                tx.set_setting(&key, &token).await?;
                tx.commit().await?;
                return ApiResult::Ok(token);
            }
            tx.rollback().await?;
            let _ = tokio::time::timeout(Duration::from_millis(200), released).await;
        }
    };
    let token = tokio::time::timeout(Duration::from_secs(10), reserve)
        .await
        .map_err(|_| ApiError::conflict("A Spoolman operation is already in progress"))??;
    let result = tokio::time::timeout(Duration::from_secs(75), work).await;
    app.db
        .delete_where("settings", json!({"key":key,"value":token}))
        .await?;
    RELEASED.notify_waiters();
    result.map_err(|_| ApiError::unavailable("Spoolman operation timed out"))?
}

/// Fetch the original Spoolman record for the queue's preflight checks.
pub async fn get_spool(app: &App, spool_id: i64) -> ApiResult<Value> {
    Spoolman::new(app).await?.spool(positive(spool_id)?).await
}
