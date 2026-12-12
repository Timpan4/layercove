use super::*;
use crate::testing::Server;
use axum::{
    Router as TestRouter,
    routing::{get, post},
};

async fn fake(s: &Server) -> tokio::task::JoinHandle<()> {
    let created = std::sync::Arc::new(std::sync::Mutex::new(Value::Null));
    let saved = created.clone();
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
        }).post(move|Json(mut data):Json<Value>|async move {
            data["setting_id"]=json!("new");
            *saved.lock().unwrap()=data.clone();
            Json(data)
        }))
        .route("/v1/iot-service/api/slicer/setting/new",get(move||async move{Json(created.lock().unwrap().clone())}))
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
    serve_fake(s, routes).await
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

async fn serve_fake(s: &Server, routes: TestRouter) -> tokio::task::JoinHandle<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    s.app
        .db
        .set_setting("test_profile_provider", &base)
        .await
        .unwrap();
    tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() })
}
async fn post_json(s: &Server, path: &str, data: Value) -> Value {
    let res = s
        .client
        .post(s.url(&format!("/api/v1{path}")))
        .json(&data)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200, "{path}");
    res.json().await.unwrap()
}
#[tokio::test]
async fn pasted_tokens_keep_distinct_catalogs_across_switches_and_rotations() {
    let s = Server::start().await;
    let routes = TestRouter::new()
        .route(
            "/v1/design-user-service/my/preference",
            get(|headers: axum::http::HeaderMap| async move {
                Json(json!({"uid": if headers["authorization"]=="Bearer second"{22}else{11}}))
            }),
        )
        .route(
            "/v1/iot-service/api/slicer/setting",
            get(|| async {
                Json(json!({"filament":{"private":[{"setting_id":"42","name":"PLA"}]}}))
            }),
        );
    let server = serve_fake(&s, routes).await;
    let mut ids = Vec::new();
    for token in ["first", "second", "rotated"] {
        let data = post_json(&s, "/cloud/token", json!({"access_token":token})).await;
        assert_eq!(data["email"], "token-auth");
        ids.push(
            post_json(&s, "/slicer/catalog/cloud/sync", Value::Null).await["account_id"].clone(),
        );
    }
    assert_ne!(ids[0], ids[1]);
    assert_eq!(ids[0], ids[2]);
    server.abort();
}

#[tokio::test]
async fn failed_replacement_preserves_original_preset() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let s = Server::start().await;
    let deleted = Arc::new(AtomicBool::new(false));
    let flag = deleted.clone();
    let routes = TestRouter::new()
        .route(
            "/v1/user-service/user/login",
            post(|| async { Json(json!({"accessToken":"fake"})) }),
        )
        .route(
            "/v1/iot-service/api/slicer/setting/42",
            get(|| async {
                Json(json!({"type":"filament","name":"PLA","base_id":"GFL99","setting":{}}))
            })
            .delete(move || async move {
                flag.store(true, Ordering::SeqCst);
                StatusCode::NO_CONTENT
            }),
        )
        .route(
            "/v1/iot-service/api/slicer/setting",
            post(|Json(mut data): Json<Value>| async move {
                if data["name"] == "New PLA" {
                    return (StatusCode::BAD_GATEWAY, Json(Value::Null));
                }
                data["setting_id"] = json!("unconfirmed");
                (StatusCode::OK, Json(data))
            }),
        );
    let server = serve_fake(&s, routes).await;
    post_json(
        &s,
        "/cloud/login",
        json!({"email":"a@example.invalid","password":"fake"}),
    )
    .await;
    let res = s
        .client
        .put(s.url("/api/v1/cloud/settings/42"))
        .json(&json!({"name":"New PLA"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 502);
    assert!(!deleted.load(Ordering::SeqCst));
    let res = s
        .client
        .put(s.url("/api/v1/cloud/settings/42"))
        .json(&json!({"name":"Unconfirmed PLA"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 502);
    assert!(!deleted.load(Ordering::SeqCst));
    server.abort();
}

#[tokio::test]
async fn failed_firmware_lookup_does_not_report_up_to_date() {
    let s = Server::start().await;
    let server = fake(&s).await;
    post_json(
        &s,
        "/cloud/login",
        json!({"email":"a@example.invalid","password":"fake"}),
    )
    .await;
    let res = s
        .client
        .get(s.url("/api/v1/cloud/firmware-updates"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 502);
    server.abort();
}
#[tokio::test]
async fn callback_requires_original_redirect_and_state() {
    let s = Server::start().await;
    let server = fake(&s).await;
    let data = post_json(&s, "/orca-cloud/auth/start", json!({})).await;
    let url = url::Url::parse(string(&data["auth_url"])).unwrap();
    let redirect = url
        .query_pairs()
        .find(|(k, _)| k == "redirect_to")
        .unwrap()
        .1;
    let mut callback = url::Url::parse(&redirect).unwrap();
    callback.query_pairs_mut().append_pair("code", "one");
    let valid = callback.as_str();
    let finish = |url: &str| {
        s.client
            .post(s.url("/api/v1/orca-cloud/auth/finish"))
            .json(&json!({"callback_url":url}))
            .send()
    };
    for invalid in [
        valid.replace("localhost", "example.invalid"),
        valid.replace("41172", "41173"),
        valid.replace("/callback", "/other"),
        valid.replace("http:", "https:"),
        format!("{valid}&state=wrong"),
        "http://localhost:41172/callback?code=one".into(),
    ] {
        assert_eq!(finish(&invalid).await.unwrap().status(), 400);
    }
    assert_eq!(finish(valid).await.unwrap().status(), 200);
    assert_eq!(finish(valid).await.unwrap().status(), 400);
    server.abort();
}

#[tokio::test]
async fn parallel_orca_readers_share_a_rotated_session() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let s = Server::start().await;
    let server = fake(&s).await;
    post_json(
        &s,
        "/orca-cloud/auth/password",
        json!({"email":"a@example.invalid","password":"fake"}),
    )
    .await;
    server.abort();
    s.app
        .db
        .set_setting("orca_cloud_expires_at", "2000-01-01T00:00:00Z")
        .await
        .unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let routes=TestRouter::new().route("/auth/v1/token",post(move||{
        let n=calls.fetch_add(1,Ordering::SeqCst);
        async move{
            if n>0{return (StatusCode::UNAUTHORIZED,Json(json!({})))}
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            (StatusCode::OK,Json(json!({"access_token":"new","refresh_token":"rotated","expires_in":3600})))
        }
    })).route("/api/v1/sync/pull",get(||async{Json(json!([]))}));
    let server = serve_fake(&s, routes).await;
    let read = || s.client.get(s.url("/api/v1/orca-cloud/profiles")).send();
    let (a, b) = tokio::join!(read(), read());
    assert_eq!(
        (a.unwrap().status(), b.unwrap().status()),
        (StatusCode::OK, StatusCode::OK)
    );
    assert_eq!(count.load(Ordering::SeqCst), 1);
    server.abort();
}

#[tokio::test]
async fn dependencies_use_parent_kind_and_leave_untyped_collisions_unresolved() {
    let s = Server::start().await;
    let a = Actor {
        user_id: None,
        username: None,
        api_key_id: None,
        printer_ids: None,
        auth_enabled: false,
        is_admin: false,
        permissions: Default::default(),
    };
    let item = |kind: &str, key: &str| {
        sync::Item::new(key.into(), key.into(), kind, json!({}), Value::Null).unwrap()
    };
    let mut child = item("filament", "child");
    child.meta["source_inherits"] = json!("parent");
    let mut unknown = item("process", "unknown");
    unknown.content["dependency_id"] = json!("parent");
    let mut tx = s.app.db.begin().await.unwrap();
    sync::ingest(
        &mut tx,
        &a,
        sync::Snapshot {
            source: "orca_cloud",
            remote: "fake",
            name: "Fake",
            owner: None,
            cursor: None,
            partial: false,
            items: vec![
                item("filament", "parent"),
                item("process", "parent"),
                child,
                unknown,
            ],
        },
    )
    .await
    .unwrap();
    let parent = tx
        .one(
            PROFILE,
            json!({"profile_type":"filament","remote_profile_id":"parent"}),
        )
        .await
        .unwrap()
        .unwrap();
    for (key, expected) in [("child", json!([parent["id"]])), ("unknown", json!([]))] {
        let p = tx
            .one(PROFILE, json!({"remote_profile_id":key}))
            .await
            .unwrap()
            .unwrap();
        let r = tx
            .one(REV, json!({"profile_id":p["id"]}))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(r["resolved_metadata"]["dependency_ids"], expected);
    }
}

#[tokio::test]
async fn sidecar_failure_warns_without_disclosing_configuration() {
    use std::sync::{Arc, Mutex};
    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Capture {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let s = Server::start().await;
    s.app
        .db
        .set_setting(
            "bambu_studio_api_url",
            "http://private:synthetic@127.0.0.1:9",
        )
        .await
        .unwrap();
    let capture = Capture::default();
    let writer = capture.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let res = s
        .client
        .get(s.url("/api/v1/slicer/presets"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let logs = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
    assert!(
        logs.contains("Bundled profile catalog unavailable"),
        "{logs}"
    );
    assert!(!logs.contains("synthetic") && !logs.contains("127.0.0.1"));
}
