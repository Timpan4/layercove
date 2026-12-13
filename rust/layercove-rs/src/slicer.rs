//! Durable slicing. Only the elected worker makes slice requests. Any web
//! replica can submit, inspect or cancel work using the shared database.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;

mod calibration;
mod catalog;
mod jobs;
mod output;
mod pipelines;
mod project;
mod request;
mod sidecar;

pub use jobs::{slice, worker};
pub use sidecar::orca_url;

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/slice-jobs/{job_id}", jobs::get);
    r.post("/slice-jobs/{job_id}/reslice-request", jobs::reslice);
    r.get("/slicer/capabilities", sidecar::capabilities);
    r.get("/slicer/schema/process", sidecar::process_schema);
    r.get("/slicer/schema/{kind}", sidecar::schema);
    r.get("/slicer/profiles/{preset_type}", sidecar::profile);
    pipelines::routes(r);
    calibration::routes(r);
}

fn digest(value: &Value) -> String {
    // serde_json's default map is ordered. Explicit sorting also covers
    // dependency feature unification enabling preserve_order.
    let mut canonical = value.clone();
    canonical.sort_all_objects();
    hex::encode(Sha256::digest(canonical.to_string()))
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn first(v: &Value) -> &Value {
    v.as_array().and_then(|a| a.first()).unwrap_or(v)
}
fn number(v: &Value) -> Option<f64> {
    first(v)
        .as_f64()
        .or_else(|| string(first(v)).parse().ok())
        .filter(|v| v.is_finite())
}
fn positive(v: &Value) -> ApiResult<i64> {
    v.as_i64()
        .filter(|n| *n > 0)
        .ok_or_else(|| ApiError::invalid("Expected a positive ID"))
}
fn nozzle(status: &Value, tool: &Value) -> Value {
    let entries = array(&status["nozzles"]);
    if let Some(n) = entries.iter().find(|n| n["tool_index"] == *tool) {
        return n.clone();
    }
    // Bambu frontend snapshots use an ordered nozzle list with a diameter
    // string. An empty value is unknown, never a default diameter.
    if status["provider"] == "bambu"
        && let Some(i) = tool.as_u64().and_then(|n| usize::try_from(n).ok())
        && let Some(n) = entries.get(i)
        && n["tool_index"].is_null()
        && n["status"].is_null()
        && let Some(d) = number(&n["nozzle_diameter"]).filter(|n| *n > 0.)
    {
        return json!({"tool_index":i,"diameter":d,"status":"confirmed","max_temperature":n["max_temperature"]});
    }
    Value::Null
}
fn merge(to: &mut Value, from: Value) {
    if let (Some(target), Value::Object(source)) = (to.as_object_mut(), from) {
        target.extend(source);
    }
}
fn is_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
fn invalid(reason: &str) -> ApiError {
    ApiError::invalid(reason)
}
fn not_found() -> ApiError {
    ApiError::not_found("Slice job not found or expired")
}
fn sidecar_error() -> ApiError {
    let message = "Slicer sidecar unavailable";
    ApiError::structured(
        502,
        json!({"code":"slicer_unavailable","message":message,"detail":message}),
    )
}
fn mismatch() -> ApiError {
    let message = "Slicer contract or schema mismatch. Refresh the slicer settings.";
    ApiError::structured(
        409,
        json!({"code":"slicer_schema_mismatch","message":message,"detail":message}),
    )
}
