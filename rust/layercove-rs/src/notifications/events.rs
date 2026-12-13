use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// Consumed in publication order by the single database event relay.
pub async fn on_event(app: &App, event: &Value) -> ApiResult<()> {
    let kind = string(event, "type");
    if kind == "smart_plug_state" {
        return mqtt::publish_state(app, event).await;
    }
    if kind == "printer_status" {
        if let Some(pid) = event["printer_id"].as_i64() {
            return snapshot(app, pid, &event["data"]).await;
        }
        return Ok(());
    }
    if kind == "queue_item_acked" || kind == "queue_item_failed" {
        if let Some(qid) = event["queue_item_id"].as_i64()
            && let Some(item) = app.db.one("print_queue", json!({"id":qid})).await?
        {
            let kind = if kind == "queue_item_failed" {
                "queue_job_failed"
            } else {
                "queue_job_started"
            };
            queue_notice(app, kind, &item, &Value::Null).await?;
        }
        return Ok(());
    }
    if !providers::EVENTS.contains(&kind)
        && !matches!(
            kind,
            "notification"
                | "print_started"
                | "print_finished"
                | "drying_complete"
                | "ams_drying_complete"
                | "queue_auto_off"
                | "auto_off_after"
        )
    {
        return Ok(());
    }
    let mut data = event["data"].clone();
    if !data.is_object() {
        data = json!({});
    }
    if let Some(fields) = event.as_object() {
        for (k, v) in fields {
            if k != "data" {
                data[k] = v.clone();
            }
        }
    }
    if let Some(qid) = data["queue_item_id"].as_i64()
        && let Some(item) = app.db.one("print_queue", json!({"id":qid})).await?
    {
        for k in [
            "created_by_id",
            "archive_id",
            "auto_off_after",
            "print_time_seconds",
            "ams_mapping",
        ] {
            if data[k].is_null() {
                data[k] = item[k].clone();
            }
        }
        if data["created_by_id"].is_null() {
            data["created_by_id"] = item["started_by_id"].clone();
        }
    }
    let kind = match kind {
        "print_complete" | "print_finished" => match string(&data, "status") {
            "failed" | "error" => "print_failed",
            "aborted" | "cancelled" | "canceled" | "stopped" => "print_stopped",
            "" | "completed" | "success" | "finished" => "print_complete",
            _ => return Ok(()),
        },
        "print_started" => "print_start",
        "notification" => string(&data, "event_type"),
        "ams_drying_complete" => "drying_complete",
        other => other,
    };
    if let Some(pid) = data["printer_id"].as_i64() {
        match kind {
            "print_start" => {
                automation::started(app, pid).await?;
                app.db
                    .delete_where(STATE, json!({"key":format!("bed:{pid}")}))
                    .await?;
                if missing_assignments(app, pid, &data).await.is_err() {
                    tracing::warn!(printer_id = pid, "Could not check print spool assignments");
                }
            }
            "print_complete" => {
                automation::finished(app, pid, false, data["auto_off_after"] == true).await?;
                save_state(
                    app,
                    &format!("bed:{pid}"),
                    json!({"filename":data["filename"],"at":now()}),
                )
                .await?;
            }
            "drying_complete" => return automation::finished(app, pid, true, false).await,
            "queue_auto_off" | "auto_off_after" => {
                return automation::finished(app, pid, false, true).await;
            }
            _ => {}
        }
    }
    if providers::EVENTS.contains(&kind) {
        notify(app, kind, &data).await?;
    }
    Ok(())
}

fn duration(secs: Option<i64>) -> String {
    match secs {
        Some(s) if s >= 3600 => format!("{}h {}m", s / 3600, s % 3600 / 60),
        Some(s) if s >= 0 => format!("{}m", s / 60),
        _ => "Unknown".into(),
    }
}

fn filename(data: &Value) -> String {
    let subtask = string(data, "subtask_name");
    if !subtask.is_empty() {
        return subtask.replace('_', " ");
    }
    let name = nonempty(data, "filename", nonempty(data, "current_print", "Unknown"))
        .rsplit('/')
        .next()
        .unwrap_or_default();
    for suffix in [".gcode.3mf", ".gcode", ".3mf"] {
        if let Some(v) = name.strip_suffix(suffix) {
            return v.to_owned();
        }
    }
    name.to_owned()
}

fn material(data: &Value) -> String {
    let mut parts = vec![];
    for usage in data["usage_results"].as_array().into_iter().flatten() {
        let ams = usage["ams_id"].as_u64().unwrap_or_default();
        let tray = usage["tray_id"]
            .as_u64()
            .unwrap_or_default()
            .saturating_add(1);
        let label = if ams >= 128 {
            "Ext".to_owned()
        } else {
            format!("AMS-{} T{tray}", letter(ams))
        };
        parts.push(format!(
            "{label} {}: {:.1}g",
            nonempty(usage, "material", "Unknown"),
            usage["weight_used"].as_f64().unwrap_or_default()
        ));
    }
    if parts.is_empty() {
        for slot in data["filament_slots"].as_array().into_iter().flatten() {
            parts.push(format!(
                "{}: {:.1}g",
                nonempty(slot, "type", "Unknown"),
                slot["used_g"].as_f64().unwrap_or_default()
            ));
        }
    }
    parts.join(" | ")
}

async fn variables(app: &App, kind: &str, data: &Value, archive: &Value) -> ApiResult<Value> {
    // Only template fields may leave the service, even for generic webhooks.
    let mut vars = delivery::base_data();
    for key in [
        "printer",
        "filename",
        "reason",
        "progress",
        "duration",
        "filament_grams",
        "filament_details",
        "finish_photo_url",
        "missing_slots",
        "missing_slot_details",
        "error_type",
        "error_detail",
        "task_name",
        "confidence",
        "action",
        "slot",
        "remaining_percent",
        "color",
        "items",
        "ams_label",
        "humidity",
        "temperature",
        "threshold",
        "bed_temp",
        "total_layers",
        "job_name",
        "target",
        "target_model",
        "waiting_reason",
        "completed_count",
        "material",
        "brand",
        "stock_g",
        "rate_g_day",
        "days_left",
        "lead_time_days",
    ] {
        match &data[key] {
            Value::String(s) => vars[key] = json!(s.chars().take(4096).collect::<String>()),
            v if v.is_boolean() || v.is_number() => vars[key] = v.clone(),
            _ => {}
        }
    }
    if let Some(name) = data["printer_name"].as_str() {
        vars["printer"] = json!(name);
    } else if let Some(pid) = data["printer_id"].as_i64()
        && let Some(p) = app.db.one("printers", json!({"id":pid})).await?
    {
        vars["printer"] = p["name"].clone();
    }
    if kind.starts_with("print_") || kind == "first_layer_complete" || kind == "bed_cooled" {
        vars["filename"] = json!(if data["filename"].is_null()
            && data["subtask_name"].is_null()
            && data["current_print"].is_null()
        {
            filename(archive)
        } else {
            filename(data)
        });
    }
    if matches!(kind, "print_start" | "queue_job_started" | "print_progress") {
        let secs = data["remaining_time"]
            .as_i64()
            .or_else(|| data["print_time_seconds"].as_i64())
            .or_else(|| archive["print_time_seconds"].as_i64());
        vars[if kind == "print_progress" {
            "remaining_time"
        } else {
            "estimated_time"
        }] = json!(duration(secs));
        let format = if setting(app, "time_format").await? == "12h" {
            "%-I:%M %p"
        } else {
            "%H:%M"
        };
        vars["eta"] = json!(
            secs.filter(|&s| s > 0)
                .and_then(chrono::Duration::try_seconds)
                .and_then(|d| local_time().checked_add_signed(d))
                .map(|d| d.format(format).to_string())
                .unwrap_or_else(|| "Unknown".into())
        );
    }
    if matches!(kind, "print_complete" | "print_failed" | "print_stopped") {
        let actual = parse_time(&archive["completed_at"])
            .zip(parse_time(&archive["started_at"]))
            .map(|(end, start)| (end - start).num_seconds());
        let secs = data["actual_time_seconds"]
            .as_i64()
            .or(actual)
            .or_else(|| data["print_time_seconds"].as_i64())
            .or_else(|| archive["print_time_seconds"].as_i64());
        if vars["duration"].is_null() {
            vars["duration"] = json!(duration(secs));
        }
        if vars["reason"].is_null() {
            vars["reason"] = json!(nonempty(
                data,
                "failure_reason",
                nonempty(archive, "failure_reason", "Unknown")
            ));
        }
        if vars["filament_grams"].is_null() {
            vars["filament_grams"] = json!(
                data["actual_filament_grams"]
                    .as_f64()
                    .or_else(|| archive["filament_used_grams"].as_f64())
                    .map(|g| format!("{g:.1}"))
                    .unwrap_or_else(|| "Unknown".into())
            );
        }
        if vars["filament_details"].is_null() {
            vars["filament_details"] = json!(material(data));
        }
    }
    if kind == "maintenance_due"
        && let Some(items) = data["items"].as_array()
    {
        vars["items"] = json!(
            items
                .iter()
                .map(|item| format!(
                    "- {} ({})",
                    string(item, "name"),
                    if item["is_due"] == true {
                        "OVERDUE"
                    } else {
                        "Soon"
                    }
                ))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    Ok(vars)
}

pub(super) async fn notify(app: &App, kind: &str, data: &Value) -> ApiResult<()> {
    let printer = data["printer_id"].as_i64();
    let archive = if let Some(aid) = data["archive_id"]
        .as_i64()
        .or_else(|| data["current_archive_id"].as_i64())
    {
        app.db
            .one("print_archives", json!({"id":aid}))
            .await?
            .unwrap_or_default()
    } else {
        Value::Null
    };
    let uid = data["created_by_id"]
        .as_i64()
        .or_else(|| archive["created_by_id"].as_i64());
    let mut rows = app
        .db
        .find(
            PROVIDERS,
            json!({"enabled":true,(format!("on_{kind}")):true}),
        )
        .await?;
    rows.retain(|p| p["printer_id"].is_null() || printer.is_some_and(|id| p["printer_id"] == id));
    if rows.is_empty() && uid.is_none() {
        return Ok(());
    }
    let job = Delivery {
        kind: kind.to_owned(),
        printer,
        uid,
        vars: variables(app, kind, data, &archive).await?,
        targets: rows
            .into_iter()
            .map(|row| fields(&row, &["id", "provider_type", "config", "printer_id"]))
            .collect(),
        image: data["image_data"]
            .as_str()
            .filter(|s| s.len() <= 12 * 1024 * 1024)
            .and_then(|s| STANDARD.decode(s).ok()),
    };
    let sender = app.notification_delivery.sender();
    if let Some(sender) = sender {
        // Backpressure is bounded, and shutdown never waits for a slow transport.
        tokio::select! {
            biased;
            _=app.shutdown.cancelled()=>Ok(()),
            sent=sender.send(job)=>sent.map_err(|_|ApiError::internal("Notification delivery stopped")),
        }
    } else {
        // Standalone callers (including web-only status checks) have no worker.
        job.send(app).await
    }
}

/// The receiver exists only for the lifetime of the elected worker.
/// Only transport data enters this queue, never replayable printer events.
#[derive(Clone, Debug, Default)]
pub struct DeliveryQueue(Arc<Mutex<Option<mpsc::Sender<Delivery>>>>);

impl DeliveryQueue {
    fn sender(&self) -> Option<mpsc::Sender<Delivery>> {
        self.0.lock().unwrap().clone()
    }

    pub(super) fn attach(&self) -> ApiResult<mpsc::Receiver<Delivery>> {
        let mut slot = self.0.lock().unwrap();
        if slot.as_ref().is_some_and(|s| !s.is_closed()) {
            return Err(ApiError::internal("Notification worker already running"));
        }
        let (sender, receiver) = mpsc::channel(16);
        *slot = Some(sender);
        Ok(receiver)
    }
}

pub(super) struct Delivery {
    kind: String,
    printer: Option<i64>,
    uid: Option<i64>,
    vars: Value,
    targets: Vec<Value>,
    image: Option<Vec<u8>>,
}

pub(super) async fn deliveries(app: &App, mut receiver: mpsc::Receiver<Delivery>) {
    while let Some(job) = receiver.recv().await {
        if job.send(app).await.is_err() {
            tracing::warn!("Could not process notification delivery");
        }
    }
}

impl Delivery {
    async fn send(self, app: &App) -> ApiResult<()> {
        let kind = &self.kind;
        if let Some(uid) = self.uid
            && templates::user_email(app, kind, uid, &self.vars)
                .await
                .is_err()
        {
            tracing::warn!("User notification failed");
        }
        if self.targets.is_empty() {
            return Ok(());
        }
        let (title, body) = templates::message(app, kind, &self.vars).await?;
        let notification = delivery::Notification {
            kind,
            title: &title,
            body: &body,
            printer: self.printer,
            variables: &self.vars,
            image: self.image.as_deref(),
        };
        for target in self.targets {
            // A delayed job must not follow a reconfigured destination or scope.
            let Some(row) = app
                .db
                .one(
                    PROVIDERS,
                    json!({"id":target["id"],"enabled":true,(format!("on_{kind}")):true}),
                )
                .await?
            else {
                continue;
            };
            if row["config"] != target["config"]
                || row["provider_type"] != target["provider_type"]
                || row["printer_id"] != target["printer_id"]
            {
                continue;
            }
            if delivery::send(app, &row, &notification).await.is_err() {
                tracing::warn!(provider_id=?row["id"],"Could not record notification delivery");
            }
        }
        Ok(())
    }
}

fn letter(id: u64) -> char {
    char::from(b'A' + u8::try_from(id % 26).unwrap_or_default())
}

fn tray_id(ams: u64, tray: u64) -> Option<u64> {
    match (ams, tray) {
        (0..=7, 0..=3) => Some(ams * 4 + tray),
        (128..=191, _) => Some(ams),
        (254 | 255, 0..=1) => Some(254 + tray),
        _ => None,
    }
}

async fn missing_assignments(app: &App, pid: i64, data: &Value) -> ApiResult<()> {
    let mapping = &data["ams_mapping"];
    let decoded = mapping
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    let mut missing = std::collections::BTreeSet::new();
    if let Some(trays) = decoded
        .as_ref()
        .unwrap_or(mapping)
        .as_array()
        .filter(|a| !a.is_empty())
    {
        missing.extend(
            trays
                .iter()
                .filter_map(Value::as_u64)
                .filter(|n| matches!(n,0..=31|128..=191|254|255)),
        );
    } else {
        for encoded in data["raw_data"]["mapping"].as_array().into_iter().flatten() {
            let Some(n) = encoded
                .as_u64()
                .or_else(|| encoded.as_str()?.parse().ok())
                .filter(|n| *n < 65535)
            else {
                continue;
            };
            let unit = n >> 8;
            let slot = if unit >= 254 {
                u64::from(n & 255 == 255)
            } else {
                n & 3
            };
            if let Some(id) = tray_id(unit, slot) {
                missing.insert(id);
            }
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    for table in ["spool_assignment", "spoolman_slot_assignments"] {
        for row in app.db.find(table, json!({"printer_id":pid})).await? {
            if let (Some(ams), Some(tray)) = (row["ams_id"].as_u64(), row["tray_id"].as_u64())
                && let Some(id) = tray_id(ams, tray)
            {
                missing.remove(&id);
            }
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let snap = app.status(pid).await?;
    let mut labels = Vec::new();
    let mut details = Vec::new();
    for gid in missing {
        let label = match gid {
            254 => "Ext-L".to_owned(),
            255 => "Ext-R".to_owned(),
            128.. => format!("HT-{}", letter(gid - 128)),
            _ => format!("{}{}", letter(gid / 4), gid % 4 + 1),
        };
        let tray = if gid >= 254 {
            snap["vt_tray"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|t| t["id"] == gid)
        } else {
            snap["ams"]
                .as_array()
                .into_iter()
                .flatten()
                .find_map(|unit| {
                    let ams = unit["id"].as_u64()?;
                    unit["tray"]
                        .as_array()?
                        .iter()
                        .find(|t| t["id"].as_u64().and_then(|tray| tray_id(ams, tray)) == Some(gid))
                })
        }
        .unwrap_or(&Value::Null);
        details.push(format!(
            "- {label}: {}",
            nonempty(
                tray,
                "tray_sub_brands",
                nonempty(tray, "tray_type", "Unknown")
            )
        ));
        labels.push(label);
    }
    notify(app,"print_missing_spool_assignment",&json!({"printer_id":pid,"missing_slots":labels.join(", "),"missing_slot_details":details.join("\n")})).await
}

async fn threshold(app: &App, key: &str, default: f64) -> ApiResult<f64> {
    Ok(setting(app, key).await?.parse().unwrap_or(default))
}

async fn environment(app: &App, pid: i64, s: &Value, cursor: &mut Value) -> ApiResult<()> {
    let Some(units) = s["ams"].as_array().filter(|u| !u.is_empty()) else {
        return Ok(());
    };
    let humidity = threshold(app, "ams_humidity_fair", 60.).await?;
    let temp = threshold(app, "ams_temp_fair", 35.).await?;
    let limits: Value =
        serde_json::from_str(&setting(app, "ams_humidity_thresholds").await?).unwrap_or_default();
    let mut drying = false;
    for unit in units {
        let index = unit["id"].as_u64().unwrap_or_default();
        let ht = index >= 128 || unit["is_ams_ht"] == true;
        let label = if ht {
            format!("HT-{}", letter(index.saturating_sub(128)))
        } else {
            format!("AMS-{}", letter(index))
        };
        drying |= unit["dry_time"].as_i64().unwrap_or_default() > 0
            || matches!(unit["dry_status"].as_i64(), Some(1..=3));
        let mut limit = None::<f64>;
        for tray in unit["tray"].as_array().into_iter().flatten() {
            let material = string(tray, "tray_type").to_ascii_uppercase();
            if material.is_empty() {
                continue;
            }
            let threshold = limits[&material]
                .as_f64()
                .or_else(|| limits["default"].as_f64())
                .unwrap_or(humidity);
            limit = Some(limit.unwrap_or(threshold).min(threshold));
        }
        for (field, key, threshold) in [
            ("humidity", "humidity", limit.unwrap_or(humidity)),
            ("temp", "temperature", temp),
        ] {
            let Some(value) = unit[field].as_f64().filter(|v| *v > threshold) else {
                continue;
            };
            let ck = format!("alarm:{index}:{key}");
            if parse_time(&cursor[&ck]).is_some_and(|t| t > Utc::now() - chrono::Duration::hours(1))
            {
                continue;
            }
            let kind = format!("ams_{}{key}_high", if ht { "ht_" } else { "" });
            notify(
                app,
                &kind,
                &json!({"printer_id":pid,"ams_label":label,(key):value,"threshold":threshold}),
            )
            .await?;
            cursor[ck] = json!(now());
        }
    }
    if cursor["drying"] == true && !drying {
        automation::finished(app, pid, true, false).await?;
    }
    cursor["drying"] = json!(drying);
    Ok(())
}

async fn snapshot(app: &App, pid: i64, s: &Value) -> ApiResult<()> {
    let key = format!("snapshot:{pid}");
    let old = state(app, &key).await?;
    let mut cursor = old.clone();
    if s["connected"] != true {
        if cursor["connected"] == true {
            cursor["connected"] = json!(false);
            cursor["offline_since"] = json!(now());
            save_state(app, &key, cursor).await?;
        }
        return Ok(());
    }
    cursor["connected"] = json!(true);
    cursor["offline_since"] = Value::Null;
    let active = matches!(webhook::normalized(s), "printing" | "paused" | "preparing");
    if active {
        let mut data = fields(
            s,
            &[
                "filename",
                "subtask_name",
                "current_print",
                "remaining_time",
                "total_layers",
            ],
        );
        data["printer_id"] = json!(pid);
        let progress = s["progress"].as_f64().unwrap_or(0.);
        let milestone = [75, 50, 25]
            .into_iter()
            .find(|&v| progress >= f64::from(v))
            .unwrap_or(0);
        if i64::from(milestone) > cursor["progress"].as_i64().unwrap_or(0) {
            data["progress"] = json!(milestone);
            notify(app, "print_progress", &data).await?;
            cursor["progress"] = json!(milestone);
        }
        if s["layer_num"].as_i64().is_some_and(|n| n >= 2) && cursor["layer"] == 1 {
            notify(app, "first_layer_complete", &data).await?;
        }
        cursor["layer"] = s["layer_num"].clone();
    } else {
        cursor["progress"] = json!(0);
        cursor["layer"] = Value::Null;
        let key = format!("bed:{pid}");
        let bed = state(app, &key).await?;
        if !bed.is_null()
            && let Some(t) = s["temperatures"]["bed"].as_f64()
        {
            let limit = threshold(app, "bed_cooled_threshold", 35.).await?;
            if t <= limit {
                app.db.delete_where(STATE, json!({"key":key})).await?;
                notify(app,"bed_cooled",&json!({"printer_id":pid,"filename":bed["filename"],"bed_temp":t,"threshold":limit})).await?;
            }
        }
    }
    let mut errors = vec![];
    for e in s["hms_errors"].as_array().into_iter().flatten() {
        let code = string(e, "code");
        if code.is_empty() {
            continue;
        }
        if !old["errors"]
            .as_array()
            .is_some_and(|v| v.iter().any(|e| e == code))
        {
            notify(
                app,
                "printer_error",
                &json!({"printer_id":pid,"error_type":"HMS","error_detail":code}),
            )
            .await?;
        }
        errors.push(code);
    }
    cursor["errors"] = json!(errors);
    environment(app, pid, s, &mut cursor).await?;
    if cursor != old {
        save_state(app, &key, cursor).await?;
    }
    Ok(())
}

pub(super) async fn offline(app: &App) -> ApiResult<()> {
    for row in app.db.list(STATE).await? {
        let Some(pid) = string(&row, "key")
            .strip_prefix("snapshot:")
            .and_then(|p| p.parse::<i64>().ok())
        else {
            continue;
        };
        if !parse_time(&row["value"]["offline_since"])
            .is_some_and(|t| t <= Utc::now() - chrono::Duration::minutes(1))
        {
            continue;
        }
        if app.status(pid).await?["connected"] == true {
            continue;
        }
        let mut tx = app.db.begin().await?;
        let current = tx.get(STATE, id(&row)?).await?;
        if current["value"] != row["value"] {
            continue;
        }
        let mut cursor = row["value"].clone();
        cursor["offline_since"] = Value::Null;
        tx.update(STATE, id(&row)?, json!({"value":cursor,"updated_at":now()}))
            .await?;
        tx.commit().await?;
        notify(app, "printer_offline", &json!({"printer_id":pid})).await?;
    }
    Ok(())
}

async fn queue_notice(app: &App, kind: &str, item: &Value, previous: &Value) -> ApiResult<()> {
    let source = if let Some(aid) = item["archive_id"].as_i64() {
        app.db
            .one("print_archives", json!({"id":aid}))
            .await?
            .unwrap_or_default()
    } else if let Some(lid) = item["library_file_id"].as_i64() {
        app.db
            .one("library_files", json!({"id":lid}))
            .await?
            .unwrap_or_default()
    } else {
        Value::Null
    };
    let printer = if let Some(pid) = item["printer_id"].as_i64() {
        app.db
            .one("printers", json!({"id":pid}))
            .await?
            .unwrap_or_default()
    } else {
        Value::Null
    };
    let model = nonempty(
        previous,
        "target_model",
        nonempty(item, "target_model", nonempty(&printer, "model", "Printer")),
    );
    let target = printer["name"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Any {model}"));
    let data = json!({
        "job_name":nonempty(&source,"print_name",nonempty(&source,"filename","Unknown")),
        "printer_id":item["printer_id"],"printer_name":target,"target":target,"target_model":model,
        "waiting_reason":item["waiting_reason"],"reason":item["error_message"],
        "print_time_seconds":item["print_time_seconds"],
    });
    notify(app, kind, &data).await
}

/// The queue publishes acknowledgments and failures. Observe the remaining
/// transitions from active rows only, keeping a cursor across leader changes.
pub(super) async fn queue_changes(app: &App) -> ApiResult<()> {
    let providers = app.db.find(PROVIDERS, json!({"enabled":true})).await?;
    let interested = |kind: &str| providers.iter().any(|p| p[format!("on_{kind}")] == true);
    if ![
        "queue_job_added",
        "queue_job_assigned",
        "queue_job_waiting",
        "queue_job_skipped",
        "queue_job_failed",
        "queue_completed",
    ]
    .into_iter()
    .any(interested)
    {
        return Ok(());
    }
    let old = state(app, "queue").await?;
    let mut next = json!({"active":{},"completed":old["completed"].as_u64().unwrap_or_default()});
    let mut jobs = app
        .db
        .find("print_queue", json!({"status":"pending"}))
        .await?;
    jobs.extend(
        app.db
            .find("print_queue", json!({"status":"printing"}))
            .await?,
    );
    let mut notices = Vec::new();
    for row in &jobs {
        let key = id(row)?.to_string();
        let before = &old["active"][&key];
        if before.is_null() && old.is_object() && interested("queue_job_added") {
            notices.push(("queue_job_added", row.clone(), Value::Null));
        }
        if before["target_model"].is_string()
            && before["printer_id"].is_null()
            && row["printer_id"].is_number()
            && interested("queue_job_assigned")
        {
            notices.push(("queue_job_assigned", row.clone(), before.clone()));
        }
        if row["status"] == "pending"
            && !string(row, "waiting_reason").is_empty()
            && before["waiting_reason"] != row["waiting_reason"]
            && interested("queue_job_waiting")
        {
            notices.push(("queue_job_waiting", row.clone(), Value::Null));
        }
        next["active"][key] = fields(row, &["printer_id", "target_model", "waiting_reason"]);
    }
    if let Some(active) = old["active"].as_object() {
        for key in active.keys() {
            if !next["active"][key].is_null() {
                continue;
            }
            let Ok(qid) = key.parse::<i64>() else {
                continue;
            };
            let Some(row) = app.db.one("print_queue", json!({"id":qid})).await? else {
                continue;
            };
            match string(&row, "status") {
                "skipped" if interested("queue_job_skipped") => {
                    notices.push(("queue_job_skipped", row, Value::Null))
                }
                "failed" if row["started_at"].is_null() && interested("queue_job_failed") => {
                    notices.push(("queue_job_failed", row, Value::Null))
                }
                "completed" => {
                    next["completed"] = json!(
                        next["completed"]
                            .as_u64()
                            .unwrap_or_default()
                            .saturating_add(1)
                    )
                }
                _ => {}
            }
        }
    }
    let count = next["completed"].as_u64().unwrap_or_default();
    if jobs.is_empty() {
        next["completed"] = json!(0);
    }
    if next != old {
        save_state(app, "queue", next).await?;
    }
    for (kind, row, before) in notices {
        queue_notice(app, kind, &row, &before).await?;
    }
    if jobs.is_empty() && count > 0 && interested("queue_completed") {
        notify(app, "queue_completed", &json!({"completed_count":count})).await?;
    }
    Ok(())
}
