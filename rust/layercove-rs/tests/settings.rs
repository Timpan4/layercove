use layercove_rs::testing::Server;
use reqwest::{
    RequestBuilder,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};

async fn send(request: RequestBuilder, expected: u16) -> Value {
    let resp = request.send().await.unwrap();
    let status = resp.status().as_u16();
    let bytes = resp.bytes().await.unwrap();
    assert_eq!(status, expected, "{}", String::from_utf8_lossy(&bytes));
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    }
}

#[tokio::test]
async fn settings_preserve_types_nulls_and_other_domains() {
    let s = Server::start().await;
    let url = s.url("/api/v1/settings/");
    let defaults = send(s.client.get(&url), 200).await;
    assert_eq!(defaults["capture_finish_photo"], true);
    assert_eq!(defaults["default_filament_cost"], 25.0);
    assert_eq!(defaults["session_max_hours"], 24);
    assert_eq!(defaults["ldap_user_filter"], "(sAMAccountName={username})");
    assert_eq!(defaults["pipeline_max_copies"], 50);
    s.app
        .db
        .set_setting("_spools:lease", "protected")
        .await
        .unwrap();
    s.app
        .db
        .set_setting("use_slicer_api", "True")
        .await
        .unwrap();
    let update = json!({"currency":"SEK","local_backup_retention":"9","mqtt_password":"test-secret",
        "ldap_bind_password":"do-not-return","bed_temp_presets":"[50, 80, 110]","open_in_slicer":"orcaslicer",
        "default_printer_id":1,"_spools:lease":"injected","auth_enabled":true});
    let changed = send(s.client.put(&url).json(&update), 200).await;
    assert_eq!(changed["use_slicer_api"], true);
    assert_eq!(changed["local_backup_retention"], 9);
    assert_eq!(changed["open_in_slicer"], "orcaslicer");
    assert_eq!(changed["ldap_bind_password"], "");
    assert_eq!(changed["mqtt_password"], "test-secret");
    assert!(
        s.app
            .db
            .setting("mqtt_password")
            .await
            .unwrap()
            .unwrap()
            .starts_with("fernet:")
    );
    for request in [
        s.client.get(&url).header("x-api-key", "bb_test"),
        s.client.get(&url).bearer_auth("bb_test"),
    ] {
        send(request, 401).await;
    }
    assert!(!changed.to_string().contains("do-not-return"));
    assert!(changed.get("_spools:lease").is_none());
    let partial = send(
        s.client
            .patch(s.url("/api/v1/settings"))
            .json(&json!({"open_in_slicer":null,"default_printer_id":null})),
        200,
    )
    .await;
    assert_eq!(partial["currency"], "SEK");
    assert!(partial["open_in_slicer"].is_null());
    assert_eq!(
        s.app
            .db
            .setting("default_printer_id")
            .await
            .unwrap()
            .as_deref(),
        Some("None")
    );
    let prefs = send(s.client.get(s.url("/api/v1/settings/ui-preferences")), 200).await;
    assert_eq!(prefs["bed_temp_presets"], "[50, 80, 110]");
    assert_eq!(prefs.as_object().unwrap().len(), 16);
    assert!(prefs.get("mqtt_password").is_none());
    for bad in [
        json!({"currency":"BAD","bed_temp_presets":"[0, 0, 141]"}),
        json!({"fan_speed_presets":"[1,2,true]"}),
        json!({"obico_poll_interval":3}),
        json!({"session_max_hours":721}),
        json!({"gcode_snippets":"[]"}),
        json!({"default_sidebar_order":"{\"order\":[123]}"}),
    ] {
        send(s.client.patch(&url).json(&bad), 422).await;
    }
    send(
        s.client
            .patch(&url)
            .json(&json!({"local_login_enabled":false})),
        400,
    )
    .await;
    assert_eq!(send(s.client.get(&url), 200).await["currency"], "SEK");
    let reset = send(s.client.post(s.url("/api/v1/settings/reset")), 200).await;
    assert_eq!(reset["currency"], "USD");
    assert_eq!(
        s.app.db.setting("_spools:lease").await.unwrap().as_deref(),
        Some("protected")
    );
}

#[tokio::test]
async fn read_only_session_can_see_configuration_without_its_secrets() {
    let s = Server::start().await;
    let url = |path: &str| s.url(&format!("/api/v1/{path}"));
    send(s.client.put(url("settings")).json(&json!({"ha_token":"fixture-ha","mqtt_password":"fixture-mqtt","prometheus_token":"fixture-prom"})),200).await;
    let group = s
        .app
        .db
        .one("groups", json!({"name":"Viewers"}))
        .await
        .unwrap()
        .unwrap();
    send(
        s.client.post(url("auth/setup")).json(
            &json!({"auth_enabled":true,"admin_username":"Owner","admin_password":"Demo-123a"}),
        ),
        200,
    )
    .await;
    let login = |name: &str| {
        s.client
            .post(url("auth/login"))
            .json(&json!({"username":name,"password":"Demo-123a"}))
    };
    let admin = send(login("Owner"), 200).await;
    send(
        s.client
            .post(url("users"))
            .bearer_auth(admin["access_token"].as_str().unwrap())
            .json(&json!({"username":"Viewer","password":"Demo-123a","group_ids":[group["id"]]})),
        201,
    )
    .await;
    let viewer = send(login("Viewer"), 200).await;
    let read = send(
        s.client
            .get(url("settings"))
            .bearer_auth(viewer["access_token"].as_str().unwrap()),
        200,
    )
    .await;
    for key in ["ha_token", "mqtt_password", "prometheus_token"] {
        assert_eq!(read[key], "");
        assert_eq!(read[format!("{key}_set")], true);
    }
}

#[tokio::test]
async fn api_keys_have_a_narrow_tariff_write_and_no_secrets() {
    let s = Server::start().await;
    let url = |path: &str| s.url(&format!("/api/v1/{path}"));
    send(s.client.put(url("settings")).json(&json!({"ha_token":"test-ha","mqtt_password":"test-mqtt","virtual_printer_access_code":"87654321","prometheus_token":"test-prom"})),200).await;
    send(
        s.client.post(url("auth/setup")).json(
            &json!({"auth_enabled":true,"admin_username":"Owner","admin_password":"Demo-123a"}),
        ),
        200,
    )
    .await;
    let login = send(
        s.client
            .post(url("auth/login"))
            .json(&json!({"username":"Owner","password":"Demo-123a"})),
        200,
    )
    .await;
    let token = login["access_token"].as_str().unwrap();
    send(s.client.get(url("settings")), 401).await;
    send(s.client.get(url("settings/ui-preferences")), 200).await;
    let tariff = json!({"energy_cost_per_kwh":0.42,"currency":"BAD"});
    for allow in [false, true] {
        let reply=send(s.client.post(url("api-keys")).bearer_auth(token).json(&json!({"name":format!("Tariff-{allow}"),"can_update_energy_cost":allow,"can_read_status":true})),200).await;
        let key = reply["key"].as_str().unwrap();
        let read = send(s.client.get(url("settings")).header("X-Api-Key", key), 200).await;
        let bearer = send(s.client.get(url("settings")).bearer_auth(key), 200).await;
        assert_eq!(bearer, read);
        send(s.client.get(url("settings/backup")).bearer_auth(key), 403).await;
        for field in [
            "ha_token",
            "mqtt_password",
            "virtual_printer_access_code",
            "prometheus_token",
            "ldap_bind_password",
        ] {
            assert_eq!(read[field], "");
        }
        send(s.client.get(url("support/bundle")).bearer_auth(key), 403).await;
        send(
            s.client
                .patch(url("settings"))
                .bearer_auth(key)
                .json(&tariff),
            403,
        )
        .await;
        let updated = send(
            s.client
                .post(url("settings/electricity-price"))
                .bearer_auth(key)
                .json(&tariff),
            if allow { 200 } else { 403 },
        )
        .await;
        if allow {
            assert_eq!(updated["energy_cost_per_kwh"], 0.42);
            assert_eq!(updated["currency"], "USD");
            assert_eq!(updated["mqtt_password"], "");
            send(
                s.client
                    .post(url("settings/electricity-price"))
                    .bearer_auth(key)
                    .json(&json!({"energy_cost_per_kwh":-1})),
                422,
            )
            .await;
        }
    }
}

#[tokio::test]
async fn integration_preferences_and_read_only_updates() {
    let s = Server::start().await;
    let url = |path: &str| s.url(&format!("/api/v1/{path}"));
    let enabled = send(
        s.client.put(url("settings/spoolman")).json(
            &json!({"spoolman_enabled":"true","spoolman_sync_mode":"manual","auth_enabled":"true"}),
        ),
        200,
    )
    .await;
    assert_eq!(enabled["spoolman_enabled"], "true");
    assert_eq!(enabled["spoolman_report_partial_usage"], "true");
    assert_eq!(
        send(s.client.get(url("settings")), 200).await["spoolman_enabled"],
        true
    );
    let vp = url("settings/virtual-printer");
    send(
        s.client
            .put(&vp)
            .query(&[("mode", "proxy"), ("enabled", "true")]),
        400,
    )
    .await;
    let config = send(
        s.client
            .put(&vp)
            .query(&[("mode", "print_queue"), ("access_code", "87654321")]),
        200,
    )
    .await;
    assert_eq!(config["mode"], "queue");
    assert_eq!(config["access_code_set"], true);
    assert!(!config.to_string().contains("87654321"));
    let version = send(s.client.get(url("updates/version")), 200).await;
    assert_eq!(version["repo"], "Timpan4/layercove");
    s.app
        .db
        .set_setting("check_updates", "false")
        .await
        .unwrap();
    let update = send(s.client.get(url("updates/check")), 200).await;
    assert_eq!(update["current_version"], version["version"]);
    assert_eq!(update["message"], "Update checks are disabled");
    assert!(matches!(
        s.client
            .post(url("updates/apply"))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404 | 405
    ));
}

#[tokio::test]
async fn external_links_reorder_and_serve_only_their_own_icons() {
    let s = Server::start().await;
    let url = s.url("/api/v1/external-links");
    send(
        s.client
            .post(&url)
            .json(&json!({"name":"Bad","url":"javascript:alert(1)"})),
        422,
    )
    .await;
    let create = |name: &str| {
        s.client.post(&url).json(&json!({"name":name,"url":"https://example.invalid","open_in_new_tab":true,"custom_icon":"../layercove.db"}))
    };
    let first = send(create("First"), 200).await;
    let second = send(create("Second"), 200).await;
    assert_eq!(first["open_in_new_tab"], true);
    assert!(first["custom_icon"].is_null());
    let sorted = send(
        s.client
            .put(format!("{url}/reorder"))
            .json(&json!({"ids":[second["id"],first["id"]]})),
        200,
    )
    .await;
    assert_eq!(sorted[0]["name"], "Second");
    let link = format!("{url}/{}", first["id"]);
    let icon = format!("{link}/icon");
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    send(
        s.client
            .post(&icon)
            .multipart(upload("icon.svg", svg.as_bytes().to_vec())),
        200,
    )
    .await;
    let response = s.client.get(&icon).send().await.unwrap();
    assert_eq!(response.headers()["cache-control"], "private, no-store");
    assert_eq!(response.text().await.unwrap(), svg);
    send(s.client.delete(&icon), 200).await;
    send(s.client.get(&icon), 404).await;
    send(s.client.delete(&link), 200).await;
    assert_eq!(
        send(s.client.get(&url), 200)
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

fn upload(name: &str, bytes: Vec<u8>) -> Form {
    Form::new().part("file", Part::bytes(bytes).file_name(name.to_owned()))
}

#[tokio::test]
async fn log_search_health_debug_sessions_and_support_zip_remove_secrets() {
    let s = Server::start().await;
    let url = |path: &str| s.url(&format!("/api/v1/{path}"));
    let printer=s.app.db.insert("printers",json!({"name":"Private-name","provider":"moonraker","model":"Local","ip_address":"192.168.10.21"})).await.unwrap();
    let encrypted = s.app.encrypt("private-api-secret").unwrap();
    s.app.db.insert("moonraker_printer_configs",json!({"printer_id":printer["id"],"base_url":"http://192.168.10.21:7125","api_key_ciphertext":encrypted})).await.unwrap();
    let dir = s.app.data_dir.join("logs");
    std::fs::create_dir_all(&dir).unwrap();
    let log = format!(
        "2026-01-01 10:00:00,000 INFO [layercove] started\n2026-01-01 10:00:01,000 ERROR [db] Private-name 192.168.10.21 private-api-secret\n  database is locked {encrypted}\n2026-01-01 10:00:02,000 WARNING [backend.app.services.bambu_ftp] FTP connection permission error x@test.example\n"
    );
    let log = log.replace(
        "database is locked",
        &format!(
            "database is locked {} {}",
            s.app.encryption_key, s.app.jwt_secret
        ),
    );
    std::fs::write(dir.join("bambuddy.log"), log).unwrap();
    let clean = |body: &str| {
        for value in [
            "Private-name",
            "192.168.10.21",
            "x@test.example",
            "private-api-secret",
            &encrypted,
            s.app.encryption_key.as_ref(),
            s.app.jwt_secret.as_ref(),
        ] {
            assert!(!body.contains(value), "unredacted support output");
        }
    };
    let logs = send(
        s.client.get(url("support/logs?level=error&search=LOCKED")),
        200,
    )
    .await;
    assert_eq!(logs["total_in_file"], 4);
    assert_eq!(logs["filtered_count"], 1);
    assert!(
        logs["entries"][0]["message"]
            .as_str()
            .unwrap()
            .contains("[MOONRAKER_API_KEY]")
    );
    clean(&logs.to_string());
    let health = send(s.client.get(url("system/health")), 200).await;
    assert_eq!(
        health["summary"],
        json!({"total":2,"layer8":1,"environment":1,"bug":0})
    );
    assert_eq!(health["findings"][0]["signature_id"], "ftp-auth-rejected");
    clean(&health.to_string());
    send(s.client.get(url("support/bundle")), 400).await;
    let start = send(s.client.post(url("bug-report/start-logging")), 200).await;
    assert_eq!(start, json!({"started":true,"was_debug":false}));
    let zip = s
        .client
        .get(url("support/bundle"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
    for file in ["support-info.json", "bambuddy.log"] {
        let mut content = String::new();
        archive
            .by_name(file)
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        clean(&content);
        if file.ends_with(".json") {
            assert_eq!(
                serde_json::from_str::<Value>(&content).unwrap()["printers"][0]["provider"],
                "moonraker"
            );
        }
    }
    let stopped = send(
        s.client
            .post(url("bug-report/stop-logging?was_debug=false")),
        200,
    )
    .await;
    assert!(
        stopped["logs"]
            .as_str()
            .unwrap()
            .contains("database is locked")
    );
    clean(&stopped.to_string());
    assert_eq!(
        send(s.client.get(url("support/debug-logging")), 200).await["enabled"],
        false
    );
    send(s.client.delete(url("support/logs")), 200).await;
    assert_eq!(
        send(s.client.get(url("support/logs")), 200).await["total_in_file"],
        0
    );
}

#[tokio::test]
async fn host_statistics_and_sponsor_milestones_use_actual_runs() {
    let s = Server::start().await;
    let url = |path: &str| s.url(&format!("/api/v1/{path}"));
    for _ in 0..10 {
        s.app
            .db
            .insert(
                "print_log_entries",
                json!({"status":"completed","duration_seconds":370,"filament_used_grams":125.0}),
            )
            .await
            .unwrap();
    }
    let archive = s.app.data_dir.join("archive/library/files");
    std::fs::create_dir_all(&archive).unwrap();
    std::fs::write(archive.join("model.stl"), [1_u8; 200]).unwrap();
    let system = send(s.client.get(url("system/info")), 200).await;
    assert_eq!(system["storage"]["archive_size_bytes"], 200);
    assert_eq!(system["database"]["total_print_time_seconds"], 3700);
    assert_eq!(system["database"]["total_filament_kg"], 1.25);
    let expected_engine = match &s.app.db {
        layercove_rs::Db::Postgres(_) => "PostgreSQL",
        layercove_rs::Db::Sqlite(_) => "SQLite",
    };
    assert_eq!(system["database"]["engine"], expected_engine);
    assert!(system["memory"]["total_bytes"].as_u64().unwrap() > 0);
    assert!(system["storage"]["disk_total_bytes"].as_u64().unwrap() > 0);
    let usage = send(s.client.get(url("system/storage-usage?refresh=true")), 200).await;
    assert!(
        usage["categories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["key"] == "library_files" && c["bytes"] == 200)
    );
    let second = Server::with_app(s.app.clone()).await;
    let cached = send(
        second
            .client
            .get(second.url("/api/v1/system/storage-usage")),
        200,
    )
    .await;
    assert_eq!(cached["cache"]["hit"], true);
    let check = url("sponsor-prompt/check");
    let prompt = send(s.client.get(&check), 200).await;
    assert_eq!(prompt["milestone"], "prints-10");
    assert_eq!(prompt["payload"]["count"], 10);
    send(
        s.client
            .post(url("sponsor-prompt/dismiss"))
            .json(&json!({"milestone":"prints-10"})),
        204,
    )
    .await;
    assert_eq!(send(s.client.get(&check), 200).await["show"], false);
}

#[tokio::test]
async fn backup_restores_children_moved_to_newer_folders_and_advances_ids() {
    let s = Server::start().await;
    let db = &s.app.db;
    let child = db
        .insert("library_folders", json!({"name":"Earlier"}))
        .await
        .unwrap();
    let parent = db
        .insert("library_folders", json!({"name":"Later"}))
        .await
        .unwrap();
    let child_id = child["id"].as_i64().unwrap();
    let parent_id = parent["id"].as_i64().unwrap();
    let moved = db
        .update(
            "library_folders",
            child_id,
            json!({"parent_id":parent_id,"updated_at":"2020-01-02T03:04:05"}),
        )
        .await
        .unwrap();
    // Imported history can carry an explicit, out-of-order retry relationship.
    db.insert("pipeline_runs", json!({"id":93,"status":"completed"}))
        .await
        .unwrap();
    db.insert(
        "pipeline_runs",
        json!({"id":47,"status":"completed","parent_run_id":93}),
    )
    .await
    .unwrap();
    let snapshot = s
        .client
        .get(s.url("/api/v1/settings/backup"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    db.delete("library_folders", parent_id).await.unwrap();
    assert_eq!(db.count("library_folders", json!({})).await.unwrap(), 0);
    let request = s
        .client
        .post(s.url("/api/v1/settings/restore"))
        .multipart(upload("moved-folders.zip", snapshot.to_vec()));
    assert_eq!(send(request, 200).await["success"], true);
    let restored = db.get("library_folders", child_id).await.unwrap();
    assert_eq!(restored["parent_id"], parent_id);
    assert_eq!(restored["updated_at"], moved["updated_at"]);
    assert_eq!(
        db.get("pipeline_runs", 47).await.unwrap()["parent_run_id"],
        93
    );
    let next_run = db
        .insert("pipeline_runs", json!({"status":"completed"}))
        .await
        .unwrap();
    assert!(next_run["id"].as_i64().unwrap() > 93);
    let next = db
        .insert("library_folders", json!({"name":"After"}))
        .await
        .unwrap();
    assert!(next["id"].as_i64().unwrap() > parent_id);
}

#[tokio::test]
async fn portable_backup_reencrypts_user_cloud_profiles_for_the_destination() {
    let source = Server::start().await;
    let destination = Server::start().await;
    let mut origin = source.app.clone();
    origin.encryption_key = fernet::Fernet::generate_key().into();
    std::fs::write(
        origin.data_dir.join(".mfa_encryption_key"),
        fernet::Fernet::generate_key().as_bytes(),
    )
    .unwrap();
    let fields = [
        "cloud_token",
        "orca_cloud_token",
        "orca_cloud_refresh_token",
        "orca_cloud_pending_verifier",
        "orca_cloud_pending_state",
    ];
    let mut user = json!({"username":"test-account"});
    for field in fields {
        user[field] = json!(origin.encrypt("profile-fixture").unwrap());
    }
    let owner = origin.db.insert("users", user).await.unwrap();
    let server = Server::with_app(origin).await;
    let backup = server
        .client
        .get(server.url("/api/v1/settings/backup"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let restore = destination
        .client
        .post(destination.url("/api/v1/settings/restore"))
        .multipart(upload("portable.zip", backup.to_vec()));
    assert_eq!(send(restore, 200).await["success"], true);
    let restored = destination
        .app
        .db
        .get("users", owner["id"].as_i64().unwrap())
        .await
        .unwrap();
    for field in fields {
        let value = restored[field].as_str().unwrap();
        assert!(value.starts_with("fernet:"));
        assert_eq!(destination.app.decrypt(value).unwrap(), "profile-fixture");
    }
}

#[tokio::test]
async fn backup_rejects_bad_sources_and_restores_files_and_manual_prints() {
    let s = Server::start().await;
    let restore = |bytes| {
        s.client
            .post(s.url("/api/v1/settings/restore"))
            .multipart(upload("restore.zip", bytes))
    };
    s.app.db.set_setting("currency", "SEK").await.unwrap();
    let printer = s
        .app
        .db
        .insert("printers", json!({"name":"Private","provider":"moonraker"}))
        .await
        .unwrap();
    let secret = s.app.encrypt("fixture-key").unwrap();
    s.app.db.insert("moonraker_printer_configs",json!({"printer_id":printer["id"],"base_url":"http://192.168.10.11:7125","api_key_ciphertext":secret})).await.unwrap();
    s.app.db.insert("device_commands",json!({"printer_id":printer["id"],"operation":"status","payload":{},"status":"pending"})).await.unwrap();
    s.app
        .db
        .insert(
            "print_queue",
            json!({"status":"pending","manual_start":false}),
        )
        .await
        .unwrap();
    let dir = s.app.data_dir.join("archive");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("model.3mf"), b"original").unwrap();
    let backup = s
        .client
        .get(s.url("/api/v1/settings/backup"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&backup)).unwrap();
    assert!(zip.by_name("layercove.db").unwrap().size() > 1024);
    assert_eq!(zip.by_name("archive/model.3mf").unwrap().size(), 8);
    s.app.db.set_setting("currency", "EUR").await.unwrap();
    std::fs::write(dir.join("model.3mf"), b"changed").unwrap();
    let mut snapshot = Vec::new();
    zip.by_name("layercove.db")
        .unwrap()
        .read_to_end(&mut snapshot)
        .unwrap();
    for name in [
        "bambuddy.db",
        "archive/../../escape",
        "layercove.db",
        ".mfa_encryption_key",
    ] {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        if name == ".mfa_encryption_key" {
            archive
                .write_all(fernet::Fernet::generate_key().as_bytes())
                .unwrap();
        } else {
            archive.write_all(b"malformed").unwrap();
        }
        if name != "layercove.db" {
            archive
                .start_file("layercove.db", zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(&snapshot).unwrap();
        }
        send(restore(archive.finish().unwrap().into_inner()), 400).await;
        assert_eq!(
            s.app.db.setting("currency").await.unwrap().as_deref(),
            Some("EUR")
        );
        assert_eq!(std::fs::read(dir.join("model.3mf")).unwrap(), b"changed");
    }
    // A later invalid data directory must undo an earlier file swap, too.
    let existing = s
        .app
        .db
        .insert("projects", json!({"name":"Since backup"}))
        .await
        .unwrap();
    let mut invalid = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("layercove.db", snapshot.as_slice()),
        ("archive/model.3mf", b"replacement".as_slice()),
        ("icons", b"not a directory".as_slice()),
    ] {
        invalid
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        invalid.write_all(content).unwrap();
    }
    send(restore(invalid.finish().unwrap().into_inner()), 400).await;
    let another = s
        .app
        .db
        .insert("projects", json!({"name":"After rollback"}))
        .await
        .unwrap();
    assert!(another["id"].as_i64().unwrap() > existing["id"].as_i64().unwrap());
    assert_eq!(
        s.app.db.setting("currency").await.unwrap().as_deref(),
        Some("EUR")
    );
    assert_eq!(std::fs::read(dir.join("model.3mf")).unwrap(), b"changed");
    assert_eq!(
        s.app.db.count("device_commands", json!({})).await.unwrap(),
        1
    );
    assert_eq!(send(restore(backup.to_vec()), 200).await["success"], true);
    assert_eq!(
        s.app.db.count("device_commands", json!({})).await.unwrap(),
        0
    );
    let restored = s.app.db.list("moonraker_printer_configs").await.unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(
        s.app
            .decrypt(restored[0]["api_key_ciphertext"].as_str().unwrap())
            .unwrap(),
        "fixture-key"
    );
    assert_eq!(
        s.app.db.setting("currency").await.unwrap().as_deref(),
        Some("SEK")
    );
    assert_eq!(std::fs::read(dir.join("model.3mf")).unwrap(), b"original");
    assert_eq!(
        s.app.db.list("print_queue").await.unwrap()[0]["manual_start"],
        true
    );
}

#[tokio::test]
async fn tracing_flushes_to_shared_log_and_does_not_follow_links() {
    use tracing_subscriber::prelude::*;
    let s = Server::start().await;
    let mut app = s.app.clone();
    app.shutdown = tokio_util::sync::CancellationToken::new();
    let stop = app.shutdown.clone();
    let subscriber = tracing_subscriber::registry().with(layercove_rs::settings::log_layer());
    let _subscriber = tracing::subscriber::set_default(subscriber);
    let worker = layercove_rs::settings::worker(app);
    tokio::pin!(worker);
    tokio::select! {
        biased;
        result=&mut worker=>panic!("log worker exited before shutdown: {result:?}"),
        _=async{
            tracing::warn!(target:"layercove_rs::camera","TraceFixture credential password=sample-private");
            stop.cancel();
        }=>{}
    }
    tokio::time::timeout(std::time::Duration::from_secs(3), worker)
        .await
        .unwrap()
        .unwrap();
    let url = s.url("/api/v1/support/logs");
    let entries = send(s.client.get(&url).query(&[("search", "tracefixture")]), 200).await;
    assert_eq!(entries["filtered_count"], 1);
    assert_eq!(entries["entries"][0]["level"], "WARNING");
    assert!(!entries.to_string().contains("sample-private"));

    #[cfg(unix)]
    {
        let dir = s.app.data_dir.join("logs");
        let target = s.app.data_dir.join("protected");
        std::fs::write(&target, b"must stay").unwrap();
        let log = dir.join("bambuddy.log");
        std::fs::rename(&log, dir.join("preserved.log")).unwrap();
        std::os::unix::fs::symlink(&target, &log).unwrap();
        assert!(
            !s.client
                .delete(url)
                .send()
                .await
                .unwrap()
                .status()
                .is_success()
        );
        assert_eq!(std::fs::read(target).unwrap(), b"must stay");
    }
}

#[tokio::test]
async fn general_settings_clear_slots_only_when_leaving_spoolman() {
    let s = Server::start().await;
    let printer = s
        .app
        .db
        .insert("printers", json!({"name":"Local","provider":"moonraker"}))
        .await
        .unwrap();
    let url = s.url("/api/v1/settings");
    for method in [reqwest::Method::PUT, reqwest::Method::PATCH] {
        s.app
            .db
            .set_setting("spoolman_enabled", "true")
            .await
            .unwrap();
        s.app
            .db
            .insert(
                "spoolman_slot_assignments",
                json!({"printer_id":printer["id"],"ams_id":0,"tray_id":1,"spoolman_spool_id":15}),
            )
            .await
            .unwrap();
        for enabled in [true, false] {
            send(
                s.client
                    .request(method.clone(), &url)
                    .json(&json!({"spoolman_enabled":enabled})),
                200,
            )
            .await;
            assert_eq!(
                s.app
                    .db
                    .list("spoolman_slot_assignments")
                    .await
                    .unwrap()
                    .len(),
                usize::from(enabled)
            );
        }
    }
}

#[tokio::test]
async fn backup_replaces_populated_directories_with_empty_ones() {
    let s = Server::start().await;
    let paths = ["archive", "icons", "projects/nested"].map(|p| s.app.data_dir.join(p));
    for path in &paths {
        std::fs::create_dir_all(path).unwrap();
    }
    let backup = s
        .client
        .get(s.url("/api/v1/settings/backup"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    for path in &paths {
        std::fs::write(path.join("new"), b"later").unwrap();
    }
    let restore = || {
        s.client
            .post(s.url("/api/v1/settings/restore"))
            .multipart(upload("empty.zip", backup.to_vec()))
    };
    let other = std::fs::File::options()
        .read(true)
        .write(true)
        .open(s.app.data_dir.join(".layercove-storage.lock"))
        .unwrap();
    other.try_lock_shared().unwrap();
    send(restore(), 409).await;
    assert!(paths[0].join("new").is_file());
    other.unlock().unwrap();
    other.try_lock().unwrap();
    send(s.client.get(s.url("/api/v1/settings")), 503).await;
    drop(other);
    send(restore(), 200).await;
    let marker = s
        .app
        .db
        .one("app_metadata", json!({"key":"restore_id"}))
        .await
        .unwrap()
        .unwrap();
    assert!(uuid::Uuid::parse_str(marker["value"].as_str().unwrap()).is_ok());
    for path in &paths {
        assert_eq!(std::fs::read_dir(path).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn startup_replays_interrupted_restore_according_to_database_commit() {
    use std::fs;
    for committed in [false, true] {
        let volume = tempfile::tempdir().unwrap();
        let base = volume.path();
        let url = format!("sqlite://{}", base.join("layercove.db").display());
        let app = layercove_rs::App::open(base, &url).await.unwrap();
        let pending = base.join(".layercove-restore-pending");
        let id = uuid::Uuid::new_v4().to_string();
        fs::create_dir(&pending).unwrap();
        fs::write(
            pending.join("journal.json"),
            json!({"id":id,"dirs":{"archive":true,"icons":false}}).to_string(),
        )
        .unwrap();
        fs::create_dir(pending.join("old-archive")).unwrap();
        fs::write(pending.join("old-archive/item"), "old").unwrap();
        fs::create_dir(base.join("archive")).unwrap();
        fs::write(base.join("archive/item"), "new").unwrap();
        fs::create_dir(base.join("icons")).unwrap();
        if committed {
            app.db
                .insert("app_metadata", json!({"key":"restore_id","value":id}))
                .await
                .unwrap();
        }
        drop(app);
        let (one, two) = tokio::join!(
            layercove_rs::App::open(base, &url),
            layercove_rs::App::open(base, &url)
        );
        for reopened in [one, two] {
            let _app = reopened.unwrap();
            assert_eq!(
                fs::read_to_string(base.join("archive/item")).unwrap(),
                if committed { "new" } else { "old" }
            );
            assert_eq!(base.join("icons").exists(), committed);
            assert!(!pending.exists());
        }
    }
}

#[tokio::test]
async fn incomplete_rollback_blocks_requests_until_recovery_can_retry() {
    use std::fs;
    let volume = tempfile::tempdir().unwrap();
    let base = volume.path();
    let url = format!("sqlite://{}", base.join("layercove.db").display());
    let s = Server::with_app(layercove_rs::App::open(base, &url).await.unwrap()).await;
    let pending = base.join(".layercove-restore-pending");
    fs::create_dir(&pending).unwrap();
    fs::write(
        pending.join("journal.json"),
        json!({"id":uuid::Uuid::new_v4(),"dirs":{"archive":true,"icons":true}}).to_string(),
    )
    .unwrap();
    for dir in ["archive", "icons"] {
        fs::create_dir(pending.join(format!("old-{dir}"))).unwrap();
        fs::write(pending.join(format!("old-{dir}/item")), "old").unwrap();
    }
    fs::create_dir(base.join("archive")).unwrap();
    fs::create_dir(pending.join("icons")).unwrap();
    fs::write(base.join("icons"), "obstruction").unwrap();
    assert!(layercove_rs::App::open(base, &url).await.is_err());
    assert!(pending.is_dir());
    send(s.client.get(s.url("/api/v1/settings")), 503).await;
    fs::remove_file(base.join("icons")).unwrap();
    let _app = layercove_rs::App::open(base, &url).await.unwrap();
    for dir in ["archive", "icons"] {
        assert_eq!(
            fs::read_to_string(base.join(dir).join("item")).unwrap(),
            "old"
        );
    }
    send(s.client.get(s.url("/api/v1/settings")), 200).await;
}
