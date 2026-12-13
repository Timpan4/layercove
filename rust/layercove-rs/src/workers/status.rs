use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

use crate::{ApiError, ApiResult, App};

// Subscriptions refresh at least every 15 seconds. Never use a previous
// printer session's last identity as live telemetry indefinitely.
const SNAPSHOT_AGE: Duration = Duration::from_secs(45);

pub(super) fn recent(time: &Value, limit: Duration) -> bool {
    time.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .is_some_and(|t| {
            let age = Utc::now() - t.to_utc();
            // Allow two seconds of clock skew between replicas.
            age.to_std()
                .map_or_else(|_| age >= TimeDelta::seconds(-2), |age| age < limit)
        })
}

fn snapshot(printer_id: i64, row: Option<Value>) -> Value {
    if let Some(mut row) = row
        && recent(&row["updated_at"], SNAPSHOT_AGE)
        && row["status"].is_object()
        && (row["status"]["id"].is_null() || row["status"]["id"] == printer_id)
    {
        let mut status = row["status"].take();
        if let Some(obj) = status.as_object_mut() {
            obj.remove("_event_id");
        }
        return status;
    }
    json!({"id":printer_id,"connected":false,"state":"offline","telemetry_stale":true})
}

impl App {
    /// Return the provider's shared snapshot or an offline status without
    /// stale job, progress or material information.
    pub async fn status(&self, printer_id: i64) -> ApiResult<Value> {
        Ok(self.status_revision(printer_id).await?.0)
    }

    pub(crate) async fn status_revision(&self, printer_id: i64) -> ApiResult<(Value, i64)> {
        let row = self
            .db
            .one("printer_snapshots", json!({"printer_id":printer_id}))
            .await?;
        let revision = row
            .as_ref()
            .and_then(|r| r["status"]["_event_id"].as_i64())
            .unwrap_or_default();
        Ok((snapshot(printer_id, row), revision))
    }
}

/// Recheck after connecting to the device. Both the queue's cancellation
/// claim and the provider's current job must still identify this exact print.
/// A direct user control has no queue claim.
pub(crate) async fn check_stop(app: &App, printer_id: i64, payload: &Value) -> ApiResult<()> {
    let Some(item) = payload.get("queue_item_id") else {
        return Ok(());
    };
    let changed = || ApiError::conflict("Printer is no longer running the requested queue job.");
    let item = item.as_i64().ok_or_else(changed)?;
    let correlation = payload["provider_correlation_id"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(changed)?;
    let job = payload["provider_job_id"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(changed)?;
    let mut tx = app.db.begin().await?;
    let queued = tx.one("print_queue",json!({
        "id":item,"printer_id":printer_id,"status":"printing","provider_correlation_id":correlation
    })).await?.ok_or_else(changed)?;
    let printer = tx.get("printers", printer_id).await?;
    let row = tx
        .one("printer_snapshots", json!({"printer_id":printer_id}))
        .await?;
    tx.commit().await?;

    let live = snapshot(printer_id, row);
    let observed = live["provider_job_id"]
        .as_str()
        .or_else(|| live["subtask_id"].as_str());
    // Moonraker can initially report the unique upload path and later
    // supply a history ID instead. A bare filename never identifies a job.
    let path_match = printer["provider"] == "moonraker"
        && job.starts_with(&format!("layercove/{correlation}/"))
        && live["filename"]
            .as_str()
            .is_some_and(|s| s.trim_start_matches('/') == job);
    let state = live["state"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if app.shutdown.is_cancelled()
        || printer["is_active"] != true
        || queued["cancel_requested_at"].is_null()
        || queued["cancel_dispatched_at"].is_null()
        || (!queued["provider_job_id"].is_null() && queued["provider_job_id"] != job)
        || live["connected"] != true
        || (!live["provider"].is_null() && live["provider"] != printer["provider"])
        || live["telemetry_stale"] == true
        || live["reconciling_after_restore"] == true
        || live["provider_correlation_id"] != correlation
        || (observed != Some(job) && !path_match)
        || !matches!(
            state.as_str(),
            "RUNNING" | "PREPARE" | "SLICING" | "PAUSE" | "PRINTING" | "PAUSED" | "PREPARING"
        )
    {
        return Err(changed());
    }
    Ok(())
}
