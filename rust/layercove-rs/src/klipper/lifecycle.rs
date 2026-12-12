//! Reconstruct job identity from durable state. The queue owns lifecycle
//! effects for its own jobs. External prints are announced here.
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    ApiError, ApiResult, App,
    moonraker::{MoonrakerStatus, PrinterState},
};

fn same_file(a: &str, b: &str) -> bool {
    a.trim().trim_start_matches('/') == b.trim().trim_start_matches('/')
}

struct Job {
    correlation: String,
    id: Option<String>,
    filename: Option<String>,
    queued: bool,
    archive: Option<i64>,
    plate: Option<i64>,
    finished: bool,
}

impl Job {
    fn conflicts(&self, id: Option<&str>, name: Option<&str>) -> bool {
        matches!((self.id.as_deref(),id),(Some(a),Some(b)) if a!=b)
            || matches!((self.filename.as_deref(),name),(Some(a),Some(b)) if !same_file(a,b))
    }

    async fn observe(
        app: &App,
        pid: i64,
        id: Option<String>,
        filename: Option<String>,
    ) -> ApiResult<Self> {
        let rows = app
            .db
            .find("print_queue", json!({"printer_id":pid,"status":"printing"}))
            .await?;
        let dispatch = filename.as_deref().and_then(|path| {
            let mut parts = path.trim_start_matches('/').split('/');
            if parts.next() != Some("layercove") {
                return None;
            }
            let correlation = parts.next()?;
            Uuid::parse_str(correlation).ok()?;
            let file = parts.next()?;
            (parts.next().is_none() && !file.is_empty()).then_some(correlation)
        });
        let mut queued = None;
        for row in &rows {
            let Some(correlation) = row["provider_correlation_id"].as_str() else {
                continue;
            };
            let expected = row["provider_job_id"].as_str();
            let mut matches = expected.is_some_and(|target| {
                id.as_deref() == Some(target)
                    || filename
                        .as_deref()
                        .is_some_and(|path| same_file(path, target))
            });
            // After a restart Klipper may report only the filename, even if
            // the queue already replaced the upload path with a history ID.
            if !matches
                && dispatch == Some(correlation)
                && (expected.is_none()
                    || (id.is_none() && !expected.is_some_and(|v| v.contains('/'))))
                && let Some(archive_id) = row["archive_id"].as_i64()
                && let Some(archive) = app
                    .db
                    .one("print_archives", json!({"id":archive_id}))
                    .await?
                && let Some(name) = archive["filename"].as_str()
            {
                let basename = super::artifact::filename(name, true)?;
                matches = filename.as_deref().is_some_and(|path| {
                    same_file(path, &format!("layercove/{correlation}/{basename}"))
                });
            }
            if matches {
                queued = Some((correlation, row));
                break;
            }
        }
        // A directory alone cannot identify a queued print. Another file may
        // be started manually in the same dispatch directory.
        let direct = dispatch.filter(|_| rows.is_empty());
        let correlation = queued
            .map(|(c, _)| c)
            .or(direct)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                id.as_ref()
                    .map(|value| format!("moonraker:{value}"))
                    .unwrap_or_else(|| Uuid::new_v4().to_string())
            });
        Ok(Self {
            correlation,
            id,
            filename,
            queued: queued.is_some(),
            archive: queued.and_then(|(_, row)| row["archive_id"].as_i64()),
            plate: queued.and_then(|(_, row)| row["plate_id"].as_i64()),
            finished: false,
        })
    }

    fn set_fields(&self, snapshot: &mut Value) {
        snapshot["provider_correlation_id"] = json!(self.correlation);
        snapshot["provider_job_id"] = json!(self.id);
        snapshot["filename"] = json!(self.filename);
        snapshot["current_print"] = json!(self.filename);
        snapshot["subtask_name"] = json!(self.filename);
        snapshot["path"] = json!(self.filename);
        if !self.finished && snapshot["connected"] == true {
            snapshot["current_archive_id"] = json!(self.archive);
            snapshot["current_plate_id"] = json!(self.plate);
        }
    }
}

pub(super) struct Lifecycle<'a> {
    pid: i64,
    settings: &'a Value,
    active: Option<Job>,
    pending_history: Option<Value>,
    snapshot: Value,
}

impl<'a> Lifecycle<'a> {
    pub(super) async fn load(app: &App, pid: i64, settings: &'a Value) -> ApiResult<Self> {
        let previous = app
            .db
            .one("printer_snapshots", json!({"printer_id":pid}))
            .await?
            .unwrap_or(Value::Null);
        let status = &previous["status"];
        // Offline snapshots retain only the last *active* identity. Never
        // replay a finished job just because Klipper still reports complete.
        let active = if matches!(
            status["state"].as_str(),
            Some("printing" | "paused" | "offline" | "connecting")
        ) && let Some(correlation) = status["provider_correlation_id"].as_str()
        {
            let mut job = Job::observe(
                app,
                pid,
                status["provider_job_id"].as_str().map(str::to_owned),
                status["filename"].as_str().map(str::to_owned),
            )
            .await?;
            job.correlation = correlation.to_owned();
            Some(job)
        } else {
            None
        };
        Ok(Self {
            pid,
            settings,
            active,
            pending_history: None,
            snapshot: Value::Null,
        })
    }

    pub(super) async fn disconnected(&mut self, app: &App, state: &str) -> ApiResult<()> {
        self.pending_history = None;
        self.snapshot = json!({"id":self.pid,"provider":"moonraker","connected":false,"state":state,
            "current_print":null,"progress":null,"remaining_time":null,"elapsed_time":null,
            "layer_num":null,"total_layers":null,"temperatures":{},"nozzles":[]});
        if let Some(job) = self.active.as_ref().filter(|job| !job.finished) {
            job.set_fields(&mut self.snapshot);
        }
        self.persist(app, true).await
    }

    pub(super) async fn persist(&mut self, app: &App, changed: bool) -> ApiResult<()> {
        // Serialize with connection edits. A final message from the old
        // endpoint must not make its replacement appear ready to print.
        let mut tx = app.db.begin().await?;
        let printer = tx.get("printers", self.pid).await?;
        let key = json!({"printer_id":self.pid});
        if printer["provider"] != "moonraker"
            || (printer["is_active"] != true && self.snapshot["state"] != "offline")
            || tx
                .one("moonraker_printer_configs", key.clone())
                .await?
                .as_ref()
                != Some(self.settings)
        {
            return Err(ApiError::conflict("Printer connection changed."));
        }
        let changed = changed
            || self.snapshot["name"] != printer["name"]
            || self.snapshot["awaiting_plate_clear"] != printer["awaiting_plate_clear"];
        self.snapshot["name"] = printer["name"].clone();
        self.snapshot["awaiting_plate_clear"] = printer["awaiting_plate_clear"].clone();
        tx.upsert(
            "printer_snapshots",
            key,
            json!({"status":self.snapshot,"updated_at":crate::now()}),
        )
        .await?;
        tx.commit().await?;
        if changed {
            app.publish(
                json!({"type":"printer_status","printer_id":self.pid,"data":self.snapshot}),
            )
            .await?;
        }
        Ok(())
    }

    pub(super) async fn apply(
        &mut self,
        app: &App,
        cache: &mut MoonrakerStatus,
        mut update: Value,
        bootstrap: bool,
    ) -> ApiResult<()> {
        let stats = &update["print_stats"];
        let state = stats["state"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(state.as_str(), "printing" | "paused") {
            if self.active.as_ref().is_some_and(|job| {
                job.finished || job.conflicts(stats["job_id"].as_str(), stats["filename"].as_str())
            }) {
                cache.clear_job();
                self.active = None;
            }
            if let Some(history) = self.pending_history.take()
                && let Some(expected) = history["filename"].as_str()
                && stats["filename"]
                    .as_str()
                    .is_none_or(|name| same_file(name, expected))
                && (stats["job_id"].is_null() || stats["job_id"] == history["job_id"])
            {
                for key in ["filename", "job_id"] {
                    if update["print_stats"][key].is_null() {
                        update["print_stats"][key] = history[key].clone();
                    }
                }
            }
        }
        let Some(status) = cache.apply(update) else {
            return Ok(());
        };
        let running = matches!(status.state, PrinterState::Printing | PrinterState::Paused);
        let outcome = match status.state {
            PrinterState::Completed => Some("completed"),
            PrinterState::Error => Some("failed"),
            PrinterState::Cancelled => Some("cancelled"),
            _ => None,
        };
        let mut event = None;
        self.snapshot = json!({
            "id":self.pid,"provider":"moonraker","connected":true,"state":status.state,"message":status.message,
            "filename":status.filename,"current_print":status.filename,"progress":status.progress,
            "elapsed_time":status.elapsed_seconds,"remaining_time":null,"layer_num":status.current_layer,
            "total_layers":status.total_layers,"temperatures":status.temperatures,"nozzles":status.nozzles
        });
        if status.state == PrinterState::Idle {
            self.active = None;
        } else if running || outcome.is_some() {
            let id = cache.provider_job_id();
            let filename = status.filename;
            let continuing = self.active.as_ref().is_some_and(|job| {
                !job.conflicts(id.as_deref(), filename.as_deref())
                    && !(running && job.finished)
                    && !(!job.queued && job.filename.is_none() && filename.is_some())
                    && (!bootstrap || id.is_some() || filename.is_some())
            });
            if !continuing {
                let job = Job::observe(app, self.pid, id, filename).await?;
                if running && !bootstrap && !job.queued && job.filename.is_some() {
                    event = Some(("print_start", "printing"));
                }
                self.active = Some(job);
            } else if let Some(job) = &mut self.active {
                if id.is_some() {
                    job.id = id;
                }
                if filename.is_some() {
                    job.filename = filename;
                }
                if let Some(result) = outcome
                    && !job.queued
                    && !job.finished
                {
                    event = Some(("print_complete", result));
                }
            }
            if let Some(job) = &mut self.active {
                job.finished = outcome.is_some();
                job.set_fields(&mut self.snapshot);
            }
        }
        self.persist(app, true).await?;
        if let Some((kind, status)) = event
            && let Some(job) = &self.active
        {
            app.publish(json!({"type":kind,"printer_id":self.pid,"data":{
                "status":status,"filename":job.filename,"subtask_name":job.filename,
                "provider_job_id":job.id,"correlation_id":job.correlation,"progress":self.snapshot["progress"]
            }})).await?;
        }
        Ok(())
    }

    pub(super) fn history(&mut self, change: &Value) -> Option<Value> {
        let job = &change["job"];
        if !job.is_object() || !matches!(change["action"].as_str(), Some("added" | "finished")) {
            return None;
        }
        let mut stats = crate::fields(job, &["filename", "job_id", "print_duration"]);
        // History can announce the next job while print_stats still reports
        // the previous completion. Wait for the printer's active state.
        if change["action"] == "added" && self.active.as_ref().is_none_or(|active| active.finished)
        {
            self.pending_history = Some(stats);
            return None;
        }
        if change["action"] == "finished" {
            if self.active.as_ref().is_some_and(|active| {
                active.conflicts(job["job_id"].as_str(), job["filename"].as_str())
            }) {
                return None;
            }
            stats["state"] = match job["status"].as_str()? {
                "completed" | "complete" => json!("complete"),
                "cancelled" | "canceled" => json!("cancelled"),
                "error" | "failed" | "klippy_shutdown" | "klippy_disconnect" | "interrupted" => {
                    json!("error")
                }
                _ => return None,
            };
        }
        Some(json!({"print_stats":stats}))
    }
}
