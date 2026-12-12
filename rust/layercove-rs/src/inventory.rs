//! Local spool inventory, filament catalogs, purchasing and printable labels.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::StatusCode,
};
use laravel::routing::Router;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

mod accounting;
mod assignments;
mod catalog;
mod csv_io;
mod filaments;
mod forecast;
mod labels;
pub(crate) mod locations;
mod preset;
mod rfid;
mod spools;

pub use accounting::record_usage;
pub use assignments::worker;
pub use catalog::seed;
pub(crate) use preset::guard_assignment;

const READ: &str = "inventory:read";
const UPDATE: &str = "inventory:update";
type Response = ApiResult<Json<Value>>;

pub fn routes(r: &mut Router) {
    spools::routes(r);
    assignments::routes(r);
    accounting::routes(r);
    locations::routes(r);
    catalog::routes(r);
    filaments::routes(r);
    forecast::routes(r);
    csv_io::routes(r);
    labels::routes(r);
}

async fn changed(app: &App) -> ApiResult<()> {
    app.publish(json!({"type":"inventory_changed"})).await
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn number(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

fn invalid(key: &str) -> ApiError {
    ApiError::invalid(format!("Invalid {key}"))
}

fn validate_text(data: &Value, fields: &[(&str, usize)]) -> ApiResult<()> {
    for &(key, max) in fields {
        let v = &data[key];
        if !v.is_null()
            && !v
                .as_str()
                .is_some_and(|s| s.chars().count() <= max && !s.contains('\0'))
        {
            return Err(invalid(key));
        }
    }
    Ok(())
}

fn validate_numbers(data: &Value, integers: &[&str], floats: &[&str]) -> ApiResult<()> {
    for &key in integers {
        if !data[key].is_null() && !data[key].as_i64().is_some_and(|n| i32::try_from(n).is_ok()) {
            return Err(invalid(key));
        }
    }
    for &key in floats {
        if !data[key].is_null() && !data[key].is_number() {
            return Err(invalid(key));
        }
    }
    Ok(())
}

fn overlay(mut defaults: Value, input: Value) -> Value {
    if let (Some(dst), Value::Object(src)) = (defaults.as_object_mut(), input) {
        dst.extend(src);
    }
    defaults
}

fn sort_by(rows: &mut [Value], keys: &[&str]) {
    rows.sort_by(|a, b| {
        keys.iter()
            .map(|&k| a[k].as_str())
            .cmp(keys.iter().map(|&k| b[k].as_str()))
            .then_with(|| a["id"].as_i64().cmp(&b["id"].as_i64()))
    });
}

fn valid_hex(s: &str) -> bool {
    matches!(s.len(), 6 | 8) && s.bytes().all(|c| c.is_ascii_hexdigit())
}

fn normalize_colors(data: &mut Value) -> ApiResult<()> {
    if !data["extra_colors"].is_null() {
        let raw = data["extra_colors"]
            .as_str()
            .ok_or_else(|| invalid("extra_colors"))?;
        let parts: Vec<_> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.trim_start_matches('#'))
            .take(9)
            .collect();
        if parts.len() > 8 || !parts.iter().all(|c| valid_hex(c)) {
            return Err(invalid("extra_colors"));
        }
        data["extra_colors"] =
            json!((!parts.is_empty()).then(|| parts.join(",").to_ascii_lowercase()));
    }
    if !data["effect_type"].is_null() {
        let effect = data["effect_type"]
            .as_str()
            .ok_or_else(|| invalid("effect_type"))?
            .trim()
            .to_lowercase()
            .replace(['_', ' '], "-");
        data["effect_type"] = match effect.as_str() {
            "" => Value::Null,
            "sparkle" | "wood" | "marble" | "glow" | "matte" | "silk" | "galaxy" | "rainbow"
            | "metal" | "translucent" | "gradient" | "dual-color" | "tri-color" | "multicolor" => {
                Value::String(effect)
            }
            _ => return Err(invalid("effect_type")),
        };
    }
    Ok(())
}

fn accessible(actor: &Actor, row: &Value) -> bool {
    actor.printer_ids.as_ref().is_none_or(|ids| {
        row["printer_id"]
            .as_i64()
            .is_some_and(|pid| ids.contains(&pid))
    })
}

async fn spool(tx: &mut Tx, sid: i64) -> ApiResult<Value> {
    tx.one("spool", json!({"id":sid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Spool not found"))
}

fn deleted() -> Json<Value> {
    Json(json!({"status":"deleted"}))
}
