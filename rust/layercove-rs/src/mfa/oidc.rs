use std::{collections::HashSet, time::Duration};

use axum::{
    Extension, Json,
    extract::{Path, Query},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration as Ttl, Utc};
use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{Jwk, KeyOperations},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use super::{INACTIVE, TOKENS, interactive_id, live, providers::TABLE, text, token};
use crate::{Actor, ApiError, ApiResult, App, Tx, auth, fields, id, now};

const LINKS: &str = "user_oidc_links";
const STATE: &str = "oidc_state";
const EXCHANGE: &str = "oidc_exchange";
const VALIDATION_FAILED: &str = "token_validation_failed";
const BAD_DOCUMENT: &str = "invalid_discovery_document";
const MAX_DOCUMENT: usize = 1024 * 1024;

async fn external(app: &App) -> ApiResult<String> {
    let value = app
        .db
        .setting("external_url")
        .await?
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("APP_URL").ok())
        .unwrap_or_else(|| "http://localhost:5173".into());
    Ok(value.trim_end_matches('/').to_owned())
}

async fn read_json(mut response: reqwest::Response) -> Option<Value> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_DOCUMENT - bytes.len() {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

async fn document(app: &App, url: &str) -> Option<Value> {
    let response = app
        .http
        .get(url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    read_json(response).await
}

async fn discover(app: &App, provider: &Value) -> Option<Value> {
    let issuer = provider["issuer_url"].as_str()?.trim_end_matches('/');
    let discovery = document(app, &format!("{issuer}/.well-known/openid-configuration")).await?;
    (discovery["issuer"] == provider["issuer_url"]).then_some(discovery)
}

// Legacy installations may have HTTP issuers. Never downgrade a TLS issuer.
fn endpoint(provider: &Value, value: &Value) -> Option<Url> {
    let url = Url::parse(value.as_str()?).ok()?;
    if !url.has_host() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    match url.scheme() {
        "https" => Some(url),
        "http" if provider["issuer_url"].as_str()?.starts_with("http://") => Some(url),
        _ => None,
    }
}

async fn issue(tx: &mut Tx, kind: &str, mut data: Value, ttl: i64) -> ApiResult<String> {
    for row in tx.find(TOKENS, json!({"token_type":kind})).await? {
        if !live(&row) {
            tx.delete(TOKENS, id(&row)?).await?
        }
    }
    let value = token();
    data["token"] = json!(value);
    data["token_type"] = json!(kind);
    data["created_at"] = json!(now());
    data["expires_at"] = json!(Utc::now() + Ttl::minutes(ttl));
    tx.insert(TOKENS, data).await?;
    Ok(value)
}

async fn consume(tx: &mut Tx, filter: Value) -> ApiResult<Option<Value>> {
    let row = tx.one(TOKENS, filter).await?;
    if let Some(record) = &row {
        tx.delete(TOKENS, id(record)?).await?
    }
    Ok(row.filter(live))
}

pub(super) async fn authorize(
    Extension(app): Extension<App>,
    Path(pid): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let provider = app
        .db
        .one(TABLE, json!({"id":pid,"is_enabled":true}))
        .await?
        .ok_or_else(|| ApiError::not_found("Provider not found or not enabled"))?;
    let discovery = discover(&app, &provider)
        .await
        .ok_or_else(|| ApiError::new(502, "Failed to fetch OIDC discovery document"))?;
    let value = &discovery["authorization_endpoint"];
    if value.as_str().is_none_or(str::is_empty) {
        return Err(ApiError::new(
            502,
            "OIDC discovery document missing authorization_endpoint",
        ));
    }
    let mut url = endpoint(&provider, value).ok_or_else(|| {
        ApiError::new(
            502,
            "OIDC discovery document contains invalid authorization_endpoint",
        )
    })?;
    let redirect = format!("{}/api/v1/auth/oidc/callback", external(&app).await?);
    let nonce = token();
    let verifier = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 48]>());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut tx = app.db.begin().await?;
    if tx
        .one(TABLE, json!({"id":pid,"is_enabled":true}))
        .await?
        .as_ref()
        != Some(&provider)
    {
        return Err(ApiError::conflict("Provider changed. Please try again."));
    }
    let browser = token();
    let state = issue(
        &mut tx,
        STATE,
        json!({"provider_id":pid,"nonce":nonce,"code_verifier":verifier,"challenge_id":browser}),
        10,
    )
    .await?;
    tx.commit().await?;
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", text(&provider, "client_id", 256)?),
        ("redirect_uri", &redirect),
        ("scope", text(&provider, "scopes", 500)?),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    let mut response = Json(json!({"auth_url":url.as_str()})).into_response();
    auth::set_cookie(
        &mut response,
        &state_cookie(&state),
        &browser,
        600,
        "/api/v1/auth/oidc/callback",
        auth::https(&headers),
    )?;
    Ok(response)
}

// Independent cookies let two tabs authorize without replacing each other's state.
fn state_cookie(state: &str) -> String {
    format!("oidc_{}", hex::encode(Sha256::digest(state.as_bytes())))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Callback {
    code: String,
    state: String,
    error: String,
}

pub(super) async fn callback(
    Extension(app): Extension<App>,
    Query(query): Query<Callback>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if query.code.chars().count() > 2048
        || query.state.chars().count() > 2048
        || query.error.chars().count() > 256
    {
        return Err(ApiError::invalid("Invalid callback parameters"));
    }
    let base = external(&app).await?;
    let location = match complete(&app, &query, &base, &headers).await {
        Ok(token) => format!("{base}/login#oidc_token={token}"),
        Err(error) => format!("{base}/?oidc_error={error}"),
    };
    let location =
        HeaderValue::from_str(&location).map_err(|_| ApiError::internal("OIDC callback failed"))?;
    let mut response = (StatusCode::FOUND, [(header::LOCATION, location)]).into_response();
    auth::set_cookie(
        &mut response,
        &state_cookie(&query.state),
        "",
        0,
        "/api/v1/auth/oidc/callback",
        auth::https(&headers),
    )?;
    Ok(response)
}

async fn complete(
    app: &App,
    query: &Callback,
    base: &str,
    headers: &HeaderMap,
) -> Result<String, String> {
    if !query.error.is_empty() {
        return Err("oidc_provider_error".into());
    }
    if query.code.is_empty() || query.state.is_empty() {
        return Err("missing_parameters".into());
    }
    let browser = auth::cookie(headers, &state_cookie(&query.state))
        .filter(|v| !v.is_empty() && v.len() <= 128)
        .ok_or("invalid_state")?;
    // Take the provider snapshot atomically with state consumption. An issuer
    // change clears outstanding state and resolve rechecks this same snapshot.
    let mut tx = app.db.begin().await.map_err(|_| "internal_error")?;
    let state = consume(
        &mut tx,
        json!({"token_type":STATE,"token":query.state,"challenge_id":browser}),
    )
    .await
    .map_err(|_| "internal_error")?
    .ok_or("invalid_state")?;
    let pid = state["provider_id"].as_i64().ok_or("invalid_state")?;
    let nonce = state["nonce"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("invalid_state")?;
    let provider = tx
        .one(TABLE, json!({"id":pid,"is_enabled":true}))
        .await
        .map_err(|_| "internal_error")?
        .ok_or("provider_not_found")?;
    tx.commit().await.map_err(|_| "internal_error")?;
    let discovery = discover(app, &provider).await.ok_or("discovery_failed")?;
    let target = endpoint(&provider, &discovery["token_endpoint"]).ok_or(BAD_DOCUMENT)?;
    let jwks = endpoint(&provider, &discovery["jwks_uri"]).ok_or(BAD_DOCUMENT)?;
    let client = provider["client_id"].as_str().ok_or(BAD_DOCUMENT)?;
    let secret = app
        .decrypt(provider["client_secret"].as_str().ok_or("internal_error")?)
        .map_err(|_| "internal_error")?;
    let redirect = format!("{base}/api/v1/auth/oidc/callback");
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("code", &query.code),
        ("redirect_uri", &redirect),
        ("client_id", client),
    ];
    if !secret.is_empty() {
        form.push(("client_secret", &secret))
    }
    if let Some(verifier) = state["code_verifier"].as_str() {
        form.push(("code_verifier", verifier))
    }
    let response = app
        .http
        .post(target)
        .header(header::ACCEPT, "application/json")
        .form(&form)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| "token_exchange_network_error")?;
    let status = response.status();
    let body = read_json(response).await;
    if !status.is_success() {
        let message = body
            .as_ref()
            .and_then(|b| b["error"].as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(40).collect::<String>())
            .unwrap_or_else(|| status.as_u16().to_string());
        return Err(format!(
            "token_exchange_{}",
            url::form_urlencoded::byte_serialize(message.as_bytes()).collect::<String>()
        ));
    }
    let body = body.ok_or("token_exchange_bad_response")?;
    let jwt = body["id_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("no_id_token")?;
    let keys = document(app, jwks.as_str())
        .await
        .ok_or(VALIDATION_FAILED)?;
    let issuer = provider["issuer_url"].as_str().ok_or(BAD_DOCUMENT)?;
    let claims = validate(jwt, &keys, client, issuer).ok_or(VALIDATION_FAILED)?;
    if claims["nonce"] != nonce {
        return Err("nonce_mismatch".into());
    }
    let sub = claims["sub"]
        .as_str()
        .filter(|s| !s.is_empty() && s.chars().count() <= 500)
        .ok_or("missing_sub_claim")?;
    match resolve(app, &provider, &claims, sub)
        .await
        .map_err(|_| "user_resolution_failed")?
    {
        Resolution::Granted(token) => Ok(token),
        Resolution::Inactive => Err("account_inactive".into()),
        Resolution::Unlinked => Err("no_linked_account".into()),
    }
}

fn validate(jwt: &str, keys: &Value, client: &str, issuer: &str) -> Option<Value> {
    let header = decode_header(jwt).ok()?;
    if !matches!(
        header.alg,
        Algorithm::RS256
            | Algorithm::RS384
            | Algorithm::RS512
            | Algorithm::ES256
            | Algorithm::ES384
    ) {
        return None;
    }
    let jwk = keys["keys"].as_array()?.iter().find(|k| {
        k["kid"].as_str() == header.kid.as_deref() && (k["use"].is_null() || k["use"] == "sig")
    })?;
    let jwk: Jwk = serde_json::from_value(jwk.clone()).ok()?;
    if jwk
        .common
        .key_operations
        .as_ref()
        .is_some_and(|ops| !ops.contains(&KeyOperations::Verify))
        || jwk
            .common
            .key_algorithm
            .is_some_and(|alg| alg != header.alg.into())
    {
        return None;
    }
    let key = DecodingKey::from_jwk(&jwk).ok()?;
    let mut validation = Validation::new(header.alg);
    validation.leeway = 0;
    validation.validate_nbf = true;
    validation.set_required_spec_claims(&["exp", "aud", "iss"]);
    validation.set_audience(&[client]);
    let claims = decode::<Value>(jwt, &key, &validation).ok()?.claims;
    if claims["iss"].as_str()? != issuer
        || claims["exp"].as_i64()? <= Utc::now().timestamp()
        || claims
            .get("iat")
            .is_some_and(|v| v.as_i64().is_none_or(|t| t > Utc::now().timestamp()))
    {
        return None;
    }
    Some(claims)
}

fn email(claims: &Value, key: &str, verified: bool) -> Option<String> {
    if key == "email"
        && (claims["email_verified"] == false || (verified && claims["email_verified"] != true))
    {
        return None;
    }
    let address = claims[key].as_str()?.trim().to_lowercase();
    let (name, domain) = address.split_once('@')?;
    if address.chars().count() > 255
        || address.chars().any(char::is_whitespace)
        || name.is_empty()
        || domain.contains('@')
        || !domain
            .split_once('.')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
    {
        return None;
    }
    Some(address)
}

fn username(claims: &Value, email: Option<&str>, sub: &str) -> String {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .take(30)
            .collect::<String>()
    };
    if let Some(local) = email.and_then(|e| e.split('@').next()) {
        let name = clean(local);
        if !name.is_empty() {
            return name;
        }
    } else {
        for field in ["preferred_username", "name"] {
            if let Some(value) = claims[field].as_str() {
                let name = clean(value);
                if !name.is_empty() {
                    return name;
                }
            }
        }
        let name = clean(&sub.chars().take(30).collect::<String>());
        if !name.is_empty() {
            return name;
        }
    }
    "oidcuser".to_owned()
}

enum Resolution {
    Granted(String),
    Inactive,
    Unlinked,
}

async fn resolve(app: &App, provider: &Value, claims: &Value, sub: &str) -> ApiResult<Resolution> {
    let pid = id(provider)?;
    let mut tx = app.db.begin().await?;
    let active = tx.one(TABLE, json!({"id":pid,"is_enabled":true})).await?;
    if active.as_ref() != Some(provider) {
        return Ok(Resolution::Unlinked);
    }
    let existing = tx
        .one(LINKS, json!({"provider_id":pid,"provider_user_id":sub}))
        .await?;
    let user = if let Some(link) = existing {
        let Some(user) = tx.one("users", json!({"id":link["user_id"]})).await? else {
            return Ok(Resolution::Inactive);
        };
        user
    } else {
        let key = provider["email_claim"].as_str().unwrap_or("email");
        let require = provider["require_email_verified"] != false;
        let identity = email(claims, key, require);
        let users = tx.list("users").await?;
        let auto_link = provider["auto_link_existing_accounts"] == true
            && provider["email_claim"] == "email"
            && provider["require_email_verified"] == true;
        let mut matches = users.iter().filter(|u| {
            identity
                .as_ref()
                .is_some_and(|e| u["email"].as_str().is_some_and(|v| &v.to_lowercase() == e))
        });
        let (user, stored) = if let Some(user) = matches.next().filter(|_| auto_link) {
            if matches.next().is_some()
                || tx
                    .one(LINKS, json!({"user_id":user["id"]}))
                    .await?
                    .is_some()
            {
                return Ok(Resolution::Unlinked);
            }
            (user.clone(), identity)
        } else if provider["auto_create_users"] == true {
            // The fallback standard email is for display/storage only. It
            // never qualifies a custom-claim identity for automatic linking.
            let name = username(claims, identity.as_deref(), sub);
            let stored = identity.or_else(|| {
                if key != "email" {
                    email(claims, "email", require)
                } else {
                    None
                }
            });
            let user = create_user(&mut tx, provider, &users, name, stored.as_deref()).await?;
            (user, stored)
        } else {
            return Ok(Resolution::Unlinked);
        };
        tx.insert(
            LINKS,
            json!({
                "user_id":id(&user)?, "provider_id":pid,
                "provider_user_id":sub, "provider_email":stored
            }),
        )
        .await?;
        user
    };
    if user["is_active"] != true {
        return Ok(Resolution::Inactive);
    }
    let token = issue(&mut tx, EXCHANGE, json!({"username":user["username"]}), 2).await?;
    tx.commit().await?;
    Ok(Resolution::Granted(token))
}

async fn create_user(
    tx: &mut Tx,
    provider: &Value,
    users: &[Value],
    base: String,
    email: Option<&str>,
) -> ApiResult<Value> {
    let names: HashSet<_> = users
        .iter()
        .filter_map(|u| u["username"].as_str())
        .map(str::to_lowercase)
        .collect();
    let mut name = base.clone();
    let mut suffix = 1;
    while names.contains(&name.to_lowercase()) {
        name = format!("{base}{suffix}");
        suffix += 1;
    }
    let user = tx
        .insert(
            "users",
            json!({
                "username":name, "email":email, "auth_source":"oidc",
                "password_hash":null, "role":"user", "is_active":true
            }),
        )
        .await?;
    let mut group = if let Some(gid) = provider["default_group_id"].as_i64() {
        tx.one("groups", json!({"id":gid})).await?
    } else {
        None
    };
    if group.is_none() {
        group = tx.one("groups", json!({"name":"Viewers"})).await?
    }
    if let Some(group) = group {
        tx.insert(
            "user_groups",
            json!({"user_id":id(&user)?,"group_id":id(&group)?}),
        )
        .await?;
    }
    Ok(user)
}

pub(super) async fn exchange(
    Extension(app): Extension<App>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> ApiResult<Response> {
    let value = text(&input, "oidc_token", 128)?;
    let mut tx = app.db.begin().await?;
    let row = consume(&mut tx, json!({"token_type":EXCHANGE,"token":value}))
        .await?
        .ok_or_else(|| ApiError::unauthorized("Invalid or expired OIDC exchange token"))?;
    let user = tx
        .one("users", json!({"username":row["username"]}))
        .await?
        .filter(|u| u["is_active"] == true)
        .ok_or_else(|| ApiError::unauthorized(INACTIVE))?;
    tx.commit().await?;
    auth::oidc_login_response(&app, &user, &headers).await
}

pub(super) async fn links(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Value>>> {
    let links = app
        .db
        .find(LINKS, json!({"user_id":interactive_id(&actor)?}))
        .await?;
    let mut results = Vec::with_capacity(links.len());
    for link in links {
        let provider = app.db.one(TABLE, json!({"id":link["provider_id"]})).await?;
        let mut value = fields(
            &link,
            &["id", "provider_id", "provider_email", "created_at"],
        );
        value["provider_name"] = provider
            .map(|p| p["name"].clone())
            .unwrap_or(json!("<deleted>"));
        results.push(value);
    }
    Ok(Json(results))
}

pub(super) async fn remove_link(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> ApiResult<Json<Value>> {
    let removed = app
        .db
        .delete_where(
            LINKS,
            json!({"user_id":interactive_id(&actor)?,"provider_id":pid}),
        )
        .await?;
    if removed == 0 {
        return Err(ApiError::not_found("OIDC link not found"));
    }
    Ok(Json(json!({"message":"OIDC link removed"})))
}
