use super::*;
use crate::testing::Server;
use axum::{
    Router as TestRouter,
    routing::{get, post},
};

async fn fake(s: &Server) -> tokio::task::JoinHandle<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    s.app
        .db
        .set_setting("test_profile_provider", &base)
        .await
        .unwrap();
    async fn pull(Query(q): Query<HashMap<String, String>>) -> Json<Value> {
        if q.contains_key("cursor") {
            Json(json!({
                "next_cursor": "page2",
                "upserts": [{"id":"base","name":"Base","content":{"type":"filament","filament_type":["ABS"]}}]
            }))
        } else {
            Json(json!({
                "next_cursor": "page1",
                "upserts": [
                    {"id":"base","name":"Base","content":{"type":"filament","filament_type":["PLA"]}},
                    {"id":"custom","name":"Custom","content":{"type":"filament","inherits":"Base","pressure_advance":["0.02"]}}
                ]
            }))
        }
    }
    let routes = TestRouter::new()
        .route("/v1/user-service/user/login", post(||async {
            Json(json!({"accessToken":"fake-bambu-value"}))
        }))
        .route("/v1/iot-service/api/slicer/setting", get(||async {
            Json(json!({"filament":{
                "private": [{"setting_id":"42","name":"PLA"}],
                "public": [{"setting_id":"43","name":"PLA"}]
            }}))
        }).post(|Json(mut data):Json<Value>|async move {
            data["setting_id"]=json!("new");
            Json(data)
        }))
        .route("/v1/iot-service/api/slicer/setting/42",get(||async {
            Json(json!({"type":"filament","name":"PLA","base_id":"GFL99","setting":{"pressure_advance":"0.02"}}))
        }).delete(||async{StatusCode::NO_CONTENT}))
        .route("/v1/iot-service/api/user/bind",get(||async{
            Json(json!({"devices":[{"dev_id":"1","name":"Workshop","access_code":"private-code"}]}))
        }))
        .route("/auth/v1/token",post(||async {
            Json(json!({"access_token":"fake-orca-value","refresh_token":"fake-refresh","expires_in":3600}))
        }))
        .route("/auth/v1/user",get(||async {
            Json(json!({"id":"person","email":"fake@example.invalid"}))
        }))
        .route("/api/v1/sync/pull",get(pull));
    tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() })
}
#[tokio::test]
async fn provider_sync_tracks_source_revisions_and_never_exposes_tokens() {
    let s = Server::start().await;
    let server = fake(&s).await;
    for (path, field) in [
        ("/cloud/login", "success"),
        ("/orca-cloud/auth/password", "connected"),
    ] {
        let res = s
            .client
            .post(s.url(&format!("/api/v1{path}")))
            .json(&json!({"email":"fake@example.invalid","password":"fake-password"}))
            .send()
            .await
            .unwrap();
        let status = res.status();
        let data = res.json::<Value>().await.unwrap();
        assert_eq!(status, 200, "{data}");
        assert_eq!(data[field], true);
        assert!(!data.to_string().contains("fake-password"));
        assert!(!data.to_string().contains("-value"));
    }
    for key in ["bambu_cloud_token", "orca_cloud_token"] {
        assert!(
            s.app
                .db
                .setting(key)
                .await
                .unwrap()
                .unwrap()
                .starts_with("fernet:")
        )
    }
    let row = s
        .app
        .db
        .one(PROFILE, json!({"remote_profile_id":"custom"}))
        .await
        .unwrap()
        .unwrap();
    let pid = id(&row).unwrap();
    let path = s.url("/api/v1/slicer/catalog/orca/sync");
    let res = s.client.post(path).send().await.unwrap();
    let status = res.status();
    let data = res.json::<Value>().await.unwrap();
    assert_eq!(status, 200, "{data}");
    assert_eq!(data["cursor"], "page2");
    assert_eq!(list(&data["revision_ids"]).len(), 2);
    let rows = s.app.db.find(REV, json!({"profile_id":pid})).await.unwrap();
    assert_eq!(rows.len(), 2);
    let active = s
        .app
        .db
        .one(ACTIVE, json!({"profile_id":pid}))
        .await
        .unwrap()
        .unwrap();
    let revision = s
        .app
        .db
        .get(REV, active["revision_id"].as_i64().unwrap())
        .await
        .unwrap();
    assert_eq!(revision["content"]["filament_type"], json!(["ABS"]));
    assert_eq!(metadata(&revision)["source_content"]["inherits"], "Base");
    let res = s
        .client
        .post(s.url("/api/v1/slicer/catalog/cloud/sync"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(list(&res["revision_ids"]).len(), 1, "{res}");
    let devices = s
        .client
        .get(s.url("/api/v1/cloud/devices"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(devices[0]["name"], "Workshop");
    assert!(!devices.to_string().contains("private-code"));
    let edited = s
        .client
        .put(s.url("/api/v1/cloud/settings/42"))
        .json(&json!({"name":"New PLA"}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(edited["setting_id"], "new");
    assert_eq!(edited["setting"]["pressure_advance"], "0.02");
    assert_eq!(edited["setting"]["filament_settings_id"], r#""New PLA""#);
    server.abort();
    let _ = server.await;
}
