use layercove_rs::spools::print_started;
use layercove_rs::testing::Server as Listener;

struct Server {
    listener: Listener,
    daemon_key: Arc<tokio::sync::OnceCell<String>>,
}

impl std::ops::Deref for Server {
    type Target = Listener;
    fn deref(&self) -> &Listener {
        &self.listener
    }
}

impl Server {
    async fn start() -> Self {
        Self {
            listener: Listener::start().await,
            daemon_key: Arc::default(),
        }
    }

    async fn second_listener(&self) -> Self {
        Self {
            listener: Listener::with_app(self.app.clone()).await,
            daemon_key: self.daemon_key.clone(),
        }
    }
}

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

async fn print_finished(
    app: &layercove_rs::App,
    pid: i64,
    aid: i64,
    status: &Value,
    success: bool,
) -> layercove_rs::ApiResult<()> {
    layercove_rs::network::test_scope(layercove_rs::spools::print_finished(
        app, pid, aid, status, success,
    ))
    .await
}

async fn send(s: &Server, method: Method, path: &str, data: Value, expected: StatusCode) -> Value {
    let daemon = method == Method::POST
        && (path.ends_with("/register")
            || path.ends_with("/heartbeat")
            || path.ends_with("/command-result")
            || path.ends_with("/update-status")
            || path.ends_with("/result")
            || path.ends_with("/tag-scanned")
            || path.ends_with("/write-result"));
    let mut request = s.client.request(method, s.url(&format!("/api/v1/{path}")));
    if daemon {
        let key = s
            .daemon_key
            .get_or_init(|| async {
                layercove_rs::auth::bootstrap_kiosk(&s.app, "test-station", false)
                    .await
                    .unwrap()
            })
            .await;
        request = request.header("x-api-key", key);
    }
    let res = request.json(&data).send().await.unwrap();
    let status = res.status();
    let text = res.text().await.unwrap();
    assert_eq!(status, expected, "{path} {text}");
    serde_json::from_str(&text).unwrap()
}

async fn post(s: &Server, path: &str, data: Value) -> Value {
    send(
        s,
        Method::POST,
        &format!("spoolbuddy/{path}"),
        data,
        StatusCode::OK,
    )
    .await
}

async fn register(s: &Server) -> Value {
    post(s,"devices/register",json!({"device_id":"kiosk","hostname":"desk","ip_address":"192.168.3.22","firmware_version":"0.0.1"})).await
}

#[tokio::test]
async fn kiosk_delivery_and_calibration_across_listeners() {
    let a = Server::start().await;
    let b = a.second_listener().await;
    let device = register(&a).await;
    assert_eq!(device["online"], true);
    assert_eq!(device["display_brightness"], 100);
    post(
        &a,
        "devices/kiosk/calibration/set-tare",
        json!({"tare_offset":400}),
    )
    .await;
    send(
        &b,
        Method::POST,
        "spoolbuddy/devices/kiosk/calibration/set-factor",
        json!({"known_weight_grams":500,"raw_adc":400}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    let calibrated = post(
        &b,
        "devices/kiosk/calibration/set-factor",
        json!({"known_weight_grams":500,"raw_adc":1400}),
    )
    .await;
    assert_eq!(calibrated["calibration_factor"], 0.5);
    assert_eq!(register(&a).await["tare_offset"], 400);
    send(
        &a,
        Method::PUT,
        "spoolbuddy/devices/kiosk/display",
        json!({"brightness":51,"blank_timeout":90}),
        StatusCode::OK,
    )
    .await;
    post(&a, "devices/kiosk/calibration/tare", json!({})).await;
    let (one, two) = tokio::join!(
        post(&a, "devices/kiosk/heartbeat", json!({})),
        post(&b, "devices/kiosk/heartbeat", json!({}))
    );
    assert_eq!(
        [&one, &two]
            .iter()
            .filter(|h| h["pending_command"] == "tare")
            .count(),
        1
    );
    assert_eq!(one["display_brightness"], 51);
    assert_eq!(two["calibration_factor"], 0.5);
    post(&a, "diagnostics/kiosk/run?diagnostic=scale", json!({})).await;
    assert_eq!(
        post(&b, "devices/kiosk/heartbeat", json!({})).await["pending_command"],
        "run_scale_diag"
    );
    let result = json!({"diagnostic":"scale","success":true,"output":"fixture-ok","exit_code":0});
    post(&a, "diagnostics/kiosk/result", result.clone()).await;
    assert_eq!(
        send(
            &b,
            Method::GET,
            "spoolbuddy/diagnostics/kiosk/result?diagnostic=scale",
            Value::Null,
            StatusCode::OK
        )
        .await,
        result
    );
    post(
        &b,
        "devices/kiosk/system/config",
        json!({"backend_url":"https://kiosk.local","api_key":"fixture-private"}),
    )
    .await;
    let row = a
        .app
        .db
        .get("spoolbuddy_devices", device["id"].as_i64().unwrap())
        .await
        .unwrap();
    assert!(!row.to_string().contains("fixture-private"));
    let list = send(
        &a,
        Method::GET,
        "spoolbuddy/devices",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(list[0]["device_id"], "kiosk");
    assert!(list[0].get("pending_system_payload").is_none());
    for listener in [&a, &b] {
        let hb = post(
            listener,
            "devices/kiosk/heartbeat",
            json!({"system_stats":{"cpu_temp":45.3}}),
        )
        .await;
        assert_eq!(hb["pending_system_payload"]["api_key"], "fixture-private");
    }
    post(
        &a,
        "devices/kiosk/system/command-result",
        json!({"command":"apply_system_config","success":true}),
    )
    .await;
    assert!(
        post(&b, "devices/kiosk/heartbeat", json!({})).await["pending_system_payload"].is_null()
    );
    send(
        &a,
        Method::POST,
        "spoolbuddy/devices/kiosk/heartbeat",
        json!({"system_stats":{"large":"x".repeat(4096)}}),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    assert_eq!(
        send(
            &b,
            Method::GET,
            "spoolbuddy/devices",
            Value::Null,
            StatusCode::OK
        )
        .await[0]["system_stats"]["cpu_temp"],
        45.3
    );
}

#[tokio::test]
async fn local_ndef_write_scan_and_scale() {
    let s = Server::start().await;
    register(&s).await;
    let spool=s.app.db.insert("spool",json!({"material":"PLA","subtype":"Basic","brand":"123456789012345é","rgba":"123456FF","label_weight":1000,"core_weight":210,"nozzle_temp_min":205})).await.unwrap();
    let id = spool["id"].as_i64().unwrap();
    post(
        &s,
        "nfc/write-tag",
        json!({"device_id":"kiosk","spool_id":id,"data_origin":"local"}),
    )
    .await;
    let h = post(&s, "devices/kiosk/heartbeat", json!({})).await;
    assert_eq!(h["pending_command"], "write_tag");
    let data = hex::decode(
        h["pending_write_payload"]["ndef_data_hex"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(&data[0..9], &[0xe1, 0x10, 0x12, 0, 3, 126, 0xd2, 21, 102]);
    assert_eq!(&data[9..30], b"application/opentag3d");
    assert_eq!(&data[30..42], b"\x03\xe8PLA  Basic");
    assert_eq!(&data[57..73], b"123456789012345 ");
    assert_eq!(&data[105..109], &[0x12, 0x34, 0x56, 0xff]);
    assert_eq!(&data[122..127], &[6, 214, 3, 232, 41]);
    post(
        &s,
        "nfc/write-result",
        json!({"device_id":"kiosk","spool_id":id,"tag_uid":"a1b2c3d4","success":true}),
    )
    .await;
    let found = post(
        &s,
        "nfc/tag-scanned",
        json!({"device_id":"kiosk","tag_uid":"A1:B2:C3:D4"}),
    )
    .await;
    assert_eq!(found["spool_id"], id);
    let used = post(
        &s,
        "scale/update-spool-weight",
        json!({"spool_id":id,"weight_grams":610}),
    )
    .await;
    assert_eq!(used["weight_used"], 600.0);
    let updated = s.app.db.get("spool", id).await.unwrap();
    assert_eq!(updated["tag_uid"], "A1B2C3D4");
    assert_eq!(updated["last_scale_weight"], 610);
    assert_eq!(updated["weight_used"], 600.0);
    assert_eq!(
        post(
            &s,
            "scale/update-spool-weight",
            json!({"spool_id":id,"weight_grams":0})
        )
        .await["weight_used"],
        1000.0
    );
    send(
        &s,
        Method::POST,
        "spoolbuddy/scale/update-spool-weight",
        json!({"spool_id":id,"weight_grams":-1}),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
}

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{get, put},
};
use std::{collections::BTreeMap, sync::Arc};
use tokio::sync::Mutex;
type Store = Arc<Mutex<BTreeMap<i64, Value>>>;
async fn rows(State(data): State<Store>) -> Json<Value> {
    Json(json!(data.lock().await.values().collect::<Vec<_>>()))
}
async fn one(State(data): State<Store>, Path(id): Path<i64>) -> Result<Json<Value>, StatusCode> {
    data.lock()
        .await
        .get(&id)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}
async fn update(
    State(data): State<Store>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    let mut store = data.lock().await;
    let s = store.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    s.as_object_mut()
        .unwrap()
        .extend(body.as_object().unwrap().clone());
    Ok(Json(s.clone()))
}
async fn consume(
    State(data): State<Store>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    let mut store = data.lock().await;
    let s = store.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    s["used_weight"] =
        json!(s["used_weight"].as_f64().unwrap() + body["use_weight"].as_f64().unwrap());
    if s["interrupt"] == true {
        drop(store);
        std::future::pending::<()>().await;
        unreachable!();
    }
    Ok(Json(s.clone()))
}
async fn create(State(data): State<Store>, Json(body): Json<Value>) -> Json<Value> {
    let mut store = data.lock().await;
    let id = store.keys().next_back().unwrap() + 1;
    let mut row = json!({"id":id,"filament":{"id":body["filament_id"],"name":"PLA Silk","weight":1000,"material":"PLA","color_hex":"#ABCDEF"},"used_weight":0});
    if body["filament_id"] == 3 {
        row["filament"]["weight"] = json!(500);
    }
    row.as_object_mut()
        .unwrap()
        .extend(body.as_object().unwrap().clone());
    store.insert(id, row.clone());
    Json(row)
}
async fn fixture(s: &Server) -> (Store, tokio::task::JoinHandle<()>) {
    let data = Arc::new(Mutex::new(BTreeMap::from([(
        8,
        json!({"id":8,"remaining_weight":650,"used_weight":100,"spool_weight":180,"filament":{"id":2,"material":"PLA","name":"PLA Silk","weight":1000,"color_hex":"#abcdef","spool_weight":250},"extra":{"other":"123","tag":"\"AAAAAAAA\""}}),
    )])));
    let fake = Router::new()
        .route("/api/v1/filament", get(||async{Json(json!([{"id":2,"material":"PLA","name":"PLA Silk","weight":1000,"color_hex":"#abcdef"}]))}).post(|Json(mut f):Json<Value>|async move{f["id"]=json!(3);Json(f)}))
        .route("/api/v1/health", get(|| async { "OK" }))
        .route(
            "/api/v1/field/spool/{field}",
            get(|| async { Json(json!({})) }),
        )
        .route("/api/v1/spool", get(rows).post(create))
        .route("/api/v1/spool/{id}", get(one).patch(update))
        .route("/api/v1/spool/{id}/use", put(consume))
        .with_state(data.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    s.app.db.set_setting("spoolman_url", &base).await.unwrap();
    s.app
        .db
        .set_setting("spoolman_enabled", "true")
        .await
        .unwrap();
    (data, task)
}

#[tokio::test]
async fn standalone_worker_can_read_the_bundled_spoolman() {
    let s = Server::start().await;
    let (_, task) = fixture(&s).await;
    // Queue preflight and accounting run outside the HTTP fixture scope.
    let url = s.app.db.setting("spoolman_url").await.unwrap().unwrap();
    for base in [&url, &url.replace("127.0.0.1", "localhost")] {
        s.app.db.set_setting("spoolman_url", base).await.unwrap();
        let spool = layercove_rs::spools::get_spool(&s.app, 8).await.unwrap();
        assert_eq!(spool["remaining_weight"], 650);
        assert_eq!(spool["filament"]["name"], "PLA Silk");
    }
    // A colocated inventory service must not change the printer policy.
    assert!(
        layercove_rs::network::client(&url.parse().unwrap())
            .await
            .is_err()
    );
    task.abort();
}

#[tokio::test]
async fn external_inventory_protocol() {
    let s = Server::start().await;
    send(
        &s,
        Method::GET,
        "spoolman/inventory/spools",
        Value::Null,
        StatusCode::BAD_REQUEST,
    )
    .await;
    let (data, task) = fixture(&s).await;
    let rows = send(
        &s,
        Method::GET,
        "spoolman/inventory/spools",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(rows[0]["weight_used"], 350.0);
    assert_eq!(rows[0]["weight_used_baseline"], 250.0);
    assert_eq!(rows[0]["color_name_is_synthesized"], true);
    assert_eq!(rows[0]["rgba"], "ABCDEFFF");
    let made=send(&s,Method::POST,"spoolman/inventory/spools/bulk",json!({"quantity":2,"spool":{"spoolman_filament_id":2,"weight_used":100,"storage_location":"Box 2","cost_per_kg":12}}),StatusCode::OK).await;
    assert_eq!(made.as_array().unwrap().len(), 2);
    assert_eq!(made[1]["weight_used"], 100.0);
    assert_eq!(made[1]["storage_location"], "Box 2");
    send(
        &s,
        Method::PATCH,
        "spoolman/inventory/spools/9/tag",
        json!({"tag_uid":"AAAAAAAA"}),
        StatusCode::CONFLICT,
    )
    .await;
    let new = send(
        &s,
        Method::PATCH,
        "spoolman/inventory/spools/8/tag",
        json!({"tag_uid":"ab12cd34"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(new["tag_uid"], "AB12CD34");
    assert_eq!(data.lock().await[&8]["extra"]["other"], "123");
    register(&s).await;
    let found = post(
        &s,
        "nfc/tag-scanned",
        json!({"device_id":"kiosk","tag_uid":"ab12cd34"}),
    )
    .await;
    assert_eq!(found["spool_id"], 8);
    let used = post(
        &s,
        "scale/update-spool-weight",
        json!({"spool_id":8,"weight_grams":590}),
    )
    .await;
    assert_eq!(used["weight_used"], 590.0);
    assert_eq!(data.lock().await[&8]["remaining_weight"], 410.0);
    let bulk = send(
        &s,
        Method::POST,
        "spoolman/inventory/spools/bulk-archive",
        json!({"ids":[8,99]}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(bulk["archived"], 1);
    assert_eq!(bulk["errors"][0]["status"], 404);
    assert_eq!(data.lock().await[&8]["archived"], true);
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn slot_assignment_and_usage_only_once() {
    let s = Server::start().await;
    let (data, task) = fixture(&s).await;
    let printer = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Fixture","provider":"bambu","serial_number":"TEST001"}),
        )
        .await
        .unwrap();
    let pid = printer["id"].as_i64().unwrap();
    let archive=s.app.db.insert("print_archives",json!({"printer_id":pid,"filename":"part.3mf","file_path":"fixture.3mf","file_size":0,"filament_used_grams":25.5})).await.unwrap();
    let aid = archive["id"].as_i64().unwrap();
    let assignment = json!({"spoolman_spool_id":8,"printer_id":pid,"ams_id":1,"tray_id":2});
    send(
        &s,
        Method::POST,
        "spoolman/inventory/slot-assignments",
        assignment,
        StatusCode::OK,
    )
    .await;
    let slots = send(
        &s,
        Method::GET,
        "spoolman/inventory/slot-assignments/all",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(slots[0]["printer_name"], "Fixture");
    assert_eq!(slots[0]["tray_id"], 2);
    let profile = json!({"printer_id":pid,"k_value":0.04,"cali_idx":12});
    send(
        &s,
        Method::PUT,
        "spoolman/inventory/spools/8/k-profiles",
        json!([profile]),
        StatusCode::OK,
    )
    .await;
    send(
        &s,
        Method::PUT,
        "spoolman/inventory/spools/8/k-profiles",
        json!([profile, profile]),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    let row = send(
        &s,
        Method::GET,
        "spoolman/inventory/spools/8",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(row["k_profiles"][0]["cali_idx"], 12);
    let status = json!({"ams":[{"id":1,"tray":[{"id":2,"tray_type":"PLA","remain":80}]}]});
    layercove_rs::spools::print_started(&s.app, pid, aid, &status, Some(&json!([6])))
        .await
        .unwrap();
    let (a, b) = tokio::join!(
        print_finished(&s.app, pid, aid, &status, true),
        print_finished(&s.app, pid, aid, &status, true)
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(data.lock().await[&8]["used_weight"], 125.5);
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn kiosk_command_rejections_and_update_protocol_stay_local() {
    // Server::start has no workers. The update request only queues a DB row.
    let s = Server::start().await;
    let station = register(&s).await;
    send(
        &s,
        Method::POST,
        "spoolbuddy/devices/kiosk/system/command",
        json!({"command":"unrecognized"}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    send(
        &s,
        Method::POST,
        "spoolbuddy/devices/kiosk/system/config",
        json!({"backend_url":"file:///invalid"}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    let version = send(
        &s,
        Method::GET,
        "spoolbuddy/devices/kiosk/update-check",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(version["current_version"], "0.0.1");
    assert_eq!(version["latest_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        post(&s, "devices/kiosk/update", json!({})).await["status"],
        "ok"
    );
    assert_eq!(
        post(&s, "devices/kiosk/update", json!({})).await["status"],
        "already_updating"
    );
    post(
        &s,
        "devices/kiosk/update-status",
        json!({"status":"error","message":"fixture only"}),
    )
    .await;
    let device = send(
        &s,
        Method::GET,
        "spoolbuddy/devices",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(device[0]["update_message"], "fixture only");
    assert!(device[0].get("ssh_host_key").is_none());
    s.app
        .db
        .update(
            "spoolbuddy_devices",
            station["id"].as_i64().unwrap(),
            json!({"last_seen":"2020-01-02T03:04:05Z"}),
        )
        .await
        .unwrap();
    send(
        &s,
        Method::POST,
        "spoolbuddy/devices/kiosk/system/command",
        json!({"command":"restart_browser"}),
        StatusCode::CONFLICT,
    )
    .await;
    send(
        &s,
        Method::DELETE,
        "spoolbuddy/devices/kiosk",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    send(
        &s,
        Method::POST,
        "spoolbuddy/devices/kiosk/heartbeat",
        json!({}),
        StatusCode::NOT_FOUND,
    )
    .await;
}

#[tokio::test]
async fn explicit_weight_sync_and_rfid_sync_have_distinct_effects() {
    let s = Server::start().await;
    let (data, task) = fixture(&s).await;
    let printer = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"A","provider":"bambu","serial_number":"TESTSYNC"}),
        )
        .await
        .unwrap();
    let pid = printer["id"].as_i64().unwrap();
    let status = json!({"id":pid,"connected":true,"state":"IDLE","ams":[{"id":0,"tray":[
        {"id":0,"tray_color":"ABCDEFFF","tray_type":"PLA","tag_uid":"AAAAAAAA","remain":42},
        {"id":1,"tray_color":"000000FF","tray_type":"PETG","tag_uid":"0000000000000000","remain":-1}
    ]}]});
    s.app
        .db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":status,"updated_at":chrono::Utc::now().to_rfc3339()}),
        )
        .await
        .unwrap();
    let synced = send(
        &s,
        Method::POST,
        &format!("spoolman/sync/{pid}"),
        json!({}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(synced["synced_count"], 1);
    assert_eq!(synced["skipped_count"], 1);
    assert_eq!(
        synced["skipped"][0]["reason"],
        "No RFID tag and no slot assignment"
    );
    assert_eq!(data.lock().await[&8]["remaining_weight"], 650);
    let response = send(
        &s,
        Method::POST,
        "spoolman/inventory/sync-ams-weights",
        json!({}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(response, json!({"synced":1,"skipped":0}));
    assert_eq!(data.lock().await[&8]["remaining_weight"], 420.0);
    let mut unknown = status.clone();
    unknown["ams"][0]["tray"][0]["tag_uid"] = json!("BEEF1234");
    s.app
        .db
        .set_setting("auto_add_unknown_rfid", "false")
        .await
        .unwrap();
    s.app
        .db
        .update_where(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":unknown}),
        )
        .await
        .unwrap();
    send(
        &s,
        Method::POST,
        &format!("spoolman/sync/{pid}"),
        json!({}),
        StatusCode::OK,
    )
    .await;
    assert!(
        s.app
            .db
            .list("spoolman_slot_assignments")
            .await
            .unwrap()
            .is_empty()
    );
    data.lock().await.remove(&8);
    assert_eq!(
        send(
            &s,
            Method::GET,
            &format!("spoolman/inventory/slot-assignments?printer_id={pid}&ams_id=0&tray_id=0"),
            Value::Null,
            StatusCode::OK
        )
        .await,
        Value::Null
    );
    let slots = send(
        &s,
        Method::GET,
        "spoolman/inventory/slot-assignments/all",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(slots, json!([]));
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn print_accounting_respects_owner_and_remain_delta() {
    let s = Server::start().await;
    let (data, task) = fixture(&s).await;
    let p = s
        .app
        .db
        .insert("printers", json!({"provider":"moonraker","name":"M"}))
        .await
        .unwrap();
    let pid = p["id"].as_i64().unwrap();
    let a=s.app.db.insert("print_archives",json!({"printer_id":pid,"filename":"job.gcode","file_path":"job.gcode","file_size":0,"filament_used_grams":88.0})).await.unwrap();
    let aid = a["id"].as_i64().unwrap();
    s.app.db.insert("moonraker_printer_configs",json!({"printer_id":pid,"base_url":"http://127.0.0.1:1","spoolman_spool_id":8,"spoolman_accounting_owner":"moonraker"})).await.unwrap();
    let status = json!({"progress":25});
    print_started(&s.app, pid, aid, &status, None)
        .await
        .unwrap();
    print_finished(&s.app, pid, aid, &status, true)
        .await
        .unwrap();
    assert_eq!(data.lock().await[&8]["used_weight"], 100);
    s.app
        .db
        .update_where(
            "moonraker_printer_configs",
            json!({"printer_id":pid}),
            json!({"spoolman_accounting_owner":"layercove"}),
        )
        .await
        .unwrap();
    print_started(&s.app, pid, aid, &status, None)
        .await
        .unwrap();
    print_finished(&s.app, pid, aid, &status, false)
        .await
        .unwrap();
    assert_eq!(data.lock().await[&8]["used_weight"], 122.0);

    let b = s
        .app
        .db
        .insert(
            "printers",
            json!({"provider":"bambu","name":"B","serial_number":"TESTB"}),
        )
        .await
        .unwrap();
    let pid = b["id"].as_i64().unwrap();
    let a = s
        .app
        .db
        .insert(
            "print_archives",
            json!({"printer_id":pid,"filename":"Untitled","file_path":"no-source.3mf","file_size":0}),
        )
        .await
        .unwrap();
    let aid = a["id"].as_i64().unwrap();
    s.app
        .db
        .insert(
            "spoolman_slot_assignments",
            json!({"printer_id":pid,"ams_id":128,"tray_id":0,"spoolman_spool_id":8}),
        )
        .await
        .unwrap();
    let snapshot = |remain: i32| json!({"tray_now":128,"ams":[{"id":128,"tray":[{"id":0,"remain":remain,"tray_uuid":"AABB"}]}]});
    print_started(&s.app, pid, aid, &snapshot(60), None)
        .await
        .unwrap();
    print_finished(&s.app, pid, aid, &snapshot(56), true)
        .await
        .unwrap();
    assert_eq!(data.lock().await[&8]["used_weight"], 162.0);
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn anonymous_requests_cannot_read_or_change_spools_when_auth_is_enabled() {
    let s = Server::start().await;
    register(&s).await;
    let anonymous = || {
        s.client
            .post(s.url("/api/v1/spoolbuddy/devices/kiosk/heartbeat"))
            .json(&json!({}))
            .send()
    };
    assert_eq!(anonymous().await.unwrap().status(), StatusCode::FORBIDDEN);
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    assert_eq!(
        anonymous().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    for (method, path) in [
        (Method::GET, "spoolbuddy/devices"),
        (Method::GET, "spoolman/status"),
        (Method::POST, "spoolman/inventory/spools"),
    ] {
        send(&s, method, path, json!({}), StatusCode::UNAUTHORIZED).await;
    }
}

#[tokio::test]
async fn legacy_station_acknowledgements_keep_their_original_meaning() {
    let s = Server::start().await;
    let station = register(&s).await;
    let dev = station["id"].as_i64().unwrap();
    let spool = s
        .app
        .db
        .insert("spool", json!({"material":"PLA"}))
        .await
        .unwrap();
    let id = spool["id"].as_i64().unwrap();
    s.app
        .db
        .update(
            "spoolbuddy_devices",
            dev,
            json!({"pending_command":"write_tag","pending_write_payload":null}),
        )
        .await
        .unwrap();
    post(
        &s,
        "nfc/write-result",
        json!({"device_id":"kiosk","spool_id":id,"tag_uid":"04AABB11223344","success":true}),
    )
    .await;
    assert_eq!(
        s.app.db.get("spool", id).await.unwrap()["tag_uid"],
        "04AABB11223344"
    );
    s.app
        .db
        .update(
            "spoolbuddy_devices",
            dev,
            json!({"pending_command":"update","update_status":"updating"}),
        )
        .await
        .unwrap();
    post(
        &s,
        "devices/kiosk/update-status",
        json!({"status":"complete"}),
    )
    .await;
    assert_eq!(
        post(&s, "devices/kiosk/heartbeat", json!({})).await["pending_command"],
        Value::Null
    );
}

#[tokio::test]
async fn concurrent_links_across_listeners_leave_a_single_holder() {
    let a = Server::start().await;
    let b = a.second_listener().await;
    let (data, task) = fixture(&a).await;
    data.lock()
        .await
        .insert(9, json!({"id":9,"extra":{"other":"456"}}));
    let tag = "A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4";
    let (left, right) = tokio::join!(
        send(
            &a,
            Method::POST,
            "spoolman/spools/8/link",
            json!({"tray_uuid":tag}),
            StatusCode::OK
        ),
        send(
            &b,
            Method::POST,
            "spoolman/spools/9/link",
            json!({"tray_uuid":tag}),
            StatusCode::OK
        )
    );
    assert_eq!(left["success"], true);
    assert_eq!(right["success"], true);
    let rows = data.lock().await;
    let encoded = json!(tag).to_string();
    assert_eq!(
        rows.values()
            .filter(|s| s["extra"]["tag"] == encoded)
            .count(),
        1
    );
    assert_eq!(rows[&8]["extra"]["other"], "123");
    assert_eq!(rows[&9]["extra"]["other"], "456");
    drop(rows);
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn kiosk_remote_write_does_not_change_a_local_spool_with_the_same_id() {
    let s = Server::start().await;
    register(&s).await;
    let (data, task) = fixture(&s).await;
    s.app
        .db
        .insert(
            "spool",
            json!({"id":8,"material":"ABS","tag_uid":"EEFFAABB"}),
        )
        .await
        .unwrap();
    data.lock().await.insert(
        9,
        json!({"id":9,"extra":{"tag":"\"0123ABCD\"","custom":"abc"}}),
    );
    post(
        &s,
        "nfc/write-tag",
        json!({"device_id":"kiosk","spool_id":8,"data_origin":"spoolman"}),
    )
    .await;
    let heartbeat = post(&s, "devices/kiosk/heartbeat", json!({})).await;
    assert_eq!(
        heartbeat["pending_write_payload"]["data_origin"],
        "spoolman"
    );
    post(
        &s,
        "nfc/write-result",
        json!({"device_id":"kiosk","spool_id":8,"tag_uid":"0123abcd","success":true}),
    )
    .await;
    assert_eq!(
        s.app.db.get("spool", 8).await.unwrap()["tag_uid"],
        "EEFFAABB"
    );
    assert_eq!(data.lock().await[&8]["extra"]["tag"], "\"0123ABCD\"");
    assert_eq!(
        data.lock().await[&9]["extra"],
        json!({"tag":"\"\"","custom":"abc"})
    );
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn interrupted_plate_uses_extrusion_and_completed_refill_splits_by_layer() {
    use std::io::Write;
    let s = Server::start().await;
    let (data, task) = fixture(&s).await;
    data.lock().await.insert(
        9,
        json!({"id":9,"used_weight":0,"filament":{"weight":1000,"color_hex":"112233"}}),
    );
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Fixture","provider":"bambu","serial_number":"TEST-LAYERS"}),
        )
        .await
        .unwrap();
    let pid = p["id"].as_i64().unwrap();
    let path = s.app.data_dir.join("usage.3mf");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("Metadata/slice_info.config", options)
        .unwrap();
    zip.write_all(br#"<config><plate><metadata key="index" value="1"/><filament id="1" type="PLA" used_g="50"/></plate></config>"#).unwrap();
    zip.start_file("Metadata/project_settings.config", options)
        .unwrap();
    zip.write_all(br#"{"filament_density":["1.24"],"filament_diameter":["1.75"]}"#)
        .unwrap();
    zip.start_file("Metadata/plate_1.gcode", options).unwrap();
    zip.write_all(b"M620 S0A\nM73 L1\nG1 X1 E1000\nM73 L2\nG1 E7000\n")
        .unwrap();
    zip.finish().unwrap();
    let a=s.app.db.insert("print_archives",json!({"printer_id":pid,"filename":"usage.3mf","file_path":"usage.3mf","file_size":path.metadata().unwrap().len()})).await.unwrap();
    let aid = a["id"].as_i64().unwrap();
    for (tray, spool) in [(0, 8), (1, 9)] {
        s.app
            .db
            .insert(
                "spoolman_slot_assignments",
                json!({"printer_id":pid,"ams_id":0,"tray_id":tray,"spoolman_spool_id":spool}),
            )
            .await
            .unwrap();
    }
    let status = json!({"layer_num":1,"total_layers":2,"progress":50,"ams":[{"id":0,"tray":[{"id":0,"tray_type":"PLA"},{"id":1,"tray_type":"PLA"}]}]});
    print_started(&s.app, pid, aid, &status, Some(&json!([0])))
        .await
        .unwrap();
    print_finished(&s.app, pid, aid, &status, false)
        .await
        .unwrap();
    assert_eq!(data.lock().await[&8]["used_weight"], 102.98);
    print_started(&s.app, pid, aid, &status, Some(&json!([0])))
        .await
        .unwrap();
    print_finished(
        &s.app,
        pid,
        aid,
        &json!({"layer_num":2,"total_layers":2,"tray_change_log":[[0,0],[1,1]]}),
        true,
    )
    .await
    .unwrap();
    let rows = data.lock().await;
    assert!((rows[&8]["used_weight"].as_f64().unwrap() - 105.96).abs() < 0.0001);
    assert_eq!(rows[&9]["used_weight"], 47.02);
    drop(rows);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("Metadata/plate_1.gcode", options).unwrap();
    zip.write_all(b"M82\nM620 S0A\nM73 L1\nG92 E900\nG1 E950\nG1 E1000\nM73 L2\nG1 E1100\n")
        .unwrap();
    zip.finish().unwrap();
    s.app
        .db
        .update("print_archives", aid, json!({"filament_used_grams":50}))
        .await
        .unwrap();
    print_started(&s.app, pid, aid, &status, Some(&json!([0])))
        .await
        .unwrap();
    print_finished(&s.app, pid, aid, &status, false)
        .await
        .unwrap();
    assert!((data.lock().await[&8]["used_weight"].as_f64().unwrap() - 130.96).abs() < 0.0001);
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn first_registration_and_subsequent_heartbeats_share_only_the_public_key() {
    let a = Server::start().await;
    let b = a.second_listener().await;
    let station = register(&a).await;
    let public = send(
        &b,
        Method::GET,
        "spoolbuddy/ssh/public-key",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert!(
        public["public_key"]
            .as_str()
            .unwrap()
            .starts_with("ssh-ed25519 ")
    );
    assert_eq!(public["public_key"], station["ssh_public_key"]);
    let heartbeat = post(&b, "devices/kiosk/heartbeat", json!({})).await;
    assert_eq!(heartbeat["ssh_public_key"], public["public_key"]);
    assert!(!heartbeat.to_string().contains("PRIVATE KEY"));
}

#[tokio::test]
async fn new_spool_uses_matching_nominal_weight() {
    let s = Server::start().await;
    let (_, task) = fixture(&s).await;
    let spool = send(
        &s,
        Method::POST,
        "spoolman/inventory/spools",
        json!({"material":"PLA","subtype":"Silk","rgba":"ABCDEFFF","label_weight":500}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(spool["weight_used"], 0.0);
    task.abort();
}

async fn bambu_job(s: &Server, grams: i32) -> (i64, i64) {
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"provider":"bambu","name":"Test","serial_number":"TESTJOB"}),
        )
        .await
        .unwrap();
    let pid = p["id"].as_i64().unwrap();
    let a=s.app.db.insert("print_archives",json!({"printer_id":pid,"filename":"job.3mf","file_path":"job.3mf","file_size":0,"filament_used_grams":grams})).await.unwrap();
    (pid, a["id"].as_i64().unwrap())
}

#[tokio::test]
async fn assignments_must_be_accountable() {
    let s = Server::start().await;
    let (_, task) = fixture(&s).await;
    let (pid, _) = bambu_job(&s, 10).await;
    for (ams, tray) in [(128, 1), (255, 2)] {
        send(
            &s,
            Method::POST,
            "spoolman/inventory/slot-assignments",
            json!({"printer_id":pid,"ams_id":ams,"tray_id":tray,"spoolman_spool_id":8}),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }
    task.abort();
}

#[tokio::test]
async fn late_assignment_and_changed_uid_do_not_charge_replacement() {
    for (grams, assigned) in [(10, false), (0, false), (0, true)] {
        let s = Server::start().await;
        let (data, task) = fixture(&s).await;
        let (pid, aid) = bambu_job(&s, grams).await;
        let assign = || {
            s.app.db.insert(
                "spoolman_slot_assignments",
                json!({"printer_id":pid,"ams_id":0,"tray_id":0,"spoolman_spool_id":8}),
            )
        };
        let status = |remain, uid: &str| json!({"tray_now":0,"ams":[{"id":0,"tray":[{"id":0,"tag_uid":uid,"remain":remain}]}]});
        if assigned {
            assign().await.unwrap();
        }
        print_started(&s.app, pid, aid, &status(60, "BEEFBEEF"), None)
            .await
            .unwrap();
        if !assigned {
            assign().await.unwrap();
        }
        print_finished(
            &s.app,
            pid,
            aid,
            &status(50, if assigned { "CAFECAFE" } else { "BEEFBEEF" }),
            true,
        )
        .await
        .unwrap();
        assert_eq!(data.lock().await[&8]["used_weight"], 100);
        task.abort();
    }
}

#[tokio::test]
async fn registration_preserves_active_update_and_abandoned_claim_can_restart() {
    let s = Server::start().await;
    register(&s).await;
    post(&s, "devices/kiosk/update", json!({})).await;
    assert_eq!(register(&s).await["update_status"], "pending");
    s.app
        .db
        .update_where(
            "spoolbuddy_devices",
            json!({"device_id":"kiosk"}),
            json!({"update_status":"updating"}),
        )
        .await
        .unwrap();
    let station = register(&s).await;
    assert_eq!(station["update_status"], "updating");
    let lease = format!("_spools:update:{}", station["id"]);
    s.app
        .db
        .set_setting(&lease, "4102444800:owner")
        .await
        .unwrap();
    assert_eq!(
        post(&s, "devices/kiosk/update", json!({})).await["status"],
        "already_updating"
    );
    s.app.db.set_setting(&lease, "1:owner").await.unwrap();
    assert_eq!(
        post(&s, "devices/kiosk/update", json!({})).await["status"],
        "ok"
    );
}

#[tokio::test]
async fn only_bound_station_can_receive_and_ack_commands() {
    let s = Server::start().await;
    let first = layercove_rs::auth::bootstrap_kiosk(&s.app, "first", false)
        .await
        .unwrap();
    let other = layercove_rs::auth::bootstrap_kiosk(&s.app, "other", false)
        .await
        .unwrap();
    let editor = send(
        &s,
        Method::POST,
        "api-keys",
        json!({"name":"Editor","can_manage_inventory":true}),
        StatusCode::OK,
    )
    .await;
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let request = |key: &str, path: &str, data: Value| {
        s.client
            .post(s.url(&format!("/api/v1/spoolbuddy/{path}")))
            .header("x-api-key", key)
            .json(&data)
            .send()
    };
    for (key, name) in [(&first, "a"), (&other, "b")] {
        assert_eq!(
            request(
                key,
                "devices/register",
                json!({"device_id":name,"hostname":"test","ip_address":"192.0.2.1"})
            )
            .await
            .unwrap()
            .status(),
            200
        );
    }
    assert_eq!(
        request(
            &first,
            "devices/a/system/config",
            json!({"backend_url":"https://station.invalid","api_key":"synthetic"})
        )
        .await
        .unwrap()
        .status(),
        200
    );
    for key in [other.as_str(), editor["key"].as_str().unwrap()] {
        assert_eq!(
            request(key, "devices/a/heartbeat", json!({}))
                .await
                .unwrap()
                .status(),
            403
        );
        assert_eq!(
            request(
                key,
                "devices/register",
                json!({"device_id":"a","hostname":"test","ip_address":"192.0.2.2"})
            )
            .await
            .unwrap()
            .status(),
            403
        );
        assert_eq!(
            request(
                key,
                "devices/a/system/command-result",
                json!({"command":"apply_system_config","success":true})
            )
            .await
            .unwrap()
            .status(),
            403
        );
    }
    assert_eq!(
        request(
            &first,
            "devices/register",
            json!({"device_id":"third","hostname":"test","ip_address":"192.0.2.3"})
        )
        .await
        .unwrap()
        .status(),
        403
    );
    assert_eq!(
        request(
            &other,
            "devices/a/system/command",
            json!({"command":"shutdown"})
        )
        .await
        .unwrap()
        .status(),
        403
    );
    let reply: Value = request(&first, "devices/a/heartbeat", json!({}))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(reply["pending_system_payload"]["api_key"], "synthetic");
}

#[tokio::test]
async fn interrupted_delivery_resumes_only_unsent_debits() {
    let s = Server::start().await;
    let (data, task) = fixture(&s).await;
    let (pid, aid) = bambu_job(&s, 50).await;
    data.lock().await.get_mut(&8).unwrap()["interrupt"] = json!(true);
    data.lock().await.insert(
        9,
        json!({"id":9,"used_weight":0,"filament":{"weight":1000}}),
    );
    for (tray, spool) in [(0, 8), (1, 9)] {
        s.app
            .db
            .insert(
                "spoolman_slot_assignments",
                json!({"printer_id":pid,"ams_id":0,"tray_id":tray,"spoolman_spool_id":spool}),
            )
            .await
            .unwrap();
    }
    let status = json!({"ams":[{"id":0,"tray":[{"id":0},{"id":1}]}],"total_layers":2,"tray_change_log":[[0,0],[1,1]]});
    print_started(&s.app, pid, aid, &status, None)
        .await
        .unwrap();
    let wait_debit = async |id: i64| {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                if data.lock().await[&id]["used_weight"].as_f64().unwrap()
                    > if id == 8 { 100. } else { 0. }
                {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    };
    tokio::select! {
        result=print_finished(&s.app,pid,aid,&status,true)=>panic!("unexpected finish {result:?}"),
        ()=wait_debit(8)=>{}
    }
    let worker = tokio::spawn(layercove_rs::spools::worker(s.app.clone()));
    wait_debit(9).await;
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let entries = s.app.db.list("app_metadata").await.unwrap();
            let entry = entries
                .iter()
                .find(|r| r["key"].as_str().unwrap().starts_with("spoolman.finish."))
                .unwrap();
            let batch: Value = serde_json::from_str(entry["value"].as_str().unwrap()).unwrap();
            assert_eq!(batch["debits"]["8"]["state"], "uncertain");
            if batch["debits"]["9"]["state"] == "confirmed" {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    worker.abort();
    assert_eq!(data.lock().await[&8]["used_weight"], 125.0);
    assert_eq!(data.lock().await[&9]["used_weight"], 25.0);
    task.abort();
}

#[tokio::test]
async fn existing_station_needs_explicit_binding_and_keeps_calibration() {
    let s = Server::start().await;
    s.app.db.insert("spoolbuddy_devices",json!({"device_id":"legacy","hostname":"desk","ip_address":"192.0.2.1","tare_offset":321})).await.unwrap();
    let key = layercove_rs::auth::bootstrap_kiosk(&s.app, "local", false)
        .await
        .unwrap();
    let kid = s
        .app
        .db
        .one("api_keys", json!({"name":"local"}))
        .await
        .unwrap()
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let register = |token: &str| {
        s.client
            .post(s.url("/api/v1/spoolbuddy/devices/register"))
            .header("x-api-key", token)
            .json(&json!({"device_id":"legacy","hostname":"desk","ip_address":"192.0.2.2"}))
            .send()
    };
    assert_eq!(register(&key).await.unwrap().status(), 403);
    layercove_rs::spools::bind_station(&s.app, "legacy", kid)
        .await
        .unwrap();
    let device: Value = register(&key).await.unwrap().json().await.unwrap();
    assert_eq!(device["tare_offset"], 321);
    let rotated = layercove_rs::auth::bootstrap_kiosk(&s.app, "local", true)
        .await
        .unwrap();
    assert_eq!(register(&key).await.unwrap().status(), 401);
    assert_eq!(register(&rotated).await.unwrap().status(), 200);
}
