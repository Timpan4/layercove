use layercove_rs::testing::Server;
use reqwest::{
    RequestBuilder,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

async fn send(req: RequestBuilder, expected: u16) -> Value {
    let resp = req.send().await.unwrap();
    let status = resp.status();
    let body = resp.text().await.unwrap();
    assert_eq!(status, expected, "{body}");
    serde_json::from_str(&body).unwrap()
}

fn upload(name: &'static str, data: Vec<u8>) -> Form {
    Form::new().part("file", Part::bytes(data).file_name(name))
}

#[tokio::test]
async fn project_runs_queue_links_and_timeline() {
    let s = Server::start().await;
    let projects = s.url("/api/v1/projects");
    let p = send(
        s.client.post(format!("{projects}/")).json(&json!({
            "name":"Gears", "target_count":5, "target_parts_count":12,
            "url":" https://example.invalid/gears ", "is_template":true
        })),
        200,
    )
    .await;
    assert_eq!(p["url"], "https://example.invalid/gears");
    assert_eq!(p["is_template"], false);
    let base = format!("{projects}/{}", p["id"]);
    let db = &s.app.db;
    let user = db
        .insert(
            "users",
            json!({"username":"designer","password_hash":"dummy","role":"user"}),
        )
        .await
        .unwrap();
    let archive = db
        .insert(
            "print_archives",
            json!({
                "created_by_id":user["id"],"print_name":"Pinion","filename":"gear.3mf",
                "file_path":"archive/gear.3mf","file_size":128,"status":"completed",
                "quantity":3,"print_time_seconds":3600,"created_at":"2025-03-01T04:05:06"
            }),
        )
        .await
        .unwrap();
    let aid = &archive["id"];
    for status in ["completed", "aborted", "completed"] {
        db.insert(
            "print_log_entries",
            json!({
                "archive_id":aid,"status":status,"duration_seconds":1800,
                "filament_used_grams":7.5,"cost":2.5,"energy_kwh":0.1,"energy_cost":0.05
            }),
        )
        .await
        .unwrap();
    }
    db.insert(
        "print_log_entries",
        json!({"status":"completed","duration_seconds":9000}),
    )
    .await
    .unwrap();
    let queue = db
        .insert(
            "print_queue",
            json!({
                "archive_id":aid,"status":"pending","position":3,"created_at":"2025-03-02T03:04:05"
            }),
        )
        .await
        .unwrap();
    let add = send(
        s.client
            .post(format!("{base}/add-archives"))
            .json(&json!({"archive_ids":[aid,9999]})),
        200,
    )
    .await;
    assert_eq!(add["message"], "Added 1 archives to project");
    send(
        s.client
            .post(format!("{base}/add-queue"))
            .json(&json!({"queue_item_ids":[queue["id"]]})),
        200,
    )
    .await;
    let a = send(
        s.client.get(format!("{base}/archives?limit=1&offset=0")),
        200,
    )
    .await;
    assert_eq!(a[0]["created_by_username"], "designer");
    assert_eq!(a[0]["project_name"], "Gears");
    assert_eq!(
        send(s.client.get(format!("{base}/queue")), 200).await[0]["id"],
        queue["id"]
    );
    let stats = send(s.client.get(&base), 200).await;
    assert_eq!(
        stats["stats"],
        json!({
            "total_archives":3,"total_items":9,"completed_prints":6,"failed_prints":1,
            "queued_prints":1,"in_progress_prints":0,"total_print_time_hours":1.5,
            "total_filament_grams":22.5,"progress_percent":60.0,"parts_progress_percent":50.0,
            "estimated_cost":7.5,"total_energy_kwh":0.3,"total_energy_cost":0.15,
            "remaining_prints":2,"remaining_parts":6,"bom_total_items":0,
            "bom_completed_items":0,"bom_cost":0.0
        })
    );
    let list = send(s.client.get(format!("{projects}/?status=active")), 200).await;
    assert_eq!(list[0]["archive_count"], 3);
    assert_eq!(list[0]["completed_count"], 6);
    assert_eq!(list[0]["failed_count"], 1);
    assert_eq!(list[0]["queue_count"], 1);
    assert_eq!(list[0]["archives"][0]["id"], *aid);
    let timeline = send(s.client.get(format!("{base}/timeline?limit=3")), 200).await;
    assert_eq!(timeline[0]["event_type"], "project_created");
    assert_eq!(timeline[1]["event_type"], "queued");
    assert_eq!(timeline[1]["description"], "Pinion");
    assert_eq!(timeline[2]["metadata"]["print_time_hours"], 1.0);
    send(
        s.client
            .post(format!("{base}/remove-archives"))
            .json(&json!({"archive_ids":[aid]})),
        200,
    )
    .await;
    assert_eq!(
        send(s.client.get(&base), 200).await["stats"]["total_archives"],
        0
    );
    send(s.client.delete(&base), 200).await;
    assert_eq!(
        db.get("print_queue", queue["id"].as_i64().unwrap())
            .await
            .unwrap()["project_id"],
        Value::Null
    );
    send(s.client.get(&base), 404).await;
}

#[tokio::test]
async fn subprojects_bom_templates_and_updates() {
    let s = Server::start().await;
    let url = s.url("/api/v1/projects");
    let create = |body: Value| s.client.post(&url).json(&body);
    send(
        create(json!({"name":"Test","url":"javascript:alert(1)"})),
        422,
    )
    .await;
    send(create(json!({"name":"Test","parent_id":999})), 400).await;
    let parent = send(create(json!({"name":"Main"})), 200).await;
    let project = send(
        create(json!({
            "name":"Parts","parent_id":parent["id"],"url":"https://example.invalid","budget":10.0
        })),
        200,
    )
    .await;
    assert_eq!(project["parent_name"], "Main");
    let base = format!("{url}/{}", project["id"]);
    let root = format!("{url}/{}", parent["id"]);
    assert_eq!(
        send(s.client.get(&root), 200).await["children"][0]["name"],
        "Parts"
    );
    send(
        s.client.patch(&base).json(&json!({"status":"unknown"})),
        400,
    )
    .await;
    send(
        s.client
            .patch(&base)
            .json(&json!({"parent_id":project["id"]})),
        400,
    )
    .await;
    let patch = send(
        s.client
            .patch(&base)
            .json(&json!({"status":"completed","priority":"urgent","url":null,"budget":null})),
        200,
    )
    .await;
    assert!(patch["url"].is_null() && patch["budget"].is_null());
    assert_eq!(patch["status"], "completed");
    let item = send(
        s.client.post(format!("{base}/bom")).json(
            &json!({"name":"Bolt","quantity_needed":4,"quantity_acquired":4,"unit_price":1.25}),
        ),
        200,
    )
    .await;
    assert_eq!(item["is_complete"], false);
    let item_url = format!("{base}/bom/{}", item["id"]);
    send(s.client.delete(format!("{root}/bom/{}", item["id"])), 404).await;
    let updated = send(
        s.client
            .patch(&item_url)
            .json(&json!({"quantity_acquired":4})),
        200,
    )
    .await;
    assert_eq!(updated["is_complete"], true);
    let totals = send(s.client.get(&base), 200).await;
    assert_eq!(totals["stats"]["bom_cost"], 5.0);
    assert_eq!(totals["stats"]["bom_completed_items"], 1);
    let template = send(s.client.post(format!("{base}/create-template")), 200).await;
    assert_eq!(template["is_template"], true);
    assert_eq!(
        send(s.client.get(format!("{url}/templates/")), 200).await[0]["name"],
        "Parts (Template)"
    );
    let copy = send(
        s.client
            .post(format!("{url}/from-template/{}?name=Copy", template["id"])),
        200,
    )
    .await;
    assert_eq!(copy["name"], "Copy");
    assert_eq!(copy["template_source_id"], template["id"]);
    let copied = send(s.client.get(format!("{url}/{}/bom", copy["id"])), 200).await;
    assert_eq!(copied[0]["quantity_acquired"], 0);
    assert_eq!(copied[0]["quantity_needed"], 4);
    send(s.client.delete(item_url), 200).await;
    send(s.client.delete(root), 200).await;
    assert!(send(s.client.get(base), 200).await["parent_id"].is_null());
}

#[tokio::test]
async fn attachments_and_covers_are_independent_across_listeners() {
    let s = Server::start().await;
    let peer = Server::with_app(s.app.clone()).await;
    let p = send(
        s.client
            .post(s.url("/api/v1/projects"))
            .json(&json!({"name":"Photos"})),
        200,
    )
    .await;
    let path = format!("/api/v1/projects/{}", p["id"]);
    let cover = s.url(&format!("{path}/cover-image"));
    let attachments = s.url(&format!("{path}/attachments"));
    let add = |name| {
        s.client
            .post(&attachments)
            .multipart(upload(name, b"part".to_vec()))
    };
    send(add("bad.exe"), 400).await;
    let (a, b) = tokio::join!(send(add("a.stl"), 200), send(add("b.stl"), 200));
    let name = a["filename"].as_str().unwrap();
    let file = peer.url(&format!("{path}/attachments/{name}"));
    let get = peer.client.get(&file).send().await.unwrap();
    assert_eq!(get.headers()["content-type"], "application/octet-stream");
    assert!(
        get.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("a.stl")
    );
    assert_eq!(get.text().await.unwrap(), "part");
    send(
        s.client.post(&cover).multipart(upload("doc.pdf", vec![])),
        400,
    )
    .await;
    let old = send(
        s.client
            .post(&cover)
            .multipart(upload("a.png", b"old".to_vec())),
        200,
    )
    .await;
    let dir = s
        .app
        .data_dir
        .join(format!("archive/projects/{}/attachments", p["id"]));
    let old = dir.join(old["filename"].as_str().unwrap());
    assert!(old.is_file());
    send(
        s.client
            .post(&cover)
            .multipart(upload("new.jpg", b"new".to_vec())),
        200,
    )
    .await;
    assert!(!old.exists());
    let get = peer
        .client
        .get(peer.url(&format!("{path}/cover-image")))
        .send()
        .await
        .unwrap();
    assert_eq!(get.headers()["content-type"], "image/jpeg");
    assert_eq!(get.headers()["cache-control"], "private, no-store");
    assert_eq!(get.text().await.unwrap(), "new");
    send(s.client.delete(&cover), 200).await;
    send(s.client.get(&cover), 404).await;
    let deleted = send(peer.client.delete(file), 200).await;
    assert_eq!(deleted["attachments"].as_array().unwrap().len(), 1);
    assert_eq!(deleted["attachments"][0]["filename"], b["filename"]);
    assert!(!dir.join(name).exists());
}

fn zip_file(entry: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("project.json", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(
        br#"{
        "name":"Fixture","linked_folders":[{"name":"parts"}],
        "bom_items":[{"name":"Bolts","quantity_needed":4,"quantity_acquired":2}]
    }"#,
    )
    .unwrap();
    zip.start_file(entry, SimpleFileOptions::default()).unwrap();
    zip.write_all(b"solid gear").unwrap();
    zip.finish().unwrap().into_inner()
}

#[tokio::test]
async fn import_export_nested_files_and_reject_invalid_entries_atomically() {
    let s = Server::start().await;
    let url = s.url("/api/v1/projects");
    let file = |path| {
        s.client
            .post(format!("{url}/import/file"))
            .multipart(upload("input.zip", zip_file(path)))
    };
    send(file("files/parts/../outside.stl"), 400).await;
    assert!(s.app.db.list("projects").await.unwrap().is_empty());
    assert!(!s.app.data_dir.join("archive/library/outside.stl").exists());
    let p = send(file("files/parts/sub/gear.stl"), 200).await;
    let export = format!("{url}/{}/export", p["id"]);
    let data = send(s.client.get(format!("{export}?format=json")), 200).await;
    assert_eq!(
        data["linked_folders"][0]["files"][0]["filename"],
        "sub/gear.stl"
    );
    assert_eq!(data["linked_folders"][0]["files"][0]["file_type"], "model");
    assert_eq!(data["bom_items"][0]["quantity_acquired"], 2);
    let response = s.client.get(export).send().await.unwrap();
    assert_eq!(response.headers()["content-type"], "application/zip");
    let mut zip = ZipArchive::new(Cursor::new(response.bytes().await.unwrap())).unwrap();
    let mut contents = String::new();
    zip.by_name("files/parts/sub/gear.stl")
        .unwrap()
        .read_to_string(&mut contents)
        .unwrap();
    assert_eq!(contents, "solid gear");
    let copy = send(s.client.post(format!("{url}/import")).json(&data), 200).await;
    assert_eq!(copy["stats"]["bom_total_items"], 1);
    assert_eq!(s.app.db.list("library_folders").await.unwrap().len(), 1);
    let metadata = send(
        s.client
            .post(format!("{url}/import/file"))
            .multipart(upload("copy.json", br#"{"name":"JSON copy"}"#.to_vec())),
        200,
    )
    .await;
    assert_eq!(metadata["name"], "JSON copy");
}

#[tokio::test]
async fn legacy_metadata_keeps_existing_files_and_clears_a_missing_cover() {
    let s = Server::start().await;
    let db = &s.app.db;
    let p = db
        .insert(
            "projects",
            json!({
                "name":"Old project","cover_image_filename":"missing.jpg",
                "attachments":[{"filename":"legacy.stl","original_name":"Gear.stl","size":6}]
            }),
        )
        .await
        .unwrap();
    let folder = db
        .insert(
            "library_folders",
            json!({
                "name":"Old folder","project_id":p["id"],"is_external":false,
                "external_readonly":false,"external_show_hidden":false
            }),
        )
        .await
        .unwrap();
    let archive = s.app.data_dir.join("archive");
    let dir = archive.join(format!("projects/{}/attachments", p["id"]));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("legacy.stl"), "legacy").unwrap();
    let root = archive.join("library");
    std::fs::create_dir_all(root.join("Old folder")).unwrap();
    std::fs::write(root.join("Old folder/a.3mf"), "parts").unwrap();
    std::fs::write(root.join("preview.png"), "image").unwrap();
    db.insert(
        "library_files",
        json!({
            "folder_id":folder["id"],"filename":"a.3mf","file_path":"Old folder/a.3mf",
            "file_size":5,"file_type":"model","thumbnail_path":root.join("preview.png"),
            "is_external":false
        }),
    )
    .await
    .unwrap();
    let base = s.url(&format!("/api/v1/projects/{}", p["id"]));
    let attachment = s
        .client
        .get(format!("{base}/attachments/legacy.stl"))
        .send()
        .await
        .unwrap();
    assert_eq!(attachment.bytes().await.unwrap().as_ref(), b"legacy");
    send(s.client.get(format!("{base}/cover-image")), 404).await;
    let project = send(s.client.get(&base), 200).await;
    assert_eq!(project.get("cover_image_filename"), Some(&Value::Null));
    let response = s.client.get(format!("{base}/export")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let mut zip = ZipArchive::new(Cursor::new(response.bytes().await.unwrap())).unwrap();
    for (name, expected) in [
        ("files/Old folder/a.3mf", "parts"),
        ("files/Old folder/.thumbnails/a.3mf.png", "image"),
    ] {
        let mut contents = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut contents)
            .unwrap();
        assert_eq!(contents, expected);
    }
}

#[tokio::test]
async fn project_key_needs_separate_library_scope_and_obeys_printer_scope() {
    let s = Server::start().await;
    let mut printers = Vec::new();
    for name in ["Visible", "Restricted"] {
        let p = s
            .app
            .db
            .insert(
                "printers",
                json!({
                    "name":name,"provider":"moonraker","model":"Local","is_active":true
                }),
            )
            .await
            .unwrap();
        printers.push(p["id"].as_i64().unwrap());
    }
    let maintenance = s.url("/api/v1/maintenance");
    let restricted = send(
        s.client
            .get(format!("{maintenance}/printers/{}", printers[1])),
        200,
    )
    .await;
    let item = format!(
        "{maintenance}/items/{}",
        restricted["maintenance_items"][0]["id"]
    );
    send(
        s.client.post(s.url("/api/v1/auth/setup")).json(
            &json!({"auth_enabled":true,"admin_username":"Owner","admin_password":"Demo-123a"}),
        ),
        200,
    )
    .await;
    let login = send(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"Owner","password":"Demo-123a"})),
        200,
    )
    .await;
    let key = send(
        s.client
            .post(s.url("/api/v1/api-keys"))
            .bearer_auth(login["access_token"].as_str().unwrap())
            .json(
                &json!({"name":"Projects","can_manage_projects":true,"can_manage_library":false,
                    "can_read_status":true,"can_manage_maintenance":true,"printer_ids":[printers[0]]}),
            ),
        200,
    )
    .await;
    let key = key["key"].as_str().unwrap();
    let import = || {
        s.client
            .post(s.url("/api/v1/projects/import/file"))
            .header("x-api-key", key)
    };
    send(
        import().multipart(upload("copy.json", br#"{"name":"Allowed"}"#.to_vec())),
        200,
    )
    .await;
    send(
        import().multipart(upload("project.zip", zip_file("files/parts/gear.stl"))),
        403,
    )
    .await;
    assert_eq!(s.app.db.list("projects").await.unwrap().len(), 1);
    assert!(s.app.db.list("library_files").await.unwrap().is_empty());
    let visible = send(
        s.client
            .get(format!("{maintenance}/overview"))
            .header("x-api-key", key),
        200,
    )
    .await;
    assert_eq!(visible.as_array().unwrap().len(), 1);
    assert_eq!(visible[0]["printer_id"], printers[0]);
    send(
        s.client
            .get(format!("{item}/history"))
            .header("x-api-key", key),
        403,
    )
    .await;
    send(
        s.client
            .post(format!("{item}/perform"))
            .header("x-api-key", key)
            .json(&json!({})),
        403,
    )
    .await;
    assert!(
        s.app
            .db
            .list("maintenance_history")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn maintenance_defaults_follow_provider_and_preserve_saved_history() {
    let s = Server::start().await;
    let base = s.url("/api/v1/maintenance");
    let types = send(s.client.get(format!("{base}/types")), 200).await;
    assert_eq!(types.as_array().unwrap().len(), 9);
    let carbon = types
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "Clean Carbon Rods")
        .unwrap();
    let db = &s.app.db;
    for (provider, model, expected) in [
        ("moonraker", "X1C", vec![]),
        ("bambu", "Unknown", vec![]),
        ("bambu", "C11", vec!["Clean Carbon Rods"]),
        (
            "bambu",
            "P2S",
            vec!["Lubricate Steel Rods", "Clean Steel Rods"],
        ),
        (
            "bambu",
            "A1 Mini",
            vec!["Lubricate Linear Rails", "Clean Linear Rails"],
        ),
        (
            "bambu",
            "H2D-Pro",
            vec!["Lubricate Linear Rails", "Clean Linear Rails"],
        ),
    ] {
        let printer = db
            .insert(
                "printers",
                json!({
                    "name":model,"provider":provider,"model":model,
                    "runtime_seconds":7200,"print_hours_offset":121.5,"is_active":true
                }),
            )
            .await
            .unwrap();
        let pid = &printer["id"];
        let mut hidden = None;
        if provider == "moonraker" {
            let item = db
                .insert(
                    "printer_maintenance",
                    json!({
                        "printer_id":pid,"maintenance_type_id":carbon["id"],"enabled":false,
                        "custom_interval_hours":71,"custom_interval_type":"days",
                        "last_performed_hours":17.5,"last_performed_at":"2026-01-02T00:00:00"
                    }),
                )
                .await
                .unwrap();
            db.insert(
                "maintenance_history",
                json!({
                    "printer_maintenance_id":item["id"],"hours_at_maintenance":17.5,"notes":"legacy"
                }),
            )
            .await
            .unwrap();
            hidden = Some(item);
        }
        let url = format!("{base}/printers/{pid}");
        let (first, second) =
            tokio::join!(send(s.client.get(&url), 200), send(s.client.get(&url), 200));
        assert_eq!(first, second);
        assert_eq!(first["total_print_hours"], 123.5);
        assert_eq!(first["printer_provider"], provider);
        let items = first["maintenance_items"].as_array().unwrap();
        assert_eq!(items.len(), 4 + expected.len());
        let names = items
            .iter()
            .map(|item| {
                assert_eq!(item["printer_provider"], provider);
                item["maintenance_type_name"].as_str().unwrap()
            })
            .collect::<Vec<_>>();
        for label in [
            "Clean Nozzle/Hotend",
            "Check Belt Tension",
            "Clean Build Plate",
            "Check PTFE Tube",
        ]
        .into_iter()
        .chain(expected)
        {
            assert!(names.contains(&label), "{names:?}");
        }
        if let Some(item) = hidden {
            assert_eq!(
                db.get("printer_maintenance", item["id"].as_i64().unwrap())
                    .await
                    .unwrap(),
                item
            );
            let log = send(
                s.client.get(format!("{base}/items/{}/history", item["id"])),
                200,
            )
            .await;
            assert_eq!(log[0]["notes"], "legacy");
        }
    }
    let summary = send(s.client.get(format!("{base}/summary")), 200).await;
    assert_eq!(summary["total_due"], 19);
    assert_eq!(summary["printers_with_issues"].as_array().unwrap().len(), 6);
    let system = format!("{base}/types/{}", carbon["id"]);
    send(s.client.delete(system), 200).await;
    assert_eq!(
        send(s.client.get(format!("{base}/types")), 200)
            .await
            .as_array()
            .unwrap()
            .len(),
        8
    );
    assert_eq!(
        send(s.client.post(format!("{base}/types/restore-defaults")), 200).await["restored"],
        1
    );
}

#[tokio::test]
async fn maintenance_overrides_resets_history_and_hours() {
    let s = Server::start().await;
    let base = s.url("/api/v1/maintenance");
    let printer=s.app.db.insert("printers",json!({
        "name":"Local","model":"X1C","provider":"moonraker","runtime_seconds":7200,"is_active":true
    })).await.unwrap();
    let p = format!("{base}/printers/{}", printer["id"]);
    let types = format!("{base}/types");
    send(
        s.client
            .post(&types)
            .json(&json!({"name":"Invalid","interval_type":"minutes"})),
        422,
    )
    .await;
    let custom = send(
        s.client.post(&types).json(&json!({
            "name":"Clean Carbon Rods","default_interval_hours":100.0,
            "wiki_url":"https://example.invalid/guide"
        })),
        200,
    )
    .await;
    let tid = &custom["id"];
    send(
        s.client
            .patch(format!("{types}/{tid}"))
            .json(&json!({"description":"Custom"})),
        200,
    )
    .await;
    let assign = format!("{p}/assign/{tid}");
    let item = send(s.client.post(&assign), 200).await;
    assert_eq!(item["maintenance_type"]["description"], "Custom");
    send(s.client.post(assign), 400).await;
    let url = format!("{base}/items/{}", item["id"]);
    let offset = send(s.client.patch(format!("{p}/hours?total_hours=95")), 200).await;
    assert_eq!(offset["offset_hours"], 93.0);
    let list = send(s.client.get(format!("{base}/overview")), 200).await;
    assert_eq!(list[0]["warning_count"], 2);
    let changed = send(
        s.client.patch(&url).json(
            &json!({"custom_interval_type":"days","custom_interval_hours":37,"enabled":false}),
        ),
        200,
    )
    .await;
    assert_eq!(changed["enabled"], false);
    let overview = send(s.client.get(&p), 200).await;
    let custom = overview["maintenance_items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == item["id"])
        .unwrap();
    assert_eq!(
        custom["maintenance_type_wiki_url"],
        "https://example.invalid/guide"
    );
    assert_eq!(custom["days_until_due"], -1.0);
    assert_eq!(custom["is_due"], true);
    assert_eq!(overview["due_count"], 1);
    let done = send(
        s.client
            .post(format!("{url}/perform"))
            .json(&json!({"notes":"Done"})),
        200,
    )
    .await;
    assert_eq!(done["is_due"], false);
    assert_eq!(done["current_hours"], 95.0);
    assert_eq!(done["interval_type"], "hours");
    let after = send(s.client.get(&p), 200).await;
    let reset = after["maintenance_items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == item["id"])
        .unwrap();
    assert_eq!(reset["interval_type"], "days");
    assert_eq!(reset["is_due"], false);
    assert!(reset["days_until_due"].as_f64().unwrap() > 36.0);
    let log = send(s.client.get(format!("{url}/history")), 200).await;
    assert_eq!(log[0]["hours_at_maintenance"], 95.0);
    assert_eq!(log[0]["notes"], "Done");
    send(s.client.delete(url), 200).await;
    send(s.client.delete(format!("{types}/{tid}")), 200).await;
    let floor = send(s.client.patch(format!("{p}/hours?total_hours=0")), 200).await;
    assert_eq!(floor["offset_hours"], 0.0);
    assert_eq!(send(s.client.get(&p), 200).await["total_print_hours"], 2.0);
}
