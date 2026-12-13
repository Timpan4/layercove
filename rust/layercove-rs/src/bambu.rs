//! Device-side boundary for Bambu LAN printers. The elected worker owns
//! subscriptions. HTTP handlers communicate through the shared command queue.
use crate::{ApiError, ApiResult, App};
use futures_util::{
    StreamExt,
    future::{AbortHandle, abortable},
    stream::FuturesUnordered,
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc, time::Duration};

mod ams;
mod commands;
mod dispatch;
mod firmware;
mod ftp;
mod logging;
mod mqtt;
mod objects;
mod stages;
mod status;
#[cfg(test)]
mod tests;
pub(crate) mod tls;

#[derive(Clone, Copy)]
struct Ports {
    mqtt: u16,
    ftp: u16,
}
const PORTS: Ports = Ports {
    mqtt: 8883,
    ftp: 990,
};

#[derive(PartialEq, Eq)]
struct Device {
    id: i64,
    host: String,
    serial: String,
    code: String,
    model: String,
    dual: bool,
}
impl Device {
    fn from_row(app: &App, row: &Value) -> ApiResult<Self> {
        if row["provider"].as_str().is_some_and(|s| s != "bambu") {
            return Err(ApiError::bad("Expected a Bambu printer"));
        }
        let serial = crate::required(row, "serial_number")?;
        if serial.len() > 50
            || !serial
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(ApiError::bad("Invalid printer serial number"));
        }
        let code = app.decrypt(crate::required(row, "access_code")?)?;
        if code.trim().is_empty() || code.chars().any(char::is_control) || code.len() > 256 {
            return Err(ApiError::bad("Invalid printer access code"));
        }
        let model = text(&row["model"]).trim().to_ascii_uppercase();
        let dual = row["nozzle_count"] == 2
            || matches!(
                model.replace(' ', "").as_str(),
                "H2D" | "H2DPRO" | "H2C" | "X2D" | "O1D" | "O1E" | "O2D" | "O1C" | "O1C2" | "N6"
            );
        Ok(Self {
            id: row["id"].as_i64().unwrap_or_default(),
            host: crate::required(row, "ip_address")?.to_owned(),
            serial: serial.to_owned(),
            code,
            model,
            dual,
        })
    }
}

fn sequence() -> String {
    rand::random_range(1..i32::MAX).to_string()
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}
fn flag(v: &Value, default: bool) -> ApiResult<bool> {
    match v {
        Value::Bool(b) => Ok(*b),
        Value::Null => Ok(default),
        Value::String(s) if matches!(s.as_str(), "true" | "1") => Ok(true),
        Value::String(s) if matches!(s.as_str(), "false" | "0") => Ok(false),
        _ => Err(ApiError::invalid("Expected boolean option")),
    }
}

pub async fn worker(app: App) -> ApiResult<()> {
    run(app, PORTS).await
}

async fn run(app: App, ports: Ports) -> ApiResult<()> {
    let _logs = logging::Scope(app.data_dir.clone());
    // All session futures are children of this future. Dropping it on loss of
    // leadership also drops every socket, pending reconnect and write.
    tokio::select! {
        _ = app.shutdown.cancelled() => Ok(()),
        _ = supervise(&app,ports) => Ok(()),
    }
}

// Drive all subscriptions even while a database operation is pending.
async fn drive<T>(
    sessions: &mut FuturesUnordered<impl Future>,
    work: impl Future<Output = T>,
) -> T {
    tokio::pin!(work);
    loop {
        tokio::select! {
            result = &mut work => return result,
            _ = sessions.next(), if !sessions.is_empty() => {}
        }
    }
}

async fn supervise(app: &App, ports: Ports) {
    let mut sessions = FuturesUnordered::new();
    let mut active: HashMap<i64, (Arc<Device>, AbortHandle)> = HashMap::new();
    let mut backoff = 3;
    loop {
        let result = async {
            let rows = drive(
                &mut sessions,
                app.db.find("printers", json!({"provider":"bambu"})),
            )
            .await?;
            let rows = rows
                .into_iter()
                .map(|row| Ok((crate::id(&row)?, row)))
                .collect::<ApiResult<Vec<_>>>()?;
            let mut next = HashMap::new();
            let mut offline = Vec::new();
            for (id, row) in rows {
                let device = Device::from_row(app, &row);
                if row["is_active"] != true || device.is_err() {
                    if let Some((_, handle)) = active.remove(&id) {
                        handle.abort();
                    }
                    logging::remove(app, id);
                    offline.push(id);
                    continue;
                }
                let device = Arc::new(device?);
                if let Some((old, handle)) = active.remove(&id) {
                    if old == device {
                        next.insert(id, (old, handle));
                        continue;
                    }
                    handle.abort();
                }
                let (session, handle) = abortable(reconnect(app, device.clone(), ports.mqtt));
                sessions.push(session);
                next.insert(id, (device, handle));
            }
            for (id, (_, handle)) in active.drain() {
                handle.abort();
                logging::remove(app, id);
            }
            active = next;
            for id in offline {
                drive(&mut sessions, status::offline(app, id)).await?;
            }
            Ok::<_, ApiError>(())
        }
        .await;
        let delay = if result.is_err() {
            let delay = backoff;
            tracing::warn!(delay, "Retrying Bambu printer reconciliation");
            backoff = (backoff * 2).min(30);
            delay
        } else {
            backoff = 3;
            3
        };
        drive(
            &mut sessions,
            tokio::time::sleep(Duration::from_secs(delay)),
        )
        .await;
    }
}

async fn reconnect(app: &App, device: Arc<Device>, port: u16) {
    let mut delay = 1;
    if status::offline(app, device.id).await.is_err() {
        tracing::warn!(
            printer_id = device.id,
            "Failed to persist offline printer status"
        );
    }
    loop {
        if mqtt::observe(app, &device, port, &mut delay).await.is_err() {
            tracing::debug!(
                printer_id = device.id,
                delay,
                "Reconnecting printer subscription"
            );
        }
        if status::offline(app, device.id).await.is_err() {
            tracing::warn!(
                printer_id = device.id,
                "Failed to mark disconnected printer offline"
            );
        }
        tokio::time::sleep(Duration::from_secs(delay)).await;
        delay = (delay * 2).min(30);
    }
}

pub async fn execute(
    app: &App,
    printer: &Value,
    operation: &str,
    payload: &Value,
) -> ApiResult<Value> {
    tokio::select! {
        biased;
        _=app.shutdown.cancelled()=>Err(ApiError::unavailable("Printer worker shutting down")),
        result=perform(app,printer,operation,payload,PORTS)=>result,
    }
}

async fn perform(
    app: &App,
    row: &Value,
    op: &str,
    payload: &Value,
    ports: Ports,
) -> ApiResult<Value> {
    if op == "diagnostic" {
        return diagnostic(app, row, ports).await;
    }
    let device = Device::from_row(app, row)?;
    if matches!(
        op,
        "logging" | "logging/clear" | "logging/enable" | "logging/disable"
    ) {
        return logging::control(app, &device, op).await;
    }
    match op {
        "test-connection" => {
            let success = match mqtt::Session::connect(&device, ports.mqtt).await {
                Ok(mut session) => session.subscribe().await.is_ok(),
                Err(_) => false,
            };
            return Ok(
                json!({"success":success,"message":if success{"Connected"}else{"Printer connection failed"}}),
            );
        }
        "files" | "files/download" | "files/delete" | "storage" => {
            return ftp::files(app, &device, ports.ftp, op, payload).await;
        }
        "firmware/prepare" | "firmware/upload" | "firmware/upload/status" => {
            return firmware::execute(app, &device, ports.ftp, op, payload).await;
        }
        "connect" | "disconnect" => {
            let active = op == "connect";
            app.db
                .update("printers", device.id, json!({"is_active":active}))
                .await?;
            if !active {
                status::offline(app, device.id).await?;
            }
            return Ok(json!({"connected":active}));
        }
        _ => {}
    }
    let mut current = app.status(device.id).await?;
    if op == "dispatch" {
        return dispatch::execute(
            app,
            &device,
            ports,
            payload,
            list(&current["nozzles"]).len() > 1,
        )
        .await;
    }
    if current["connected"] != true || row["is_active"] == false {
        return Err(ApiError::bad("Printer not connected"));
    }
    if op == "kprofiles/get" {
        let diameter = commands::diameter(payload)?;
        return mqtt::Session::connect(&device, ports.mqtt)
            .await?
            .profiles(diameter)
            .await;
    }
    if matches!(op, "print/objects" | "print/skip-objects") {
        let objects = objects::load(app, &device, &current, ports.ftp).await?;
        if op == "print/objects" {
            return Ok(objects);
        }
        current["objects"] = objects["objects"].clone();
    }
    let (messages, mut result) = commands::build(op, payload, &device.model, &current)?;
    if op == "print/skip-objects" {
        result["provider_correlation_id"] = current["provider_correlation_id"].clone();
    }
    if !messages.is_empty() {
        let mut session = mqtt::Session::connect(&device, ports.mqtt).await?;
        let confirm_resume = op == "hms/execute-action"
            && current["state"] == "PAUSE"
            && !text(&payload["job_id"]).is_empty()
            && (payload["action"] == "IGNORE_RESUME"
                || messages[0]["print"]["command"] == "resume");
        if confirm_resume {
            session.expect_resume(text(&payload["job_id"])).await?;
        }
        if op == "print/stop" {
            crate::workers::check_stop(app, device.id, payload).await?;
        }
        let assignment = crate::inventory::guard_assignment(app, device.id, op, payload).await?;
        for m in messages {
            session.send(&m).await?;
            logging::record(app, &device, &m, false);
            if m["print"]["command"] == "extrusion_cali_del" {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
        drop(assignment);
        if confirm_resume {
            session.require_resume().await?;
            result = json!({"success":true,"confirmed":true,"message":"Printer resumed the job"});
        }
        if let ["ams", unit, "tray", tray, "reset"] = op.split('/').collect::<Vec<_>>().as_slice()
            && let (Ok(unit), Ok(tray)) = (unit.parse::<i64>(), tray.parse::<i64>())
        {
            app.db
                .delete_where(
                    "slot_preset_mappings",
                    json!({"printer_id":device.id,"ams_id":unit,"tray_id":tray}),
                )
                .await?;
        }
    }
    Ok(result)
}

async fn diagnostic(app: &App, row: &Value, ports: Ports) -> ApiResult<Value> {
    let host = crate::required(row, "ip_address")?;
    let probe = async |port| -> ApiResult<bool> {
        let peers = crate::network::peers(host, port).await?;
        Ok(matches!(
            tokio::time::timeout(
                Duration::from_secs(3),
                tokio::net::TcpStream::connect(&peers[..])
            )
            .await,
            Ok(Ok(_))
        ))
    };
    let (mqtt, ftp) = tokio::try_join!(probe(ports.mqtt), probe(ports.ftp))?;
    let current = if let Some(id) = row["id"].as_i64() {
        app.status(id).await?
    } else {
        Value::Null
    };
    let auth = if !mqtt {
        "skip"
    } else if !current.is_null() {
        if current["connected"] == true {
            "pass"
        } else {
            "fail"
        }
    } else if let Ok(device) = Device::from_row(app, row) {
        match mqtt::Session::connect(&device, ports.mqtt).await {
            Ok(mut s) => {
                if s.subscribe().await.is_ok() {
                    "pass"
                } else {
                    "fail"
                }
            }
            Err(_) => "fail",
        }
    } else {
        "skip"
    };
    let mut checks = vec![];
    for (id, result) in [
        ("port_mqtt", if mqtt { "pass" } else { "fail" }),
        ("port_ftps", if ftp { "pass" } else { "warn" }),
        ("mqtt_auth", auth),
        (
            "developer_mode",
            match current["developer_mode"].as_bool() {
                Some(true) => "pass",
                Some(false) => "warn",
                None => "skip",
            },
        ),
        (
            "printer_publishing",
            if current["connected"] == true {
                "pass"
            } else {
                "skip"
            },
        ),
    ] {
        checks.push(json!({"id":id,"status":result,"params":{}}));
    }
    let overall = if checks.iter().any(|c| c["status"] == "fail") {
        "problems"
    } else if checks.iter().any(|c| c["status"] == "warn") {
        "warnings"
    } else {
        "ok"
    };
    Ok(json!({"printer_id":row["id"],"ip_address":host,"overall":overall,"checks":checks}))
}
