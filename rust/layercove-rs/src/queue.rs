//! Durable print queue, archive run log and dispatch worker.
mod batches;
mod drying;
mod items;
mod lifecycle;
mod log;
mod material;
mod preparation;
mod scheduler;
pub(crate) mod source;
pub use items::{enqueue, enqueue_calibration};
pub use scheduler::worker;

use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now};
use axum::{
    Extension, Json,
    extract::{Path, Query},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

const QUEUE: &str = "print_queue";
const LOG: &str = "print_log_entries";
const BATCHES: &str = "print_batches";
const ARCHIVES: &str = "print_archives";
const LIBRARY: &str = "library_files";
const CONFIRMATIONS: &str = "print_material_confirmations";
const PREVIOUS_FAILURE: &str = "Previous print failed or was aborted";
type Response = ApiResult<Json<Value>>;

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/queue", items::list);
    r.post("/queue", items::create);
    r.post("/queue/material-check", items::material_check);
    r.patch("/queue/bulk", items::bulk);
    r.post("/queue/reorder", items::reorder);
    r.get("/queue/batches", batches::list);
    r.post("/queue/batches", batches::create);
    r.get("/queue/batches/{batch_id}", batches::show);
    r.delete("/queue/batches/{batch_id}", batches::cancel);
    r.post("/queue/batches/{batch_id}/ungroup", batches::ungroup);
    r.post("/queue/printer/{printer_id}/resume", items::resume);
    r.get("/queue/{item_id}", items::show);
    r.patch("/queue/{item_id}", items::update);
    r.delete("/queue/{item_id}", items::delete);
    r.post("/queue/{item_id}/cancel", items::cancel);
    r.post("/queue/{item_id}/stop", items::stop);
    r.post("/queue/{item_id}/start", items::start);
    r.get("/print-log", log::list);
    r.get("/print-log/{entry_id}/thumbnail", log::thumbnail);
    r.patch("/print-log/{entry_id}", log::update);
    r.delete("/print-log/{entry_id}", log::delete);
    r.delete("/print-log", log::clear);
}

fn owner(row: &Value) -> Option<i64> {
    row["created_by_id"].as_i64()
}
fn attribution(row: &Value) -> Option<i64> {
    owner(row).or_else(|| row["started_by_id"].as_i64())
}
fn scope(actor: &Actor, row: &Value) -> ApiResult<()> {
    if let Some(pid) = row["printer_id"].as_i64() {
        actor.printer(pid)
    } else if actor.printer_ids.is_some() {
        Err(ApiError::forbidden("Printer outside API key scope"))
    } else {
        Ok(())
    }
}
fn require_any(actor: &Actor, action: &str) -> ApiResult<()> {
    if actor.has(&format!("{action}_all")) {
        Ok(())
    } else {
        actor.require(&format!("{action}_own"))
    }
}
fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn timestamp(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.to_utc())
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(&s.replace('T', " "), "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|d| d.and_utc())
        })
}

fn decode_arrays(item: &mut Value) {
    for key in [
        "nozzle_mapping",
        "nozzles_info",
        "ams_mapping",
        "filament_overrides",
        "required_filament_types",
    ] {
        if let Some(raw) = item[key].as_str() {
            item[key] = serde_json::from_str::<Value>(raw)
                .ok()
                .filter(|v| {
                    v.as_array().is_some_and(|a| {
                        a.iter().all(|n| match key {
                            "nozzle_mapping" | "ams_mapping" => n.is_i64(),
                            "required_filament_types" => n.is_string(),
                            _ => n.is_object(),
                        })
                    })
                })
                .unwrap_or(Value::Null);
        }
    }
}

async fn username(app: &App, uid: Option<i64>) -> ApiResult<Value> {
    if let Some(uid) = uid {
        return Ok(app.db.get("users", uid).await?["username"].take());
    }
    Ok(Value::Null)
}
