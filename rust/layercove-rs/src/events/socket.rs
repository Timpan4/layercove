use super::Batch;
use crate::{Actor, ApiError, ApiResult, App, auth, id};
use axum::{
    Extension,
    extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade, close_code},
    http::{HeaderMap, Method, Uri},
    response::Response,
};
use futures_util::SinkExt;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
use tokio::{sync::broadcast, time::timeout};

const UNAUTHORIZED: u16 = 4401;

enum Audience {
    Everyone,
    Anonymous,
    User(i64),
}

/// Parse private routing metadata and serialize the payload only once per
/// process. A corrupt recipient must never degrade into a public broadcast.
pub(super) struct Event {
    id: i64,
    audience: Audience,
    printer: Option<i64>,
    kind: String,
    owner: Option<i64>,
    text: Utf8Bytes,
}

impl Event {
    pub(super) fn new(id: i64, mut event: Value) -> Option<Self> {
        let audience = match event.as_object_mut()?.remove("_user_id") {
            None => Audience::Everyone,
            Some(Value::Null) => Audience::Anonymous,
            Some(uid) => Audience::User(uid.as_i64()?),
        };
        let printer = event
            .get("printer_id")
            .or_else(|| event["data"].get("printer_id"));
        let printer = match printer {
            None | Some(Value::Null) => None,
            Some(pid) => Some(pid.as_i64()?),
        };
        Some(Self {
            id,
            audience,
            printer,
            kind: event["type"].as_str()?.to_owned(),
            owner: event["created_by_id"]
                .as_i64()
                .or_else(|| event["data"]["created_by_id"].as_i64()),
            text: event.to_string().into(),
        })
    }

    fn visible(&self, actor: &Actor) -> bool {
        let owner = match self.audience {
            Audience::User(uid) => Some(uid),
            _ => self.owner,
        };
        let allowed = match self.kind.as_str() {
            "printer_status" | "plate_not_empty" => actor.has("printers:read"),
            "print_start" | "print_complete" | "archive_created" | "archive_updated" => {
                actor.has("archives:read_all")
                    || (actor.has("archives:read_own") && actor.owns(owner))
            }
            "inventory_changed"
            | "spool_assignment_changed"
            | "spool_auto_assigned"
            | "spool_usage_logged"
            | "unknown_tag"
            | "missing_spool_assignment"
            | "spoolman_unavailable"
            | "spoolman_ssrf_blocked" => actor.has("inventory:read"),
            kind if kind.starts_with("spoolbuddy_") => actor.has("inventory:read"),
            kind if kind.starts_with("queue_item_") => actor.can_access("queue:read", owner),
            "pipeline_run_updated" => actor.has("pipelines:read"),
            "smart_plug_state" | "queue_auto_off" => actor.has("smart_plugs:read"),
            "maintenance_due" | "maintenance_reset" => actor.has("maintenance:read"),
            "ai_failure_detection" => actor.has("camera:view"),
            _ => actor.is_admin || (!actor.auth_enabled && actor.api_key_id.is_none()),
        };
        if !allowed {
            return false;
        }
        if actor.printer_ids.is_some() && !self.printer.is_some_and(|id| actor.printer(id).is_ok())
        {
            return false;
        }
        match self.audience {
            Audience::Everyone => true,
            Audience::Anonymous => !actor.auth_enabled,
            Audience::User(uid) => actor.api_key_id.is_none() && actor.user_id == Some(uid),
        }
    }
}

struct Session {
    app: App,
    actor: Actor,
    uri: Uri,
}

impl Session {
    async fn validate(&self) -> ApiResult<()> {
        // The browser must prove possession of a WS token when auth is on.
        // Never substitute an ambient cookie or promote a key to its owner.
        let current =
            auth::authenticate(&self.app, &HeaderMap::new(), &self.uri, &Method::GET).await?;
        current.require("websocket:connect")?;
        if current.auth_enabled != self.actor.auth_enabled
            || current.user_id != self.actor.user_id
            || current.api_key_id != self.actor.api_key_id
            || current.printer_ids != self.actor.printer_ids
            || current.is_admin != self.actor.is_admin
            || current.permissions != self.actor.permissions
        {
            return Err(ApiError::unauthorized("WebSocket authority changed"));
        }
        Ok(())
    }

    async fn revalidate(&self) -> Result<(), u16> {
        self.validate().await.map_err(|error| {
            if error.status.is_server_error() {
                close_code::ERROR
            } else {
                UNAUTHORIZED
            }
        })
    }

    async fn snapshot(
        &self,
        socket: &mut WebSocket,
        pid: i64,
        revisions: &mut HashMap<i64, i64>,
    ) -> Result<(), u16> {
        let (data, revision) = self
            .app
            .status_revision(pid)
            .await
            .map_err(|_| close_code::ERROR)?;
        revisions.insert(pid, revision);
        self.revalidate().await?;
        send(
            socket,
            json!({"type":"printer_status","printer_id":pid,"data":data})
                .to_string()
                .into(),
        )
        .await
    }

    async fn run(
        &self,
        socket: &mut WebSocket,
        mut receiver: broadcast::Receiver<Batch>,
        after: i64,
    ) -> Result<(), u16> {
        let mut revisions = HashMap::new();
        if self.actor.has("printers:read") {
            let printers = self
                .app
                .db
                .find("printers", json!({"is_active":true}))
                .await
                .map_err(|_| close_code::ERROR)?;
            for printer in printers {
                let pid = id(&printer).map_err(|_| close_code::ERROR)?;
                if self.actor.printer(pid).is_ok() {
                    self.snapshot(socket, pid, &mut revisions).await?;
                }
            }
        }
        loop {
            tokio::select! {
                batch = receiver.recv() => {
                    let batch = batch.map_err(|_| close_code::AGAIN)?;
                    self.revalidate().await?;
                    for event in batch.iter().filter(|e| e.id > after && e.visible(&self.actor)) {
                        if event.kind=="printer_status" && let Some(pid)=event.printer {
                            let latest=revisions.entry(pid).or_default();
                            if event.id<=*latest {continue;}
                            *latest=event.id;
                        }
                        send(socket, event.text.clone()).await?;
                    }
                }
                message = socket.recv() => match message {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(request) = serde_json::from_str::<Request>(&text) {
                            self.handle(socket, request, &mut revisions).await?;
                        }
                    }
                    Some(Ok(Message::Close(_))) => {
                        let _ = socket.flush().await;
                        return Ok(());
                    }
                    Some(Ok(_)) => {}
                    None | Some(Err(_)) => return Ok(()),
                }
            }
        }
    }

    async fn handle(
        &self,
        socket: &mut WebSocket,
        request: Request,
        revisions: &mut HashMap<i64, i64>,
    ) -> Result<(), u16> {
        match request {
            Request::Ping => {
                self.revalidate().await?;
                send(socket, Utf8Bytes::from_static(r#"{"type":"pong"}"#)).await?;
            }
            Request::GetStatus { printer_id } => {
                if self.actor.has("printers:read")
                    && self.actor.printer(printer_id).is_ok()
                    && self
                        .app
                        .db
                        .one("printers", json!({"id":printer_id,"is_active":true}))
                        .await
                        .map_err(|_| close_code::ERROR)?
                        .is_some()
                {
                    self.snapshot(socket, printer_id, revisions).await?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request {
    Ping,
    GetStatus { printer_id: i64 },
}

async fn send(socket: &mut WebSocket, text: Utf8Bytes) -> Result<(), u16> {
    timeout(Duration::from_secs(10), socket.send(Message::Text(text)))
        .await
        .map_err(|_| close_code::AGAIN)?
        .map_err(|_| close_code::AWAY)
}

pub(super) async fn upgrade(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    uri: Uri,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    actor.require("websocket:connect")?;
    let session = Session { app, actor, uri };
    session.validate().await?;
    let (receiver, after) = session.app.events.subscribe(&session.app.db).await?;
    Ok(ws
        .max_message_size(4096)
        .max_frame_size(4096)
        .on_upgrade(move |mut socket| async move {
            let end = tokio::select! {
                biased;
                _ = session.app.shutdown.cancelled() => Err(close_code::RESTART),
                end = session.run(&mut socket, receiver, after) => end,
            };
            if let Err(code) = end {
                let frame = CloseFrame {
                    code,
                    reason: Utf8Bytes::default(),
                };
                let _ = timeout(
                    Duration::from_secs(1),
                    socket.send(Message::Close(Some(frame))),
                )
                .await;
            }
        }))
}
