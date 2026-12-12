//! Printer HTTP boundary. Only explicitly registered operations may reach a device worker.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id};
use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::StatusCode,
};
use laravel::routing::Router;
use serde_json::{Value, json};
use std::collections::HashMap;

mod config;
mod controls;
mod files;
mod firmware;
mod history;
mod profiles;
mod sites;
mod status;

type Params = HashMap<String, String>;
type Reply = ApiResult<Json<Value>>;

pub fn routes(r: &mut Router) {
    r.get("/printers", config::list);
    r.post("/printers", config::create);
    r.post("/printers/test", config::probe);
    r.post("/printers/diagnostic", config::diagnostic);
    r.get("/printers/usb-cameras", status::usb);
    r.get("/printers/available-filaments", status::filaments);
    r.get("/printers/developer-mode-warnings", status::warnings);
    r.get("/printers/{printer_id}", config::show);
    r.patch("/printers/{printer_id}", config::update);
    r.delete("/printers/{printer_id}", config::remove);
    r.get("/printers/{printer_id}/status", status::get);
    r.get(
        "/printers/{printer_id}/current-print-user",
        status::current_user,
    );
    r.get("/printers/{printer_id}/runtime-debug", status::runtime);
    r.get("/printers/{printer_id}/inventory-remain", status::inventory);
    r.post("/printers/{printer_id}/clear-plate", status::clear);
    r.post(
        "/printers/{printer_id}/debug/simulate-print-complete",
        status::simulate,
    );
    sites::routes(r);
    history::routes(r);
    profiles::routes(r);
    controls::routes(r);
    files::routes(r);
    firmware::routes(r);
}

fn authorize(actor: &Actor, printer: i64, permission: &str) -> ApiResult<()> {
    actor.require(permission)?;
    actor.printer(printer)
}

async fn checked(app: &App, actor: &Actor, printer: i64, permission: &str) -> ApiResult<Value> {
    authorize(actor, printer, permission)?;
    app.db.get("printers", printer).await
}

fn string<'a>(input: &'a Value, key: &str, max: usize) -> ApiResult<&'a str> {
    input[key]
        .as_str()
        .filter(|v| v.chars().count() <= max)
        .ok_or_else(|| ApiError::invalid(format!("Invalid {key}")))
}
fn param<'a>(q: &'a Params, key: &str) -> ApiResult<&'a str> {
    q.get(key)
        .map(String::as_str)
        .ok_or_else(|| ApiError::invalid(format!("Missing {key}")))
}
fn number(q: &Params, key: &str, default: Option<i64>, lo: i64, hi: i64) -> ApiResult<i64> {
    let value = match q.get(key) {
        Some(value) => value.parse().ok(),
        None => default,
    };
    value
        .filter(|v| (lo..=hi).contains(v))
        .ok_or_else(|| ApiError::invalid(format!("Invalid {key}")))
}
fn flag(q: &Params, key: &str, default: Option<bool>) -> ApiResult<bool> {
    match q.get(key).map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("true" | "1" | "on" | "yes" | "y" | "t") => Ok(true),
        Some("false" | "0" | "off" | "no" | "n" | "f") => Ok(false),
        None if default.is_some() => Ok(default.unwrap_or(false)),
        _ => Err(ApiError::invalid(format!("Invalid {key}"))),
    }
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn value_id(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn online(status: &Value) -> ApiResult<()> {
    if status["connected"] != true {
        return Err(ApiError::bad("Printer not connected"));
    }
    Ok(())
}
fn bambu(printer: &Value) -> ApiResult<()> {
    if printer["provider"] != "bambu" {
        return Err(ApiError::bad("Only supported for Bambu printers"));
    }
    Ok(())
}
fn success(message: impl Into<String>) -> Json<Value> {
    Json(json!({"success":true,"message":message.into()}))
}
