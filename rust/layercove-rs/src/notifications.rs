//! Notification delivery, printer automation and the external API-key webhooks.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Path, Query},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

mod automation;
mod delivery;
mod devices;
mod discovery;
mod events;
mod mqtt;
mod plugs;
mod providers;
mod templates;
mod webhook;

pub use automation::{turn_off, worker};
pub(crate) use devices::status as plug_status;
pub use events::{DeliveryQueue, on_event};
pub(crate) use plugs::{script as plug_script, switch as switch_plug};

const PLUGS: &str = "smart_plugs";
const PROVIDERS: &str = "notification_providers";
const LOGS: &str = "notification_logs";
const DIGEST: &str = "notification_digest_queue";
const STATE: &str = "notification_state";
const MASK: &str = "********";
type Response = ApiResult<Json<Value>>;

pub fn routes(r: &mut laravel::routing::Router) {
    providers::routes(r);
    templates::routes(r);
    plugs::routes(r);
    discovery::routes(r);
    webhook::routes(r);
}

fn string<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

fn nonempty<'a>(v: &'a Value, k: &str, default: &'a str) -> &'a str {
    v[k].as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default)
}

fn parse_time(v: &Value) -> Option<DateTime<Utc>> {
    let s = v.as_str()?;
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.to_utc())
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(&s.replace('T', " "), "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|d| d.and_utc())
        })
}

fn local_time() -> DateTime<chrono::FixedOffset> {
    local_at(Utc::now())
}

fn local_at(time: DateTime<Utc>) -> DateTime<chrono::FixedOffset> {
    if let Some(tz) = std::env::var("TZ")
        .ok()
        .and_then(|s| s.parse::<chrono_tz::Tz>().ok())
    {
        time.with_timezone(&tz).fixed_offset()
    } else {
        time.with_timezone(&chrono::Local).fixed_offset()
    }
}

fn time_field(v: &mut Value, key: &str, strict: bool) -> ApiResult<()> {
    if v[key].is_null() {
        return Ok(());
    }
    let invalid = || ApiError::invalid("Time must be in HH:MM format (e.g., 22:00)");
    let (h, m) = string(v, key).split_once(':').ok_or_else(invalid)?;
    if strict && (h.len() != 2 || m.len() != 2) {
        return Err(invalid());
    }
    let h = h.parse::<u8>().map_err(|_| invalid())?;
    let m = m.parse::<u8>().map_err(|_| invalid())?;
    if h > 23 || m > 59 {
        return Err(invalid());
    }
    v[key] = json!(format!("{h:02}:{m:02}"));
    Ok(())
}

fn text_field(v: &Value, key: &str, max: usize) -> ApiResult<()> {
    let value = required(v, key)?;
    if value.chars().count() > max {
        return Err(ApiError::invalid(format!("{key} is too long")));
    }
    Ok(())
}

fn printer_scope(actor: &Actor, row: &Value) -> ApiResult<()> {
    if let Some(pid) = row["printer_id"].as_i64() {
        actor.printer(pid)?;
    } else if !row["printer_id"].is_null() {
        return Err(ApiError::invalid("Invalid printer_id"));
    } else if actor.printer_ids.is_some() {
        return Err(ApiError::forbidden("Printer access required"));
    }
    Ok(())
}

async fn validate_printer(tx: &mut Tx, actor: &Actor, row: &Value) -> ApiResult<()> {
    printer_scope(actor, row)?;
    if let Some(pid) = row["printer_id"].as_i64()
        && tx.one("printers", json!({"id":pid})).await?.is_none()
    {
        return Err(ApiError::bad("Printer not found"));
    }
    Ok(())
}

fn merge(target: &mut Value, fields: Value) {
    if let (Some(t), Value::Object(f)) = (target.as_object_mut(), fields) {
        t.extend(f)
    }
}

async fn state(app: &App, key: &str) -> ApiResult<Value> {
    Ok(app
        .db
        .one(STATE, json!({"key":key}))
        .await?
        .map(|mut row| row["value"].take())
        .unwrap_or_default())
}

async fn save_state(app: &App, key: &str, value: Value) -> ApiResult<()> {
    app.db
        .upsert(
            STATE,
            json!({"key":key}),
            json!({"value":value,"updated_at":now()}),
        )
        .await?;
    Ok(())
}

async fn setting(app: &App, k: &str) -> ApiResult<String> {
    let raw = app.db.setting(k).await?.unwrap_or_default();
    if raw.starts_with("fernet:") {
        app.decrypt(&raw)
    } else {
        Ok(raw)
    }
}
