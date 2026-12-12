use chrono::{Duration, Utc};
use layercove_rs::testing::Server;
use reqwest::{
    RequestBuilder,
    multipart::{Form, Part},
};
use serde_json::{Value, json};

async fn request(req: RequestBuilder, expected: u16) -> Value {
    let resp = req.send().await.unwrap();
    let status = resp.status().as_u16();
    let bytes = resp.bytes().await.unwrap();
    assert_eq!(status, expected, "{}", String::from_utf8_lossy(&bytes));
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    }
}

async fn printer(s: &Server, provider: &str) -> i64 {
    let mut p = json!({"name":"Lab","provider":provider,"model":"X1C"});
    if provider == "bambu" {
        p["access_code"] = json!("legacy");
        p["ip_address"] = json!("printer.local");
        p["serial_number"] = json!("TEST001");
    }
    let id = s.app.db.insert("printers", p).await.unwrap()["id"]
        .as_i64()
        .unwrap();
    if provider == "moonraker" {
        s.app
            .db
            .insert(
                "moonraker_printer_configs",
                json!({"printer_id":id,"base_url":"https://klipper.local:7125"}),
            )
            .await
            .unwrap();
    }
    id
}

async fn snapshot(s: &Server, id: i64, status: Value) {
    s.app
        .db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":id}),
            json!({"status":status,"updated_at":layercove_rs::now()}),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn network_site_uses_an_assigned_private_subnet_and_locks_routing_fields() {
    let s = Server::start().await;
    let sites = s.url("/api/v1/network-sites");
    for cidr in [
        "172.16.0.5/24",
        "8.8.8.0/24",
        "192.168.3.0/22",
        "127.0.0.0/24",
    ] {
        request(
            s.client
                .post(&sites)
                .json(&json!({"name":"A","site_number":3,"ipv4_cidr":cidr})),
            422,
        )
        .await;
    }
    let site = request(
        s.client
            .post(&sites)
            .json(&json!({"name":" Lab ","site_number":3,"ipv4_cidr":"192.168.3.0/24"})),
        201,
    )
    .await;
    assert_eq!(
        site["four_via_six_cidr"],
        "fd7a:115c:a1e0:b1a:0:3:c0a8:300/120"
    );
    assert_eq!(site["name"], "Lab");
    request(
        s.client
            .post(&sites)
            .json(&json!({"name":"LAB","site_number":1,"ipv4_cidr":"192.168.3.0/24"})),
        409,
    )
    .await;
    let id = printer(&s, "bambu").await;
    let path = s.url(&format!("/api/v1/printers/{id}"));
    for addr in ["192.168.3.0", "192.168.3.255", "192.168.4.11"] {
        request(
            s.client
                .patch(&path)
                .json(&json!({"network_site_id":site["id"],"network_site_lan_ip":addr})),
            400,
        )
        .await;
    }
    let p=request(s.client.patch(&path).json(&json!({"network_site_id":site["id"],"network_site_lan_ip":"192.168.3.87","ip_address":"elsewhere.local"})),200).await;
    assert_eq!(p["ip_address"], "192-168-3-87-via-3");
    assert_eq!(
        p["network_site"],
        json!({"name":"Lab","site_number":3,"id":site["id"]})
    );
    let single = format!("{sites}/{}", site["id"]);
    request(s.client.patch(&single).json(&json!({"site_number":4})), 409).await;
    request(s.client.delete(&single), 409).await;
    assert_eq!(
        request(s.client.get(&sites), 200).await[0]["printer_count"],
        1
    );
    request(
        s.client.patch(&path).json(
            &json!({"network_site_id":null,"network_site_lan_ip":null,"ip_address":"new.local"}),
        ),
        200,
    )
    .await;
    request(s.client.delete(&single), 204).await;
}

#[tokio::test]
async fn provider_shape_validation_precedes_probe_and_errors_are_redacted() {
    let s = Server::start().await;
    let path = s.url("/api/v1/printers/");
    for body in [
        json!({"name":"Lab","serial_number":"   ","ip_address":"example.local","access_code":"private"}),
        json!({"name":"Lab","provider":"moonraker","access_code":"private","moonraker_config":{"base_url":"https://klipper.local"}}),
        json!({"name":"Lab","provider":"moonraker","moonraker_config":{"base_url":"https://private@klipper.local"}}),
        json!({"name":"Lab","provider":"moonraker","moonraker_config":{"base_url":"https://klipper.local","api_key":"private","authorization":"private"}}),
        json!({"name":"Lab","provider":"moonraker","moonraker_config":{"base_url":"https://klipper.local","api_key":"private","websocket_url_override":"ws://klipper.local:443/ws"}}),
        json!({"name":"Lab","provider":"moonraker","moonraker_config":{"base_url":"https://klipper.local","websocket_url_override":"wss://other.local/ws","api_key":"private"}}),
    ] {
        let error = request(s.client.post(&path).json(&body), 422).await;
        assert!(!error.to_string().contains("private"));
    }
    assert_eq!(request(s.client.get(&path), 200).await, json!([]));
}

#[tokio::test]
async fn legacy_access_code_rotates_encrypted_and_patch_cannot_overwrite_runtime_state() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let path = s.url(&format!("/api/v1/printers/{id}"));
    assert_eq!(
        request(s.client.get(&path), 200).await["access_code"],
        "legacy"
    );
    let roi = json!({"x":0.2,"y":0.3,"w":0.5,"h":0.4});
    let changed=request(s.client.patch(&path).json(&json!({"access_code":"rotated","runtime_seconds":55,"provider":"moonraker","serial_number":"other","plate_detection_roi":roi})),200).await;
    assert_eq!(changed["plate_detection_roi"], roi);
    assert_eq!(changed["provider"], "bambu");
    assert_eq!(changed["serial_number"], "TEST001");
    assert!(changed.get("access_code").is_none());
    let row = s.app.db.get("printers", id).await.unwrap();
    assert_eq!(row["runtime_seconds"], 0);
    assert!(row["access_code"].as_str().unwrap().starts_with("fernet:"));
    assert_eq!(
        request(s.client.get(&path), 200).await["access_code"],
        "rotated"
    );
    request(
        s.client.patch(&path).json(&json!({"access_code":null})),
        400,
    )
    .await;
    request(s.client.post(s.url("/api/v1/printers/")).json(&json!({"name":"Lab","serial_number":" test001 ","access_code":"a","ip_address":"printer.local"})),400).await;
}

#[tokio::test]
async fn moonraker_credentials_are_bound_to_origin_and_never_appear_in_responses() {
    let s = Server::start().await;
    let id = printer(&s, "moonraker").await;
    let path = s.url(&format!("/api/v1/printers/{id}"));
    let update = |value: Value| {
        s.client
            .patch(&path)
            .json(&json!({"moonraker_config":value}))
    };
    let changed=request(update(json!({"base_url":"HTTPS://KLIPPER.LOCAL:7125/","api_key":"private-key","websocket_url_override":"wss://klipper.local:7125/socket/"})),200).await;
    assert_eq!(
        changed["moonraker_config"]["websocket_url_override"],
        "wss://klipper.local:7125/socket"
    );
    assert_eq!(changed["moonraker_config"]["api_key_configured"], true);
    assert_eq!(changed["capabilities"]["emergency_stop"], true);
    assert_eq!(changed["capabilities"]["ams"], false);
    assert!(!changed.to_string().contains("private-key"));
    let config = s
        .app
        .db
        .one("moonraker_printer_configs", json!({"printer_id":id}))
        .await
        .unwrap()
        .unwrap();
    assert!(
        config["api_key_ciphertext"]
            .as_str()
            .unwrap()
            .starts_with("fernet:")
    );
    assert_eq!(
        s.app
            .decrypt(config["api_key_ciphertext"].as_str().unwrap())
            .unwrap(),
        "private-key"
    );
    request(
        update(json!({"base_url":"https://klipper.local:7125","tls_verify":false})),
        422,
    )
    .await;
    let same = request(
        update(json!({"base_url":"https://klipper.local:7125","tls_verify":true})),
        200,
    )
    .await;
    assert_eq!(same["moonraker_config"]["api_key_configured"], true);
    assert_eq!(same["moonraker_config"]["tls_verify"], true);
    let next = request(update(json!({"base_url":"https://other.local:7125"})), 200).await;
    assert_eq!(next["moonraker_config"]["api_key_configured"], false);
    assert!(next["moonraker_config"]["websocket_url_override"].is_null());
    request(
        s.client
            .patch(&path)
            .json(&json!({"ip_address":"wrong.local"})),
        400,
    )
    .await;
    let listed = request(s.client.get(s.url("/api/v1/printers")), 200).await;
    assert_eq!(listed[0], next);
}

#[tokio::test]
async fn invalid_controls_and_uploads_leave_no_device_effects() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let moon = printer(&s, "moonraker").await;
    for (printer, suffix, status) in [
        (id, "temperature/bed?target=141", 422),
        (id, "temperature/nozzle?target=321", 422),
        (id, "temperature/nozzle?target=200&nozzle=2", 422),
        (id, "fan-speed?fan=aux&speed=101", 422),
        (id, "temperature/chamber?target=35", 400),
        (id, "ams/load?tray_id=16", 400),
        (id, "xy-jog?x=0&y=0", 400),
        (id, "bed-jog?distance=NaN", 400),
        (id, "extruder-jog?distance=101", 400),
        (id, "airduct-mode?mode=bad", 400),
        (moon, "temperature/bed?target=70", 400),
        (moon, "refresh-status", 400),
        (id, "print/resume", 400),
    ] {
        request(
            s.client
                .post(s.url(&format!("/api/v1/printers/{printer}/{suffix}"))),
            status,
        )
        .await;
    }
    let path = s.url(&format!("/api/v1/printers/{moon}"));
    request(
        s.client
            .post(format!("{path}/emergency-stop"))
            .json(&json!({})),
        400,
    )
    .await;
    request(
        s.client
            .delete(format!("{path}/files?path=/../other.gcode")),
        400,
    )
    .await;
    let upload = || Form::new().part("file", Part::text("G1").file_name("test.gcode"));
    for (form, code) in [
        (upload().text("start", "yes"), "invalid_start"),
        (
            upload().text("start", "true").text("start", "false"),
            "invalid_multipart",
        ),
        (
            Form::new().part("file", Part::text("G1").file_name("invalid.bin")),
            "invalid_filename",
        ),
    ] {
        let err = request(
            s.client
                .post(format!("{path}/moonraker/upload-gcode"))
                .multipart(form),
            400,
        )
        .await;
        assert_eq!(err["detail"]["code"], code);
    }
    assert!(s.app.db.list("device_commands").await.unwrap().is_empty());
}

#[tokio::test]
async fn history_queries_filter_and_order_points_and_retention_is_printer_scoped() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let other = printer(&s, "moonraker").await;
    for (p, h, v) in [
        (id, 1, Some(22.0)),
        (id, 3, None),
        (id, 2, Some(23.0)),
        (id, 72, Some(99.0)),
        (other, 72, Some(88.0)),
    ] {
        let ts = (Utc::now() - Duration::hours(h)).to_rfc3339();
        s.app
            .db
            .insert(
                "ams_sensor_history",
                json!({"printer_id":p,"ams_id":1,"humidity":v,"recorded_at":ts}),
            )
            .await
            .unwrap();
        s.app.db.insert("printer_sensor_history",json!({"printer_id":p,"sensor_kind":"bed","value":v,"target":50.0,"recorded_at":ts})).await.unwrap();
    }
    let history = s.url(&format!("/api/v1/ams-history/{id}"));
    let a = request(s.client.get(format!("{history}/1?hours=4")), 200).await;
    assert_eq!(a["data"].as_array().unwrap().len(), 3);
    assert_eq!(a["data"][2]["humidity"], 22.0);
    assert_eq!(a["max_humidity"], 23.0);
    assert_eq!(a["avg_humidity"], 22.5);
    assert!(a["min_temperature"].is_null());
    request(s.client.get(format!("{history}/1?hours=169")), 422).await;
    let h = request(
        s.client.get(s.url(&format!(
            "/api/v1/printer-sensor-history/{id}?kinds=nozzle,bed,invalid"
        ))),
        200,
    )
    .await;
    assert_eq!(h["series"].as_array().unwrap().len(), 2);
    assert_eq!(h["series"][0]["sensor_kind"], "bed");
    assert_eq!(h["series"][0]["avg_value"], 22.5);
    assert_eq!(h["series"][1]["data"], json!([]));
    assert_eq!(
        request(s.client.delete(format!("{history}?days=1")), 200).await["deleted"],
        1
    );
    assert_eq!(s.app.db.list("ams_sensor_history").await.unwrap().len(), 4);
}

#[tokio::test]
async fn status_uses_persisted_plate_gate_and_resolves_live_ams_labels() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let url = s.url(&format!("/api/v1/printers/{id}"));
    s.app
        .db
        .update("printers", id, json!({"awaiting_plate_clear":true}))
        .await
        .unwrap();
    snapshot(&s,id,json!({"id":id,"name":"Lab","connected":true,"state":"IDLE","ams":[{"id":2,"serial_number":"ABCD","tray":[{"tray_type":"PLA","tray_color":"00000000"},{"tray_type":"PLA","tray_color":"000000FF"}]}]})).await;
    request(
        s.client
            .put(format!("{url}/ams-labels/2"))
            .json(&json!({"label":"Dry box","ams_serial":"ABCD"})),
        200,
    )
    .await;
    assert_eq!(
        request(s.client.get(format!("{url}/ams-labels")), 200).await,
        json!({"2":"Dry box"})
    );
    let filaments = request(
        s.client
            .get(s.url("/api/v1/printers/available-filaments?model=X1C")),
        200,
    )
    .await;
    assert_eq!(filaments.as_array().unwrap().len(), 1);
    assert_eq!(filaments[0]["color"], "#00000000");
    assert_eq!(
        request(s.client.get(format!("{url}/status")), 200).await["awaiting_plate_clear"],
        true
    );
    request(s.client.post(format!("{url}/clear-plate")), 200).await;
    assert_eq!(
        s.app.db.get("printers", id).await.unwrap()["awaiting_plate_clear"],
        false
    );
    request(s.client.post(format!("{url}/clear-plate")), 400).await;
}

#[tokio::test]
async fn local_profile_notes_and_ht_slot_mappings_survive_reads_and_can_be_cleared() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let url = s.url(&format!("/api/v1/printers/{id}"));
    let notes = format!("{url}/kprofiles/notes");
    for note in ["first", "second", "  "] {
        request(
            s.client
                .put(&notes)
                .json(&json!({"setting_id":"P1","note":note})),
            200,
        )
        .await;
        let result = request(s.client.get(&notes), 200).await;
        let expected = if note.trim().is_empty() {
            json!({})
        } else {
            json!({"P1":note})
        };
        assert_eq!(result["notes"], expected);
    }
    let mapping = format!("{url}/slot-presets/128/0");
    request(
        s.client.put(format!(
            "{mapping}?preset_id=id&preset_name=Basic&preset_source=local"
        )),
        200,
    )
    .await;
    assert_eq!(
        request(s.client.get(format!("{url}/slot-presets")), 200).await["128"]["preset_name"],
        "Basic"
    );
    request(s.client.delete(&mapping), 200).await;
    assert_eq!(request(s.client.get(&mapping), 200).await, Value::Null);
}

#[tokio::test]
async fn api_keys_do_not_receive_access_codes_or_escape_printer_scope() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let other = printer(&s, "moonraker").await;
    let token=request(s.client.post(s.url("/api/v1/api-keys")).json(&json!({"name":"Dashboard","printer_ids":[id],"can_read_status":true,"can_control_printer":true})),200).await;
    let raw = token["key"].as_str().unwrap();
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let url = s.url("/api/v1/printers");
    let list = request(s.client.get(&url).bearer_auth(raw), 200).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], id);
    assert!(list[0].get("access_code").is_none());
    let single = request(
        s.client.get(format!("{url}/{id}")).header("X-API-Key", raw),
        200,
    )
    .await;
    assert!(single.get("access_code").is_none());
    for req in [
        s.client.get(format!("{url}/{other}/files")),
        s.client
            .post(format!("{url}/{other}/emergency-stop"))
            .json(&json!({"confirmed":true})),
        s.client
            .get(s.url(&format!("/api/v1/ams-history/{other}/0"))),
        s.client
            .get(s.url(&format!("/api/v1/firmware/updates/{other}"))),
        s.client
            .patch(format!("{url}/{id}"))
            .json(&json!({"name":"replacement"})),
    ] {
        request(req.bearer_auth(raw), 403).await;
    }
    assert!(s.app.db.list("device_commands").await.unwrap().is_empty());
}

#[tokio::test]
async fn owner_backfill_updates_only_unattributed_records_and_archives_can_be_retained() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let url = s.url(&format!("/api/v1/printers/{id}"));
    let owner = s
        .app
        .db
        .insert("users", json!({"username":"LabOwner"}))
        .await
        .unwrap();
    let other = s
        .app
        .db
        .insert("users", json!({"username":"ExistingOwner"}))
        .await
        .unwrap();
    for (name, uid) in [("one.3mf", Value::Null), ("two.3mf", other["id"].clone())] {
        s.app.db.insert("print_archives",json!({"filename":name,"file_path":name,"file_size":42,"printer_id":id,"created_by_id":uid})).await.unwrap();
    }
    s.app
        .db
        .insert(
            "print_log_entries",
            json!({"printer_id":id,"status":"completed"}),
        )
        .await
        .unwrap();
    request(
        s.client
            .patch(&url)
            .json(&json!({"owner_id":9999,"name":"discarded"})),
        400,
    )
    .await;
    let updated = request(
        s.client
            .patch(&url)
            .json(&json!({"owner_id":owner["id"],"assign_unowned_prints":true})),
        200,
    )
    .await;
    assert_eq!(updated["owner_id"], owner["id"]);
    assert_eq!(updated["name"], "Lab");
    let logs = s.app.db.list("print_log_entries").await.unwrap();
    assert_eq!(logs[0]["created_by_username"], "LabOwner");
    let response = request(s.client.delete(format!("{url}?delete_archives=false")), 200).await;
    assert_eq!(
        response,
        json!({"status":"deleted","archives_deleted":false})
    );
    request(s.client.get(&url), 404).await;
    let archives = s.app.db.list("print_archives").await.unwrap();
    assert_eq!(archives.len(), 2);
    for archive in archives {
        assert!(archive["printer_id"].is_null());
        let expected = if archive["filename"] == "one.3mf" {
            &owner
        } else {
            &other
        };
        assert_eq!(archive["created_by_id"], expected["id"]);
    }
}

#[tokio::test]
async fn firmware_uses_model_catalog_and_refuses_unavailable_or_untrusted_files() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let dir = s.app.data_dir.join("firmware");
    tokio::fs::create_dir_all(&dir).await.unwrap();
    let catalog = json!([
        {"version":"01.10.00.00","download_url":null,"file_available":false,"release_time":"20261104","release_notes":null},
        {"version":"01.09.00.00","download_url":"https://unrelated.invalid/wrong.bin","file_available":true,"release_notes":"example","release_time":null}
    ]);
    tokio::fs::write(
        dir.join("catalog-x1.json"),
        serde_json::to_vec(&catalog).unwrap(),
    )
    .await
    .unwrap();
    snapshot(
        &s,
        id,
        json!({"id":id,"connected":true,"sdcard":true,"firmware_version":"01.9.00.00"}),
    )
    .await;
    let url = s.url("/api/v1/firmware/updates");
    let updates = request(s.client.get(&url), 200).await;
    assert_eq!(updates["updates_available"], 1);
    assert_eq!(updates["updates"][0]["latest_version"], "01.10.00.00");
    assert_eq!(updates["updates"][0]["printer_id"], id);
    let preflight = request(s.client.get(format!("{url}/{id}/prepare")), 200).await;
    assert_eq!(preflight["can_proceed"], false);
    assert_eq!(preflight["sd_card_present"], true);
    request(
        s.client.post(format!(
            "{url}/{id}/upload?version=01.09.00.00&file_path=unexpected"
        )),
        400,
    )
    .await;
    assert!(s.app.db.list("device_commands").await.unwrap().is_empty());
}

#[tokio::test]
async fn cover_serves_the_dispatched_plate_from_the_local_archive() {
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let file = std::fs::File::create(s.app.data_dir.join("sample.3mf")).unwrap();
    let mut writer = ZipWriter::new(file);
    for (name, data) in [
        ("plate_1", "first"),
        ("plate_2", "selected"),
        ("top_2", "top"),
    ] {
        writer
            .start_file(format!("Metadata/{name}.png"), SimpleFileOptions::default())
            .unwrap();
        writer.write_all(data.as_bytes()).unwrap();
    }
    let size = writer.finish().unwrap().metadata().unwrap().len();
    let archive=s.app.db.insert("print_archives",json!({"filename":"sample.3mf","file_path":"sample.3mf","file_size":size,"printer_id":id})).await.unwrap();
    snapshot(&s,id,json!({"id":id,"name":"Lab","connected":true,"state":"RUNNING","subtask_name":"sample","current_archive_id":archive["id"],"current_plate_id":2})).await;
    for (suffix, expected) in [("", "selected"), ("?view=top", "top")] {
        let response = s
            .client
            .get(s.url(&format!("/api/v1/printers/{id}/cover{suffix}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/png");
        assert_eq!(
            response.bytes().await.unwrap().as_ref(),
            expected.as_bytes()
        );
    }
    assert!(s.app.data_dir.join("sample.3mf").is_file());
    assert!(s.app.db.list("device_commands").await.unwrap().is_empty());
}

async fn restricted_user(s: &Server, name: &str, permissions: &[&str]) -> String {
    let password = uuid::Uuid::new_v4().to_string();
    let hash = layercove_rs::auth::hash_password(&password).await.unwrap();
    let db = &s.app.db;
    let user=db.insert("users",json!({"username":name,"password_hash":hash,"is_active":true,"auth_source":"local","role":"user"})).await.unwrap();
    let group = db
        .insert("groups", json!({"name":name,"permissions":permissions}))
        .await
        .unwrap();
    db.insert(
        "user_groups",
        json!({"user_id":user["id"],"group_id":group["id"]}),
    )
    .await
    .unwrap();
    db.set_setting("auth_enabled", "true").await.unwrap();
    let login = request(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":name,"password":password})),
        200,
    )
    .await;
    login["access_token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn probe_validates_credentials_from_json_only() {
    let s = Server::start().await;
    let url = s.url("/api/v1/printers/test");
    let input =
        json!({"ip_address":"127.0.0.1","serial_number":"bad/serial","access_code":"private"});
    let err = request(s.client.post(&url).json(&input), 422).await;
    assert_eq!(err["detail"], "Invalid serial_number");
    let err = request(s.client.post(url).query(&input).json(&json!({})), 422).await;
    assert_eq!(err["detail"], "Invalid ip_address");
}

#[tokio::test]
async fn printer_deletion_retries_failed_photo_cleanup_after_commit() {
    let s = Server::start().await;
    let db = &s.app.db;
    let id = printer(&s, "bambu").await;
    let user = db
        .insert("users", json!({"username":"Tester"}))
        .await
        .unwrap();
    let account=db.insert("slicer_profile_accounts",json!({"source":"standard","remote_account_id":"bundled","sharing_state":"shared","consent_at":layercove_rs::now()})).await.unwrap();
    let profile=db.insert("slicer_profiles",json!({"account_id":account["id"],"profile_type":"filament","remote_profile_id":"fixture","display_name":"Fixture"})).await.unwrap();
    let revision=db.insert("slicer_profile_revisions",json!({"profile_id":profile["id"],"review_state":"approved","content_hash":"a".repeat(64),"content":{}})).await.unwrap();
    let mut dirs = Vec::new();
    for _ in 0..2 {
        let session=db.insert("calibration_sessions",json!({"owner_id":user["id"],"printer_id":id,"filament_profile_id":profile["id"],"filament_revision_id":revision["id"],"nozzle_diameter":0.4,"tool_index":0,"parameters":{},"setting_limits":{},"results":{},"runs":{},"prints":{},"version":1})).await.unwrap();
        dirs.push(
            s.app
                .data_dir
                .join("calibration")
                .join(session["id"].to_string()),
        );
    }
    std::fs::create_dir_all(&dirs[0]).unwrap();
    std::fs::write(dirs[0].join("photo"), b"fixture").unwrap();
    std::fs::write(&dirs[1], b"blocked").unwrap();
    request(
        s.client.delete(s.url(&format!("/api/v1/printers/{id}"))),
        200,
    )
    .await;
    assert!(db.list("calibration_sessions").await.unwrap().is_empty());
    assert!(!dirs[0].exists());
    assert!(dirs[1].is_file());
    std::fs::remove_file(&dirs[1]).unwrap();
    std::fs::create_dir(&dirs[1]).unwrap();
    std::fs::write(dirs[1].join("photo"), b"fixture").unwrap();
    layercove_rs::auth::seed(&s.app).await.unwrap();
    assert!(!dirs[1].exists());
}

#[tokio::test]
async fn invalid_upload_targets_take_precedence_over_multipart_parsing() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let upload = |id: i64| {
        s.client
            .post(s.url(&format!("/api/v1/printers/{id}/moonraker/upload-gcode")))
            .body("malformed")
    };
    request(upload(id + 1), 404).await;
    assert_eq!(
        request(upload(id), 400).await["detail"],
        "Moonraker printer is not connected"
    );
}

// Simulate only the device worker response. No device or network provider runs.
async fn with_device_reply(s: &Server, req: RequestBuilder, expected: u16, result: Value) -> Value {
    let worker = async {
        loop {
            if let Some(cmd) = s
                .app
                .db
                .one("device_commands", json!({"status":"pending"}))
                .await
                .unwrap()
            {
                s.app
                    .db
                    .update(
                        "device_commands",
                        cmd["id"].as_i64().unwrap(),
                        json!({"status":"completed","result":result}),
                    )
                    .await
                    .unwrap();
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    tokio::select! {
        response=request(req,expected)=>response,
        ()=worker=>unreachable!(),
        ()=tokio::time::sleep(std::time::Duration::from_secs(5))=>panic!("printer request stalled"),
    }
}

#[tokio::test]
async fn file_only_user_can_stage_but_cannot_start_prints() {
    let s = Server::start().await;
    let id = printer(&s, "moonraker").await;
    let token = restricted_user(&s, "Uploader", &["printers:files"]).await;
    let upload = |start: &'static str| {
        s.client
            .post(s.url(&format!("/api/v1/printers/{id}/moonraker/upload-gcode")))
            .bearer_auth(&token)
            .multipart(
                Form::new()
                    .part("file", Part::text("G1").file_name("test.gcode"))
                    .text("start", start),
            )
    };
    let staged = with_device_reply(
        &s,
        upload("false"),
        200,
        json!({"success":true,"started":false,"path":"test.gcode"}),
    )
    .await;
    assert_eq!(staged["started"], false);
    with_device_reply(
        &s,
        upload("true"),
        403,
        json!({"success":true,"started":true,"path":"test.gcode"}),
    )
    .await;
    let commands = s.app.db.list("device_commands").await.unwrap();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0]["payload"]["start"], false);
}

#[tokio::test]
async fn history_reader_cannot_delete_ams_telemetry() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let token = restricted_user(&s, "Reader", &["ams_history:read"]).await;
    let url = s.url(&format!("/api/v1/ams-history/{id}"));
    request(s.client.get(format!("{url}/1")).bearer_auth(&token), 200).await;
    request(s.client.delete(url).bearer_auth(token), 403).await;
}

#[tokio::test]
async fn sqlite_ranges_handle_legacy_offsets_in_reads_and_purges() {
    let s = Server::start().await;
    if !matches!(s.app.db, layercove_rs::Db::Sqlite(_)) {
        return;
    }
    let id = printer(&s, "bambu").await;
    let now = Utc::now();
    for h in [1, 3, 2, 72, 48] {
        let at = now - Duration::hours(h);
        let ts = if h == 2 {
            at.to_rfc3339()
        } else {
            format!(
                "{} +03:00",
                (at + Duration::hours(3)).format("%Y-%m-%d %H:%M:%S")
            )
        };
        s.app
            .db
            .insert(
                "ams_sensor_history",
                json!({"printer_id":id,"ams_id":1,"humidity":h,"recorded_at":ts}),
            )
            .await
            .unwrap();
    }
    let url = s.url(&format!("/api/v1/ams-history/{id}"));
    let data = request(s.client.get(format!("{url}/1?hours=4")), 200).await;
    let values = data["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["humidity"].as_f64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(values, [3., 2., 1.]);
    assert_eq!(
        request(s.client.delete(format!("{url}?days=1")), 200).await["deleted"],
        2
    );
    assert_eq!(s.app.db.list("ams_sensor_history").await.unwrap().len(), 3);
}

#[tokio::test]
async fn ams_writes_cannot_target_another_printers_serial() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let other = printer(&s, "moonraker").await;
    snapshot(
        &s,
        id,
        json!({"connected":true,"ams":[{"id":"2","sn":"OWN"}]}),
    )
    .await;
    snapshot(
        &s,
        other,
        json!({"connected":true,"ams":[{"id":2,"serial_number":"OTHER"}]}),
    )
    .await;
    let labels = |key| s.url(&format!("/api/v1/printers/{key}/ams-labels"));
    let url = format!("{}/2", labels(id));
    request(
        s.client
            .put(format!("{}/2", labels(other)))
            .json(&json!({"label":"Protected","ams_serial":"OTHER"})),
        200,
    )
    .await;
    request(
        s.client
            .put(&url)
            .json(&json!({"label":"Wrong","ams_serial":"OTHER"})),
        403,
    )
    .await;
    request(s.client.delete(format!("{url}?ams_serial=OTHER")), 403).await;
    assert_eq!(
        request(s.client.get(labels(other)), 200).await,
        json!({"2":"Protected"})
    );
    request(
        s.client
            .put(&url)
            .json(&json!({"label":"Mine","ams_serial":"OWN"})),
        200,
    )
    .await;
    request(s.client.delete(format!("{url}?ams_serial=OWN")), 200).await;
    assert_eq!(request(s.client.get(labels(id)), 200).await, json!({}));
}

#[tokio::test]
async fn profile_permissions_follow_each_target_before_dispatch() {
    let s = Server::start().await;
    let id = printer(&s, "bambu").await;
    let creator = restricted_user(&s, "Creator", &["kprofiles:create"]).await;
    let editor = restricted_user(&s, "Editor", &["kprofiles:update"]).await;
    let new = json!({"nozzle_id":"HS00-0.4","nozzle_diameter":"0.4","filament_id":"PLA","name":"Copy","k_value":"0.02"});
    let mut slot = new.clone();
    slot["slot_id"] = json!(0);
    let mut setting = new.clone();
    setting["setting_id"] = json!("existing");
    for (batch, body, allowed, denied) in [
        (false, new.clone(), &creator, &editor),
        (true, json!([new]), &creator, &editor),
        (false, slot.clone(), &editor, &creator),
        (false, setting.clone(), &editor, &creator),
        (true, json!([slot, setting]), &editor, &creator),
    ] {
        let suffix = if batch { "/batch" } else { "" };
        let url = s.url(&format!("/api/v1/printers/{id}/kprofiles{suffix}"));
        let post = |token: &str| s.client.post(&url).bearer_auth(token).json(&body);
        snapshot(&s, id, json!({"connected":true})).await;
        with_device_reply(&s, post(allowed), 200, json!({"success":true})).await;
        with_device_reply(&s, post(denied), 403, json!({"success":true})).await;
    }
    for token in [&creator, &editor] {
        let req = s
            .client
            .post(s.url(&format!("/api/v1/printers/{id}/kprofiles/batch")))
            .bearer_auth(token)
            .json(&json!([new, setting]));
        with_device_reply(&s, req, 403, json!({"success":true})).await;
    }
    assert_eq!(s.app.db.list("device_commands").await.unwrap().len(), 5);
}
