use super::*;
use credentials::{
    clear, client_ip, complexity, local_override, random_token, reserve, trusted_peer,
};
use hmac::{Hmac, Mac};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use sha2::{Digest, Sha256};

pub(super) fn routes(r: &mut Router) {
    r.get("/auth/status", status);
    r.post("/auth/setup", setup);
    r.post("/auth/login", login);
    r.get("/auth/me", me);
    r.post("/auth/disable", disable);
    r.post("/auth/logout", logout);
    r.post("/auth/media-token", media_token);
    r.get("/auth/encryption-status", encryption_status);
}

async fn status(Extension(app): Extension<App>) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({"auth_enabled":enabled(app.db.setting("auth_enabled").await?),"requires_setup":!enabled(app.db.setting("setup_completed").await?)}),
    ))
}

async fn setup(Extension(app): Extension<App>, Json(data): Json<Value>) -> ApiResult<Json<Value>> {
    let enable = data["auth_enabled"]
        .as_bool()
        .ok_or_else(|| ApiError::invalid("auth_enabled is required"))?;
    optional_text(&data, "admin_username", 100)?;
    optional_text(&data, "admin_password", 256)?;
    let configured = || {
        ApiError::forbidden(
            "Authentication is already configured. Use the admin panel to modify auth settings.",
        )
    };
    if enabled(app.db.setting("auth_enabled").await?) {
        return Err(configured());
    }
    let missing = || {
        ApiError::bad(
            "Admin username and password are required when enabling authentication (no admin users exist)",
        )
    };
    let prepared = if enable
        && app
            .db
            .one("users", json!({"role":"admin"}))
            .await?
            .is_none()
    {
        let username = data["admin_username"].as_str().ok_or_else(missing)?;
        let password = data["admin_password"].as_str().ok_or_else(missing)?;
        complexity(password, 8).map_err(|e| ApiError::bad(e.detail))?;
        Some((username, hash_password(password).await?))
    } else {
        None
    };
    let mut tx = app.db.begin().await?;
    if enabled(tx.setting("auth_enabled").await?) {
        return Err(configured());
    }
    let create = enable && tx.one("users", json!({"role":"admin"})).await?.is_none();
    if create {
        let (username, hash) = prepared.ok_or_else(missing)?;
        accounts::unique(&mut tx, None, Some(username), None).await?;
        let admin=tx.insert("users",json!({"username":username,"password_hash":hash,"role":"admin","auth_source":"local","is_active":true})).await?;
        let group = tx
            .one("groups", json!({"name":"Administrators"}))
            .await?
            .ok_or_else(|| ApiError::internal("Missing Administrators group"))?;
        tx.insert(
            "user_groups",
            json!({"user_id":id(&admin)?,"group_id":id(&group)?}),
        )
        .await?;
    }
    tx.set_setting("auth_enabled", if enable { "true" } else { "false" })
        .await?;
    tx.set_setting("setup_completed", "true").await?;
    tx.commit().await?;
    Ok(Json(json!({"auth_enabled":enable,"admin_created":create})))
}

pub(super) fn require_admin(actor: &Actor) -> ApiResult<()> {
    if actor.user_id.is_none() {
        return Err(ApiError::unauthorized("Authentication required"));
    }
    if actor.api_key_id.is_some() || !actor.is_admin {
        return Err(ApiError::forbidden("Admin only"));
    }
    Ok(())
}

async fn disable(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require_admin(&actor)?;
    app.db.set_setting("auth_enabled", "false").await?;
    Ok(Json(
        json!({"message":"Authentication disabled successfully","auth_enabled":false}),
    ))
}

pub(super) async fn local_enabled(app: &App) -> ApiResult<bool> {
    let setting = app.db.setting("local_login_enabled").await?;
    Ok(local_override() || setting.is_none() || enabled(setting))
}

async fn local_user(app: &App, name: &str, password: &str) -> ApiResult<Option<Value>> {
    if !local_enabled(app).await? {
        return Ok(None);
    }
    let advanced = enabled(app.db.setting("advanced_auth_enabled").await?);
    let users = app.db.list("users").await?;
    for key in ["username", "email"] {
        if key == "email" && !advanced {
            break;
        }
        if let Some(user) = users
            .iter()
            .find(|u| u[key].as_str().is_some_and(|s| s.to_lowercase() == name))
            && user["auth_source"] == "local"
            && user["is_active"] == true
            && let Some(hash) = user["password_hash"].as_str()
            && verify_password(password, hash).await?
        {
            return Ok(Some(user.clone()));
        }
    }
    Ok(None)
}

async fn login(
    Extension(app): Extension<App>,
    headers: HeaderMap,
    Json(data): Json<Value>,
) -> ApiResult<Response> {
    let username = bounded(&data, "username", 150)?;
    let password = bounded(&data, "password", 256)?;
    if !enabled(app.db.setting("auth_enabled").await?) {
        return Err(ApiError::bad("Authentication is not enabled"));
    }
    let name = username.to_lowercase();
    let ip = client_ip(&headers);
    let buckets = [
        (name.as_str(), "login_attempt", 10),
        (ip.as_str(), "login_ip", 20),
    ];
    reserve(&app, &buckets).await?;
    let user = match directory::login(&app, username, password).await? {
        Some(user) => Some(user),
        None => local_user(&app, &name, password).await?,
    }
    .filter(|u| u["is_active"] == true)
    .ok_or_else(|| ApiError::unauthorized("Incorrect username or password"))?;
    let mut tx = app.db.begin().await?;
    clear(&mut tx, &buckets).await?;
    tx.commit().await?;
    login_response(&app, &user, &headers).await
}

fn csrf(app: &App, token: &str) -> ApiResult<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(app.jwt_secret.as_bytes())
        .map_err(|_| ApiError::internal("CSRF key unavailable"))?;
    mac.update(b"layercove:csrf:");
    mac.update(token.as_bytes());
    Ok(URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

fn https_endpoint(headers: &HeaderMap) -> bool {
    // TLS may terminate before a proxy whose address changes between pods.
    // The configured public origin applies only to its own host and port.
    if let Some(host) = header_value(headers, "host")
        && let Ok(configured) = std::env::var("APP_URL")
        && let Ok(url) = url::Url::parse(&configured)
        && url.scheme() == "https"
        && url
            .origin()
            .ascii_serialization()
            .eq_ignore_ascii_case(&format!("https://{host}"))
    {
        return true;
    }
    trusted_peer(headers) && header_value(headers, "x-forwarded-proto") == Some("https")
}

pub(crate) fn https(headers: &HeaderMap) -> bool {
    https_endpoint(headers)
        || header_value(headers, "origin").is_some_and(|s| s.starts_with("https://"))
}

pub(super) fn guard_csrf(app: &App, headers: &HeaderMap, active: bool) -> ApiResult<()> {
    let deny = || ApiError::forbidden("CSRF check failed");
    if header_value(headers, "sec-fetch-site") == Some("cross-site") {
        return Err(deny());
    }
    if let Some(origin) = header_value(headers, "origin") {
        let host = header_value(headers, "host").ok_or_else(deny)?;
        let scheme = if https_endpoint(headers) {
            "https"
        } else {
            "http"
        };
        if !origin.eq_ignore_ascii_case(&format!("{scheme}://{host}")) {
            return Err(deny());
        }
        return Ok(());
    }
    if active && let Some(token) = cookie(headers, "layercove_session") {
        let sent = header_value(headers, "x-xsrf-token")
            .or_else(|| header_value(headers, "x-csrf-token"))
            .ok_or_else(deny)?;
        if !bool::from(csrf(app, token)?.as_bytes().ct_eq(sent.as_bytes())) {
            return Err(deny());
        }
    }
    Ok(())
}

pub(crate) fn set_cookie(
    res: &mut Response,
    name: &str,
    value: &str,
    age: i64,
    path: &str,
    secure: bool,
) -> ApiResult<()> {
    let http_only = if name == "XSRF-TOKEN" {
        ""
    } else {
        "; HttpOnly"
    };
    let secure = if secure { "; Secure" } else { "" };
    let cookie =
        format!("{name}={value}; Max-Age={age}; Path={path}; SameSite=Lax{http_only}{secure}");
    res.headers_mut().append(
        header::SET_COOKIE,
        cookie
            .parse()
            .map_err(|_| ApiError::internal("Invalid session cookie"))?,
    );
    Ok(())
}

fn encode(app: &App, claims: &Value) -> ApiResult<String> {
    let key = EncodingKey::from_secret(app.jwt_secret.as_bytes())
        .map_err(|_| ApiError::internal("Invalid signing key"))?;
    jsonwebtoken::encode(&Header::new(Algorithm::HS256), claims, &key)
        .map_err(|_| ApiError::internal("Session signing failed"))
}

const MEDIA: &str = "layercove-media";
const KEY_MEDIA: &str = "layercove-api-key-media";

pub(super) fn decode(app: &App, token: &str, media: bool) -> ApiResult<Value> {
    let key = DecodingKey::from_secret(app.jwt_secret.as_bytes())
        .map_err(|_| ApiError::internal("Invalid signing key"))?;
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 0;
    validation.validate_nbf = true;
    validation.set_required_spec_claims(&["sub", "exp"]);
    if media {
        validation.set_audience(&[MEDIA, KEY_MEDIA])
    }
    let claims = jsonwebtoken::decode::<Value>(token, &key, &validation)
        .map_err(|_| invalid_credentials())?
        .claims;
    let now = Utc::now().timestamp();
    if claims["exp"].as_i64().is_none_or(|t| t <= now)
        || claims["sub"].as_str().is_none_or(str::is_empty)
        || (media && !matches!(claims["aud"].as_str(), Some(MEDIA | KEY_MEDIA)))
        || (!media && claims.get("aud").is_some())
    {
        return Err(invalid_credentials());
    }
    if claims["aud"] != KEY_MEDIA
        && (claims["jti"].as_str().is_none_or(str::is_empty)
            || claims["iat"].as_i64().is_none_or(|t| t > now))
    {
        return Err(invalid_credentials());
    }
    Ok(claims)
}

pub(super) async fn check_revocation(app: &App, jti: &str) -> ApiResult<()> {
    if app
        .db
        .one(
            "auth_ephemeral_tokens",
            json!({"token_type":"revoked_jti","token":jti}),
        )
        .await?
        .is_some()
    {
        return Err(invalid_credentials());
    }
    Ok(())
}

async fn from_claims(app: &App, claims: &Value) -> ApiResult<Actor> {
    check_revocation(app, claims["jti"].as_str().ok_or_else(invalid_credentials)?).await?;
    let user = app
        .db
        .one("users", json!({"username":claims["sub"]}))
        .await?
        .ok_or_else(invalid_credentials)?;
    if (claims["aud"] == MEDIA || claims.get("uid").is_some()) && claims["uid"] != user["id"] {
        return Err(invalid_credentials());
    }
    for boundary in ["created_at", "password_changed_at"] {
        if user[boundary].is_null() {
            continue;
        }
        let changed = datetime(&user[boundary])?;
        let stale = if let Some(issued) = claims["iat_us"].as_i64() {
            issued < changed.timestamp_micros()
        } else {
            claims["iat"]
                .as_i64()
                .is_none_or(|issued| issued < changed.timestamp())
        };
        if stale {
            return Err(invalid_credentials());
        }
    }
    account(&user, &user_groups(app, id(&user)?).await?)
}

pub(super) async fn session_actor(app: &App, token: &str) -> ApiResult<Actor> {
    from_claims(app, &decode(app, token, false)?).await
}

pub(super) async fn media_actor(app: &App, token: &str) -> ApiResult<Actor> {
    let claims = decode(app, token, true)?;
    if claims["aud"] == KEY_MEDIA {
        let key_id = claims["sub"]
            .as_str()
            .and_then(|v| v.parse::<i64>().ok())
            .ok_or_else(invalid_credentials)?;
        let key = app
            .db
            .one("api_keys", json!({"id":key_id}))
            .await?
            .ok_or_else(invalid_credentials)?;
        if claims["key_fingerprint"] != fingerprint(&key)? {
            return Err(invalid_credentials());
        }
        return keys::actor(app, &key).await;
    }
    from_claims(app, &claims).await
}

pub(crate) fn fingerprint(key: &Value) -> ApiResult<String> {
    Ok(hex::encode(Sha256::digest(
        required(key, "key_hash")?.as_bytes(),
    )))
}

async fn media_token(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    if !actor.auth_enabled {
        return Ok(Json(json!({"token":null})));
    }
    let mut exp = (Utc::now() + Duration::hours(1)).timestamp();
    let claims = if let Some(kid) = actor.api_key_id {
        let key = app.db.get("api_keys", kid).await?;
        if !key["expires_at"].is_null() {
            exp = exp.min(datetime(&key["expires_at"])?.timestamp())
        }
        json!({"sub":kid.to_string(),"aud":KEY_MEDIA,"key_fingerprint":fingerprint(&key)?,"exp":exp})
    } else {
        let session = decode(
            &app,
            session_token(&headers).ok_or_else(invalid_credentials)?,
            false,
        )?;
        exp = exp.min(session["exp"].as_i64().ok_or_else(invalid_credentials)?);
        json!({"sub":actor.username,"uid":actor.user_id,"aud":MEDIA,"jti":session["jti"],"iat":session["iat"],"iat_us":session["iat_us"],"exp":exp})
    };
    Ok(Json(json!({"token":encode(&app,&claims)?})))
}

pub async fn login_response(app: &App, user: &Value, headers: &HeaderMap) -> ApiResult<Response> {
    complete_login(app, user, headers, false).await
}

pub async fn oidc_login_response(
    app: &App,
    user: &Value,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    complete_login(app, user, headers, true).await
}

async fn complete_login(
    app: &App,
    user: &Value,
    headers: &HeaderMap,
    oidc: bool,
) -> ApiResult<Response> {
    let uid = id(user)?;
    // Keep factor selection and issuance in the same serialized snapshot.
    // Enabling a second factor concurrently cannot split the two operations.
    let mut tx = app.db.begin().await?;
    recheck(&mut tx, user).await?;
    let totp = tx
        .one("user_totp", json!({"user_id":uid,"is_enabled":true}))
        .await?
        .is_some();
    let email = (oidc || !user["email"].is_null())
        && enabled(tx.setting(&format!("user_{uid}_email_2fa_enabled")).await?);
    if !totp && !email {
        return issue(app, tx, user, https(headers), true).await;
    }
    let mut methods = vec![];
    if totp {
        methods.push("totp")
    }
    if email {
        methods.push("email")
    }
    if totp {
        methods.push("backup")
    }
    let challenge = random_token();
    let pre_auth = random_token();
    tx.insert(
        "auth_ephemeral_tokens",
        json!({
            "token_type":"pre_auth","token":pre_auth,"challenge_id":challenge,
            "username":user["username"],"expires_at":Utc::now()+Duration::minutes(5)
        }),
    )
    .await?;
    tx.commit().await?;
    let profile = if oidc {
        user_response(app, user).await?
    } else {
        Value::Null
    };
    let mut response=Json(json!({"requires_2fa":true,"two_fa_methods":methods,"pre_auth_token":pre_auth,"access_token":null,"token_type":"bearer","user":profile})).into_response();
    set_cookie(
        &mut response,
        "2fa_challenge",
        &challenge,
        300,
        "/api/v1/auth/2fa",
        https(headers),
    )?;
    Ok(response)
}

async fn recheck(tx: &mut Tx, user: &Value) -> ApiResult<()> {
    let current = tx.get("users", id(user)?).await?;
    if current["is_active"] != true
        || [
            "username",
            "password_hash",
            "password_changed_at",
            "auth_source",
        ]
        .iter()
        .any(|k| current[*k] != user[*k])
    {
        return Err(invalid_credentials());
    }
    Ok(())
}

pub async fn verified_login_response(
    app: &App,
    user: &Value,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    let secure = https(headers)
        || app
            .db
            .setting("external_url")
            .await?
            .is_some_and(|v| v.starts_with("https://"));
    let mut tx = app.db.begin().await?;
    recheck(&mut tx, user).await?;
    issue(app, tx, user, secure, false).await
}

async fn issue(
    app: &App,
    mut tx: Tx,
    user: &Value,
    secure: bool,
    login: bool,
) -> ApiResult<Response> {
    let hours = tx
        .setting("session_max_hours")
        .await?
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|h| *h > 0)
        .unwrap_or(24)
        .min(720);
    let issued = Utc::now();
    let claims = json!({"uid":id(user)?,"sub":user["username"],"jti":hex::encode(rand::random::<[u8;16]>()),"iat":issued.timestamp(),"iat_us":issued.timestamp_micros(),"exp":(issued+Duration::hours(hours)).timestamp()});
    let token = encode(app, &claims)?;
    tx.commit().await?;
    let mut body =
        json!({"access_token":token,"token_type":"bearer","user":user_response(app,user).await?});
    if login {
        body["requires_2fa"] = json!(false);
        body["two_fa_methods"] = json!([]);
        body["pre_auth_token"] = Value::Null;
    }
    let mut response = Json(body).into_response();
    set_cookie(
        &mut response,
        "layercove_session",
        &token,
        hours * 3600,
        "/",
        secure,
    )?;
    set_cookie(
        &mut response,
        "XSRF-TOKEN",
        &csrf(app, &token)?,
        hours * 3600,
        "/",
        secure,
    )?;
    Ok(response)
}

async fn me(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    if let Some(kid) = actor.api_key_id {
        let key = app.db.get("api_keys", kid).await?;
        let is_kiosk = is_kiosk(&app, &key).await?;
        let permissions: BTreeSet<_> = actor.permissions.iter().collect();
        return Ok(Json(json!({
            "id":0,"username":format!("api-key:{}",required(&key,"key_prefix")?),
            "email":null,"role":"user","is_active":true,"is_admin":false,
            "auth_source":"api_key","is_kiosk":is_kiosk,
            "groups":[],"permissions":permissions,"created_at":key["created_at"]
        })));
    }
    let user = app
        .db
        .get("users", actor.user_id.ok_or_else(invalid_credentials)?)
        .await?;
    Ok(Json(user_response(&app, &user).await?))
}

pub(super) async fn revoke(tx: &mut Tx, app: &App, headers: &HeaderMap) -> ApiResult<()> {
    if let Some(token) = session_token(headers)
        && let Ok(claims) = decode(app, token, false)
        && let Some(exp) = claims["exp"]
            .as_i64()
            .and_then(|t| DateTime::from_timestamp(t, 0))
    {
        tx.upsert(
            "auth_ephemeral_tokens",
            json!({"token":claims["jti"]}),
            json!({"token_type":"revoked_jti","username":claims["sub"],"expires_at":exp}),
        )
        .await?;
    }
    Ok(())
}

async fn logout(Extension(app): Extension<App>, headers: HeaderMap) -> ApiResult<Response> {
    let mut tx = app.db.begin().await?;
    revoke(&mut tx, &app, &headers).await?;
    tx.commit().await?;
    let mut response = Json(json!({"message":"Logged out successfully"})).into_response();
    for key in ["layercove_session", "XSRF-TOKEN"] {
        set_cookie(&mut response, key, "", 0, "/", https(&headers))?;
    }
    Ok(response)
}

async fn encryption_status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:update")?;
    let mut legacy = json!({});
    let mut encrypted = json!({});
    let mut broken = false;
    for (table, column) in [("oidc_providers", "client_secret"), ("user_totp", "secret")] {
        let rows = app.db.list(table).await?;
        let mut count = 0;
        for row in &rows {
            if let Some(secret) = row[column].as_str().filter(|v| v.starts_with("fernet:")) {
                count += 1;
                broken |= app.decrypt(secret).is_err();
            }
        }
        encrypted[table] = json!(count);
        legacy[table] = json!(rows.len() - count);
    }
    let configured = !app.encryption_key.is_empty();
    let source = if !configured {
        "none"
    } else if ["LAYERCOVE_SECRET_ENCRYPTION_KEY", "MFA_ENCRYPTION_KEY"]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        "env"
    } else {
        "file"
    };
    Ok(Json(
        json!({"key_configured":configured,"key_source":source,"legacy_plaintext_rows":legacy,"encrypted_rows":encrypted,"decryption_broken":broken,"migration_error_count":0}),
    ))
}
