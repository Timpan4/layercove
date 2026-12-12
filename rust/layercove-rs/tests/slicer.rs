//! HTTP contract checks with an isolated database and a loopback slicer.
use axum::{
    Json, Router,
    extract::{Multipart, State},
    response::IntoResponse,
    routing::{get, post},
};
use layercove_rs::{slicer, testing::Server};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::Notify, task::JoinHandle};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn zip(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    for (name, data) in entries {
        z.start_file(*name, SimpleFileOptions::default()).unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

// The prebuilt sidecar streams the ZIP without seeking back to local headers.
fn sidecar_zip(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut z = ZipWriter::new_stream(&mut bytes);
    for (name, data) in entries {
        z.start_file(*name, SimpleFileOptions::default()).unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    bytes
}

fn schema() -> Value {
    let mut data = json!({"pages":[],"options":[{"key":"layer_height","type":"float","min":0.1,"max":0.8},
        {"key":"nozzle_temperature","item_type":"int","min":0,"max":520},
        {"key":"filament_flow_ratio","min":0.5,"max":1.5},
        {"key":"pressure_advance","min":0,"max":2},
        {"key":"filament_retraction_length","min":0,"max":10},
        {"key":"filament_max_volumetric_speed","min":0,"max":100}],
        "scopes":{"layer_height":["global"]},"samples":{}});
    data.sort_all_objects();
    data["schema_hash"] = json!(hex::encode(Sha256::digest(data.to_string())));
    data["contract_version"] = json!("1");
    data["engine"] = json!({"name":"OrcaSlicer","version":"2.4.2","commit":"8500fcdccaa10b5099ac20d252af3a7c560046f1"});
    data["image_identity"] = json!({"digest":format!("sha256:{}","c".repeat(64))});
    data["capabilities"] =
        json!({"process_schema":true,"model_state":true,"progress":true,"cancel":true});
    data["supported_scopes"] = json!(["global", "object"]);
    data["calibration"] = json!({"available":true,"version":"3"});
    data
}

async fn fake_slice(State(release): State<Arc<Notify>>, mut form: Multipart) -> impl IntoResponse {
    let mut parts = json!({});
    while let Some(field) = form.next_field().await.unwrap() {
        let name = field.name().unwrap().to_string();
        let data = field.bytes().await.unwrap();
        parts[&name] = if name == "file" {
            json!(data.len())
        } else {
            json!(String::from_utf8(data.to_vec()).unwrap())
        };
    }
    assert!(parts["requestId"].is_string());
    for name in ["printerProfile", "presetProfile", "filamentProfile"] {
        assert!(
            serde_json::from_str::<Value>(parts[name].as_str().unwrap())
                .unwrap()
                .is_object()
        );
    }
    assert!(parts["file"].as_u64().unwrap_or_default() > 0 || parts["calibration"].is_string());
    if let Some(text) = parts["calibration"].as_str() {
        let calibration: Value = serde_json::from_str(text).unwrap();
        assert_eq!(calibration["step"], "temperature");
        assert_eq!(calibration["highest"], 225);
        assert!(parts["file"].is_null());
        assert_eq!(parts["schemaHash"], schema()["schema_hash"]);
    }
    let data = if parts["plate"] == "77" {
        b"GCDEbinary".to_vec()
    } else if parts["exportType"] == "3mf" {
        let plate = parts["plate"].as_str().unwrap_or("1");
        if parts["arrange"] == "true" && plate == "2" {
            release.notified().await;
        }
        sidecar_zip(&[
            (
                &format!("Metadata/plate_{plate}.gcode"),
                &format!("G1 X{plate}\n"),
            ),
            (
                "Metadata/slice_info.config",
                &format!(
                    r#"<config><plate><metadata key="index" value="{plate}"/></plate></config>"#
                ),
            ),
        ])
    } else {
        b"; filament_type = PLA;PETG\nT1\nG1 X20\n".to_vec()
    };
    (
        [
            ("x-print-time-seconds", "90"),
            ("x-filament-used-g", "1.25"),
            ("x-filament-used-mm", "22"),
        ],
        data,
    )
}

async fn setup() -> (Server, Arc<Notify>, JoinHandle<()>, Value, i64) {
    let server = Server::start().await;
    let release = Arc::new(Notify::new());
    let routes = Router::new()
        .route("/capabilities", get(async || Json(schema())))
        .route("/schema/process", get(async || Json(schema())))
        .route("/schema/filament", get(async || Json(schema())))
        .route("/profiles/bundled",get(async || Json(json!({"filament":[
            {"name":"Generic PLA @System","stable_id":"pla-1","content":{"filament_type":["PLA"],"nozzle_temperature_range_high":["245"],"compatible_printers":["Mini"]}},
            {"name":"Custom @System","stable_id":"custom","content":{}}
        ]}))))
        .route(
            "/slice/progress/{id}",
            get(async || Json(json!({"stage":"Generating G-code","total_percent":63}))),
        )
        .route("/slice", post(fake_slice))
        .with_state(release.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let db = &server.app.db;
    db.set_setting("preferred_slicer", "orcaslicer")
        .await
        .unwrap();
    db.set_setting("orcaslicer_api_url", &url).await.unwrap();
    let mut request = json!({});
    for kind in ["printer", "process", "filament"] {
        let data = json!({"name":kind,"type":kind});
        let row = db
            .insert(
                "local_presets",
                json!({"preset_type":kind,"name":kind,"setting":data.to_string()}),
            )
            .await
            .unwrap();
        request[format!("{kind}_preset")] = json!({"source":"local","id":row["id"].to_string()});
    }
    let source = zip(&[
        (
            "Metadata/model_settings.config",
            r#"<config><plate><metadata key="plater_id" value="1"/></plate><plate><metadata key="plater_id" value="2"/></plate></config>"#,
        ),
        ("Metadata/plate_2.png", "preview"),
    ]);
    tokio::fs::write(server.app.data_dir.join("gear.3mf"), &source)
        .await
        .unwrap();
    let row=db.insert("library_files",json!({"filename":"gear.3mf","file_path":"gear.3mf","file_type":"3mf","file_size":source.len()})).await.unwrap();
    (server, release, task, request, row["id"].as_i64().unwrap())
}

async fn json_response(request: reqwest::RequestBuilder, status: u16) -> Value {
    let resp = request.send().await.unwrap();
    let actual = resp.status().as_u16();
    let body = resp.text().await.unwrap();
    assert_eq!(actual, status, "{body}");
    serde_json::from_str(&body).unwrap()
}
async fn wait_for(s: &Server, url: &str, goal: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            let state = json_response(s.client.get(s.url(url)), 200).await;
            if goal(&state) {
                return state;
            }
            assert_ne!(state["status"], "failed", "{state}");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("timed out waiting for job")
}

/// Run only with the prebuilt Orca API. No device worker is started.
#[tokio::test]
#[ignore = "requires a local prebuilt Orca sidecar at SLICER_API_URL"]
async fn prebuilt_orca_round_trips_stl_to_gcode_and_streamed_3mf() {
    let url =
        url::Url::parse(&std::env::var("SLICER_API_URL").expect("Set SLICER_API_URL")).unwrap();
    assert!(matches!(
        url.host_str(),
        Some("127.0.0.1" | "[::1]" | "localhost")
    ));
    let s = Server::start().await;
    s.app
        .db
        .set_setting("preferred_slicer", "orcaslicer")
        .await
        .unwrap();
    s.app
        .db
        .set_setting("orcaslicer_api_url", url.as_str())
        .await
        .unwrap();
    s.app
        .db
        .set_setting("use_slicer_api", "true")
        .await
        .unwrap();
    let model = reqwest::multipart::Part::bytes(include_bytes!("fixtures/cube.stl").as_slice())
        .file_name("cube.stl");
    let file = json_response(
        s.client
            .post(s.url("/api/v1/library/files"))
            .multipart(reqwest::multipart::Form::new().part("file", model)),
        200,
    )
    .await;
    let endpoint = s.url(&format!("/api/v1/library/files/{}/slice", file["id"]));
    let worker = tokio::spawn(slicer::worker(s.app.clone()));
    for kind in ["klipper_gcode", "bambu_3mf"] {
        let job = json_response(
            s.client.post(&endpoint).json(&json!({
                "arrange":true,
                "printer_preset":{"source":"standard","id":"Voron 2.4 250 0.4 nozzle"},
                "process_preset":{"source":"standard","id":"0.20mm Standard @Voron"},
                "filament_preset":{"source":"standard","id":"Generic PLA @System"},
                "destination_artifact_kind":kind,"export_3mf":kind=="bambu_3mf"
            })),
            202,
        )
        .await;
        let status_url = s.url(job["status_url"].as_str().unwrap());
        let complete = tokio::time::timeout(Duration::from_secs(120), async {
            loop {
                let state = json_response(s.client.get(&status_url), 200).await;
                match state["status"].as_str() {
                    Some("pending" | "running") => {
                        tokio::time::sleep(Duration::from_millis(250)).await
                    }
                    Some("completed") => break state,
                    _ => panic!("Unexpected {kind} slice status: {state}"),
                }
            }
        })
        .await
        .expect("Orca did not finish in time");
        let result = &complete["result"];
        assert!(result["filament_used_g"].as_f64().unwrap() > 0.);
        assert!(result["print_time_seconds"].as_f64().unwrap() > 0.);
        let artifact = s
            .client
            .get(s.url(&format!(
                "/api/v1/library/files/{}/download",
                result["library_file_id"]
            )))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .bytes()
            .await
            .unwrap();
        let gcode = if kind == "bambu_3mf" {
            let mut project = ZipArchive::new(Cursor::new(artifact)).unwrap();
            let mut content = String::new();
            project
                .by_name("Metadata/plate_1.gcode")
                .unwrap()
                .read_to_string(&mut content)
                .unwrap();
            content
        } else {
            String::from_utf8(artifact.to_vec()).unwrap()
        };
        assert!(
            gcode
                .lines()
                .any(|line| line.starts_with("G1 X") && line.contains(" E"))
        );
    }
    assert!(s.app.db.list("device_commands").await.unwrap().is_empty());
    s.app.shutdown.cancel();
    worker.await.unwrap().unwrap();
}

#[tokio::test]
async fn cross_replica_progress_and_merged_artifact() {
    let (s, release, fake, mut input, file) = setup().await;
    let observer = Server::with_app(s.app.clone()).await;
    input["plate"] = json!(0);
    input["arrange"] = json!(true);
    input["schema_hash"] = schema()["schema_hash"].clone();
    input["process_overrides"] = json!({"layer_height":0.2});
    let posted = json_response(
        s.client
            .post(s.url(&format!("/api/v1/library/files/{file}/slice")))
            .json(&input),
        202,
    )
    .await;
    let url = posted["status_url"].as_str().unwrap();
    assert_eq!(posted["status"], "pending");
    let mut worker_app = s.app.clone();
    let stop = s.app.shutdown.child_token();
    worker_app.shutdown = stop.clone();
    let worker = tokio::spawn(slicer::worker(worker_app));
    let mid = wait_for(&observer, url, |x| x["progress"]["multi_plate_index"] == 2).await;
    assert_eq!(mid["progress"]["multi_plate_count"], 2);
    assert_eq!(mid["progress"]["total_percent"], 63);
    assert_eq!(mid["request_snapshot"]["plate"], 0);
    release.notify_one();
    let done = wait_for(&observer, url, |x| x["status"] == "completed").await;
    assert_eq!(done["progress"]["total_percent"], 100);
    assert_eq!(done["result"]["print_time_seconds"], 180);
    assert_eq!(done["result"]["filament_used_g"], 2.5);
    let output = s
        .app
        .db
        .get(
            "library_files",
            done["result"]["library_file_id"].as_i64().unwrap(),
        )
        .await
        .unwrap();
    let bytes = tokio::fs::read(s.app.file(output["file_path"].as_str().unwrap()).unwrap())
        .await
        .unwrap();
    let mut z = ZipArchive::new(Cursor::new(bytes)).unwrap();
    for (name, expected) in [
        ("plate_1.gcode", "G1 X1\n"),
        ("plate_2.gcode", "G1 X2\n"),
        ("plate_2.png", "preview"),
    ] {
        let mut data = String::new();
        z.by_name(&format!("Metadata/{name}"))
            .unwrap()
            .read_to_string(&mut data)
            .unwrap();
        assert_eq!(data, expected);
    }
    stop.cancel();
    worker.await.unwrap().unwrap();
    fake.abort();
    let _ = fake.await;
}

#[tokio::test]
async fn validation_recovery_and_klipper_archive() {
    let (s, _, fake, mut input, file) = setup().await;
    let db = &s.app.db;
    let interrupted=db.insert("slice_jobs",json!({"source_kind":"library_file","source_id":file,"source_name":"gear.3mf","created_at":layercove_rs::now(),"status":"running"})).await.unwrap();
    let schema_response = json_response(
        s.client
            .get(s.url("/api/v1/slicer/schema/process?refresh=true")),
        200,
    )
    .await;
    assert_eq!(schema_response["schema_hash"], schema()["schema_hash"]);
    let profile = json_response(
        s.client.get(s.url(&format!(
            "/api/v1/slicer/profiles/printer?source=local&id={}",
            input["printer_preset"]["id"].as_str().unwrap()
        ))),
        200,
    )
    .await;
    assert_eq!(profile["values"]["name"], "printer");
    let submit = s.url(&format!("/api/v1/library/files/{file}/slice"));
    input["process_overrides"] = json!({"layer_height":10});
    json_response(s.client.post(&submit).json(&input), 422).await;
    input["schema_hash"] = schema()["schema_hash"].clone();
    let rejected = json_response(s.client.post(&submit).json(&input), 202).await;
    input["schema_hash"] = json!("0".repeat(64));
    let stale = json_response(s.client.post(&submit).json(&input), 202).await;
    let arc=db.insert("print_archives",json!({"filename":"gear.3mf","file_path":"gear.3mf","print_name":"Red gear","file_size":128,"content_hash":"0".repeat(64)})).await.unwrap();
    input["destination_artifact_kind"] = json!("klipper_gcode");
    input["process_overrides"] = json!({});
    input["schema_hash"] = Value::Null;
    let request = json_response(
        s.client
            .post(s.url(&format!("/api/v1/archives/{}/slice", arc["id"])))
            .json(&input),
        202,
    )
    .await;
    let mut worker_app = s.app.clone();
    let stop = s.app.shutdown.child_token();
    worker_app.shutdown = stop.clone();
    let worker = tokio::spawn(slicer::worker(worker_app));
    let failed = wait_for(
        &s,
        &format!("/api/v1/slice-jobs/{}", interrupted["id"]),
        |j| j["status"] == "failed",
    )
    .await;
    assert_eq!(failed["error_code"], "worker_restarted");
    let invalid = wait_for(&s, rejected["status_url"].as_str().unwrap(), |j| {
        j["status"] == "failed"
    })
    .await;
    assert_eq!(invalid["error_status"], 400);
    let mismatch = wait_for(&s, stale["status_url"].as_str().unwrap(), |j| {
        j["status"] == "failed"
    })
    .await;
    assert_eq!(mismatch["error_code"], "slicer_schema_mismatch");
    let completed = wait_for(&s, request["status_url"].as_str().unwrap(), |j| {
        j["status"] == "completed"
    })
    .await;
    let saved = db
        .get(
            "print_archives",
            completed["result"]["archive_id"].as_i64().unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved["filename"], "Red gear_PETG_1m30s.gcode");
    assert_eq!(saved["print_name"], "Red gear (re-sliced)");
    assert_eq!(saved["extra_data"]["sliced_from_archive_id"], arc["id"]);
    assert_eq!(
        tokio::fs::read_to_string(s.app.file(saved["file_path"].as_str().unwrap()).unwrap())
            .await
            .unwrap(),
        "; filament_type = PLA;PETG\nT1\nG1 X20\n"
    );
    input["plate"] = json!(77);
    let binary = json_response(s.client.post(&submit).json(&input), 202).await;
    let refused = wait_for(&s, binary["status_url"].as_str().unwrap(), |v| {
        v["status"] == "failed"
    })
    .await;
    assert_eq!(refused["error_status"], 502);
    assert_eq!(db.list("library_files").await.unwrap().len(), 1);
    stop.cancel();
    worker.await.unwrap().unwrap();
    fake.abort();
    let _ = fake.await;
}

#[tokio::test]
async fn pipeline_slices_once_and_retries_only_unsuccessful_copies() {
    let (s, _, fake, mut input, file) = setup().await;
    let db = &s.app.db;
    let mut printers = vec![];
    for name in ["Alpha", "Beta"] {
        printers.push(
            db.insert(
                "printers",
                json!({"name":name,"provider":"bambu","model":"X1C"}),
            )
            .await
            .unwrap()["id"]
                .clone(),
        );
    }
    input["name"] = json!("Gear pair");
    input["filament_presets"] = json!([input["filament_preset"]]);
    let created = json_response(
        s.client
            .post(s.url("/api/v1/slicer-pipelines"))
            .json(&input),
        201,
    )
    .await;
    let path = format!("/api/v1/slicer-pipelines/{}", created["id"]);
    let p=json_response(s.client.put(s.url(&path)).json(&json!({"target_kind":"printer_class","target_model_class":"X1C","fanout_strategy":"round_robin"})),200).await;
    assert_eq!(p["fanout_strategy"], "round_robin");
    let mut body = json!({"source_library_file_id":file,"copies":2});
    let report = json_response(
        s.client
            .post(s.url(&format!("{path}/check-eligibility")))
            .json(&body),
        200,
    )
    .await;
    assert_eq!(report["ok"], false);
    assert_eq!(
        report["printer_reports"][0]["issues"][0]["kind"],
        "printer_offline"
    );
    let url = s.url(&format!("{path}/run"));
    let rejected = json_response(s.client.post(&url).json(&body), 409).await;
    assert_eq!(rejected["detail"]["ok"], false);
    body["force"] = json!(true);
    let run = json_response(s.client.post(&url).json(&body), 202).await;
    assert_eq!(run["eligibility_overridden"], true);
    let mut worker_app = s.app.clone();
    let stop = s.app.shutdown.child_token();
    worker_app.shutdown = stop.clone();
    let worker = tokio::spawn(slicer::worker(worker_app));
    let path_run = format!("/api/v1/pipeline-runs/{}", run["id"]);
    let started = wait_for(&s, &path_run, |r| r["sliced_library_file_id"].is_i64()).await;
    let target = &started["sliced_library_file_id"];
    assert_eq!(db.list("library_files").await.unwrap().len(), 2);
    let copies = db
        .find("print_queue", json!({"library_file_id":target}))
        .await
        .unwrap();
    assert_eq!(copies.len(), 2);
    for (i, pid) in printers.iter().enumerate() {
        let job = &started["jobs"][i];
        assert_eq!(&job["assigned_printer_id"], pid);
        db.update(
            "print_queue",
            job["queue_entry_id"].as_i64().unwrap(),
            json!({"status":if i==0{"completed"}else{"failed"}}),
        )
        .await
        .unwrap();
    }
    let finished = json_response(s.client.get(s.url(&path_run)), 200).await;
    assert_eq!(finished["status"], "partial_failure");
    assert_eq!(finished["copies_completed"], 1);
    stop.cancel();
    worker.await.unwrap().unwrap();
    let retry = json_response(
        s.client.post(s.url(&format!("{path_run}/retry-failed"))),
        202,
    )
    .await;
    assert_eq!(retry["copies"], 1);
    assert_eq!(retry["parent_run_id"], run["id"]);
    let cancelled = json_response(
        s.client
            .post(s.url(&format!("/api/v1/pipeline-runs/{}/cancel", retry["id"]))),
        200,
    )
    .await;
    assert_eq!(cancelled["copies_cancelled"], 1);
    let cleared = json_response(s.client.post(s.url("/api/v1/pipeline-runs/clear")), 200).await;
    assert_eq!(cleared["deleted"], 2);
    assert_eq!(
        s.client.delete(s.url(&path)).send().await.unwrap().status(),
        204
    );
    json_response(s.client.get(s.url(&path)), 404).await;
    fake.abort();
    let _ = fake.await;
}

async fn catalog_profile(s: &Server, account: &Value, kind: &str, content: Value) -> Value {
    let db = &s.app.db;
    let profile=db.insert("slicer_profiles",json!({"account_id":account["id"],"profile_type":kind,"remote_profile_id":kind,"display_name":content["name"]})).await.unwrap();
    let revision=db.insert("slicer_profile_revisions",json!({"profile_id":profile["id"],"review_state":"approved","content_hash":hex::encode(Sha256::digest(content.to_string())),"content":content})).await.unwrap();
    db.insert(
        "slicer_profile_activations",
        json!({"profile_id":profile["id"],"revision_id":revision["id"]}),
    )
    .await
    .unwrap();
    revision
}
#[tokio::test]
async fn calibrated_profiles_are_pinned_to_the_job_and_version() {
    let (s, _, fake, _, _) = setup().await;
    let db = &s.app.db;
    let printer = db
        .insert(
            "printers",
            json!({"name":"Mini","provider":"bambu","model":"A1 Mini"}),
        )
        .await
        .unwrap();
    let list = json_response(
        s.client.get(s.url("/api/v1/calibration/generic-filaments")),
        200,
    )
    .await;
    assert_eq!(list, json!(["Generic PLA @System"]));
    let session=json_response(s.client.post(s.url("/api/v1/calibration/sessions")).json(&json!({"printer_id":printer["id"],"nozzle_diameter":0.4,"generic_filament":"Generic PLA @System"})),201).await;
    assert_eq!(
        session["setting_limits"]["temperature"]["recommended_max"],
        245.0
    );
    let path = format!("/api/v1/calibration/sessions/{}", session["id"]);
    let params = s.url(&format!("{path}/parameters/temperature"));
    let mut values = json!({"version":session["version"],"lowest":200,"highest":225,"increment":4,"baseline":210});
    json_response(s.client.put(&params).json(&values), 422).await;
    values["increment"] = json!(5);
    let edited = json_response(s.client.put(&params).json(&values), 200).await;
    json_response(s.client.put(&params).json(&values), 409).await;
    let account = db
        .one("slicer_profile_accounts", json!({"source":"standard"}))
        .await
        .unwrap()
        .unwrap();
    let machine = catalog_profile(
        &s,
        &account,
        "printer",
        json!({"name":"Mini","nozzle_diameter":["0.4"],"printable_height":"180"}),
    )
    .await;
    let process = catalog_profile(
        &s,
        &account,
        "process",
        json!({"name":"Fine","compatible_printers":["Mini"]}),
    )
    .await;
    let binding=db.insert("printer_slicer_bindings",json!({"printer_id":printer["id"],"profile_id":machine["profile_id"],"expected_nozzle_diameter":0.4})).await.unwrap();
    let prep = json!({"version":edited["version"],"binding_id":binding["id"],"process_profile_id":process["profile_id"],"acknowledge_compatibility":true});
    let generated = json_response(
        s.client
            .post(s.url(&format!("{path}/generate/temperature")))
            .json(&prep),
        200,
    )
    .await;
    let mut worker_app = s.app.clone();
    let stop = s.app.shutdown.child_token();
    worker_app.shutdown = stop.clone();
    let worker = tokio::spawn(slicer::worker(worker_app));
    let job = wait_for(
        &s,
        &format!("/api/v1/slice-jobs/{}", generated["runs"]["temperature"]),
        |v| v["status"] == "completed",
    )
    .await;
    assert_eq!(
        job["provenance"]["filament_revision_ids"],
        json!([session["filament_revision_id"]])
    );
    assert_eq!(job["calibration_contract"], "3");
    assert_eq!(job["request_snapshot"], Value::Null);
    let print_url = s.url(&format!("{path}/print/temperature"));
    let print = json!({"version":generated["version"],"plate_clear":true});
    json_response(s.client.post(&print_url).json(&print), 409).await;
    db.upsert("printer_snapshots",json!({"printer_id":printer["id"]}),json!({"updated_at":layercove_rs::now(),"status":{"connected":true,"provider":"bambu","state":"idle","nozzles":[{"tool_index":0,"diameter":0.4,"status":"confirmed","max_temperature":300}]}})).await.unwrap();
    let printing = json_response(s.client.post(&print_url).json(&print), 200).await;
    let queued = db
        .get(
            "print_queue",
            printing["prints"]["temperature"].as_i64().unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(queued["printer_id"], printer["id"]);
    assert_eq!(queued["library_file_id"], job["result"]["library_file_id"]);
    assert_eq!(queued["flow_cali"], false);
    assert_eq!(queued["vibration_cali"], false);
    json_response(s.client.post(&print_url).json(&print), 409).await;
    assert_eq!(db.list("print_queue").await.unwrap().len(), 1);
    db.update(
        "print_queue",
        queued["id"].as_i64().unwrap(),
        json!({"status":"completed"}),
    )
    .await
    .unwrap();
    let mut current = printing;
    for (step, value) in [
        ("temperature", 210.),
        ("flow_rate", 1.),
        ("pressure_advance", 0.04),
        ("retraction", 0.5),
        ("volumetric_flow", 15.),
    ] {
        current = json_response(
            s.client
                .put(s.url(&format!("{path}/results/{step}")))
                .json(&json!({"version":current["version"],"value":value})),
            200,
        )
        .await;
    }
    let saved = json_response(
        s.client
            .post(s.url(&format!("{path}/save")))
            .json(&json!({"version":current["version"],"name":"My PLA","share_local_copy":true})),
        200,
    )
    .await;
    let link = db
        .one(
            "slicer_profile_activations",
            json!({"profile_id":saved["saved_profile_id"]}),
        )
        .await
        .unwrap()
        .unwrap();
    let profile = db
        .get(
            "slicer_profile_revisions",
            link["revision_id"].as_i64().unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(profile["content"]["nozzle_temperature"], json!(["210"]));
    assert_eq!(profile["content"]["pressure_advance"], json!(["0.04"]));
    stop.cancel();
    worker.await.unwrap().unwrap();
    fake.abort();
    let _ = fake.await;
}

#[tokio::test]
async fn historical_revisions_are_stable_across_activation_and_tombstones() {
    let (s, _, fake, mut input, file) = setup().await;
    let db = &s.app.db;
    let printer = db
        .insert("printers", json!({"name":"Mini","provider":"moonraker"}))
        .await
        .unwrap();
    let account=db.insert("slicer_profile_accounts",json!({"source":"standard","remote_account_id":"bundled","sharing_state":"shared","consent_at":layercove_rs::now()})).await.unwrap();
    let machine = catalog_profile(
        &s,
        &account,
        "printer",
        json!({"name":"Mini","nozzle_diameter":["0.4"]}),
    )
    .await;
    let process = catalog_profile(
        &s,
        &account,
        "process",
        json!({"name":"Fine","compatible_printers":["Mini"]}),
    )
    .await;
    let filament = catalog_profile(
        &s,
        &account,
        "filament",
        json!({"name":"PLA","compatible_printers":["Mini"],"filament_type":["PLA"]}),
    )
    .await;
    let binding=db.insert("printer_slicer_bindings",json!({"printer_id":printer["id"],"profile_id":machine["profile_id"],"expected_nozzle_diameter":0.4,"enforcement_state":"enforced"})).await.unwrap();
    input["catalog_printer_id"] = printer["id"].clone();
    input["catalog_binding_id"] = binding["id"].clone();
    input["catalog_process_profile_id"] = process["profile_id"].clone();
    input["catalog_filament_profile_ids"] = json!([filament["profile_id"]]);
    let submit = s.url(&format!("/api/v1/library/files/{file}/slice"));
    let ack = json_response(s.client.post(&submit).json(&input), 409).await;
    assert_eq!(ack["detail"]["code"], "slicer_acknowledgement_required");
    input["catalog_acknowledgement"] = json!({"confirmed":true});
    let job = json_response(s.client.post(&submit).json(&input), 202).await;
    let replacement=db.insert("slicer_profile_revisions",json!({"profile_id":process["profile_id"],"review_state":"approved","content_hash":"b".repeat(64),"content":{"name":"v2","compatible_printers":["Mini"]}})).await.unwrap();
    db.update_where(
        "slicer_profile_activations",
        json!({"profile_id":process["profile_id"]}),
        json!({"revision_id":replacement["id"]}),
    )
    .await
    .unwrap();
    let mut worker_app = s.app.clone();
    let stop = s.app.shutdown.child_token();
    worker_app.shutdown = stop.clone();
    let worker = tokio::spawn(slicer::worker(worker_app));
    let status = job["status_url"].as_str().unwrap();
    let complete = wait_for(&s, status, |v| v["status"] == "completed").await;
    assert_eq!(complete["provenance"]["process_revision_id"], process["id"]);
    assert_eq!(complete["result"]["name"], "gear_PETG_1m30s.gcode");
    let history = s.url(&format!("{status}/reslice-request"));
    let exact = json_response(s.client.post(&history).json(&json!({"mode":"exact"})), 200).await;
    let upgrade = json_response(
        s.client.post(&history).json(&json!({"mode":"upgrade"})),
        200,
    )
    .await;
    assert_eq!(exact["revision_ids"]["process"], process["id"]);
    assert_eq!(upgrade["revision_ids"]["process"], replacement["id"]);
    assert!(exact["request"]["catalog_acknowledgement"].is_null());
    db.update(
        "slicer_profiles",
        process["profile_id"].as_i64().unwrap(),
        json!({"tombstoned_at":layercove_rs::now()}),
    )
    .await
    .unwrap();
    let mut reslice = exact["request"].clone();
    let rejected = json_response(s.client.post(&submit).json(&reslice), 409).await;
    assert_eq!(
        rejected["detail"]["code"],
        "historical_tombstone_acknowledgement_required"
    );
    reslice["catalog_tombstone_acknowledgement"] = json!({"confirmed":true});
    reslice["catalog_acknowledgement"] = json!({"confirmed":true});
    let repeat = json_response(s.client.post(&submit).json(&reslice), 202).await;
    let replayed = wait_for(&s, repeat["status_url"].as_str().unwrap(), |v| {
        v["status"] == "completed"
    })
    .await;
    assert_eq!(
        replayed["provenance"]["selection_evidence"]["history"]["mode"],
        "exact"
    );
    assert_eq!(replayed["provenance"]["process_revision_id"], process["id"]);
    db.update(
        "slice_jobs",
        job["job_id"].as_i64().unwrap(),
        json!({"request_fingerprint":"0".repeat(64)}),
    )
    .await
    .unwrap();
    let changed = json_response(s.client.get(s.url(status)), 200).await;
    assert!(changed["request_snapshot"].is_null());
    let refused = json_response(s.client.post(&history).json(&json!({"mode":"exact"})), 409).await;
    assert_eq!(refused["detail"]["code"], "historical_request_unavailable");
    stop.cancel();
    worker.await.unwrap().unwrap();
    fake.abort();
    let _ = fake.await;
}

#[tokio::test]
async fn photo_validation_and_session_cleanup() {
    use reqwest::multipart::{Form, Part};
    let (s, _, fake, _, _) = setup().await;
    let db = &s.app.db;
    let printer = db
        .insert("printers", json!({"name":"Mini","provider":"bambu"}))
        .await
        .unwrap();
    let session=json_response(s.client.post(s.url("/api/v1/calibration/sessions")).json(&json!({"printer_id":printer["id"],"nozzle_diameter":0.4,"generic_filament":"Generic PLA @System"})),201).await;
    let path = format!("/api/v1/calibration/sessions/{}", session["id"]);
    let upload = |data: Vec<u8>| {
        s.client
            .post(s.url(&format!("{path}/evidence/temperature")))
            .multipart(
                Form::new()
                    .part("file", Part::bytes(data).file_name("test.png"))
                    .text("source", "camera"),
            )
    };
    json_response(upload(b"not an image".to_vec()), 422).await;
    let mut png = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(1, 1, image::Rgb([7, 11, 17]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut bytes = png.into_inner();
    bytes.extend(b"extra metadata");
    let saved = json_response(upload(bytes), 201).await;
    assert_eq!(saved["source"], "camera");
    assert!(saved.get("filename").is_none());
    let url = s.url(&format!("{path}/evidence/{}/image", saved["id"]));
    let resp = s.client.get(&url).send().await.unwrap();
    assert_eq!(resp.headers()["cache-control"], "private, no-store");
    let data = resp.bytes().await.unwrap();
    assert!(!data.ends_with(b"extra metadata"));
    assert_eq!(
        image::load_from_memory(&data)
            .unwrap()
            .to_rgb8()
            .get_pixel(0, 0)
            .0,
        [7, 11, 17]
    );
    let listed = json_response(s.client.get(s.url(&format!("{path}/evidence"))), 200).await;
    assert_eq!(listed, json!([saved]));
    assert_eq!(
        s.client.delete(s.url(&path)).send().await.unwrap().status(),
        204
    );
    assert!(
        !s.app
            .data_dir
            .join("calibration")
            .join(session["id"].to_string())
            .exists()
    );
    json_response(s.client.get(url), 404).await;
    fake.abort();
    let _ = fake.await;
}
