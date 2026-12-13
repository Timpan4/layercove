//! Shared catalog, preset and provider endpoints.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now, required};
use axum::{
    Extension, Json,
    extract::{Multipart, Path, Query},
    http::StatusCode,
};
use laravel::routing::Router;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
mod bindings;
mod catalog;
mod cloud;
#[cfg(test)]
mod cloud_tests;
pub(crate) use cloud::{BUILTINS, detail as cloud_detail};
pub use local::copy_filament;
mod local;
mod orca;
mod presets;
mod selection;
mod sync;

pub use selection::{resolve_preset, select_profiles};

pub fn routes(r: &mut Router) {
    local::routes(r);
    catalog::routes(r);
    bindings::routes(r);
    presets::routes(r);
    cloud::routes(r);
    orca::routes(r);
}

type Reply = ApiResult<Json<Value>>;
const KINDS: [&str; 3] = ["printer", "process", "filament"];
const LOCAL: &str = "local_presets";
const ACCOUNT: &str = "slicer_profile_accounts";
const PROFILE: &str = "slicer_profiles";
const REV: &str = "slicer_profile_revisions";
const BATCH: &str = "slicer_profile_review_batches";
const ACTIVE: &str = "slicer_profile_activations";
const EVENT: &str = "slicer_profile_activation_events";
const SOURCE: &str = "slicer_profile_source_revisions";
const BIND: &str = "printer_slicer_bindings";
const MAPPING: &str = "slicer_compatibility_mappings";
const RULE: &str = "slicer_filament_rules";
const PREF: &str = "user_slicer_preferences";

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn first(v: &Value) -> &Value {
    v.get(0).unwrap_or(v)
}
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}
fn names(v: &Value) -> Vec<&str> {
    list(v)
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}
fn string_list(v: &Value) -> Value {
    let values = names(v);
    if values.is_empty() {
        Value::Null
    } else {
        json!(values)
    }
}
fn slots() -> Value {
    json!({"process":[],"filament":[],"printer":[]})
}
fn positive(v: &Value) -> ApiResult<i64> {
    v.as_i64()
        .filter(|n| *n > 0)
        .ok_or_else(|| ApiError::invalid("A positive ID is required"))
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| string(v).parse().ok())
        .filter(|n| n.is_finite())
}
fn merge(to: &mut Value, from: Value) {
    if let (Some(a), Value::Object(b)) = (to.as_object_mut(), from) {
        a.extend(b)
    }
}
fn remove(v: &mut Value, key: &str) {
    if let Some(o) = v.as_object_mut() {
        o.remove(key);
    }
}
fn validate_content(content: &Value) -> ApiResult<()> {
    fn secrets(v: &Value) -> bool {
        match v {
            Value::Object(map) => map.iter().any(|(k, x)| {
                matches!(
                    k.to_ascii_lowercase().as_str(),
                    "access_token"
                        | "refresh_token"
                        | "api_key"
                        | "password"
                        | "authorization"
                        | "token"
                        | "access_code"
                ) || secrets(x)
            }),
            Value::Array(a) => a.iter().any(secrets),
            _ => false,
        }
    }
    if !content.is_object() {
        return Err(ApiError::invalid("Profile content must be an object"));
    }
    if secrets(content) {
        return Err(ApiError::invalid(
            "Profile content contains forbidden credentials",
        ));
    }
    Ok(())
}
fn digest(data: &Value) -> String {
    let mut canonical = data.clone();
    canonical.sort_all_objects();
    hex::encode(Sha256::digest(canonical.to_string().as_bytes()))
}
fn visible(a: &Actor, acc: &Value) -> bool {
    acc["sharing_state"] == "shared"
        || (acc["user_id"] == json!(a.user_id)
            && (a.user_id.is_some() || !a.auth_enabled)
            && (a.api_key_id.is_none()
                || !matches!(string(&acc["source"]), "cloud" | "orca_cloud")
                || a.has("cloud:auth")))
}
async fn account(tx: &mut Tx, a: &Actor, key: i64) -> ApiResult<Value> {
    let acc = tx.get(ACCOUNT, key).await?;
    if !visible(a, &acc) {
        return Err(ApiError::not_found("Catalog account not found"));
    }
    Ok(acc)
}
async fn profile(tx: &mut Tx, a: &Actor, key: i64) -> ApiResult<Value> {
    let p = tx.get(PROFILE, key).await?;
    account(tx, a, positive(&p["account_id"])?).await?;
    Ok(p)
}
fn by_id(rows: Vec<Value>) -> ApiResult<BTreeMap<i64, Value>> {
    rows.into_iter().map(|r| Ok((id(&r)?, r))).collect()
}
fn sort_name(rows: &mut [Value], key: &str) {
    rows.sort_by(|x, y| {
        string(&x[key])
            .cmp(string(&y[key]))
            .then_with(|| x["id"].as_i64().cmp(&y["id"].as_i64()))
    })
}
fn metadata(r: &Value) -> &Value {
    &r["resolved_metadata"]["metadata"]
}
fn profile_kind(s: &str) -> Option<&'static str> {
    match s {
        "machine" | "printer" => Some("printer"),
        "print" | "process" => Some("process"),
        "filament" => Some("filament"),
        _ => None,
    }
}
fn materialize(mut data: Value, kind: &str, key: &str, name: &str) -> ApiResult<Value> {
    validate_content(&data)?;
    if string(&data["name"]).trim().is_empty() {
        data["name"] = json!(name)
    }
    if string(&data["setting_id"]).trim().is_empty() {
        data["setting_id"] = json!(key)
    }
    data["type"] = json!(if kind == "printer" { "machine" } else { kind });
    data["from"] = json!("system");
    Ok(data)
}
async fn response_json(mut response: reqwest::Response) -> ApiResult<Value> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| ApiError::new(502, "Provider response failed"))?
    {
        if chunk.len() > 32 * 1024 * 1024 - bytes.len() {
            return Err(ApiError::new(502, "Profile response exceeds 32 MiB"));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| ApiError::new(502, "Invalid provider response"))
}
