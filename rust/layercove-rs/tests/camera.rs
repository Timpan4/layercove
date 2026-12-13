use axum::{
    Json, Router,
    body::Body,
    routing::{get, post},
};
use layercove_rs::{network::test_scope, testing::Server};
use reqwest::{RequestBuilder, Response};
use serde_json::{Value, json};
use std::{
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpListener, time::timeout};

async fn send(req: RequestBuilder, status: u16) -> Response {
    let resp = req.timeout(Duration::from_secs(10)).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), status, "{}", resp.url().path());
    resp
}

async fn value(req: RequestBuilder) -> Value {
    send(req, 200).await.json().await.unwrap()
}

struct Fake {
    url: String,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Fake {
    async fn start(routes: Router) -> Self {
        let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        Self {
            url,
            task: tokio::spawn(async move { axum::serve(socket, routes).await.unwrap() }),
        }
    }
}
fn frame(object: bool) -> Vec<u8> {
    let image = image::RgbImage::from_fn(160, 120, |x, y| {
        let v = if object && (50..105).contains(&x) && y > 55 {
            255
        } else {
            x as u8
        };
        image::Rgb([v, v, v])
    });
    let mut jpeg = Cursor::new(Vec::new());
    image.write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
    jpeg.into_inner()
}
async fn first_frame(response: &mut Response) -> Vec<u8> {
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"\xff\xd9\r\n") {
        bytes.extend(response.chunk().await.unwrap().expect("camera ended"));
        assert!(bytes.len() < 1024 * 1024);
    }
    assert!(bytes.starts_with(b"--frame\r\nContent-Type: image/jpeg\r\n"));
    let start = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    bytes[start..bytes.len() - 2].to_vec()
}

#[tokio::test]
async fn selected_and_default_share_one_stream_and_buffer_even_across_listeners() {
    let a = Server::start().await;
    let b = Server::with_app(a.app.clone()).await;
    let opens = Arc::new(AtomicUsize::new(0));
    let calls = opens.clone();
    let fake = Fake::start(Router::new().route(
        "/video",
        get(move || {
            calls.fetch_add(1, Ordering::SeqCst);
            async {
                Body::from_stream(async_stream::stream! {
                    for object in [false,true].into_iter().cycle(){
                        let jpeg=frame(object);
                        // Deliberately split SOI and EOI markers between chunks.
                        for part in [&jpeg[..1],&jpeg[1..jpeg.len()-1],&jpeg[jpeg.len()-1..]]{
                            yield Ok::<_,std::io::Error>(part.to_vec());
                        }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                })
            }
        }),
    ))
    .await;
    let db = &a.app.db;
    db.insert(
        "printers",
        json!({"id":1,"name":"Printer","provider":"moonraker"}),
    )
    .await
    .unwrap();
    db.insert("printer_cameras",json!({"printer_id":1,"id":2,"name":"Top","source":"manual","source_uid":"top","camera_type":"mjpeg","stream_url":format!("{}/video",fake.url),"is_primary":true})).await.unwrap();
    let mut one = send(
        a.client
            .get(a.url("/api/v1/printers/1/camera/stream?fps=30")),
        200,
    )
    .await;
    assert_eq!(
        one.headers()["content-type"],
        "multipart/x-mixed-replace; boundary=frame"
    );
    assert_eq!(first_frame(&mut one).await, frame(false));
    let mut two = send(
        b.client.get(b.url("/api/v1/printers/1/cameras/2/stream")),
        200,
    )
    .await;
    assert!(first_frame(&mut two).await.starts_with(b"\xff\xd8"));
    assert_eq!(
        value(a.client.get(a.url("/api/v1/printers/1/camera/status"))).await["active"],
        true
    );
    let snap = send(
        a.client.get(a.url("/api/v1/printers/1/camera/snapshot")),
        200,
    )
    .await;
    assert_eq!(snap.headers()["content-type"], "image/jpeg");
    assert!(snap.bytes().await.unwrap().ends_with(b"\xff\xd9"));
    drop(one);
    assert_eq!(
        value(a.client.post(a.url("/api/v1/printers/1/camera/stop"))).await,
        json!({"skipped":true,"stopped":0})
    );
    assert!(first_frame(&mut two).await.starts_with(b"\xff\xd8"));
    assert_eq!(opens.load(Ordering::SeqCst), 1);
    a.app.shutdown.cancel();
    timeout(Duration::from_secs(3), async {
        while two.chunk().await.unwrap().is_some() {}
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn moonraker_discovery_preserves_primary_overrides_and_redacts_urls() {
    let server = Server::start().await;
    let fake=Fake::start(Router::new()
        .route("/server/webcams/list",get(||async{Json(json!({"result":{"webcams":[
            {"uid":"a","name":"Overhead","service":"mjpegstreamer","stream_url":"/cam?private=hidden"},
            {"uid":"b","name":"Side","service":"webrtc-go2rtc","snapshot_url":"/shot"}
        ]}}))}))
        .route("/server/webcams/test",post(||async{Json(json!({"result":{}}))}))).await;
    let db = &server.app.db;
    db.insert(
        "printers",
        json!({"id":1,"name":"Core","provider":"moonraker"}),
    )
    .await
    .unwrap();
    db.insert("printers", json!({"id":2,"name":"Other"}))
        .await
        .unwrap();
    db.insert(
        "moonraker_printer_configs",
        json!({"printer_id":1,"base_url":fake.url}),
    )
    .await
    .unwrap();
    let cameras = server.url("/api/v1/printers/1/cameras");
    let client = &server.client;
    let rows = value(client.post(format!("{cameras}/sync"))).await;
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[0]["is_primary"], true);
    assert_eq!(rows[1]["supported_live"], false);
    assert_eq!(rows[1]["snapshot_available"], true);
    assert!(!rows.to_string().contains("hidden"));
    let selected = format!("{cameras}/{}", rows[1]["id"]);
    send(client.patch(&selected).json(&json!({"name":"Wrong"})), 400).await;
    send(client.delete(&selected), 409).await;
    send(
        client.delete(server.url(&format!("/api/v1/printers/2/cameras/{}", rows[1]["id"]))),
        404,
    )
    .await;
    value(
        client
            .patch(&selected)
            .json(&json!({"is_primary":true,"rotation":90})),
    )
    .await;
    value(client.post(format!("{cameras}/sync"))).await;
    let p = db.get("printers", 1).await.unwrap();
    assert_eq!(p["camera_rotation"], 90);
    assert_eq!(p["external_camera_type"], "snapshot");
    let printer = value(client.get(server.url("/api/v1/printers/1"))).await;
    assert_eq!(printer["capabilities"]["camera"], true);
    db.update(
        "printer_cameras",
        rows[1]["id"].as_i64().unwrap(),
        json!({"missing_since":"2025-01-01T00:00:00Z"}),
    )
    .await
    .unwrap();
    assert_eq!(
        value(client.get(&cameras)).await.as_array().unwrap().len(),
        1
    );
    let all = value(client.get(format!("{cameras}?include_history=true"))).await;
    assert_eq!(all[0]["history"], true);
    let restore = || client.post(format!("{selected}/restore-as-manual"));
    let manual = value(restore()).await;
    assert_eq!(manual["source"], "manual");
    assert_eq!(value(restore()).await["id"], manual["id"]);
    send(client.delete(&selected), 204).await;
    assert_eq!(value(client.get(&cameras)).await[0]["is_primary"], true);
}

#[tokio::test]
async fn calibration_rotates_compacts_and_compares_actual_images() {
    let server = Server::start().await;
    let images = Arc::new(AtomicUsize::new(0));
    let count = images.clone();
    let fake = Fake::start(Router::new().route(
        "/still",
        get(move || {
            let object = count.load(Ordering::SeqCst) > 0;
            async move { frame(object) }
        }),
    ))
    .await;
    server.app.db.insert("printers",json!({"id":1,"name":"Plate","external_camera_enabled":true,"external_camera_type":"mjpeg","external_camera_url":format!("{}/invalid",fake.url),"external_camera_snapshot_url":format!("{}/still",fake.url)})).await.unwrap();
    let base = server.url("/api/v1/printers/1/camera");
    let plate = format!("{base}/plate-detection");
    let client = &server.client;
    assert_eq!(
        value(client.get(format!("{base}/check-plate"))).await["needs_calibration"],
        true
    );
    for i in 0..6 {
        let res = value(client.post(format!("{plate}/calibrate?label=plate{i}"))).await;
        assert_eq!(res["success"], true, "{res}");
        assert_eq!(res["index"], i.min(4));
    }
    let refs = format!("{plate}/references");
    let list = value(client.get(&refs)).await;
    assert_eq!(list["references"].as_array().unwrap().len(), 5);
    assert_eq!(list["references"][0]["label"], "plate1");
    value(client.put(format!("{refs}/2?label=changed"))).await;
    value(client.delete(format!("{refs}/1"))).await;
    assert_eq!(
        value(client.get(&refs)).await["references"][1]["label"],
        "changed"
    );
    let photo = send(client.get(format!("{refs}/1/thumbnail")), 200)
        .await
        .bytes()
        .await
        .unwrap();
    assert_eq!(image::load_from_memory(&photo).unwrap().width(), 150);
    assert_eq!(
        value(client.get(format!("{base}/check-plate"))).await["is_empty"],
        true
    );
    images.store(1, Ordering::SeqCst);
    let check = value(client.get(format!("{base}/check-plate?include_debug_image=true"))).await;
    assert_eq!(check["is_empty"], false, "{}", check["message"]);
    assert!(
        check["debug_image_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );
    assert_eq!(
        value(client.delete(format!("{plate}/calibrate"))).await["success"],
        true
    );
    send(client.get(format!("{refs}/1/thumbnail")), 404).await;
}

#[tokio::test]
async fn camera_credentials_are_scoped_and_revocation_applies_on_other_replicas() {
    let server = Server::start().await;
    let other = Server::with_app(server.app.clone()).await;
    let fake = Fake::start(Router::new().route("/still", get(|| async { frame(false) }))).await;
    let db = &server.app.db;
    db.insert(
        "printers",
        json!({"id":1,"name":"Printer","provider":"moonraker"}),
    )
    .await
    .unwrap();
    db.insert("printer_cameras",json!({"printer_id":1,"id":2,"name":"Top","source":"manual","source_uid":"top","camera_type":"snapshot","snapshot_url":format!("{}/still",fake.url),"is_primary":true})).await.unwrap();
    let client = &server.client;
    let user = json!({"username":"CameraOwner","password":"Camera-987x"});
    value(client.post(server.url("/api/v1/auth/setup")).json(&json!({"auth_enabled":true,"admin_username":user["username"],"admin_password":user["password"]}))).await;
    let login = value(client.post(server.url("/api/v1/auth/login")).json(&user)).await;
    let bearer = login["access_token"].as_str().unwrap();
    let base = other.url("/api/v1/printers/1");
    let still = format!("{base}/cameras/2/snapshot");
    send(client.get(&still), 401).await;
    let keys = server.url("/api/v1/api-keys");
    let key = value(client.post(&keys).bearer_auth(bearer).json(&json!({
        "name":"Camera display","printer_ids":[1],"can_read_status":true
    })))
    .await;
    let key_token = value(
        client
            .post(server.url("/api/v1/printers/camera/stream-token"))
            .header("x-api-key", key["key"].as_str().unwrap()),
    )
    .await;
    let scoped = key_token["token"].as_str().unwrap();
    send(client.get(&still).query(&[("token", scoped)]), 200).await;
    send(
        client
            .get(other.url("/api/v1/printers/2/camera/snapshot"))
            .query(&[("token", scoped)]),
        403,
    )
    .await;
    send(
        client
            .delete(format!("{keys}/{}", key["id"]))
            .bearer_auth(bearer),
        200,
    )
    .await;
    send(client.get(&still).query(&[("token", scoped)]), 401).await;
    let short = value(
        client
            .post(server.url("/api/v1/printers/camera/stream-token"))
            .bearer_auth(bearer),
    )
    .await;
    let short = short["token"].as_str().unwrap();
    let tokens = server.url("/api/v1/auth/tokens");
    let long: Value = send(
        client
            .post(&tokens)
            .bearer_auth(bearer)
            .json(&json!({"name":"Room","scope":"camera_stream","expires_in_days":1})),
        201,
    )
    .await
    .json()
    .await
    .unwrap();
    let token = long["token"].as_str().unwrap();
    for credential in [short, token] {
        let photo = send(client.get(&still).query(&[("token", credential)]), 200).await;
        assert_eq!(photo.bytes().await.unwrap().as_ref(), frame(false));
        send(
            client
                .get(format!("{base}/cameras"))
                .query(&[("token", credential)]),
            401,
        )
        .await;
    }
    let thumb = format!("{base}/camera/plate-detection/references/0/thumbnail");
    send(client.get(&thumb).query(&[("token", short)]), 404).await;
    send(client.get(&thumb).query(&[("token", token)]), 401).await;
    send(
        client
            .delete(format!("{tokens}/{}", long["id"]))
            .bearer_auth(bearer),
        204,
    )
    .await;
    send(client.get(&still).query(&[("token", token)]), 401).await;
    send(
        client.get(other.url("/api/v1/obico/cached-frame/not-a-nonce")),
        404,
    )
    .await;
}

#[tokio::test]
async fn obico_polls_only_printing_cameras_and_consumes_each_frame_once() {
    let server = Server::start().await;
    let other = Server::with_app(server.app.clone()).await;
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let fake = Fake::start(
        Router::new()
            .route(
                "/still",
                get(move || {
                    count.fetch_add(1, Ordering::SeqCst);
                    async { frame(false) }
                }),
            )
            .route("/hc/", get(|| async { " OK\n" }))
            .route(
                "/p/",
                get(
                    |axum::extract::Query(q): axum::extract::Query<
                        std::collections::HashMap<String, String>,
                    >| async move {
                        let url = &q["img"];
                        let client = reqwest::Client::new();
                        let (a, b) = tokio::join!(client.get(url).send(), client.get(url).send());
                        let mut replies = [a.unwrap(), b.unwrap()];
                        replies.sort_by_key(|r| r.status());
                        let [frame_response, missing] = replies;
                        assert_eq!(missing.status(), 404);
                        assert_eq!(frame_response.status(), 200);
                        assert_eq!(frame_response.headers()["cache-control"], "no-store");
                        assert_eq!(frame_response.bytes().await.unwrap().as_ref(), frame(false));
                        Json(json!({"detections":[["spaghetti",0.9],["invalid",null]]}))
                    },
                ),
            ),
    )
    .await;
    let db = &server.app.db;
    for (pid, state) in [(1, "RUNNING"), (2, "IDLE")] {
        db.insert("printers",json!({"id":pid,"name":"Test","external_camera_type":"snapshot","external_camera_url":format!("{}/still",fake.url),"external_camera_enabled":true})).await.unwrap();
        db.upsert("printer_snapshots",json!({"printer_id":pid}),json!({"status":{"connected":true,"state":state,"current_print":"example.gcode","layer_num":2}})).await.unwrap();
    }
    let url = other.url("");
    for (k, v) in [
        ("obico_enabled", "true"),
        ("obico_ml_url", &fake.url),
        ("external_url", &url),
        ("obico_sensitivity", "high"),
    ] {
        db.set_setting(k, v).await.unwrap();
    }
    let health = value(
        server
            .client
            .post(server.url("/api/v1/obico/test-connection"))
            .json(&json!({"url":fake.url})),
    )
    .await;
    assert_eq!(health["ok"], true, "{health}");
    let status = other.url("/api/v1/obico/status");
    let worker = test_scope(layercove_rs::camera::worker(server.app.clone()));
    let observe = async {
        loop {
            let out = value(server.client.get(&status)).await;
            assert_eq!(out["last_error"], Value::Null, "{out}");
            if out["history"][0]["printer_id"] == 1 {
                assert_eq!(out["is_running"], true);
                assert_eq!(out["per_printer"]["1"]["frame_count"], 1);
                assert_eq!(out["per_printer"]["1"]["score"], 0.9);
                assert_eq!(out["history"][0]["class"], "safe");
                assert_eq!(out["history"][0]["score"], 0.);
                assert_eq!(out["history"][0]["detections"], 2);
                assert_eq!(calls.load(Ordering::SeqCst), 1);
                server.app.shutdown.cancel();
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    };
    let (result, ()) = timeout(Duration::from_secs(8), async {
        tokio::join!(worker, observe)
    })
    .await
    .unwrap();
    result.unwrap();
}

#[tokio::test]
async fn layer_changes_stitch_a_movie_only_for_the_matching_archive() {
    let server = Server::start().await;
    let (observed, mut frames) = tokio::sync::mpsc::channel(10);
    let fake = Fake::start(Router::new().route(
        "/still",
        get(move || {
            let signal = observed.clone();
            async move {
                signal.send(()).await.unwrap();
                frame(false)
            }
        }),
    ))
    .await;
    let db = &server.app.db;
    db.insert("printers",json!({"id":1,"name":"Printer","external_camera_type":"snapshot","external_camera_url":format!("{}/still",fake.url),"external_camera_enabled":true})).await.unwrap();
    for archive in [1, 2] {
        db.insert("print_archives",json!({"printer_id":1,"id":archive,"status":"printing","filename":"job.gcode","file_path":format!("archives/{archive}/job.gcode"),"file_size":1024})).await.unwrap();
    }
    let status = |state: &str, layer: u64| json!({"status":{"connected":true,"state":state,"current_print":"job.gcode","current_archive_id":1,"layer_num":layer,"provider_correlation_id":"test-job"}});
    db.upsert(
        "printer_snapshots",
        json!({"printer_id":1}),
        status("RUNNING", 1),
    )
    .await
    .unwrap();
    let observe = async {
        frames.recv().await.unwrap();
        db.upsert(
            "printer_snapshots",
            json!({"printer_id":1}),
            status("RUNNING", 4),
        )
        .await
        .unwrap();
        frames.recv().await.unwrap();
        db.update("print_archives", 1, json!({"status":"completed"}))
            .await
            .unwrap();
        db.upsert(
            "printer_snapshots",
            json!({"printer_id":1}),
            status("FINISH", 4),
        )
        .await
        .unwrap();
        loop {
            if let Some(path) =
                db.get("print_archives", 1).await.unwrap()["timelapse_path"].as_str()
            {
                let movie = tokio::fs::read(server.app.file(path).unwrap())
                    .await
                    .unwrap();
                assert_eq!(&movie[4..8], b"ftyp");
                assert!(movie.windows(4).any(|s| s == b"mdat"));
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(db.get("print_archives", 2).await.unwrap()["timelapse_path"].is_null());
        assert!(frames.try_recv().is_err());
        server.app.shutdown.cancel();
    };
    let (result, ()) = timeout(Duration::from_secs(12), async {
        tokio::join!(
            test_scope(layercove_rs::camera::worker(server.app.clone())),
            observe
        )
    })
    .await
    .unwrap();
    result.unwrap();
}

#[tokio::test]
async fn stale_obico_frames_are_unavailable_even_with_the_original_nonce() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    let server = Server::start().await;
    let dir = server.app.data_dir.join("obico");
    std::fs::create_dir_all(&dir).unwrap();
    let fixture = |byte| {
        let nonce = URL_SAFE_NO_PAD.encode([byte; 32]);
        let path = dir.join(format!("{}.jpg", hex::encode(Sha256::digest(&nonce))));
        std::fs::write(&path, frame(false)).unwrap();
        (
            server.url(&format!("/api/v1/obico/cached-frame/{nonce}")),
            path,
        )
    };
    let (fresh, _) = fixture(1);
    let (old, path) = fixture(2);
    std::fs::File::open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(31))
        .unwrap();
    send(server.client.get(&fresh), 200).await;
    send(server.client.get(&old), 404).await;
    assert!(!path.exists());
}

#[tokio::test]
async fn diagnostics_and_invalid_camera_routes_are_safe_without_devices() {
    let server = Server::start().await;
    let p = server.url("/api/v1/printers/1/camera");
    let client = &server.client;
    send(client.post(format!("{p}/diagnose")), 404).await;
    server
        .app
        .db
        .insert(
            "printers",
            json!({"id":1,"name":"Printer","provider":"moonraker"}),
        )
        .await
        .unwrap();
    send(client.post(format!("{p}/diagnose")), 501).await;
    send(client.get(format!("{p}/snapshot")), 503).await;
    let check = value(
        client
            .post(format!("{p}/external/test"))
            .query(&[("url", "file:///tmp/invalid"), ("camera_type", "snapshot")]),
    )
    .await;
    assert_eq!(check["success"], false);
    assert_eq!(
        value(client.get(format!("{p}/stop"))).await,
        json!({"stopped":0})
    );
    let invalid = client
        .get(format!("{p}/stream?fps=not-a-number"))
        .send()
        .await
        .unwrap();
    assert!(matches!(invalid.status().as_u16(), 400 | 422));
}

#[tokio::test]
async fn same_url_different_capture_modes_have_independent_streams() {
    let server = Server::start().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let fake = Fake::start(Router::new().route(
        "/video",
        get(move || {
            let second = calls.fetch_add(1, Ordering::SeqCst) != 0;
            async move { frame(second) }
        }),
    ))
    .await;
    let db = &server.app.db;
    db.insert(
        "printers",
        json!({"id":1,"name":"Test","provider":"moonraker"}),
    )
    .await
    .unwrap();
    for (id, kind, field) in [(1, "snapshot", "snapshot_url"), (2, "mjpeg", "stream_url")] {
        db.insert("printer_cameras",json!({"id":id,"printer_id":1,"name":kind,"source":"manual","source_uid":kind,"camera_type":kind,field:format!("{}/video",fake.url)})).await.unwrap();
    }
    let stream = |id| {
        server
            .client
            .get(server.url(&format!("/api/v1/printers/1/cameras/{id}/stream?fps=1")))
    };
    let mut snapshot = send(stream(1), 200).await;
    assert_eq!(first_frame(&mut snapshot).await, frame(false));
    let mut video = send(stream(2), 200).await;
    assert!(first_frame(&mut video).await == frame(true));
}

#[tokio::test]
async fn saved_http_camera_authenticates_without_exposing_userinfo() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let server = Server::start().await;
    let fake = Fake::start(Router::new().route(
        "/still",
        get(|headers: axum::http::HeaderMap| async move {
            if headers
                .get("authorization")
                .is_some_and(|h| *h == format!("Basic {}", STANDARD.encode("fixture:synthetic+@")))
            {
                Ok(frame(false))
            } else {
                Err(axum::http::StatusCode::UNAUTHORIZED)
            }
        }),
    ))
    .await;
    let url = format!(
        "{}/still",
        fake.url.replace("://", "://fixture:synthetic+%40@")
    );
    server.app.db.insert("printers",json!({"id":1,"name":"Test","external_camera_type":"snapshot","external_camera_enabled":true,"external_camera_url":url})).await.unwrap();
    let result = send(
        server
            .client
            .get(server.url("/api/v1/printers/1/camera/snapshot")),
        200,
    )
    .await;
    assert!(result.bytes().await.unwrap().as_ref() == frame(false));
}

#[tokio::test]
async fn saved_rtsp_userinfo_only_reaches_upstream_as_basic_auth() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use tokio::io::AsyncReadExt;
    let server = Server::start().await;
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = socket.local_addr().unwrap();
    let url = format!("rtsp://fixture:synthetic+%40@{addr}/video");
    server.app.db.insert("printers",json!({"id":1,"name":"Test","external_camera_type":"rtsp","external_camera_enabled":true,"external_camera_url":url})).await.unwrap();
    let upstream = async {
        let (mut client, _) = socket.accept().await.unwrap();
        let mut buf = Vec::new();
        while !buf.ends_with(b"\r\n\r\n") {
            assert!(buf.len() < 8192);
            buf.push(client.read_u8().await.unwrap());
        }
        let request = String::from_utf8(buf).unwrap();
        assert!(request.starts_with(&format!("OPTIONS rtsp://{addr}/video RTSP/1.0")));
        assert!(!request.contains("synthetic"));
        request.lines().any(|line| {
            line == format!(
                "Authorization: Basic {}",
                STANDARD.encode("fixture:synthetic+@")
            )
        })
    };
    let photo = server
        .client
        .get(server.url("/api/v1/printers/1/camera/snapshot"))
        .send();
    let (authenticated, response) = timeout(Duration::from_secs(8), async {
        tokio::join!(upstream, photo)
    })
    .await
    .unwrap();
    assert!(
        !response
            .unwrap()
            .text()
            .await
            .unwrap()
            .contains("synthetic")
    );
    assert!(authenticated);
}

#[tokio::test]
async fn discovery_matches_only_the_configured_origin_and_its_local_aliases() {
    let server = Server::start().await;
    let fake=Fake::start(Router::new()
        .route("/server/webcams/list",get(||async{Json(json!({"result":{"webcams":[
            {"uid":"other-host","service":"mjpegstreamer","stream_url":"http://camera.invalid:8080/video"},
            {"uid":"other-port","service":"mjpegstreamer","stream_url":"http://localhost:8081/video"},
            {"uid":"match","service":"mjpegstreamer","stream_url":"http://localhost:8080/video"}
        ]}}))}))
        .route("/server/webcams/test",post(||async{Json(json!({"result":{}}))}))).await;
    let db = &server.app.db;
    db.insert("printers",json!({"id":1,"name":"Test","provider":"moonraker","external_camera_url":"http://localhost:8080/video","external_camera_enabled":true,"camera_rotation":90})).await.unwrap();
    db.insert(
        "moonraker_printer_configs",
        json!({"printer_id":1,"base_url":fake.url}),
    )
    .await
    .unwrap();
    let rows = value(
        server
            .client
            .post(server.url("/api/v1/printers/1/cameras/sync")),
    )
    .await;
    assert_eq!(rows[0]["source_uid"], "match");
    assert_eq!(rows[0]["rotation"], 90);
}

#[tokio::test]
async fn camera_lease_transfers_between_processes() {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};
    const VOLUME: &str = "LAYERCOVE_CAMERA_TEST_VOLUME";
    const PORT: &str = "LAYERCOVE_CAMERA_TEST_PORT";
    async fn viewer(server: &Server, port: u16) -> Response {
        server.app.db.insert("printers",json!({"id":1,"name":"Test","external_camera_enabled":true,"external_camera_type":"mjpeg","external_camera_url":format!("http://127.0.0.1:{port}/video")})).await.unwrap();
        send(
            server
                .client
                .get(server.url("/api/v1/printers/1/camera/stream")),
            200,
        )
        .await
    }
    if let Some(volume) = std::env::var_os(VOLUME) {
        let isolated = Server::start().await;
        let mut app = isolated.app.clone();
        app.data_dir = volume.into();
        let server = Server::with_app(app).await;
        let mut producer = viewer(&server, std::env::var(PORT).unwrap().parse().unwrap()).await;
        assert!(first_frame(&mut producer).await == frame(false));
        println!("producer ready");
        std::io::stdin().read_line(&mut String::new()).unwrap();
        return;
    }
    let opens = Arc::new(AtomicUsize::new(0));
    let calls = opens.clone();
    let fake = Fake::start(Router::new().route(
        "/video",
        get(move || {
            let takeover = calls.fetch_add(1, Ordering::SeqCst) > 0;
            async move {
                Body::from_stream(async_stream::stream! {
                    yield Ok::<_,std::io::Error>(frame(takeover));
                    std::future::pending::<()>().await;
                })
            }
        }),
    ))
    .await;
    let port = url::Url::parse(&fake.url).unwrap().port().unwrap();
    let server = Server::start().await;
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "camera_lease_transfers_between_processes",
            "--nocapture",
        ])
        .env(VOLUME, &server.app.data_dir)
        .env(PORT, port.to_string())
        .env_remove("LAYERCOVE_TEST_PG_SCHEMAS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    timeout(Duration::from_secs(10), async {
        while !lines
            .next_line()
            .await
            .unwrap()
            .expect("producer exited")
            .ends_with("producer ready")
        {}
    })
    .await
    .unwrap();
    let mut follower = viewer(&server, port).await;
    assert!(first_frame(&mut follower).await == frame(false));
    assert_eq!(opens.load(Ordering::SeqCst), 1);
    drop(child.stdin.take());
    assert!(
        timeout(Duration::from_secs(5), child.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    assert!(first_frame(&mut follower).await == frame(true));
    assert_eq!(opens.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn discovery_keeps_existing_private_camera_configuration() {
    let server = Server::start().await;
    let fake=Fake::start(Router::new()
        .route("/server/webcams/list",get(||async{Json(json!({"result":{"webcams":[
            {"uid":"public","service":"mjpegstreamer","stream_url":"http://camera.invalid/video"}
        ]}}))}))
        .route("/server/webcams/test",post(||async{Json(json!({"result":{}}))}))).await;
    let db = &server.app.db;
    let original = "http://fixture:synthetic@camera.invalid/video";
    db.insert("printers",json!({"id":1,"name":"Test","provider":"moonraker","external_camera_url":original,"external_camera_enabled":true})).await.unwrap();
    db.insert(
        "moonraker_printer_configs",
        json!({"printer_id":1,"base_url":fake.url}),
    )
    .await
    .unwrap();
    let rows = value(
        server
            .client
            .post(server.url("/api/v1/printers/1/cameras/sync")),
    )
    .await;
    assert!(!rows.to_string().contains("synthetic"));
    assert!(db.get("printers", 1).await.unwrap()["external_camera_url"] == original);
}

#[tokio::test]
async fn restore_does_not_reuse_another_host_with_the_same_path() {
    let server = Server::start().await;
    let db = &server.app.db;
    db.insert(
        "printers",
        json!({"id":1,"name":"Test","provider":"moonraker"}),
    )
    .await
    .unwrap();
    // Use real generated IDs so the restore insert advances the same sequence.
    let camera = |source: &str, host: &str, missing: Option<&str>| {
        db.insert("printer_cameras",json!({
            "printer_id":1,"source":source,"source_uid":host,"name":host,
            "camera_type":"mjpeg","stream_url":format!("http://{host}/video"),"missing_since":missing
        }))
    };
    let other = camera("manual", "one.invalid", None).await.unwrap();
    let removed = camera("moonraker", "two.invalid", Some("2020-01-01T00:00:00Z"))
        .await
        .unwrap();
    let path = format!(
        "/api/v1/printers/1/cameras/{}/restore-as-manual",
        removed["id"]
    );
    let restore = || server.client.post(server.url(&path));
    let manual = value(restore()).await;
    assert_ne!(manual["id"], other["id"]);
    assert!(manual.get("stream_url").is_none());
    let saved = db
        .one("printer_cameras", json!({"id":manual["id"]}))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved["stream_url"], "http://two.invalid/video");
    assert_eq!(manual["id"], value(restore()).await["id"]);
}
