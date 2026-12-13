//! A pending row alone is eligible for delivery. Commit its claim before
//! touching the device. Once claimed, even a lost reply must never cause a retry.
use std::time::Duration;

use futures_util::{StreamExt, stream::FuturesUnordered};
use serde_json::{Value, json};
use tokio::time::{Instant, sleep, sleep_until, timeout, timeout_at};

use super::{check_stop, status::recent};
use crate::{ApiError, ApiResult, App, Db, id};

const TABLE: &str = "device_commands";
const POLL: Duration = Duration::from_millis(100);
const PICKUP: Duration = Duration::from_secs(30);
const MAX_PENDING: i64 = 256;
const MAX_ACTIVE: usize = 8;
const UNCERTAIN: &str = "Printer command outcome is uncertain. Check the printer before retrying.";
const EXPIRED: &str = "Printer command expired before delivery";

fn execution_limit(operation: &str) -> Duration {
    match operation {
        // Match the provider transfer budget. Upload and metadata processing
        // can take much longer than a control, even on a healthy printer.
        "dispatch" | "moonraker/upload-gcode" | "files/download" | "firmware/upload" => {
            Duration::from_secs(4 * 60 * 60)
        }
        _ => Duration::from_secs(60),
    }
}

fn failure(status: &str, error: ApiError) -> Value {
    let http = error.status.as_u16();
    let message = error.detail.clone();
    // Keep a human-readable error column and preserve structured provider
    // error codes for the HTTP handler on the submitting replica.
    json!({"status":status,"error":message,"result":{"http_status":http,"detail":error.into_detail()}})
}

fn response(mut row: Value) -> ApiResult<Value> {
    match row["status"].as_str() {
        Some("completed") => Ok(row["result"].take()),
        // A provider can supply a dispatch identity even when the start
        // response was lost. Keep it available for queue reconciliation.
        Some("uncertain") if row["result"]["uncertain"] == true => Ok(row["result"].take()),
        Some("failed" | "uncertain") => {
            let http = row["result"]["http_status"]
                .as_u64()
                .and_then(|v| u16::try_from(v).ok())
                .unwrap_or(503);
            if !row["result"]["detail"].is_null() {
                Err(ApiError::structured(http, row["result"]["detail"].take()))
            } else {
                Err(ApiError::new(
                    http,
                    row["error"].as_str().unwrap_or(UNCERTAIN),
                ))
            }
        }
        _ => Err(ApiError::unavailable(UNCERTAIN)),
    }
}

async fn submit(
    app: &App,
    printer_id: i64,
    operation: &str,
    payload: Value,
) -> ApiResult<(i64, Value)> {
    // Include time waiting for the serialized write in the pickup deadline.
    let created_at = crate::now();
    let mut tx = app.db.begin().await?;
    let mut row = app
        .enqueue_command(&mut tx, printer_id, operation, payload, created_at)
        .await?;
    let key = id(&row)?;
    tx.commit().await?;
    Ok((key, row["created_at"].take()))
}

impl App {
    // The queue can commit a drying transition and its delivery intent together.
    pub(crate) async fn enqueue_command(
        &self,
        tx: &mut crate::Tx,
        printer_id: i64,
        operation: &str,
        payload: Value,
        created_at: String,
    ) -> ApiResult<Value> {
        if tx.count(TABLE, json!({"status":"pending"})).await? >= MAX_PENDING {
            return Err(ApiError::unavailable("Printer command queue is full"));
        }
        if self.shutdown.is_cancelled() {
            return Err(ApiError::unavailable("Printer worker shutting down"));
        }
        let mut fields =
            json!({"printer_id":printer_id,"operation":operation,"created_at":created_at});
        fields["payload"] = payload;
        tx.insert(TABLE, fields).await
    }

    /// Submit an authorized operation to the current leader. Web handlers
    /// never invoke a device themselves, even when the leader is unavailable.
    pub async fn command(
        &self,
        printer_id: i64,
        operation: &str,
        payload: Value,
    ) -> ApiResult<Value> {
        if self.shutdown.is_cancelled() {
            return Err(ApiError::unavailable("Printer worker shutting down"));
        }
        if operation.trim().is_empty() {
            return Err(ApiError::invalid("Missing printer operation"));
        }
        let mut deadline = Instant::now() + PICKUP;
        let (key, created_at) = timeout_at(deadline, submit(self, printer_id, operation, payload))
            .await
            .map_err(|_| ApiError::new(504, UNCERTAIN))??;
        let mut claimed = false;
        let mut delay = POLL;
        let timed_out = loop {
            let current = tokio::select! {
                biased;
                _ = self.shutdown.cancelled() => break false,
                _ = sleep_until(deadline) => break true,
                result = async { sleep(delay).await; self.db.get(TABLE, key).await } => result?,
            };
            if current["created_at"] != created_at
                || current["printer_id"] != printer_id
                || current["operation"] != operation
            {
                return Err(ApiError::unavailable(UNCERTAIN));
            }
            match current["status"].as_str() {
                Some("pending") => {}
                Some("running") if !claimed => {
                    claimed = true;
                    deadline = Instant::now() + execution_limit(operation) + Duration::from_secs(5);
                }
                Some("running") => delay = (delay * 2).min(Duration::from_secs(1)),
                _ => return response(current),
            }
        };
        let code = if timed_out { 504 } else { 503 };
        // Race cancellation only against an unclaimed row. The worker also
        // enforces the pickup deadline if this caller disappears altogether.
        if !claimed {
            let reason = if timed_out {
                EXPIRED
            } else {
                "Printer command cancelled before delivery"
            };
            let cancel = self.db.update_where(
                TABLE,
                json!({"id":key,"status":"pending","printer_id":printer_id,"created_at":created_at,"operation":operation}),
                failure("failed",ApiError::new(code,reason)),
            );
            if matches!(timeout(Duration::from_secs(3), cancel).await, Ok(Ok(1))) {
                return Err(ApiError::new(code, reason));
            }
        }
        Err(ApiError::new(code, UNCERTAIN))
    }
}

/// Run only while exclusively leading, before starting consumers or after
/// dropping all provider calls. No previous attempt can be assumed unsent.
pub(super) async fn recover(app: &App) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    for status in ["running", "claimed", "processing"] {
        tx.update_where(
            TABLE,
            json!({"status":status}),
            failure("uncertain", ApiError::unavailable(UNCERTAIN)),
        )
        .await?;
    }
    tx.commit().await
}

// Keep FIFO order per device without fetching every queued payload or
// blocking the rest of the fleet behind one long upload.
const NEXT: &str = "SELECT CAST(p.id AS BIGINT) FROM device_commands p
    WHERE p.status = 'pending' AND NOT EXISTS (
        SELECT 1 FROM device_commands busy
        WHERE busy.status = 'running' AND busy.printer_id = p.printer_id
    ) ORDER BY p.id LIMIT 1";

async fn claim(app: &App) -> ApiResult<Option<Value>> {
    let key: Option<i64> = match &app.db {
        Db::Postgres(pool) => sqlx::query_scalar(NEXT).fetch_optional(pool).await?,
        Db::Sqlite(pool) => sqlx::query_scalar(NEXT).fetch_optional(pool).await?,
    };
    let Some(key) = key else { return Ok(None) };
    let mut tx = app.db.begin().await?;
    let pending = json!({"id":key,"status":"pending"});
    let Some(row) = tx.one(TABLE, pending.clone()).await? else {
        return Ok(None);
    };
    if tx
        .update_where(TABLE, pending, json!({"status":"running"}))
        .await?
        != 1
    {
        return Ok(None);
    }
    tx.commit().await?;
    Ok(Some(row))
}

async fn execute(app: &App, row: &Value, operation: &str) -> ApiResult<Value> {
    let pid = row["printer_id"]
        .as_i64()
        .ok_or_else(|| ApiError::invalid("Missing printer"))?;
    let printer = app.db.get("printers", pid).await?;
    let payload = &row["payload"];
    if matches!(operation, "print/stop" | "stop") {
        check_stop(app, pid, payload).await?;
    }
    if !recent(&row["created_at"], PICKUP) {
        return Err(ApiError::new(504, EXPIRED));
    }
    if app.shutdown.is_cancelled() {
        return Err(ApiError::unavailable("Printer worker shutting down"));
    }
    match printer["provider"].as_str() {
        Some("bambu") => crate::bambu::execute(app, &printer, operation, payload).await,
        Some("moonraker") => crate::klipper::execute(app, &printer, operation, payload).await,
        _ => Err(ApiError::bad("Unsupported printer provider")),
    }
}

async fn deliver(app: &App, row: Value) -> ApiResult<()> {
    let operation = row["operation"].as_str().unwrap_or_default();
    let result = match timeout(execution_limit(operation), execute(app, &row, operation)).await {
        Ok(Ok(value)) if value["uncertain"] == true => {
            json!({"status":"uncertain","result":value,"error":UNCERTAIN})
        }
        Ok(Ok(value)) => json!({"status":"completed","result":value,"error":null}),
        Ok(Err(error)) => failure("failed", error),
        Err(_) => failure("uncertain", ApiError::new(504, UNCERTAIN)),
    };
    app.db
        .update_where(
            TABLE,
            json!({
                "id":row["id"],"printer_id":row["printer_id"],
                "created_at":row["created_at"],"status":"running"
            }),
            result,
        )
        .await?;
    Ok(())
}

async fn next(app: &App) -> ApiResult<Value> {
    loop {
        if let Some(row) = claim(app).await? {
            return Ok(row);
        }
        sleep(POLL).await;
    }
}

pub(super) async fn worker(app: &App) -> ApiResult<()> {
    let mut active = FuturesUnordered::new();
    // Keep polling active providers while the next claim waits for a database
    // connection. An active provider may hold the pool's only connection.
    let incoming = next(app);
    tokio::pin!(incoming);
    loop {
        tokio::select! {
            biased;
            _ = app.shutdown.cancelled() => return Ok(()),
            Some(result) = active.next() => result?,
            row = &mut incoming, if active.len() < MAX_ACTIVE => {
                active.push(deliver(app,row?));
                incoming.set(next(app));
            }
        }
    }
}
