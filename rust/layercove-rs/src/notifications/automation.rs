use super::*;
use futures_util::{StreamExt, stream};
use std::collections::BTreeMap;

const TIMERS: &str = "smart_plug_auto_off_timers";

/// The caller has already authorized control of this printer. Monitor-only
/// subscriptions and auxiliary scripts must never be treated as power outlets.
pub async fn turn_off(app: &App, printer_id: i64) -> ApiResult<()> {
    let plugs = app
        .db
        .find(PLUGS, json!({"printer_id":printer_id,"enabled":true}))
        .await?;
    let mut switched = false;
    for plug in plugs {
        if plugs::script(&plug) || plug["plug_type"] == "mqtt" {
            continue;
        }
        plugs::switch(app, &plug, "off", false).await?;
        switched = true;
    }
    if !switched {
        return Err(ApiError::not_found("Smart plug not found"));
    }
    Ok(())
}

pub(super) async fn cancel(tx: &mut Tx, pid: i64) -> ApiResult<()> {
    tx.update(
        PLUGS,
        pid,
        json!({"auto_off_pending":false,"auto_off_pending_since":null}),
    )
    .await?;
    tx.delete_where(TIMERS, json!({"plug_id":pid})).await?;
    Ok(())
}

pub(super) async fn started(app: &App, printer: i64) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let rows = tx.find(PLUGS, json!({"printer_id":printer})).await?;
    for p in &rows {
        if p["auto_off_pending"] == true {
            cancel(&mut tx, id(p)?).await?;
        }
    }
    tx.commit().await?;
    let main = rows.iter().any(|r| {
        r["enabled"] == true
            && r["auto_on"] == true
            && r["plug_type"] != "mqtt"
            && !plugs::script(r)
    });
    for plug in rows {
        if plug["enabled"] != true
            || plug["auto_on"] != true
            || plug["plug_type"] == "mqtt"
            || main && plugs::script(&plug)
        {
            continue;
        }
        if plugs::switch(app, &plug, "on", true).await.is_err() {
            tracing::warn!(printer, "Auto-on failed");
        }
    }
    Ok(())
}

pub(super) async fn finished(
    app: &App,
    printer: i64,
    drying: bool,
    override_off: bool,
) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let rows = tx
        .find(PLUGS, json!({"printer_id":printer,"enabled":true}))
        .await?;
    for plug in rows {
        if plugs::script(&plug) || plug["plug_type"] == "mqtt" {
            continue;
        }
        if drying && plug["auto_off_after_drying"] != true
            || !drying && !override_off && plug["auto_off"] != true
        {
            continue;
        }
        let pid = id(&plug)?;
        let since = Utc::now();
        tx.update(
            PLUGS,
            pid,
            json!({"auto_off_pending":true,"auto_off_pending_since":since}),
        )
        .await?;
        tx.delete_where(TIMERS, json!({"plug_id":pid})).await?;
        if drying || plug["off_delay_mode"] != "temperature" {
            let minutes = plug[if drying {
                "off_delay_after_drying_minutes"
            } else {
                "off_delay_minutes"
            }]
            .as_i64()
            .unwrap_or(5)
            .clamp(0, 120);
            tx.insert(
                TIMERS,
                json!({"plug_id":pid,"due_at":since+chrono::Duration::minutes(minutes)}),
            )
            .await?;
        }
    }
    tx.commit().await
}

async fn pending(app: &App, p: &Value) -> ApiResult<()> {
    let Some(printer) = p["printer_id"].as_i64() else {
        return Ok(());
    };
    let pid = id(p)?;
    let timer = app.db.one(TIMERS, json!({"plug_id":pid})).await?;
    let due = timer.as_ref().and_then(|r| parse_time(&r["due_at"]));
    let since = parse_time(&p["auto_off_pending_since"]);
    let now = Utc::now();
    let temperature = timer.is_none() && p["off_delay_mode"] == "temperature";
    let stale = due
        .or(since)
        .is_none_or(|t| now - t > chrono::Duration::hours(if temperature { 1 } else { 2 }));
    let snap = app.status(printer).await?;
    let state = webhook::normalized(&snap);
    let cancel_only = stale
        || matches!(
            state,
            "printing" | "paused" | "preparing" | "error" | "cancelled"
        );
    if !cancel_only {
        if !matches!(state, "completed" | "idle") {
            return Ok(());
        }
        if temperature {
            let temperatures = &snap["temperatures"];
            let Some(first) = temperatures["nozzle"].as_f64() else {
                return Ok(());
            };
            let second = temperatures["nozzle_2"].as_f64().unwrap_or(first);
            if first.max(second) >= p["off_temp_threshold"].as_f64().unwrap_or(70.) {
                return Ok(());
            }
        } else {
            // Pre-deadline database versions only stored the start timestamp.
            let delay = p["off_delay_minutes"].as_i64().unwrap_or(5).clamp(0, 60);
            let delay = if p["auto_off_after_drying"] == true {
                delay.max(
                    p["off_delay_after_drying_minutes"]
                        .as_i64()
                        .unwrap_or(10)
                        .clamp(0, 120),
                )
            } else {
                delay
            };
            let deadline = due.or_else(|| since.map(|t| t + chrono::Duration::minutes(delay)));
            if deadline.is_none_or(|t| t > now) {
                return Ok(());
            }
        }
    }
    // Dispatch takes this same lock before claiming the printer. Hold it
    // through the OFF response and publication of the offline snapshot.
    let _guard = app.printer_interlock(printer).await;
    // Consume this exact pending request before network I/O. A concurrent
    // restart, new print, reconfiguration, or manual control can invalidate it.
    let mut tx = app.db.begin().await?;
    // Compare normalized timestamps in Rust. Legacy SQLite rows use a space
    // between date and time, so an ISO-formatted equality filter would miss them.
    let Some(current) = tx.one(PLUGS, json!({"id":pid})).await? else {
        return Ok(());
    };
    if current != *p {
        return Ok(());
    }
    let printing = tx
        .find("print_queue", json!({"printer_id":printer}))
        .await?
        .iter()
        .any(|r| {
            matches!(
                string(r, "status"),
                "printing" | "dispatching" | "uploading" | "starting"
            )
        });
    cancel(&mut tx, pid).await?;
    tx.commit().await?;
    if !cancel_only
        && !printing
        && matches!(
            webhook::normalized(&app.status(printer).await?),
            "completed" | "idle"
        )
    {
        plugs::switch(app, p, "off", true).await?;
    }
    Ok(())
}

async fn claim(app: &App, key: &str, bucket: &str) -> ApiResult<bool> {
    let mut tx = app.db.begin().await?;
    let filter = json!({"key":key});
    if tx
        .one(STATE, filter.clone())
        .await?
        .is_some_and(|r| r["value"] == bucket)
    {
        return Ok(false);
    }
    tx.upsert(STATE, filter, json!({"value":bucket,"updated_at":now()}))
        .await?;
    tx.commit().await?;
    Ok(true)
}

async fn plug_tick(app: &App, p: &Value, minutes: &[String]) -> ApiResult<()> {
    if p["plug_type"] == "mqtt" {
        return Ok(());
    }
    let pid = id(p)?;
    if p["schedule_enabled"] == true {
        // If both transitions elapsed, only apply the latest desired state.
        for minute in minutes.iter().rev() {
            if let Some(action) = ["on", "off"]
                .into_iter()
                .find(|action| p[format!("schedule_{action}_time")] == minute[11..])
            {
                if claim(app, &format!("schedule:{action}:{pid}"), minute).await? {
                    plugs::switch(app, p, action, false).await?;
                    return Ok(());
                }
                break;
            }
        }
    }
    if p["auto_off_pending"] == true && !plugs::script(p) {
        pending(app, p).await?;
    }
    Ok(())
}

async fn digest(app: &App, row: &Value, minute: &str) -> ApiResult<()> {
    let pid = id(row)?;
    if !claim(app, &format!("digest:{pid}"), minute).await? {
        return Ok(());
    }
    let mut items = app.db.find(DIGEST, json!({"provider_id":pid})).await?;
    if items.is_empty() {
        return Ok(());
    }
    items.sort_by_key(|r| r["id"].as_i64());
    let mut by_type = BTreeMap::<&str, Vec<&Value>>::new();
    for entry in &items {
        by_type
            .entry(string(entry, "event_type"))
            .or_default()
            .push(entry);
    }
    let mut lines = vec![];
    for (kind, entries) in by_type {
        let label = kind
            .split('_')
            .map(|s| {
                let mut chars = s.chars();
                chars
                    .next()
                    .map(|c| format!("{}{}", c.to_uppercase(), chars.as_str()))
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(format!("== {label} ({}) ==", entries.len()));
        for e in entries {
            let time = parse_time(&e["created_at"])
                .map(|t| t.format("%H:%M").to_string())
                .unwrap_or_default();
            let printer = e["printer_name"]
                .as_str()
                .map(|n| format!("[{n}] "))
                .unwrap_or_default();
            lines.push(format!("  {time} {printer}{}", string(e, "title")));
        }
        lines.push(String::new());
    }
    if !delivery::send(
        app,
        row,
        &delivery::Notification {
            kind: "daily_digest",
            title: &format!("Daily Digest - {} Events", items.len()),
            body: &lines.join("\n"),
            printer: None,
            variables: &Value::Null,
            image: None,
        },
    )
    .await?
    {
        return Ok(());
    }
    let mut tx = app.db.begin().await?;
    for entry in items {
        tx.delete_where(DIGEST, json!({"id":id(&entry)?,"provider_id":pid}))
            .await?;
    }
    tx.commit().await
}

fn schedule_minutes(previous: Option<DateTime<Utc>>, current: DateTime<Utc>) -> Vec<DateTime<Utc>> {
    // Only catch up within this worker lifetime. Never replay a long outage.
    let minute = |t: DateTime<Utc>| t.timestamp().div_euclid(60);
    let elapsed = previous.map_or(1, |t| (minute(current) - minute(t)).clamp(1, 15));
    (0..elapsed)
        .rev()
        .map(|n| current - chrono::Duration::minutes(n))
        .collect()
}

#[cfg(test)]
#[test]
fn skipped_schedule_minutes_cross_midnight_without_replaying_the_previous_pass() {
    let current = "2026-01-02T00:01:14Z".parse::<DateTime<Utc>>().unwrap();
    let previous = current - chrono::Duration::minutes(3);
    let minutes = schedule_minutes(Some(previous), current)
        .into_iter()
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        minutes,
        ["2026-01-01 23:59", "2026-01-02 00:00", "2026-01-02 00:01"]
    );
    assert_eq!(schedule_minutes(None, current), [current]);
    assert!(schedule_minutes(Some(current - chrono::Duration::days(1)), current).len() <= 15);
}

async fn tick(app: &App, minutes: &[String]) -> ApiResult<()> {
    let plugs = app.db.find(PLUGS, json!({"enabled":true})).await?;
    stream::iter(plugs)
        .for_each_concurrent(8, |p| async move {
            if plug_tick(app, &p, minutes).await.is_err() {
                tracing::warn!(plug_id=?p["id"],"Smart plug automation failed");
            }
        })
        .await;
    events::offline(app).await?;
    let providers = app
        .db
        .find(
            PROVIDERS,
            json!({"enabled":true,"daily_digest_enabled":true}),
        )
        .await?;
    for provider in providers {
        if let Some(minute) = minutes
            .iter()
            .rev()
            .find(|minute| provider["daily_digest_time"] == minute[11..])
            && digest(app, &provider, minute).await.is_err()
        {
            tracing::warn!(provider_id=?provider["id"],"Notification digest failed");
        }
    }
    events::queue_changes(app).await
}

async fn energy(app: &App) -> ApiResult<()> {
    let hour = Utc::now().format("%Y-%m-%d %H").to_string();
    for plug in app.db.find(PLUGS, json!({"enabled":true})).await? {
        if plug["plug_type"] == "mqtt" || plugs::script(&plug) {
            continue;
        }
        let pid = id(&plug)?;
        if !claim(app, &format!("energy:{pid}"), &hour).await? {
            continue;
        }
        let Ok(reading) = devices::status(app, &plug).await else {
            continue;
        };
        if let Some(total) = reading["energy"]["total"].as_f64() {
            app.db
                .insert(
                    "smart_plug_energy_snapshots",
                    json!({"plug_id":pid,"recorded_at":now(),"lifetime_kwh":total}),
                )
                .await?;
        }
        if let Some(watts) = reading["energy"]["power"].as_f64() {
            plugs::check_alerts(app, &plug, watts).await?;
        }
    }
    Ok(())
}

async fn schedules(app: &App) {
    let mut interval = tokio::time::interval(Duration::from_secs(5));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut previous = None;
    loop {
        interval.tick().await;
        let current = Utc::now();
        let minutes = schedule_minutes(previous, current)
            .into_iter()
            .map(|t| local_at(t).format("%Y-%m-%d %H:%M").to_string())
            .collect::<Vec<_>>();
        previous = Some(current);
        if tick(app, &minutes).await.is_err() {
            tracing::warn!("Failed to check notification schedules");
        }
    }
}

async fn snapshots(app: &App) {
    tokio::time::sleep(Duration::from_secs(30)).await;
    loop {
        if energy(app).await.is_err() {
            tracing::warn!("Smart plug energy snapshot failed");
        }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

/// All long-lived futures are owned by the exclusive worker and dropped on shutdown.
pub async fn worker(app: App) -> ApiResult<()> {
    let receiver = app.notification_delivery.attach()?;
    plugs::protect_legacy(&app).await?;
    templates::seed(&app).await?;
    tokio::select! {
        biased;
        _=app.shutdown.cancelled()=>Ok(()),
        _=events::deliveries(&app,receiver)=>Err(ApiError::internal("Notification delivery stopped")),
        _=schedules(&app)=>Err(ApiError::internal("Notification scheduler stopped")),
        _=snapshots(&app)=>Err(ApiError::internal("Energy scheduler stopped")),
        _=discovery::run(&app)=>Err(ApiError::internal("Discovery stopped")),
        _=mqtt::run(&app)=>Err(ApiError::internal("MQTT listener stopped")),
    }
}
