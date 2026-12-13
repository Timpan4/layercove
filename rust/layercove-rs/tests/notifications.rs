use axum::{
    Json, Router,
    http::HeaderMap,
    routing::{get, post},
};
use layercove_rs::{notifications, now, testing::Server};
use reqwest::RequestBuilder;
use serde_json::{Value, json};
use tokio::{
    net::TcpListener,
    sync::mpsc,
    time::{Duration, timeout},
};

async fn send(r: RequestBuilder, status: u16) -> Value {
    let resp = r.send().await.unwrap();
    let code = resp.status();
    let body = resp.text().await.unwrap();
    assert_eq!(code.as_u16(), status, "{body}");
    serde_json::from_str(&body).unwrap()
}

async fn fake(router: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    (
        url,
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() }),
    )
}

#[tokio::test]
async fn connection_tests_only_read_a_distinct_status_endpoint() {
    let s = Server::start().await;
    let (commands, mut calls) = mpsc::channel(10);
    let (endpoint, fake) = fake(
        Router::new()
            .route(
                "/switch",
                axum::routing::any(move || async move {
                    commands.send(()).await.unwrap();
                    "switched"
                }),
            )
            .route("/status", get(|| async { Json(json!({"power":true})) })),
    )
    .await;
    let target = s.url("/api/v1/smart-plugs/rest/test-connection");
    let switch = format!("{endpoint}/switch");
    for data in [
        json!({"url":switch,"method":"POST"}),
        json!({"status_url":switch,"on_url":switch}),
        json!({"status_url":switch,"off_url":format!("{switch}#off")}),
        json!({"status_url":format!("{endpoint}/status"),"method":"PUT"}),
    ] {
        let response = s.client.post(&target).json(&data).send().await.unwrap();
        assert!(calls.try_recv().is_err(), "test request switched power");
        assert_eq!(response.status(), 422);
    }
    let ok = send(
        s.client
            .post(&target)
            .json(&json!({"status_url":format!("{endpoint}/status"),"off_url":switch})),
        200,
    )
    .await;
    assert_eq!(ok["success"], true);
    assert!(calls.try_recv().is_err());
    fake.abort();
}

#[tokio::test]
async fn ha_test_only_uses_the_saved_token_with_the_saved_server() {
    let s = Server::start().await;
    let (endpoint, fake) = fake(Router::new().route(
        "/api/",
        get(|headers: axum::http::HeaderMap| async move {
            assert_eq!(headers["authorization"], "Bearer ha-fixture");
            Json(json!({"message":"ok"}))
        }),
    ))
    .await;
    send(
        s.client
            .put(s.url("/api/v1/settings"))
            .json(&json!({"ha_token":"ha-fixture","ha_url":endpoint})),
        200,
    )
    .await;
    let target = s.url("/api/v1/smart-plugs/ha/test-connection");
    send(
        s.client
            .post(&target)
            .json(&json!({"url":format!("{endpoint}/other")})),
        422,
    )
    .await;
    let result = send(
        s.client
            .post(&target)
            .json(&json!({"url":format!("{endpoint}/")})),
        200,
    )
    .await;
    assert_eq!(result["success"], true);
    fake.abort();
}

#[tokio::test]
async fn templates_are_persistent_and_updates_do_not_override_defaults_or_expand_values() {
    let s = Server::start().await;
    let other = Server::with_app(s.app.clone()).await;
    let base = s.url("/api/v1/notification-templates");
    let (templates, concurrent) = tokio::join!(
        send(s.client.get(&base), 200),
        send(
            other
                .client
                .get(other.url("/api/v1/notification-templates")),
            200
        )
    );
    assert_eq!(templates, concurrent);
    let entries = templates.as_array().unwrap();
    assert_eq!(entries.len(), 32);
    let sample = entries
        .iter()
        .find(|t| t["event_type"] == "print_start")
        .unwrap();
    let url = format!("{base}/{}", sample["id"]);
    let changed = send(
        s.client
            .put(&url)
            .json(&json!({"body_template":"Ready {printer}","event_type":"spoof"})),
        200,
    )
    .await;
    assert_eq!(changed["event_type"], "print_start");
    let read = send(
        other
            .client
            .get(other.url(&format!("/api/v1/notification-templates/{}", sample["id"]))),
        200,
    )
    .await;
    assert_eq!(read["body_template"], "Ready {printer}");
    let preview=send(s.client.post(format!("{base}/preview")).json(&json!({"event_type":"print_start","title_template":"{filename}","body_template":"{printer}/{missing}"})),200).await;
    assert_eq!(preview, json!({"title":"Benchy.3mf","body":"Bambu X1C/"}));
    assert_eq!(
        send(s.client.post(format!("{url}/reset")), 200).await["body_template"],
        sample["body_template"]
    );
    send(s.client.put(&url).json(&json!({"body_template":""})), 422).await;
    let prefs = s.url("/api/v1/user-notifications/preferences");
    let data = send(s.client.get(&prefs), 200).await;
    assert_eq!(
        data,
        json!({"notify_print_complete":true,"notify_print_start":true,"notify_print_stopped":true,"notify_print_failed":true})
    );
    send(s.client.put(prefs).json(&data), 400).await;
}

#[tokio::test]
async fn webhook_delivery_roundtrips_masked_config_and_logs_both_outcomes_across_listeners() {
    let s = Server::start().await;
    let (tx, mut rx) = mpsc::channel(8);
    let (url, handle) = fake(
        Router::new()
            .route(
                "/event",
                post(move |h: HeaderMap, Json(data): Json<Value>| async move {
                    tx.send((h, data)).await.unwrap();
                    "ok"
                }),
            )
            .route(
                "/failure",
                post(|| async { (axum::http::StatusCode::BAD_REQUEST, "token-in-error") }),
            ),
    )
    .await;
    let base = s.url("/api/v1/notifications");
    let cfg = json!({"name":"Callback","provider_type":"webhook","config":{"webhook_url":format!("{url}/event"),"auth_header":"sensitive","field_title":"subject"},"daily_digest_enabled":true,"daily_digest_time":"9:5","last_error":"spoof"});
    let created = send(s.client.post(&base).json(&cfg), 200).await;
    let id = created["id"].as_i64().unwrap();
    assert_eq!(created["daily_digest_time"], "09:05");
    assert_eq!(created["on_print_complete"], true);
    assert_eq!(created["last_error"], Value::Null);
    assert!(!created.to_string().contains("sensitive"));
    let stored = s.app.db.get("notification_providers", id).await.unwrap();
    assert!(!stored["config"].to_string().contains("sensitive"));
    let one = format!("{base}/{id}");
    send(
        s.client
            .patch(&one)
            .json(&json!({"config":created["config"],"on_print_start":true})),
        200,
    )
    .await;
    send(
        s.client
            .patch(&one)
            .json(&json!({"quiet_hours_start":"24:88"})),
        422,
    )
    .await;
    let test = send(s.client.post(format!("{one}/test")), 200).await;
    assert_eq!(test["success"], true, "{test}");
    let (headers, payload) = rx.recv().await.unwrap();
    assert_eq!(headers["authorization"], "Bearer sensitive");
    assert_eq!(payload["subject"], "Bambuddy Test");
    layercove_rs::network::test_scope(notifications::on_event(&s.app,
        &json!({"type":"print_start","printer_name":"Kitchen","filename":"gear.3mf","access_code":"hidden"})
    )).await.unwrap();
    let (_, payload) = timeout(Duration::from_secs(3), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(payload["event"], "print_start");
    assert!(
        payload["message"]
            .as_str()
            .unwrap()
            .contains("Kitchen: gear")
    );
    assert!(!payload.to_string().contains("hidden"));
    send(
        s.client
            .patch(&one)
            .json(&json!({"config":{"webhook_url":format!("{url}/failure")}})),
        200,
    )
    .await;
    layercove_rs::network::test_scope(notifications::on_event(
        &s.app,
        &json!({"type":"print_failed","filename":"gear.3mf"}),
    ))
    .await
    .unwrap();
    let other = Server::with_app(s.app.clone()).await;
    let logs = other.url("/api/v1/notifications/logs");
    let failed = send(
        other
            .client
            .get(format!("{logs}?success=false&event_type=print_failed")),
        200,
    )
    .await;
    assert_eq!(failed.as_array().unwrap().len(), 1);
    assert_eq!(failed[0]["provider_name"], "Callback");
    assert!(failed[0]["error_message"].as_str().unwrap().contains("400"));
    assert!(!failed.to_string().contains("token-in-error"));
    let stats = send(s.client.get(format!("{logs}/stats")), 200).await;
    assert_eq!(
        stats,
        json!({"total":2,"success_count":1,"failure_count":1,"by_event_type":{"print_start":1,"print_failed":1},"by_provider":{"Callback":2}})
    );
    assert_eq!(
        s.app
            .db
            .list("notification_digest_queue")
            .await
            .unwrap()
            .len(),
        2
    );
    send(s.client.get(format!("{logs}?limit=501")), 422).await;
    send(s.client.delete(one), 200).await;
    assert_eq!(send(s.client.get(logs), 200).await, json!([]));
    handle.abort();
}

#[tokio::test]
async fn rest_plug_uses_shared_status_multiplies_units_and_resumes_a_due_shutdown() {
    let s = Server::start().await;
    let (tx, mut rx) = mpsc::channel(8);
    let (url, handle) = fake(
        Router::new()
            .route(
                "/telemetry",
                get(|| async { Json(json!({"switch":true,"meter":{"w":52,"wh":400}})) }),
            )
            .route(
                "/power",
                post(move |h: HeaderMap, Json(data): Json<Value>| async move {
                    tx.send((h, data)).await.unwrap();
                    "ok"
                }),
            ),
    )
    .await;
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Kitchen","provider":"bambu","model":"X1C"}),
        )
        .await
        .unwrap();
    let pid = &p["id"];
    let base = s.url("/api/v1/smart-plugs");
    send(
        s.client
            .post(&base)
            .json(&json!({"name":"No topic","plug_type":"mqtt"})),
        422,
    )
    .await;
    let plug=send(s.client.post(&base).json(&json!({"name":"Plug","printer_id":pid,"plug_type":"rest","rest_on_url":format!("{url}/power"),"rest_off_url":format!("{url}/power"),"rest_headers":"{\"X-Token\":\"secret\"}","rest_on_body":"{\"on\":true}","rest_off_body":"{\"on\":false}","rest_status_url":format!("{url}/telemetry"),"rest_status_path":"switch","rest_status_on_value":"true","rest_power_path":"meter.w","rest_energy_path":"meter.wh","rest_energy_multiplier":0.001,"off_delay_minutes":0,"power_alert_enabled":true,"power_alert_high":50})),200).await;
    assert!(!plug.to_string().contains("secret"));
    let id = plug["id"].as_i64().unwrap();
    let one = format!("{base}/{id}");
    let status = send(s.client.get(format!("{one}/status")), 200).await;
    assert_eq!(status["state"], "ON", "{status}");
    assert_eq!(status["energy"]["today"], 0.4);
    assert_eq!(status["energy"]["power"], 52.0);
    assert!(send(s.client.get(&one), 200).await["power_alert_last_triggered"].is_string());
    send(
        s.client
            .post(format!("{one}/control"))
            .json(&json!({"action":"on"})),
        200,
    )
    .await;
    let (h, data) = rx.recv().await.unwrap();
    assert_eq!(h["x-token"], "secret");
    assert_eq!(data, json!({"on":true}));
    s.app
        .db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":{"connected":true,"state":"FINISH"},"updated_at":now()}),
        )
        .await
        .unwrap();
    notifications::on_event(&s.app, &json!({"type":"print_complete","printer_id":pid}))
        .await
        .unwrap();
    assert_eq!(
        s.app.db.get("smart_plugs", id).await.unwrap()["auto_off_pending"],
        true
    );
    let dispatch = s.app.printer_interlock(pid.as_i64().unwrap()).await;
    let mut worker = s.app.clone();
    worker.shutdown = s.app.shutdown.child_token();
    let stop = worker.shutdown.clone();
    let task = tokio::spawn(layercove_rs::network::test_scope(notifications::worker(
        worker,
    )));
    assert!(
        timeout(Duration::from_millis(500), rx.recv())
            .await
            .is_err(),
        "power cut during queue claim"
    );
    drop(dispatch);
    assert_eq!(
        timeout(Duration::from_secs(8), rx.recv())
            .await
            .unwrap()
            .unwrap()
            .1,
        json!({"on":false})
    );
    timeout(Duration::from_secs(3), async {
        loop {
            let p = send(s.client.get(&one), 200).await;
            if p["last_state"] == "OFF" {
                assert_eq!(p["auto_off"], false);
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    stop.cancel();
    task.await.unwrap().unwrap();
    handle.abort();
}

#[tokio::test]
async fn webhooks_require_a_scoped_key_and_start_only_the_first_pending_job() {
    let s = Server::start().await;
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Desk","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let id = &p["id"];
    let base = s.url("/api/v1/webhook");
    send(s.client.get(format!("{base}/queue")), 401).await;
    let key=send(s.client.post(s.url("/api/v1/api-keys")).json(&json!({"name":"automation","printer_ids":[id],"can_read_status":true,"can_control_printer":true})),200).await;
    let auth = |b: RequestBuilder| b.header("x-api-key", key["key"].as_str().unwrap());
    send(
        auth(s.client.get(format!("{base}/printer/999/status"))),
        403,
    )
    .await;
    s.app.db.upsert("printer_snapshots",json!({"printer_id":id}),json!({"status":{"connected":true,"state":"RUNNING","remaining_time":65,"current_print":"B.3mf","progress":42},"updated_at":now()})).await.unwrap();
    let snap = send(
        auth(s.client.get(format!("{base}/printer/{id}/status"))),
        200,
    )
    .await;
    assert_eq!(
        snap,
        json!({"id":id,"name":"Desk","connected":true,"state":"printing","remaining_time":65,"progress":42,"current_print":"B.3mf"})
    );
    for position in [2, 1] {
        s.app
            .db
            .insert(
                "print_queue",
                json!({"printer_id":id,"manual_start":true,"position":position}),
            )
            .await
            .unwrap();
    }
    let queue = send(auth(s.client.get(format!("{base}/queue"))), 200).await;
    assert_eq!(queue[0]["pending"], 2);
    let started = send(
        auth(s.client.post(format!("{base}/printer/{id}/start"))),
        200,
    )
    .await;
    assert_eq!(started["status"], "accepted");
    assert_eq!(started["queue_item_id"], queue[0]["items"][0]["id"]);
    let left = s
        .app
        .db
        .find("print_queue", json!({"manual_start":true}))
        .await
        .unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["position"], 2);
}

#[tokio::test]
async fn home_assistant_discovers_power_sensors_and_runs_configured_services() {
    let s = Server::start().await;
    let (tx, mut rx) = mpsc::channel(4);
    let (url,handle)=fake(Router::new()
        .route("/api/states",get(||async{Json(json!([
            {"entity_id":"sensor.watts","attributes":{"friendly_name":"Usage","unit_of_measurement":"W"},"state":"52"},
            {"entity_id":"switch.plug","attributes":{"friendly_name":"Printer"},"state":"on"},
            {"entity_id":"sensor.warm","attributes":{"friendly_name":"Temperature","unit_of_measurement":"C"},"state":"23"}
        ]))}))
        .route("/api/states/switch.plug",get(||async{Json(json!({"attributes":{"friendly_name":"Printer","total_energy_kwh":3.5},"state":"on"}))}))
        .route("/api/states/sensor.watts",get(||async{Json(json!({"state":"52"}))}))
        .route("/api/services/{domain}/{service}",post(move|axum::extract::Path(path):axum::extract::Path<(String,String)>,headers:HeaderMap,Json(data):Json<Value>|async move{
            tx.send((path,headers,data)).await.unwrap();
            Json(json!([]))
        }))).await;
    let base = s.url("/api/v1/smart-plugs");
    send(s.client.get(format!("{base}/ha/entities")), 400).await;
    s.app.db.set_setting("ha_url", &url).await.unwrap();
    s.app
        .db
        .set_setting("ha_token", "demo-token")
        .await
        .unwrap();
    let sensors = send(s.client.get(format!("{base}/ha/sensors")), 200).await;
    assert_eq!(
        sensors,
        json!([{"entity_id":"sensor.watts","friendly_name":"Usage","state":"52","unit_of_measurement":"W"}])
    );
    let entities = send(s.client.get(format!("{base}/ha/entities")), 200).await;
    assert_eq!(
        entities,
        json!([{"entity_id":"switch.plug","friendly_name":"Printer","domain":"switch","state":"on"}])
    );
    let plug=send(s.client.post(&base).json(&json!({"name":"HA Plug","plug_type":"homeassistant","ha_entity_id":"switch.plug","ha_power_entity":"sensor.watts"})),200).await;
    assert_eq!(plug["auto_on"], false);
    assert_eq!(plug["auto_off"], false);
    let one = format!("{base}/{}", plug["id"]);
    let reading = send(s.client.get(format!("{one}/status")), 200).await;
    assert_eq!(reading["energy"]["power"], 52.0);
    assert_eq!(reading["energy"]["total"], 3.5);
    send(
        s.client
            .post(format!("{one}/control"))
            .json(&json!({"action":"off"})),
        200,
    )
    .await;
    let (path, headers, payload) = timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(path, ("switch".into(), "turn_off".into()));
    assert_eq!(headers["authorization"], "Bearer demo-token");
    assert_eq!(payload, json!({"entity_id":"switch.plug"}));
    let response = send(
        s.client
            .post(s.url("/api/v1/notifications/test-config"))
            .json(&json!({"provider_type":"homeassistant","config":{"service":"notify.phone"}})),
        200,
    )
    .await;
    assert_eq!(response["success"], true, "{response}");
    let (path, _, data) = timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(path, ("notify".into(), "phone".into()));
    assert_eq!(data["title"], "Bambuddy Test");
    handle.abort();
}

#[tokio::test]
async fn mqtt_worker_restores_per_metric_topics_and_reports_to_a_second_listener() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let s = Server::start().await;
    let other = Server::with_app(s.app.clone()).await;
    let broker = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = broker.local_addr().unwrap().port();
    s.app
        .db
        .set_setting("mqtt_broker", "127.0.0.1")
        .await
        .unwrap();
    s.app
        .db
        .set_setting("mqtt_port", &port.to_string())
        .await
        .unwrap();
    let plug=send(s.client.post(s.url("/api/v1/smart-plugs")).json(&json!({"name":"Sensor","plug_type":"mqtt","mqtt_power_topic":"power","mqtt_power_path":"data.w","mqtt_power_multiplier":2.0,"mqtt_state_topic":"state","mqtt_state_on_value":"active","mqtt_energy_topic":"energy","mqtt_energy_multiplier":0.001})),200).await;
    let base = other.url(&format!("/api/v1/smart-plugs/{}", plug["id"]));
    send(
        other
            .client
            .post(format!("{base}/control"))
            .json(&json!({"action":"off"})),
        400,
    )
    .await;
    assert_eq!(
        send(other.client.get(format!("{base}/status")), 200).await["reachable"],
        false
    );
    let mut worker = s.app.clone();
    worker.shutdown = s.app.shutdown.child_token();
    let stop = worker.shutdown.clone();
    s.app
        .db
        .update(
            "smart_plugs",
            plug["id"].as_i64().unwrap(),
            json!({"power_alert_enabled":true,"power_alert_high":50}),
        )
        .await
        .unwrap();
    s.app
        .db
        .upsert(
            "notification_state",
            json!({"key":format!("mqtt:{}",plug["id"])}),
            json!({"value":{"power":52.0},"updated_at":now()}),
        )
        .await
        .unwrap();
    let job = tokio::spawn(layercove_rs::network::test_scope(notifications::worker(
        worker,
    )));
    timeout(Duration::from_secs(8), async {
        let (mut client, _) = broker.accept().await.unwrap();
        // This fixture uses MQTT 3.1.1 packets shorter than 128 bytes.
        for (opcode, ack) in [
            (0x10, &[0x20, 2, 0, 0][..]),
            (0x82, &[0x90, 5, 0, 1, 0, 0, 0][..]),
        ] {
            assert_eq!(client.read_u8().await.unwrap(), opcode);
            let len = client.read_u8().await.unwrap();
            let mut payload = vec![0; usize::from(len)];
            client.read_exact(&mut payload).await.unwrap();
            client.write_all(ack).await.unwrap();
        }
        for (topic, payload) in [
            ("power", r#"{"data":{"w":"bad"}}"#),
            ("energy", "1500"),
            ("state", "active"),
        ] {
            let mut packet = vec![
                0x30,
                u8::try_from(2 + topic.len() + payload.len()).unwrap(),
                0,
                u8::try_from(topic.len()).unwrap(),
            ];
            packet.extend_from_slice(topic.as_bytes());
            packet.extend_from_slice(payload.as_bytes());
            client.write_all(&packet).await.unwrap();
        }
        loop {
            let r = send(other.client.get(format!("{base}/status")), 200).await;
            if r["state"] == "ON" {
                assert_eq!(r["reachable"], true);
                assert_eq!(r["energy"]["today"], 1.5);
                assert_eq!(r["energy"]["power"], 52.0);
                assert!(
                    send(other.client.get(&base), 200).await["power_alert_last_triggered"]
                        .is_null()
                );
                break;
            }
            tokio::task::yield_now().await;
        }
        let payload = br#"{"data":{"w":27}}"#;
        let mut packet = vec![0x30, u8::try_from(7 + payload.len()).unwrap(), 0, 5];
        packet.extend_from_slice(b"power");
        packet.extend_from_slice(payload);
        client.write_all(&packet).await.unwrap();
        while send(other.client.get(&base), 200).await["power_alert_last_triggered"].is_null() {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            send(other.client.get(format!("{base}/status")), 200).await["energy"]["power"],
            54.0
        );
    })
    .await
    .unwrap();
    stop.cancel();
    job.await.unwrap().unwrap();
}

#[tokio::test]
async fn legacy_config_receives_progress_once_and_reprint_cancels_pending_shutdown() {
    let s = Server::start().await;
    let (tx, mut rx) = mpsc::channel(8);
    let (url, handle) = fake(Router::new().route(
        "/printer",
        post(move |h: HeaderMap, body: String| async move {
            tx.send((h, body)).await.unwrap();
            "ok"
        }),
    ))
    .await;
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Desk","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let pid = &p["id"];
    let config = json!({"server":url,"topic":"printer","auth_token":"legacy","event_priorities":{"on_print_progress":4}});
    s.app.db.insert("notification_providers",json!({"name":"old","provider_type":"ntfy","config":config.to_string(),"printer_id":pid,"on_print_progress":true,"on_print_complete":false})).await.unwrap();
    let plug=send(s.client.post(s.url("/api/v1/smart-plugs")).json(&json!({"plug_type":"rest","name":"Main","rest_off_url":format!("{url}/printer"),"printer_id":pid,"auto_on":false})),200).await;
    layercove_rs::network::test_scope(async {
        for percent in [10,25,26]{
            notifications::on_event(&s.app,&json!({"type":"printer_status","printer_id":pid,"data":{"connected":true,"state":"RUNNING","filename":"Benchy.3mf","progress":percent,"remaining_time":120}})).await.unwrap();
        }
        notifications::on_event(&s.app,&json!({"type":"print_complete","printer_id":pid,"data":{"status":"completed"}})).await.unwrap();
        assert_eq!(s.app.db.list("smart_plug_auto_off_timers").await.unwrap().len(),1);
        notifications::on_event(&s.app,&json!({"type":"print_start","printer_id":pid,"data":{"filename":"Next.3mf"}})).await.unwrap();
    }).await;
    let (headers, body) = timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(headers["priority"], "4");
    assert_eq!(headers["authorization"], "Bearer legacy");
    assert_eq!(headers["title"], "Print 25% Complete");
    assert_eq!(body, "Desk: Benchy\nRemaining: 2m");
    assert!(rx.try_recv().is_err());
    assert_eq!(
        s.app
            .db
            .get("smart_plugs", plug["id"].as_i64().unwrap())
            .await
            .unwrap()["auto_off_pending"],
        false
    );
    assert!(
        s.app
            .db
            .list("smart_plug_auto_off_timers")
            .await
            .unwrap()
            .is_empty()
    );
    handle.abort();
}

#[tokio::test]
async fn recovery_honors_legacy_timers_and_cancels_shutdown_for_an_active_print() {
    let s = Server::start().await;
    let (tx, mut rx) = mpsc::channel(8);
    let (url, handle) = fake(Router::new().route(
        "/off",
        post(move |body: String| async move {
            tx.send(body).await.unwrap();
            "ok"
        }),
    ))
    .await;
    let due = chrono::Utc::now() - chrono::Duration::minutes(1);
    let mut ids = vec![];
    for (name, state) in [("active", "RUNNING"), ("idle", "IDLE")] {
        let printer = s
            .app
            .db
            .insert(
                "printers",
                json!({"name":name,"provider":"bambu","model":"X1C"}),
            )
            .await
            .unwrap();
        let pid = &printer["id"];
        s.app
            .db
            .upsert(
                "printer_snapshots",
                json!({"printer_id":pid}),
                json!({"status":{"connected":true,"state":state},"updated_at":now()}),
            )
            .await
            .unwrap();
        // Simulate the timestamp format of pre-port SQLite timers.
        let plug=s.app.db.insert("smart_plugs",json!({"name":name,"printer_id":pid,"plug_type":"rest","rest_off_url":format!("{url}/off"),"rest_off_body":name,"auto_off_pending":true,"auto_off_pending_since":due.format("%Y-%m-%d %H:%M:%S").to_string()})).await.unwrap();
        ids.push(plug["id"].as_i64().unwrap());
        s.app
            .db
            .insert(
                "smart_plug_auto_off_timers",
                json!({"plug_id":plug["id"],"due_at":due}),
            )
            .await
            .unwrap();
    }
    let mut worker = s.app.clone();
    worker.shutdown = s.app.shutdown.child_token();
    let stop = worker.shutdown.clone();
    let task = tokio::spawn(layercove_rs::network::test_scope(notifications::worker(
        worker,
    )));
    assert_eq!(
        timeout(Duration::from_secs(8), rx.recv())
            .await
            .unwrap()
            .unwrap(),
        "idle"
    );
    timeout(Duration::from_secs(3), async {
        loop {
            if s.app.db.get("smart_plugs", ids[1]).await.unwrap()["last_state"] == "OFF"
                && s.app
                    .db
                    .list("smart_plug_auto_off_timers")
                    .await
                    .unwrap()
                    .is_empty()
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    stop.cancel();
    task.await.unwrap().unwrap();
    let active = s.app.db.get("smart_plugs", ids[0]).await.unwrap();
    assert_eq!(active["auto_off_pending"], false);
    assert_eq!(active["last_state"], Value::Null);
    assert!(rx.try_recv().is_err());
    handle.abort();
}

#[tokio::test]
async fn quiet_hours_enqueue_digest_and_old_logs_expire_without_erasing_recent_failures() {
    let s = Server::start().await;
    let (tx, mut rx) = mpsc::channel(4);
    let (url, handle) = fake(Router::new().route(
        "/events",
        post(move |Json(body): Json<Value>| async move {
            tx.send(body).await.unwrap();
            "ok"
        }),
    ))
    .await;
    let local = chrono::Local::now();
    let before = (local - chrono::Duration::hours(1))
        .format("%H:%M")
        .to_string();
    let after = (local + chrono::Duration::hours(1))
        .format("%H:%M")
        .to_string();
    let base = s.url("/api/v1/notifications");
    let row=send(s.client.post(&base).json(&json!({
        "name":"Batch","provider_type":"webhook","config":{"webhook_url":format!("{url}/events")},
        "quiet_hours_enabled":true,"quiet_hours_start":before,"quiet_hours_end":after,
        "daily_digest_enabled":true,"daily_digest_time":"13:15"
    })),200).await;
    let pid = row["id"].as_i64().unwrap();
    layercove_rs::network::test_scope(notifications::on_event(
        &s.app,
        &json!({"type":"print_complete","data":{"status":"failed","filename":"bad.3mf"}}),
    ))
    .await
    .unwrap();
    assert!(rx.try_recv().is_err());
    let digest = s.app.db.list("notification_digest_queue").await.unwrap();
    assert_eq!(digest.len(), 1);
    assert_eq!(digest[0]["event_type"], "print_failed");
    assert!(s.app.db.get("notification_providers", pid).await.unwrap()["last_success"].is_null());
    assert_eq!(
        send(s.client.get(format!("{base}/logs/stats")), 200).await["total"],
        0
    );
    s.app.db.insert("notification_logs",json!({"provider_id":pid,"title":"Old","message":"expired","success":false,"event_type":"test","created_at":chrono::Utc::now()-chrono::Duration::days(31)})).await.unwrap();
    s.app.db.insert("notification_logs",json!({"provider_id":pid,"title":"Fresh","message":"recent","success":false,"event_type":"test","error_message":"Error at http://host.example/path?token=hidden"})).await.unwrap();
    let result = send(
        s.client.delete(format!("{base}/logs?older_than_days=30")),
        200,
    )
    .await;
    assert_eq!(result["deleted"], 1);
    let rows = send(s.client.get(format!("{base}/logs?success=false")), 200).await;
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["title"], "Fresh");
    assert!(!rows.to_string().contains("hidden"));
    handle.abort();
}

#[tokio::test]
async fn print_start_uses_spoolman_assignments_and_only_reports_unassigned_slots() {
    let s = Server::start().await;
    let (tx, mut rx) = mpsc::channel(4);
    let (url, handle) = fake(Router::new().route(
        "/event",
        post(move |Json(body): Json<Value>| async move {
            tx.send(body).await.unwrap();
            "ok"
        }),
    ))
    .await;
    let printer = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Desk","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let pid = &printer["id"];
    s.app
        .db
        .insert(
            "spoolman_slot_assignments",
            json!({"printer_id":pid,"ams_id":0,"tray_id":1,"spoolman_spool_id":7}),
        )
        .await
        .unwrap();
    s.app.db.upsert("printer_snapshots",json!({"printer_id":pid}),json!({"updated_at":now(),"status":{"connected":true,"state":"RUNNING","ams":[{"id":0,"tray":[{"id":0,"tray_type":"PLA","tray_sub_brands":"PLA Basic"},{"id":1,"tray_type":"PETG"}]}]}})).await.unwrap();
    send(s.client.post(s.url("/api/v1/notifications")).json(&json!({"name":"Assignments","provider_type":"webhook","config":{"webhook_url":format!("{url}/event")},"on_print_missing_spool_assignment":true})),200).await;
    layercove_rs::network::test_scope(notifications::on_event(
        &s.app,
        &json!({"type":"print_start","printer_id":pid,"data":{"ams_mapping":[0,1,-1,0]}}),
    ))
    .await
    .unwrap();
    let payload = timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(payload["event"], "print_missing_spool_assignment");
    assert_eq!(payload["missing_slots"], "A1");
    assert_eq!(payload["missing_slot_details"], "- A1: PLA Basic");
    handle.abort();
}

#[tokio::test]
async fn failed_meter_reads_do_not_refresh_status() {
    let s = Server::start().await;
    let (url, handle) = fake(Router::new().route(
        "/down",
        get(|| async { axum::http::StatusCode::SERVICE_UNAVAILABLE }),
    ))
    .await;
    let base = s.url("/api/v1/smart-plugs");
    let plug=send(s.client.post(&base).json(&json!({"name":"Meter","plug_type":"rest","rest_on_url":format!("{url}/on"),"rest_power_url":format!("{url}/down"),"rest_power_path":"w"})),200).await;
    let one = format!("{base}/{}", plug["id"]);
    assert_eq!(
        send(s.client.get(format!("{one}/status")), 200).await["reachable"],
        false
    );
    assert_eq!(
        send(s.client.get(&one), 200).await["last_checked"],
        plug["last_checked"]
    );
    handle.abort();
}

#[tokio::test]
async fn opaque_rest_fields_are_masked_and_roundtrip_legacy_plaintext() {
    let s = Server::start().await;
    let base = s.url("/api/v1/smart-plugs");
    let raw = json!({"name":"Outlet","plug_type":"rest","rest_off_url":"http://127.0.0.1/a7b9","rest_off_body":"opaque-code"});
    let created = send(s.client.post(&base).json(&raw), 200).await;
    let id = created["id"].as_i64().unwrap();
    let one = format!("{base}/{id}");
    for key in ["rest_off_url", "rest_off_body"] {
        assert_eq!(created[key], "********");
        assert!(
            s.app.db.get("smart_plugs", id).await.unwrap()[key]
                .as_str()
                .unwrap()
                .starts_with("fernet:")
        );
    }
    s.app
        .db
        .update("smart_plugs", id, raw.clone())
        .await
        .unwrap();
    let legacy = send(s.client.get(&one), 200).await;
    assert_eq!(legacy["rest_off_url"], "********");
    assert_eq!(legacy["rest_off_body"], "********");
    let mut worker = s.app.clone();
    worker.shutdown = s.app.shutdown.child_token();
    let stop = worker.shutdown.clone();
    let task = tokio::spawn(layercove_rs::network::test_scope(notifications::worker(
        worker,
    )));
    timeout(Duration::from_secs(3), async {
        while s
            .app
            .db
            .list("notification_templates")
            .await
            .unwrap()
            .is_empty()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    stop.cancel();
    task.await.unwrap().unwrap();
    assert!(
        s.app.db.get("smart_plugs", id).await.unwrap()["rest_off_url"]
            .as_str()
            .unwrap()
            .starts_with("fernet:")
    );
    send(
        s.client
            .patch(&one)
            .json(&json!({"rest_off_url":"********","rest_off_body":"********"})),
        200,
    )
    .await;
    let row = s.app.db.get("smart_plugs", id).await.unwrap();
    for key in ["rest_off_url", "rest_off_body"] {
        assert_eq!(s.app.decrypt(row[key].as_str().unwrap()).unwrap(), raw[key]);
    }
}

#[tokio::test]
async fn reassigning_an_outlet_disarms_the_old_timer() {
    let s = Server::start().await;
    let base = s.url("/api/v1/smart-plugs");
    let printer = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Desk","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    for (kind, key, old, new) in [
        (
            "rest",
            "rest_off_url",
            "http://127.0.0.1/a",
            "http://127.0.0.1/b",
        ),
        ("homeassistant", "ha_entity_id", "switch.one", "switch.two"),
        ("tasmota", "ip_address", "127.0.0.1", "127.0.0.2"),
    ] {
        let plug = send(
            s.client.post(&base).json(
                &json!({"name":"Relay","printer_id":printer["id"],"plug_type":kind,(key):old}),
            ),
            200,
        )
        .await;
        let id = plug["id"].as_i64().unwrap();
        notifications::on_event(
            &s.app,
            &json!({"type":"queue_auto_off","printer_id":printer["id"]}),
        )
        .await
        .unwrap();
        let one = format!("{base}/{id}");
        send(s.client.patch(&one).json(&json!({"name":"Renamed"})), 200).await;
        assert_eq!(
            s.app.db.get("smart_plugs", id).await.unwrap()["auto_off_pending"],
            true
        );
        send(s.client.patch(&one).json(&json!({(key):new})), 200).await;
        assert_eq!(
            s.app.db.get("smart_plugs", id).await.unwrap()["auto_off_pending"],
            false
        );
        assert!(
            s.app
                .db
                .one("smart_plug_auto_off_timers", json!({"plug_id":id}))
                .await
                .unwrap()
                .is_none()
        );
    }
}

#[tokio::test]
async fn masked_smtp_password_is_bound_to_effective_port_and_security() {
    let s = Server::start().await;
    let base = s.url("/api/v1/notifications");
    let saved=send(s.client.post(&base).json(&json!({"name":"Mail","provider_type":"email","config":{"smtp_server":"localhost","password":"fixture"}})),200).await;
    let url = format!("{base}/{}", saved["id"]);
    for (port, security, status) in [
        ("587", "starttls", 200),
        ("587", "none", 422),
        ("25", "starttls", 422),
    ] {
        send(s.client.patch(&url).json(&json!({"config":{"smtp_server":"localhost","smtp_port":port,"security":security,"password":"********"}})),status).await;
    }
}

#[tokio::test]
async fn unassigned_job_only_reaches_global_providers() {
    let s = Server::start().await;
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Desk","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let (url, handle) = fake(Router::new().route("/", post(|| async { "ok" }))).await;
    for printer in [Value::Null, p["id"].clone()] {
        send(s.client.post(s.url("/api/v1/notifications")).json(&json!({"name":"Queue","provider_type":"webhook","config":{"webhook_url":url},"on_queue_job_waiting":true,"printer_id":printer})),200).await;
    }
    layercove_rs::network::test_scope(notifications::on_event(
        &s.app,
        &json!({"type":"queue_job_waiting","filename":"private.3mf"}),
    ))
    .await
    .unwrap();
    assert_eq!(s.app.db.list("notification_logs").await.unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn blocked_provider_cannot_delay_relay_automation_or_shutdown() {
    let s = Server::start().await;
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Desk","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(1);
    let (url, handle) = fake(Router::new().route(
        "/",
        post(move || async move {
            tx.send(()).await.unwrap();
            std::future::pending::<String>().await
        }),
    ))
    .await;
    send(s.client.post(s.url("/api/v1/notifications")).json(&json!({"name":"Slow","provider_type":"webhook","config":{"webhook_url":url},"on_print_failed":true})),200).await;
    let mut app = s.app.clone();
    app.shutdown = s.app.shutdown.child_token();
    let worker = tokio::spawn(layercove_rs::network::test_scope(notifications::worker(
        app.clone(),
    )));
    let relay = tokio::spawn(layercove_rs::network::test_scope(
        layercove_rs::events::deliver(app.clone()),
    ));
    app.publish(json!({"type":"print_failed"})).await.unwrap();
    timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    app.publish(json!({"type":"print_complete","printer_id":p["id"],"filename":"next.3mf"}))
        .await
        .unwrap();
    let result = timeout(Duration::from_secs(2), async {
        while app
            .db
            .one(
                "notification_state",
                json!({"key":format!("bed:{}",p["id"])}),
            )
            .await
            .unwrap()
            .is_none()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    app.shutdown.cancel();
    handle.abort();
    result.expect("relay blocked by provider");
    timeout(Duration::from_secs(2), async {
        worker.await.unwrap().unwrap();
        relay.await.unwrap().unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn history_and_statistics_skip_deserializing_off_page_message_bodies() {
    let s = Server::start().await;
    let base = s.url("/api/v1/notifications");
    let provider = send(
        s.client
            .post(&base)
            .json(&json!({"name":"Logs","provider_type":"webhook","config":{}})),
        200,
    )
    .await;
    let stamp = now();
    for title in ["Older", "Latest"] {
        s.app.db.insert("notification_logs",json!({"provider_id":provider["id"],"title":title,"message":"fixture","success":true,"event_type":"test","created_at":stamp})).await.unwrap();
    }
    if let layercove_rs::Db::Sqlite(pool) = &s.app.db {
        // SQLite refuses to build a JSON row for a binary legacy message.
        sqlx::query("UPDATE notification_logs SET message=x'80' WHERE title='Older'")
            .execute(pool)
            .await
            .unwrap();
    }
    assert_eq!(
        send(s.client.get(format!("{base}/logs?limit=1")), 200).await[0]["title"],
        "Latest"
    );
    assert_eq!(
        send(s.client.get(format!("{base}/logs/stats")), 200).await["by_provider"]["Logs"],
        2
    );
}

#[tokio::test]
async fn scoped_history_filters_before_pagination_and_grouping() {
    let s = Server::start().await;
    let base = s.url("/api/v1/notifications");
    let provider = send(
        s.client
            .post(&base)
            .json(&json!({"name":"Scoped","provider_type":"webhook","config":{}})),
        200,
    )
    .await;
    let printer = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Visible","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let id = printer["id"].as_i64().unwrap();
    let key = send(
        s.client
            .post(s.url("/api/v1/api-keys"))
            .json(&json!({"name":"reports","printer_ids":[id],"can_read_status":true})),
        200,
    )
    .await;
    let get = |path: &str| {
        s.client
            .get(format!("{base}/logs{path}"))
            .header("x-api-key", key["key"].as_str().unwrap())
    };
    let stamp = chrono::Utc::now();
    for (name, printer, days) in [
        ("Expired", Some(id), 10),
        ("First", Some(id), 0),
        ("Second", Some(id), 0),
        ("Hidden", None, 0),
    ] {
        s.app.db.insert("notification_logs",json!({"provider_id":provider["id"],"printer_id":printer,"title":name,"message":"fixture","success":name=="First","event_type":"test","created_at":stamp-chrono::Duration::days(days)})).await.unwrap();
    }
    assert_eq!(
        send(get("?limit=1&offset=1"), 200).await[0]["title"],
        "First"
    );
    assert_eq!(
        send(get("/stats"), 200).await,
        json!({"total":2,"success_count":1,"failure_count":1,"by_event_type":{"test":2},"by_provider":{"Scoped":2}})
    );
}
