//! Virtual printer configuration is shared. Only the elected worker owns sockets.
use crate::{Actor, ApiError, ApiResult, App, fields, id};
use axum::{Extension, Json, extract::Path};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::Ipv4Addr;

mod certificate;
mod diagnostic;
mod discovery;
mod ftp;
mod metadata;
mod mqtt;
mod service;
mod target;
#[cfg(test)]
mod tests;
mod upload;

pub use service::worker;

const TABLE: &str = "virtual_printers";
const RUNTIME: &str = "virtual_printer_status";
const DEFAULT_MODEL: &str = "BL-P001";
const MODELS: &[(&str, &str, &str)] = &[
    ("BL-P001", "X1C", "00M00A"),
    ("BL-P002", "X1", "00M00A"),
    ("C13", "X1E", "03W00A"),
    ("N6", "X2D", "20P90A"),
    ("N9", "A2L", "26A19A"),
    ("C11", "P1P", "01S00A"),
    ("C12", "P1S", "01P00A"),
    ("N7", "P2S", "22E00A"),
    ("N2S", "A1", "03900A"),
    ("N1", "A1 Mini", "03000A"),
    ("O1D", "H2D", "09400A"),
    ("O1E", "H2D Pro", "09400A"),
    ("O2D", "H2D Pro", "09400A"),
    ("O1C", "H2C", "09400A"),
    ("O1C2", "H2C", "09400A"),
    ("O1S", "H2S", "09400A"),
];

type Reply = ApiResult<Json<Value>>;

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/virtual-printers", list);
    r.post("/virtual-printers", create);
    r.get("/virtual-printers/tailscale-status", diagnostic::tailscale);
    r.get("/virtual-printers/ca-certificate", certificate::info);
    r.get("/virtual-printers/{vp_id}/diagnostic", diagnostic::show);
    r.get("/virtual-printers/{vp_id}", show);
    r.put("/virtual-printers/{vp_id}", update);
    r.delete("/virtual-printers/{vp_id}", delete);
}

pub fn models() -> Value {
    MODELS
        .iter()
        .map(|(code, name, _)| ((*code).to_owned(), json!(name)))
        .collect()
}

fn model_code(row: &Value) -> &str {
    row["model"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_MODEL)
}

fn model_name(code: &str) -> &str {
    MODELS.iter().find(|m| m.0 == code).map_or(code, |m| m.1)
}

fn serial(row: &Value) -> String {
    let prefix = MODELS
        .iter()
        .find(|m| m.0 == model_code(row))
        .map_or("00M09A", |m| m.2);
    format!("{prefix}{}", text(&row["serial_suffix"]))
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

// All components are supplied by the service (never by a slicer). Check
// each parent before creating files below it, including on legacy volumes.
fn private_dir(root: &std::path::Path, relative: &str) -> std::io::Result<std::path::PathBuf> {
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        match std::fs::create_dir(&path) {
            Ok(()) => {}
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    && path.symlink_metadata()?.is_dir() => {}
            Err(error) => return Err(error),
        }
    }
    Ok(path)
}
fn mode(name: &str) -> ApiResult<&str> {
    Ok(match name {
        "immediate" => "archive",
        "print_queue" => "queue",
        "archive" | "queue" | "review" | "proxy" => name,
        _ => return Err(ApiError::bad("Invalid mode")),
    })
}

fn address(raw: &str) -> ApiResult<Ipv4Addr> {
    raw.parse::<Ipv4Addr>()
        .ok()
        .filter(|ip| !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast())
        .ok_or_else(|| ApiError::bad("Expected a dedicated IPv4 address"))
}

fn scope(actor: &Actor, row: &Value) -> ApiResult<()> {
    if let Some(target) = row["target_printer_id"].as_i64() {
        actor.printer(target)
    } else if actor.printer_ids.is_some() {
        Err(ApiError::forbidden("Printer outside API key scope"))
    } else {
        Ok(())
    }
}

async fn get(app: &App, actor: &Actor, vp_id: i64) -> ApiResult<Value> {
    let row = app
        .db
        .one(TABLE, json!({"id":vp_id}))
        .await?
        .ok_or_else(|| ApiError::not_found("Virtual printer not found"))?;
    scope(actor, &row)?;
    Ok(row)
}

async fn runtime(app: &App, row: &Value) -> ApiResult<Value> {
    if row["enabled"] == true
        && let Some(s) = app
            .db
            .one(RUNTIME, json!({"virtual_printer_id":id(row)?}))
            .await?
    {
        let state = &s["status"];
        if state["at"]
            .as_i64()
            .is_some_and(|at| (0..=20).contains(&chrono::Utc::now().timestamp().saturating_sub(at)))
            && state["revision"] == row["updated_at"]
        {
            return Ok(state.clone());
        }
    }
    Ok(json!({"running":false,"pending_files":0}))
}

async fn response(app: &App, row: &Value) -> ApiResult<Value> {
    let mut out = fields(
        row,
        &[
            "id",
            "name",
            "enabled",
            "target_printer_id",
            "auto_dispatch",
            "queue_force_color_match",
            "gcode_injection",
            "bind_ip",
            "remote_interface_ip",
            "tailscale_disabled",
            "position",
        ],
    );
    let code = model_code(row);
    out["mode"] = json!(mode(text(&row["mode"]))?);
    out["model"] = json!(code);
    out["model_name"] = json!(model_name(code));
    out["access_code_set"] = json!(!text(&row["access_code"]).is_empty());
    out["serial"] = json!(serial(row));
    if out["mode"] == "proxy"
        && let Some(target) = row["target_printer_id"].as_i64()
        && let Some(printer) = app.db.one("printers", json!({"id":target})).await?
        && !text(&printer["serial_number"]).is_empty()
    {
        out["serial"] = printer["serial_number"].clone();
    }
    out["status"] = fields(
        &runtime(app, row).await?,
        &["running", "pending_files", "proxy", "error"],
    );
    Ok(out)
}

fn order(v: &Value) -> (Option<i64>, Option<i64>) {
    (v["position"].as_i64(), v["id"].as_i64())
}

/// Compatibility status for the single-printer settings screen.
pub async fn status(app: &App) -> ApiResult<Value> {
    if let Some(row) = app
        .db
        .find(TABLE, json!({"enabled":true}))
        .await?
        .into_iter()
        .min_by_key(order)
    {
        let vp = response(app, &row).await?;
        let mut out = fields(
            &vp,
            &["enabled", "name", "mode", "model", "model_name", "serial"],
        );
        out["running"] = vp["status"]["running"].clone();
        out["pending_files"] = vp["status"]["pending_files"].clone();
        if vp["mode"] == "proxy" {
            out["proxy"] = vp["status"]["proxy"].clone();
        }
        return Ok(out);
    }
    Ok(
        json!({"enabled":false,"running":false,"mode":"archive","name":"Bambuddy","serial":"","model":DEFAULT_MODEL,"model_name":model_name(DEFAULT_MODEL),"pending_files":0}),
    )
}

async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    let mut rows = app.db.list(TABLE).await?;
    rows.sort_by_key(order);
    let mut printers = Vec::new();
    for row in rows {
        if scope(&actor, &row).is_ok() {
            printers.push(response(&app, &row).await?);
        }
    }
    Ok(Json(json!({"printers":printers,"models":models()})))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(vp_id): Path<i64>,
) -> Reply {
    actor.require("settings:read")?;
    Ok(Json(
        response(&app, &get(&app, &actor, vp_id).await?).await?,
    ))
}

#[derive(Deserialize)]
struct Change {
    name: Option<String>,
    mode: Option<String>,
    model: Option<String>,
    access_code: Option<String>,
    target_printer_id: Option<i64>,
    bind_ip: Option<String>,
    remote_interface_ip: Option<String>,
    enabled: Option<bool>,
    auto_dispatch: Option<bool>,
    queue_force_color_match: Option<bool>,
    gcode_injection: Option<bool>,
    tailscale_disabled: Option<bool>,
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    save(&app, &actor, None, input).await
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(vp_id): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    save(&app, &actor, Some(vp_id), input).await
}

async fn save(app: &App, actor: &Actor, vp_id: Option<i64>, input: Value) -> Reply {
    actor.require("settings:update")?;
    let patch: Change = serde_json::from_value(input)
        .map_err(|_| ApiError::invalid("Invalid virtual printer configuration"))?;
    let mut tx = app.db.begin().await?;
    let all = tx.list(TABLE).await?;
    let mut row = if let Some(vp_id) = vp_id {
        let old = all
            .iter()
            .find(|v| v["id"] == vp_id)
            .ok_or_else(|| ApiError::not_found("Virtual printer not found"))?;
        scope(actor, old)?;
        fields(
            old,
            &[
                "name",
                "enabled",
                "mode",
                "model",
                "access_code",
                "target_printer_id",
                "bind_ip",
                "remote_interface_ip",
                "auto_dispatch",
                "queue_force_color_match",
                "gcode_injection",
                "tailscale_disabled",
            ],
        )
    } else {
        let suffix = all
            .iter()
            .filter_map(|v| text(&v["serial_suffix"]).parse::<u32>().ok())
            .max()
            .unwrap_or(391800000);
        if suffix >= 999999999 {
            return Err(ApiError::conflict("No virtual printer serials left"));
        }
        let position = all
            .iter()
            .filter_map(|v| v["position"].as_i64())
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| ApiError::conflict("No virtual printer positions left"))?;
        json!({"name":"Bambuddy","enabled":false,"mode":"archive","model":DEFAULT_MODEL,"auto_dispatch":true,"queue_force_color_match":false,"gcode_injection":false,"tailscale_disabled":true,"serial_suffix":format!("{:09}",suffix+1),"position":position})
    };
    if let Some(name) = patch.name {
        if name.trim().is_empty()
            || name.chars().count() > 100
            || name.chars().any(char::is_control)
        {
            return Err(ApiError::bad("Invalid virtual printer name"));
        }
        row["name"] = json!(name);
    }
    row["mode"] = json!(mode(
        patch.mode.as_deref().unwrap_or_else(|| text(&row["mode"]))
    )?);
    for (field, val) in [
        ("enabled", patch.enabled),
        ("auto_dispatch", patch.auto_dispatch),
        ("queue_force_color_match", patch.queue_force_color_match),
        ("gcode_injection", patch.gcode_injection),
        ("tailscale_disabled", patch.tailscale_disabled),
    ] {
        if let Some(v) = val {
            row[field] = json!(v);
        }
    }
    for (field, val) in [
        ("bind_ip", patch.bind_ip),
        ("remote_interface_ip", patch.remote_interface_ip),
    ] {
        if let Some(v) = val {
            row[field] = if v.is_empty() {
                Value::Null
            } else {
                json!(address(&v)?)
            };
        }
    }
    if let Some(code) = patch.access_code {
        if !code.is_empty() && (code.chars().count() != 8 || code.chars().any(char::is_control)) {
            return Err(ApiError::bad("Access code must be exactly 8 characters"));
        }
        row["access_code"] = if code.is_empty() {
            Value::Null
        } else {
            json!(app.encrypt(&code)?)
        };
    }
    if let Some(code) = &patch.model {
        if !MODELS.iter().any(|m| m.0 == code) {
            return Err(ApiError::bad("Invalid model"));
        }
        row["model"] = json!(code);
    }
    if let Some(target) = patch.target_printer_id {
        row["target_printer_id"] = json!(target);
    }
    scope(actor, &row)?;
    if let Some(target) = row["target_printer_id"].as_i64() {
        let printer = tx
            .one("printers", json!({"id":target}))
            .await?
            .ok_or_else(|| ApiError::bad(format!("Printer with ID {target} not found")))?;
        if row["mode"] != "proxy" {
            let code = text(&printer["access_code"]);
            row["access_code"] = if code.is_empty() {
                Value::Null
            } else if code.starts_with("fernet:") {
                json!(code)
            } else {
                json!(app.encrypt(code)?)
            };
        } else if patch.model.is_none()
            && (patch.mode.is_some() || patch.target_printer_id.is_some())
        {
            let model = text(&printer["model"]);
            if let Some(m) = MODELS.iter().rev().find(|m| m.0 == model || m.1 == model) {
                row["model"] = json!(m.0);
            }
        }
    }
    if row["enabled"] == true {
        let missing = if text(&row["bind_ip"]).is_empty() {
            Some("Bind IP is required when enabling")
        } else if row["mode"] == "proxy" && row["target_printer_id"].is_null() {
            Some("Target printer is required for proxy mode")
        } else if row["mode"] != "proxy" && text(&row["access_code"]).is_empty() {
            Some("Access code is required when enabling")
        } else {
            None
        };
        if let Some(detail) = missing {
            if patch.enabled == Some(true) {
                return Err(ApiError::bad(detail));
            }
            row["enabled"] = json!(false);
        }
    }
    if (vp_id.is_none() || row["enabled"] == true)
        && !row["bind_ip"].is_null()
        && all.iter().any(|v| {
            v["id"].as_i64() != vp_id && v["enabled"] == true && v["bind_ip"] == row["bind_ip"]
        })
    {
        return Err(ApiError::bad(format!(
            "Bind IP {} is already in use",
            text(&row["bind_ip"])
        )));
    }
    let saved = if let Some(vp_id) = vp_id {
        tx.delete_where(RUNTIME, json!({"virtual_printer_id":vp_id}))
            .await?;
        tx.update(TABLE, vp_id, row).await?
    } else {
        tx.insert(TABLE, row).await?
    };
    tx.commit().await?;
    Ok(Json(response(app, &saved).await?))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(vp_id): Path<i64>,
) -> Reply {
    actor.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    let row = tx
        .one(TABLE, json!({"id":vp_id}))
        .await?
        .ok_or_else(|| ApiError::not_found("Virtual printer not found"))?;
    scope(&actor, &row)?;
    let relative = format!("virtual_printer/uploads/{vp_id}");
    let directory = tokio::fs::canonicalize(&app.data_dir)
        .await?
        .join(&relative);
    for pending in tx
        .find("pending_uploads", json!({"status":"pending"}))
        .await?
    {
        let file = std::path::Path::new(text(&pending["file_path"]));
        if file.starts_with(&relative) || file.starts_with(&directory) {
            tx.update(
                "pending_uploads",
                id(&pending)?,
                json!({"status":"discarded"}),
            )
            .await?;
        }
    }
    tx.delete(TABLE, vp_id).await?;
    tx.commit().await?;
    // Only the VP's private staging directory belongs to this delete. Never
    // remove paths read directly from pending rows, or follow a replaced parent.
    if tokio::fs::canonicalize(&directory)
        .await
        .is_ok_and(|p| p == directory)
        && let Err(error) = tokio::fs::remove_dir_all(&directory).await
    {
        tracing::warn!(vp_id,kind=?error.kind(),"Failed to remove virtual printer upload directory");
    }
    Ok(Json(json!({"detail":"Deleted","id":vp_id})))
}
