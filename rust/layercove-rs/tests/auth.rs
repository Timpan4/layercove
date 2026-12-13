use layercove_rs::testing::Server;
use reqwest::{RequestBuilder, StatusCode};
use serde_json::{Value, json};

async fn send(request: RequestBuilder, expected: u16) -> Value {
    let resp = request.send().await.unwrap();
    let status = resp.status();
    if status == StatusCode::NO_CONTENT {
        assert_eq!(expected, 204);
        return Value::Null;
    }
    let body = resp.json::<Value>().await.unwrap();
    assert_eq!(status.as_u16(), expected, "{:?}", body.get("detail"));
    body
}

async fn setup(s: &Server) -> String {
    let result = send(
        s.client.post(s.url("/api/v1/auth/setup")).json(
            &json!({"auth_enabled":true,"admin_username":"Owner","admin_password":"Demo-123a"}),
        ),
        200,
    )
    .await;
    assert_eq!(result, json!({"auth_enabled":true,"admin_created":true}));
    let login = send(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"owner","password":"Demo-123a"})),
        200,
    )
    .await;
    assert_eq!(login["user"]["is_admin"], true);
    assert_eq!(login["user"]["groups"][0]["name"], "Administrators");
    assert!(login["user"].get("password_hash").is_none());
    login["access_token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn startup_setup_and_shared_revocation() {
    let a = Server::start().await;
    let b = Server::with_app(a.app.clone()).await;
    assert_eq!(
        send(a.client.get(a.url("/api/v1/auth/status")), 200).await,
        json!({"auth_enabled":false,"requires_setup":true})
    );
    assert_eq!(
        send(a.client.get(a.url("/api/v1/groups")), 200)
            .await
            .as_array()
            .unwrap()
            .len(),
        3
    );
    send(
        a.client
            .post(a.url("/api/v1/auth/setup"))
            .json(&json!({"auth_enabled":true,"admin_username":"owner","admin_password":"weak"})),
        400,
    )
    .await;
    a.app
        .db
        .set_setting("session_max_hours", "1")
        .await
        .unwrap();
    let token = setup(&a).await;
    send(
        b.client
            .post(b.url("/api/v1/auth/setup"))
            .json(&json!({"auth_enabled":false})),
        403,
    )
    .await;
    send(b.client.get(b.url("/api/v1/users")), 401).await;
    let me = send(
        b.client.get(b.url("/api/v1/auth/me")).bearer_auth(&token),
        200,
    )
    .await;
    assert_eq!(me["username"], "Owner");
    let ws = send(
        a.client
            .post(a.url("/api/v1/auth/ws-token"))
            .bearer_auth(&token),
        200,
    )
    .await;
    // Even the default one-hour WS lifetime must not extend past login expiry.
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let claims: Value = serde_json::from_slice(
        &URL_SAFE_NO_PAD
            .decode(token.split('.').nth(1).unwrap())
            .unwrap(),
    )
    .unwrap();
    let expires = chrono::DateTime::from_timestamp(claims["exp"].as_i64().unwrap(), 0).unwrap();
    let stored = a
        .app
        .db
        .one("auth_ephemeral_tokens", json!({"token":ws["token"]}))
        .await
        .unwrap()
        .unwrap();
    let deadline =
        chrono::DateTime::parse_from_rfc3339(stored["expires_at"].as_str().unwrap()).unwrap();
    assert!(deadline <= expires);
    let uri = format!("/api/v1/ws?token={}", ws["token"].as_str().unwrap())
        .parse()
        .unwrap();
    let connect = async || {
        layercove_rs::auth::authenticate(
            &a.app,
            &Default::default(),
            &uri,
            &axum::http::Method::GET,
        )
        .await
    };
    assert!(connect().await.is_ok());
    let media = send(
        a.client
            .post(a.url("/api/v1/auth/media-token"))
            .bearer_auth(&token),
        200,
    )
    .await;
    send(
        b.client
            .get(b.url("/api/v1/auth/me"))
            .bearer_auth(media["token"].as_str().unwrap()),
        401,
    )
    .await;
    send(
        b.client
            .post(b.url("/api/v1/auth/logout"))
            .bearer_auth(&token),
        200,
    )
    .await;
    assert!(connect().await.is_err());
    send(
        a.client.get(a.url("/api/v1/auth/me")).bearer_auth(token),
        401,
    )
    .await;
}

#[tokio::test]
async fn cookies_require_csrf_and_legacy_passwords_work() {
    let s = Server::start().await;
    setup(&s).await;
    // Independent Python hashlib.pbkdf2_hmac fixture in Passlib format.
    s.app.db.update_where("users",json!({"username":"Owner"}),json!({"password_hash":"$pbkdf2-sha256$29000$AAECAwQFBgcICQoLDA0ODw$nnKbJOu32P7HYhb6/Oki6TNB8bELDENM1v6sPDrIGu8"})).await.unwrap();
    let res = s
        .client
        .post(s.url("/api/v1/auth/login"))
        .json(&json!({"username":"Owner","password":"Demo-123a"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let cookies: Vec<_> = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|h| h.to_str().unwrap())
        .collect();
    assert!(
        cookies
            .iter()
            .any(|c| c.starts_with("layercove_session=") && c.contains("HttpOnly"))
    );
    let cookie = cookies
        .iter()
        .map(|v| v.split(';').next().unwrap())
        .collect::<Vec<_>>()
        .join("; ");
    let csrf = cookies
        .iter()
        .find_map(|v| v.strip_prefix("XSRF-TOKEN="))
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    send(
        s.client
            .get(s.url("/api/v1/auth/me"))
            .header("cookie", &cookie),
        200,
    )
    .await;
    let disable = || {
        s.client
            .post(s.url("/api/v1/auth/disable"))
            .header("cookie", &cookie)
    };
    send(disable(), 403).await;
    send(disable().header("origin", "https://other.invalid"), 403).await;
    send(disable().header("x-xsrf-token", csrf), 200).await;
    let state = send(
        s.client
            .post(s.url("/api/v1/auth/setup"))
            .json(&json!({"auth_enabled":true})),
        200,
    )
    .await;
    assert_eq!(state["admin_created"], false);
}

#[tokio::test]
async fn changing_membership_takes_effect_without_new_login() {
    let s = Server::start().await;
    let token = setup(&s).await;
    let groups = s.url("/api/v1/groups");
    let create = |body: Value| s.client.post(&groups).bearer_auth(&token).json(&body);
    send(
        create(json!({"name":"Invalid","permissions":["invalid:permission"]})),
        400,
    )
    .await;
    let role=send(create(json!({"name":"Delegated","permissions":["users:create","users:read","users:update","groups:read","groups:update"]})),201).await;
    let gid = role["id"].as_i64().unwrap();
    let user = send(
        s.client
            .post(s.url("/api/v1/users"))
            .bearer_auth(&token)
            .json(&json!({"username":"Demo","password":"Demo-123a","group_ids":[gid]})),
        201,
    )
    .await;
    let uid = user["id"].as_i64().unwrap();
    let login = send(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"demo","password":"Demo-123a"})),
        200,
    )
    .await;
    let limited = login["access_token"].as_str().unwrap();
    s.app
        .db
        .set_setting("ldap_default_group", "Administrators")
        .await
        .unwrap();
    send(
        s.client
            .post(s.url("/api/v1/auth/ldap/provision"))
            .bearer_auth(limited)
            .json(&json!({"username":"fixture"})),
        403,
    )
    .await;
    send(
        s.client.get(s.url("/api/v1/users")).bearer_auth(limited),
        200,
    )
    .await;
    send(
        s.client
            .patch(s.url(&format!("/api/v1/users/{uid}")))
            .bearer_auth(limited)
            .json(&json!({"role":"admin"})),
        403,
    )
    .await;
    send(
        s.client
            .patch(format!("{groups}/{gid}"))
            .bearer_auth(limited)
            .json(&json!({"permissions":["settings:update"]})),
        403,
    )
    .await;
    send(
        s.client
            .delete(s.url(&format!("/api/v1/groups/{gid}/users/{uid}")))
            .bearer_auth(&token),
        204,
    )
    .await;
    send(
        s.client.get(s.url("/api/v1/users")).bearer_auth(limited),
        403,
    )
    .await;
    send(
        s.client
            .delete(s.url(&format!("/api/v1/users/{uid}")))
            .bearer_auth(&token),
        204,
    )
    .await;
    send(
        s.client.get(s.url("/api/v1/auth/me")).bearer_auth(limited),
        401,
    )
    .await;
}

#[tokio::test]
async fn scoped_api_keys_are_one_time_only_and_revocable() {
    let s = Server::start().await;
    let admin = setup(&s).await;
    let url = s.url("/api/v1/api-keys");
    let key = send(
        s.client
            .post(&url)
            .bearer_auth(&admin)
            .json(&json!({"name":"Kiosk","printer_ids":[1],"can_read_status":false,"user_id":999})),
        200,
    )
    .await;
    let raw = key["key"].as_str().unwrap();
    assert!(raw.starts_with("bb_"));
    assert_ne!(key["user_id"], 999);
    let response = s
        .client
        .get(s.url("/api/v1/auth/me"))
        .header("host", "not-configured.invalid")
        .header("x-api-key", raw)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    assert!(
        s.app
            .db
            .get("api_keys", key["id"].as_i64().unwrap())
            .await
            .unwrap()["last_used"]
            .is_null(),
        "a rejected host must not record a credential use"
    );
    let list = send(s.client.get(&url).bearer_auth(&admin), 200).await;
    assert_eq!(list[0]["name"], "Kiosk");
    assert!(list[0].get("key_hash").is_none() && list[0].get("key").is_none());
    let me = send(
        s.client
            .get(s.url("/api/v1/auth/me"))
            .header("x-api-key", raw),
        200,
    )
    .await;
    assert_eq!(me["id"], 0);
    assert_eq!(me["is_kiosk"], false);
    assert_eq!(me["is_admin"], false);
    assert!(
        !me["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == "users:update")
    );
    send(s.client.get(&url).bearer_auth(raw), 403).await;
    send(
        s.client
            .post(s.url("/api/v1/auth/ws-token"))
            .header("x-api-key", raw),
        403,
    )
    .await;
    send(
        s.client
            .patch(format!("{url}/{}", key["id"]))
            .bearer_auth(&admin)
            .json(&json!({"can_read_status":true})),
        200,
    )
    .await;
    let ws = send(
        s.client
            .post(s.url("/api/v1/auth/ws-token"))
            .bearer_auth(raw),
        200,
    )
    .await;
    assert!(ws["token"].is_string());
    send(
        s.client.get(s.url("/api/v1/auth/tokens")).bearer_auth(raw),
        403,
    )
    .await;
    send(
        s.client
            .delete(format!("{url}/{}", key["id"]))
            .bearer_auth(&admin),
        200,
    )
    .await;
    send(s.client.get(s.url("/api/v1/auth/me")).bearer_auth(raw), 401).await;
}

#[tokio::test]
async fn password_rotation_and_challenges_never_return_a_full_session() {
    let s = Server::start().await;
    let token = setup(&s).await;
    send(
        s.client
            .post(s.url("/api/v1/users/me/change-password"))
            .bearer_auth(&token)
            .json(&json!({"current_password":"Demo-123a","new_password":"Rotated-321"})),
        200,
    )
    .await;
    send(
        s.client.get(s.url("/api/v1/auth/me")).bearer_auth(token),
        401,
    )
    .await;
    let owner = s
        .app
        .db
        .one("users", json!({"username":"Owner"}))
        .await
        .unwrap()
        .unwrap();
    s.app
        .db
        .update(
            "users",
            owner["id"].as_i64().unwrap(),
            json!({"email":"owner@example.invalid"}),
        )
        .await
        .unwrap();
    s.app
        .db
        .set_setting(&format!("user_{}_email_2fa_enabled", owner["id"]), "true")
        .await
        .unwrap();
    let res = s
        .client
        .post(s.url("/api/v1/auth/login"))
        .json(&json!({"username":"owner","password":"Rotated-321"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let cookie = res.headers().get("set-cookie").unwrap().to_str().unwrap();
    assert!(cookie.starts_with("2fa_challenge=") && cookie.contains("HttpOnly"));
    let body = res.json::<Value>().await.unwrap();
    assert_eq!(body["requires_2fa"], true);
    assert!(body["access_token"].is_null());
    assert_eq!(body["two_fa_methods"], json!(["email"]));
    send(
        s.client
            .get(s.url("/api/v1/auth/me"))
            .bearer_auth(body["pre_auth_token"].as_str().unwrap()),
        401,
    )
    .await;
}

#[tokio::test]
async fn password_reset_delivered_to_loopback_is_single_use() {
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };
    let s = Server::start().await;
    let replica = Server::with_app(s.app.clone()).await;
    let admin = setup(&s).await;
    let owner = s
        .app
        .db
        .one("users", json!({"username":"Owner"}))
        .await
        .unwrap()
        .unwrap();
    s.app
        .db
        .update(
            "users",
            owner["id"].as_i64().unwrap(),
            json!({"email":"admin@example.invalid"}),
        )
        .await
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let smtp = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let (reader, mut writer) = socket.into_split();
        let mut lines = BufReader::new(reader).lines();
        writer.write_all(b"220 loopback ESMTP\r\n").await.unwrap();
        let mut data = false;
        let mut message = String::new();
        while let Some(line) = lines.next_line().await.unwrap() {
            let status = if data {
                if line != "." {
                    message.push_str(&line);
                    message.push('\n');
                    continue;
                }
                data = false;
                "250 Accepted\r\n"
            } else if line == "DATA" {
                data = true;
                "354 Send message\r\n"
            } else if line == "QUIT" {
                "221 Goodbye\r\n"
            } else {
                "250 OK\r\n"
            };
            writer.write_all(status.as_bytes()).await.unwrap();
            if line == "QUIT" {
                break;
            }
        }
        message
    });
    let config = json!({"smtp_host":"127.0.0.1","smtp_port":port,"smtp_from_email":"reset@example.invalid","smtp_auth_enabled":false,"smtp_security":"none"});
    send(
        s.client
            .post(s.url("/api/v1/auth/smtp"))
            .bearer_auth(&admin)
            .json(&config),
        200,
    )
    .await;
    send(
        s.client
            .post(s.url("/api/v1/auth/advanced-auth/enable"))
            .bearer_auth(&admin),
        200,
    )
    .await;
    let forgot = |email: &str| {
        s.client
            .post(s.url("/api/v1/auth/forgot-password"))
            .json(&json!({"email":email}))
    };
    let unknown = send(forgot("not-registered@example.invalid"), 200).await;
    assert_eq!(send(forgot("ADMIN@example.invalid"), 200).await, unknown);
    let message = tokio::time::timeout(std::time::Duration::from_secs(10), smtp)
        .await
        .unwrap()
        .unwrap();
    let mail = message.replace("=\n", "").replace("=3D", "=");
    let reset = mail
        .split("#reset_token=")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    let confirm = |server: &Server| {
        server
            .client
            .post(server.url("/api/v1/auth/forgot-password/confirm"))
            .json(&json!({"token":reset,"new_password":"Changed!42"}))
    };
    let (a, b) = tokio::join!(confirm(&s).send(), confirm(&replica).send());
    let mut codes = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 400]);
    send(
        s.client.get(s.url("/api/v1/auth/me")).bearer_auth(admin),
        401,
    )
    .await;
    send(
        replica
            .client
            .post(replica.url("/api/v1/auth/login"))
            .json(&json!({"username":"Admin@example.invalid","password":"Changed!42"})),
        200,
    )
    .await;
}

#[tokio::test]
async fn scoped_download_and_camera_credentials() {
    use layercove_rs::auth;
    let s = Server::start().await;
    let user = setup(&s).await;
    let token = auth::slicer_download_token(&s.app, "library", 42)
        .await
        .unwrap();
    assert!(
        auth::consume_slicer_download(&s.app, "library", 43, &token)
            .await
            .is_err()
    );
    auth::consume_slicer_download(&s.app, "library", 42, &token)
        .await
        .unwrap();
    assert!(
        auth::consume_slicer_download(&s.app, "library", 42, &token)
            .await
            .is_err()
    );
    let url = s.url("/api/v1/auth/tokens");
    let issued = send(
        s.client
            .post(&url)
            .bearer_auth(&user)
            .json(&json!({"name":"Kitchen","expires_in_days":30})),
        201,
    )
    .await;
    let secret = issued["token"].as_str().unwrap();
    assert!(secret.starts_with("bblt_"));
    let list = send(s.client.get(&url).bearer_auth(&user), 200).await;
    assert_eq!(list[0]["name"], "Kitchen");
    assert!(list[0]["token"].is_null() && list[0].get("secret_hash").is_none());
    let check = async |path: &str| {
        let uri = format!("/api/v1/{path}?token={secret}").parse().unwrap();
        auth::authenticate(&s.app, &Default::default(), &uri, &axum::http::Method::GET).await
    };
    assert!(
        check("printers/1/camera/snapshot")
            .await
            .unwrap()
            .has("camera:view")
    );
    assert!(
        check("printers/1/camera/plate-detection/references/1/thumbnail")
            .await
            .is_err()
    );
    assert!(check("auth/me").await.is_err());
    send(
        s.client
            .delete(format!("{url}/{}", issued["id"]))
            .bearer_auth(&user),
        204,
    )
    .await;
    assert!(check("printers/1/camera/snapshot").await.is_err());
}

#[tokio::test]
async fn setup_and_rate_limits_are_shared_and_public_exemptions_are_exact() {
    let a = Server::start().await;
    let b = Server::with_app(a.app.clone()).await;
    let setup = |s: &Server, name: &str| {
        s.client
            .post(s.url("/api/v1/auth/setup"))
            .json(&json!({"auth_enabled":true,"admin_username":name,"admin_password":"Demo-123a"}))
    };
    let (one, two) = tokio::join!(setup(&a, "First").send(), setup(&b, "Second").send());
    let mut codes = [
        one.unwrap().status().as_u16(),
        two.unwrap().status().as_u16(),
    ];
    codes.sort();
    assert_eq!(codes, [200, 403]);
    assert_eq!(a.app.db.list("users").await.unwrap().len(), 1);
    let status = send(
        a.client.get(a.url("/api/v1/auth/advanced-auth/status")),
        200,
    )
    .await;
    assert_eq!(status["local_login_enabled"], true);
    send(b.client.get(b.url("/api/v1/auth/tokens/all")), 401).await;
    send(b.client.get(b.url("/api/v1/auth/ldap/search?q=xx")), 401).await;
    send(b.client.get(b.url("/api/v1/auth/smtp")), 401).await;
    let login = |s: &Server| {
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"missing","password":"irrelevant"}))
    };
    for n in 0..10 {
        let server = if n % 2 == 0 { &a } else { &b };
        send(login(server), 401).await;
    }
    send(login(&b), 429).await;
}

#[tokio::test]
async fn key_media_and_ws_tokens_keep_their_restrictions() {
    use layercove_rs::auth;
    let s = Server::start().await;
    let admin = setup(&s).await;
    let url = s.url("/api/v1/api-keys");
    let key = send(
        s.client
            .post(&url)
            .bearer_auth(&admin)
            .json(&json!({"name":"Camera","printer_ids":[4]})),
        200,
    )
    .await;
    let raw = key["key"].as_str().unwrap();
    let mint = async |path: &str| {
        let response = send(s.client.post(s.url(path)).header("x-api-key", raw), 200).await;
        response["token"].as_str().unwrap().to_owned()
    };
    let media = mint("/api/v1/auth/media-token").await;
    let ws = mint("/api/v1/auth/ws-token").await;
    let check = async |path: &str, token: &str| {
        let uri = format!("/api/v1/{path}?token={token}").parse().unwrap();
        auth::authenticate(&s.app, &Default::default(), &uri, &axum::http::Method::GET).await
    };
    let actor = check("printers/4/cover", &media).await.unwrap();
    assert!(!actor.is_admin && !actor.has("users:read"));
    let camera = auth::camera_stream_token(&s.app, &actor).await.unwrap();
    assert!(check("printers/4/camera/snapshot", &camera).await.is_ok());
    assert!(check("printers/5/camera/snapshot", &camera).await.is_err());
    assert!(check("printers/5/cover", &media).await.is_err());
    assert!(check("ws", &ws).await.unwrap().has("websocket:connect"));
    assert!(check("ws", &media).await.is_err());
    send(
        s.client
            .patch(format!("{url}/{}", key["id"]))
            .bearer_auth(&admin)
            .json(&json!({"enabled":false})),
        200,
    )
    .await;
    assert!(check("printers/4/cover", &media).await.is_err());
    assert!(check("printers/4/camera/snapshot", &camera).await.is_err());
    assert!(check("ws", &ws).await.is_err());
    send(
        s.client
            .delete(format!("{url}/{}", key["id"]))
            .bearer_auth(&admin),
        200,
    )
    .await;
    let new_key = send(
        s.client
            .post(&url)
            .bearer_auth(&admin)
            .json(&json!({"name":"Replacement"})),
        200,
    )
    .await;
    match &s.app.db {
        layercove_rs::Db::Sqlite(_) => assert_eq!(
            key["id"], new_key["id"],
            "exercise SQLite's reuse of a removed row's numeric ID"
        ),
        layercove_rs::Db::Postgres(_) => assert_ne!(
            key["id"], new_key["id"],
            "PostgreSQL sequences must advance across a deletion"
        ),
    }
    assert!(check("printers/4/camera/snapshot", &camera).await.is_err());
    assert!(check("ws", &ws).await.is_err());
}

#[tokio::test]
async fn anonymous_mode_keeps_webhooks_keyed_and_seeding_preserves_custom_groups() {
    let s = Server::start().await;
    send(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"owner","password":"Demo-123a"})),
        400,
    )
    .await;
    send(s.client.get(s.url("/api/v1/auth/me")), 401).await;
    send(s.client.get(s.url("/api/v1/webhook/queue")), 401).await;
    send(
        s.client
            .post(s.url("/api/v1/api-keys"))
            .json(&json!({"name":"Reject","can_access_cloud":true})),
        400,
    )
    .await;
    let group = send(
        s.client
            .post(s.url("/api/v1/groups"))
            .json(&json!({"name":"Reporters","permissions":["stats:read"]})),
        201,
    )
    .await;
    layercove_rs::auth::seed(&s.app).await.unwrap();
    let all = send(s.client.get(s.url("/api/v1/groups")), 200).await;
    assert_eq!(all.as_array().unwrap().len(), 4);
    let reporters = all
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == group["id"])
        .unwrap();
    assert_eq!(reporters["permissions"], json!(["stats:read"]));
    let view = all
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["name"] == "Viewers")
        .unwrap();
    send(
        s.client
            .patch(s.url(&format!("/api/v1/groups/{}", view["id"])))
            .json(&json!({"permissions":["users:update"]})),
        400,
    )
    .await;
    let catalog = send(s.client.get(s.url("/api/v1/groups/permissions")), 200).await;
    assert_eq!(catalog["all_permissions"].as_array().unwrap().len(), 111);
    assert_eq!(
        catalog["categories"][0]["permissions"][0],
        json!({"value":"printers:read","label":"Read Printers"})
    );
}

// A single-user directory on loopback. BER values in the fixture all fit
// one-byte lengths. No system directory, CA or credential is needed.
#[tokio::test]
async fn ldap_provision_and_login_preserve_manual_memberships() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    fn tlv(tag: u8, value: &[u8]) -> Vec<u8> {
        assert!(value.len() < 128);
        let mut bytes = vec![tag, u8::try_from(value.len()).unwrap()];
        bytes.extend(value);
        bytes
    }
    fn packet(id: u8, operation: u8, body: &[u8]) -> Vec<u8> {
        tlv(0x30, &[tlv(0x02, &[id]), tlv(operation, body)].concat())
    }
    fn entry(id: u8, include_group: bool) -> Vec<u8> {
        let attr = |name: &str, value: &str| {
            tlv(
                0x30,
                &[
                    tlv(4, name.as_bytes()),
                    tlv(0x31, &tlv(4, value.as_bytes())),
                ]
                .concat(),
            )
        };
        let mut attrs = attr("uid", "fixture");
        attrs.extend(attr(
            "mail",
            if include_group {
                "directory@example.invalid"
            } else {
                "OWNER@example.invalid"
            },
        ));
        if include_group {
            attrs.extend(attr("memberOf", "cn=operations"));
        }
        packet(
            id,
            0x64,
            &[tlv(4, b"uid=fixture"), tlv(0x30, &attrs)].concat(),
        )
    }
    let s = Server::start().await;
    let admin = setup(&s).await;
    s.app
        .db
        .update_where(
            "users",
            json!({"username":"Owner"}),
            json!({"email":"owner@example.invalid"}),
        )
        .await
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ldap://{}", listener.local_addr().unwrap());
    for (key, value) in [
        ("ldap_server_url", url.as_str()),
        ("ldap_security", "none"),
        ("ldap_enabled", "true"),
        ("ldap_group_mapping", r#"{"cn=operations":"Operators"}"#),
        ("ldap_user_filter", "(uid={username})"),
    ] {
        s.app.db.set_setting(key, value).await.unwrap();
    }
    let server = tokio::spawn(async move {
        for include_group in [true, false] {
            let (mut socket, _) = listener.accept().await.unwrap();
            while let Ok(0x30) = socket.read_u8().await {
                let len = match socket.read_u8().await.unwrap() {
                    0x81 => usize::from(socket.read_u8().await.unwrap()),
                    0x82 => usize::from(socket.read_u16().await.unwrap()),
                    n => usize::from(n),
                };
                let mut data = vec![0; len];
                socket.read_exact(&mut data).await.unwrap();
                let id = data[2];
                let reply = match data[3] {
                    0x60 => 0x61,
                    0x63 => {
                        if !data.windows(10).any(|w| w == b"posixGroup") {
                            socket.write_all(&entry(id, include_group)).await.unwrap();
                        }
                        0x65
                    }
                    _ => break,
                };
                let success = [10, 1, 0, 4, 0, 4, 0];
                socket
                    .write_all(&packet(id, reply, &success))
                    .await
                    .unwrap();
            }
        }
    });
    let user = send(
        s.client
            .post(s.url("/api/v1/auth/ldap/provision"))
            .bearer_auth(&admin)
            .json(&json!({"username":"fixture"})),
        201,
    )
    .await;
    assert_eq!(user["auth_source"], "ldap");
    assert_eq!(user["groups"][0]["name"], "Operators");
    let manual = send(
        s.client
            .post(s.url("/api/v1/groups"))
            .bearer_auth(&admin)
            .json(&json!({"name":"Manual","permissions":["stats:read"]})),
        201,
    )
    .await;
    send(
        s.client
            .post(s.url(&format!(
                "/api/v1/groups/{}/users/{}",
                manual["id"], user["id"]
            )))
            .bearer_auth(admin),
        204,
    )
    .await;
    let login = send(
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":"fixture","password":"Fixture-1"})),
        200,
    )
    .await;
    assert_eq!(login["user"]["permissions"], json!(["stats:read"]));
    assert_eq!(login["user"]["groups"][0]["name"], "Manual");
    assert_eq!(login["user"]["email"], "directory@example.invalid");
    tokio::time::timeout(std::time::Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn expired_keys_do_not_record_a_successful_use() {
    let s = Server::start().await;
    let admin = setup(&s).await;
    let url = s.url("/api/v1/api-keys");
    let key = send(
        s.client
            .post(&url)
            .bearer_auth(&admin)
            .json(&json!({"name":"Expired","expires_at":"2000-01-01T00:00:00Z"})),
        200,
    )
    .await;
    assert!(key["last_used"].is_null());
    send(
        s.client
            .get(s.url("/api/v1/auth/me"))
            .header("x-api-key", key["key"].as_str().unwrap()),
        401,
    )
    .await;
    let after = send(
        s.client
            .get(format!("{url}/{}", key["id"]))
            .bearer_auth(admin),
        200,
    )
    .await;
    assert!(after["last_used"].is_null());
}

#[tokio::test]
async fn setup_requires_eight_characters_even_with_all_classes() {
    let s = Server::start().await;
    for (password, status) in [("Test1!a", 400), ("Test1!ab", 200)] {
        send(
            s.client.post(s.url("/api/v1/auth/setup")).json(&json!({
                "auth_enabled":true,"admin_username":"Owner","admin_password":password
            })),
            status,
        )
        .await;
    }
}

#[tokio::test]
async fn omitted_email_is_preserved_and_null_clears_it() {
    let s = Server::start().await;
    let admin = setup(&s).await;
    let me = send(
        s.client.get(s.url("/api/v1/auth/me")).bearer_auth(&admin),
        200,
    )
    .await;
    let url = s.url(&format!("/api/v1/users/{}", me["id"]));
    let email = json!("owner@example.invalid");
    for (patch, expected) in [
        (json!({"email":email}), &email),
        (json!({"is_active":true}), &email),
        (json!({"email":null}), &Value::Null),
    ] {
        send(s.client.patch(&url).bearer_auth(&admin).json(&patch), 200).await;
        assert_eq!(
            send(s.client.get(&url).bearer_auth(&admin), 200)
                .await
                .get("email"),
            Some(expected)
        );
    }
}

#[tokio::test]
async fn anonymous_mode_honors_explicit_key_scope() {
    let s = Server::start().await;
    let key = send(
        s.client
            .post(s.url("/api/v1/api-keys"))
            .json(&json!({"name":"Station","printer_ids":[4]})),
        200,
    )
    .await;
    let url = s.url("/api/v1/groups");
    send(s.client.get(&url), 200).await;
    let raw = key["key"].as_str().unwrap();
    send(s.client.get(&url).header("x-api-key", raw), 403).await;
    send(
        s.client.get(s.url("/api/v1/printers/5")).bearer_auth(raw),
        403,
    )
    .await;
    send(s.client.get(&url).header("x-api-key", "invalid"), 401).await;
}

#[tokio::test]
async fn deleted_user_cleanup_retries_after_filesystem_failure() {
    let s = Server::start().await;
    let db = &s.app.db;
    let admin = setup(&s).await;
    let user = send(
        s.client
            .post(s.url("/api/v1/users"))
            .bearer_auth(&admin)
            .json(&json!({"username":"Tester","password":"Demo-123a"})),
        201,
    )
    .await;
    let printer = db
        .insert(
            "printers",
            json!({"name":"Local fixture","provider":"moonraker","is_active":false}),
        )
        .await
        .unwrap();
    let account=db.insert("slicer_profile_accounts",json!({"source":"standard","remote_account_id":"bundled","sharing_state":"shared","consent_at":layercove_rs::now()})).await.unwrap();
    let profile=db.insert("slicer_profiles",json!({"account_id":account["id"],"profile_type":"filament","remote_profile_id":"fixture","display_name":"Fixture"})).await.unwrap();
    let revision=db.insert("slicer_profile_revisions",json!({"profile_id":profile["id"],"review_state":"approved","content_hash":"a".repeat(64),"content":{}})).await.unwrap();
    let session=db.insert("calibration_sessions",json!({"owner_id":user["id"],"printer_id":printer["id"],"filament_profile_id":profile["id"],"filament_revision_id":revision["id"],"nozzle_diameter":0.4,"tool_index":0,"parameters":{},"setting_limits":{},"results":{},"runs":{},"prints":{},"version":1})).await.unwrap();
    let dir = s
        .app
        .data_dir
        .join("calibration")
        .join(session["id"].to_string());
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    std::fs::write(&dir, b"not a directory").unwrap();
    send(
        s.client
            .delete(s.url(&format!("/api/v1/users/{}", user["id"])))
            .bearer_auth(admin),
        204,
    )
    .await;
    assert!(
        db.one("calibration_sessions", json!({"id":session["id"]}))
            .await
            .unwrap()
            .is_none()
    );
    std::fs::remove_file(&dir).unwrap();
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("photo"), b"fixture").unwrap();
    layercove_rs::auth::seed(&s.app).await.unwrap();
    assert!(!dir.exists());
}

#[tokio::test]
async fn ldap_failure_logs_distinguish_config_and_service_without_login_data() {
    use std::sync::{Arc, Mutex};
    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Capture {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let log = Capture::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_max_level(tracing::Level::WARN)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let s = Server::start().await;
    setup(&s).await;
    let db = &s.app.db;
    db.set_setting("ldap_enabled", "true").await.unwrap();
    let login = |name: &str| {
        s.client
            .post(s.url("/api/v1/auth/login"))
            .json(&json!({"username":name,"password":"Demo-123a"}))
    };
    send(login("owner"), 200).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    db.set_setting(
        "ldap_server_url",
        &format!("ldap://{}", listener.local_addr().unwrap()),
    )
    .await
    .unwrap();
    db.set_setting("ldap_security", "none").await.unwrap();
    let close = tokio::spawn(async move { drop(listener.accept().await.unwrap()) });
    assert_eq!(
        send(login("private-identity"), 401).await["detail"],
        "Incorrect username or password"
    );
    close.await.unwrap();
    let output = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(output.contains("LDAP configuration") && output.contains("LDAP operation"));
    assert!(!output.contains("private-identity") && !output.contains("Demo-123a"));
}
