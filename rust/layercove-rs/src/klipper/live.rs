//! One cancellable, reconnecting subscription per active Moonraker printer.
use std::{collections::HashMap, time::Duration};

use futures_util::{SinkExt, StreamExt, stream::FuturesUnordered};
use reqwest::{StatusCode, Version, header};
use serde_json::{Value, json};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        handshake::{client::generate_key, derive_accept_key},
        protocol::{Role, WebSocketConfig},
    },
};
use tokio_util::sync::CancellationToken;

use super::{
    client::{Client, TIMEOUT, invalid_response, timed_out, transport, unavailable},
    lifecycle::Lifecycle,
};
use crate::{ApiResult, App, id, moonraker::MoonrakerStatus};

type Socket = WebSocketStream<reqwest::Upgraded>;

async fn connect(client: &Client) -> ApiResult<Socket> {
    let key = generate_key();
    let response = client
        .upgrade()
        .await?
        .version(Version::HTTP_11)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, &key)
        .send()
        .await
        .map_err(transport)?;
    let headers = response.headers();
    let has_token = |name: header::HeaderName, token: &str| {
        headers
            .get_all(name)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .any(|part| part.trim().eq_ignore_ascii_case(token))
    };
    if response.status() != StatusCode::SWITCHING_PROTOCOLS
        || !has_token(header::UPGRADE, "websocket")
        || !has_token(header::CONNECTION, "upgrade")
        || headers
            .get(header::SEC_WEBSOCKET_ACCEPT)
            .is_none_or(|v| v.as_bytes() != derive_accept_key(key.as_bytes()).as_bytes())
        || headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS)
        || headers.contains_key(header::SEC_WEBSOCKET_PROTOCOL)
    {
        return Err(invalid_response());
    }
    let stream = response.upgrade().await.map_err(transport)?;
    let limits = WebSocketConfig::default()
        .max_message_size(Some(4 * 1024 * 1024))
        .max_frame_size(Some(4 * 1024 * 1024));
    Ok(WebSocketStream::from_raw_socket(stream, Role::Client, Some(limits)).await)
}

async fn receive(socket: &mut Socket) -> ApiResult<Value> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => {
                let value: Value = serde_json::from_str(&text).map_err(|_| invalid_response())?;
                if !value.is_object() {
                    return Err(invalid_response());
                }
                return Ok(value);
            }
            Some(Ok(Message::Ping(_))) => socket.flush().await.map_err(|_| unavailable())?,
            Some(Ok(Message::Pong(_))) => return Ok(Value::Null),
            _ => return Err(unavailable()),
        }
    }
}

async fn notification(
    app: &App,
    state: &mut Lifecycle<'_>,
    cache: &mut MoonrakerStatus,
    mut msg: Value,
    bootstrap: bool,
) -> ApiResult<()> {
    let update = match msg["method"].as_str() {
        Some("notify_status_update") => msg
            .get_mut("params")
            .and_then(|p| p.get_mut(0))
            .map(Value::take),
        Some("notify_history_changed") => state.history(&msg["params"][0]),
        Some("notify_klippy_shutdown" | "notify_klippy_disconnected") => return Err(unavailable()),
        _ => None,
    };
    if let Some(update) = update {
        state.apply(app, cache, update, bootstrap).await?;
    }
    Ok(())
}

async fn request(
    app: &App,
    state: &mut Lifecycle<'_>,
    cache: &mut MoonrakerStatus,
    socket: &mut Socket,
    id: u8,
) -> ApiResult<()> {
    let mut objects = json!({"print_stats":null,"virtual_sdcard":null,"display_status":null,"extruder":null,"heater_bed":null});
    if id == 3 {
        objects = json!({});
    }
    if id != 2 {
        objects["configfile"] = json!(["settings"]);
    }
    let method = if id == 2 {
        "printer.objects.subscribe"
    } else {
        "printer.objects.query"
    };
    let call = json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"objects":objects}});
    timeout(TIMEOUT, async {
        socket
            .send(Message::text(call.to_string()))
            .await
            .map_err(|_| unavailable())?;
        loop {
            let mut msg = receive(socket).await?;
            if msg["id"] == id {
                if !msg["result"]["status"].is_object() || !msg["error"].is_null() {
                    return Err(invalid_response());
                }
                return state
                    .apply(app, cache, msg["result"]["status"].take(), true)
                    .await;
            }
            notification(app, state, cache, msg, true).await?;
        }
    })
    .await
    .map_err(|_| timed_out())?
}

async fn session(
    app: &App,
    state: &mut Lifecycle<'_>,
    client: &Client,
    connected_at: &mut Option<Instant>,
) -> ApiResult<()> {
    let mut socket = timeout(TIMEOUT, connect(client))
        .await
        .map_err(|_| timed_out())??;
    let mut cache = MoonrakerStatus::default();
    request(app, state, &mut cache, &mut socket, 1).await?;
    request(app, state, &mut cache, &mut socket, 2).await?;
    *connected_at = Some(Instant::now());
    let mut heartbeat = interval(Duration::from_secs(10));
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    heartbeat.tick().await;
    let mut awaiting_pong = false;
    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                if awaiting_pong { return Err(timed_out()) }
                timeout(TIMEOUT, socket.send(Message::Ping(Default::default())))
                    .await.map_err(|_| timed_out())?.map_err(|_| unavailable())?;
                awaiting_pong = true;
            }
            message = receive(&mut socket) => {
                let message = message?;
                if message.is_null() {
                    awaiting_pong = false;
                    state.persist(app, false).await?;
                } else if message["method"] == "notify_klippy_ready" {
                    request(app, state, &mut cache, &mut socket, 3).await?;
                } else {
                    notification(app, state, &mut cache, message, false).await?;
                }
            }
        }
    }
}

async fn monitor(
    app: &App,
    pid: i64,
    settings: &Value,
    cancel: CancellationToken,
) -> ApiResult<()> {
    let mut state = Lifecycle::load(app, pid, settings).await?;
    state.disconnected(app, "connecting").await?;
    let client = match Client::new(app, settings) {
        Ok(client) => client,
        Err(error) => {
            state.disconnected(app, "offline").await?;
            return Err(error);
        }
    };
    let mut seconds = 1_u64;
    loop {
        let mut connected_at = None;
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return state.disconnected(app, "offline").await,
            result = session(app, &mut state, &client, &mut connected_at) => {
                if result.is_err() {
                    tracing::debug!(printer_id = pid, "Moonraker subscription interrupted");
                }
            }
        }
        state.disconnected(app, "offline").await?;
        if app.db.get("printers", pid).await?["is_active"] != true {
            return Ok(());
        }
        if connected_at.is_some_and(|at| at.elapsed() >= Duration::from_secs(30)) {
            seconds = 1;
        }
        let delay = Duration::from_millis(seconds * 1000 + rand::random_range(0..=seconds * 200));
        tokio::select! {
            _ = cancel.cancelled() => return Ok(()),
            _ = sleep(delay) => {}
        }
        seconds = (seconds * 2).min(30);
    }
}

async fn devices(app: &App) -> ApiResult<HashMap<i64, Value>> {
    let mut settings: HashMap<_, _> = app
        .db
        .list("moonraker_printer_configs")
        .await?
        .into_iter()
        .filter_map(|row| Some((row["printer_id"].as_i64()?, row)))
        .collect();
    let mut active = HashMap::new();
    for row in app
        .db
        .find("printers", json!({"provider":"moonraker","is_active":true}))
        .await?
    {
        let pid = id(&row)?;
        if let Some(config) = settings.remove(&pid) {
            active.insert(pid, config);
        }
    }
    Ok(active)
}

/// Run the provider under the application's exclusive worker lease. All
/// subscription futures are owned here and drained on cooperative shutdown.
///
/// # Errors
/// Returns an error when the printer registry cannot be read. An individual
/// device failure is isolated and does not disconnect the rest of the fleet.
pub async fn worker(app: App) -> ApiResult<()> {
    let mut poll = interval(Duration::from_secs(3));
    poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut running: HashMap<i64, (Value, CancellationToken)> = HashMap::new();
    let mut sessions = FuturesUnordered::new();
    loop {
        tokio::select! {
            biased;
            _ = app.shutdown.cancelled() => break,
            Some((pid, result)) = sessions.next(), if !sessions.is_empty() => {
                running.remove(&pid);
                if let Err(_error) = result {
                    tracing::warn!(printer_id = pid, "Moonraker monitor stopped");
                } else {
                    poll.reset_immediately();
                }
            }
            _ = poll.tick() => {
                let desired = devices(&app).await?;
                for (pid, (config, cancel)) in &running {
                    if desired.get(pid) != Some(config) { cancel.cancel(); }
                }
                for (pid, config) in desired {
                    if running.contains_key(&pid) { continue }
                    let cancel = app.shutdown.child_token();
                    running.insert(pid, (config.clone(), cancel.clone()));
                    let app = &app;
                    sessions.push(async move { (pid, monitor(app, pid, &config, cancel).await) });
                }
            }
        }
    }
    while sessions.next().await.is_some() {}
    Ok(())
}
