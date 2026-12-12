//! Opt-in diagnostics, owned by the elected worker. All readers and changes
//! go through app.command. Raw reports are never part of a public snapshot.
use super::*;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{LazyLock, Mutex},
};

#[derive(Default)]
struct Log {
    enabled: bool,
    entries: VecDeque<Value>,
}
type Logs = HashMap<(PathBuf, i64), Log>;
static LOGS: LazyLock<Mutex<Logs>> = LazyLock::new(Mutex::default);

pub(super) struct Scope(pub PathBuf);
impl Drop for Scope {
    fn drop(&mut self) {
        if let Ok(mut logs) = LOGS.lock() {
            logs.retain(|(dir, _), _| dir != &self.0);
        }
    }
}

pub(super) fn remove(app: &App, id: i64) {
    if let Ok(mut logs) = LOGS.lock() {
        logs.remove(&(app.data_dir.clone(), id));
    }
}

pub(super) async fn control(app: &App, device: &Device, op: &str) -> ApiResult<Value> {
    if matches!(op, "logging/enable" | "logging/disable")
        && app.status(device.id).await?["connected"] != true
    {
        return Err(ApiError::bad("Printer not connected"));
    }
    let mut logs = LOGS
        .lock()
        .map_err(|_| ApiError::internal("MQTT logs unavailable"))?;
    let log = logs.entry((app.data_dir.clone(), device.id)).or_default();
    match op {
        "logging/clear" => {
            log.entries.clear();
            Ok(json!({"status":"cleared"}))
        }
        "logging" => Ok(json!({"logging_enabled":log.enabled,"logs":log.entries})),
        _ => {
            log.enabled = op == "logging/enable";
            Ok(json!({"logging_enabled":log.enabled}))
        }
    }
}

fn scrub(value: &mut Value, code: &str) {
    match value {
        Value::Object(map) => map.retain(|key, value| {
            let lower = key.to_ascii_lowercase();
            if key.contains(code)
                || [
                    "access",
                    "password",
                    "passwd",
                    "token",
                    "authorization",
                    "secret",
                    "url",
                    "ssid",
                    "authkey",
                    "credential",
                    "passphrase",
                    "bind_code",
                    "pin_code",
                ]
                .iter()
                .any(|k| lower.contains(k))
            {
                return false;
            }
            scrub(value, code);
            true
        }),
        Value::Array(values) => {
            for v in values {
                scrub(v, code);
            }
        }
        Value::String(v) if v.contains(code) => *v = "[redacted]".to_string(),
        _ => {}
    }
}

pub(super) fn record(app: &App, device: &Device, data: &Value, incoming: bool) {
    let Ok(mut logs) = LOGS.lock() else { return };
    if logs.is_empty() {
        return;
    }
    let Some(log) = logs
        .get_mut(&(app.data_dir.clone(), device.id))
        .filter(|log| log.enabled)
    else {
        return;
    };
    let (direction, topic) = if incoming {
        ("in", "report")
    } else {
        ("out", "request")
    };
    let mut payload = data.clone();
    scrub(&mut payload, &device.code);
    if payload.to_string().len() > 64 * 1024 {
        payload = json!({"truncated":true});
    }
    if log.entries.len() >= 100 {
        log.entries.pop_front();
    }
    log.entries.push_back(json!({"timestamp":crate::now(),"direction":direction,"topic":format!("device/{}/{topic}",device.serial),"payload":payload}));
}
