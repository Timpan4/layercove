use layercove_rs::testing::Server;
use serde_json::{Value, json};

#[tokio::test]
async fn discovery_can_be_stopped_from_a_different_replica() {
    // No worker is started. Only the DB-backed request lifecycle is exercised.
    let a = Server::start().await;
    let b = Server::with_app(a.app.clone()).await;
    let path = "/api/v1/discovery";
    let command =
        |server: &Server, op: &str| server.client.post(server.url(&format!("{path}/{op}")));
    let status = |server: &Server| server.client.get(server.url(&format!("{path}/status")));
    let body = command(&a, "start?duration=5")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(body["running"], true);
    assert_eq!(
        status(&b)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["running"],
        true
    );
    command(&b, "stop")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        status(&a)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["running"],
        false
    );
    assert_eq!(
        command(&a, "scan")
            .json(&json!({"subnet":"invalid"}))
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    assert_eq!(
        command(&a, "start?duration=-1")
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    let response = command(&a, "scan")
        .json(&json!({"subnet":"192.168.10.0/24"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(response.json::<Value>().await.unwrap()["running"], true);
    let response = command(&b, "scan/stop")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(response.json::<Value>().await.unwrap()["running"], false);
}
