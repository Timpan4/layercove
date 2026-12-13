use layercove_rs::testing::Server;
use reqwest::{
    Method,
    multipart::{Form, Part},
};
use serde_json::{Value, json};

async fn request(s: &Server, method: Method, path: &str, data: Value, code: u16) -> Value {
    let mut r = s.client.request(method, s.url(&format!("/api/v1/{path}")));
    if !data.is_null() {
        r = r.json(&data);
    }
    let res = r.send().await.unwrap();
    let status = res.status();
    let body = res.text().await.unwrap();
    assert_eq!(status.as_u16(), code, "{path} {body}");
    serde_json::from_str(&body).unwrap()
}
async fn post(s: &Server, path: &str, data: Value) -> Value {
    request(s, Method::POST, path, data, 200).await
}
async fn get(s: &Server, path: &str) -> Value {
    request(s, Method::GET, path, Value::Null, 200).await
}

#[tokio::test]
async fn shopping_receipt_is_atomic_and_safe_to_retry() {
    let s = Server::start().await;
    let item = post(
        &s,
        "inventory/shopping-list",
        json!({"brand":"Example","material":"PLA","quantity_spools":2}),
    )
    .await;
    let path = format!("inventory/shopping-list/{}", item["id"]);
    request(
        &s,
        Method::PATCH,
        &format!("{path}/status"),
        json!({"status":"purchased"}),
        200,
    )
    .await;
    let receipt = format!("{path}/receive");
    request(&s, Method::POST, &receipt, json!({"label_weight":-1}), 422).await;
    assert_eq!(
        get(&s, "inventory/shopping-list").await[0]["status"],
        "purchased"
    );
    assert!(s.app.db.list("spool").await.unwrap().is_empty());
    let peer = Server::with_app(s.app.clone()).await;
    let (a, b) = tokio::join!(
        post(&s, &receipt, json!({"label_weight":750})),
        post(&peer, &receipt, json!({"label_weight":750}))
    );
    assert_eq!(a, b);
    assert_eq!(a["status"], "received");
    request(
        &s,
        Method::PATCH,
        &format!("{path}/status"),
        json!({"status":"purchased"}),
        409,
    )
    .await;
    for invalid in [0, 101, -1] {
        request(
            &s,
            Method::POST,
            "inventory/shopping-list",
            json!({"material":"PLA","quantity_spools":invalid}),
            422,
        )
        .await;
    }
    let rows = s.app.db.list("spool").await.unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r["category"] == "Stock"
        && r["brand"] == "Example"
        && r["label_weight"].as_f64() == Some(750.)));
}

#[tokio::test]
async fn bulk_spool_lifecycle_retains_measurements_and_canonical_locations() {
    let s = Server::start().await;
    let loc = request(
        &s,
        Method::POST,
        "inventory/locations",
        json!({"name":" Shelf A "}),
        201,
    )
    .await;
    request(
        &s,
        Method::POST,
        "inventory/locations",
        json!({"name":"shelf a"}),
        409,
    )
    .await;
    let list=post(&s,"inventory/spools/bulk",json!({"quantity":2,"spool":{"material":"PLA","storage_location":"shelf A","rgba":"ff00ffff","effect_type":"Dual Color","extra_colors":"#ABCDEF, 000000","archived_at":"bogus"}})).await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    let [a, b] = [
        list[0]["id"].as_i64().unwrap(),
        list[1]["id"].as_i64().unwrap(),
    ];
    assert_ne!(a, b);
    assert_eq!(list[0]["effect_type"], "dual-color");
    assert_eq!(list[0]["extra_colors"], "abcdef,000000");
    assert_eq!(list[0]["label_weight"], 1000);
    assert_eq!(list[0]["location_id"], loc["id"]);
    assert_eq!(list[0]["storage_location"], "Shelf A");
    let location = format!("inventory/locations/{}", loc["id"]);
    request(&s, Method::DELETE, &location, Value::Null, 409).await;
    assert_eq!(
        request(&s, Method::PATCH, &location, json!({"name":"Cabinet"}), 200).await["spool_count"],
        2
    );
    let res = post(
        &s,
        "inventory/spools/bulk-update",
        json!({"ids":[a,b,a,999],"update":{"weight_used":84.5}}),
    )
    .await;
    assert_eq!(res, json!({"updated":2,"not_found":[999]}));
    let first = format!("inventory/spools/{a}");
    let spool = post(&s, &format!("{first}/reset-consumed-counter"), Value::Null).await;
    assert_eq!(spool["weight_used_baseline"], 84.5);
    assert_eq!(spool["weight_used"], 84.5);
    assert_eq!(spool["weight_locked"], true);
    assert_eq!(spool["storage_location"], "Cabinet");
    request(
        &s,
        Method::PATCH,
        &first,
        json!({"low_stock_threshold_pct":100}),
        422,
    )
    .await;
    request(
        &s,
        Method::POST,
        "inventory/spools/bulk",
        json!({"quantity":101,"spool":{"material":"PLA"}}),
        422,
    )
    .await;
    post(&s, &format!("{first}/archive"), Value::Null).await;
    assert_eq!(
        post(
            &s,
            "inventory/spools/bulk-archive",
            json!({"ids":[a,b,999]})
        )
        .await,
        json!({"archived":1,"already_archived":[a],"not_found":[999]})
    );
    assert_eq!(get(&s, "inventory/spools").await, json!([]));
    request(&s, Method::DELETE, &location, Value::Null, 200).await;
    assert_eq!(
        post(&s, "inventory/spools/bulk-restore", json!({"ids":[a,b]})).await["restored"],
        2
    );
    assert_eq!(
        get(&s, "inventory/spools").await.as_array().unwrap().len(),
        2
    );
    assert_eq!(
        post(&s, "inventory/spools/bulk-delete", json!({"ids":[a,b,999]})).await,
        json!({"deleted":2,"not_found":[999]})
    );
}

#[tokio::test]
async fn concurrent_links_have_one_winner_and_archived_tags_can_be_reassigned() {
    let s = Server::start().await;
    let list = post(
        &s,
        "inventory/spools/bulk",
        json!({"quantity":2,"spool":{"material":"ABS"}}),
    )
    .await;
    let link = |i: usize| {
        s.client
            .patch(s.url(&format!(
                "/api/v1/inventory/spools/{}/link-tag",
                list[i]["id"]
            )))
            .json(&json!({"tag_uid":"aa:bb:01"}))
            .send()
    };
    let (a, b) = tokio::join!(link(0), link(1));
    let codes = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    assert!(matches!(codes, [200, 409] | [409, 200]), "{codes:?}");
    let winner = usize::from(codes[0] != 200);
    let old = &list[winner]["id"];
    let other = &list[1 - winner]["id"];
    let spool = get(&s, "inventory/spools/by-tag?tag_uid=AA-BB-01").await;
    assert_eq!(spool["tag_uid"], "AABB01");
    assert_eq!(spool["id"], *old);
    post(&s, &format!("inventory/spools/{old}/archive"), Value::Null).await;
    assert_eq!(link(1 - winner).await.unwrap().status(), 200);
    assert_eq!(
        get(&s, &format!("inventory/spools/{old}")).await["tag_uid"],
        Value::Null
    );
    assert_eq!(
        get(&s, "inventory/spools/by-tag?tag_uid=aabb01").await["id"],
        *other
    );
}
async fn import(s: &Server, dry: bool, data: Vec<u8>, code: u16) -> Value {
    let form = Form::new().part("file", Part::bytes(data).file_name("inventory.csv"));
    let response = s
        .client
        .post(s.url(&format!("/api/v1/inventory/spools/import?dry_run={dry}")))
        .multipart(form)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status.as_u16(), code, "{body}");
    serde_json::from_str(&body).unwrap()
}

#[tokio::test]
async fn csv_preview_classifies_without_writes_and_export_protects_formulas() {
    let s = Server::start().await;
    post(&s,"inventory/colors",json!({"manufacturer":"Fixture","color_name":"Lake","material":"PETG","hex_color":"#BEEFAA"})).await;
    let csv=b"Material,Brand,Color Name,Note,Weight-used,storage_location\r\nPLA,fixture,Lake,\"=x,y\nline\",123,Box\r\n\r\n,Pink,,,,\r\nPETG,,,,1234,\r\n".to_vec();
    let preview = import(&s, true, csv.clone(), 200).await;
    assert_eq!(preview["valid_count"], 1);
    assert_eq!(preview["error_count"], 2);
    assert_eq!(preview["skipped_count"], 1);
    assert_eq!(preview["rows"][0]["rgba"], "beefaaff");
    assert_eq!(preview["rows"][0]["cross_material_color"], true);
    assert_eq!(get(&s, "inventory/spools").await, json!([]));
    assert_eq!(get(&s, "inventory/locations").await, json!([]));
    assert_eq!(import(&s, false, csv, 200).await["created"], 1);
    let export = s
        .client
        .get(s.url("/api/v1/inventory/spools/export"))
        .send()
        .await
        .unwrap();
    assert!(
        export.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("bambuddy_inventory_")
    );
    let file = export.text().await.unwrap();
    assert!(
        file.contains("\"'=x,y\nline\"") && file.contains(",123,877,"),
        "{file}"
    );
    let second = import(&s, true, file.into_bytes(), 200).await;
    assert_eq!(second["rows"][0]["duplicate_of_existing"], true);
    assert_eq!(second["rows"][0]["spool"]["note"], "=x,y\nline");
    let error = import(&s, true, vec![b'a'; 5 * 1024 * 1024 + 1], 413).await;
    assert_eq!(error["detail"]["code"], "csv_import_too_large");
}

#[tokio::test]
async fn sku_upsert_and_purchase_timestamps_follow_status() {
    let s = Server::start().await;
    let initial = post(&s, "inventory/sku-settings", json!({"material":"PLA"})).await;
    assert_eq!(initial["safety_margin_value"], 14);
    let updated = post(
        &s,
        "inventory/sku-settings",
        json!({"material":"PLA","lead_time_days":7,"alerts_snoozed":true}),
    )
    .await;
    assert_eq!(initial["id"], updated["id"]);
    assert_eq!(get(&s, "inventory/sku-settings").await, json!([updated]));
    let item = post(
        &s,
        "inventory/shopping-list",
        json!({"material":"PLA","quantity_spools":2,"status":"received"}),
    )
    .await;
    assert_eq!(item["status"], "pending");
    let path = format!("inventory/shopping-list/{}/status", item["id"]);
    let when =
        request(&s, Method::PATCH, &path, json!({"status":"purchased"}), 200).await["purchased_at"]
            .clone();
    assert!(when.is_string());
    assert_eq!(
        request(&s, Method::PATCH, &path, json!({"status":"received"}), 200).await["purchased_at"],
        when
    );
    request(&s, Method::PATCH, &path, json!({"status":"unknown"}), 400).await;
    assert_eq!(
        request(&s, Method::PATCH, &path, json!({"status":"pending"}), 200).await["purchased_at"],
        Value::Null
    );
    assert_eq!(
        request(
            &s,
            Method::DELETE,
            "inventory/shopping-list",
            Value::Null,
            200
        )
        .await["deleted"],
        1
    );
}
async fn printer(s: &Server) -> i64 {
    s.app
        .db
        .insert("printers", json!({"name":"Fixture","provider":"bambu"}))
        .await
        .unwrap()["id"]
        .as_i64()
        .unwrap()
}

async fn snapshot(s: &Server, pid: i64, state: &str, tray: Value) {
    s.app.db.upsert("printer_snapshots",json!({"printer_id":pid}),json!({"status":{"id":pid,"name":"Fixture","connected":true,"state":state,"ams":[{"id":1,"serial_number":"TEST-AMS","tray":[tray]}]},"updated_at":layercove_rs::now()})).await.unwrap();
}

#[tokio::test]
async fn assignment_uses_snapshot_label_and_manual_sync_respects_locks_and_prints() {
    let s = Server::start().await;
    let pid = printer(&s).await;
    let spool = post(
        &s,
        "inventory/spools",
        json!({"material":"ABS","label_weight":750}),
    )
    .await;
    let sid = &spool["id"];
    let path = format!("inventory/spools/{sid}");
    let profiles = request(
        &s,
        Method::PUT,
        &format!("{path}/k-profiles"),
        json!([{"printer_id":pid,"k_value":0.025}]),
        200,
    )
    .await;
    assert_eq!(profiles[0]["nozzle_diameter"], "0.4");
    request(
        &s,
        Method::PUT,
        &format!("{path}/k-profiles"),
        json!([{"printer_id":pid,"k_value":"x"}]),
        422,
    )
    .await;
    assert_eq!(get(&s, &format!("{path}/k-profiles")).await, profiles);
    snapshot(&s, pid, "IDLE", json!({"id":2,"state":9,"tray_type":""})).await;
    s.app
        .db
        .insert(
            "ams_labels",
            json!({"ams_serial_number":"TEST-AMS","label":"West"}),
        )
        .await
        .unwrap();
    let assignment = post(
        &s,
        "inventory/assignments",
        json!({"spool_id":sid,"printer_id":pid,"ams_id":1,"tray_id":2}),
    )
    .await;
    assert_eq!(assignment["configured"], false);
    assert_eq!(assignment["pending_config"], true);
    let rows = get(&s, &format!("inventory/assignments?printer_id={pid}")).await;
    assert_eq!(rows[0]["ams_label"], "West");
    assert_eq!(rows[0]["spool"]["k_profiles"], profiles);
    let tray = json!({"id":2,"tray_type":"ABS","remain":80,"state":11});
    snapshot(&s, pid, "RUNNING", tray.clone()).await;
    assert_eq!(
        post(&s, "inventory/sync-ams-weights", Value::Null).await,
        json!({"synced":0,"skipped":1})
    );
    snapshot(&s, pid, "IDLE", tray).await;
    assert_eq!(
        post(&s, "inventory/sync-ams-weights", Value::Null).await["synced"],
        1
    );
    assert_eq!(get(&s, &path).await["weight_used"], 150.0);
    request(&s, Method::PATCH, &path, json!({"weight_used":100.0}), 200).await;
    assert_eq!(
        post(&s, "inventory/sync-ams-weights", Value::Null).await["skipped"],
        1
    );
    assert_eq!(get(&s, &path).await["weight_used"], 100.0);
    request(
        &s,
        Method::DELETE,
        &format!("inventory/assignments/{pid}/1/2"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(get(&s, "inventory/assignments").await, json!([]));
}

#[tokio::test]
async fn tagged_slot_creation_and_usage_are_transactional() {
    let s = Server::start().await;
    let pid = printer(&s).await;
    let slot = json!({"printer_id":pid,"ams_id":1,"tray_id":3});
    snapshot(
        &s,
        pid,
        "IDLE",
        json!({"id":3,"tray_type":"PLA","tag_uid":"0000000000000000"}),
    )
    .await;
    request(
        &s,
        Method::POST,
        "inventory/spools/from-slot",
        slot.clone(),
        400,
    )
    .await;
    snapshot(&s,pid,"IDLE",json!({"id":3,"tray_type":"PLA","tray_sub_brands":"PLA Basic","tray_info_idx":"GFA00","tag_uid":"01:23:AB:CD","tray_color":"04ABCDFF","remain":95})).await;
    let row = post(&s, "inventory/spools/from-slot", slot).await;
    let sid = &row["id"];
    assert_eq!(row["weight_used"], 50.0);
    assert_eq!(row["tag_uid"], "0123ABCD");
    assert_eq!(row["subtype"], "Basic");
    assert_eq!(get(&s, "inventory/assignments").await[0]["spool_id"], *sid);
    let path = format!("inventory/spools/{sid}");
    request(&s, Method::PATCH, &path, json!({"cost_per_kg":30}), 200).await;
    s.app
        .db
        .set_setting("default_filament_cost", "20")
        .await
        .unwrap();
    let archive=s.app.db.insert("print_archives",json!({"filename":"test.3mf","file_path":"fixture.3mf","file_size":128,"printer_id":pid,"print_name":"Fixture print","status":"completed","filament_used_grams":110,"extra_data":{"ams_mapping":[7,0],"filament_slots":[{"slot_id":1,"used_g":100},{"slot_id":2,"used_g":10}]}})).await.unwrap();
    let mut tx = s.app.db.begin().await.unwrap();
    layercove_rs::inventory::record_usage(&mut tx, pid, &archive)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let usage = get(&s, &format!("{path}/usage")).await;
    assert_eq!(usage.as_array().unwrap().len(), 1);
    assert_eq!(usage[0]["cost"], 3.0);
    assert_eq!(usage[0]["percent_used"], 10);
    assert_eq!(usage[0]["weight_used"], 100.0);
    assert_eq!(get(&s, &path).await["weight_used"], 150.0);
    assert_eq!(
        s.app
            .db
            .get("print_archives", archive["id"].as_i64().unwrap())
            .await
            .unwrap()["cost"],
        3.2
    );
    request(
        &s,
        Method::DELETE,
        &format!("{path}/usage"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(get(&s, "inventory/usage").await, json!([]));
    assert_eq!(get(&s, &path).await["weight_used"], 150.0);
}

#[tokio::test]
async fn catalog_and_labels_follow_frontend_contracts() {
    let s = Server::start().await;
    assert_eq!(
        post(&s, "filament-catalog/seed-defaults", Value::Null).await["created"],
        9
    );
    assert_eq!(
        post(&s, "filament-catalog/seed-defaults", Value::Null).await["created"],
        0
    );
    let filaments = get(&s, "filament-catalog/by-type/pla").await;
    assert_eq!(filaments.as_array().unwrap().len(), 3);
    let fid = &filaments[0]["id"];
    let cost = post(
        &s,
        &format!("filament-catalog/calculate-cost?filament_id={fid}&weight_grams=127"),
        Value::Null,
    )
    .await;
    assert_eq!(cost["cost"], 2.54);
    let custom=post(&s,"inventory/colors",json!({"manufacturer":"Factory","color_name":"Night","material":"Fixture Matte","hex_color":"#000000"})).await;
    assert_eq!(custom["is_default"], false);
    assert_eq!(
        get(
            &s,
            "inventory/colors/by-material?hex=000000ff&material=Fixture+Matte"
        )
        .await["color_name"],
        "Night"
    );
    assert_eq!(
        post(&s, "inventory/colors/reset", Value::Null).await["status"],
        "reset"
    );
    assert_eq!(
        get(
            &s,
            "inventory/colors/search?manufacturer=Factory&material=Fixture"
        )
        .await,
        json!([])
    );
    assert_eq!(
        get(&s, "inventory/colors").await.as_array().unwrap().len(),
        638
    );
    let cores = get(&s, "inventory/catalog").await;
    assert!(
        cores
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"] == "3D FilaPrint - Cardboard" && r["weight"] == 210)
    );
    let row = post(
        &s,
        "inventory/spools",
        json!({"material":"PLA","color_name":"Night","rgba":"000000FF"}),
    )
    .await;
    for template in [
        "box_40x30",
        "box_62x29",
        "ams_holder_74x33",
        "ams_holder_75x55",
        "avery_5160",
        "avery_l7160",
    ] {
        let res = s
            .client
            .post(s.url("/api/v1/inventory/labels"))
            .json(&json!({"template":template,"spool_ids":[row["id"]]}))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 200);
        assert_eq!(res.headers()["content-type"], "application/pdf");
        assert_eq!(res.headers()["cache-control"], "no-store");
        let pdf = res.bytes().await.unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let doc = String::from_utf8_lossy(&pdf);
        assert!(doc.contains("Night") && doc.contains("/MediaBox") && doc.contains("%%EOF"));
    }
    request(
        &s,
        Method::POST,
        "inventory/labels",
        json!({"template":"avery_5160","spool_ids":[99999]}),
        404,
    )
    .await;
    request(
        &s,
        Method::POST,
        "inventory/labels",
        json!({"template":"box_40x30","spool_ids":[]}),
        422,
    )
    .await;
    request(
        &s,
        Method::POST,
        "spoolman/labels",
        json!({"template":"box_40x30","spool_ids":[1]}),
        400,
    )
    .await;
}
#[tokio::test]
async fn spoolman_labels_use_vendor_and_a_failed_remote_rename_preserves_local_data() {
    use axum::{
        Json, Router,
        http::StatusCode,
        routing::{get as fetch, patch},
    };
    let s = Server::start().await;
    let location = request(
        &s,
        Method::POST,
        "inventory/locations",
        json!({"name":"Rack A"}),
        201,
    )
    .await;
    let row = post(
        &s,
        "inventory/spools",
        json!({"material":"PLA","location_id":location["id"]}),
    )
    .await;
    let fixture=Router::new()
        .route("/api/v1/health",fetch(||async{"OK"}))
        .route("/api/v1/spool",fetch(||async{
            Json(json!([{"id":11,"location":"Rack A","filament":{"name":"Cloud","color_hex":"#ABCDEF","vendor":{"name":"Fixture"}}},{"id":12,"location":"rack A"}]))
        }))
        .route("/api/v1/location/{old}",patch(||async{StatusCode::BAD_GATEWAY}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, fixture).await.unwrap() });
    s.app.db.set_setting("spoolman_url", &base).await.unwrap();
    s.app
        .db
        .set_setting("spoolman_enabled", "true")
        .await
        .unwrap();
    assert_eq!(get(&s, "inventory/locations").await[0]["spool_count"], 2);
    let response = s
        .client
        .post(s.url("/api/v1/spoolman/labels"))
        .json(&json!({"template":"avery_l7160","monochrome":true,"spool_ids":[11]}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let bytes = response.bytes().await.unwrap();
    let doc = String::from_utf8_lossy(&bytes);
    assert!(doc.contains("Fixture") && doc.contains("#ABCDEF") && doc.contains("#11"));
    let path = format!("inventory/locations/{}", location["id"]);
    request(
        &s,
        Method::PATCH,
        &path,
        json!({"name":"New","identifier":"rollback"}),
        502,
    )
    .await;
    let after = get(&s, "inventory/locations").await;
    assert_eq!(after[0]["name"], "Rack A");
    assert_eq!(after[0]["identifier"], Value::Null);
    assert_eq!(
        get(&s, &format!("inventory/spools/{}", row["id"])).await["storage_location"],
        "Rack A"
    );
    task.abort();
    let _ = task.await;
}
#[tokio::test]
#[ignore = "requires Poppler and ZBar command-line tools"]
async fn read_pdf_and_decode_printed_qr() {
    use std::process::Command;
    let s = Server::start().await;
    let spool=s.app.db.insert("spool",json!({"material":"PLA","color_name":"Lake","rgba":"005FABFF","brand":"Test","storage_location":"Shelf 2"})).await.unwrap();
    let sid = spool["id"].as_i64().unwrap();
    s.app
        .db
        .set_setting("external_url", "https://inventory.example.test/")
        .await
        .unwrap();
    let temp = tempfile::tempdir().unwrap();
    for name in [
        "box_40x30",
        "box_62x29",
        "ams_holder_74x33",
        "ams_holder_75x55",
        "avery_5160",
        "avery_l7160",
    ] {
        let bytes = s
            .client
            .post(s.url("/api/v1/inventory/labels"))
            .json(&json!({"template":name,"spool_ids":[sid]}))
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        let file = temp.path().join("label.pdf");
        std::fs::write(&file, &bytes).unwrap();
        let p = Command::new("pdftotext")
            .arg(&file)
            .arg("-")
            .output()
            .unwrap();
        let content = String::from_utf8_lossy(&p.stdout);
        assert!(
            p.status.success() && content.contains("Lake") && content.contains(&format!("#{sid}")),
            "{name} {content}"
        );
        let p = Command::new("pdftoppm")
            .args(["-r", "203", "-singlefile", "-png"])
            .arg(&file)
            .arg(temp.path().join("page"))
            .output()
            .unwrap();
        assert!(p.status.success(), "{name} {p:?}");
        let p = Command::new("zbarimg")
            .args(["--quiet", "--raw"])
            .arg(temp.path().join("page.png"))
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&p.stdout).trim(),
            format!("https://inventory.example.test/inventory?spool={sid}"),
            "{name} QR decode failed"
        );
    }
}
#[tokio::test]
async fn partial_reprint_deducts_once_and_leaves_original_cost_unchanged() {
    let s = Server::start().await;
    let pid = printer(&s).await;
    let row = post(
        &s,
        "inventory/spools",
        json!({
            "material":"PETG","weight_used":20.0,"weight_locked":true,"cost_per_kg":32
        }),
    )
    .await;
    let path = format!("inventory/spools/{}", row["id"]);
    let assigned = post(
        &s,
        "inventory/assignments",
        json!({
            "spool_id":row["id"],"printer_id":pid,"ams_id":128,"tray_id":0
        }),
    )
    .await;
    assert_eq!(assigned["pending_config"], true);
    let mut archive = s
        .app
        .db
        .insert(
            "print_archives",
            json!({
                "filename":"part.3mf","file_path":"part.3mf","file_size":1024,
                "printer_id":pid,"cost":2.56,"status":"failed","filament_used_grams":80
            }),
        )
        .await
        .unwrap();
    s.app
        .db
        .insert(
            "print_log_entries",
            json!({
                "archive_id":archive["id"],"printer_id":pid,"status":"completed"
            }),
        )
        .await
        .unwrap();
    archive["ams_mapping"] = json!("[128]");
    archive["last_progress"] = json!(25);
    let mut tx = s.app.db.begin().await.unwrap();
    layercove_rs::inventory::record_usage(&mut tx, pid, &archive)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(get(&s, &path).await["weight_used"], 20.0);
    assert_eq!(get(&s, "inventory/usage").await, json!([]));
    let mut tx = s.app.db.begin().await.unwrap();
    layercove_rs::inventory::record_usage(&mut tx, pid, &archive)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(get(&s, &path).await["weight_used"], 40.0);
    let records = get(&s, "inventory/usage").await;
    assert_eq!(records.as_array().unwrap().len(), 1);
    assert_eq!(records[0]["status"], "failed");
    assert_eq!(records[0]["cost"], 0.64);
    assert_eq!(
        s.app
            .db
            .get("print_archives", archive["id"].as_i64().unwrap())
            .await
            .unwrap()["cost"],
        2.56
    );
    s.app
        .db
        .set_setting("spoolman_enabled", "true")
        .await
        .unwrap();
    let mut tx = s.app.db.begin().await.unwrap();
    layercove_rs::inventory::record_usage(&mut tx, pid, &archive)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(get(&s, &path).await["weight_used"], 40.0);
    assert_eq!(get(&s, "inventory/usage").await, records);
}

#[tokio::test]
async fn assignment_pending_tracks_only_the_current_retry_marker() {
    let s = Server::start().await;
    let pid = printer(&s).await;
    let spool = post(&s, "inventory/spools", json!({"material":"PLA"})).await;
    let input = json!({"printer_id":pid,"ams_id":1,"tray_id":2,"spool_id":spool["id"]});
    let row = post(&s, "inventory/assignments", input).await;
    assert_eq!(row["pending_config"], true);
    assert_eq!(
        get(&s, "inventory/assignments").await[0]["pending_config"],
        true
    );
    s.app
        .db
        .set_setting(&format!("_inventory:slot:{pid}:1:2"), "0")
        .await
        .unwrap();
    assert_eq!(
        get(&s, "inventory/assignments").await[0]["pending_config"],
        false
    );
}

#[tokio::test]
async fn failed_immediate_configuration_carries_generation_without_scheduling_retry() {
    let s = Server::start().await;
    let pid = printer(&s).await;
    snapshot(
        &s,
        pid,
        "IDLE",
        json!({"id":2,"state":11,"tray_type":"PLA"}),
    )
    .await;
    let spool = post(&s, "inventory/spools", json!({"material":"PLA"})).await;
    let input = json!({"printer_id":pid,"ams_id":1,"tray_id":2,"spool_id":spool["id"]});
    let reject = async {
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
                        json!({"status":"failed","error":"fixture"}),
                    )
                    .await
                    .unwrap();
                break cmd;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    let (row, command) = tokio::join!(
        post(&s, "inventory/assignments", input),
        tokio::time::timeout(std::time::Duration::from_secs(5), reject)
    );
    let payload = &command.unwrap()["payload"];
    assert_eq!(row["configured"], false);
    assert_eq!(
        (
            &row["pending_config"],
            &payload["inventory_assignment"]["id"]
        ),
        (&json!(false), &row["id"])
    );
    assert_eq!(payload["inventory_assignment"]["spool_id"], spool["id"]);
    assert_eq!(
        payload["inventory_assignment"]["created_at"],
        row["created_at"]
    );
}

#[tokio::test]
async fn rgba_catalog_lookup_matches_rgb_map() {
    let s = Server::start().await;
    post(&s,"inventory/colors",json!({"manufacturer":"Fixture","color_name":"Lake","material":"PETG","hex_color":"#ABcD1280"})).await;
    assert_eq!(
        get(&s, "inventory/colors/map").await["colors"]["abcd12"],
        "Lake"
    );
    assert_eq!(
        get(
            &s,
            "inventory/colors/by-material?hex=abcd12FF&material=PETG"
        )
        .await["color_name"],
        "Lake"
    );
}

#[tokio::test]
async fn forwarded_scheme_cannot_change_label_qr() {
    let s = Server::start().await;
    let spool = post(&s, "inventory/spools", json!({"material":"PLA"})).await;
    let render = |scheme| {
        s.client
            .post(s.url("/api/v1/inventory/labels"))
            .header("x-forwarded-proto", scheme)
            .json(&json!({"template":"box_40x30","spool_ids":[spool["id"]]}))
            .send()
    };
    let a = render("http")
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let b = render("https")
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert!(a == b, "untrusted scheme changed the printed QR");
}

async fn legacy_location(
    s: &Server,
    initial: Value,
    fail: Option<usize>,
) -> (
    String,
    std::sync::Arc<std::sync::Mutex<Value>>,
    tokio::task::JoinHandle<()>,
) {
    use axum::{
        Json, Router,
        extract::{Path, State},
        http::StatusCode,
        routing::{get, patch},
    };
    type Rows = std::sync::Arc<std::sync::Mutex<Value>>;
    let rows = Rows::new(std::sync::Mutex::new(initial));
    let fixture = Router::new()
        .route(
            "/api/v1/spool",
            get(|State(rows): State<Rows>| async move { Json(rows.lock().unwrap().clone()) }),
        )
        .route(
            "/api/v1/spool/{id}",
            patch(
                move |State(rows): State<Rows>,
                      Path(id): Path<usize>,
                      Json(update): Json<Value>| async move {
                    if Some(id) == fail && update["location"] == "New" {
                        return Err(StatusCode::BAD_GATEWAY);
                    }
                    let mut rows = rows.lock().unwrap();
                    rows[id - 1]["location"] = update["location"].clone();
                    Ok(Json(rows[id - 1].clone()))
                },
            ),
        )
        .with_state(rows.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, fixture).await.unwrap() });
    s.app.db.set_setting("spoolman_url", &url).await.unwrap();
    s.app
        .db
        .set_setting("spoolman_enabled", "true")
        .await
        .unwrap();
    let loc = request(
        s,
        Method::POST,
        "inventory/locations",
        json!({"name":"Rack"}),
        201,
    )
    .await;
    (format!("inventory/locations/{}", loc["id"]), rows, task)
}

#[tokio::test]
async fn legacy_rename_moves_all_counted_variants() {
    let s = Server::start().await;
    let (path,rows,task)=legacy_location(&s,json!([{"id":1,"location":" RACK "},{"id":2,"location":"rack"},{"id":3,"location":"Other"}]),None).await;
    let result = request(&s, Method::PATCH, &path, json!({"name":"New"}), 200).await;
    assert_eq!(result["spool_count"], 2);
    assert_eq!(rows.lock().unwrap()[2]["location"], "Other");
    task.abort();
}

#[tokio::test]
async fn legacy_rename_restores_previous_values_on_partial_failure() {
    let s = Server::start().await;
    let initial = json!([{"id":1,"location":" Rack "},{"id":2,"location":"Rack"}]);
    let (path, rows, task) = legacy_location(&s, initial.clone(), Some(2)).await;
    request(&s, Method::PATCH, &path, json!({"name":"New"}), 502).await;
    assert_eq!(get(&s, "inventory/locations").await[0]["name"], "Rack");
    assert_eq!(*rows.lock().unwrap(), initial);
    task.abort();
}

#[tokio::test]
async fn remote_mode_preserves_locally_referenced_location() {
    let s = Server::start().await;
    let (path, _, task) = legacy_location(&s, json!([]), None).await;
    let row = post(
        &s,
        "inventory/spools",
        json!({"material":"PLA","storage_location":"Rack"}),
    )
    .await;
    request(&s, Method::DELETE, &path, Value::Null, 409).await;
    assert_eq!(
        get(&s, &format!("inventory/spools/{}", row["id"])).await["location_id"],
        row["location_id"]
    );
    task.abort();
}

#[tokio::test]
async fn usage_history_caps_oversized_pages_and_keeps_latest_rows() {
    let s = Server::start().await;
    let spool = post(&s, "inventory/spools", json!({"material":"PLA"})).await;
    let mut tx = s.app.db.begin().await.unwrap();
    for i in 0..=1000 {
        tx.insert("spool_usage_history",json!({"spool_id":spool["id"],"print_name":i.to_string(),"weight_used":1,"percent_used":1,"status":"completed","created_at":"2026-01-01T00:00:00Z"})).await.unwrap();
    }
    tx.commit().await.unwrap();
    let rows = get(&s, "inventory/usage?limit=100000").await;
    assert_eq!(rows.as_array().unwrap().len(), 1000);
    assert_eq!(rows[0]["print_name"], "1000");
    assert_eq!(
        get(
            &s,
            &format!("inventory/spools/{}/usage?limit=1", spool["id"])
        )
        .await,
        json!([rows[0]])
    );
}

#[tokio::test]
async fn expanded_csv_preview_is_bounded_and_commit_remains_atomic() {
    let s = Server::start().await;
    let data = format!("material\n{}", "PLA\n".repeat(12000));
    let response = s
        .client
        .post(s.url("/api/v1/inventory/spools/import?dry_run=true"))
        .multipart(Form::new().part(
            "file",
            Part::bytes(data.into_bytes()).file_name("inventory.csv"),
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    assert_eq!(s.app.db.count("spool", json!({})).await.unwrap(), 0);
    let data = format!("material\n{}", "PLA\n".repeat(257));
    assert_eq!(
        import(&s, false, data.into_bytes(), 200).await["created"],
        257
    );
    let over = format!("material\n{}{}", "PLA\n".repeat(128), "\n".repeat(100000));
    import(&s, false, over.into_bytes(), 413).await;
    assert_eq!(s.app.db.count("spool", json!({})).await.unwrap(), 257);
}
