//! Moonraker provider. The exclusive worker owns subscriptions. Commands always
//! consult the current persisted configuration and fresh shared printer status.
mod artifact;
mod client;
mod files;
mod lifecycle;
mod live;
mod upload;

pub use live::worker;

use reqwest::Method;
use serde_json::{Value, json};

use crate::{ApiError, ApiResult, App, id};
use client::{Client, config, invalid_response, send};

/// Only an explicit per-printer opt-out applies to that Moonraker origin.
/// The pinned addresses and redirect policy still apply to every request.
pub(crate) async fn http_client(
    url: &url::Url,
    verify_tls: bool,
) -> ApiResult<crate::network::Client> {
    if verify_tls || url.scheme() != "https" {
        return crate::network::client(url).await;
    }
    crate::network::with_builder(
        url,
        reqwest::Client::builder().danger_accept_invalid_certs(true),
    )
    .await
}

/// Probe only a validated printer configuration, before or after onboarding.
///
/// # Errors
/// Returns a credential-free configuration, connection or protocol error.
pub async fn test_connection(app: &App, settings: &Value) -> ApiResult<()> {
    let client = Client::new(app, settings)?;
    let result = send(client.request(Method::GET, "/server/info").await?).await?;
    if !result["result"].is_object() {
        return Err(invalid_response());
    }
    Ok(())
}

async fn require_state(
    app: &App,
    printer_id: i64,
    states: &[&str],
    start: bool,
) -> ApiResult<Value> {
    let printer = app.db.get("printers", printer_id).await?;
    let status = app.status(printer_id).await?;
    if printer["provider"] != "moonraker"
        || printer["is_active"] != true
        || status["connected"] != true
        || status["telemetry_stale"] == true
        || app.shutdown.is_cancelled()
    {
        return Err(ApiError::coded(
            400,
            "command_unavailable",
            "Moonraker command is unavailable.",
        ));
    }
    if !status["state"]
        .as_str()
        .is_some_and(|s| states.contains(&s))
    {
        return Err(ApiError::coded(
            400,
            "invalid_state",
            "Moonraker command is not valid for the current printer state.",
        ));
    }
    if start
        && printer["awaiting_plate_clear"] == true
        && app
            .db
            .setting("require_plate_clear")
            .await?
            .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
    {
        return Err(ApiError::conflict(
            "Clear the build plate before starting another print.",
        ));
    }
    Ok(status)
}

/// Execute an authorized printer operation without retrying device effects.
///
/// # Errors
/// Fails closed for unknown commands, missing settings, unsafe targets, stale
/// telemetry, invalid artifacts and unacknowledged commands. A dispatch with an
/// uncertain start returns its identity for the queue to reconcile.
pub async fn execute(
    app: &App,
    printer: &Value,
    operation: &str,
    payload: &Value,
) -> ApiResult<Value> {
    if printer["provider"] != "moonraker" {
        return Err(ApiError::bad("Printer does not use Moonraker."));
    }
    if operation == "test-connection" {
        let settings = if let Some(pid) = printer["id"].as_i64() {
            config(app, pid).await?
        } else {
            printer["moonraker_config"].clone()
        };
        return Ok(match test_connection(app, &settings).await {
            Ok(()) => json!({"success":true,"message":"Connected to Moonraker."}),
            Err(err) => {
                let detail = err.into_detail();
                let code = detail["code"].as_str().unwrap_or("unavailable");
                let message = detail["message"]
                    .as_str()
                    .unwrap_or("Could not connect to Moonraker.");
                json!({"success":false,"code":code,"message":message})
            }
        });
    }
    let pid = id(printer)?;
    if matches!(operation, "connect" | "disconnect") {
        let active = operation == "connect";
        app.db
            .update("printers", pid, json!({"is_active":active}))
            .await?;
        return Ok(json!({"connected":active}));
    }
    let settings = config(app, pid).await?;
    let client = Client::new(app, &settings)?;
    let (path, message, states): (&str, &str, &[&str]) = match operation {
        "dispatch" | "moonraker/upload-gcode" => {
            return upload::run(
                app,
                pid,
                &client,
                &settings,
                payload,
                operation == "dispatch",
            )
            .await;
        }
        "files" | "files/download" | "files/delete" | "storage" => {
            return files::execute(app, &client, operation, payload).await;
        }
        "print/pause" | "pause" => (
            "/printer/print/pause",
            "Print pause command sent",
            &["printing"],
        ),
        "print/resume" | "resume" => (
            "/printer/print/resume",
            "Print resume command sent",
            &["paused"],
        ),
        "print/stop" | "stop" => (
            "/printer/print/cancel",
            "Print stop command sent",
            &["preparing", "printing", "paused"],
        ),
        "emergency-stop" => {
            if payload["confirmed"] != true {
                return Err(ApiError::bad("Emergency stop requires confirmed=true"));
            }
            // A disconnected subscription must not suppress a confirmed emergency stop.
            (
                "/printer/emergency_stop",
                "Emergency stop command sent",
                &[],
            )
        }
        _ => return Err(ApiError::bad("Unsupported Moonraker command.")),
    };
    let request = client.request(Method::POST, path).await?;
    if !states.is_empty() {
        let current = require_state(app, pid, states, false).await?;
        // The queue may have claimed a cancellation before the printer
        // switched jobs. Never apply a delayed control to the replacement.
        if (!payload["provider_correlation_id"].is_null()
            && payload["provider_correlation_id"] != current["provider_correlation_id"])
            || (!payload["provider_job_id"].is_null()
                && payload["provider_job_id"] != current["provider_job_id"]
                && !payload["provider_job_id"].as_str().is_some_and(|expected| {
                    expected.starts_with("layercove/")
                        && current["filename"]
                            .as_str()
                            .is_some_and(|actual| actual.trim_start_matches('/') == expected)
                }))
        {
            return Err(ApiError::conflict(
                "Printer is no longer running the requested job.",
            ));
        }
    }
    if matches!(operation, "print/stop" | "stop") {
        crate::workers::check_stop(app, pid, payload).await?;
    }
    let result = send(request).await?;
    if result["result"] != "ok" {
        return Err(invalid_response());
    }
    Ok(json!({"success":true,"message":message}))
}
