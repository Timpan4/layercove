//! Each listener owns its own application, connection pool and event pump.
use chrono::{Duration as Age, Utc};
use futures_util::{SinkExt, StreamExt};
use layercove_rs::{App, events, id, testing::Server};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    net::TcpStream,
    time::{Duration, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Error, Message},
};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
const LIMIT: Duration = Duration::from_secs(5);

async fn replicas() -> (TempDir, Server, Server) {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}/events.db", dir.path().display());
    let a = Server::with_app(App::open(dir.path(), &url).await.unwrap()).await;
    let b = Server::with_app(App::open(dir.path(), &url).await.unwrap()).await;
    (dir, a, b)
}

async fn connect(server: &Server, query: &str) -> Result<Socket, Error> {
    let url = server
        .url(&format!("/api/v1/ws{query}"))
        .replacen("http", "ws", 1);
    connect_async(url).await.map(|(socket, _)| socket)
}

async fn next(socket: &mut Socket) -> Message {
    timeout(LIMIT, socket.next())
        .await
        .expect("WebSocket stalled")
        .unwrap()
        .unwrap()
}

async fn receive(socket: &mut Socket) -> Value {
    let frame = next(socket).await;
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
}

async fn closed(socket: &mut Socket, code: u16) {
    let Message::Close(Some(frame)) = next(socket).await else {
        panic!("expected close before any further data");
    };
    assert_eq!(u16::from(frame.code), code);
}

async fn issue(app: &App, token: &str, username: Option<&str>, nonce: Option<String>) {
    app.db
        .insert(
            "auth_ephemeral_tokens",
            json!({
                "token_type":"websocket", "token":token, "username":username, "nonce":nonce.or_else(||username.map(|_|format!("session:fixture-{token}"))),
                "expires_at":Utc::now()+Age::minutes(10)
            }),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn anonymous_fanout_starts_at_upgrade_and_stops_when_auth_is_enabled() {
    let (_dir, a, b) = replicas().await;
    a.app.publish(json!({"type":"old"})).await.unwrap();
    let mut socket = connect(&b, "").await.unwrap();
    a.app
        .publish(json!({"type":"queue_item_acked","_user_id":42,"queue_item_id":3}))
        .await
        .unwrap();
    a.app
        .publish(json!({"type":"queue_item_acked","_user_id":null,"queue_item_id":4}))
        .await
        .unwrap();
    let global = json!({"type":"inventory_changed","data":{"spool_id":7}});
    a.app.publish(global.clone()).await.unwrap();
    assert_eq!(
        receive(&mut socket).await,
        json!({"type":"queue_item_acked","queue_item_id":4})
    );
    assert_eq!(receive(&mut socket).await, global);

    a.app.db.set_setting("auth_enabled", "true").await.unwrap();
    a.app
        .publish(json!({"type":"inventory_changed"}))
        .await
        .unwrap();
    closed(&mut socket, 4401).await;
}

#[tokio::test]
async fn committed_burst_keeps_order_across_pages_and_shutdown_closes_the_socket() {
    let (_dir, a, b) = replicas().await;
    let mut socket = connect(&b, "").await.unwrap();
    let mut rollback = a.app.db.begin().await.unwrap();
    rollback
        .insert("app_events", json!({"event": {"type":"discarded"}}))
        .await
        .unwrap();
    drop(rollback);
    let mut tx = a.app.db.begin().await.unwrap();
    let event = |n| json!({"type":"inventory_changed","data":{"spool_id":n}});
    for n in 1..=100 {
        tx.insert("app_events", json!({"event":event(n)}))
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    b.app.publish(event(101)).await.unwrap();
    for n in 1..=101 {
        assert_eq!(receive(&mut socket).await, event(n));
    }
    b.app.shutdown.cancel();
    closed(&mut socket, 1012).await;
}

#[tokio::test]
async fn private_messages_reach_only_the_live_user_on_both_replicas() {
    let (_dir, a, b) = replicas().await;
    let alice = a
        .app
        .db
        .insert("users", json!({"username":"alice","role":"admin"}))
        .await
        .unwrap();
    a.app
        .db
        .insert("users", json!({"username":"bob","role":"admin"}))
        .await
        .unwrap();
    issue(&a.app, "first", Some("alice"), None).await;
    issue(&a.app, "second", Some("bob"), None).await;
    a.app.db.set_setting("auth_enabled", "true").await.unwrap();
    for query in ["", "?token=unknown"] {
        assert!(matches!(connect(&b, query).await, Err(Error::Http(r)) if r.status()==401));
    }
    let mut local = connect(&a, "?token=first").await.unwrap();
    let mut remote = connect(&b, "?token=first").await.unwrap();
    let mut other = connect(&b, "?token=second").await.unwrap();
    a.app
        .publish(json!({"type":"queue_item_failed","_user_id":null}))
        .await
        .unwrap();
    a.app
        .publish(json!({"type":"queue_item_uploading","_user_id":alice["id"],
                         "file_name":"model.3mf","queue_item_id":17}))
        .await
        .unwrap();
    let barrier = json!({"type":"inventory_changed"});
    b.app.publish(barrier.clone()).await.unwrap();
    for socket in [&mut local, &mut remote] {
        assert_eq!(
            receive(socket).await,
            json!({"type":"queue_item_uploading",
            "file_name":"model.3mf","queue_item_id":17})
        );
        assert_eq!(receive(socket).await, barrier);
    }
    assert_eq!(receive(&mut other).await, barrier);

    b.app
        .db
        .delete_where("auth_ephemeral_tokens", json!({"token":"first"}))
        .await
        .unwrap();
    a.app
        .db
        .update_where("users", json!({"username":"bob"}), json!({"role":"user"}))
        .await
        .unwrap();
    a.app.publish(barrier).await.unwrap();
    for socket in [&mut local, &mut remote, &mut other] {
        closed(socket, 4401).await;
    }
}

#[tokio::test]
async fn snapshots_status_requests_and_live_updates_obey_key_scope() {
    let (_dir, a, b) = replicas().await;
    for pid in [10, 11] {
        a.app
            .db
            .insert("printers", json!({"id":pid,"name":format!("Device {pid}")}))
            .await
            .unwrap();
        a.app
            .db
            .insert(
                "printer_snapshots",
                json!({"printer_id":pid,
            "status":{"connected":true,"state":"printing","progress":pid}}),
            )
            .await
            .unwrap();
    }
    let key = a
        .app
        .db
        .insert(
            "api_keys",
            json!({"name":"scoped","key_prefix":"fixture",
        "key_hash":"unused","printer_ids":[11]}),
        )
        .await
        .unwrap();
    let kid = id(&key).unwrap();
    issue(&a.app, "scoped", None, Some(format!("api_key:{kid}"))).await;
    a.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let mut socket = connect(&b, "?token=scoped").await.unwrap();
    let initial = receive(&mut socket).await;
    assert_eq!(initial["type"], "printer_status");
    assert_eq!(initial["printer_id"], 11);
    assert_eq!(initial["data"]["progress"], 11);

    for pid in [10, 11] {
        socket
            .send(Message::text(
                json!({"type":"get_status","printer_id":pid}).to_string(),
            ))
            .await
            .unwrap();
    }
    socket
        .send(Message::text(r#"{"type":"ping"}"#))
        .await
        .unwrap();
    assert_eq!(receive(&mut socket).await, initial);
    assert_eq!(receive(&mut socket).await, json!({"type":"pong"}));
    a.app
        .publish(json!({"type":"printer_status","printer_id":10,"data":{"progress":23}}))
        .await
        .unwrap();
    let update = json!({"type":"printer_status","printer_id":11,"data":{"progress":71}});
    a.app.publish(update.clone()).await.unwrap();
    assert_eq!(receive(&mut socket).await, update);
    a.app
        .db
        .update("api_keys", kid, json!({"enabled":false}))
        .await
        .unwrap();
    a.app
        .publish(json!({"type":"print_start","printer_id":11}))
        .await
        .unwrap();
    closed(&mut socket, 4401).await;
}

#[tokio::test]
async fn relay_recovers_pending_events_and_prunes_only_old_consumed_rows() {
    let (_dir, a, b) = replicas().await;
    let old = Utc::now() - Age::days(7);
    let consumed = a
        .app
        .db
        .insert(
            "app_events",
            json!({"event":{"type":"print_complete","printer_id":4},
        "created_at":old,"notified":true}),
        )
        .await
        .unwrap();
    a.app
        .db
        .insert(
            "app_events",
            json!({"event":{"type":"print_complete","printer_id":5,
        "data":{"filename":"recovered.3mf"}},"created_at":old}),
        )
        .await
        .unwrap();
    let fresh = json!({"type":"print_complete","printer_id":6,"data":{"filename":"new.3mf"}});
    a.app.publish(fresh.clone()).await.unwrap();
    let relay = tokio::spawn(events::deliver(b.app.clone()));
    timeout(LIMIT, async {
        loop {
            if a.app
                .db
                .one("notification_state", json!({"key":"bed:6"}))
                .await
                .unwrap()
                .is_some()
                && a.app
                    .db
                    .one("app_events", json!({"id":consumed["id"]}))
                    .await
                    .unwrap()
                    .is_none()
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("relay stalled");
    b.app.shutdown.cancel();
    timeout(LIMIT, relay).await.unwrap().unwrap().unwrap();
    let state = |pid| json!({"key":format!("bed:{pid}")});
    assert!(
        a.app
            .db
            .one("notification_state", state(4))
            .await
            .unwrap()
            .is_none()
    );
    let saved = a
        .app
        .db
        .one("notification_state", state(5))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved["value"]["filename"], "recovered.3mf");
    let newest = a
        .app
        .db
        .one("app_events", json!({"event":fresh}))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(newest["event"]["printer_id"], 6);
    assert_eq!(newest["notified"], true);
}

#[tokio::test]
async fn connecting_to_websocket_does_not_grant_other_read_permissions() {
    let (_dir, a, b) = replicas().await;
    let user = a
        .app
        .db
        .insert("users", json!({"username":"inventory","role":"user"}))
        .await
        .unwrap();
    let group = a
        .app
        .db
        .insert(
            "groups",
            json!({"name":"Inventory only","permissions":["websocket:connect","inventory:read"]}),
        )
        .await
        .unwrap();
    a.app
        .db
        .insert(
            "user_groups",
            json!({"user_id":user["id"],"group_id":group["id"]}),
        )
        .await
        .unwrap();
    issue(&a.app, "station", Some("inventory"), None).await;
    a.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let mut socket = connect(&b, "?token=station").await.unwrap();
    for kind in [
        "print_complete",
        "archive_updated",
        "maintenance_due",
        "smart_plug_state",
        "queue_item_failed",
        "pipeline_run_updated",
        "printer_status",
        "unknown_future_event",
    ] {
        a.app
            .publish(json!({"type":kind,"printer_id":3,"data":{"filename":"fixture.3mf"}}))
            .await
            .unwrap();
    }
    let allowed = json!({"type":"inventory_changed","data":{"spool_id":7}});
    a.app.publish(allowed.clone()).await.unwrap();
    assert_eq!(receive(&mut socket).await, allowed);
}

#[tokio::test]
async fn a_new_snapshot_suppresses_only_older_updates_for_that_printer() {
    let (_dir, a, b) = replicas().await;
    let printer = a
        .app
        .db
        .insert("printers", json!({"name":"Test","is_active":true}))
        .await
        .unwrap();
    let pid = id(&printer).unwrap();
    let mut socket = connect(&b, "").await.unwrap();
    assert_eq!(receive(&mut socket).await["printer_id"], pid);
    // Hold a transaction until just before get_status. The status reader
    // sees the latest value while the independent pump still has a backlog.
    let mut tx = a.app.db.begin().await.unwrap();
    let older = json!({"type":"printer_status","printer_id":pid,"data":{"progress":23}});
    let marker = json!({"type":"inventory_changed"});
    tx.insert("app_events", json!({"event":older}))
        .await
        .unwrap();
    tx.insert("app_events", json!({"event":marker}))
        .await
        .unwrap();
    let newest = tx
        .insert(
            "app_events",
            json!({"event":{"type":"printer_status","printer_id":pid,"data":{"progress":64}}}),
        )
        .await
        .unwrap();
    tx.upsert(
        "printer_snapshots",
        json!({"printer_id":pid}),
        json!({"status":{"progress":64,"_event_id":newest["id"]}}),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    socket
        .send(Message::text(
            json!({"type":"get_status","printer_id":pid}).to_string(),
        ))
        .await
        .unwrap();
    let mut progress = 0;
    let mut observed = false;
    for _ in 0..4 {
        let msg = receive(&mut socket).await;
        if msg == marker {
            observed = true;
        }
        if let Some(p) = msg["data"]["progress"].as_i64() {
            assert!(p >= progress, "live updates must not undo newer snapshots");
            progress = p;
        }
        if progress == 64 && observed {
            break;
        }
    }
    assert!(observed && progress == 64);
    let final_update = json!({"type":"printer_status","printer_id":pid,"data":{"progress":82}});
    a.app.publish(final_update.clone()).await.unwrap();
    assert_eq!(receive(&mut socket).await, final_update);
}

#[tokio::test]
async fn postgres_publishers_observe_commit_order_across_pools() {
    use sqlx::{AssertSqlSafe, Connection, PgConnection};
    let Ok(base) = std::env::var("LAYERCOVE_TEST_PG_SCHEMAS") else {
        return;
    };
    let schema = format!("lc_order_{}", uuid::Uuid::new_v4().simple());
    let mut db = PgConnection::connect(&base).await.unwrap();
    sqlx::query(AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&mut db)
        .await
        .unwrap();
    let mut url = url::Url::parse(&base).unwrap();
    url.query_pairs_mut()
        .append_pair("options[search_path]", &schema);
    let dir = tempfile::tempdir().unwrap();
    let a = App::open(dir.path(), url.as_str()).await.unwrap();
    let b = Server::with_app(App::open(dir.path(), url.as_str()).await.unwrap()).await;
    let mut socket = connect(&b, "").await.unwrap();
    let mut tx = a.db.begin().await.unwrap();
    let one = json!({"type":"inventory_changed","seq":1});
    let two = json!({"type":"inventory_changed","seq":2});
    tx.insert("app_events", json!({"event":one})).await.unwrap();
    let publisher = b.app.clone();
    let publish = publisher.publish(two.clone());
    tokio::pin!(publish);
    assert!(
        timeout(Duration::from_millis(300), &mut publish)
            .await
            .is_err()
    );
    tx.commit().await.unwrap();
    timeout(LIMIT, publish).await.unwrap().unwrap();
    assert_eq!(receive(&mut socket).await, one);
    assert_eq!(receive(&mut socket).await, two);
    socket.close(None).await.unwrap();
    b.shutdown().await;
    sqlx::query(AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&mut db)
        .await
        .unwrap();
}
