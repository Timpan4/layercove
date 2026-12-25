use layercove_rs::{App, queue::worker, testing::Server};
use serde_json::{Value, json};
use std::io::Write;
use tokio::time::{Duration, timeout};

async fn post(s: &Server, url: &str, input: Value) -> Value {
    let resp = s
        .client
        .post(s.url(&format!("/api/v1/{url}")))
        .json(&input)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body = resp.text().await.unwrap();
    assert!(status.is_success(), "{url} {status} {body}");
    serde_json::from_str(&body).unwrap()
}

async fn get(s: &Server, url: &str) -> Value {
    s.client
        .get(s.url(&format!("/api/v1/{url}")))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn setup() -> (Server, Value) {
    let s = Server::start().await;
    let printer = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Test","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let path = s.app.data_dir.join("sample.3mf");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    zip.start_file(
        "Metadata/slice_info.config",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"<config><plate><metadata key="index" value="1"/><metadata key="prediction" value="60"/><filament id="1" type="PLA" used_g="27.5"/></plate><plate><metadata key="index" value="2"/><filament id="1" type="PETG" used_g="30"/></plate></config>"#).unwrap();
    for n in [1, 2] {
        zip.start_file(
            format!("Metadata/plate_{n}.gcode"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"; sliced plate\n").unwrap();
    }
    let size = zip.finish().unwrap().metadata().unwrap().len();
    let lib=s.app.db.insert("library_files",json!({"filename":"sample.3mf","file_path":"sample.3mf","file_type":"3mf","file_size":size,"file_metadata":{"print_name":"Gear","nozzle_diameter":0.4}})).await.unwrap();
    let input = json!({"printer_id":printer["id"],"library_file_id":lib["id"],"plate_id":1,"ams_mapping":[0]});
    (s, input)
}
async fn snapshot(a: &App, input: &Value, state: &str, correlation: &Value) {
    a.db.upsert("printer_snapshots",json!({"printer_id":input["printer_id"]}),json!({"status":{"connected":true,"state":state,"provider_correlation_id":correlation,"nozzles":[{"nozzle_diameter":"0.4"}],"ams":[{"id":0,"tray":[{"id":0,"tray_type":"PLA"}]}]},"updated_at":layercove_rs::now()})).await.unwrap();
}

#[tokio::test]
async fn quantity_position_batches_and_filters() {
    let (s, mut input) = setup().await;
    let first = post(&s, "queue", input.clone()).await;
    input["quantity"] = json!(2);
    input["manual_start"] = json!(true);
    input["insert_at_top"] = json!(true);
    input["status"] = json!("completed");
    input["created_by_id"] = json!(34);
    input["nozzle_mapping"] = json!([3, -1]);
    let second = post(&s, "queue/", input.clone()).await;
    let batch = second["batch_id"].as_i64().unwrap();
    let items = get(&s, "queue?status=pending").await;
    assert_eq!(items.as_array().unwrap().len(), 3);
    assert_eq!(items[0]["id"], second["id"]);
    assert_eq!(items[0]["created_by_id"], Value::Null);
    assert_eq!(items[0]["print_time_seconds"], 60);
    assert_eq!(items[1]["filament_used_grams"], 27.5);
    assert_eq!(items[1]["nozzle_mapping"], json!([3, -1]));
    assert_eq!(items[2]["id"], first["id"]);
    assert_eq!(items[2]["position"], 3);
    let dupe = json!({"items":[{"id":first["id"],"position":1},{"id":second["id"],"position":1}]});
    assert_eq!(
        s.client
            .post(s.url("/api/v1/queue/reorder"))
            .json(&dupe)
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    let resp = s
        .client
        .patch(s.url("/api/v1/queue/bulk"))
        .json(&json!({"item_ids":[first["id"],second["id"]],"timelapse":true}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(resp["updated_count"], 2);
    post(&s, &format!("queue/{}/cancel", second["id"]), json!({})).await;
    let counts = get(&s, &format!("queue/batches/{batch}")).await;
    assert_eq!(counts["pending_count"], 1);
    assert_eq!(counts["cancelled_count"], 1);
    let removed = post(&s, &format!("queue/batches/{batch}/ungroup"), json!({})).await;
    assert_eq!(removed["ungrouped_count"], 2);
    assert_eq!(get(&s, "queue/batches").await, json!([]));
}

#[tokio::test]
async fn confirmation_bound_to_file_and_selected_feed() {
    let (s, mut input) = setup().await;
    let check = post(&s, "queue/material-check", input.clone()).await;
    let key = check["confirmation_key"].as_str().unwrap();
    assert_eq!(key.len(), 64);
    input["material_confirmation"] = json!(key);
    let row = post(&s, "queue", input.clone()).await;
    assert_eq!(row["material_confirmation"], key);
    snapshot(&s.app, &input, "IDLE", &Value::Null).await;
    let mut wrong = input.clone();
    wrong["plate_id"] = json!(2);
    let check = post(&s, "queue/material-check", wrong).await;
    assert!(check["blocking"][0].as_str().unwrap().contains("PETG"));
    std::fs::write(s.app.data_dir.join("sample.3mf"), b"changed").unwrap();
    let stale = s
        .client
        .post(s.url("/api/v1/queue"))
        .json(&input)
        .send()
        .await
        .unwrap();
    assert_eq!(stale.status(), 409);
    assert_eq!(get(&s, "queue").await.as_array().unwrap().len(), 1);
}

async fn wait_for(app: &App, table: &str, fields: Value) -> Value {
    timeout(Duration::from_secs(10), async {
        loop {
            if let Some(row) = app.db.one(table, fields.clone()).await.unwrap() {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("missing {table} {fields}"))
}
fn start_worker(
    app: &App,
) -> (
    tokio_util::sync::CancellationToken,
    tokio::task::JoinHandle<()>,
) {
    let mut copy = app.clone();
    copy.shutdown = app.shutdown.child_token();
    (
        copy.shutdown.clone(),
        tokio::spawn(layercove_rs::network::test_scope(async move {
            worker(copy).await.unwrap()
        })),
    )
}
async fn stop_worker(
    (token, task): (
        tokio_util::sync::CancellationToken,
        tokio::task::JoinHandle<()>,
    ),
) {
    token.cancel();
    timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn restart_after_claim_reconciles_once_and_persists_plate_gate() {
    let (s, input) = setup().await;
    let app = &s.app;
    let printer = input["printer_id"].as_i64().unwrap();
    app.db
        .set_setting("require_plate_clear", "true")
        .await
        .unwrap();
    let spool = app
        .db
        .insert(
            "spool",
            json!({"material":"PLA","label_weight":1000,"weight_used":100}),
        )
        .await
        .unwrap();
    app.db
        .insert(
            "spool_assignment",
            json!({"spool_id":spool["id"],"printer_id":printer,"ams_id":0,"tray_id":0}),
        )
        .await
        .unwrap();
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let row = post(&s, "queue", input.clone()).await;
    let next = post(&s, "queue", input.clone()).await;
    let w1 = start_worker(app);
    let w2 = start_worker(app);
    let command = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    let identity = &command["payload"]["options"]["provider_correlation_id"];
    assert!(identity.is_string());
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"status":"printing","provider_correlation_id":identity}),
    )
    .await;
    stop_worker(w1).await;
    stop_worker(w2).await;
    app.db
        .update(
            "print_queue",
            next["id"].as_i64().unwrap(),
            json!({"waiting_reason":null}),
        )
        .await
        .unwrap();
    snapshot(app, &input, "FINISH", &json!("another-job")).await;
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":next["id"],"waiting_reason":"Waiting for the current queued job to finish."}),
    )
    .await;
    assert!(app.db.list("print_log_entries").await.unwrap().is_empty());
    snapshot(app, &input, "RUNNING", identity).await;
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"start_reconcile_after":null}),
    )
    .await;
    stop_worker(w).await;
    snapshot(app, &input, "FINISH", identity).await;
    let w = start_worker(app);
    let other = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"status":"completed"}),
    )
    .await;
    assert_eq!(
        app.db.get("printers", printer).await.unwrap()["awaiting_plate_clear"],
        true
    );
    assert_eq!(
        app.db
            .get("library_files", input["library_file_id"].as_i64().unwrap())
            .await
            .unwrap()["print_count"],
        1
    );
    assert_eq!(app.db.list("device_commands").await.unwrap().len(), 1);
    let log = get(&s, "print-log?search=gear&status=completed&limit=1").await;
    assert_eq!(log["total"], 1);
    assert!(log["items"][0]["archive_id"].is_number());
    wait_for(
        app,
        "print_queue",
        json!({"id":next["id"],"waiting_reason":"Waiting for build plate clearance."}),
    )
    .await;
    stop_worker(w).await;
    stop_worker(other).await;
    assert_eq!(app.db.list("print_log_entries").await.unwrap().len(), 1);
    let events = app.db.list("app_events").await.unwrap();
    for kind in ["print_start", "print_complete"] {
        assert_eq!(
            events.iter().filter(|e| e["event"]["type"] == kind).count(),
            1,
            "{kind}"
        );
    }
    let usage = app.db.list("spool_usage_history").await.unwrap();
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0]["weight_used"], 27.5);
    assert_eq!(
        app.db
            .get("spool", spool["id"].as_i64().unwrap())
            .await
            .unwrap()["weight_used"],
        127.5
    );
    assert_eq!(
        app.db
            .get("print_queue", next["id"].as_i64().unwrap())
            .await
            .unwrap()["status"],
        "pending"
    );
    let clear = s
        .client
        .delete(s.url("/api/v1/print-log/"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(clear["deleted"], 1);
    assert_eq!(app.db.list("print_archives").await.unwrap().len(), 1);
}

#[tokio::test]
async fn resume_rechecks_weight_and_manual_override() {
    let (s, mut input) = setup().await;
    let app = &s.app;
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let spool = app
        .db
        .insert(
            "spool",
            json!({"material":"PLA","label_weight":100,"weight_used":90}),
        )
        .await
        .unwrap();
    app.db
        .insert(
            "spool_assignment",
            json!({"spool_id":spool["id"],"printer_id":input["printer_id"],"ams_id":0,"tray_id":0}),
        )
        .await
        .unwrap();
    app.db.insert("print_queue",json!({"printer_id":input["printer_id"],"status":"failed","completed_at":layercove_rs::now()})).await.unwrap();
    input["require_previous_success"] = json!(true);
    let row = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"status":"skipped"}),
    )
    .await;
    let resume = post(
        &s,
        &format!("queue/printer/{}/resume", input["printer_id"]),
        json!({}),
    )
    .await;
    assert_eq!(resume, json!({"acknowledged":1,"restored":1}));
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"filament_short":true,"manual_start":true}),
    )
    .await;
    assert!(app.db.list("device_commands").await.unwrap().is_empty());
    let start = format!("queue/{}/start", row["id"]);
    let resp = s
        .client
        .post(s.url(&format!("/api/v1/{start}")))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 409);
    let body = resp.json::<Value>().await.unwrap();
    assert_eq!(body["detail"]["deficit"][0]["remaining_grams"], 10.0);
    post(&s, &format!("{start}?skip_filament_check=true"), json!({})).await;
    wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    stop_worker(w).await;
}

#[tokio::test]
async fn stale_or_unrelated_snapshot_cannot_deliver_a_stop() {
    let (s, input) = setup().await;
    let app = &s.app;
    let row=app.db.insert("print_queue",json!({
        "printer_id":input["printer_id"],"library_file_id":input["library_file_id"],"status":"printing",
        "started_at":layercove_rs::now(),"provider_correlation_id":"trusted","provider_job_id":"job-1"
    })).await.unwrap();
    let stop = format!("queue/{}/stop", row["id"]);
    post(&s, &stop, json!({})).await;
    post(&s, &stop, json!({})).await;
    let waiting = post(&s, "queue", input.clone()).await;
    snapshot(app, &input, "RUNNING", &json!("another")).await;
    let w = start_worker(app);
    wait_for(app,"print_queue",json!({"id":waiting["id"],"waiting_reason":"Waiting for the current queued job to finish."})).await;
    stop_worker(w).await;
    assert_eq!(
        app.db.list("device_commands").await.unwrap(),
        Vec::<Value>::new()
    );
    app.db
        .update(
            "print_queue",
            waiting["id"].as_i64().unwrap(),
            json!({"waiting_reason":null}),
        )
        .await
        .unwrap();
    app.db.upsert("printer_snapshots",json!({"printer_id":input["printer_id"]}),json!({"status":{"connected":true,"state":"RUNNING","provider_job_id":"job-1","provider_correlation_id":"trusted"},"updated_at":"2020-01-01T10:04:32Z"})).await.unwrap();
    let w = start_worker(app);
    wait_for(app,"print_queue",json!({"id":waiting["id"],"waiting_reason":"Waiting for the current queued job to finish."})).await;
    stop_worker(w).await;
    assert!(app.db.list("device_commands").await.unwrap().is_empty());
    assert_eq!(
        app.db
            .get("print_queue", row["id"].as_i64().unwrap())
            .await
            .unwrap()["cancel_dispatched_at"],
        Value::Null
    );
    app.db.upsert("printer_snapshots",json!({"printer_id":input["printer_id"]}),json!({"status":{"connected":true,"state":"RUNNING","provider_job_id":"job-1","provider_correlation_id":"trusted"},"updated_at":layercove_rs::now()})).await.unwrap();
    let w = start_worker(app);
    let w2 = start_worker(app);
    let cmd = wait_for(app, "device_commands", json!({"operation":"print/stop"})).await;
    assert_eq!(cmd["payload"]["queue_item_id"], row["id"]);
    stop_worker(w).await;
    stop_worker(w2).await;
    snapshot(app, &input, "FAILED", &json!("trusted")).await;
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"status":"cancelled"}),
    )
    .await;
    stop_worker(w).await;
    assert_eq!(app.db.list("device_commands").await.unwrap().len(), 1);
    let log = get(&s, "print-log?status=cancelled").await;
    assert_eq!(log["total"], 1);
    assert_eq!(
        app.db
            .get("library_files", input["library_file_id"].as_i64().unwrap())
            .await
            .unwrap()["print_count"],
        0
    );
}

#[tokio::test]
async fn job_selection_skips_manual_future_and_wrong_location() {
    let (s, mut input) = setup().await;
    let app = &s.app;
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let printer = input["printer_id"].as_i64().unwrap();
    let mut manual = input.clone();
    manual["manual_start"] = json!(true);
    let mut future = input.clone();
    future["scheduled_time"] = json!("2100-01-01T10:00:00Z");
    let manual = post(&s, "queue", manual).await;
    let future = post(&s, "queue", future).await;
    input["printer_id"] = Value::Null;
    input["target_model"] = json!("Bambu Lab X1 Carbon");
    input["target_location"] = json!("Workshop");
    input["ams_mapping"] = Value::Null;
    let rejected = s
        .client
        .post(s.url("/api/v1/queue"))
        .json(&input)
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), 400);
    app.db
        .update("printers", printer, json!({"location":"Workshop"}))
        .await
        .unwrap();
    let eligible = post(&s, "queue", input).await;
    app.db
        .update("printers", printer, json!({"location":"Elsewhere"}))
        .await
        .unwrap();
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":eligible["id"],"waiting_reason":"No active matching printers configured"}),
    )
    .await;
    assert!(app.db.list("device_commands").await.unwrap().is_empty());
    app.db
        .update("printers", printer, json!({"location":"Workshop"}))
        .await
        .unwrap();
    let cmd = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    stop_worker(w).await;
    assert_eq!(cmd["payload"]["options"]["id"], eligible["id"]);
    assert_eq!(cmd["printer_id"], printer);
    let rows = get(&s, "queue?status=pending").await;
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[0]["id"], manual["id"]);
    assert_eq!(rows[1]["id"], future["id"]);
}

#[tokio::test]
async fn queue_create_does_not_grant_cleanup_or_another_printer() {
    let (s, mut input) = setup().await;
    let mut actor = layercove_rs::Actor {
        user_id: None,
        username: None,
        is_admin: false,
        api_key_id: Some(1),
        auth_enabled: true,
        printer_ids: Some(vec![input["printer_id"].as_i64().unwrap()]),
        permissions: ["queue:create", "library:read_all"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
    };
    input["cleanup_library_after_dispatch"] = json!(true);
    let denied = layercove_rs::queue::enqueue(&s.app, &actor, input.clone())
        .await
        .unwrap_err();
    assert_eq!(denied.status, 403);
    input["cleanup_library_after_dispatch"] = json!(false);
    actor.printer_ids = Some(vec![]);
    let denied = layercove_rs::queue::enqueue(&s.app, &actor, input.clone())
        .await
        .unwrap_err();
    assert_eq!(denied.status, 403);
    assert!(s.app.db.list("print_queue").await.unwrap().is_empty());
    actor.printer_ids = None;
    let row = layercove_rs::queue::enqueue(&s.app, &actor, input)
        .await
        .unwrap();
    assert_eq!(row["status"], "pending");
}

#[tokio::test]
async fn offline_wake_is_opt_in_nonblocking_and_durable_until_fresh_status() {
    let (s, input) = setup().await;
    let app = &s.app;
    let pid = input["printer_id"].as_i64().unwrap();
    let mut plugs = Plugs::start().await;
    plugs.add(app, pid, "disabled", false, true).await;
    plugs.add(app, pid, "manual", true, false).await;
    plugs.add(app, pid, "main", true, true).await;
    plugs.add(app, pid, "filter", true, true).await;
    let row = post(&s, "queue", input.clone()).await;
    let follower = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    let replica = start_worker(app);
    let probe = plugs.request("GET /main/status").await;

    // Keep the first device's HTTP request open across a scheduler tick.
    let other = app
        .db
        .insert(
            "printers",
            json!({"name":"Other","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    let mut second = input.clone();
    second["printer_id"] = other["id"].clone();
    snapshot(app, &second, "IDLE", &Value::Null).await;
    post(&s, "queue", second).await;
    let first = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    assert_eq!(first["printer_id"], other["id"]);
    probe.send("OFF").unwrap();
    plugs.request("POST /main/on").await.send("ok").unwrap();
    wait_for(app, "smart_plugs", json!({"name":"main","last_state":"ON"})).await;
    // The outlet state becomes visible before the wake task commits its
    // confirmation. Restart only after that task relinquishes this printer.
    drop(
        timeout(Duration::from_secs(10), app.printer_interlock(pid))
            .await
            .expect("primary wake did not finish"),
    );
    app.db
        .update(
            "print_queue",
            follower["id"].as_i64().unwrap(),
            json!({"waiting_reason":null}),
        )
        .await
        .unwrap();
    wait_for(
        app,
        "print_queue",
        json!({"id":follower["id"],"waiting_reason":"Waiting for the current queued job to finish."}),
    )
    .await;
    stop_worker(w).await;
    stop_worker(replica).await;

    let pending = app
        .db
        .get("print_queue", row["id"].as_i64().unwrap())
        .await
        .unwrap();
    assert_eq!(pending["status"], "pending");
    assert!(pending["provider_correlation_id"].is_null());
    assert!(pending["archive_id"].is_null());
    // Restart with no telemetry at all. A second tick must still respect the
    // persisted wake attempt even though the plug fixture has no cached state.
    let w = start_worker(app);
    let after_restart = post(&s, "queue", input.clone()).await;
    wait_for(
        app,
        "print_queue",
        json!({"id":after_restart["id"],"waiting_reason":"Waiting for the current queued job to finish."}),
    )
    .await;
    stop_worker(w).await;
    assert!(plugs.requests.try_recv().is_err());
    snapshot(app, &input, "IDLE", &Value::Null).await;
    app.db
        .update_where(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"updated_at":chrono::Utc::now()-chrono::Duration::minutes(10)}),
        )
        .await
        .unwrap();
    app.db
        .update(
            "print_queue",
            row["id"].as_i64().unwrap(),
            json!({"waiting_reason":null}),
        )
        .await
        .unwrap();
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"waiting_reason":"Printer is offline. Waiting for connection."}),
    )
    .await;
    assert!(plugs.requests.try_recv().is_err());
    assert_eq!(app.db.list("device_commands").await.unwrap().len(), 1);

    snapshot(app, &input, "RUNNING", &json!("another-job")).await;
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"waiting_reason":"Waiting for printer readiness. Check printer controls."}),
    )
    .await;
    assert!(plugs.requests.try_recv().is_err());
    snapshot(app, &input, "IDLE", &Value::Null).await;
    plugs
        .request("GET /filter/status")
        .await
        .send("OFF")
        .unwrap();
    plugs.request("POST /filter/on").await.send("ok").unwrap();
    let cmd = wait_for(
        app,
        "device_commands",
        json!({"printer_id":pid,"operation":"dispatch"}),
    )
    .await;
    assert_eq!(cmd["payload"]["options"]["id"], row["id"]);
    stop_worker(w).await;
    assert!(plugs.requests.try_recv().is_err());
    assert_eq!(app.db.list("device_commands").await.unwrap().len(), 2);
}

#[tokio::test]
async fn wake_requires_a_due_assigned_job_with_an_available_source() {
    let (s, input) = setup().await;
    let app = &s.app;
    let pid = input["printer_id"].as_i64().unwrap();
    let mut plugs = Plugs::start().await;
    plugs.add(app, pid, "main", true, true).await;
    let mut manual = input.clone();
    manual["manual_start"] = json!(true);
    post(&s, "queue", manual).await;
    let mut future = input.clone();
    future["scheduled_time"] = json!("2100-01-01T10:00:00Z");
    post(&s, "queue", future).await;
    post(
        &s,
        "queue",
        json!({"target_model":"X1C","library_file_id":input["library_file_id"]}),
    )
    .await;
    let missing = app.db.insert("library_files",json!({"filename":"missing.3mf","file_path":"missing.3mf","file_type":"3mf","file_size":128})).await.unwrap();
    let blocked = post(
        &s,
        "queue",
        json!({"printer_id":pid,"library_file_id":missing["id"]}),
    )
    .await;
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":blocked["id"],"waiting_reason":"Printer is offline. Waiting for connection."}),
    )
    .await;
    let other = app
        .db
        .insert(
            "printers",
            json!({"name":"Other","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap();
    plugs
        .add(app, other["id"].as_i64().unwrap(), "other", true, true)
        .await;
    let mut eligible = input;
    eligible["printer_id"] = other["id"].clone();
    post(&s, "queue", eligible).await;
    plugs.request("GET /other/status").await.send("ON").unwrap();
    stop_worker(w).await;
    assert!(plugs.requests.try_recv().is_err());
}

#[tokio::test]
async fn unverified_power_does_not_authorize_accessories_on_manual_reconnect() {
    for reading in ["unknown", "OFF"] {
        let (s, input) = setup().await;
        let app = &s.app;
        let pid = input["printer_id"].as_i64().unwrap();
        let mut plugs = Plugs::start().await;
        plugs.add(app, pid, "main", true, true).await;
        plugs.add(app, pid, "filter", true, true).await;
        let job = post(&s, "queue", input.clone()).await;
        let w = start_worker(app);
        plugs
            .request("GET /main/status")
            .await
            .send(reading)
            .unwrap();
        if reading == "OFF" {
            plugs.request("POST /main/on").await.send("reject").unwrap();
        }
        snapshot(app, &input, "IDLE", &Value::Null).await;
        tokio::select! {
            cmd = wait_for(app, "device_commands", json!({"operation":"dispatch"})) => {
                assert_eq!(cmd["payload"]["options"]["id"],job["id"]);
            }
            Some((request,_)) = plugs.requests.recv() => panic!("unexpected plug request {request}"),
        }
        stop_worker(w).await;
    }
}

#[tokio::test]
async fn cancelled_queue_item_cannot_switch_a_plug_after_an_inflight_status_check() {
    let (s, input) = setup().await;
    let app = &s.app;
    let pid = input["printer_id"].as_i64().unwrap();
    let mut plugs = Plugs::start().await;
    plugs.add(app, pid, "main", true, true).await;
    let first = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    let probe = plugs.request("GET /main/status").await;
    post(&s, &format!("queue/{}/cancel", first["id"]), json!({})).await;
    probe.send("OFF").unwrap();
    let next = post(&s, "queue", input.clone()).await;
    plugs.request("GET /main/status").await.send("ON").unwrap();
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let cmd = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    assert_eq!(cmd["payload"]["options"]["id"], next["id"]);
    stop_worker(w).await;
    assert!(plugs.requests.try_recv().is_err());
}

struct Plugs {
    base: String,
    requests: tokio::sync::mpsc::Receiver<(String, tokio::sync::oneshot::Sender<&'static str>)>,
    _tasks: tokio::task::JoinSet<()>,
}

impl Plugs {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, requests) = tokio::sync::mpsc::channel(8);
        let router = axum::Router::new().fallback(
            move |method: axum::http::Method, uri: axum::http::Uri| async move {
                let (reply, rx) = tokio::sync::oneshot::channel();
                tx.send((format!("{method} {uri}"), reply)).await.unwrap();
                let body = rx.await.unwrap();
                let code = if body == "reject" {
                    axum::http::StatusCode::SERVICE_UNAVAILABLE
                } else {
                    axum::http::StatusCode::OK
                };
                (code, body)
            },
        );
        let mut tasks = tokio::task::JoinSet::new();
        tasks.spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            base,
            requests,
            _tasks: tasks,
        }
    }

    async fn add(&self, app: &App, pid: i64, name: &str, enabled: bool, auto_on: bool) {
        app.db
            .insert(
                "smart_plugs",
                json!({"name":name,"printer_id":pid,"plug_type":"rest",
             "enabled":enabled,"auto_on":auto_on,
             "rest_status_url":format!("{}/{name}/status",self.base),
             "rest_on_url":format!("{}/{name}/on",self.base)}),
            )
            .await
            .unwrap();
    }

    async fn request(&mut self, expected: &str) -> tokio::sync::oneshot::Sender<&'static str> {
        let (request, reply) = timeout(Duration::from_secs(5), self.requests.recv())
            .await
            .unwrap_or_else(|_| panic!("missing plug request {expected}"))
            .unwrap();
        assert_eq!(request, expected);
        reply
    }
}

#[tokio::test]
async fn preheat_selects_the_supported_airduct_before_chamber_heat() {
    for (model, heater, target, current, expected) in [
        ("H2D Pro", true, 45, 0, Some("heating")),
        ("N7", false, 40, 0, Some("heating")),
        ("P2S", false, 0, 1, Some("cooling")),
        ("O1C2", true, 45, 1, None),
        ("X1E", true, 45, 0, None),
    ] {
        let (s, mut input) = setup().await;
        let app = &s.app;
        let pid = input["printer_id"].as_i64().unwrap();
        app.db
            .update("printers", pid, json!({"model":model}))
            .await
            .unwrap();
        app.db
            .update(
                "library_files",
                input["library_file_id"].as_i64().unwrap(),
                json!({"file_metadata":{"bed_temperature":55,"nozzle_diameter":0.4}}),
            )
            .await
            .unwrap();
        app.db
            .set_setting("preheat_soak_seconds", "0")
            .await
            .unwrap();
        snapshot(app, &input, "IDLE", &Value::Null).await;
        input["preheat_override"] = json!("on");
        input["preheat_chamber_target_override"] = json!(target);
        post(&s, "queue", input).await;
        let w = start_worker(app);
        let bed = wait_for(app, "device_commands", json!({"status":"pending"})).await;
        assert_eq!(bed["operation"], "temperature/bed");
        // The printer can report its current flap position while the bed command is in flight.
        let mut status = app.status(pid).await.unwrap();
        status["airduct_mode"] = json!(current);
        status["supports_chamber_heater"] = json!(heater);
        status["temperatures"] = json!({"bed":54.5,"chamber":f64::from(target)+0.25});
        app.db
            .upsert(
                "printer_snapshots",
                json!({"printer_id":pid}),
                json!({"status":status,"updated_at":layercove_rs::now()}),
            )
            .await
            .unwrap();
        let mut command = bed;
        let mut sequence = vec![];
        if let Some(mode) = expected {
            sequence.push(("airduct-mode", json!({"mode":mode})));
        }
        if heater && target > 0 {
            sequence.push(("temperature/chamber", json!({"target":target})));
        }
        sequence.push(("dispatch", Value::Null));
        for (operation, payload) in sequence {
            app.db
                .update(
                    "device_commands",
                    command["id"].as_i64().unwrap(),
                    json!({"status":"completed","result":{}}),
                )
                .await
                .unwrap();
            command = wait_for(app, "device_commands", json!({"status":"pending"})).await;
            assert_eq!(command["operation"], operation, "{model}");
            if !payload.is_null() {
                assert_eq!(command["payload"], payload, "{model}");
            }
        }
        stop_worker(w).await;
    }
}

#[tokio::test]
async fn interrupted_preheat_does_not_replay_or_start_a_job() {
    let (s, mut input) = setup().await;
    let app = &s.app;
    let lid = input["library_file_id"].as_i64().unwrap();
    app.db
        .update(
            "library_files",
            lid,
            json!({"file_metadata":{"bed_temperature":55,"nozzle_diameter":0.4}}),
        )
        .await
        .unwrap();
    snapshot(app, &input, "IDLE", &Value::Null).await;
    input["preheat_override"] = json!("on");
    input["cleanup_library_after_dispatch"] = json!(true);
    let row = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    let cmd = wait_for(
        app,
        "device_commands",
        json!({"operation":"temperature/bed"}),
    )
    .await;
    assert_eq!(cmd["payload"]["target"], 55);
    stop_worker(w).await;
    assert!(app.db.get("library_files", lid).await.is_ok());
    input["cleanup_library_after_dispatch"] = json!(false);
    input["preheat_override"] = json!("off");
    input["require_previous_success"] = json!(false);
    let next = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":next["id"],"waiting_reason":"Waiting for the current queued job to finish."}),
    )
    .await;
    app.db
        .update(
            "device_commands",
            cmd["id"].as_i64().unwrap(),
            json!({"status":"completed","result":{}}),
        )
        .await
        .unwrap();
    app.db
        .update(
            "print_queue",
            row["id"].as_i64().unwrap(),
            json!({"start_reconcile_after":"2020-01-01T00:00:00Z"}),
        )
        .await
        .unwrap();
    snapshot(app, &input, "IDLE", &Value::Null).await;
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"status":"failed"}),
    )
    .await;
    let dispatch = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    stop_worker(w).await;
    assert_eq!(dispatch["payload"]["options"]["id"], next["id"]);
    assert_eq!(app.db.list("device_commands").await.unwrap().len(), 2);
}

#[tokio::test]
async fn injection_is_plate_specific_and_preserves_input() {
    use std::io::Read;
    let (s, mut input) = setup().await;
    let app = &s.app;
    let original = app.data_dir.join("sample.3mf");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&original).unwrap());
    for (name, data) in [
        (
            "Metadata/slice_info.config",
            "<config><plate><metadata key=\"index\" value=\"1\"/><filament id=\"1\" type=\"PLA\" used_g=\"3\"/></plate></config>",
        ),
        (
            "Metadata/plate_1.gcode",
            "; HEADER_BLOCK_START\n; max_z_height: 9.5\n; HEADER_BLOCK_END\n; MACHINE_START_GCODE_END\n; EXECUTABLE_BLOCK_END\n",
        ),
        ("Metadata/plate_1.gcode.md5", "OLD"),
        ("Metadata/plate_2.gcode", "unchanged"),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let before = std::fs::read(&original).unwrap();
    app.db
        .set_setting(
            "gcode_snippets",
            &json!({"X1C":{"start_gcode":"; begin {max_layer_z}","end_gcode":"; done"}})
                .to_string(),
        )
        .await
        .unwrap();
    snapshot(app, &input, "IDLE", &Value::Null).await;
    input["gcode_injection"] = json!(true);
    post(&s, "queue", input).await;
    let w = start_worker(app);
    let cmd = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    let staged = app
        .file(cmd["payload"]["file_path"].as_str().unwrap())
        .unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&staged).unwrap()).unwrap();
    let mut part = |name: &str| {
        let mut buf = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut buf).unwrap();
        buf
    };
    let body = part("Metadata/plate_1.gcode");
    assert!(body.contains("; begin 9.5\n; MACHINE_START_GCODE_END"));
    assert!(body.contains("; done\n; EXECUTABLE_BLOCK_END"));
    assert_eq!(part("Metadata/plate_2.gcode"), "unchanged");
    assert_eq!(
        part("Metadata/plate_1.gcode.md5"),
        hex::encode_upper(
            openssl::hash::hash(openssl::hash::MessageDigest::md5(), body.as_bytes()).unwrap()
        )
    );
    assert_eq!(std::fs::read(original).unwrap(), before);
    stop_worker(w).await;
}

#[tokio::test]
async fn scheduled_drying_is_latched_across_worker_restarts() {
    let (s, mut input) = setup().await;
    let app = &s.app;
    let pid = input["printer_id"].as_i64().unwrap();
    app.db
        .set_setting("queue_drying_enabled", "true")
        .await
        .unwrap();
    app.db.upsert("printer_snapshots",json!({"printer_id":pid}),json!({"status":{"connected":true,"state":"IDLE","supports_drying":true,
        "ams":[{"module_type":"n3s","id":0,"humidity":75,"dry_time":0,"tray":[{"id":0,"tray_type":"PLA"},{"id":1,"tray_type":"ABS"}]}]},"updated_at":layercove_rs::now()})).await.unwrap();
    input["scheduled_time"] = json!("2100-01-01T10:00:00Z");
    post(&s, "queue", input).await;
    let w = start_worker(app);
    let command = wait_for(app, "device_commands", json!({"operation":"drying/start"})).await;
    assert_eq!(command["payload"]["temp"], 45);
    assert_eq!(command["payload"]["duration"], 12);
    stop_worker(w).await;
    let other = app
        .db
        .insert("printers", json!({"name":"Other"}))
        .await
        .unwrap();
    let idle = app
        .db
        .insert(
            "print_queue",
            json!({"printer_id":other["id"],"status":"pending"}),
        )
        .await
        .unwrap();
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":idle["id"],"waiting_reason":"Printer is offline. Waiting for connection."}),
    )
    .await;
    stop_worker(w).await;
    assert_eq!(app.db.list("device_commands").await.unwrap().len(), 1);
}

#[tokio::test]
async fn log_filters_thumbnails_and_validation_are_independent_of_archives() {
    let (s, input) = setup().await;
    let thumb = b"local test thumbnail";
    std::fs::write(s.app.data_dir.join("thumb.png"), thumb).unwrap();
    let archive = s
        .app
        .db
        .insert(
            "print_archives",
            json!({"filename":"test.3mf","file_path":"sample.3mf","file_size":10}),
        )
        .await
        .unwrap();
    for (name, date) in [
        ("Pawl", "2026-02-02"),
        ("Wheel", "2026-03-05"),
        ("Wheel 2", "2026-03-10"),
    ] {
        s.app.db.insert("print_log_entries",json!({"print_name":name,"archive_id":archive["id"],"printer_id":input["printer_id"],"created_by_username":"alex","status":"failed","thumbnail_path":"thumb.png","created_at":format!("{date}T10:00:00Z")})).await.unwrap();
    }
    let log=get(&s,"print-log?search=WHEEL&status=failed&date_from=2026-03-01&created_by_username=alex&limit=1&offset=1").await;
    assert_eq!(log["total"], 2);
    assert_eq!(log["items"][0]["print_name"], "Wheel");
    let id = log["items"][0]["id"].as_i64().unwrap();
    let path = s.url(&format!("/api/v1/print-log/{id}"));
    let image = s
        .client
        .get(format!("{path}/thumbnail"))
        .send()
        .await
        .unwrap();
    assert_eq!(image.headers()["cache-control"], "private, no-store");
    assert_eq!(image.bytes().await.unwrap().as_ref(), thumb);
    let invalid = s
        .client
        .patch(&path)
        .json(&json!({"failure_reason":"invalid","status":"completed"}))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 400);
    assert_eq!(
        s.app.db.get("print_log_entries", id).await.unwrap()["status"],
        "failed"
    );
    let edited = s
        .client
        .patch(&path)
        .json(&json!({"failure_reason":"warping","created_by_username":"wrong"}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(edited["created_by_username"], "alex");
    assert_eq!(edited["failure_reason"], "warping");
    s.client
        .delete(&path)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(get(&s, "print-log").await["total"], 2);
    assert_eq!(s.app.db.list("print_archives").await.unwrap().len(), 1);
}

#[tokio::test]
async fn uncertain_moonraker_start_binds_history_id_without_resubmitting() {
    let s = Server::start().await;
    let app = &s.app;
    let printer = app
        .db
        .insert(
            "printers",
            json!({"name":"Local Klipper","provider":"moonraker"}),
        )
        .await
        .unwrap();
    let pid = printer["id"].as_i64().unwrap();
    std::fs::write(app.data_dir.join("gear.gcode"), b"; test\n").unwrap();
    let source=app.db.insert("library_files",json!({"filename":"gear.gcode","file_path":"gear.gcode","file_type":"gcode","file_size":7,"file_metadata":{"destination_artifact_kind":"klipper_gcode"}})).await.unwrap();
    let mut input = json!({"printer_id":pid,"library_file_id":source["id"]});
    snapshot(app, &input, "idle", &Value::Null).await;
    let check = post(&s, "queue/material-check", input.clone()).await;
    input["material_confirmation"] = check["confirmation_key"].clone();
    assert!(input["material_confirmation"].is_string());
    let row = post(&s, "queue", input).await;
    let worker = start_worker(app);
    let command = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    let correlation = &command["payload"]["options"]["provider_correlation_id"];
    let job = format!("layercove/{}/gear.gcode", correlation.as_str().unwrap());
    app.db.update("device_commands",command["id"].as_i64().unwrap(),json!({"status":"completed","result":{
        "success":false,"started":false,"uncertain":true,"provider_job_id":job,"provider_correlation_id":correlation
    }})).await.unwrap();
    let waiting = wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"provider_job_id":job}),
    )
    .await;
    assert_eq!(waiting["status"], "printing");
    assert!(waiting["error_message"].is_string());
    stop_worker(worker).await;
    let status = json!({"connected":true,"state":"printing","filename":job,"provider_job_id":"history-id","provider_correlation_id":correlation});
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":status,"updated_at":layercove_rs::now()}),
        )
        .await
        .unwrap();
    let worker = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"provider_job_id":"history-id","start_reconcile_after":null}),
    )
    .await;
    let mut terminal = status;
    terminal["state"] = json!("completed");
    terminal["elapsed_time"] = json!(180);
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":terminal,"updated_at":layercove_rs::now()}),
        )
        .await
        .unwrap();
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"status":"completed"}),
    )
    .await;
    stop_worker(worker).await;
    assert_eq!(app.db.list("device_commands").await.unwrap().len(), 1);
    let history = app.db.list("print_log_entries").await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["duration_seconds"], 180);
    assert_eq!(
        app.db.get("printers", pid).await.unwrap()["runtime_seconds"],
        180
    );
}

#[tokio::test]
async fn elapsed_deadline_waits_for_fresh_idle_and_fails_once() {
    let (s, input) = setup().await;
    let app = &s.app;
    let pid = input["printer_id"].as_i64().unwrap();
    let row=app.db.insert("print_queue",json!({"status":"printing","printer_id":pid,"started_at":"2020-01-01T10:00:00Z",
        "provider_correlation_id":"lost","library_file_id":input["library_file_id"],"start_reconcile_after":"2020-01-01T10:04:30Z"})).await.unwrap();
    let next = post(&s, "queue", input.clone()).await;
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":{"connected":true,"state":"IDLE"},"updated_at":"2020-01-01T10:04:32Z"}),
        )
        .await
        .unwrap();
    let worker = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":next["id"],"waiting_reason":"Waiting for the current queued job to finish."}),
    )
    .await;
    assert_eq!(
        app.db
            .get("print_queue", row["id"].as_i64().unwrap())
            .await
            .unwrap()["status"],
        "printing"
    );
    snapshot(app, &input, "IDLE", &Value::Null).await;
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"status":"failed"}),
    )
    .await;
    stop_worker(worker).await;
    assert!(app.db.list("device_commands").await.unwrap().is_empty());
    assert_eq!(app.db.list("print_log_entries").await.unwrap().len(), 1);
}

#[tokio::test]
async fn transient_library_cleanup_only_after_matching_start() {
    let (s, mut input) = setup().await;
    let app = &s.app;
    let files = app.data_dir.join("archive/library/files");
    let thumbnails = app.data_dir.join("archive/library/thumbnails");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::create_dir_all(&thumbnails).unwrap();
    let source = files.join("transient.3mf");
    let thumbnail = thumbnails.join("preview.png");
    let data = std::fs::read(app.data_dir.join("sample.3mf")).unwrap();
    std::fs::write(&source, &data).unwrap();
    std::fs::write(&thumbnail, b"thumbnail").unwrap();
    let lid = input["library_file_id"].as_i64().unwrap();
    app.db
        .update(
            "library_files",
            lid,
            json!({"file_path":"archive/library/files/transient.3mf","thumbnail_path":thumbnail}),
        )
        .await
        .unwrap();
    input["cleanup_library_after_dispatch"] = json!(true);
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let row = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    let command = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    stop_worker(w).await;
    assert!(source.exists() && thumbnail.exists());
    assert!(app.db.get("library_files", lid).await.is_ok());
    snapshot(
        app,
        &input,
        "RUNNING",
        &command["payload"]["options"]["provider_correlation_id"],
    )
    .await;
    let w = start_worker(app);
    wait_for(
        app,
        "print_queue",
        json!({"id":row["id"],"library_file_id":null,"start_reconcile_after":null}),
    )
    .await;
    stop_worker(w).await;
    assert!(!source.exists());
    assert!(!thumbnail.exists());
    assert!(
        app.db
            .one("library_files", json!({"id":lid}))
            .await
            .unwrap()
            .is_none()
    );
    let archive = app
        .db
        .get(
            "print_archives",
            command["payload"]["options"]["archive_id"]
                .as_i64()
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(app.file(archive["file_path"].as_str().unwrap()).unwrap()).unwrap(),
        data
    );
    assert_eq!(
        std::fs::read(
            app.file(archive["thumbnail_path"].as_str().unwrap())
                .unwrap()
        )
        .unwrap(),
        b"thumbnail"
    );
}

#[tokio::test]
async fn committed_batch_survives_response_lookup_failure() {
    let (s, mut input) = setup().await;
    let layercove_rs::Db::Sqlite(pool) = &s.app.db else {
        return;
    };
    // Interrupt reads on the submitting connection only after the batch becomes visible.
    let isolated = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .before_acquire(|conn, _| {
            Box::pin(async move {
                if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM print_queue")
                    .fetch_one(&mut *conn)
                    .await?
                    > 0
                {
                    conn.lock_handle().await?.set_progress_handler(1, || false);
                }
                Ok(true)
            })
        })
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let mut app = s.app.clone();
    app.db = layercove_rs::Db::Sqlite(isolated);
    let server = Server::with_app(app).await;
    input["quantity"] = json!(2);
    let response = server
        .client
        .post(server.url("/api/v1/queue"))
        .json(&input)
        .send()
        .await
        .unwrap();
    let rows = s.app.db.list("print_queue").await.unwrap();
    assert_eq!(rows.len(), 2);
    assert!(response.status().is_success(), "{}", response.status());
    let body = response.json::<Value>().await.unwrap();
    assert_eq!(body["batch_id"], rows[0]["batch_id"]);
    assert_eq!(body["position"], 1);
    assert_eq!(body["ams_mapping"], json!([0]));
}

#[tokio::test]
async fn full_command_queue_does_not_latch_drying() {
    let (s, input) = setup().await;
    let app = &s.app;
    let pid = &input["printer_id"];
    app.db
        .set_setting("ambient_drying_enabled", "true")
        .await
        .unwrap();
    app.db.upsert("printer_snapshots",json!({"printer_id":pid}),json!({"status":{"connected":true,"state":"IDLE","supports_drying":true,
        "ams":[{"module_type":"n3s","id":0,"humidity":75,"dry_time":0,"tray":[{"id":0,"tray_type":"PLA"}]}]},"updated_at":layercove_rs::now()})).await.unwrap();
    let mut tx = app.db.begin().await.unwrap();
    for _ in 0..256 {
        tx.insert(
            "device_commands",
            json!({"printer_id":pid,"operation":"test","payload":{}}),
        )
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    let other = app
        .db
        .insert("printers", json!({"name":"offline"}))
        .await
        .unwrap();
    let follower = app
        .db
        .insert("print_queue", json!({"printer_id":other["id"]}))
        .await
        .unwrap();
    let w = start_worker(app);
    for _ in 0..2 {
        wait_for(app,"print_queue",json!({"id":follower["id"],"waiting_reason":"Printer is offline. Waiting for connection."})).await;
        app.db
            .update(
                "print_queue",
                follower["id"].as_i64().unwrap(),
                json!({"waiting_reason":null}),
            )
            .await
            .unwrap();
    }
    stop_worker(w).await;
    assert!(
        app.db
            .one(
                "app_metadata",
                json!({"key":format!("queue_drying:{pid}:0")})
            )
            .await
            .unwrap()
            .is_none()
    );
    app.db
        .delete_where("device_commands", json!({"operation":"test"}))
        .await
        .unwrap();
    let w = start_worker(app);
    wait_for(app, "device_commands", json!({"operation":"drying/start"})).await;
    stop_worker(w).await;
}

#[tokio::test]
async fn changed_feed_nozzle_or_drying_during_preheat_holds_for_review() {
    for gate in ["feed", "nozzle", "drying"] {
        let (s, mut input) = setup().await;
        let app = &s.app;
        let pid = input["printer_id"].as_i64().unwrap();
        app.db
            .update(
                "library_files",
                input["library_file_id"].as_i64().unwrap(),
                json!({"file_metadata":{"bed_temperature":55,"nozzle_diameter":0.4}}),
            )
            .await
            .unwrap();
        app.db
            .set_setting("preheat_soak_seconds", "0")
            .await
            .unwrap();
        snapshot(app, &input, "IDLE", &Value::Null).await;
        input["preheat_override"] = json!("on");
        input["cleanup_library_after_dispatch"] = json!(true);
        let row = post(&s, "queue", input.clone()).await;
        let w = start_worker(app);
        let cmd = wait_for(
            app,
            "device_commands",
            json!({"operation":"temperature/bed"}),
        )
        .await;
        let mut live = app.status(pid).await.unwrap();
        live["temperatures"] = json!({"bed":55});
        match gate {
            "feed" => live["ams"][0]["tray"][0]["tray_type"] = json!("ABS"),
            "nozzle" => live["nozzles"][0]["nozzle_diameter"] = json!("0.6"),
            _ => live["ams"][0]["dry_time"] = json!(30),
        }
        app.db
            .upsert(
                "printer_snapshots",
                json!({"printer_id":pid}),
                json!({"status":live,"updated_at":layercove_rs::now()}),
            )
            .await
            .unwrap();
        app.db
            .update(
                "device_commands",
                cmd["id"].as_i64().unwrap(),
                json!({"status":"completed","result":{}}),
            )
            .await
            .unwrap();
        tokio::select! {
            _=wait_for(app,"device_commands",json!({"operation":"dispatch"}))=>panic!("dispatched after {gate} changed"),
            _=wait_for(app,"print_queue",json!({"id":row["id"],"status":"pending","manual_start":true}))=>(),
        }
        stop_worker(w).await;
        assert!(
            app.db
                .get("library_files", input["library_file_id"].as_i64().unwrap())
                .await
                .is_ok()
        );
        assert_eq!(app.db.list("device_commands").await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn concurrent_reprints_keep_original_and_separate_run_history() {
    let (s, mut input) = setup().await;
    let app = &s.app;
    let original=app.db.insert("print_archives",json!({"filename":"sample.3mf","file_path":"sample.3mf","file_size":10,"nozzle_diameter":0.4,"status":"completed","extra_data":{"destination_artifact_kind":"bambu_3mf"}})).await.unwrap();
    input["archive_id"] = original["id"].clone();
    input["library_file_id"] = Value::Null;
    let mut second = input.clone();
    second["printer_id"] = app
        .db
        .insert(
            "printers",
            json!({"name":"Other","model":"X1C","provider":"bambu"}),
        )
        .await
        .unwrap()["id"]
        .clone();
    for data in [&input, &second] {
        snapshot(app, data, "IDLE", &Value::Null).await;
        post(&s, "queue", data.clone()).await;
    }
    let w = start_worker(app);
    let mut runs = Vec::new();
    for data in [&input, &second] {
        let cmd = wait_for(
            app,
            "device_commands",
            json!({"printer_id":data["printer_id"],"operation":"dispatch"}),
        )
        .await;
        let options = &cmd["payload"]["options"];
        assert_ne!(options["archive_id"], original["id"]);
        runs.push(options["archive_id"].clone());
        snapshot(
            app,
            data,
            if data == &input { "FINISH" } else { "FAILED" },
            &options["provider_correlation_id"],
        )
        .await;
    }
    assert_ne!(runs[0], runs[1]);
    for (aid, state) in runs.iter().zip(["completed", "failed"]) {
        wait_for(app, "print_archives", json!({"id":aid,"status":state})).await;
    }
    stop_worker(w).await;
    assert_eq!(
        app.db
            .get("print_archives", original["id"].as_i64().unwrap())
            .await
            .unwrap(),
        original
    );
}

#[tokio::test]
async fn command_only_rest_wake_waits_for_printer_telemetry() {
    let (s, input) = setup().await;
    let app = &s.app;
    let mut plugs = Plugs::start().await;
    app.db.insert("smart_plugs",json!({"name":"command","printer_id":input["printer_id"],"plug_type":"rest","enabled":true,"auto_on":true,"rest_on_url":format!("{}/main/on",plugs.base)})).await.unwrap();
    post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    plugs.request("POST /main/on").await.send("ok").unwrap();
    wait_for(
        app,
        "smart_plugs",
        json!({"name":"command","last_state":"ON"}),
    )
    .await;
    assert!(app.db.list("device_commands").await.unwrap().is_empty());
    snapshot(app, &input, "IDLE", &Value::Null).await;
    wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    stop_worker(w).await;
    assert!(plugs.requests.try_recv().is_err());
}

#[tokio::test]
async fn selected_plate_requires_readable_artifact_and_valid_optional_metadata() {
    let (s, input) = setup().await;
    let path = s.app.data_dir.join("sample.3mf");
    let mut blocked = Vec::new();
    for (xml, plate) in [
        (None, false),
        (Some("<config><plate>"), true),
        (
            Some("<config><plate><metadata key=\"index\" value=\"1\"/></plate></config>"),
            false,
        ),
        (None, true),
    ] {
        if xml.is_none() && !plate {
            std::fs::write(&path, b"broken zip").unwrap();
        } else {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            if let Some(data) = xml {
                zip.start_file(
                    "Metadata/slice_info.config",
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
                zip.write_all(data.as_bytes()).unwrap();
            }
            if plate {
                zip.start_file(
                    "Metadata/plate_1.gcode",
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
                zip.write_all(b"; sliced\n").unwrap();
            }
            zip.finish().unwrap();
        }
        let check = post(&s, "queue/material-check", input.clone()).await;
        blocked.push(!check["blocking"].as_array().unwrap().is_empty());
    }
    assert_eq!(blocked, [true, true, true, false]);
}

#[cfg(unix)]
#[tokio::test]
async fn external_plate_confirmation_follows_the_staged_copy() {
    // Limit the external mount to this test's disposable directory.
    let Some(parent) = std::env::var_os("LAYERCOVE_TEST_QUEUE_ROOT") else {
        let root = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env("LAYERCOVE_TEST_QUEUE_ROOT", root.path())
            .env("LAYERCOVE_EXTERNAL_ROOTS", root.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    };
    let dir = tempfile::tempdir_in(parent).unwrap();
    let (s, mut input) = setup().await;
    let app = &s.app;
    let data = std::fs::read(app.data_dir.join("sample.3mf")).unwrap();
    let file = dir.path().join("sample.3mf");
    std::fs::write(&file, &data).unwrap();
    let folder = app
        .db
        .insert(
            "library_folders",
            json!({"name":"mounted","external_path":dir.path(),"is_external":true}),
        )
        .await
        .unwrap();
    app.db.update("library_files",input["library_file_id"].as_i64().unwrap(),json!({"file_path":file,"folder_id":folder["id"],"is_external":true,"file_metadata":{"bed_temperature":55}})).await.unwrap();
    app.db
        .set_setting("preheat_soak_seconds", "0")
        .await
        .unwrap();
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let check = post(&s, "queue/material-check", input.clone()).await;
    assert!(check["confirmation_key"].is_string(), "{check}");
    input["material_confirmation"] = check["confirmation_key"].clone();
    input["preheat_override"] = json!("on");
    let row = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    let bed = wait_for(
        app,
        "device_commands",
        json!({"operation":"temperature/bed"}),
    )
    .await;
    std::fs::write(&file, b"new version").unwrap();
    let mut live = app
        .status(input["printer_id"].as_i64().unwrap())
        .await
        .unwrap();
    live["temperatures"] = json!({"bed":55});
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":input["printer_id"]}),
            json!({"status":live,"updated_at":layercove_rs::now()}),
        )
        .await
        .unwrap();
    app.db
        .update(
            "device_commands",
            bed["id"].as_i64().unwrap(),
            json!({"status":"completed","result":{}}),
        )
        .await
        .unwrap();
    let dispatch = tokio::select! {
        cmd=wait_for(app,"device_commands",json!({"operation":"dispatch"}))=>cmd,
        _=wait_for(app,"print_queue",json!({"id":row["id"],"manual_start":true}))=>panic!("lost confirmation for unchanged archive"),
    };
    stop_worker(w).await;
    let staged = app
        .file(dispatch["payload"]["file_path"].as_str().unwrap())
        .unwrap();
    assert_eq!(std::fs::read(staged).unwrap(), data);
    assert_eq!(std::fs::read(file).unwrap(), b"new version");
}

#[tokio::test]
async fn dispatch_waits_for_a_power_operation_then_refreshes_telemetry() {
    let (s, input) = setup().await;
    let app = &s.app;
    let pid = input["printer_id"].as_i64().unwrap();
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let held = app.printer_interlock(pid).await;
    let job = post(&s, "queue", input.clone()).await;
    let w = start_worker(app);
    let response = tokio::time::timeout(
        std::time::Duration::from_millis(1300),
        wait_for(app, "device_commands", json!({"operation":"dispatch"})),
    )
    .await;
    assert!(
        response.is_err(),
        "dispatch was claimed during an automatic shutoff"
    );
    app.db
        .update_where(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":{"connected":false,"state":"OFFLINE"}}),
        )
        .await
        .unwrap();
    drop(held);
    wait_for(
        app,
        "print_queue",
        json!({"id":job["id"],"waiting_reason":"Printer is offline. Waiting for connection."}),
    )
    .await;
    assert!(app.db.list("device_commands").await.unwrap().is_empty());
    snapshot(app, &input, "IDLE", &Value::Null).await;
    wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    stop_worker(w).await;
}

#[tokio::test]
async fn automatic_wake_waits_for_an_in_flight_power_operation() {
    let (s, input) = setup().await;
    let app = &s.app;
    let pid = input["printer_id"].as_i64().unwrap();
    let mut plugs = Plugs::start().await;
    plugs.add(app, pid, "main", true, true).await;
    let held = app.printer_interlock(pid).await;
    post(&s, "queue", input).await;
    let w = start_worker(app);
    assert!(
        tokio::time::timeout(
            std::time::Duration::from_millis(1300),
            plugs.requests.recv()
        )
        .await
        .is_err()
    );
    drop(held);
    plugs.request("GET /main/status").await.send("OFF").unwrap();
    plugs.request("POST /main/on").await.send("ok").unwrap();
    stop_worker(w).await;
}

// A printer that becomes ready while the worker is still walking a long queue
// must start the job at the head of the queue, not the one being looked at.
#[tokio::test]
async fn printer_becoming_ready_mid_tick_keeps_queue_order() {
    let (s, input) = setup().await;
    let app = &s.app;
    let head = post(&s, "queue", input.clone()).await;
    let mut tail = input.clone();
    tail["quantity"] = json!(150);
    post(&s, "queue", tail).await;
    snapshot(app, &input, "RUNNING", &json!("another-job")).await;
    let w = start_worker(app);
    // The head is evaluated first, so its reason marks the start of a tick.
    wait_for(
        app,
        "print_queue",
        json!({"id":head["id"],"waiting_reason":"Waiting for printer readiness. Check printer controls."}),
    )
    .await;
    snapshot(app, &input, "IDLE", &Value::Null).await;
    let cmd = wait_for(app, "device_commands", json!({"operation":"dispatch"})).await;
    stop_worker(w).await;
    assert_eq!(cmd["payload"]["options"]["id"], head["id"]);
}
