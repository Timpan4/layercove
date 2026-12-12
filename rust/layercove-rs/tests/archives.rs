use layercove_rs::testing::Server;
use reqwest::{
    RequestBuilder, StatusCode,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn project() -> Vec<u8> {
    project_with_groups(false)
}
fn project_with_groups(multiple: bool) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [
        (
            "3D/3dmodel.model",
            r#"<model><metadata name="Title">Blue gear</metadata><metadata name="Designer">Jane</metadata><resources><mesh/></resources></model>"#,
        ),
        (
            "Metadata/project_settings.config",
            r##"{"physical_extruder_map":[1,0],"layer_height":"0.2","nozzle_diameter":["0.4"],"printable_area":["0x0","250x0","250x240"],"printable_height":"220","filament_type":["PLA"],"filament_colour":["#AABBCC"]}"##,
        ),
        (
            "Metadata/slice_info.config",
            if multiple {
                r##"<config><plate><metadata key="index" value="2"/><metadata key="prediction" value="1440"/><metadata key="weight" value="12.5"/><object identify_id="7" name="pinion"/><filament group_id="0" id="1" type="PLA" color="#AABBCC" used_g="12.5" used_m="4.3"/></plate><plate><metadata key="index" value="3"/><filament group_id="1" id="1" type="PLA" used_g="3"/></plate></config>"##
            } else {
                r##"<config><plate><metadata key="index" value="2"/><metadata key="prediction" value="1440"/><metadata key="weight" value="12.5"/><object identify_id="7" name="pinion"/><filament group_id="0" id="1" type="PLA" color="#AABBCC" used_g="12.5" used_m="4.3"/></plate></config>"##
            },
        ),
        ("Metadata/plate_2.gcode", "G28\nG1 X12\n"),
        ("Metadata/plate_2.png", "plate-image"),
        ("Auxiliaries/Model Pictures/blue gear.png", "gear-image"),
        ("Metadata/plate_3.gcode", "G28\nG1 X25\n"),
    ] {
        z.start_file(name, SimpleFileOptions::default()).unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn part() -> Part {
    Part::bytes(project()).file_name("gear.gcode.3mf")
}
async fn value(req: RequestBuilder) -> Value {
    let res = req.send().await.unwrap();
    let code = res.status();
    let body = res.text().await.unwrap();
    assert!(code.is_success(), "{code} {body}");
    serde_json::from_str(&body).unwrap()
}
fn url(s: &Server, suffix: &str) -> String {
    s.url(&format!("/api/v1/archives{suffix}"))
}
async fn upload(s: &Server) -> Value {
    value(
        s.client
            .post(url(s, "/upload"))
            .multipart(Form::new().part("file", part())),
    )
    .await
}

#[tokio::test]
async fn upload_and_download_multiplate_and_attachments() {
    let s = Server::start().await;
    let a = upload(&s).await;
    assert_eq!(a["status"], "archived");
    assert_eq!(a["print_time_seconds"], 1440);
    assert_eq!(a["filament_used_grams"], 12.5);
    assert_eq!(a["layer_height"], 0.2);
    assert_eq!(a["designer"], "Jane");
    assert!(
        a["file_path"]
            .as_str()
            .unwrap()
            .starts_with("archive/unassigned/")
    );
    let base = url(&s, &format!("/{}", a["id"]));
    let get = |p: &str| s.client.get(format!("{base}/{p}"));
    let plates = value(get("plates")).await;
    assert_eq!(plates["is_multi_plate"], true);
    assert_eq!(plates["plates"][0]["index"], 2);
    assert_eq!(plates["plates"][0]["objects"], json!(["pinion"]));
    assert_eq!(
        value(get("filament-requirements?plate_id=2")).await["filaments"][0]["used_grams"],
        12.5
    );
    assert_eq!(
        get("filament-requirements?plate_id=8")
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    let caps = value(get("capabilities")).await;
    assert_eq!(caps["build_volume"], json!({"x":250,"y":240,"z":220}));
    assert_eq!(caps["has_model"], true);
    assert_eq!(caps["has_gcode"], true);
    for p in ["thumbnail", "plate-thumbnail/2", "plate-preview"] {
        assert_eq!(
            get(p).send().await.unwrap().text().await.unwrap(),
            "plate-image"
        );
    }
    assert_eq!(
        get("gcode?plate=3")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "G28\nG1 X25\n"
    );
    assert_eq!(get("gcode?plate=1").send().await.unwrap().status(), 404);
    assert_eq!(
        get("download")
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .as_ref(),
        project()
    );
    let token = value(s.client.post(format!("{base}/slicer-token"))).await;
    let link = format!("dl/{}/gear.3mf", token["token"].as_str().unwrap());
    assert_eq!(get(&link).send().await.unwrap().status(), 200);
    assert_eq!(get(&link).send().await.unwrap().status(), 403);
    value(
        s.client
            .post(format!("{base}/source"))
            .multipart(Form::new().part("file", part())),
    )
    .await;
    assert_eq!(
        get("source")
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .as_ref(),
        project()
    );
    let source = value(s.client.post(format!("{base}/source-slicer-token"))).await;
    let token = source["token"].as_str().unwrap();
    assert_eq!(
        get(&format!("dl/{token}/part.3mf"))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let source_url = format!("source-dl/{token}/part.3mf");
    let (a, b) = tokio::join!(get(&source_url).send(), get(&source_url).send());
    let mut codes = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 403]);
    value(s.client.delete(format!("{base}/source"))).await;
    assert_eq!(get("source").send().await.unwrap().status(), 404);
    assert_eq!(get("download").send().await.unwrap().status(), 200);
    let page = value(get("project-page")).await;
    assert_eq!(page["title"], "Blue gear");
    let image = page["model_pictures"][0]["url"].as_str().unwrap();
    assert_eq!(
        s.client
            .get(s.url(image))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "gear-image"
    );
    value(
        s.client
            .patch(format!("{base}/project-page"))
            .json(&json!({"title":"Red & green"})),
    )
    .await;
    assert_eq!(value(get("project-page")).await["title"], "Red & green");
    assert_eq!(
        get("gcode?plate=2")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "G28\nG1 X12\n"
    );
    assert_eq!(
        s.client
            .post(format!("{base}/reprint?printer_id=1"))
            .send()
            .await
            .unwrap()
            .status(),
        410
    );
}

#[tokio::test]
async fn bulk_upload_duplicate_filters_comparison_and_exports() {
    let s = Server::start().await;
    let post = s.client.post(url(&s, "/upload-bulk")).multipart(
        Form::new()
            .part("files", part())
            .part("files", Part::text("plain").file_name("invalid.3mf"))
            .part("files", part())
            .part("files", Part::text("bad").file_name("bad.txt")),
    );
    let out = value(post).await;
    assert_eq!(
        (out["uploaded"].as_i64(), out["failed"].as_i64()),
        (Some(2), Some(2))
    );
    let first = &out["results"][0]["id"];
    let second = &out["results"][1]["id"];
    let a=value(s.client.patch(url(&s,&format!("/{first}"))).json(&json!({"print_name":"Alpha gear","tags":"gear, red","notes":"Prototype","file_path":"ignored","created_by_id":99}))).await;
    assert!(a["created_by_id"].is_null());
    let list = value(s.client.get(url(&s, "?limit=2"))).await;
    assert_ne!(list[0]["file_path"], list[1]["file_path"]);
    assert_eq!(list[0]["duplicate_count"], 1);
    assert_eq!(list[0]["original_archive_id"], *first);
    assert_eq!(
        value(s.client.get(url(&s, "/search?q=Proto"))).await[0]["id"],
        *first
    );
    assert_eq!(
        value(
            s.client
                .put(url(&s, "/tags/red"))
                .json(&json!({"new_name":"gear"}))
        )
        .await["affected"],
        1
    );
    assert_eq!(
        value(s.client.get(url(&s, "/tags"))).await,
        json!([{"name":"gear","count":1}])
    );
    let comp = value(
        s.client
            .get(url(&s, &format!("/compare?archive_ids={second},{first}"))),
    )
    .await;
    assert_eq!(comp["archives"][0]["id"], *second);
    assert_eq!(comp["comparison"][6]["values"], json!(["24m", "24m"]));
    let csv = s
        .client
        .get(url(&s, "/export?fields=print_name,tags&search=Alpha"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(csv.contains("Alpha gear,gear"), "{csv}");
    let sheet = s
        .client
        .get(url(&s, "/export?format=xlsx"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let mut z = ZipArchive::new(Cursor::new(sheet)).unwrap();
    let mut xml = String::new();
    z.by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains("Alpha gear"));
}

#[tokio::test]
async fn events_mirror_latest_and_survive_soft_delete_until_purge() {
    let s = Server::start().await;
    let a = upload(&s).await;
    let id = &a["id"];
    let path = s.app.file(a["file_path"].as_str().unwrap()).unwrap();
    let base = url(&s, &format!("/{id}"));
    for (dt, status, grams) in [
        ("2025-01-05T00:00:00Z", "completed", 12.5),
        ("2025-01-06T22:00:00Z", "completed", 6.0),
    ] {
        s.app.db.insert("print_log_entries",json!({"archive_id":id,"started_at":dt,"created_at":dt,"status":status,"filament_used_grams":grams,"filament_type":"PLA, ABS","duration_seconds":1200,"thumbnail_path":a["thumbnail_path"]})).await.unwrap();
    }
    s.app
        .db
        .update(
            "print_archives",
            id.as_i64().unwrap(),
            json!({"completed_at":"2020-01-01T00:00:00Z"}),
        )
        .await
        .unwrap();
    let changed = value(
        s.client
            .patch(&base)
            .json(&json!({"status":"failed","failure_reason":"other"})),
    )
    .await;
    assert_eq!(changed["run_count"], 2);
    assert_eq!(changed["total_filament_actual_grams"], 18.5);
    let runs = value(s.client.get(format!("{base}/runs"))).await;
    assert_eq!(runs["items"][0]["status"], "failed");
    assert_eq!(runs["items"][1]["status"], "completed");
    let stats = value(
        s.client
            .get(url(&s, "/stats?date_from=2025-01-05&date_to=2025-01-06")),
    )
    .await;
    assert_eq!(stats["total_prints"], 2);
    assert_eq!(stats["average_time_accuracy"], 120.0);
    assert_eq!(stats["prints_by_filament_type"], json!({"PLA":2,"ABS":2}));
    assert_eq!(
        value(s.client.get(url(&s, "/slim?date_from=2025-01-06")))
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        value(s.client.get(url(&s, "/analysis/failures?all_time=true"))).await["failure_rate"],
        50.0
    );
    assert_eq!(
        value(s.client.get(url(&s, "/purge/preview?older_than_days=365"))).await["count"],
        1
    );
    value(s.client.delete(&base)).await;
    assert!(!path.exists());
    assert_eq!(s.client.get(&base).send().await.unwrap().status(), 404);
    assert_eq!(
        value(s.client.get(url(&s, "/stats"))).await["total_prints"],
        2
    );
    assert_eq!(
        value(s.client.get(url(&s, "/purge/preview?older_than_days=365"))).await["count"],
        0
    );
    let purged = value(
        s.client
            .post(url(&s, "/purge"))
            .json(&json!({"older_than_days":365,"purge_stats":true})),
    )
    .await;
    assert_eq!(purged["deleted"], 1);
    assert_eq!(
        value(s.client.get(url(&s, "/stats"))).await["total_prints"],
        0
    );
}

#[tokio::test]
async fn prometheus_checks_its_own_token_and_counts_print_events() {
    let s = Server::start().await;
    let metrics = || s.client.get(s.url("/api/v1/metrics"));
    assert_eq!(
        metrics().send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    s.app
        .db
        .set_setting("prometheus_enabled", "true")
        .await
        .unwrap();
    s.app
        .db
        .set_setting("prometheus_token", "local-test")
        .await
        .unwrap();
    s.app
        .db
        .insert(
            "print_log_entries",
            json!({"status":"completed","duration_seconds":128,"filament_used_grams":12.5}),
        )
        .await
        .unwrap();
    assert_eq!(
        metrics()
            .bearer_auth("wrong")
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Local","provider":"bambu","is_active":true}),
        )
        .await
        .unwrap();
    s.app.db.upsert("printer_snapshots",json!({"printer_id":p["id"]}),json!({"status":{"cooling_fan_speed":80,"big_fan1_speed":40,"big_fan2_speed":0},"updated_at":layercove_rs::now()})).await.unwrap();
    let body = metrics()
        .bearer_auth("local-test")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("bambuddy_prints_total{result=\"completed\"} 1"));
    assert!(body.contains("bambuddy_print_time_seconds 128"));
    assert!(body.contains("bambuddy_filament_used_grams 12.5"));
    assert!(!body.contains("local-test"));
    for (fan, speed) in [("part", 80), ("aux", 40), ("chamber", 0)] {
        assert!(
            body.lines()
                .any(|line| line.starts_with("bambuddy_fan_speed_percent{")
                    && line.ends_with(&format!(r#"fan="{fan}"}} {speed}"#)))
        );
    }
}

#[tokio::test]
async fn printing_blocks_purge_and_queue_links_are_removed_atomically() {
    let s = Server::start().await;
    let a = upload(&s).await;
    let id = a["id"].as_i64().unwrap();
    s.app
        .db
        .update(
            "print_archives",
            id,
            json!({"completed_at":"2019-01-01T10:00:00Z"}),
        )
        .await
        .unwrap();
    let item = s
        .app
        .db
        .insert("print_queue", json!({"archive_id":id,"status":"printing"}))
        .await
        .unwrap();
    let base = url(&s, &format!("/{id}"));
    assert_eq!(
        value(s.client.get(format!("{base}/delete-impact"))).await,
        json!({"related_queue_items":1,"currently_printing":1})
    );
    assert_eq!(s.client.delete(&base).send().await.unwrap().status(), 409);
    let purge = || {
        s.client
            .post(url(&s, "/purge"))
            .json(&json!({"older_than_days":90}))
    };
    assert_eq!(value(purge()).await["deleted"], 0);
    assert_eq!(
        s.client
            .get(format!("{base}/download"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    s.app
        .db
        .update(
            "print_queue",
            item["id"].as_i64().unwrap(),
            json!({"status":"pending"}),
        )
        .await
        .unwrap();
    assert_eq!(value(purge()).await["deleted"], 1);
    assert!(
        s.app
            .db
            .find("print_queue", json!({"archive_id":id}))
            .await
            .unwrap()
            .is_empty()
    );
    let cfg = url(&s, "/purge/settings");
    assert_eq!(
        s.client
            .put(&cfg)
            .json(&json!({"days":6}))
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    let saved = json!({"days":60,"enabled":true,"purge_stats":false});
    value(s.client.put(&cfg).json(&saved)).await;
    assert_eq!(value(s.client.get(&cfg)).await, saved);
}

#[tokio::test]
async fn own_only_actor_cannot_read_other_artifacts_or_infer_matching_archives() {
    let s = Server::start().await;
    let ownerless = upload(&s).await;
    let group = s
        .app
        .db
        .one("groups", json!({"name":"Operators"}))
        .await
        .unwrap()
        .unwrap();
    let user=value(s.client.post(s.url("/api/v1/users")).json(&json!({"username":"archive-operator","password":"LocalPrint24!","group_ids":[group["id"]]}))).await;
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let session = value(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"archive-operator","password":"LocalPrint24!"})),
    )
    .await;
    let token = session["access_token"].as_str().unwrap();
    let mine = value(
        s.client
            .post(url(&s, "/upload"))
            .bearer_auth(token)
            .multipart(Form::new().part("file", part())),
    )
    .await;
    assert_eq!(mine["created_by_id"], user["id"]);
    let list = value(s.client.get(url(&s, "")).bearer_auth(token)).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["duplicate_count"], 0);
    for suffix in [
        "",
        "/download",
        "/runs",
        "/thumbnail",
        "/plates",
        "/project-page",
        "/duplicates",
    ] {
        let path = url(&s, &format!("/{}{suffix}", ownerless["id"]));
        assert_eq!(
            s.client
                .get(path)
                .bearer_auth(token)
                .send()
                .await
                .unwrap()
                .status(),
            404
        );
    }
    let edit = s
        .client
        .patch(url(&s, &format!("/{}", ownerless["id"])))
        .bearer_auth(token)
        .json(&json!({"notes":"forbidden"}))
        .send()
        .await
        .unwrap();
    assert_eq!(edit.status(), 403);
    let response = s
        .client
        .get(url(
            &s,
            &format!("/compare?archive_ids={},{}", mine["id"], ownerless["id"]),
        ))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    let payload = value(
        s.client
            .post(url(&s, &format!("/{}/slicer-token", mine["id"])))
            .bearer_auth(token),
    )
    .await;
    let download = url(
        &s,
        &format!(
            "/{}/dl/{}/a.3mf",
            mine["id"],
            payload["token"].as_str().unwrap()
        ),
    );
    assert_eq!(s.client.get(&download).send().await.unwrap().status(), 200);
    assert_eq!(s.client.get(&download).send().await.unwrap().status(), 403);
}

#[tokio::test]
async fn archive_slice_creates_pollable_job_without_running_an_engine() {
    let s = Server::start().await;
    let row = upload(&s).await;
    let input = json!({"printer_preset":{"source":"standard","id":"printer"},"process_preset":{"source":"standard","id":"process"},"filament_preset":{"source":"standard","id":"filament"}});
    let res = s
        .client
        .post(url(&s, &format!("/{}/slice", row["id"])))
        .json(&input)
        .send()
        .await
        .unwrap();
    let status = res.status();
    let data = res.json::<Value>().await.unwrap();
    assert_eq!(status, 202, "{data}");
    assert_eq!(data["status"], "pending");
    let job = value(s.client.get(s.url(data["status_url"].as_str().unwrap()))).await;
    assert_eq!(job["source_id"], row["id"]);
    assert_eq!(job["status"], "pending");
}

#[tokio::test]
async fn media_and_fallback_source_stay_in_the_archive_tree() {
    let s = Server::start().await;
    let a=s.app.db.insert("print_archives",json!({"filename":"unavailable.3mf","file_path":"","file_size":0,"extra_data":{"no_3mf_available":true}})).await.unwrap();
    let base = url(&s, &format!("/{}", a["id"]));
    assert_eq!(
        value(s.client.get(url(&s, "/no-3mf-warning"))).await["has_fallback"],
        true
    );
    let out = value(
        s.client
            .post(format!("{base}/source"))
            .multipart(Form::new().part("file", part())),
    )
    .await;
    assert_eq!(
        out["source_3mf_path"],
        format!("archive/no_source/{}/gear.gcode.3mf", a["id"])
    );
    let post = |endpoint: &str, name: &str, data: &'static str| {
        s.client
            .post(format!("{base}/{endpoint}"))
            .multipart(Form::new().part("file", Part::text(data).file_name(name.to_owned())))
    };
    assert_eq!(
        post("source", "gear.gcode.3mf", "invalid")
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        s.client
            .get(format!("{base}/source"))
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .as_ref(),
        project()
    );
    let photo = value(post("photos", "test.jpg", "image")).await;
    let link = format!("{base}/photos/{}", photo["filename"].as_str().unwrap());
    assert_eq!(
        s.client
            .get(&link)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "image"
    );
    assert!(value(s.client.delete(&link)).await["photos"].is_null());
    assert_eq!(s.client.get(&link).send().await.unwrap().status(), 404);
    value(post("f3d", "part.f3d", "design")).await;
    assert_eq!(
        s.client
            .get(format!("{base}/f3d"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "design"
    );
    value(post("timelapse/upload", "video.mp4", "0123456789")).await;
    let video = s
        .client
        .get(format!("{base}/timelapse"))
        .header("range", "bytes=1-3")
        .send()
        .await
        .unwrap();
    assert_eq!(video.status(), 206);
    assert_eq!(video.text().await.unwrap(), "123");
    value(s.client.delete(format!("{base}/timelapse"))).await;
    let qr = s
        .client
        .get(format!("{base}/qrcode?size=120"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(image::load_from_memory(&qr).unwrap().width(), 120);
}

#[tokio::test]
async fn queue_owned_archive_directory_is_removed_but_shared_library_is_kept() {
    let s = Server::start().await;
    for (folder, keep) in [
        ("archive/library/files", true),
        ("archive/queue-example", false),
    ] {
        let dir = s.app.data_dir.join(folder);
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join("a.3mf"), b"file").await.unwrap();
        let a = s
            .app
            .db
            .insert(
                "print_archives",
                json!({"filename":"a.3mf","file_path":format!("{folder}/a.3mf"),"file_size":4}),
            )
            .await
            .unwrap();
        value(s.client.delete(url(&s, &format!("/{}", a["id"])))).await;
        assert_eq!(dir.join("a.3mf").exists(), keep, "{folder}");
    }
}

#[tokio::test]
async fn bounded_failure_trend_excludes_later_events_in_the_last_week() {
    let s = Server::start().await;
    for date in ["2025-02-01", "2025-02-03"] {
        s.app.db.insert("print_log_entries",json!({"created_at":format!("{date}T12:00:00Z"),"status":"failed","failure_reason":"other"})).await.unwrap();
    }
    let report = value(s.client.get(url(
        &s,
        "/analysis/failures?date_from=2025-02-01&date_to=2025-02-02",
    )))
    .await;
    assert_eq!(report["total_prints"], 1);
    assert_eq!(report["trend"][0]["failed_prints"], 1);
}

#[tokio::test]
async fn raw_gcode_remains_downloadable_and_can_be_rehashed() {
    let s = Server::start().await;
    let path = "archive/unassigned/raw/part.gcode";
    let dest = s.app.data_dir.join(path);
    tokio::fs::create_dir_all(dest.parent().unwrap())
        .await
        .unwrap();
    tokio::fs::write(&dest, "G28\n").await.unwrap();
    let row = s
        .app
        .db
        .insert(
            "print_archives",
            json!({"filename":"part.gcode","file_path":path,"file_size":4}),
        )
        .await
        .unwrap();
    let base = url(&s, &format!("/{}", row["id"]));
    assert_eq!(
        value(s.client.get(format!("{base}/plates"))).await["has_gcode"],
        true
    );
    let response = s
        .client
        .get(format!("{base}/download"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["content-type"], "text/x-gcode");
    assert_eq!(response.text().await.unwrap(), "G28\n");
    assert_eq!(
        s.client
            .get(format!("{base}/gcode?plate=2"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        value(s.client.post(url(&s, "/backfill-hashes"))).await["updated"],
        1
    );
    let data = value(s.client.get(&base)).await;
    assert_eq!(data["content_hash"].as_str().unwrap().len(), 64);
    assert_eq!(
        value(s.client.post(url(&s, "/backfill-hashes"))).await["updated"],
        0
    );
}

#[tokio::test]
async fn snapshot_energy_ranges_and_event_costs_are_distinct() {
    let s = Server::start().await;
    let plug = s
        .app
        .db
        .insert(
            "smart_plugs",
            json!({"name":"Local plug","plug_type":"mqtt"}),
        )
        .await
        .unwrap();
    for (date, kwh) in [
        ("2025-01-01", 50.0),
        ("2025-01-06", 53.5),
        ("2025-02-01", 62.5),
    ] {
        s.app.db.insert("smart_plug_energy_snapshots",json!({"plug_id":plug["id"],"recorded_at":format!("{date}T12:00:00Z"),"lifetime_kwh":kwh})).await.unwrap();
    }
    s.app
        .db
        .set_setting("energy_cost_per_kwh", "0.25")
        .await
        .unwrap();
    let range = url(&s, "/stats?date_from=2025-01-02&date_to=2025-01-31");
    let report = value(s.client.get(&range)).await;
    assert_eq!(report["total_energy_kwh"], 3.5);
    assert_eq!(report["total_energy_cost"], 0.875);
    assert_eq!(report["energy_data_warming_up"], false);
    assert_eq!(
        value(s.client.get(url(&s, "/stats"))).await["total_energy_kwh"],
        62.5
    );
    s.app
        .db
        .set_setting("energy_tracking_mode", "per_print")
        .await
        .unwrap();
    s.app.db.insert("print_log_entries",json!({"status":"cancelled","energy_kwh":1.5,"energy_cost":0.7,"created_at":"2025-01-10T12:00:00Z"})).await.unwrap();
    let per_print = value(s.client.get(&range)).await;
    assert_eq!(per_print["total_energy_kwh"], 1.5);
    assert_eq!(per_print["total_energy_cost"], 0.7);
    assert_eq!(per_print["cancelled_prints"], 1);
}

#[tokio::test]
async fn recompute_costs_rescan_and_filter_by_printer() {
    let s = Server::start().await;
    let printer = s
        .app
        .db
        .insert("printers", json!({"name":"Offline","provider":"moonraker"}))
        .await
        .unwrap();
    let p = printer["id"].as_i64().unwrap();
    let a = value(
        s.client
            .post(url(&s, &format!("/upload?printer_id={p}")))
            .multipart(Form::new().part("file", part())),
    )
    .await;
    let id = a["id"].as_i64().unwrap();
    let base = url(&s, &format!("/{id}"));
    upload(&s).await;
    let rows = value(s.client.get(url(&s, &format!("?printer_id={p}")))).await;
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["id"], id);
    assert_eq!(
        value(s.client.post(format!("{base}/favorite"))).await["is_favorite"],
        true
    );
    s.app
        .db
        .set_setting("default_filament_cost", "40")
        .await
        .unwrap();
    assert_eq!(
        value(s.client.post(url(&s, "/recalculate-costs"))).await["updated"],
        2
    );
    assert_eq!(value(s.client.get(&base)).await["cost"], 0.5);
    s.app
        .db
        .update(
            "print_archives",
            id,
            json!({"filament_used_grams":null,"print_name":"custom"}),
        )
        .await
        .unwrap();
    let row = value(s.client.post(format!("{base}/rescan"))).await;
    assert_eq!(row["filament_used_grams"], 12.5);
    assert_eq!(row["print_name"], "custom");
    let out = value(s.client.post(url(&s, "/rescan-all"))).await;
    assert_eq!(out["updated"], 2);
}

#[tokio::test]
#[ignore = "requires local ffmpeg and ffprobe with libx264"]
async fn timelapse_info_thumbnails_and_edit_use_local_video() {
    let s = Server::start().await;
    let a = upload(&s).await;
    let path = s.app.data_dir.join("fixture.mkv");
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=96x64:d=1:r=8",
            "-c:v",
            "libx264",
        ])
        .arg(&path)
        .status()
        .await
        .unwrap();
    assert!(status.success());
    let base = url(&s, &format!("/{}/timelapse", a["id"]));
    value(
        s.client
            .post(format!("{base}/upload"))
            .multipart(Form::new().part(
                "file",
                Part::bytes(tokio::fs::read(path).await.unwrap()).file_name("clip.mkv"),
            )),
    )
    .await;
    let data = value(s.client.get(format!("{base}/info"))).await;
    assert_eq!(data["codec"], "h264");
    assert_eq!(data["width"], 96);
    let replaced = value(
        s.client
            .post(format!("{base}/process"))
            .multipart(Form::new().text("save_mode", "replace")),
    )
    .await;
    assert!(replaced["output_path"].as_str().unwrap().ends_with(".mp4"));
    let download = s.client.get(&base).send().await.unwrap();
    assert_eq!(download.headers()["content-type"], "video/mp4");
    assert_eq!(&download.bytes().await.unwrap()[4..8], b"ftyp");
    let frames = value(s.client.get(format!("{base}/thumbnails?count=2"))).await;
    assert_eq!(frames["thumbnails"].as_array().unwrap().len(), 2);
    let edited = value(
        s.client.post(format!("{base}/process")).multipart(
            Form::new()
                .text("speed", "2")
                .text("save_mode", "new")
                .text("output_filename", "result"),
        ),
    )
    .await;
    assert_eq!(edited["status"], "completed");
    assert!(
        s.app
            .file(edited["output_path"].as_str().unwrap())
            .unwrap()
            .metadata()
            .unwrap()
            .len()
            > 0
    );
}

#[tokio::test]
async fn api_keys_respect_printer_scope_and_cannot_purge_history() {
    let s = Server::start().await;
    let printer = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Local printer","provider":"bambu"}),
        )
        .await
        .unwrap();
    let own = value(
        s.client
            .post(url(&s, &format!("/upload?printer_id={}", printer["id"])))
            .multipart(Form::new().part("file", part())),
    )
    .await;
    let other = upload(&s).await;
    let key = value(s.client.post(s.url("/api/v1/api-keys")).json(&json!({
        "name":"Archive management",
        "printer_ids":[printer["id"]],
        "can_manage_archives":true,
        "can_read_status":true
    })))
    .await;
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let key = key["key"].as_str().unwrap();
    let rows = value(s.client.get(url(&s, "")).header("X-API-Key", key)).await;
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["id"], own["id"]);
    let outside = url(&s, &format!("/{}/download", other["id"]));
    assert_eq!(
        s.client
            .get(outside)
            .header("X-API-Key", key)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let primary = url(&s, &format!("/{}", own["id"]));
    assert_eq!(
        s.client
            .delete(format!("{primary}?purge_stats=true"))
            .header("X-API-Key", key)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        value(s.client.delete(primary).header("X-API-Key", key)).await["purged_from_stats"],
        false
    );
}

#[tokio::test]
async fn reprint_uses_the_queue_and_reports_the_pending_item() {
    let s = Server::start().await;
    let row = upload(&s).await;
    let p = s
        .app
        .db
        .insert(
            "printers",
            json!({"name":"Test","provider":"bambu","model":"X1C"}),
        )
        .await
        .unwrap();
    let item = value(
        s.client
            .post(s.url("/api/v1/queue"))
            .json(&json!({"archive_id":row["id"],"printer_id":p["id"],"manual_start":true})),
    )
    .await;
    assert_eq!(item["status"], "pending");
    assert_eq!(item["archive_id"], row["id"]);
    let info = value(
        s.client
            .get(url(&s, &format!("/{}/delete-impact", row["id"]))),
    )
    .await;
    assert_eq!(
        info,
        json!({"related_queue_items":1,"currently_printing":0})
    );
    assert!(s.app.db.list("device_commands").await.unwrap().is_empty());
}

#[tokio::test]
async fn migrated_absolute_paths_and_source_by_name_use_current_data_directory() {
    let s = Server::start().await;
    let a = upload(&s).await;
    let path = a["file_path"].as_str().unwrap();
    s.app
        .db
        .update(
            "print_archives",
            a["id"].as_i64().unwrap(),
            json!({
                "file_path":format!("/app/data/{path}"),"print_name":"Gear"
            }),
        )
        .await
        .unwrap();
    let result =
        value(s.client.post(url(&s, "/upload-source")).multipart(
            Form::new().part("file", Part::bytes(project()).file_name("Gear_source.3mf")),
        ))
        .await;
    assert_eq!(result["archive_id"], a["id"]);
    let src = result["source_3mf_path"].as_str().unwrap();
    assert!(src.starts_with("archive/unassigned/"));
    assert!(src.ends_with("/source/Gear_source.3mf"));
    assert_eq!(
        tokio::fs::read(s.app.file(src).unwrap()).await.unwrap(),
        project()
    );
}

async fn scoped_reprint() -> (Server, String, String, i64) {
    let s = Server::start().await;
    let mut printers = vec![];
    for name in ["Source", "Destination"] {
        printers.push(
            s.app
                .db
                .insert("printers", json!({"name":name,"provider":"bambu"}))
                .await
                .unwrap()["id"]
                .clone(),
        );
    }
    let a = value(
        s.client
            .post(url(&s, &format!("/upload?printer_id={}", printers[0])))
            .multipart(Form::new().part("file", part())),
    )
    .await;
    let mut last = 0;
    for (index, p) in printers.iter().enumerate() {
        let run = s.app.db.insert("print_log_entries",json!({"archive_id":a["id"],"printer_id":p,"status":"completed","started_at":format!("2025-01-0{}T00:00:00Z",index+1),"filament_used_grams":12.5})).await.unwrap();
        last = run["id"].as_i64().unwrap();
    }
    let key=value(s.client.post(s.url("/api/v1/api-keys")).json(&json!({"name":"Scoped","printer_ids":[printers[0]],"can_manage_archives":true,"can_read_status":true}))).await;
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let base = url(&s, &format!("/{}", a["id"]));
    (s, base, key["key"].as_str().unwrap().to_owned(), last)
}

#[tokio::test]
async fn scoped_archive_excludes_reprints_on_other_printers() {
    let (s, base, key, _) = scoped_reprint().await;
    let detail = value(s.client.get(base).header("X-API-Key", &key)).await;
    let list = value(s.client.get(url(&s, "")).header("X-API-Key", &key)).await;
    for a in [&detail, &list[0]] {
        assert_eq!(a["run_count"], 1);
        assert_eq!(a["successful_run_count"], 1);
        assert_eq!(a["total_filament_actual_grams"], 12.5);
        assert_eq!(a["last_run_at"], "2025-01-01T00:00:00Z");
    }
}

#[tokio::test]
async fn scoped_update_leaves_latest_foreign_run_unchanged() {
    let (s, base, key, last) = scoped_reprint().await;
    let a = value(
        s.client
            .patch(base)
            .header("X-API-Key", key)
            .json(&json!({"status":"failed","failure_reason":"other"})),
    )
    .await;
    assert_eq!(a["status"], "failed");
    let run = s.app.db.get("print_log_entries", last).await.unwrap();
    assert_eq!(run["status"], "completed");
    assert!(run["failure_reason"].is_null());
}

#[tokio::test]
async fn workbook_removes_forbidden_xml_scalars() {
    let s = Server::start().await;
    let a = upload(&s).await;
    s.app
        .db
        .update(
            "print_archives",
            a["id"].as_i64().unwrap(),
            json!({"notes":"A\u{fffe}&\u{ffff}😀"}),
        )
        .await
        .unwrap();
    let sheet = s
        .client
        .get(url(&s, "/export?format=xlsx&fields=notes"))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let mut z = ZipArchive::new(Cursor::new(sheet)).unwrap();
    let mut xml = String::new();
    z.by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains("A&amp;😀"), "{xml}");
}

#[tokio::test]
async fn delete_preserves_shared_queue_directory() {
    let s = Server::start().await;
    let dir = s.app.data_dir.join("archive/queue-shared");
    std::fs::create_dir_all(&dir).unwrap();
    let mut ids = vec![];
    for name in ["a.3mf", "b.3mf"] {
        std::fs::write(dir.join(name), name).unwrap();
        ids.push(s.app.db.insert("print_archives",json!({"filename":name,"file_path":format!("archive/queue-shared/{name}"),"file_size":5})).await.unwrap()["id"].clone());
    }
    value(s.client.delete(url(&s, &format!("/{}", ids[0])))).await;
    let response = s
        .client
        .get(url(&s, &format!("/{}/download", ids[1])))
        .send()
        .await
        .unwrap();
    assert_eq!(response.text().await.unwrap(), "b.3mf");
}

#[tokio::test]
async fn filtered_energy_excludes_unrelated_plugs() {
    let s = Server::start().await;
    let printer = s
        .app
        .db
        .insert("printers", json!({"name":"P","provider":"bambu"}))
        .await
        .unwrap();
    for (id, kwh) in [(printer["id"].clone(), 2), (Value::Null, 7)] {
        let plug = s
            .app
            .db
            .insert(
                "smart_plugs",
                json!({"name":format!("plug{kwh}"),"plug_type":"mqtt","printer_id":id}),
            )
            .await
            .unwrap();
        s.app.db.insert("smart_plug_energy_snapshots",json!({"plug_id":plug["id"],"recorded_at":"2025-01-01T12:00:00Z","lifetime_kwh":kwh})).await.unwrap();
    }
    let report = value(
        s.client
            .get(url(&s, &format!("/stats?printer_id={}", printer["id"]))),
    )
    .await;
    assert_eq!(report["total_energy_kwh"], 2.0);
    s.app
        .db
        .insert(
            "print_log_entries",
            json!({"status":"completed","energy_kwh":1.25,"energy_cost":0.5}),
        )
        .await
        .unwrap();
    let user = value(s.client.get(url(&s, "/stats?created_by_id=-1"))).await;
    assert_eq!(user["total_energy_kwh"], 1.25);
    assert_eq!(user["total_energy_cost"], 0.5);
    assert_eq!(
        value(s.client.get(url(&s, "/stats?project_id=123"))).await["total_energy_kwh"],
        0.0
    );
}

#[tokio::test]
async fn search_uses_rebuilt_index_and_visible_duplicate_history() {
    let s = Server::start().await;
    let first = upload(&s).await;
    let second = upload(&s).await;
    s.app
        .db
        .update(
            "print_archives",
            second["id"].as_i64().unwrap(),
            json!({"notes":"nested\"quote x% ÅÄ"}),
        )
        .await
        .unwrap();
    let search = || {
        s.client
            .get(url(&s, "/search"))
            .query(&[("q", "ted\"quo x%"), ("limit", "1")])
    };
    let page = value(search()).await;
    let short = value(s.client.get(url(&s, "/search")).query(&[("q", "åä")])).await;
    assert_eq!(short[0]["id"], second["id"]);
    let missing = value(
        s.client
            .get(url(&s, "/search"))
            .query(&[("q", "ted\"quo x_")]),
    )
    .await;
    assert_eq!(missing, json!([]));
    assert_eq!(page[0]["id"], second["id"]);
    assert_eq!(page[0]["original_archive_id"], first["id"]);
    assert_eq!(page[0]["duplicate_sequence"], 1);
    if let layercove_rs::Db::Sqlite(pool) = &s.app.db {
        sqlx::query("INSERT INTO archive_fts(archive_fts) VALUES('delete-all')")
            .execute(pool)
            .await
            .unwrap();
        assert_eq!(value(search()).await, json!([]));
        value(s.client.post(url(&s, "/search/rebuild-index"))).await;
        assert_eq!(value(search()).await, page);
    }
}

#[tokio::test]
async fn nozzle_groups_are_local_to_each_plate() {
    let s = Server::start().await;
    let a = value(
        s.client
            .post(url(&s, "/upload"))
            .multipart(Form::new().part(
                "file",
                Part::bytes(project_with_groups(true)).file_name("dual.3mf"),
            )),
    )
    .await;
    for (plate, nozzle) in [(2, 1), (3, 0)] {
        let data = value(s.client.get(url(
            &s,
            &format!("/{}/filament-requirements?plate_id={plate}", a["id"]),
        )))
        .await;
        assert_eq!(data["filaments"][0]["nozzle_id"], nozzle);
    }
}

#[tokio::test]
async fn tiny_archive_page_does_not_decode_off_page_payloads() {
    let s = Server::start().await;
    let layercove_rs::Db::Sqlite(pool) = &s.app.db else {
        return;
    };
    let prior = upload(&s).await;
    let next = upload(&s).await;
    let last = upload(&s).await;
    sqlx::query("UPDATE print_archives SET extra_data='malformed' WHERE id=?")
        .bind(prior["id"].as_i64().unwrap())
        .execute(pool)
        .await
        .unwrap();
    let page = value(s.client.get(url(&s, "?limit=2"))).await;
    assert_eq!(page[0]["id"], last["id"]);
    assert_eq!(page[1]["id"], next["id"]);
    assert_eq!(page[1]["original_archive_id"], prior["id"]);
    assert_eq!(page[1]["duplicate_count"], 2);
}
