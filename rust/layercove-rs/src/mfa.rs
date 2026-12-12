//! Interactive MFA and OIDC. Challenges, limits and consumed factors live in
//! the shared database, including when a login changes replicas mid-flow.
mod email;
mod oidc;
mod providers;
mod totp;

use axum::{
    Extension, Json,
    body::Bytes,
    extract::Path,
    http::{HeaderMap, header},
    response::Response,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

use crate::{Actor, ApiError, ApiResult, App, Tx, auth, id, now};

const TOKENS: &str = "auth_ephemeral_tokens";
const EVENTS: &str = "auth_rate_limit_events";
const INVALID_PRE_AUTH: &str = "Invalid or expired pre-auth token";
const INACTIVE: &str = "User not found or inactive";

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/auth/2fa/status", status);
    r.post("/auth/2fa/totp/setup", totp::setup);
    r.post("/auth/2fa/totp/enable", totp::enable);
    r.post("/auth/2fa/totp/disable", totp::disable);
    r.post("/auth/2fa/totp/regenerate-backup-codes", totp::regenerate);
    r.post("/auth/2fa/email/enable", email::enable);
    r.post("/auth/2fa/email/enable/confirm", email::confirm);
    r.post("/auth/2fa/email/disable", email::disable);
    r.post("/auth/2fa/email/send", email::send);
    r.post("/auth/2fa/verify", verify);
    r.delete("/auth/2fa/admin/{user_id}", reset);
    r.get("/auth/oidc/providers", providers::public);
    r.get("/auth/oidc/providers/all", providers::all);
    r.post("/auth/oidc/providers", providers::create);
    r.put("/auth/oidc/providers/{provider_id}", providers::update);
    r.delete("/auth/oidc/providers/{provider_id}", providers::delete);
    r.get("/auth/oidc/providers/{provider_id}/icon", providers::icon);
    r.delete(
        "/auth/oidc/providers/{provider_id}/icon",
        providers::delete_icon,
    );
    r.post(
        "/auth/oidc/providers/{provider_id}/icon/refresh",
        providers::refresh_icon,
    );
    r.get("/auth/oidc/authorize/{provider_id}", oidc::authorize);
    r.get("/auth/oidc/callback", oidc::callback);
    r.post("/auth/oidc/exchange", oidc::exchange);
    r.get("/auth/oidc/links", oidc::links);
    r.delete("/auth/oidc/links/{provider_id}", oidc::remove_link);
}

fn optional_body(bytes: &Bytes) -> ApiResult<Value> {
    if bytes.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .filter(|v| v.is_object() || v.is_null())
        .ok_or_else(|| ApiError::invalid("Expected a JSON object"))
}

fn text<'a>(input: &'a Value, key: &str, max: usize) -> ApiResult<&'a str> {
    input[key]
        .as_str()
        .filter(|s| s.chars().count() <= max)
        .ok_or_else(|| ApiError::invalid(format!("Invalid {key}")))
}

fn token() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

// Existing SQLite rows may be naive UTC with a space as the date separator.
fn timestamp(value: &Value) -> Option<DateTime<Utc>> {
    let s = value.as_str()?;
    s.parse().ok().or_else(|| {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f")
            .or_else(|_| s.parse())
            .ok()
            .map(|dt| dt.and_utc())
    })
}

fn live(row: &Value) -> bool {
    timestamp(&row["expires_at"]).is_some_and(|expiry| expiry > Utc::now())
}

fn interactive_id(actor: &Actor) -> ApiResult<i64> {
    actor
        .user_id
        .filter(|_| actor.api_key_id.is_none())
        .ok_or_else(|| ApiError::unauthorized("Could not validate credentials"))
}

fn email_setting(uid: i64) -> String {
    format!("user_{uid}_email_2fa_enabled")
}

struct Account {
    user: Value,
    uid: i64,
    name: String,
    challenge: Option<Value>,
}

impl Account {
    fn new(user: Value, challenge: Option<Value>) -> ApiResult<Self> {
        if user["is_active"] != true {
            return Err(ApiError::unauthorized(INACTIVE));
        }
        let uid = id(&user)?;
        let name = text(&user, "username", 150)?.to_owned();
        Ok(Self {
            user,
            uid,
            name,
            challenge,
        })
    }

    async fn current(app: &App, actor: &Actor) -> ApiResult<Self> {
        Self::new(app.db.get("users", interactive_id(actor)?).await?, None)
    }

    async fn pending(app: &App, headers: &HeaderMap, input: &Value) -> ApiResult<Self> {
        let token = text(input, "pre_auth_token", 128)?;
        let challenge = app
            .db
            .one(TOKENS, json!({"token_type":"pre_auth","token":token}))
            .await?
            .filter(live)
            .ok_or_else(|| ApiError::unauthorized(INVALID_PRE_AUTH))?;
        let cookie = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|s| s.to_str().ok())
            .flat_map(|s| s.split(';'))
            .find_map(|s| s.trim().strip_prefix("2fa_challenge="));
        if let Some(expected) = challenge["challenge_id"].as_str()
            && !cookie.is_some_and(|s| bool::from(expected.as_bytes().ct_eq(s.as_bytes())))
        {
            return Err(ApiError::unauthorized(INVALID_PRE_AUTH));
        }
        let user = app
            .db
            .one("users", json!({"username":challenge["username"]}))
            .await?
            .ok_or_else(|| ApiError::unauthorized(INACTIVE))?;
        Self::new(user, Some(challenge))
    }

    // Hashing and SMTP run outside the write transaction. Revalidate the
    // account and any browser-bound challenge before applying their results.
    async fn lock(&self, app: &App) -> ApiResult<Tx> {
        let mut tx = app.db.begin().await?;
        let user = tx.get("users", self.uid).await?;
        if user["is_active"] != true
            || [
                "username",
                "password_changed_at",
                "email",
                "password_hash",
                "auth_source",
            ]
            .iter()
            .any(|key| user[*key] != self.user[*key])
        {
            return Err(ApiError::unauthorized(INACTIVE));
        }
        if let Some(challenge) = &self.challenge {
            let current = tx
                .one(
                    TOKENS,
                    json!({"token_type":"pre_auth","token":challenge["token"]}),
                )
                .await?;
            if !live(challenge) || current.as_ref() != Some(challenge) {
                return Err(ApiError::unauthorized(INVALID_PRE_AUTH));
            }
        }
        Ok(tx)
    }

    fn events(&self, kind: &str) -> Value {
        json!({"username":self.name.to_lowercase(),"event_type":kind})
    }

    async fn check_limit(&self, tx: &mut Tx, kind: &str) -> ApiResult<()> {
        let (window, limit, detail) = if kind == "email_send" {
            (
                10,
                3,
                "Too many OTP email requests. Please wait 10 minutes.",
            )
        } else {
            (15, 5, "Too many failed attempts. Please try again later.")
        };
        let cutoff = Utc::now() - Duration::minutes(window);
        let mut recent = 0;
        for row in tx.find(EVENTS, self.events(kind)).await? {
            if timestamp(&row["occurred_at"]).is_some_and(|t| t <= cutoff) {
                tx.delete(EVENTS, id(&row)?).await?;
            } else {
                recent += 1;
            }
        }
        if recent >= limit {
            return Err(ApiError::new(429, detail));
        }
        Ok(())
    }

    async fn attempt(&self, app: &App) -> ApiResult<Tx> {
        let mut tx = self.lock(app).await?;
        self.check_limit(&mut tx, "2fa_attempt").await?;
        Ok(tx)
    }

    async fn record(&self, tx: &mut Tx, kind: &str) -> ApiResult<i64> {
        let mut fields = self.events(kind);
        fields["occurred_at"] = json!(now());
        id(&tx.insert(EVENTS, fields).await?)
    }

    async fn reject<T>(&self, mut tx: Tx, error: ApiError) -> ApiResult<T> {
        self.record(&mut tx, "2fa_attempt").await?;
        tx.commit().await?;
        Err(error)
    }

    async fn clear(&self, tx: &mut Tx) -> ApiResult<()> {
        tx.delete_where(EVENTS, self.events("2fa_attempt")).await?;
        Ok(())
    }
}

async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    let uid = interactive_id(&actor)?;
    let row = app
        .db
        .one("user_totp", json!({"user_id":uid}))
        .await?
        .unwrap_or(Value::Null);
    let email = app.db.setting(&email_setting(uid)).await?;
    Ok(Json(json!({
        "totp_enabled":row["is_enabled"]==true,
        "email_otp_enabled":email.as_deref()==Some("true"),
        "backup_codes_remaining":totp::hashes(&row)?.len()
    })))
}

async fn verify(
    Extension(app): Extension<App>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> ApiResult<Response> {
    let method = match input.get("method") {
        None => "totp",
        Some(Value::String(s)) if matches!(s.as_str(), "totp" | "email" | "backup") => s,
        _ => return Err(ApiError::invalid("Invalid 2FA method")),
    };
    let code = text(&input, "code", 8)?.trim().to_ascii_uppercase();
    if !(6..=8).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(ApiError::invalid(
            "Code must be 6–8 alphanumeric characters",
        ));
    }
    let account = Account::pending(&app, &headers, &input).await?;
    let mut tx = if method == "email" {
        email::verify(&app, &account, &code).await?
    } else {
        totp::verify(&app, &account, &code, method == "backup").await?
    };
    // The factor and challenge become unusable at the same commit.
    tx.delete(
        TOKENS,
        id(account
            .challenge
            .as_ref()
            .ok_or_else(|| ApiError::unauthorized(INVALID_PRE_AUTH))?)?,
    )
    .await?;
    account.clear(&mut tx).await?;
    tx.commit().await?;
    auth::verified_login_response(&app, &account.user, &headers).await
}

async fn reset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
    bytes: Bytes,
) -> ApiResult<Json<Value>> {
    actor.require("users:update")?;
    let input = optional_body(&bytes)?;
    let password = if input["admin_password"].is_null() {
        None
    } else {
        Some(text(&input, "admin_password", 256)?)
    };
    let mut tx = if actor.auth_enabled {
        let admin = Account::current(&app, &actor).await?;
        if let Some(hash) = admin.user["password_hash"].as_str() {
            let required = || ApiError::unauthorized("Admin password required");
            let supplied = password
                .filter(|value| !value.is_empty())
                .ok_or_else(required)?;
            if !auth::verify_password(supplied, hash).await? {
                return Err(required());
            }
        }
        admin.lock(&app).await?
    } else {
        app.db.begin().await?
    };
    tx.delete_where("user_totp", json!({"user_id":uid})).await?;
    tx.set_setting(&email_setting(uid), "false").await?;
    tx.update_where(
        "user_otp_codes",
        json!({"user_id":uid}),
        json!({"used":true}),
    )
    .await?;
    if let Some(user) = tx.one("users", json!({"id":uid})).await? {
        tx.update("users", uid, json!({"password_changed_at":now()}))
            .await?;
        for kind in ["pre_auth", "email_otp_setup", "oidc_exchange", "totp_setup"] {
            tx.delete_where(
                TOKENS,
                json!({"username":user["username"],"token_type":kind}),
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(json!({"message":"2FA disabled for user"})))
}
