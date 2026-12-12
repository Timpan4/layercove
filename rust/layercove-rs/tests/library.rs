use layercove_rs::testing::Server;
use reqwest::{
    RequestBuilder,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn url(server: &Server, path: &str) -> String {
    server.url(&format!("/api/v1/library/{path}"))
}
async fn result(req: RequestBuilder, status: u16) -> Value {
    let response = req
        .header("accept", "application/json")
        .send()
        .await
        .unwrap();
    let code = response.status().as_u16();
    let body = response.text().await.unwrap();
    assert_eq!(code, status, "{body}");
    serde_json::from_str(&body).unwrap()
}
fn upload(s: &Server, endpoint: &str, name: &str, bytes: Vec<u8>) -> RequestBuilder {
    s.client
        .post(url(s, endpoint))
        .multipart(Form::new().part("file", Part::bytes(bytes).file_name(name.to_owned())))
}
fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        out.start_file(*name, SimpleFileOptions::default()).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[tokio::test]
async fn files_roundtrip_folders_tags_duplicates_and_trash() {
    let s = &Server::start().await;
    let folder = result(
        s.client
            .post(url(s, "folders"))
            .json(&json!({"name":"Parts","is_external":true})),
        200,
    )
    .await;
    let root = folder["id"].as_i64().unwrap();
    assert_eq!(folder["is_external"], false);
    let nested = result(
        s.client
            .post(url(s, "folders"))
            .json(&json!({"name":"Body","parent_id":root})),
        200,
    )
    .await;
    let child = nested["id"].as_i64().unwrap();
    result(
        s.client
            .put(url(s, &format!("folders/{root}")))
            .json(&json!({"parent_id":child})),
        400,
    )
    .await;
    let bytes = vec![42; 3 * 1024 * 1024 + 15];
    let a = result(upload(s, "files", "part.obj", bytes.clone()), 200).await;
    let id = a["id"].as_i64().unwrap();
    assert_eq!(a["file_size"], bytes.len());
    let b = result(upload(s, "files", "copy.obj", bytes.clone()), 200).await;
    assert_eq!(b["duplicate_of"], id);
    let path = format!("files/{id}");
    let file = result(s.client.get(url(s, &path)), 200).await;
    assert_eq!(file["duplicate_count"], 1);
    assert!(
        file["file_path"]
            .as_str()
            .unwrap()
            .starts_with("archive/library/files/")
    );
    let stored = s.app.data_dir.join(file["file_path"].as_str().unwrap());
    assert_eq!(
        s.client
            .get(url(s, &format!("{path}/download")))
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap(),
        bytes
    );
    result(
        s.client
            .put(url(s, &path))
            .json(&json!({"filename":"../invalid.obj"})),
        400,
    )
    .await;
    let changed = result(
        s.client
            .put(url(s, &path))
            .json(&json!({"filename":"Gear.obj","file_path":"x","notes":"v1"})),
        200,
    )
    .await;
    assert_eq!(changed["file_path"], file["file_path"]);
    assert_eq!(changed["filename"], "Gear.obj");
    let moved = result(
        s.client
            .post(url(s, "files/move"))
            .json(&json!({"file_ids":[id],"folder_id":child})),
        200,
    )
    .await;
    assert_eq!(moved["moved"], 1);
    let list = result(
        s.client
            .get(url(s, &format!("files?recursive=true&folder_id={root}"))),
        200,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], id);
    let tree = result(s.client.get(url(s, "folders")), 200).await;
    assert_eq!(tree[0]["children"][0]["file_count"], 1);
    let tag = result(
        s.client.post(url(s, "tags")).json(&json!({"name":" Red "})),
        201,
    )
    .await;
    let second = result(
        s.client
            .post(url(s, "tags"))
            .json(&json!({"name":"Release"})),
        201,
    )
    .await;
    result(
        s.client.post(url(s, "tags")).json(&json!({"name":"red"})),
        409,
    )
    .await;
    let tag_id = tag["id"].as_i64().unwrap();
    let tag2 = second["id"].as_i64().unwrap();
    for count in [2, 0] {
        let reply = result(
            s.client
                .post(url(s, "tags/bulk-assign"))
                .json(&json!({"file_ids":[id,b["id"]],"tag_ids":[tag_id]})),
            200,
        )
        .await;
        assert_eq!(reply["associations_added"], count);
    }
    result(
        s.client
            .post(url(s, "tags/bulk-assign"))
            .json(&json!({"file_ids":[id],"tag_ids":[tag2]})),
        200,
    )
    .await;
    let matches = result(
        s.client.get(url(
            s,
            &format!("files?tag_ids={tag2}&tag_ids={tag_id}&folder_id={root}"),
        )),
        200,
    )
    .await;
    assert_eq!(matches.as_array().unwrap().len(), 1);
    assert_eq!(matches[0]["tags"].as_array().unwrap().len(), 2);
    let deleted = result(s.client.delete(url(s, &path)), 200).await;
    assert_eq!(deleted["trashed"], true);
    result(s.client.get(url(s, &path)), 404).await;
    assert!(stored.exists());
    let trash = result(s.client.get(url(s, "trash")), 200).await;
    assert_eq!(trash["items"][0]["folder_name"], "Body");
    result(s.client.post(url(s, &format!("trash/{id}/restore"))), 200).await;
    assert_eq!(
        result(s.client.get(url(s, &path)), 200).await["notes"],
        "v1"
    );
    result(s.client.delete(url(s, &path)), 200).await;
    result(s.client.delete(url(s, &format!("trash/{id}"))), 200).await;
    assert!(!stored.exists());
    assert_eq!(
        result(s.client.get(url(s, "stats")), 200).await["total_files"],
        1
    );
}

#[tokio::test]
async fn zip_import_is_confined_and_readme_prioritized() {
    let s = &Server::start().await;
    let data = zip(&[
        ("a/A.md", b"Wrong"),
        ("a/README.md", b"# Right"),
        ("__MACOSX/._entry", b"foo"),
        ("../escape.txt", b"bad"),
        ("a/b/part.stl", b"stub"),
    ]);
    let response = result(
        upload(
            s,
            "files/extract-zip?create_folder_from_zip=true",
            "Parts.zip",
            data,
        ),
        200,
    )
    .await;
    assert_eq!(response["extracted"], 3);
    assert_eq!(response["folders_created"], 3);
    assert_eq!(response["errors"].as_array().unwrap().len(), 1);
    let folder = &response["files"][0]["folder_id"];
    let readme = result(
        s.client.get(url(s, &format!("folders/{folder}/readme"))),
        200,
    )
    .await;
    assert_eq!(
        readme,
        json!({"filename":"README.md","content":"# Right","truncated":false})
    );
    for name in ["part.3mf", "part.gcode.3mf", "part.gcode", "../escaped.stl"] {
        result(upload(s, "files", name, b"G1 X1".to_vec()), 400).await;
    }
    result(
        s.client
            .get(url(s, "files?internal_only=true&external_only=true")),
        400,
    )
    .await;
    assert_eq!(
        result(s.client.get(url(s, "stats")), 200).await["total_files"],
        3
    );
}

#[tokio::test]
async fn preview_plates_requirements_and_gcode() {
    let s = &Server::start().await;
    let data=zip(&[
        ("Metadata/plate_2.gcode",b"G1 X2\n"),
        ("Metadata/plate_5.gcode",b"G1 X5\n"),
        ("Metadata/model_settings.config",br#"<config><plate><metadata key="plater_id" value="2"/><metadata key="plater_name" value="Head"/></plate></config>"#),
        ("Metadata/slice_info.config",br##"<config><plate><metadata key="index" value="2"/><metadata key="prediction" value="121"/><metadata key="weight" value="12.3"/><filament id="2" type="PLA" color="#FF0000" used_g="12.3" used_m="4.3" tray_info_idx="GFA00"/><object name="Cube"/></plate></config>"##),
        ("Metadata/plate_2.png",b"\x89PNG\r\n\x1a\nsample")
    ]);
    let file = result(upload(s, "files", "Gear.gcode.3mf", data), 200).await;
    let id = file["id"].as_i64().unwrap();
    assert_eq!(file["file_type"], "gcode.3mf");
    let path = format!("files/{id}");
    let plates = result(s.client.get(url(s, &format!("{path}/plates"))), 200).await;
    assert_eq!(plates["is_multi_plate"], true);
    assert_eq!(plates["plates"][0]["name"], "Head");
    assert_eq!(plates["plates"][0]["objects"], json!(["Cube"]));
    assert_eq!(plates["plates"][0]["print_time_seconds"], 121);
    let materials = result(
        s.client
            .get(url(s, &format!("{path}/filament-requirements?plate_id=2"))),
        200,
    )
    .await;
    assert_eq!(materials["filaments"][0]["slot_id"], 2);
    assert_eq!(materials["filaments"][0]["used_grams"], 12.3);
    result(
        s.client
            .get(url(s, &format!("{path}/filament-requirements?plate_id=3"))),
        400,
    )
    .await;
    let gcode = s
        .client
        .get(url(s, &format!("{path}/gcode")))
        .send()
        .await
        .unwrap();
    assert_eq!(gcode.text().await.unwrap(), "G1 X2\n");
    let thumbnail = s
        .client
        .get(url(s, &format!("{path}/plate-thumbnail/2")))
        .send()
        .await
        .unwrap();
    assert_eq!(
        thumbnail.bytes().await.unwrap(),
        &b"\x89PNG\r\n\x1a\nsample"[..]
    );
}

#[tokio::test]
async fn one_use_download_and_queue_dispatch() {
    let s = &Server::start().await;
    let data = zip(&[("Metadata/plate_1.gcode", b"G1 X2\n")]);
    let file = result(upload(s, "files", "Gear.gcode.3mf", data.clone()), 200).await;
    let id = file["id"].as_i64().unwrap();
    let path = format!("files/{id}");
    let token = result(s.client.post(url(s, &format!("{path}/slicer-token"))), 200).await;
    let download = url(
        s,
        &format!("{path}/dl/{}/Gear.3mf", token["token"].as_str().unwrap()),
    );
    assert_eq!(
        s.client
            .get(&download)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap(),
        data
    );
    result(s.client.get(download), 403).await;
    result(
        s.client.post(url(s, &format!("{path}/print?printer_id=1"))),
        410,
    )
    .await;
    let queue = result(
        s.client
            .post(url(s, "files/add-to-queue"))
            .json(&json!({"file_ids":[id,91827]})),
        200,
    )
    .await;
    assert_eq!(queue["added"][0]["file_id"], id, "{queue}");
    assert_eq!(queue["errors"][0]["file_id"], 91827);
}

#[tokio::test]
async fn purge_age_setting_and_batch_restore() {
    let s = &Server::start().await;
    let file = result(upload(s, "files", "old.obj", vec![1, 2, 3]), 200).await;
    let old = file["id"].as_i64().unwrap();
    s.app
        .db
        .update(
            "library_files",
            old,
            json!({"created_at":"2020-01-01T10:00:00Z"}),
        )
        .await
        .unwrap();
    result(upload(s, "files", "new.obj", vec![3, 4, 5]), 200).await;
    result(
        s.client
            .put(url(s, "trash/settings"))
            .json(&json!({"retention_days":0})),
        422,
    )
    .await;
    result(
        s.client
            .put(url(s, "trash/settings"))
            .json(&json!({"retention_days":12})),
        200,
    )
    .await;
    let dry = result(
        s.client.get(url(s, "purge/preview?older_than_days=365")),
        200,
    )
    .await;
    assert_eq!(dry["sample_filenames"], json!(["old.obj"]));
    assert_eq!(dry["total_bytes"], 3);
    let purge = result(
        s.client
            .post(url(s, "purge"))
            .json(&json!({"older_than_days":365})),
        200,
    )
    .await;
    assert_eq!(purge["moved_to_trash"], 1);
    let trash = result(s.client.get(url(s, "trash")), 200).await;
    assert_eq!(trash["retention_days"], 12);
    assert_eq!(trash["items"][0]["id"], old);
    let empty = result(s.client.delete(url(s, "trash")), 200).await;
    assert_eq!(empty["deleted"], 1);
    assert_eq!(
        result(s.client.get(url(s, "stats")), 200).await["total_files"],
        1
    );
}

#[tokio::test]
async fn stl_render_returns_nonempty_raster() {
    let s = &Server::start().await;
    let stl=b"solid cube\nfacet normal 0 0 1\n outer loop\n  vertex 0 0 0\n  vertex 1 0 0\n  vertex 1 1 0\n endloop\nendfacet\nendsolid cube\n";
    let file = result(
        upload(
            s,
            "files?generate_stl_thumbnails=false",
            "part.stl",
            stl.to_vec(),
        ),
        200,
    )
    .await;
    let fid = file["id"].as_i64().unwrap();
    assert!(file["thumbnail_path"].is_null());
    let batch = result(
        s.client
            .post(url(s, "generate-stl-thumbnails"))
            .json(&json!({"file_ids":[fid]})),
        200,
    )
    .await;
    assert_eq!(batch["succeeded"], 1, "{batch}");
    let thumbnail = s
        .client
        .get(url(s, &format!("files/{fid}/thumbnail")))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let raster = image::load_from_memory(&thumbnail).unwrap().to_rgba8();
    assert_eq!(raster.dimensions(), (256, 256));
    let visible = raster.pixels().filter(|p| p.0[3] != 0).count();
    assert!(visible > 500 && visible < 256 * 256);
}

#[tokio::test]
async fn slice_enqueues_without_starting_workers() {
    let s = &Server::start().await;
    let file = result(
        upload(
            s,
            "files",
            "part.stl",
            b"solid part\nendsolid part\n".to_vec(),
        ),
        200,
    )
    .await;
    let fid = file["id"].as_i64().unwrap();
    let slice = url(s, &format!("files/{fid}/slice"));
    result(s.client.post(&slice).json(&json!({})), 422).await;
    let job = result(
        s.client
            .post(slice)
            .json(&json!({"printer_preset_id":1,"process_preset_id":2,"filament_preset_id":3})),
        202,
    )
    .await;
    assert_eq!(job["status"], "pending");
    let stored = s
        .app
        .db
        .get("slice_jobs", job["job_id"].as_i64().unwrap())
        .await
        .unwrap();
    assert_eq!(stored["source_kind"], "library_file");
    assert_eq!(stored["source_id"], fid);
}

#[tokio::test]
async fn pending_archive_is_single_use_and_retains_content() {
    let s = &Server::start().await;
    let data = zip(&[("Metadata/plate_1.gcode", b"G1 X3")]);
    let dir = s.app.data_dir.join("virtual_printer/uploads/1");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Test.gcode.3mf");
    std::fs::write(&path, &data).unwrap();
    let row=s.app.db.insert("pending_uploads",json!({"filename":"Test.gcode.3mf","file_size":data.len(),"file_path":path,"metadata_print_name":"Original","status":"pending"})).await.unwrap();
    let pending = s.url("/api/v1/pending-uploads");
    let list = result(s.client.get(&pending), 200).await;
    assert_eq!(list[0]["display_name"], "Original");
    assert!(list[0].get("file_path").is_none());
    s.app
        .db
        .set_setting("virtual_printer_archive_name_source", "filename")
        .await
        .unwrap();
    let archive = format!("{pending}/{}/archive", row["id"]);
    let saved = result(
        s.client
            .post(&archive)
            .json(&json!({"notes":"Kept","tags":"pilot"})),
        200,
    )
    .await;
    assert_eq!(saved["print_name"], "Test");
    result(s.client.post(archive), 400).await;
    let record = s
        .app
        .db
        .get("print_archives", saved["id"].as_i64().unwrap())
        .await
        .unwrap();
    assert_eq!(record["notes"], "Kept");
    assert_eq!(
        std::fs::read(s.app.file(record["file_path"].as_str().unwrap()).unwrap()).unwrap(),
        data
    );
    assert!(!path.exists());
    assert_eq!(
        result(s.client.get(format!("{pending}/count")), 200).await["count"],
        0
    );
}

#[tokio::test]
async fn ownership_is_enforced_across_reads_writes_and_media() {
    let s = &Server::start().await;
    let other = result(upload(s, "files", "private.obj", vec![9]), 200).await;
    let fid = other["id"].as_i64().unwrap();
    let password = uuid::Uuid::new_v4().to_string();
    let hash = layercove_rs::auth::hash_password(&password).await.unwrap();
    let user=s.app.db.insert("users",json!({"username":"ownonly","password_hash":hash,"is_active":true,"auth_source":"local","role":"user"})).await.unwrap();
    let group=s.app.db.insert("groups",json!({"name":"Own files only","permissions":["library:read_own","library:update_own","library:upload","library:delete_own","queue:create"]})).await.unwrap();
    s.app
        .db
        .insert(
            "user_groups",
            json!({"user_id":user["id"],"group_id":group["id"]}),
        )
        .await
        .unwrap();
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let login = result(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"ownonly","password":password})),
        200,
    )
    .await;
    let auth = login["access_token"].as_str().unwrap();
    let my_file = result(upload(s, "files", "my.obj", vec![9]).bearer_auth(auth), 200).await;
    let project = s
        .app
        .db
        .insert("projects", json!({"name":"Restricted"}))
        .await
        .unwrap();
    let mine = my_file["id"].as_i64().unwrap();
    s.app
        .db
        .update("library_files", mine, json!({"project_id":project["id"]}))
        .await
        .unwrap();
    let detail = result(
        s.client
            .get(url(s, &format!("files/{mine}")))
            .bearer_auth(auth),
        200,
    )
    .await;
    assert_eq!(detail["project_name"], Value::Null);
    assert_eq!(my_file["duplicate_of"], Value::Null);
    let files = result(s.client.get(url(s, "files")).bearer_auth(auth), 200).await;
    assert_eq!(files.as_array().unwrap().len(), 1);
    assert_eq!(files[0]["created_by_username"], "ownonly");
    assert_eq!(files[0]["duplicate_count"], 0);
    for suffix in [
        "",
        "/thumbnail",
        "/download",
        "/plates",
        "/filament-requirements",
    ] {
        result(
            s.client
                .get(url(s, &format!("files/{fid}{suffix}")))
                .bearer_auth(auth),
            404,
        )
        .await;
    }
    result(
        s.client
            .delete(url(s, &format!("files/{fid}")))
            .bearer_auth(auth),
        403,
    )
    .await;
    result(
        s.client
            .put(url(s, &format!("files/{fid}")))
            .bearer_auth(auth)
            .json(&json!({"filename":"stolen.obj"})),
        403,
    )
    .await;
    result(
        s.client
            .post(url(s, &format!("files/{fid}/slicer-token")))
            .bearer_auth(auth),
        404,
    )
    .await;
    result(
        s.client
            .post(url(s, "tags"))
            .bearer_auth(auth)
            .json(&json!({"name":"Private"})),
        403,
    )
    .await;
    result(
        s.client.get(url(s, "trash/settings")).bearer_auth(auth),
        403,
    )
    .await;
    let my_id = &my_file["id"];
    let token = result(
        s.client
            .post(url(s, &format!("files/{my_id}/slicer-token")))
            .bearer_auth(auth),
        200,
    )
    .await;
    let download = url(
        s,
        &format!(
            "files/{my_id}/dl/{}/my.obj",
            token["token"].as_str().unwrap()
        ),
    );
    assert_eq!(
        s.client
            .get(&download)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap(),
        &[9][..]
    );
    result(s.client.get(download), 403).await;
    result(
        s.client
            .delete(url(s, &format!("files/{my_id}")))
            .bearer_auth(auth),
        200,
    )
    .await;
    assert_eq!(
        result(s.client.get(url(s, "trash")).bearer_auth(auth), 200).await["total"],
        1
    );
}

#[tokio::test]
async fn makerworld_import_over_loopback_tls_deduplicates_visible_files() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    use tokio_rustls::{
        TlsAcceptor,
        rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer},
    };
    let s = Server::start().await;
    let mut app = s.app.clone();
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let cert = rcgen::generate_simple_self_signed(vec![
        "api.bambulab.com".into(),
        "makerworld.bblmw.com".into(),
    ])
    .unwrap();
    let key = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
    let config = ServerConfig::builder_with_provider(
        tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![cert.cert.der().clone()], key.into())
    .unwrap();
    let tls = TlsAcceptor::from(std::sync::Arc::new(config));
    app.http = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .tls_certs_only([reqwest::Certificate::from_der(cert.cert.der()).unwrap()])
        .resolve("api.bambulab.com", address)
        .resolve("makerworld.bblmw.com", address)
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    app.db
        .set_setting("bambu_cloud_token", "fake-cloud-token")
        .await
        .unwrap();
    let payload = zip(&[("Metadata/plate_1.gcode", b"G1 X7")]);
    let expected = payload.clone();
    let (stop, mut shutdown) = tokio::sync::oneshot::channel::<()>();
    let upstream = tokio::spawn(async move {
        let mut downloads = 0;
        loop {
            let (socket, _) = tokio::select! {
                _=&mut shutdown=>break,
                next=server.accept()=>next.unwrap(),
            };
            let mut socket = tls.accept(socket).await.unwrap();
            let mut raw = Vec::new();
            while !raw.ends_with(b"\r\n\r\n") {
                raw.push(socket.read_u8().await.unwrap());
                assert!(raw.len() < 8192);
            }
            let req = String::from_utf8(raw).unwrap().to_lowercase();
            let path = req.split_whitespace().nth(1).unwrap();
            let body=match path{
                "/v1/design-service/design/42"=>json!({"modelId":"ABC","instances":[{"id":4,"profileId":87,"extention":{"modelInfo":{"compatibility":["P1S"]}}}]}).to_string().into_bytes(),
                "/v1/design-service/design/42/instances"=>json!({"hits":[{"id":4,"profileId":87}]}).to_string().into_bytes(),
                "/v1/iot-service/api/user/profile/87?model_id=abc"=>{
                    assert_eq!(downloads,0,"cached model should not request a second manifest");
                    assert!(req.contains("authorization: bearer fake-cloud-token"));
                    json!({"url":"https://makerworld.bblmw.com/fake.3mf","name":"Small%20Gear.3mf"}).to_string().into_bytes()
                }
                "/fake.3mf"=>{
                    assert!(!req.contains("authorization:"));
                    downloads+=1;
                    payload.clone()
                }
                _=>panic!("Unexpected local request {path}"),
            };
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            socket.write_all(&body).await.unwrap();
            socket.shutdown().await.unwrap();
        }
        downloads
    });
    let srv = Server::with_app(app).await;
    let base = srv.url("/api/v1/makerworld");
    result(
        srv.client
            .post(format!("{base}/resolve"))
            .json(&json!({"url":"https://notmakerworld.com/models/42"})),
        400,
    )
    .await;
    result(
        srv.client.get(format!(
            "{base}/thumbnail?url=https://invalid.example/p.png"
        )),
        400,
    )
    .await;
    let status = result(srv.client.get(format!("{base}/status")), 200).await;
    assert_eq!(status["can_download"], true);
    let resolved = result(
        srv.client
            .post(format!("{base}/resolve"))
            .json(&json!({"url":"makerworld.com/en/models/42-gear#profileId-87"})),
        200,
    )
    .await;
    assert_eq!(resolved["profile_id"], 87);
    assert_eq!(resolved["instances"][0]["compatibility"], json!(["P1S"]));
    let import = || {
        srv.client
            .post(format!("{base}/import"))
            .json(&json!({"model_id":42}))
    };
    let saved = result(import(), 200).await;
    assert_eq!(saved["was_existing"], false);
    assert_eq!(saved["filename"], "Small Gear.3mf");
    let duplicate = result(import(), 200).await;
    assert_eq!(duplicate["was_existing"], true);
    assert_eq!(duplicate["library_file_id"], saved["library_file_id"]);
    stop.send(()).unwrap();
    assert_eq!(
        tokio::time::timeout(std::time::Duration::from_secs(5), upstream)
            .await
            .unwrap()
            .unwrap(),
        1
    );
    let cached = result(
        srv.client
            .post(format!("{base}/import"))
            .json(&json!({"model_id":42,"profile_id":87})),
        200,
    )
    .await;
    assert_eq!(cached["library_file_id"], saved["library_file_id"]);
    let file_id = &saved["library_file_id"];
    let download = srv
        .client
        .get(url(&srv, &format!("files/{file_id}/download")))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(download, expected);
    let recent = result(srv.client.get(format!("{base}/recent-imports")), 200).await;
    assert_eq!(
        recent[0]["source_url"],
        "https://makerworld.com/models/42#profileId-87"
    );
    result(
        srv.client.delete(url(&srv, &format!("files/{file_id}"))),
        200,
    )
    .await;
    assert_eq!(
        result(srv.client.get(format!("{base}/recent-imports")), 200).await,
        json!([])
    );
}

#[cfg(unix)]
#[test]
fn external_link_scan_move_and_unlink() {
    // Exercise deployment-level external roots without mutating the process
    // environment shared with other tests.
    let Ok(parent) = std::env::var("LAYERCOVE_TEST_LIBRARY_ROOT") else {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .env("LAYERCOVE_TEST_LIBRARY_ROOT", dir.path())
            .env("LAYERCOVE_EXTERNAL_ROOTS", dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            std::fs::read(dir.path().join("mounted/retained.obj")).unwrap(),
            b"keep"
        );
        return;
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let s = &Server::start().await;
            let root = std::path::Path::new(&parent).join("mounted");
            std::fs::create_dir(&root).unwrap();
            let child = root.join("nested");
            std::fs::create_dir(&child).unwrap();
            std::fs::write(child.join("cube.stl"), b"cube").unwrap();
            std::fs::write(root.join(".hidden.obj"), b"hidden").unwrap();
            std::fs::write(root.join("retained.obj"), b"keep").unwrap();
            std::fs::write(s.app.data_dir.join("private.obj"), b"unrelated").unwrap();
            std::os::unix::fs::symlink(
                s.app.data_dir.join("private.obj"),
                root.join("outside.obj"),
            )
            .unwrap();
            let link = url(s, "folders/external");
            result(
                s.client
                    .post(&link)
                    .json(&json!({"name":"forbidden","external_path":s.app.data_dir})),
                400,
            )
            .await;
            let folder = result(
                s.client
                    .post(&link)
                    .json(&json!({"name":"Mount","external_path":root,"readonly":false})),
                200,
            )
            .await;
            let id = folder["id"].as_i64().unwrap();
            let scan = url(s, &format!("folders/{id}/scan"));
            assert_eq!(result(s.client.post(&scan), 200).await["added"], 2);
            assert_eq!(result(s.client.post(&scan), 200).await["added"], 0);
            let files = result(
                s.client
                    .get(url(s, &format!("files?folder_id={id}&recursive=true"))),
                200,
            )
            .await;
            assert_eq!(files.as_array().unwrap().len(), 2);
            assert_eq!(files[0]["filename"], "cube.stl");
            let row = s
                .app
                .db
                .get("library_files", files[0]["id"].as_i64().unwrap())
                .await
                .unwrap();
            let resolved = layercove_rs::library::snapshot(&s.app, &row).await.unwrap();
            let published = result(
                upload(
                    s,
                    &format!("files?folder_id={id}"),
                    "published.obj",
                    b"data".to_vec(),
                ),
                200,
            )
            .await;
            let response = s
                .client
                .get(url(s, &format!("files/{}/download", published["id"])))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
            assert_eq!(response.bytes().await.unwrap(), &b"data"[..]);
            let original = child.with_file_name("original");
            std::fs::rename(&child, &original).unwrap();
            std::fs::create_dir(&child).unwrap();
            std::fs::write(child.join("cube.stl"), b"replacement").unwrap();
            assert_eq!(std::fs::read(&resolved).unwrap(), b"cube");
            std::fs::rename(&child, child.with_file_name("replacement")).unwrap();
            std::fs::rename(&original, &child).unwrap();
            let uploaded = result(upload(s, "files", "retained.obj", b"new".to_vec()), 200).await;
            let collision = result(
                s.client
                    .post(url(s, "files/move"))
                    .json(&json!({"file_ids":[uploaded["id"]],"folder_id":id})),
                200,
            )
            .await;
            assert_eq!(collision["skipped_reasons"][0]["code"], "name_collision");
            assert_eq!(std::fs::read(root.join("retained.obj")).unwrap(), b"keep");
            let moved = result(
                s.client
                    .post(url(s, "files/move"))
                    .json(&json!({"file_ids":[files[0]["id"]],"folder_id":null})),
                200,
            )
            .await;
            assert_eq!(moved["moved"], 1);
            assert!(!child.join("cube.stl").exists());
            let reply = s
                .client
                .get(url(s, &format!("files/{}/download", files[0]["id"])))
                .send()
                .await
                .unwrap();
            assert_eq!(reply.bytes().await.unwrap(), &b"cube"[..]);
            result(s.client.delete(url(s, &format!("folders/{id}"))), 200).await;
            assert_eq!(std::fs::read(root.join("retained.obj")).unwrap(), b"keep");
            let readonly = result(
                s.client
                    .post(&link)
                    .json(&json!({"name":"Readonly","external_path":root})),
                200,
            )
            .await;
            result(
                upload(
                    s,
                    &format!("files?folder_id={}", readonly["id"]),
                    "write.obj",
                    b"blocked".to_vec(),
                ),
                403,
            )
            .await;
            assert!(!root.join("write.obj").exists());
            let parent = chain(s, 64).await;
            let deep = root.join("deep");
            std::fs::create_dir_all(deep.join("nested")).unwrap();
            let linked = result(
                s.client
                    .post(&link)
                    .json(&json!({"name":"deep","external_path":deep,"parent_id":parent})),
                200,
            )
            .await;
            result(
                s.client
                    .post(url(s, &format!("folders/{}/scan", linked["id"]))),
                400,
            )
            .await;
        });
}

#[tokio::test]
async fn unsliced_project_uses_preview_only_for_plate_membership() {
    let s = &Server::start().await;
    let project=zip(&[
        ("Metadata/plate_2.json",br#"{"bbox_objects":[{"name":"gear"}]}"#),
        ("Metadata/project_settings.config",br##"{"printer_settings_id":["A1"],"print_settings_id":"Draft","filament_type":["PLA","PETG"],"filament_colour":["#FFFF00","#00FF00"]}"##)
    ]);
    let file = result(upload(s, "files", "part.3mf", project.clone()), 200).await;
    let fid = file["id"].as_i64().unwrap();
    let preview=zip(&[("Metadata/slice_info.config",br#"<config><plate><metadata key="index" value="2"/><filament id="2" type="PETG" used_g="3.1"/></plate></config>"#)]);
    let fake = axum::Router::new().route(
        "/slice",
        axum::routing::post(move |mut form: axum::extract::Multipart| async move {
            let mut parts = std::collections::HashMap::new();
            while let Some(field) = form.next_field().await.unwrap() {
                let name = field.name().unwrap().to_owned();
                parts.insert(name, field.bytes().await.unwrap().to_vec());
            }
            if parts.get("requestId").map(Vec::as_slice)==Some(&b"malformed"[..]){
                return Ok(zip(&[("Metadata/slice_info.config",br#"<config><plate><metadata key="index" value="2"/><filament id="2" used_g="3.1"/></plate></invalid>"#)]));
            }
            if parts.get("plate").map(Vec::as_slice) == Some(&b"2"[..])
                && parts.get("requestId").map(Vec::as_slice) == Some(&b"preview-2"[..])
                && parts.get("exportType").map(Vec::as_slice) == Some(&b"3mf"[..])
                && parts.get("file") == Some(&project)
            {
                Ok(preview)
            } else {
                Err(axum::http::StatusCode::BAD_REQUEST)
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = socket.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(socket, fake).await.unwrap() });
    s.app
        .db
        .set_setting("preferred_slicer", "bambu_studio")
        .await
        .unwrap();
    s.app
        .db
        .set_setting("bambu_studio_api_url", &format!("http://{address}"))
        .await
        .unwrap();
    let plates = result(s.client.get(url(s, &format!("files/{fid}/plates"))), 200).await;
    assert_eq!(plates["embedded_printer"], "A1");
    assert_eq!(plates["embedded_process"], "Draft");
    assert_eq!(plates["plates"][0]["name"], "gear");
    let path = url(
        s,
        &format!("files/{fid}/filament-requirements?plate_id=2&request_id="),
    );
    let materials = result(s.client.get(format!("{path}preview-2")), 200).await;
    assert_eq!(materials["filaments"][0]["used_in_plate"], false);
    assert_eq!(materials["filaments"][1]["used_in_plate"], true);
    assert_eq!(materials["filaments"][1]["used_grams"], 0);
    let fallback = result(s.client.get(format!("{path}unavailable")), 200).await;
    assert_eq!(fallback["filaments"][0]["used_in_plate"], true);
    assert_eq!(fallback["filaments"][1]["used_in_plate"], true);
    assert_eq!(fallback["preview_status"], "unavailable");
    assert_eq!(materials["preview_status"], "verified");
    let malformed = result(s.client.get(format!("{path}malformed")), 200).await;
    assert_eq!(malformed["preview_status"], "unavailable");
    task.abort();
    let _ = task.await;
}

async fn chain(s: &Server, count: usize) -> i64 {
    let mut parent = None;
    for i in 0..count {
        let row = s
            .app
            .db
            .insert(
                "library_folders",
                json!({"name":format!("level{i}"),"parent_id":parent}),
            )
            .await
            .unwrap();
        parent = row["id"].as_i64();
    }
    parent.unwrap()
}

#[tokio::test]
async fn move_counts_subtree_height() {
    let s = &Server::start().await;
    let parent = chain(s, 64).await;
    let child = chain(s, 2).await;
    let root = s.app.db.get("library_folders", child).await.unwrap()["parent_id"]
        .as_i64()
        .unwrap();
    result(
        s.client
            .put(url(s, &format!("folders/{root}")))
            .json(&json!({"parent_id":parent})),
        400,
    )
    .await;
    assert!(s.app.db.get("library_folders", root).await.unwrap()["parent_id"].is_null());
}

#[tokio::test]
async fn zip_counts_wrapper_and_destination_before_creating_folders() {
    let s = &Server::start().await;
    let parent = chain(s, 64).await;
    let data = zip(&[("flat.obj", b"flat"), ("deep/test.obj", b"test")]);
    let path = format!("files/extract-zip?folder_id={parent}&create_folder_from_zip=true");
    result(upload(s, &path, "models.zip", data.clone()), 400).await;
    assert_eq!(s.app.db.list("library_folders").await.unwrap().len(), 64);
    let ok = result(
        upload(
            s,
            &format!("{path}&preserve_structure=false"),
            "models.zip",
            data,
        ),
        200,
    )
    .await;
    assert_eq!(ok["extracted"], 2);
}

#[tokio::test]
async fn bulk_archive_retains_unresolved_uploads_for_retry() {
    let s = &Server::start().await;
    let dir = s.app.data_dir.join("virtual_printer/uploads");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("blocked"), b"still here").unwrap();
    for file in ["blocked/test.3mf", "missing.3mf"] {
        s.app.db.insert("pending_uploads",json!({"filename":"test.3mf","file_size":10,"file_path":dir.join(file),"status":"pending"})).await.unwrap();
    }
    let report = result(
        s.client.post(s.url("/api/v1/pending-uploads/archive-all")),
        200,
    )
    .await;
    assert_eq!(report["failed"], 2);
    let retry = s
        .app
        .db
        .find("pending_uploads", json!({"status":"pending"}))
        .await
        .unwrap();
    assert_eq!(retry.len(), 1);
    assert_eq!(retry[0]["file_path"], json!(dir.join("blocked/test.3mf")));
}

#[tokio::test]
async fn selected_plate_owns_nozzle_groups() {
    let s = &Server::start().await;
    let data = zip(&[
        ("Metadata/project_settings.config",br#"{"physical_extruder_map":[1,0]}"#),
        ("Metadata/slice_info.config",br#"<config><plate><metadata key="index" value="1"/><filament id="1" group_id="0" used_g="1"/></plate><plate><metadata key="index" value="2"/><filament id="1" group_id="1" used_g="1"/></plate></config>"#)
    ]);
    let file = result(upload(s, "files", "part.3mf", data), 200).await;
    for (plate, nozzle) in [(1, 1), (2, 0)] {
        let path = format!(
            "files/{}/filament-requirements?plate_id={plate}",
            file["id"]
        );
        let materials = result(s.client.get(url(s, &path)), 200).await;
        assert_eq!(materials["filaments"][0]["nozzle_id"], nozzle);
    }
}
