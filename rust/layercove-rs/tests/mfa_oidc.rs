use axum::{
    Form, Json, Router,
    routing::{get, post},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use layercove_rs::testing::Server;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tokio::net::TcpListener;

const PROVIDERS: &str = "/api/v1/auth/oidc/providers";
fn config(name: &str) -> Value {
    json!({"name":name,"issuer_url":"https://provider.invalid/","client_id":"test-app","client_secret":"example-only","is_autologin":true})
}

#[tokio::test]
async fn provider_settings_redaction_autologin_and_icons() {
    let s = Server::start().await;
    let url = s.url(PROVIDERS);
    let db = &s.app.db;
    for patch in [
        json!({"issuer_url":"http://provider.invalid"}),
        json!({"issuer_url":"https://127.0.0.1"}),
        json!({"icon_url":"https://[::ffff:127.0.0.1]/a.png"}),
        json!({"icon_url":"https://2130706433/a.png"}),
        json!({"default_group_id":999999}),
        json!({"auto_link_existing_accounts":true,"email_claim":"preferred_username"}),
        json!({"scopes":"email"}),
    ] {
        let mut bad = config("invalid");
        bad.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert_eq!(
            s.client
                .post(&url)
                .json(&bad)
                .send()
                .await
                .unwrap()
                .status(),
            422
        );
    }
    let group = db
        .insert("groups", json!({"name":"Demo users","permissions":[]}))
        .await
        .unwrap();
    let mut first = config("One");
    first["auto_link_existing_accounts"] = json!(true);
    first["default_group_id"] = group["id"].clone();
    let resp = s.client.post(&url).json(&first).send().await.unwrap();
    assert_eq!(resp.status(), 201);
    let provider = resp.json::<Value>().await.unwrap();
    assert!(provider.get("client_secret").is_none());
    assert_eq!(provider["issuer_url"], "https://provider.invalid/");
    assert_eq!(provider["has_icon"], false);
    let id = provider["id"].as_i64().unwrap();
    let row = db.get("oidc_providers", id).await.unwrap();
    assert!(
        row["client_secret"]
            .as_str()
            .unwrap()
            .starts_with("fernet:")
    );
    let one = format!("{url}/{id}");
    assert_eq!(
        s.client
            .put(&one)
            .json(&json!({"require_email_verified":false}))
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    let updated = s
        .client
        .put(&one)
        .json(&json!({"default_group_id":null}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(updated.get("default_group_id"), Some(&Value::Null));
    let mut second = config("Two");
    second["is_enabled"] = json!(false);
    assert_eq!(
        s.client
            .post(&url)
            .json(&second)
            .send()
            .await
            .unwrap()
            .status(),
        201
    );
    let all = s
        .client
        .get(format!("{url}/all"))
        .send()
        .await
        .unwrap()
        .json::<Vec<Value>>()
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all.iter().filter(|p| p["is_autologin"] == true).count(), 1);
    let public = s
        .client
        .get(&url)
        .send()
        .await
        .unwrap()
        .json::<Vec<Value>>()
        .await
        .unwrap();
    assert_eq!(public.len(), 1);
    assert_eq!(public[0]["name"], "One");
    assert_eq!(public[0]["is_autologin"], false);
    assert!(public[0].get("client_secret").is_none());
    let icon = format!("{one}/icon");
    assert_eq!(
        s.client
            .post(format!("{icon}/refresh"))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    let data = b"\x89PNG\r\n\x1a\ncached";
    let etag = hex::encode(Sha256::digest(data));
    db.update(
        "oidc_providers",
        id,
        json!({"icon_data":STANDARD.encode(data),"icon_content_type":"image/png","icon_etag":etag}),
    )
    .await
    .unwrap();
    let resp = s.client.get(&icon).send().await.unwrap();
    assert_eq!(resp.headers()["etag"], format!("\"{etag}\""));
    assert_eq!(resp.bytes().await.unwrap(), data.as_slice());
    for tag in [format!("\"prev\", W/\"{etag}\""), "*".into()] {
        assert_eq!(
            s.client
                .get(&icon)
                .header("If-None-Match", tag)
                .send()
                .await
                .unwrap()
                .status(),
            304
        );
    }
    assert_eq!(s.client.delete(&icon).send().await.unwrap().status(), 204);
    assert_eq!(s.client.get(&icon).send().await.unwrap().status(), 404);
    assert_eq!(s.client.delete(one).send().await.unwrap().status(), 200);
}

// The fake IdP uses the P-256 generator point (test-only scalar 1) and returns
// signed tokens, so verification runs through the real JWKS endpoint.
const TEST_KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAGhRANCAARrF9Hy4SxCR/i85uVjpEDydwN9gS3rM6D0oTlF2JjClk/jQuL+Gn+bjufrSnwPnhYrzjNXazFezsu2QGg3v1H1";
fn idp(issuer: String) -> Router {
    let base = issuer.clone();
    let discovery = move || async move {
        Json(json!({
            "issuer":base,
            "authorization_endpoint":format!("{base}/authorize"),
            "token_endpoint":format!("{base}/token"),
            "jwks_uri":format!("{base}/keys")
        }))
    };
    let keys = || async {
        Json(json!({"keys":[{
            "kid":"test","kty":"EC","use":"sig","alg":"ES256","crv":"P-256",
            "x":"axfR8uEsQkf4vOblY6RA8ncDfYEt6zOg9KE5RdiYwpY",
            "y":"T-NC4v4af5uO5-tKfA-eFivOM1drMV7Oy7ZAaDe_UfU"
        }]}))
    };
    let token = move |Form(form): Form<HashMap<String, String>>| async move {
        let (challenge, code) = form["code"].split_once('.').unwrap();
        let (nonce, scenario) = code.split_once('.').unwrap();
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes())),
            challenge
        );
        assert_eq!(form["client_secret"], "example-only");
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some("test".into());
        let mut claims = json!({
            "iss":issuer,"sub":"demo","aud":"test-app","email":"Example@Example.Invalid",
            "email_verified":true,"exp":Utc::now().timestamp()+120,"nonce":nonce,"preferred_username":"demo"
        });
        match scenario {
            "nonce" => claims["nonce"] = json!("mismatched"),
            "aud" => claims["aud"] = json!("different-app"),
            "slash" => claims["iss"] = json!(format!("{issuer}/")),
            "issuer" => claims["iss"] = json!("https://other.invalid"),
            "exp" => claims["exp"] = json!(Utc::now().timestamp() - 1),
            "unverified" => {
                claims["sub"] = json!("unverified");
                claims["email_verified"] = json!(false);
            }
            "other_subject" => claims["sub"] = json!("other"),
            "custom" => {
                claims["sub"] = json!("custom");
                claims["email"] = json!("Other@Example.Invalid");
                claims["preferred_username"] = json!("Demo User");
            }
            _ => {}
        }
        let key = EncodingKey::from_ec_der(&STANDARD.decode(TEST_KEY).unwrap());
        Json(json!({"id_token":jsonwebtoken::encode(&header,&claims,&key).unwrap()}))
    };
    Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/keys", get(keys))
        .route("/token", post(token))
}

#[tokio::test]
async fn oidc_authorize_callback_and_single_use_exchange() {
    let s = Server::start().await;
    let peer = Server::with_app(s.app.clone()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let router = idp(issuer.clone());
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    // Seed a legacy HTTP issuer directly. Public configuration requires HTTPS.
    let mut provider = config("Fake");
    provider["issuer_url"] = json!(issuer);
    provider["auto_create_users"] = json!(true);
    provider["is_enabled"] = json!(true);
    provider["email_claim"] = json!("email");
    provider["require_email_verified"] = json!(true);
    provider["scopes"] = json!("openid email profile");
    let provider = s.app.db.insert("oidc_providers", provider).await.unwrap();
    s.app.db.set_setting("auth_enabled", "true").await.unwrap();
    let pid = provider["id"].as_i64().unwrap();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let authorize = s.url(&format!("/api/v1/auth/oidc/authorize/{}", provider["id"]));
    let callback = peer.url("/api/v1/auth/oidc/callback");
    let exchange = s.url("/api/v1/auth/oidc/exchange");
    let links = s.url("/api/v1/auth/oidc/links");
    let mut access = String::new();
    let mut uid = Value::Null;
    for scenario in [
        "nonce",
        "aud",
        "issuer",
        "slash",
        "exp",
        "new",
        "other_subject",
        "returning",
        "unverified",
        "relink",
        "custom",
    ] {
        if scenario == "custom" {
            let group = s
                .app
                .db
                .one("groups", json!({"name":"Operators"}))
                .await
                .unwrap()
                .unwrap();
            s.app
                .db
                .update(
                    "oidc_providers",
                    pid,
                    json!({
                        "auto_link_existing_accounts":false,"auto_create_users":true,
                        "email_claim":"preferred_username","default_group_id":group["id"]
                    }),
                )
                .await
                .unwrap();
        }
        let authorization = client
            .get(&authorize)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let cookie = authorization.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(
            cookie.contains("HttpOnly")
                && cookie.contains("SameSite=Lax")
                && cookie.contains("Max-Age=600")
        );
        let cookie = cookie.split(';').next().unwrap();
        let body = authorization.json::<Value>().await.unwrap();
        let uri = url::Url::parse(body["auth_url"].as_str().unwrap()).unwrap();
        let q: HashMap<_, _> = uri.query_pairs().collect();
        assert_eq!(q["code_challenge_method"], "S256");
        let code = format!("{}.{}.{scenario}", q["code_challenge"], q["nonce"]);
        let params = [("state", q["state"].as_ref()), ("code", code.as_str())];
        let missing = client.get(&callback).query(&params).send().await.unwrap();
        assert!(
            missing.headers()["location"]
                .to_str()
                .unwrap()
                .ends_with("?oidc_error=invalid_state")
        );
        let wrong = client
            .get(&callback)
            .header(
                "Cookie",
                format!("{}=different", cookie.split_once('=').unwrap().0),
            )
            .query(&params)
            .send()
            .await
            .unwrap();
        assert!(
            wrong.headers()["location"]
                .to_str()
                .unwrap()
                .ends_with("?oidc_error=invalid_state")
        );
        let resp = client
            .get(&callback)
            .header("Cookie", cookie)
            .query(&params)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 302);
        let location = resp.headers()["location"].to_str().unwrap();
        let replay = client
            .get(&callback)
            .header("Cookie", cookie)
            .query(&params)
            .send()
            .await
            .unwrap();
        assert!(
            replay.headers()["location"]
                .to_str()
                .unwrap()
                .ends_with("?oidc_error=invalid_state")
        );
        let expected = match scenario {
            "nonce" => Some("nonce_mismatch"),
            "aud" | "issuer" | "slash" | "exp" => Some("token_validation_failed"),
            "unverified" | "other_subject" => Some("no_linked_account"),
            _ => None,
        };
        if let Some(reason) = expected {
            assert!(
                location.ends_with(&format!("?oidc_error={reason}")),
                "{location}"
            );
            continue;
        }
        let (_, token) = location.split_once("/login#oidc_token=").expect(location);
        let request = json!({"oidc_token":token});
        let body = client
            .post(&exchange)
            .json(&request)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        if scenario == "custom" {
            assert_eq!(body["user"]["username"], "DemoUser");
            assert_eq!(body["user"]["email"], "other@example.invalid");
            assert_eq!(body["user"]["groups"][0]["name"], "Operators");
            continue;
        }
        assert_eq!(body["user"]["username"], "example");
        assert_eq!(
            client
                .post(&exchange)
                .json(&request)
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
        assert_eq!(s.app.db.list("user_oidc_links").await.unwrap().len(), 1);
        if scenario == "new" {
            access = body["access_token"].as_str().unwrap().to_owned();
            assert_eq!(body["user"]["email"], "example@example.invalid");
            assert_eq!(body["user"]["groups"][0]["name"], "Viewers");
            s.app
                .db
                .update(
                    "oidc_providers",
                    pid,
                    json!({"auto_link_existing_accounts":true,"auto_create_users":false}),
                )
                .await
                .unwrap();
            uid = body["user"]["id"].clone();
            s.app
                .db
                .set_setting(&format!("user_{uid}_email_2fa_enabled"), "true")
                .await
                .unwrap();
        } else {
            assert_eq!(body["user"]["id"], uid);
            assert_eq!(body["requires_2fa"], true);
            assert!(body["access_token"].is_null());
            if scenario == "returning" {
                let remove = client
                    .delete(format!("{links}/{pid}"))
                    .bearer_auth(&access)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(remove.status(), 200);
                s.app
                    .db
                    .update(
                        "users",
                        uid.as_i64().unwrap(),
                        json!({"email":"EXAMPLE@example.invalid"}),
                    )
                    .await
                    .unwrap();
            }
        }
    }
    let list = client
        .get(&links)
        .bearer_auth(&access)
        .send()
        .await
        .unwrap()
        .json::<Vec<Value>>()
        .await
        .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["provider_name"], "Fake");
    assert!(list[0].get("provider_user_id").is_none());
    assert_eq!(
        client
            .delete(s.url(&format!("{PROVIDERS}/{pid}")))
            .bearer_auth(&access)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    for status in [200, 404] {
        assert_eq!(
            client
                .delete(format!("{links}/{pid}"))
                .bearer_auth(&access)
                .send()
                .await
                .unwrap()
                .status(),
            status
        );
    }
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn linked_provider_keeps_issuer() {
    let s = Server::start().await;
    let provider = s
        .client
        .post(s.url(PROVIDERS))
        .json(&config("Linked"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let user = s
        .app
        .db
        .insert(
            "users",
            json!({"username":"Tester","role":"user","auth_source":"oidc","is_active":true}),
        )
        .await
        .unwrap();
    s.app
        .db
        .insert(
            "user_oidc_links",
            json!({"provider_id":provider["id"],"user_id":user["id"],"provider_user_id":"subject"}),
        )
        .await
        .unwrap();
    let url = s.url(&format!("{PROVIDERS}/{}", provider["id"]));
    assert_eq!(
        s.client
            .put(&url)
            .json(&json!({"issuer_url":"https://other.invalid"}))
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        s.client
            .put(&url)
            .json(&json!({"name":"Renamed"}))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
}

#[tokio::test]
async fn discovery_must_identify_configured_issuer() {
    let s = Server::start().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let router = idp(format!("{issuer}/"));
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let provider=s.app.db.insert("oidc_providers",json!({"name":"Mismatch","issuer_url":issuer,"client_id":"test-app","client_secret":"example-only","scopes":"openid","is_enabled":true})).await.unwrap();
    let response = s
        .client
        .get(s.url(&format!("/api/v1/auth/oidc/authorize/{}", provider["id"])))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 502);
    task.abort();
}
