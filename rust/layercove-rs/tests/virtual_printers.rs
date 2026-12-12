use layercove_rs::testing::Server;
use openssl::x509::X509;
use reqwest::RequestBuilder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

async fn request(req: RequestBuilder, expected: u16) -> Value {
    let resp = req.send().await.unwrap();
    let status = resp.status().as_u16();
    let body = resp.json::<Value>().await.unwrap();
    assert_eq!(status, expected, "{:?}", body.get("detail"));
    body
}

fn url(s: &Server) -> String {
    s.url("/api/v1/virtual-printers")
}

#[tokio::test]
async fn target_inheritance_and_no_secret_in_proxy_or_queue() {
    let s = Server::start().await;
    let target=s.app.db.insert("printers",json!({"name":"Fixture","provider":"bambu","model":"P1S","serial_number":"TEST123","access_code":s.app.encrypt("fixture1").unwrap()})).await.unwrap();
    let vp = request(
        s.client
            .post(url(&s))
            .json(&json!({"mode":"proxy","target_printer_id":target["id"]})),
        200,
    )
    .await;
    let vp_id = vp["id"].as_i64().unwrap();
    assert_eq!(vp["serial"], "TEST123");
    assert_eq!(vp["model"], "C12");
    assert!(vp.get("access_code").is_none());
    let endpoint = format!("{}/{vp_id}", url(&s));
    let changed = request(
        s.client.put(&endpoint).json(
            &json!({"mode":"queue","access_code":"override","enabled":true,"bind_ip":"127.0.0.1"}),
        ),
        200,
    )
    .await;
    assert_eq!(changed["serial"], "01P00A391800001");
    assert_eq!(changed["access_code_set"], true);
    assert!(changed.get("access_code").is_none());
    let row = s.app.db.get("virtual_printers", vp_id).await.unwrap();
    assert_eq!(
        s.app.decrypt(row["access_code"].as_str().unwrap()).unwrap(),
        "fixture1"
    );
}

#[tokio::test]
async fn settings_reader_can_inspect_but_cannot_change_listeners() {
    let s = Server::start().await;
    request(
        s.client.post(s.url("/api/v1/auth/setup")).json(
            &json!({"auth_enabled":true,"admin_username":"Owner","admin_password":"Demo-123a"}),
        ),
        200,
    )
    .await;
    let login = |user: &str| {
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":user,"password":"Demo-123a"}))
    };
    let admin = request(login("owner"), 200).await;
    let token = admin["access_token"].as_str().unwrap();
    let group = request(
        s.client
            .post(s.url("/api/v1/groups"))
            .bearer_auth(token)
            .json(&json!({"name":"VP reader","permissions":["settings:read"]})),
        201,
    )
    .await;
    request(
        s.client
            .post(s.url("/api/v1/users"))
            .bearer_auth(token)
            .json(&json!({"username":"Viewer","password":"Demo-123a","group_ids":[group["id"]]})),
        201,
    )
    .await;
    let viewer = request(login("viewer"), 200).await;
    let read = viewer["access_token"].as_str().unwrap();
    let vp = request(
        s.client
            .post(url(&s))
            .bearer_auth(token)
            .json(&json!({"name":"Fixture"})),
        200,
    )
    .await;
    let endpoint = format!("{}/{}", url(&s), vp["id"]);
    assert_eq!(
        request(s.client.get(&endpoint).bearer_auth(read), 200).await["name"],
        "Fixture"
    );
    request(
        s.client
            .put(&endpoint)
            .bearer_auth(read)
            .json(&json!({"name":"Changed"})),
        403,
    )
    .await;
    request(s.client.delete(&endpoint).bearer_auth(read), 403).await;
    request(
        s.client.post(url(&s)).bearer_auth(read).json(&json!({})),
        403,
    )
    .await;
    assert_eq!(
        request(s.client.get(&endpoint).bearer_auth(read), 200).await["name"],
        "Fixture"
    );
}

#[tokio::test]
async fn shared_config_aliases_redaction_and_validation() {
    let dir = tempfile::tempdir().unwrap();
    let database = format!("sqlite://{}", dir.path().join("shared.db").display());
    let open = async || {
        Server::with_app(
            layercove_rs::App::open(dir.path(), &database)
                .await
                .unwrap(),
        )
        .await
    };
    let s = open().await;
    let other = open().await;
    let create = |body: Value| s.client.post(url(&s)).json(&body);
    for input in [
        json!({"mode":"send"}),
        json!({"model":"X1C"}),
        json!({"access_code":"short"}),
        json!({"target_printer_id":154}),
        json!({"enabled":true,"bind_ip":"127.0.0.1"}),
        json!({"name":"vp\r\nUSN: bad"}),
        json!({"bind_ip":"0.0.0.0"}),
    ] {
        request(create(input), 400).await;
    }
    let body = json!({"name":"Studio","enabled":true,"access_code":"test1234","bind_ip":"127.0.0.1","mode":"print_queue","model":"C12","serial_suffix":"ignored","position":125,"gcode_injection":true});
    let handles = tokio::join!(
        create(body.clone()).send(),
        other.client.post(url(&other)).json(&body).send()
    );
    let mut codes = [
        handles.0.unwrap().status().as_u16(),
        handles.1.unwrap().status().as_u16(),
    ];
    codes.sort();
    assert_eq!(codes, [200, 400]);
    let list = request(other.client.get(url(&other)), 200).await;
    assert_eq!(list["models"]["C12"], "P1S");
    assert_eq!(list["printers"].as_array().unwrap().len(), 1);
    let vp = &list["printers"][0];
    assert_eq!(vp["serial"], "01P00A391800001");
    assert_eq!(vp["mode"], "queue");
    assert_eq!(vp["position"], 1);
    assert_eq!(vp["gcode_injection"], true);
    assert_eq!(vp["tailscale_disabled"], true);
    assert_eq!(vp["access_code_set"], true);
    assert!(vp.get("access_code").is_none());
    assert!(!list.to_string().contains("test1234"));
    let id = vp["id"].as_i64().unwrap();
    let row = s.app.db.get("virtual_printers", id).await.unwrap();
    let code = row["access_code"].as_str().unwrap();
    assert!(code.starts_with("fernet:"));
    assert_eq!(s.app.decrypt(code).unwrap(), "test1234");
    let endpoint = format!("{}/{id}", url(&s));
    let second = request(create(json!({"mode":"immediate"})), 200).await;
    assert_eq!(second["serial"], "00M00A391800002");
    assert_eq!(second["mode"], "archive");
    let diagnostic = request(s.client.get(format!("{endpoint}/diagnostic")), 200).await;
    assert_eq!(diagnostic["overall"], "problems");
    assert_eq!(diagnostic["checks"].as_array().unwrap().len(), 9);
    assert_eq!(diagnostic["checks"][1]["status"], "fail");
    let changed = request(
        s.client
            .put(&endpoint)
            .json(&json!({"access_code":"","tailscale_disabled":false})),
        200,
    )
    .await;
    assert_eq!(changed["enabled"], false);
    assert_eq!(changed["access_code_set"], false);
    assert_eq!(changed["tailscale_disabled"], false);
    request(s.client.put(&endpoint).json(&json!({"enabled":true})), 400).await;
    assert_eq!(request(other.client.get(endpoint), 200).await, changed);
}

#[tokio::test]
async fn deleting_printer_discards_only_its_pending_files() {
    let s = Server::start().await;
    let vp = request(s.client.post(url(&s)).json(&json!({})), 200).await;
    let id = vp["id"].as_i64().unwrap();
    let mut rows = Vec::new();
    for (folder, status, absolute) in [
        (id, "pending", true),
        (id, "pending", false),
        (id * 10, "pending", false),
        (id, "archived", true),
    ] {
        let path = format!("virtual_printer/uploads/{folder}/file-{}.3mf", rows.len());
        let file = s.app.data_dir.join(&path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"test").unwrap();
        let db_path = if absolute {
            file.to_str().unwrap().to_owned()
        } else {
            path
        };
        let row = s
            .app
            .db
            .insert(
                "pending_uploads",
                json!({"filename":"test.3mf","file_path":db_path,"file_size":4,"status":status}),
            )
            .await
            .unwrap();
        rows.push((row["id"].as_i64().unwrap(), file));
    }
    let endpoint = format!("{}/{id}", url(&s));
    assert_eq!(request(s.client.delete(&endpoint), 200).await["id"], id);
    request(s.client.get(&endpoint), 404).await;
    for ((id, file), status) in rows
        .iter()
        .zip(["discarded", "discarded", "pending", "archived"])
    {
        assert_eq!(
            s.app.db.get("pending_uploads", *id).await.unwrap()["status"],
            status
        );
        assert_eq!(file.exists(), status == "pending");
    }
}

#[tokio::test]
async fn public_ca_is_shared_across_http_replicas() {
    let s = Server::start().await;
    let other = Server::with_app(s.app.clone()).await;
    let ca = |s: &Server| s.client.get(format!("{}/ca-certificate", url(s)));
    let (a, b) = tokio::join!(request(ca(&s), 200), request(ca(&other), 200));
    assert_eq!(a, b);
    assert!(!a.to_string().contains("PRIVATE KEY"));
    let cert = X509::from_pem(a["pem"].as_str().unwrap().as_bytes()).unwrap();
    assert!(cert.verify(&cert.public_key().unwrap()).unwrap());
    assert_eq!(
        hex::encode_upper(Sha256::digest(cert.to_der().unwrap())),
        a["fingerprint_sha256"].as_str().unwrap().replace(':', "")
    );
    chrono::DateTime::parse_from_rfc3339(a["not_valid_after"].as_str().unwrap()).unwrap();
}

#[tokio::test]
async fn anonymous_requests_cannot_read_or_edit_enabled_settings() {
    let s = Server::start().await;
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    request(s.client.get(format!("{}/ca-certificate", url(&s))), 401).await;
    request(s.client.get(url(&s)), 401).await;
    request(s.client.post(url(&s)).json(&json!({})), 401).await;
    assert!(s.app.db.list("virtual_printers").await.unwrap().is_empty());
}
