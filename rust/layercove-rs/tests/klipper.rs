//! Exercise the real protocol, persistence and device-command boundary on loopback.
use std::{
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{
        Multipart, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use layercove_rs::{App, klipper, network::test_scope, testing::Server};
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, crypto::aws_lc_rs, pki_types::PrivatePkcs8KeyDer},
};
use tokio_util::sync::CancellationToken;

const CORRELATION: &str = "932ea8c4-5c0d-4abe-8942-925372d231c8";
const REMOTE: &str = "layercove/932ea8c4-5c0d-4abe-8942-925372d231c8/My cube.gcode";

#[derive(Default)]
struct Log {
    commands: Vec<String>,
    uploads: Vec<(String, Vec<u8>)>,
    wrong_path: bool,
    ambiguous: bool,
    processing: Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>,
}

#[derive(Clone)]
struct Device {
    log: Arc<Mutex<Log>>,
    sockets: mpsc::UnboundedSender<WebSocket>,
}

struct Fake {
    server: Server,
    printer: Value,
    log: Arc<Mutex<Log>>,
    sockets: mpsc::UnboundedReceiver<WebSocket>,
    listener: JoinHandle<()>,
}

struct TestTls(tokio::net::TcpListener, TlsAcceptor);

impl axum::serve::Listener for TestTls {
    type Io = tokio_rustls::server::TlsStream<tokio::net::TcpStream>;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (socket, addr) = self.0.accept().await.unwrap();
            if let Ok(stream) = self.1.accept(socket).await {
                return (stream, addr);
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.0.local_addr()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

async fn upload(State(device): State<Device>, mut form: Multipart) -> Response {
    let (mut root, mut path, mut file) = (String::new(), "queue".to_owned(), None);
    while let Some(field) = form.next_field().await.unwrap() {
        match field.name().unwrap() {
            "root" => root = field.text().await.unwrap(),
            "path" => path = field.text().await.unwrap(),
            "file" => {
                let name = field.file_name().unwrap().to_owned();
                file = Some((name, field.bytes().await.unwrap().to_vec()));
            }
            _ => return StatusCode::BAD_REQUEST.into_response(),
        }
    }
    let Some((name, bytes)) = file else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if root != "gcodes" || name.contains('/') {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut remote = format!("{path}/{name}");
    let processing = {
        let mut log = device.log.lock().unwrap();
        log.uploads.push((remote.clone(), bytes));
        if log.wrong_path {
            remote = "unrelated.gcode".into();
        }
        log.processing.take()
    };
    if let Some((started, release)) = processing {
        let _ = started.send(());
        let _ = release.await;
    }
    (
        StatusCode::CREATED,
        Json(json!({"item":{"root":root,"path":remote}})),
    )
        .into_response()
}

async fn command(
    State(device): State<Device>,
    uri: Uri,
    Query(query): Query<Value>,
) -> Json<Value> {
    let mut log = device.log.lock().unwrap();
    log.commands.push(format!(
        "{} {}",
        uri.path(),
        query["filename"].as_str().unwrap_or("-")
    ));
    if uri.path() == "/printer/print/start" && log.ambiguous {
        return Json(json!({"error":"bad reply"}));
    }
    Json(json!({"result":"ok"}))
}

impl Fake {
    async fn start() -> Self {
        Self::listen(false).await
    }
    async fn listen(tls: bool) -> Self {
        let server = Server::start().await;
        let (sender, sockets) = mpsc::unbounded_channel();
        let log = Arc::new(Mutex::new(Log::default()));
        let router = Router::new()
            .route("/server/info",get(async || Json(json!({"result":{"klippy_connected":true}}))))
            .route("/server/config",get(async || Json(json!({"result":{"config":{"file_manager":{"default_metadata_parser_timeout":20}}}}))))
            .route("/server/files/upload", post(upload))
            .route("/server/files/directory",get(async |Query(q):Query<Value>| {
                assert_eq!(q["path"],"gcodes/nested");
                Json(json!({"result":{
                    "root_info":{"name":"gcodes"},"disk_usage":{"used":100,"free":900},
                    "dirs":[],"files":[{"filename":"cube #1.gcode","permissions":"rw","size":80000,"modified":1700000000.5}]
                }}))
            }))
            .route("/server/files/gcodes/{*path}",get(async |axum::extract::Path(path):axum::extract::Path<String>| {
                assert_eq!(path, "nested/cube #1.gcode");
                vec![b'X';80000]
            }).delete(async |axum::extract::Path(path):axum::extract::Path<String>| {
                Json(json!({"result":{"action":"delete_file","item":{"root":"gcodes","path":path}}}))
            }))
            .route("/printer/print/{action}",post(command))
            .route("/printer/emergency_stop",post(command))
            .route("/websocket",get(async |State(device):State<Device>, ws: WebSocketUpgrade| {
                ws.on_upgrade(move |socket| async move {let _ = device.sockets.send(socket);})
            }))
            .layer(axum::middleware::from_fn(async |headers:HeaderMap, req:axum::extract::Request, next:axum::middleware::Next| {
                if headers.get("x-api-key").is_some_and(|v| v=="fake-key") || headers.get("authorization").is_some_and(|v| v=="Bearer fake-token") {
                    next.run(req).await
                } else {
                    (StatusCode::UNAUTHORIZED,"private response").into_response()
                }
            }))
            .with_state(Device{log:log.clone(),sockets:sender});
        let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let scheme = if tls { "https" } else { "http" };
        let url = format!("{scheme}://{}", tcp.local_addr().unwrap());
        let listener = if tls {
            let key = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
            #[cfg(target_os = "linux")]
            if let Some(path) = std::env::var_os("LAYERCOVE_TEST_TRUST_MOONRAKER") {
                use base64::{Engine as _, engine::general_purpose::STANDARD};
                let mut file = std::fs::File::create_new(path).unwrap();
                writeln!(
                    file,
                    "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----",
                    STANDARD.encode(key.cert.der())
                )
                .unwrap();
            }
            let tls = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![key.cert.der().clone()],
                    PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
                )
                .unwrap();
            let listener = TestTls(tcp, TlsAcceptor::from(Arc::new(tls)));
            tokio::spawn(async move { axum::serve(listener, router).await.unwrap() })
        } else {
            tokio::spawn(async move { axum::serve(tcp, router).await.unwrap() })
        };
        let app = &server.app;
        let printer = app
            .db
            .insert(
                "printers",
                json!({"provider":"moonraker","name":"Voron","is_active":true}),
            )
            .await
            .unwrap();
        app.db.insert("moonraker_printer_configs",json!({"printer_id":printer["id"],"base_url":url,"api_key_ciphertext":app.encrypt("fake-key").unwrap(),"tls_verify":true})).await.unwrap();
        Self {
            server,
            printer,
            listener,
            log,
            sockets,
        }
    }

    fn id(&self) -> i64 {
        self.printer["id"].as_i64().unwrap()
    }

    async fn command(&self, op: &str, payload: Value) -> layercove_rs::ApiResult<Value> {
        test_scope(klipper::execute(
            &self.server.app,
            &self.printer,
            op,
            &payload,
        ))
        .await
    }

    async fn seed(&self, state: &str) {
        self.server
            .app
            .db
            .upsert(
                "printer_snapshots",
                json!({"printer_id":self.id()}),
                json!({"status":{"provider":"moonraker","state":state,"connected":true}}),
            )
            .await
            .unwrap();
    }

    async fn status(&self, state: &str) -> Value {
        timeout(Duration::from_secs(5), async {
            loop {
                let status = self.server.app.status(self.id()).await.unwrap();
                if status["state"] == state {
                    return status;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("No {state} snapshot"))
    }

    async fn lifecycle_events(&self) -> Vec<Value> {
        self.server
            .app
            .db
            .list("app_events")
            .await
            .unwrap()
            .into_iter()
            .map(|mut row| row["event"].take())
            .filter(|event| {
                matches!(
                    event["type"].as_str(),
                    Some("print_start" | "print_complete")
                )
            })
            .collect()
    }

    async fn subscribe(&mut self, stats: Value) -> WebSocket {
        timeout(Duration::from_secs(6), async {
            let mut socket = self.sockets.recv().await.unwrap();
            for method in ["printer.objects.query", "printer.objects.subscribe"] {
                let msg = socket.recv().await.unwrap().unwrap();
                let req: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
                assert_eq!(req["method"], method);
                let mut status = json!({"print_stats":stats,"heater_bed":{"temperature":60}});
                if method == "printer.objects.query" {
                    assert_eq!(req["params"]["objects"]["configfile"], json!(["settings"]));
                    status["configfile"] =
                        json!({"settings":{"extruder":{"nozzle_diameter":0.4,"max_temp":280}}});
                }
                send(
                    &mut socket,
                    json!({"id":req["id"],"result":{"status":status}}),
                )
                .await;
            }
            socket
        })
        .await
        .unwrap()
    }
}

async fn send(socket: &mut WebSocket, msg: Value) {
    socket
        .send(Message::Text(msg.to_string().into()))
        .await
        .unwrap();
}

fn worker(mut app: App) -> (CancellationToken, JoinHandle<layercove_rs::ApiResult<()>>) {
    app.shutdown = CancellationToken::new();
    (
        app.shutdown.clone(),
        tokio::spawn(test_scope(klipper::worker(app))),
    )
}

async fn stop((token, task): (CancellationToken, JoinHandle<layercove_rs::ApiResult<()>>)) {
    token.cancel();
    timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn subscriptions_recover_job_identity_across_disconnect_and_restart() {
    let mut fake = Fake::start().await;
    let first = worker(fake.server.app.clone());
    let mut socket = fake.subscribe(json!({"state":"standby"})).await;
    assert_eq!(fake.status("idle").await["nozzles"][0]["diameter"], 0.4);
    send(&mut socket,json!({"method":"notify_status_update","params":[{
        "print_stats":{"state":"printing","job_id":"42","filename":"abc.gcode","print_duration":12.8,"info":{"current_layer":3,"total_layer":20}},
        "virtual_sdcard":{"progress":0.25},"extruder":{"temperature":215}
    },0.0]})).await;
    let running = fake.status("printing").await;
    assert_eq!(running["current_print"], "abc.gcode");
    assert_eq!(running["progress"], 25.0);
    assert_eq!(running["layer_num"], 3);
    assert_eq!(running["total_layers"], 20);
    assert_eq!(running["elapsed_time"], 12);
    assert_eq!(running["temperatures"], json!({"bed":60.0,"nozzle":215.0}));
    assert_eq!(running["provider_job_id"], "42");
    assert_eq!(running["provider_correlation_id"], "moonraker:42");
    assert!(!running.to_string().contains("fake-key"));
    socket.send(Message::Text("{broken".into())).await.unwrap();
    let mut socket = fake
        .subscribe(json!({"state":"paused","filename":"abc.gcode"}))
        .await;
    assert_eq!(
        fake.status("paused").await["provider_correlation_id"],
        "moonraker:42"
    );
    stop(first).await;
    assert!(matches!(
        timeout(Duration::from_secs(2), socket.recv())
            .await
            .unwrap(),
        None | Some(Err(_)) | Some(Ok(Message::Close(_)))
    ));
    let second = worker(fake.server.app.clone());
    let mut socket = fake
        .subscribe(json!({"state":"printing","filename":"abc.gcode"}))
        .await;
    assert_eq!(fake.status("printing").await["provider_job_id"], "42");
    let finish = json!({"method":"notify_history_changed","params":[{"action":"finished","job":{"filename":"abc.gcode","job_id":"42","status":"completed","print_duration":100}}]});
    send(&mut socket, finish.clone()).await;
    send(&mut socket, finish).await;
    let completed = fake.status("completed").await;
    assert_eq!(completed["provider_correlation_id"], "moonraker:42");
    assert_eq!(completed["elapsed_time"], 100);
    send(
        &mut socket,
        json!({"method":"notify_status_update","params":[{"print_stats":{"state":"standby"}}]}),
    )
    .await;
    let idle = fake.status("idle").await;
    assert!(idle["current_print"].is_null());
    assert!(idle["provider_job_id"].is_null());
    assert!(idle["provider_correlation_id"].is_null());
    stop(second).await;
    assert!(fake.log.lock().unwrap().commands.is_empty());
    let events = fake.lifecycle_events().await;
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0]["type"], "print_start");
    assert_eq!(events[1]["type"], "print_complete");
    assert_eq!(events[1]["data"]["status"], "completed");
    assert_eq!(events[0]["data"]["correlation_id"], "moonraker:42");
    assert_eq!(events[1]["data"]["correlation_id"], "moonraker:42");
}

#[tokio::test]
async fn bootstrap_matches_only_the_exact_queued_path_and_never_resends_start() {
    let mut fake = Fake::start().await;
    fake.server.app.db.insert("print_queue",json!({"printer_id":fake.id(),"status":"printing","provider_job_id":REMOTE,"provider_correlation_id":CORRELATION})).await.unwrap();
    let group = worker(fake.server.app.clone());
    let mut socket = fake
        .subscribe(json!({"state":"printing","filename":format!("/{REMOTE}"),"job_id":"123"}))
        .await;
    let snapshot = fake.status("printing").await;
    assert_eq!(snapshot["provider_correlation_id"], CORRELATION);
    assert_eq!(snapshot["provider_job_id"], "123");
    // A delayed stop for a different job may arrive while this one is running.
    let stale = json!({"provider_correlation_id":CORRELATION,"provider_job_id":"122"});
    assert_eq!(
        fake.command("print/stop", stale).await.unwrap_err().status,
        StatusCode::CONFLICT
    );
    send(
        &mut socket,
        json!({"method":"notify_status_update","params":[{"print_stats":{"state":"standby"}}]}),
    )
    .await;
    fake.status("idle").await;
    assert!(fake.lifecycle_events().await.is_empty());
    send(&mut socket,json!({"method":"notify_status_update","params":[{"print_stats":{"state":"printing","filename":"another/My cube.gcode","job_id":"124"}}]})).await;
    assert_eq!(
        fake.status("printing").await["provider_correlation_id"],
        "moonraker:124"
    );
    send(&mut socket,json!({"method":"notify_status_update","params":[{"print_stats":{"state":"paused","filename":format!("layercove/{CORRELATION}/unrelated.gcode"),"job_id":"125"}}]})).await;
    assert_eq!(
        fake.status("paused").await["provider_correlation_id"],
        "moonraker:125"
    );
    stop(group).await;
    assert!(fake.log.lock().unwrap().commands.is_empty());
}

#[tokio::test]
async fn legacy_moonraker_settings_cannot_disable_certificate_validation() {
    let fake = Fake::listen(true).await;
    let app = &fake.server.app;
    let mut settings = app
        .db
        .one("moonraker_printer_configs", json!({"printer_id":fake.id()}))
        .await
        .unwrap()
        .unwrap();
    for verify in [true, false] {
        settings["tls_verify"] = json!(verify);
        assert!(
            test_scope(klipper::test_connection(app, &settings))
                .await
                .is_err(),
            "an untrusted certificate was accepted with tls_verify={verify}"
        );
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn websocket_and_http_honor_tls_verification_and_reject_downgrades() {
    // Keep the fixture CA out of the parent process and other concurrent tests.
    if std::env::var_os("LAYERCOVE_TEST_TRUST_MOONRAKER").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let pem = dir.path().join("moonraker.pem");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "websocket_and_http_honor_tls_verification_and_reject_downgrades",
            ])
            .env("SSL_CERT_FILE", &pem)
            .env("LAYERCOVE_TEST_TRUST_MOONRAKER", &pem)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mut fake = Fake::listen(true).await;
    let key = json!({"printer_id":fake.id()});
    let app = &fake.server.app;
    let mut settings = app
        .db
        .one("moonraker_printer_configs", key.clone())
        .await
        .unwrap()
        .unwrap();
    let url = settings["base_url"].as_str().unwrap().to_owned();
    settings["websocket_url_override"] = json!(url.replace("https://", "ws://"));
    assert!(
        test_scope(klipper::test_connection(app, &settings))
            .await
            .is_err()
    );
    settings["websocket_url_override"] = json!(url.replace("https://", "wss://"));
    test_scope(klipper::test_connection(app, &settings))
        .await
        .unwrap();
    app.db
        .upsert(
            "moonraker_printer_configs",
            key,
            json!({"tls_verify":false,"websocket_url_override":settings["websocket_url_override"]}),
        )
        .await
        .unwrap();
    let group = worker(app.clone());
    let _socket = fake.subscribe(json!({"state":"standby"})).await;
    assert_eq!(fake.status("idle").await["connected"], true);
    stop(group).await;
}

#[tokio::test]
async fn commands_check_state_and_explicit_emergency_confirmation() {
    let fake = Fake::start().await;
    for op in [
        "print/pause",
        "print/resume",
        "print/stop",
        "emergency-stop",
        "home-axes",
    ] {
        assert!(fake.command(op, json!({})).await.is_err());
    }
    assert!(
        fake.command("emergency-stop", json!({"confirmed":"true"}))
            .await
            .is_err()
    );
    fake.command("emergency-stop", json!({"confirmed":true}))
        .await
        .unwrap();
    fake.seed("printing").await;
    assert!(fake.command("print/resume", json!({})).await.is_err());
    fake.command("print/pause", json!({})).await.unwrap();
    fake.seed("paused").await;
    fake.command("print/resume", json!({})).await.unwrap();
    fake.command("print/stop", json!({})).await.unwrap();
    assert_eq!(
        fake.log.lock().unwrap().commands,
        [
            "/printer/emergency_stop -",
            "/printer/print/pause -",
            "/printer/print/resume -",
            "/printer/print/cancel -"
        ]
    );
}

#[tokio::test]
async fn dispatch_extracts_verified_plate_and_requires_correlated_acknowledgement() {
    let fake = Fake::start().await;
    let mut writer = zip::ZipWriter::new(
        std::fs::File::create(fake.server.app.data_dir.join("cube.3mf")).unwrap(),
    );
    for (name, content) in [
        (
            "Metadata/project_settings.config",
            r#"{"gcode_flavor":"klipper"}"#,
        ),
        ("Metadata/plate_1.gcode", "; gcode_flavor = marlin\n"),
        ("Metadata/plate_2.gcode", "G28\n"),
    ] {
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer.finish().unwrap();
    let mut payload = json!({"file_path":"cube.3mf","filename":"My cube.gcode.3mf","start":true,"options":{"provider_correlation_id":CORRELATION}});
    fake.seed("completed").await;
    assert!(fake.command("dispatch", payload.clone()).await.is_err());
    payload["options"]["plate_id"] = json!(1);
    assert!(fake.command("dispatch", payload.clone()).await.is_err());
    assert!(fake.log.lock().unwrap().uploads.is_empty());
    payload["options"]["plate_id"] = json!(2);
    fake.log.lock().unwrap().wrong_path = true;
    assert!(fake.command("dispatch", payload.clone()).await.is_err());
    assert!(fake.log.lock().unwrap().commands.is_empty());
    fake.log.lock().unwrap().wrong_path = false;
    let result = fake.command("dispatch", payload.clone()).await.unwrap();
    assert_eq!(result["path"], REMOTE);
    assert_eq!(result["provider_job_id"], REMOTE);
    assert_eq!(result["provider_correlation_id"], CORRELATION);
    assert_eq!(result["started"], true);
    fake.log.lock().unwrap().ambiguous = true;
    let uncertain = fake.command("dispatch", payload).await.unwrap();
    assert_eq!(uncertain["uncertain"], true);
    assert_eq!(uncertain["started"], false);
    assert_eq!(uncertain["path"], REMOTE);
    let log = fake.log.lock().unwrap();
    assert_eq!(log.uploads.len(), 3);
    assert_eq!(log.uploads[1], (REMOTE.to_owned(), b"G28\n".to_vec()));
    assert_eq!(
        log.commands,
        vec![format!("/printer/print/start {REMOTE}"); 2]
    );
}

#[tokio::test]
async fn uploads_reject_disguised_containers_unsafe_names_and_blocked_starts() {
    let fake = Fake::start().await;
    let path = fake.server.app.data_dir.join("raw.gcode");
    let mut payload = json!({"file_path":"raw.gcode","filename":"test.gcode","start":false});
    fake.seed("idle").await;
    for bytes in [b"PK\x03\x04contents".as_slice(), b"", b"binary\0", b"GCDE"] {
        std::fs::write(&path, bytes).unwrap();
        assert!(
            fake.command("moonraker/upload-gcode", payload.clone())
                .await
                .is_err()
        );
    }
    std::fs::write(path, b"G28\n").unwrap();
    payload["filename"] = json!("../test.gcode");
    assert!(
        fake.command("moonraker/upload-gcode", payload.clone())
            .await
            .is_err()
    );
    payload["filename"] = json!("test.gcode");
    fake.command("moonraker/upload-gcode", payload.clone())
        .await
        .unwrap();
    fake.server
        .app
        .db
        .update("printers", fake.id(), json!({"awaiting_plate_clear":true}))
        .await
        .unwrap();
    payload["start"] = json!(true);
    fake.server
        .app
        .db
        .set_setting("require_plate_clear", "true")
        .await
        .unwrap();
    assert!(
        fake.command("moonraker/upload-gcode", payload)
            .await
            .is_err()
    );
    let log = fake.log.lock().unwrap();
    assert_eq!(
        log.uploads,
        [("queue/test.gcode".into(), b"G28\n".to_vec())]
    );
    assert!(log.commands.is_empty());
}

#[tokio::test]
async fn dispatch_honors_disabled_plate_clear_but_still_checks_readiness() {
    let fake = Fake::start().await;
    let app = &fake.server.app;
    let payload = json!({"file_path":"raw.gcode","filename":"test.gcode","start":true});
    std::fs::write(app.data_dir.join("raw.gcode"), b"G28\n").unwrap();
    app.db
        .update("printers", fake.id(), json!({"awaiting_plate_clear":true}))
        .await
        .unwrap();
    fake.seed("completed").await;
    assert_eq!(
        fake.command("dispatch", payload.clone()).await.unwrap()["started"],
        true
    );
    app.db
        .set_setting("require_plate_clear", "false")
        .await
        .unwrap();
    assert_eq!(
        fake.command("dispatch", payload.clone()).await.unwrap()["started"],
        true
    );
    fake.seed("paused").await;
    assert!(fake.command("dispatch", payload).await.is_err());
    assert_eq!(fake.log.lock().unwrap().commands.len(), 2);
}

#[tokio::test]
async fn cancellation_during_metadata_processing_prevents_the_start() {
    let fake = Fake::start().await;
    let app = &fake.server.app;
    let item=app.db.insert("print_queue",json!({"printer_id":fake.id(),"status":"printing","provider_correlation_id":CORRELATION})).await.unwrap();
    let payload =
        json!({"file_path":"job.gcode","filename":"My cube.gcode","start":true,"options":item});
    std::fs::write(app.data_dir.join("job.gcode"), b"G28\n").unwrap();
    fake.seed("idle").await;
    let (started, waiting) = oneshot::channel();
    let (release, gate) = oneshot::channel();
    fake.log.lock().unwrap().processing = Some((started, gate));
    let cancel = async {
        timeout(Duration::from_secs(3), waiting)
            .await
            .unwrap()
            .unwrap();
        app.db
            .update(
                "print_queue",
                item["id"].as_i64().unwrap(),
                json!({"cancel_requested_at":layercove_rs::now()}),
            )
            .await
            .unwrap();
        release.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(fake.command("dispatch", payload), cancel);
    assert_eq!(result.unwrap_err().status, StatusCode::CONFLICT);
    let events = app.db.list("app_events").await.unwrap();
    let progress = events
        .iter()
        .find(|row| row["event"]["type"] == "queue_item_upload_progress")
        .expect("completed transfer must be visible even when the start is cancelled");
    assert_eq!(progress["event"]["queue_item_id"], item["id"]);
    assert_eq!(progress["event"]["bytes_transferred"], 4);
    assert_eq!(progress["event"]["pct"], 100);
    let log = fake.log.lock().unwrap();
    assert_eq!(log.uploads, [(REMOTE.to_owned(), b"G28\n".to_vec())]);
    assert!(log.commands.is_empty());
}

#[tokio::test]
async fn history_announcement_does_not_inherit_the_last_terminal_state() {
    let mut fake = Fake::start().await;
    let group = worker(fake.server.app.clone());
    let mut socket = fake
        .subscribe(json!({"state":"complete","filename":"old.gcode","job_id":"1"}))
        .await;
    fake.status("completed").await;
    send(&mut socket,json!({"method":"notify_history_changed","params":[{"action":"added","job":{"filename":"new.gcode","job_id":"2"}}]})).await;
    send(&mut socket,json!({"method":"notify_status_update","params":[{"print_stats":{"state":"printing","filename":"new.gcode"}}]})).await;
    let active = fake.status("printing").await;
    assert_eq!(active["provider_job_id"], "2");
    let events = fake.server.app.db.list("app_events").await.unwrap();
    assert!(
        !events
            .iter()
            .any(|row| row["event"]["data"]["filename"] == "new.gcode"
                && row["event"]["data"]["state"] == "completed")
    );
    stop(group).await;
}

#[tokio::test]
async fn deactivated_printer_never_republishes_late_status_as_connected() {
    let mut fake = Fake::start().await;
    let group = worker(fake.server.app.clone());
    let mut socket = fake.subscribe(json!({"state":"standby"})).await;
    fake.status("idle").await;
    fake.command("disconnect", json!({})).await.unwrap();
    let _=socket.send(Message::Text(json!({"method":"notify_status_update","params":[{"print_stats":{"state":"printing","filename":"late.gcode"}}]}).to_string().into())).await;
    assert!(matches!(
        timeout(Duration::from_secs(5), socket.recv())
            .await
            .unwrap(),
        None | Some(Err(_)) | Some(Ok(Message::Close(_)))
    ));
    stop(group).await;
    assert!(fake.lifecycle_events().await.is_empty());
    assert_eq!(
        fake.server.app.status(fake.id()).await.unwrap()["connected"],
        false
    );
}

#[tokio::test]
async fn late_filename_binds_the_queue_without_an_external_start_event() {
    let mut fake = Fake::start().await;
    fake.server.app.db.insert("print_queue",json!({"printer_id":fake.id(),"status":"printing","provider_job_id":REMOTE,"provider_correlation_id":CORRELATION})).await.unwrap();
    let group = worker(fake.server.app.clone());
    let mut socket = fake.subscribe(json!({"state":"standby"})).await;
    fake.status("idle").await;
    send(
        &mut socket,
        json!({"method":"notify_status_update","params":[{"print_stats":{"state":"printing"}}]}),
    )
    .await;
    fake.status("printing").await;
    send(&mut socket,json!({"method":"notify_status_update","params":[{"print_stats":{"state":"paused","filename":REMOTE,"job_id":"201"}}]})).await;
    assert_eq!(
        fake.status("paused").await["provider_correlation_id"],
        CORRELATION
    );
    send(&mut socket,json!({"method":"notify_history_changed","params":[{"action":"finished","job":{"filename":REMOTE,"status":"completed","job_id":"201"}}]})).await;
    assert_eq!(fake.status("completed").await["provider_job_id"], "201");
    stop(group).await;
    assert!(fake.lifecycle_events().await.is_empty());
}

#[tokio::test]
async fn connection_tests_do_not_accept_command_urls_or_disclose_upstream_errors() {
    let fake = Fake::start().await;
    let app = &fake.server.app;
    let mut config = app
        .db
        .one("moonraker_printer_configs", json!({"printer_id":fake.id()}))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        fake.command("test-connection", json!({"base_url":"http://127.0.0.1:1"}))
            .await
            .unwrap()["success"],
        true
    );
    config["api_key_ciphertext"] = Value::Null;
    for (key, ok) in [("Bearer fake-token", true), ("wrong-secret", false)] {
        config["authorization_ciphertext"] = json!(app.encrypt(key).unwrap());
        let result = test_scope(klipper::execute(
            app,
            &json!({"provider":"moonraker","moonraker_config":config}),
            "test-connection",
            &json!({}),
        ))
        .await
        .unwrap();
        assert_eq!(result["success"], ok);
        if !ok {
            assert_eq!(result["code"], "authentication_failed");
        }
        assert!(!result.to_string().contains(key));
        assert!(!result.to_string().contains("private response"));
    }
    config["websocket_url_override"] = json!("ws://127.0.0.1:1/websocket");
    assert!(
        test_scope(klipper::test_connection(app, &config))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn file_commands_stay_in_gcodes_and_stream_binary_beyond_the_json_limit() {
    let fake = Fake::start().await;
    for path in [
        "/../private",
        "/nested//file",
        "/nested\\file",
        "/nested/../file",
        "relative",
    ] {
        assert!(
            fake.command("files/delete", json!({"path":path}))
                .await
                .is_err()
        );
    }
    let listing = fake
        .command("files", json!({"path":"/nested"}))
        .await
        .unwrap();
    let path = "/nested/cube #1.gcode";
    assert_eq!(listing["files"][0]["path"], path);
    let result = fake
        .command("files/download", json!({"path":path}))
        .await
        .unwrap();
    let local = fake
        .server
        .app
        .file(result["file_path"].as_str().unwrap())
        .unwrap();
    assert_eq!(std::fs::read(local).unwrap(), vec![b'X'; 80000]);
    assert_eq!(
        fake.command("files/delete", json!({"path":path}))
            .await
            .unwrap(),
        json!({"status":"deleted","path":path})
    );
}
