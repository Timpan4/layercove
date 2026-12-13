//! Exercise independent database pools, application instances and HTTP listeners.
//! A local ephemeral Postgres database supplied by CI runs the same contract.
use futures_util::{SinkExt, StreamExt};
use layercove_rs::{App, Db, testing::Server};
use serde_json::json;
use std::time::Duration;
use tempfile::tempdir;
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[tokio::test]
async fn separate_pools_serialize_claims_and_preserve_rows_on_restart() {
    let dir = tempdir().unwrap();
    let url = format!("sqlite://{}/layercove.db", dir.path().display());
    persistence(&url).await;
}

#[tokio::test]
#[ignore = "requires an empty, disposable LAYERCOVE_TEST_POSTGRES database"]
async fn postgres_rollout() {
    let url = std::env::var("LAYERCOVE_TEST_POSTGRES").expect("supply disposable test DB");
    assert!(url.starts_with("postgres"));
    persistence(&url).await;
    http_rollout(&url).await;
}

async fn persistence(url: &str) {
    let (a, b) = tokio::join!(Db::connect(url), Db::connect(url));
    let (a, b) = (a.unwrap(), b.unwrap());
    let row = a
        .insert("printers", json!({"name":"A","provider":"moonraker"}))
        .await
        .unwrap();
    let id = row["id"].as_i64().unwrap();
    assert_eq!(b.get("printers", id).await.unwrap()["is_active"], true);
    let command = b
        .insert(
            "device_commands",
            json!({"printer_id":id,"operation":"print/pause","payload":{"paused":true}}),
        )
        .await
        .unwrap();
    let filter = json!({"id":command["id"],"status":"pending"});
    let (r1, r2) = tokio::join!(
        a.update_where(
            "device_commands",
            filter.clone(),
            json!({"status":"claimed"})
        ),
        b.update_where("device_commands", filter, json!({"status":"claimed"}))
    );
    assert_eq!(r1.unwrap() + r2.unwrap(), 1);
    let owner = a.insert("users", json!({"username":"alex"})).await.unwrap();
    a.insert(
        "printer_owners",
        json!({"user_id":owner["id"],"printer_id":id}),
    )
    .await
    .unwrap();
    let mut tx = b.begin().await.unwrap();
    tx.update("printers", id, json!({"name":"unfinished"}))
        .await
        .unwrap();
    drop(tx);
    let c = Db::connect(url).await.unwrap();
    assert_eq!(c.get("printers", id).await.unwrap()["name"], "A");
    assert_eq!(
        c.one("device_commands", json!({"printer_id":id}))
            .await
            .unwrap()
            .unwrap()["payload"]["paused"],
        true
    );
    c.delete("printers", id).await.unwrap();
    assert!(
        b.find("printer_owners", json!({"printer_id":id}))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(c.find("printers", json!({"wrong":1})).await.is_err());
    c.delete("users", owner["id"].as_i64().unwrap())
        .await
        .unwrap();
}

#[tokio::test]
async fn replicas_share_settings_secrets_and_live_events() {
    let dir = tempdir().unwrap();
    http_rollout(&format!("sqlite://{}/layercove.db", dir.path().display())).await;
}

async fn http_rollout(url: &str) {
    let dir = tempdir().unwrap();
    let a = Server::with_app(App::open(dir.path(), url).await.unwrap()).await;
    let b = Server::with_app(App::open(dir.path(), url).await.unwrap()).await;
    let message = a.app.encrypt("fixture").unwrap();
    assert_eq!(b.app.decrypt(&message).unwrap(), "fixture");
    assert_eq!(a.app.jwt_secret, b.app.jwt_secret);
    for server in [&a, &b] {
        assert_eq!(
            server
                .client
                .get(server.url("/ready"))
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(
            server
                .client
                .get(server.url("/api/v1/no-such-endpoint"))
                .send()
                .await
                .unwrap()
                .status(),
            404
        );
    }
    let response = a
        .client
        .patch(a.url("/api/v1/settings/"))
        .json(&json!({"currency":"SEK"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    let settings = b
        .client
        .get(b.url("/api/v1/settings"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(settings["currency"], "SEK");
    let (mut socket, _) = connect_async(b.url("/api/v1/ws").replacen("http", "ws", 1))
        .await
        .unwrap();
    socket
        .send(Message::text(r#"{"type":"ping"}"#))
        .await
        .unwrap();
    let receive = async |socket: &mut tokio_tungstenite::WebSocketStream<_>| {
        let msg = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str::<serde_json::Value>(msg.to_text().unwrap()).unwrap()
    };
    assert_eq!(receive(&mut socket).await["type"], "pong");
    let event = json!({"type":"inventory_changed","data":{"spool_id":7}});
    a.app.publish(event.clone()).await.unwrap();
    assert_eq!(receive(&mut socket).await, event);
    socket.close(None).await.unwrap();
}
