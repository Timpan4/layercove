use super::*;
use credentials::{client_ip, complexity, invalidate_challenges, random_token, reserve};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::Mailbox,
    transport::smtp::authentication::Credentials,
};
use std::time::Duration as StdDuration;

pub(super) fn routes(r: &mut Router) {
    r.get("/auth/smtp", read);
    r.post("/auth/smtp", save);
    r.post("/auth/smtp/test", test);
    r.get("/auth/advanced-auth/status", status);
    r.post("/auth/advanced-auth/enable", enable);
    r.post("/auth/advanced-auth/disable", disable);
    r.post("/auth/forgot-password", forgot);
    r.post("/auth/forgot-password/confirm", confirm);
    r.post("/auth/reset-password", admin_reset);
}

const SETTINGS: &[&str] = &[
    "smtp_host",
    "smtp_port",
    "smtp_username",
    "smtp_password",
    "smtp_security",
    "smtp_auth_enabled",
    "smtp_from_email",
    "smtp_from_name",
    "smtp_use_tls",
];

async fn login_url(app: &App) -> ApiResult<String> {
    let base = app
        .db
        .setting("external_url")
        .await?
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("APP_URL").ok())
        .unwrap_or_else(|| "http://localhost:5173".into());
    Ok(format!("{}/login", base.trim_end_matches('/')))
}

async fn template(
    app: &App,
    event: &str,
    subject: &str,
    body: &str,
    vars: &[(&str, &str)],
) -> ApiResult<(String, String)> {
    let template = app
        .db
        .one("notification_templates", json!({"event_type":event}))
        .await?
        .unwrap_or(Value::Null);
    let render = |text: &str| {
        vars.iter().fold(text.to_owned(), |out, (key, value)| {
            out.replace(&format!("{{{key}}}"), value)
        })
    };
    Ok((
        render(template["title_template"].as_str().unwrap_or(subject)),
        render(template["body_template"].as_str().unwrap_or(body)),
    ))
}

pub(super) async fn welcome(
    app: &App,
    username: &str,
    recipient: &str,
    password: &str,
) -> ApiResult<()> {
    let url = login_url(app).await?;
    let (subject,body)=template(app,"user_created","Welcome to {app_name}",
        "Welcome, {username}.\n\nSign in at {login_url}\nUsername: {username}\nTemporary password: {password}\n\nChange your password after signing in.",
        &[("app_name","LayerCove"),("login_url",&url),("password",password),("username",username)]).await?;
    send_email(app, recipient, &subject, &body).await
}

async fn config(app: &App) -> ApiResult<Option<Value>> {
    let mut row = json!({});
    for &key in SETTINGS {
        row[key] = json!(app.db.setting(key).await?);
    }
    if ["smtp_host", "smtp_port", "smtp_from_email"]
        .iter()
        .any(|k| row[*k].as_str().is_none_or(str::is_empty))
    {
        return Ok(None);
    }
    let port = row["smtp_port"]
        .as_str()
        .and_then(|v| v.parse::<u16>().ok())
        .ok_or_else(|| ApiError::bad("Invalid SMTP port"))?;
    row["smtp_port"] = json!(port);
    row["smtp_auth_enabled"] = json!(
        row["smtp_auth_enabled"]
            .as_str()
            .is_none_or(|v| v.eq_ignore_ascii_case("true"))
    );
    if row["smtp_security"].is_null() {
        row["smtp_security"] = json!(if row["smtp_use_tls"] == "false" {
            "ssl"
        } else {
            "starttls"
        });
    }
    if row["smtp_from_name"].is_null() {
        row["smtp_from_name"] = json!("BamBuddy");
    }
    row["smtp_use_tls"] = Value::Null;
    Ok(Some(row))
}

fn smtp_error() -> ApiError {
    ApiError::unavailable("Failed to send email")
}

pub async fn send_email(app: &App, recipient: &str, subject: &str, body: &str) -> ApiResult<()> {
    let cfg = config(app)
        .await?
        .ok_or_else(|| ApiError::unavailable("Email service is not configured"))?;
    let host = required(&cfg, "smtp_host")?;
    let port = cfg["smtp_port"]
        .as_u64()
        .and_then(|i| u16::try_from(i).ok())
        .ok_or_else(smtp_error)?;
    let address = required(&cfg, "smtp_from_email")?
        .parse()
        .map_err(|_| smtp_error())?;
    let sender = Mailbox::new(cfg["smtp_from_name"].as_str().map(str::to_owned), address);
    let to = recipient.parse().map_err(|_| smtp_error())?;
    let message = Message::builder()
        .from(sender)
        .to(to)
        .subject(subject)
        .body(body.to_owned())
        .map_err(|_| smtp_error())?;
    type Transport = AsyncSmtpTransport<Tokio1Executor>;
    let mut builder = match cfg["smtp_security"].as_str() {
        Some("ssl") => Transport::relay(host).map_err(|_| smtp_error())?,
        Some("starttls") => Transport::starttls_relay(host).map_err(|_| smtp_error())?,
        Some("none") => Transport::builder_dangerous(host),
        _ => return Err(ApiError::bad("Invalid SMTP security")),
    }
    .port(port)
    .timeout(Some(StdDuration::from_secs(10)));
    if cfg["smtp_auth_enabled"] == true
        && let Some(secret) = cfg["smtp_password"].as_str().filter(|s| !s.is_empty())
    {
        let password = if secret.starts_with("fernet:") {
            app.decrypt(secret)?
        } else {
            secret.to_owned()
        };
        builder = builder.credentials(Credentials::new(
            required(&cfg, "smtp_username")?.into(),
            password,
        ));
    }
    let transport = builder.build();
    tokio::time::timeout(StdDuration::from_secs(20), transport.send(message))
        .await
        .map_err(|_| smtp_error())?
        .map_err(|_| smtp_error())?;
    Ok(())
}

async fn read(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:read")?;
    let Some(mut out) = config(&app).await? else {
        return Ok(Json(Value::Null));
    };
    out["smtp_password"] = Value::Null;
    Ok(Json(out))
}

async fn save(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:update")?;
    let host = bounded(&input, "smtp_host", 255)?;
    let port = input["smtp_port"]
        .as_u64()
        .filter(|p| (1..=65535).contains(p))
        .ok_or_else(|| ApiError::invalid("Invalid SMTP port"))?;
    let from = bounded(&input, "smtp_from_email", 254)?;
    let security = input["smtp_security"]
        .as_str()
        .unwrap_or(if input["smtp_use_tls"] == false {
            "ssl"
        } else {
            "starttls"
        });
    if !matches!(security, "starttls" | "ssl" | "none") {
        return Err(ApiError::invalid("Invalid SMTP security"));
    }
    let mut tx = app.db.begin().await?;
    for (key, value) in [
        ("smtp_host", host),
        ("smtp_from_email", from),
        ("smtp_security", security),
        (
            "smtp_auth_enabled",
            if input["smtp_auth_enabled"] == false {
                "false"
            } else {
                "true"
            },
        ),
        (
            "smtp_from_name",
            input["smtp_from_name"].as_str().unwrap_or("BamBuddy"),
        ),
    ] {
        tx.set_setting(key, value).await?;
    }
    tx.set_setting("smtp_port", &port.to_string()).await?;
    if let Some(username) = input["smtp_username"].as_str().filter(|s| !s.is_empty()) {
        tx.set_setting("smtp_username", username).await?;
    }
    if let Some(password) = input["smtp_password"].as_str().filter(|s| !s.is_empty()) {
        tx.set_setting("smtp_password", &app.encrypt(password)?)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"message":"SMTP settings saved successfully"})))
}

async fn test(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    actor.require("settings:update")?;
    let recipient = bounded(&input, "test_recipient", 254)?;
    if config(&app).await?.is_none() {
        return Ok(Json(
            json!({"success":false,"message":"SMTP settings not configured. Save SMTP settings first."}),
        ));
    }
    let success = send_email(
        &app,
        recipient,
        "LayerCove SMTP Test",
        "Your SMTP settings are working correctly.",
    )
    .await
    .is_ok();
    Ok(Json(
        json!({"success":success,"message":if success{"Test email sent successfully"}else{"Failed to send test email"}}),
    ))
}

async fn status(Extension(app): Extension<App>) -> ApiResult<Json<Value>> {
    let provider = app
        .db
        .one(
            "oidc_providers",
            json!({"is_autologin":true,"is_enabled":true}),
        )
        .await?;
    let advanced = enabled(app.db.setting("advanced_auth_enabled").await?);
    let local = sessions::local_enabled(&app).await?;
    let smtp = config(&app).await?.is_some();
    Ok(Json(
        json!({"advanced_auth_enabled":advanced,"smtp_configured":smtp,"local_login_enabled":local,"autologin_provider_id":provider.map(|row|row["id"].clone())}),
    ))
}

async fn enable(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    sessions::require_admin(&actor)?;
    if config(&app).await?.is_none() {
        return Err(ApiError::bad(
            "SMTP settings must be configured before enabling advanced authentication",
        ));
    }
    app.db.set_setting("advanced_auth_enabled", "true").await?;
    Ok(Json(
        json!({"message":"Advanced authentication enabled successfully","advanced_auth_enabled":true}),
    ))
}

async fn disable(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    sessions::require_admin(&actor)?;
    app.db.set_setting("advanced_auth_enabled", "false").await?;
    Ok(Json(
        json!({"message":"Advanced authentication disabled successfully","advanced_auth_enabled":false}),
    ))
}

async fn check_reset(app: &App) -> ApiResult<()> {
    if !enabled(app.db.setting("advanced_auth_enabled").await?) {
        return Err(ApiError::bad("Advanced authentication is not enabled"));
    }
    if config(app).await?.is_none() {
        return Err(ApiError::internal("Email service is not configured"));
    }
    Ok(())
}

async fn send_reset(app: &App, user: &Value) -> ApiResult<()> {
    let username = required(user, "username")?;
    let address = required(user, "email")?;
    let token = random_token();
    let reset_url = format!("{}#reset_token={token}", login_url(app).await?);
    let (subject,body)=template(app,"password_reset_link","LayerCove password reset",
        "Hello {username},\n\nUse this link within one hour to reset your password:\n{reset_url}\n\nIf you did not request this change, you can ignore this message.",
        &[("app_name","LayerCove"),("reset_url",&reset_url),("username",username)]).await?;
    let mut tx = app.db.begin().await?;
    let live = tx.get("users", id(user)?).await?;
    if live["email"] != address
        || live["username"] != username
        || live["auth_source"] != "local"
        || live["is_active"] != true
    {
        return Err(invalid_credentials());
    }
    tx.delete_where(
        "auth_ephemeral_tokens",
        json!({"token_type":"password_reset","username":username}),
    )
    .await?;
    tx.insert("auth_ephemeral_tokens",json!({"token_type":"password_reset","username":username,"token":token,"expires_at":Utc::now()+Duration::hours(1)})).await?;
    tx.commit().await?;
    let result = send_email(app, address, &subject, &body).await;
    if result.is_err() {
        app.db
            .delete_where(
                "auth_ephemeral_tokens",
                json!({"token_type":"password_reset","token":token}),
            )
            .await?;
    }
    result
}

async fn forgot(
    Extension(app): Extension<App>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    let email = bounded(&input, "email", 254)?.to_lowercase();
    if !sessions::local_enabled(&app).await? {
        return Err(ApiError::forbidden(
            "Local login is disabled. Use SSO instead.",
        ));
    }
    check_reset(&app).await?;
    let ip = client_ip(&headers);
    let identifier = if email.chars().count() > 150 {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(email.as_bytes()))
    } else {
        email.clone()
    };
    reserve(
        &app,
        &[
            (&identifier, "password_reset_send", 3),
            (&ip, "password_reset_ip", 10),
        ],
    )
    .await?;
    // Return the same result and avoid waiting for SMTP regardless of whether an account exists.
    if let Some(user) = app.db.list("users").await?.into_iter().find(|u| {
        u["auth_source"] == "local"
            && u["is_active"] == true
            && u["email"]
                .as_str()
                .is_some_and(|s| s.to_lowercase() == email)
    }) {
        tokio::spawn(async move {
            if send_reset(&app, &user).await.is_err() {
                tracing::warn!("Could not deliver password reset");
            }
        });
    }
    Ok(Json(
        json!({"message":"If the email address is associated with an account, a password reset email has been sent."}),
    ))
}

async fn admin_reset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    sessions::require_admin(&actor)?;
    check_reset(&app).await?;
    let uid = input["user_id"]
        .as_i64()
        .ok_or_else(|| ApiError::invalid("Invalid user ID"))?;
    let user = app.db.get("users", uid).await?;
    if user["auth_source"] != "local" {
        return Err(ApiError::bad("Cannot reset password for LDAP/OIDC users"));
    }
    let email = user["email"]
        .as_str()
        .ok_or_else(|| ApiError::bad("User does not have an email address configured"))?;
    send_reset(&app, &user).await?;
    Ok(Json(
        json!({"message":format!("Password reset link sent to {email}")}),
    ))
}

async fn confirm(
    Extension(app): Extension<App>,
    Json(data): Json<Value>,
) -> ApiResult<Json<Value>> {
    let token = bounded(&data, "token", 128)?;
    let password = bounded(&data, "new_password", 256)?;
    complexity(password, 8)?;
    let invalid = || ApiError::bad("Invalid or expired password reset token");
    let filter = json!({"token_type":"password_reset","token":token});
    let row = app
        .db
        .one("auth_ephemeral_tokens", filter.clone())
        .await?
        .ok_or_else(invalid)?;
    if datetime(&row["expires_at"])? <= Utc::now() {
        return Err(invalid());
    }
    let hash = hash_password(password).await?;
    let mut tx = app.db.begin().await?;
    if tx.delete_where("auth_ephemeral_tokens", filter).await? != 1
        || datetime(&row["expires_at"])? <= Utc::now()
    {
        return Err(invalid());
    }
    let username = required(&row, "username")?;
    let user = tx
        .one(
            "users",
            json!({"username":username,"is_active":true,"auth_source":"local"}),
        )
        .await?
        .ok_or_else(invalid)?;
    tx.update(
        "users",
        id(&user)?,
        json!({"password_hash":hash,"password_changed_at":now()}),
    )
    .await?;
    invalidate_challenges(&mut tx, username).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"message":"Password has been reset successfully."}),
    ))
}
