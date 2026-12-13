//! Exercise the public login boundary with two listeners sharing one database.
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{Duration, Utc};
use layercove_rs::testing::Server;
use reqwest::{RequestBuilder, Response};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use totp_rs::{Builder, Secret};

const PASSWORD: &str = "Local-Test-123!";
fn post(server: &Server, path: &str) -> RequestBuilder {
    server
        .client
        .post(server.url(&format!("/api/v1/auth/{path}")))
}
async fn result(response: Response, status: u16) -> Value {
    let code = response.status().as_u16();
    let text = response.text().await.unwrap();
    assert_eq!(code, status, "{text}");
    serde_json::from_str(&text).unwrap()
}
async fn login(s: &Server) -> Response {
    post(s, "login")
        .json(&json!({"username":"Tester","password":PASSWORD}))
        .send()
        .await
        .unwrap()
}
async fn setup(s: &Server) -> (String, i64) {
    post(s, "setup")
        .json(&json!({"auth_enabled":true,"admin_username":"Tester","admin_password":PASSWORD}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let body = result(login(s).await, 200).await;
    (
        body["access_token"].as_str().unwrap().to_owned(),
        body["user"]["id"].as_i64().unwrap(),
    )
}
async fn challenge(s: &Server) -> (String, String) {
    let response = login(s).await;
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert!(cookie.starts_with("2fa_challenge="));
    let body = result(response, 200).await;
    assert_eq!(body["requires_2fa"], true);
    assert!(body["access_token"].is_null());
    (body["pre_auth_token"].as_str().unwrap().to_owned(), cookie)
}
fn verify(
    s: &Server,
    (token, cookie): &(String, String),
    method: &str,
    code: &str,
) -> RequestBuilder {
    post(s, "2fa/verify")
        .header("Cookie", cookie)
        .json(&json!({"pre_auth_token":token,"method":method,"code":code}))
}
async fn status(s: &Server, jwt: &str) -> Value {
    result(
        s.client
            .get(s.url("/api/v1/auth/2fa/status"))
            .bearer_auth(jwt)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await
}

#[tokio::test]
async fn enrollment_cookie_binding_replay_and_recovery_across_replicas() {
    let s = Server::start().await;
    let (jwt, id) = setup(&s).await;
    let peer = Server::with_app(s.app.clone()).await;
    assert_eq!(
        s.client
            .get(s.url("/api/v1/auth/2fa/status"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        status(&s, &jwt).await,
        json!({"totp_enabled":false,"email_otp_enabled":false,"backup_codes_remaining":0})
    );
    let setup = result(
        post(&s, "2fa/totp/setup")
            .bearer_auth(&jwt)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(setup["issuer"], "Bambuddy");
    assert!(
        STANDARD
            .decode(setup["qr_code_b64"].as_str().unwrap())
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );
    let secret = setup["secret"].as_str().unwrap();
    assert_eq!(secret.len(), 32);
    let totp = Builder::new()
        .with_secret(Secret::try_from_base32(secret).unwrap())
        .build()
        .unwrap();
    let current = totp.generate_current().to_string();
    let enabled = result(
        post(&s, "2fa/totp/enable")
            .bearer_auth(&jwt)
            .json(&json!({"code":current}))
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    let backups = enabled["backup_codes"].as_array().unwrap();
    assert_eq!(backups.len(), 10);
    let stored = s
        .app
        .db
        .one("user_totp", json!({"user_id":id}))
        .await
        .unwrap()
        .unwrap();
    assert!(stored["secret"].as_str().unwrap().starts_with("fernet:"));
    assert!(
        !stored["backup_codes_json"]
            .as_str()
            .unwrap()
            .contains(backups[0].as_str().unwrap())
    );
    assert_eq!(status(&peer, &jwt).await["backup_codes_remaining"], 10);
    let unchanged = result(
        post(&s, "2fa/totp/setup")
            .bearer_auth(&jwt)
            .send()
            .await
            .unwrap(),
        400,
    )
    .await;
    assert_eq!(
        unchanged["detail"],
        "Current TOTP code required to replace an active authenticator"
    );
    let first = challenge(&s).await;
    let current = totp.generate_current().to_string();
    assert_eq!(
        verify(
            &peer,
            &(first.0.clone(), "2fa_challenge=other".into()),
            "totp",
            &current
        )
        .send()
        .await
        .unwrap()
        .status(),
        401
    );
    let logged_in = result(
        verify(&peer, &first, "totp", &current)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert!(logged_in["access_token"].is_string());
    assert_eq!(logged_in["user"]["id"], id);
    assert_eq!(
        verify(&s, &first, "totp", &current)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let second = challenge(&peer).await;
    let replay = result(
        verify(&s, &second, "totp", &current).send().await.unwrap(),
        400,
    )
    .await;
    assert_eq!(replay["detail"], "TOTP code already used");
    let reused = result(
        post(&s, "2fa/totp/disable")
            .bearer_auth(&jwt)
            .json(&json!({"code":current}))
            .send()
            .await
            .unwrap(),
        400,
    )
    .await;
    assert_eq!(reused["detail"], "TOTP code already used");
    let other = challenge(&s).await;
    let recovery = backups[0].as_str().unwrap().to_ascii_lowercase();
    let (a, b) = tokio::join!(
        verify(&s, &second, "backup", &recovery).send(),
        verify(&peer, &other, "backup", &recovery).send()
    );
    let mut codes = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 401]);
    assert_eq!(status(&s, &jwt).await["backup_codes_remaining"], 9);
    let changed = result(
        post(&s, "2fa/totp/regenerate-backup-codes")
            .bearer_auth(&jwt)
            .json(&json!({"code":backups[1]}))
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(changed["backup_codes"].as_array().unwrap().len(), 10);
    for (code, expected) in [(&backups[2], 400), (&changed["backup_codes"][0], 200)] {
        assert_eq!(
            post(&peer, "2fa/totp/disable")
                .bearer_auth(&jwt)
                .json(&json!({"code":code}))
                .send()
                .await
                .unwrap()
                .status(),
            expected
        );
    }
    assert_eq!(status(&s, &jwt).await["totp_enabled"], false);
}

#[tokio::test]
async fn preexisting_hashes_lockout_expiration_and_admin_reset() {
    let s = Server::start().await;
    let (jwt, id) = setup(&s).await;
    // Existing PyOTP base32 plaintext and Passlib SHA-256 hash of ABC12345.
    let hashes = json!([
        "$pbkdf2-sha256$29000$wtjbmzPGeO8dg7AWQujdew$ODv5FptnT9I77pgyR1CNE3dD/9wnOHIuh3wnbzfzkK4"
    ])
    .to_string();
    let db = &s.app.db;
    db.insert(
        "user_totp",
        json!({
            "user_id":id,"secret":"JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
            "is_enabled":true,"backup_codes_json":hashes
        }),
    )
    .await
    .unwrap();
    let auth = challenge(&s).await;
    for (method, code) in [
        ("sms", "123456"),
        ("totp", "123"),
        ("backup", "123456789"),
        ("email", "--!!%?"),
    ] {
        assert_eq!(
            verify(&s, &auth, method, code)
                .send()
                .await
                .unwrap()
                .status(),
            422
        );
    }
    for _ in 0..5 {
        assert_eq!(
            verify(&s, &auth, "totp", "INVALID")
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
    }
    assert_eq!(
        verify(&s, &auth, "backup", "ABC12345")
            .send()
            .await
            .unwrap()
            .status(),
        429
    );
    db.update_where(
        "auth_rate_limit_events",
        json!({"username":"tester","event_type":"2fa_attempt"}),
        json!({"occurred_at":Utc::now()-Duration::minutes(16)}),
    )
    .await
    .unwrap();
    assert_eq!(
        verify(&s, &auth, "backup", "ABC12345")
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let stale = challenge(&s).await;
    db.update_where(
        "auth_ephemeral_tokens",
        json!({"token":stale.0}),
        json!({"expires_at":Utc::now()-Duration::minutes(1)}),
    )
    .await
    .unwrap();
    assert_eq!(
        verify(&s, &stale, "totp", "123456")
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let url = s.url(&format!("/api/v1/auth/2fa/admin/{id}"));
    for (password, expected) in [("wrong", 401), (PASSWORD, 200)] {
        assert_eq!(
            s.client
                .delete(&url)
                .bearer_auth(&jwt)
                .json(&json!({"admin_password":password}))
                .send()
                .await
                .unwrap()
                .status(),
            expected
        );
    }
    let body = result(login(&s).await, 200).await;
    assert_eq!(body["requires_2fa"], false);
    assert!(db.get("users", id).await.unwrap()["password_changed_at"].is_string());
    assert_eq!(
        s.client
            .get(s.url("/api/v1/auth/2fa/status"))
            .bearer_auth(jwt)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
}

#[tokio::test]
async fn failed_email_delivery_restores_challenge_and_accepts_legacy_otp() {
    let s = Server::start().await;
    let (jwt, id) = setup(&s).await;
    let db = &s.app.db;
    db.update("users", id, json!({"email":"to@example.invalid"}))
        .await
        .unwrap();
    // Both setup and login previously stored a Passlib hash of a six-digit code.
    let hash =
        "$pbkdf2-sha256$29000$zfkfI8R4LyVkTElJyZlzDg$16sKlhQO19JTTw9DBVez.8KUFJ6kZDowgyuwNntNz9k";
    let expires = Utc::now() + Duration::minutes(10);
    db.insert("auth_ephemeral_tokens",json!({
        "token":"pending","token_type":"email_otp_setup","username":"Tester","nonce":hash,"expires_at":expires
    })).await.unwrap();
    let setup = json!({"setup_token":"pending","code":"437126"});
    let enabled = post(&s, "2fa/email/enable/confirm")
        .bearer_auth(&jwt)
        .json(&setup)
        .send()
        .await
        .unwrap();
    assert_eq!(enabled.status(), 200);
    db.insert(
        "user_otp_codes",
        json!({"user_id":id,"code_hash":hash,"attempts":0,"used":false,"expires_at":expires}),
    )
    .await
    .unwrap();
    let auth = challenge(&s).await;
    // SMTP rejects the delivery after the challenge was reserved.
    let listener = smtp(&s).await;
    let sending = post(&s, "2fa/email/send")
        .header("Cookie", &auth.1)
        .json(&json!({"pre_auth_token":auth.0}));
    let request = tokio::spawn(sending.send());
    let (mut client, _) = listener.accept().await.unwrap();
    // Hanging SMTP must not strand the browser without a usable challenge.
    let pending = db
        .one(
            "auth_ephemeral_tokens",
            json!({"token_type":"pre_auth","token":auth.0}),
        )
        .await
        .unwrap();
    assert!(pending.is_some());
    let rejection = tokio::spawn(async move {
        client
            .write_all(b"554 Service unavailable\r\n")
            .await
            .unwrap();
    });
    let send = request.await.unwrap().unwrap();
    let failure = result(send, 500).await;
    assert_eq!(failure["detail"], "Failed to send OTP email");
    rejection.await.unwrap();
    assert_eq!(
        verify(&s, &auth, "email", "111111")
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let logged_in = result(
        verify(&s, &auth, "email", "437126").send().await.unwrap(),
        200,
    )
    .await;
    assert_eq!(logged_in["user"]["id"], id);
    assert!(
        db.find(
            "auth_rate_limit_events",
            json!({"username":"tester","event_type":"email_send"})
        )
        .await
        .unwrap()
        .is_empty()
    );
}

// Minimal loopback-only SMTP mailbox. Inspect the wire message rather than reading a code from the app.
async fn mailbox(listener: TcpListener, tx: tokio::sync::mpsc::Sender<String>) {
    for _ in 0..3 {
        let (stream, _) = listener.accept().await.unwrap();
        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();
        writer.write_all(b"220 localhost ESMTP\r\n").await.unwrap();
        while let Some(line) = lines.next_line().await.unwrap() {
            let reply = if line == "DATA" {
                writer.write_all(b"354 end with dot\r\n").await.unwrap();
                let mut body = String::new();
                while let Some(line) = lines.next_line().await.unwrap() {
                    if line == "." {
                        break;
                    }
                    body.push_str(&line);
                    body.push('\n');
                }
                tx.send(body).await.unwrap();
                "250 OK\r\n"
            } else if line == "QUIT" {
                writer.write_all(b"221 bye\r\n").await.unwrap();
                break;
            } else {
                "250 localhost\r\n"
            };
            writer.write_all(reply.as_bytes()).await.unwrap();
        }
    }
}

async fn smtp(s: &Server) -> TcpListener {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    for (key, value) in [
        ("smtp_host", "127.0.0.1"),
        ("smtp_port", port.as_str()),
        ("smtp_security", "none"),
        ("smtp_auth_enabled", "false"),
        ("smtp_from_email", "from@example.invalid"),
    ] {
        s.app.db.set_setting(key, value).await.unwrap();
    }
    listener
}

#[tokio::test]
async fn email_setup_resend_and_verify_on_another_listener() {
    let s = Server::start().await;
    let (jwt, id) = setup(&s).await;
    let peer = Server::with_app(s.app.clone()).await;
    let listener = smtp(&s).await;
    let (tx, mut rx) = tokio::sync::mpsc::channel(2);
    let mailbox = tokio::spawn(mailbox(listener, tx));
    s.app
        .db
        .update("users", id, json!({"email":"to@example.invalid"}))
        .await
        .unwrap();
    let setup = result(
        post(&s, "2fa/email/enable")
            .bearer_auth(&jwt)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    let mail = rx.recv().await.unwrap();
    let code = mail
        .split("setup code is: ")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap();
    let wrong = if code == "000000" { "123456" } else { "000000" };
    for (value, expected) in [(wrong, 400), (code, 200), (code, 400)] {
        assert_eq!(
            post(&peer, "2fa/email/enable/confirm")
                .bearer_auth(&jwt)
                .json(&json!({"setup_token":setup["setup_token"],"code":value}))
                .send()
                .await
                .unwrap()
                .status(),
            expected
        );
    }
    assert_eq!(status(&s, &jwt).await["email_otp_enabled"], true);
    let auth = challenge(&s).await;
    let sent = result(
        post(&peer, "2fa/email/send")
            .header("Cookie", &auth.1)
            .json(&json!({"pre_auth_token":auth.0}))
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    let mail = rx.recv().await.unwrap();
    let code = mail
        .split("login code is: ")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap();
    assert_eq!(
        verify(&s, &auth, "email", code)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let first_rotation = sent["pre_auth_token"].as_str().unwrap();
    let send_again = |token: &str| {
        post(&s, "2fa/email/send")
            .header("Cookie", &auth.1)
            .json(&json!({"pre_auth_token":token}))
            .send()
    };
    let resent = result(send_again(first_rotation).await.unwrap(), 200).await;
    let fresh = resent["pre_auth_token"].as_str().unwrap();
    assert_ne!(fresh, first_rotation);
    assert_eq!(send_again(fresh).await.unwrap().status(), 429);
    let message = rx.recv().await.unwrap();
    let new_code = message
        .split("login code is: ")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap();
    let rotated = (fresh.to_owned(), auth.1);
    assert_eq!(
        s.app
            .db
            .find("user_otp_codes", json!({"user_id":id,"used":false}))
            .await
            .unwrap()
            .len(),
        1
    );
    let response = result(
        verify(&s, &rotated, "email", new_code)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(response["user"]["id"], id);
    assert_eq!(
        verify(&peer, &challenge(&s).await, "email", new_code)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    for (password, expected) in [("wrong", 401), (PASSWORD, 200)] {
        assert_eq!(
            post(&s, "2fa/email/disable")
                .bearer_auth(&jwt)
                .json(&json!({"password":password}))
                .send()
                .await
                .unwrap()
                .status(),
            expected
        );
    }
    assert_eq!(status(&s, &jwt).await["email_otp_enabled"], false);
    mailbox.await.unwrap();
}

#[tokio::test]
async fn replacement_keeps_current_authenticator_until_confirmation() {
    let s = Server::start().await;
    let (jwt, uid) = setup(&s).await;
    let original = "JBSWY3DPEHPK3PXP";
    let old = Builder::new()
        .with_secret(Secret::try_from_base32(original).unwrap())
        .build_noncompliant();
    s.app.db.insert("user_totp",json!({"user_id":uid,"is_enabled":true,"secret":original,"backup_codes_json":"[\"legacy\"]"})).await.unwrap();
    let pending = result(
        post(&s, "2fa/totp/setup")
            .bearer_auth(&jwt)
            .json(&json!({"code":old.generate_current().to_string()}))
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(status(&s, &jwt).await["backup_codes_remaining"], 1);
    assert_eq!(status(&s, &jwt).await["totp_enabled"], true);
    challenge(&s).await;
    let next = Builder::new()
        .with_secret(Secret::try_from_base32(pending["secret"].as_str().unwrap()).unwrap())
        .build()
        .unwrap();
    let code = next.generate_current().to_string();
    let confirmed = result(
        post(&s, "2fa/totp/enable")
            .bearer_auth(&jwt)
            .json(&json!({"code":code}))
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(confirmed["backup_codes"].as_array().unwrap().len(), 10);
    let active = s
        .app
        .db
        .one("user_totp", json!({"user_id":uid}))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        s.app.decrypt(active["secret"].as_str().unwrap()).unwrap(),
        pending["secret"]
    );
}
