//! Provider workers already reconnect. Leave a waking printer's job pending
//! until normal dispatch observes fresh idle telemetry and checks its material.
use super::*;
use crate::notifications::{plug_script, plug_status, switch_plug};
use futures_util::{StreamExt, stream};
use tokio::sync::{mpsc, oneshot};

const META: &str = "app_metadata";
const PLUGS: &str = "smart_plugs";
const BOOT_WINDOW: chrono::Duration = chrono::Duration::seconds(180);

#[derive(serde::Serialize, Deserialize)]
struct Attempt {
    item_id: i64,
    plug_id: i64,
    verified: bool,
}

impl Attempt {
    fn read(record: &Value) -> Option<Self> {
        serde_json::from_str(text(&record["value"])).ok()
    }

    fn recent(record: &Value, item_id: i64, plug_id: i64) -> bool {
        Self::read(record).is_some_and(|a| a.item_id == item_id && a.plug_id == plug_id)
            && timestamp(text(&record["updated_at"])).is_some_and(|t| Utc::now() - t < BOOT_WINDOW)
    }
}

pub(super) type Sender = mpsc::Sender<Request>;
pub(super) enum Request {
    Wake(Value, Value),
    Accessories {
        item: Value,
        primary: i64,
        done: oneshot::Sender<ApiResult<()>>,
    },
}

// Bound both queued and active device I/O. Dropping the worker relinquishes
// all of its outstanding plug requests along with the worker lease.
pub(super) async fn run(app: &App, mut requests: mpsc::Receiver<Request>) {
    stream::poll_fn(|cx| requests.poll_recv(cx))
        .for_each_concurrent(8, |request| async move {
            match request {
                Request::Wake(item, plug) => {
                    if let Err(e) = wake(app, &item, &plug).await {
                        tracing::warn!(item=?item["id"], status=?e.status, "Queue power-on failed");
                    }
                }
                Request::Accessories {
                    item,
                    primary,
                    done,
                } => {
                    let _ = done.send(accessories(app, &item, primary).await);
                }
            }
        })
        .await;
}

fn key(pid: i64) -> Value {
    json!({"key":format!("queue_power_on:{pid}")})
}

async fn outlets(app: &App, pid: i64) -> ApiResult<Vec<Value>> {
    let mut plugs = app
        .db
        .find(
            PLUGS,
            json!({"printer_id":pid,"enabled":true,"auto_on":true}),
        )
        .await?;
    plugs.retain(|p| {
        matches!(text(&p["plug_type"]), "tasmota" | "homeassistant" | "rest") && !plug_script(p)
    });
    plugs.sort_by_key(|p| p["id"].as_i64());
    Ok(plugs)
}

pub(super) async fn request(app: &App, sender: &Sender, item: &Value, pid: i64) -> ApiResult<bool> {
    let Some(plug) = outlets(app, pid).await?.into_iter().next() else {
        return Ok(false);
    };
    if let Some(record) = app.db.one(META, key(pid)).await?
        && Attempt::recent(&record, id(item)?, id(&plug)?)
    {
        return Ok(true);
    }
    // A full mailbox defers this printer until the next tick.
    if let Ok(permit) = sender.try_reserve() {
        let mut item = item.clone();
        item["waiting_reason"] = json!(OFFLINE);
        permit.send(Request::Wake(item, plug));
    }
    Ok(true)
}

async fn eligible(
    tx: &mut Tx,
    pid: i64,
    item: &Value,
    plug: &Value,
    src: &Value,
) -> ApiResult<bool> {
    if !item["cancel_requested_at"].is_null()
        || tx.get(QUEUE, id(item)?).await? != *item
        || tx.get(PLUGS, id(plug)?).await? != *plug
        || tx
            .one(QUEUE, json!({"printer_id":pid,"status":"printing"}))
            .await?
            .is_some()
        || (item["require_previous_success"] == true && previous_failed(tx, pid).await?)
    {
        return Ok(false);
    }
    let printer = tx.get("printers", pid).await?;
    if printer["is_active"] != true
        || (printer["awaiting_plate_clear"] == true && plate_gate(tx).await?)
    {
        return Ok(false);
    }
    // App::status also reports "offline" for stale telemetry. A stale
    // connected session is not evidence that the printer has powered off.
    if let Some(row) = tx
        .one("printer_snapshots", json!({"printer_id":pid}))
        .await?
    {
        let s = &row["status"];
        if s["connected"] != false
            || s["reconciling_after_restore"] == true
            || s["telemetry_stale"] == true
            || (!s["state"].is_null() && !text(&s["state"]).eq_ignore_ascii_case("offline"))
            || (!s["id"].is_null() && s["id"] != pid)
            || (!s["provider"].is_null() && s["provider"] != printer["provider"])
        {
            return Ok(false);
        }
    }
    Ok(src["deleted_at"].is_null()
        && source::filename(src).is_ok()
        && source::compatible(src, &printer).is_ok())
}

async fn needs_power(app: &App, plug: &Value) -> ApiResult<Option<bool>> {
    if plug["plug_type"] == "rest"
        && text(&plug["rest_status_url"]).is_empty()
        && !text(&plug["rest_on_url"]).trim().is_empty()
    {
        return Ok(Some(true));
    }
    let status = plug_status(app, plug).await?;
    Ok(
        match (status["reachable"].as_bool(), text(&status["state"])) {
            (Some(true), "ON") => Some(false),
            (Some(true), "OFF") => Some(true),
            _ => None,
        },
    )
}

async fn wake(app: &App, item: &Value, plug: &Value) -> ApiResult<()> {
    let pid = item["printer_id"]
        .as_i64()
        .ok_or_else(|| ApiError::bad("Missing printer"))?;
    let _power_guard = app.printer_interlock(pid).await;
    let mut attempt = Attempt {
        item_id: id(item)?,
        plug_id: id(plug)?,
        verified: false,
    };
    let (table, source_id) = source::key(item)?;
    let mut tx = app.db.begin().await?;
    if let Some(record) = tx.one(META, key(pid)).await?
        && Attempt::recent(&record, attempt.item_id, attempt.plug_id)
    {
        return Ok(());
    }
    let src = tx.get(table, source_id).await?;
    if !eligible(&mut tx, pid, item, plug, &src).await? || app.shutdown.is_cancelled() {
        return Ok(());
    }
    // Serialize the attempt across workers and restarts before any network I/O.
    let claim = tx
        .upsert(
            META,
            key(pid),
            json!({"value":serde_json::to_string(&attempt)?,"updated_at":now()}),
        )
        .await?;
    tx.commit().await?;
    let slice = source::inspect(app, &src, &item["plate_id"]).await?;
    if slice.path.is_none() || slice.missing_plate || app.shutdown.is_cancelled() {
        return Ok(());
    }
    let Some(switch_on) = needs_power(app, plug).await? else {
        return Ok(());
    };
    let mut tx = app.db.begin().await?;
    if tx.one(META, key(pid)).await?.as_ref() != Some(&claim)
        || tx.get(table, source_id).await? != src
        || !eligible(&mut tx, pid, item, plug, &src).await?
        || app.shutdown.is_cancelled()
    {
        return Ok(());
    }
    tx.commit().await?;
    if app.shutdown.is_cancelled() {
        return Ok(());
    }
    if switch_on {
        switch_plug(app, plug, "on", true).await?;
    }
    // A dispatch or replacement during the request has already consumed or
    // superseded this attempt. A late reply cannot arm another job.
    attempt.verified = true;
    app.db
        .update_where(
            META,
            json!({"id":claim["id"], "value":claim["value"], "updated_at":claim["updated_at"]}),
            json!({"value":serde_json::to_string(&attempt)?}),
        )
        .await?;
    Ok(())
}

// Consume the marker with the print claim. Only the original dispatch task,
// never a recovering worker or another queued item, may enable accessories.
pub(super) async fn take_wake(tx: &mut Tx, pid: i64, item_id: i64) -> ApiResult<Option<i64>> {
    let Some(record) = tx.one(META, key(pid)).await? else {
        return Ok(None);
    };
    tx.delete(META, id(&record)?).await?;
    Ok(Attempt::read(&record)
        .filter(|a| a.item_id == item_id && a.verified)
        .map(|a| a.plug_id))
}

pub(super) async fn extras(sender: &Sender, primary: i64, item: &Value) -> ApiResult<()> {
    let (done, result) = oneshot::channel();
    let stopped = || ApiError::conflict("Print preparation interrupted");
    sender
        .send(Request::Accessories {
            item: item.clone(),
            primary,
            done,
        })
        .await
        .map_err(|_| stopped())?;
    result.await.map_err(|_| stopped())?
}

async fn accessories(app: &App, item: &Value, primary: i64) -> ApiResult<()> {
    let pid = item["printer_id"]
        .as_i64()
        .ok_or_else(|| ApiError::bad("Missing printer"))?;
    for plug in outlets(app, pid).await? {
        let plug_id = id(&plug)?;
        if plug_id == primary {
            continue;
        }
        preparation::validated_status(app, pid, item).await?;
        if !matches!(needs_power(app, &plug).await, Ok(Some(true)))
            || app.db.one(PLUGS, json!({"id":plug_id})).await?.as_ref() != Some(&plug)
        {
            continue;
        }
        preparation::validated_status(app, pid, item).await?;
        if switch_plug(app, &plug, "on", true).await.is_err() {
            tracing::warn!(plug_id, "Queue accessory power-on failed");
        }
    }
    Ok(())
}
