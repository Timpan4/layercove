//! Test the deployed binary's startup, real listener, SPA fallback, and drain.
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    time::timeout,
};

#[tokio::test]
async fn kiosk_install_provisions_one_scoped_key_and_requires_explicit_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let bootstrap = async |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_layercove-rs"))
            .current_dir(dir.path())
            .kill_on_drop(true)
            .env_clear()
            .env("DATA_DIR", dir.path())
            .env("LAYERCOVE_ROLE", "migrate")
            .arg("kiosk-bootstrap")
            .args(args)
            .output()
            .await
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(!String::from_utf8_lossy(&output.stderr).contains("bb_"));
        if !output.status.success() {
            assert!(stdout.is_empty());
            return None;
        }
        assert!(stdout.starts_with("bb_") && stdout.split_whitespace().count() == 1);
        Some(stdout.trim().to_owned())
    };
    let raw = bootstrap(&[]).await.unwrap();
    assert!(bootstrap(&[]).await.is_none());
    assert!(bootstrap(&["--unknown"]).await.is_none());
    let app = layercove_rs::App::open(
        dir.path(),
        &format!("sqlite://{}/layercove.db", dir.path().display()),
    )
    .await
    .unwrap();
    let server = layercove_rs::testing::Server::with_app(app).await;
    let status: Value = server
        .client
        .get(server.url("/api/v1/auth/status"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["requires_setup"], false);
    server
        .app
        .db
        .set_setting("auth_enabled", "true")
        .await
        .unwrap();
    let use_key = async |key: &str| {
        server
            .client
            .get(server.url("/api/v1/printers"))
            .header("x-api-key", key)
            .send()
            .await
            .unwrap()
            .status()
    };
    assert_eq!(use_key(&raw).await, 200);
    let me = server
        .client
        .get(server.url("/api/v1/auth/me"))
        .bearer_auth(&raw)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(me["is_kiosk"], true);
    assert_eq!(me["is_admin"], false);
    assert!(
        !me["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == "users:update")
    );
    server
        .app
        .db
        .insert(
            "spoolbuddy_devices",
            json!({
                "device_id":"test-station","hostname":"desk","ip_address":"192.168.3.22"
            }),
        )
        .await
        .unwrap();
    let kid = server.app.db.list("api_keys").await.unwrap()[0]["id"].to_string();
    let bind = async |device: &str| {
        let response = Command::new(env!("CARGO_BIN_EXE_layercove-rs"))
            .current_dir(dir.path())
            .kill_on_drop(true)
            .env_clear()
            .env("DATA_DIR", dir.path())
            .args(["kiosk-bind", "--device-id", device, "--key-id", &kid])
            .output()
            .await
            .unwrap();
        assert!(response.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&response.stderr).contains("bb_"));
        response.status.success()
    };
    let heartbeat = async |key: &str| {
        server
            .client
            .post(server.url("/api/v1/spoolbuddy/devices/test-station/heartbeat"))
            .header("x-api-key", key)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status()
    };
    assert!(!bind("missing-station").await);
    assert!(bind("test-station").await);
    assert_eq!(heartbeat(&raw).await, 200);
    let rotated = bootstrap(&["--force"]).await.unwrap();
    assert_eq!(heartbeat(&rotated).await, 200);
    assert_eq!(use_key(&raw).await, 401);
    assert_eq!(use_key(&rotated).await, 200);
    let keys = server.app.db.list("api_keys").await.unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0]["name"], "spoolbuddy-kiosk");
    for (field, value) in keys[0].as_object().unwrap() {
        if field.starts_with("can_") {
            assert_eq!(
                value,
                matches!(field.as_str(), "can_read_status" | "can_manage_inventory"),
                "{field}"
            );
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn binary_serves_deep_links_api_and_viewer_then_drains() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("static");
    let viewer = dir.path().join("gcode_viewer");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::create_dir_all(&viewer).unwrap();
    std::fs::write(assets.join("index.html"), "Svelte entry point").unwrap();
    std::fs::write(viewer.join("index.html"), "Standalone viewer").unwrap();
    let (child, base) = start(dir.path(), &assets, false).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for (path, expected) in [
        ("/", "Svelte entry point"),
        ("/projects/42", "Svelte entry point"),
        ("/gcode-viewer", "Svelte entry point"),
        ("/gcode-viewer/", "Standalone viewer"),
    ] {
        let res = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(res.status(), 200);
        assert!(
            res.headers()["cache-control"]
                .to_str()
                .unwrap()
                .contains("no-cache")
        );
        assert_eq!(res.text().await.unwrap(), expected);
    }
    let get = |path: &str| client.get(format!("{base}{path}")).send();
    for path in ["/ready", "/health"] {
        assert_eq!(get(path).await.unwrap().status(), 200);
    }
    for path in ["/api/v1/not-here", "/assets/missing.js", "/api/something"] {
        assert_eq!(get(path).await.unwrap().status(), 404);
    }
    let status = get("/api/v1/auth/status")
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(status, json!({"auth_enabled":false,"requires_setup":true}));
    let doc = get("/openapi.json")
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert!(doc["paths"]["/api/v1/auth/status"]["get"].is_object());
    stop(child).await;
}

// Headers and a small file body leave in separate writes. Unless the socket
// disables Nagle's algorithm, the body waits for the client's delayed ACK
// (about 40 ms) on every reused connection.
#[cfg(unix)]
#[tokio::test]
async fn small_static_files_do_not_wait_for_a_delayed_ack() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "x".repeat(2000)).unwrap();
    let (child, base) = start(dir.path(), dir.path(), false).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut times = Vec::new();
    for _ in 0..21 {
        let begin = std::time::Instant::now();
        let res = client.get(&base).send().await.unwrap();
        assert_eq!(res.bytes().await.unwrap().len(), 2000);
        times.push(begin.elapsed());
    }
    times.sort();
    // The median ignores scheduling hiccups on a loaded machine.
    assert!(times[10] < Duration::from_millis(25), "{times:?}");
    stop(child).await;
}

#[cfg(unix)]
#[tokio::test]
async fn configured_https_origin_can_sign_in_behind_a_tls_terminator() {
    let dir = tempfile::tempdir().unwrap();
    let (child, base) = start(dir.path(), dir.path(), false).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let post = |path: &str, host: &str, origin: &str| {
        client
            .post(format!("{base}/api/v1/auth/{path}"))
            .header("host", host)
            .header("origin", origin)
            .header("x-forwarded-proto", "https")
    };
    let host = "printers.example.test";
    let origin = "https://printers.example.test";
    let setup = post("setup", host, origin)
        .json(&json!({"auth_enabled":true,"admin_username":"owner","admin_password":"Demo-123a"}))
        .send()
        .await
        .unwrap();
    assert_eq!(setup.status(), 200);
    let login = |h: &str, o: &str| {
        post("login", h, o).json(&json!({"username":"owner","password":"Demo-123a"}))
    };
    let response = login(host, origin).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let assert_secure_session = |response: &reqwest::Response| {
        assert!(
            response
                .headers()
                .get_all("set-cookie")
                .iter()
                .any(|header| {
                    let cookie = header.to_str().unwrap();
                    cookie.starts_with("layercove_session=") && cookie.contains("; Secure")
                })
        );
    };
    assert_secure_session(&response);
    for (h, o) in [
        (host, "https://other.example.test"),
        (host, "http://printers.example.test"),
        (host, "https://printers.example.test:8443"),
        ("localhost", origin),
        ("localhost", "https://localhost"),
    ] {
        assert_eq!(login(h, o).send().await.unwrap().status(), 403, "{h} {o}");
    }
    assert_eq!(
        login(host, origin)
            .header("sec-fetch-site", "cross-site")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );

    // Login via an authenticator must preserve the same cookie attributes
    // when the public URL comes from the deployment instead of settings.
    let signed_in: Value = response.json().await.unwrap();
    let bearer = signed_in["access_token"].as_str().unwrap();
    let enrollment: Value = post("2fa/totp/setup", host, origin)
        .bearer_auth(bearer)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let authenticator = totp_rs::Builder::new()
        .with_secret(
            totp_rs::Secret::try_from_base32(enrollment["secret"].as_str().unwrap()).unwrap(),
        )
        .build()
        .unwrap();
    post("2fa/totp/enable", host, origin)
        .bearer_auth(bearer)
        .json(&json!({"code":authenticator.generate_current().to_string()}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let challenge = login(host, origin).send().await.unwrap();
    let cookie = challenge.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let challenge: Value = challenge.json().await.unwrap();
    let verified = post("2fa/verify", host, origin)
        .header("cookie", cookie)
        .json(&json!({"pre_auth_token":challenge["pre_auth_token"],"method":"totp","code":authenticator.generate_current().to_string()}))
        .send().await.unwrap();
    assert_eq!(verified.status(), 200);
    assert_secure_session(&verified);
    stop(child).await;
}

#[cfg(unix)]
struct Running {
    child: tokio::process::Child,
    output: tokio::task::JoinHandle<std::io::Result<()>>,
}

#[cfg(unix)]
async fn start(
    root: &std::path::Path,
    assets: &std::path::Path,
    shared: bool,
) -> (Running, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_layercove-rs"))
        .kill_on_drop(true)
        .current_dir(root)
        .env_remove("DATABASE_URL")
        .env_remove("JWT_SECRET_KEY")
        .env_remove("LAYERCOVE_SECRET_ENCRYPTION_KEY")
        .env_remove("MFA_ENCRYPTION_KEY")
        .env_remove("TRUSTED_PROXY_IPS")
        .env("APP_URL", "https://printers.example.test/")
        .env("PORT", "0")
        .env("HOST", "127.0.0.1")
        .env("NO_COLOR", "1")
        .env("RUST_LOG", "info")
        .env("DATA_DIR", root.join("volume"))
        .env("LAYERCOVE_ROLE", if shared { "web" } else { "all" })
        .env("STATIC_DIR", assets)
        .env("LAYERCOVE_SHARE_ASSETS", if shared { "1" } else { "0" })
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let base = timeout(Duration::from_secs(30), async {
        while let Some(line) = lines.next_line().await.unwrap() {
            if let Some((_, address)) = line.split_once("address=") {
                let address = address.split_whitespace().next().unwrap();
                return format!("http://{address}");
            }
        }
        panic!("no startup report")
    })
    .await
    .unwrap();

    let output = tokio::spawn(async move {
        while let Some(line) = lines.next_line().await? {
            eprintln!("{line}");
        }
        Ok(())
    });
    (Running { child, output }, base)
}

#[cfg(unix)]
async fn stop(process: Running) {
    let Running { mut child, output } = process;
    assert!(
        Command::new("kill")
            .args(["-TERM", &child.id().unwrap().to_string()])
            .status()
            .await
            .unwrap()
            .success()
    );
    assert!(
        timeout(Duration::from_secs(30), child.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    timeout(Duration::from_secs(5), output)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn rolling_releases_can_serve_either_versions_lazy_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let build = |name: &str, hash: &str| {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.join("assets")).unwrap();
        std::fs::write(path.join("index.html"), name).unwrap();
        std::fs::write(path.join(format!("assets/Queue-{hash}.js")), name).unwrap();
        std::fs::write(path.join("assets/README.txt"), name).unwrap();
        path
    };
    let old = build("earlier", "aa_A0-99");
    let new = build("later", "bb_B1-99");
    let (a, first) = start(dir.path(), &old, true).await;
    let (b, second) = start(dir.path(), &new, true).await;
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let fetch = async |url: &str, path: &str| {
        let response = http.get(format!("{url}{path}")).send().await.unwrap();
        assert_eq!(response.status(), 200, "{path}");
        response.text().await.unwrap()
    };
    assert_eq!(fetch(&first, "/").await, "earlier");
    assert_eq!(fetch(&second, "/").await, "later");
    assert_eq!(fetch(&first, "/assets/Queue-bb_B1-99.js").await, "later");
    assert_eq!(fetch(&second, "/assets/README.txt").await, "later");
    stop(a).await;
    assert_eq!(fetch(&second, "/assets/Queue-aa_A0-99.js").await, "earlier");
    let missing = http
        .get(format!("{second}/assets/Queue-missing1.js"))
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 404);
    stop(b).await;
}

// Written against these failures: a client that did not ask gets gzip, a body
// does not survive the round trip, a cache serves gzip to the wrong client,
// images and small replies waste CPU, and a byte range loses its meaning.
#[cfg(unix)]
#[tokio::test]
async fn text_is_compressed_only_for_clients_that_accept_it() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("static");
    std::fs::create_dir_all(assets.join("assets")).unwrap();
    let script = "export const answer = 42;\n".repeat(4000);
    std::fs::write(assets.join("index.html"), "small").unwrap();
    std::fs::write(assets.join("assets/app.js"), &script).unwrap();
    std::fs::write(assets.join("assets/photo.png"), vec![0; 50_000]).unwrap();
    let (child, base) = start(dir.path(), &assets, false).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let get = async |path: &str, headers: &[(&str, &str)]| {
        let mut request = client.get(format!("{base}{path}"));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.send().await.unwrap();
        let headers = response.headers().clone();
        (headers, response.bytes().await.unwrap())
    };
    let gzip = ("accept-encoding", "gzip, br");
    for path in ["/assets/app.js", "/openapi.json"] {
        let (headers, plain) = get(path, &[]).await;
        assert!(!headers.contains_key("content-encoding"), "{path}");
        let (headers, packed) = get(path, &[gzip]).await;
        assert_eq!(headers["content-encoding"], "gzip", "{path}");
        assert!(
            headers["vary"]
                .to_str()
                .unwrap()
                .to_lowercase()
                .contains("accept-encoding"),
            "{path}"
        );
        assert!(packed.len() * 4 < plain.len(), "{path} {}", packed.len());
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&packed[..]), &mut body)
            .unwrap();
        assert_eq!(body, plain, "{path}");
    }
    for path in ["/", "/assets/photo.png", "/api/v1/auth/status"] {
        let (headers, _) = get(path, &[gzip]).await;
        assert!(!headers.contains_key("content-encoding"), "{path}");
    }
    let (headers, part) = get("/assets/app.js", &[gzip, ("range", "bytes=0-9")]).await;
    assert!(!headers.contains_key("content-encoding"));
    assert_eq!(part, script.as_bytes()[..10]);
    stop(child).await;
}
