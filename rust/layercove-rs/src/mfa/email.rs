use axum::{Extension, Json, http::HeaderMap};
use chrono::{Duration, Utc};
use rand::Rng;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Account, EVENTS, TOKENS, email_setting, live, text, token};
use crate::{Actor, ApiError, ApiResult, App, Tx, auth, id, now};

const CODES: &str = "user_otp_codes";
const SETUP: &str = "email_otp_setup";
const INVALID_SETUP: &str = "Invalid or expired setup token";
const NO_OTP: &str = "No valid OTP code found. Request a new one.";

pub(super) async fn enable(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    deliver(&app, Account::current(&app, &actor).await?).await
}

pub(super) async fn send(
    Extension(app): Extension<App>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    deliver(&app, Account::pending(&app, &headers, &input).await?).await
}

async fn enabled(tx: &mut Tx, uid: i64) -> ApiResult<bool> {
    Ok(tx
        .setting(&email_setting(uid))
        .await?
        .is_some_and(|s| s.eq_ignore_ascii_case("true")))
}

async fn deliver(app: &App, mut account: Account) -> ApiResult<Json<Value>> {
    let login = account.challenge.is_some();
    let mut tx = account.lock(app).await?;
    account.check_limit(&mut tx, "email_send").await?;
    let email = account.user["email"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ApiError::bad(if login {
                "User has no email address configured"
            } else {
                "You must have an email address configured to enable email OTP 2FA"
            })
        })?;
    if login && !enabled(&mut tx, account.uid).await? {
        return Err(ApiError::bad("Email OTP is not enabled for this user"));
    }
    for key in ["smtp_host", "smtp_port", "smtp_from_email"] {
        if tx.setting(key).await?.is_none_or(|value| value.is_empty()) {
            return Err(ApiError::internal("Email service is not configured"));
        }
    }
    // Reserve the send and rotate the challenge before releasing the lock.
    // Failed delivery gives the caller their original token and quota back.
    let next = token();
    let event = account.record(&mut tx, "email_send").await?;
    let old = account.challenge.take();
    if let Some(challenge) = &old {
        account.challenge = Some(
            tx.update(TOKENS, id(challenge)?, json!({"token":next}))
                .await?,
        );
    }
    tx.commit().await?;
    let code = format!("{:06}", rand::rng().random_range(0..1_000_000));
    let (subject, body) = if login {
        (
            "Your Bambuddy verification code",
            format!(
                "Your Bambuddy login code is: {code}\n\nThis code expires in 10 minutes and can only be used once."
            ),
        )
    } else {
        (
            "Verify your Bambuddy email address for 2FA",
            format!(
                "Your Bambuddy email 2FA setup code is: {code}\n\nEnter this code to confirm email-based two-factor authentication.\nThe code expires in 10 minutes."
            ),
        )
    };
    let delivery = async {
        let hash = auth::hash_password(&code).await?;
        auth::send_email(app, email, subject, &body)
            .await
            .map_err(|_| {
                ApiError::internal(if login {
                    "Failed to send OTP email"
                } else {
                    "Failed to send verification email"
                })
            })?;
        Ok::<_, ApiError>(hash)
    }
    .await;
    let hash = match delivery {
        Ok(hash) => hash,
        Err(err) => {
            let mut tx = app.db.begin().await?;
            tx.delete_where(
                EVENTS,
                json!({
                    "id":event,"event_type":"email_send","username":account.name.to_lowercase()
                }),
            )
            .await?;
            if let Some(challenge) = old {
                tx.update_where(
                    TOKENS,
                    json!({"token_type":"pre_auth","token":next}),
                    json!({"token":challenge["token"]}),
                )
                .await?;
            }
            tx.commit().await?;
            return Err(err);
        }
    };
    let mut tx = account.lock(app).await?;
    let expires = Utc::now() + Duration::minutes(10);
    let response = if let Some(challenge) = &account.challenge {
        if !enabled(&mut tx, account.uid).await? {
            return Err(ApiError::bad("Email OTP is not enabled for this user"));
        }
        tx.update_where(
            CODES,
            json!({"user_id":account.uid,"used":false}),
            json!({"used":true}),
        )
        .await?;
        tx.insert(
            CODES,
            json!({
                "user_id":account.uid,"code_hash":hash,
                "used":false,"attempts":0,"expires_at":expires
            }),
        )
        .await?;
        tx.update(
            TOKENS,
            id(challenge)?,
            json!({"expires_at":Utc::now()+Duration::minutes(5)}),
        )
        .await?;
        json!({"message":"Code sent to your email address","pre_auth_token":next})
    } else {
        tx.delete_where(TOKENS, json!({"token_type":SETUP,"username":account.name}))
            .await?;
        tx.insert(TOKENS,json!({
            "token_type":SETUP,"username":account.name,"nonce":hash,"token":next,
            "challenge_id":hex::encode(Sha256::digest(email)),"expires_at":expires,"created_at":now()
        })).await?;
        json!({"message":"Verification code sent to your email address","setup_token":next})
    };
    tx.commit().await?;
    Ok(Json(response))
}

pub(super) async fn confirm(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    let token = text(&input, "setup_token", 128)?;
    let code = text(&input, "code", 6)?;
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::invalid(
            "Email OTP setup code must be exactly 6 digits",
        ));
    }
    let account = Account::current(&app, &actor).await?;
    let mut tx = account.attempt(&app).await?;
    let filter = json!({"token":token,"token_type":SETUP,"username":account.name});
    let row = tx
        .one(TOKENS, filter.clone())
        .await?
        .filter(live)
        .ok_or_else(|| ApiError::bad(INVALID_SETUP))?;
    // Pre-port setup tokens have no email binding.
    if let Some(binding) = row["challenge_id"].as_str()
        && !account.user["email"]
            .as_str()
            .is_some_and(|email| hex::encode(Sha256::digest(email)) == binding)
    {
        return Err(ApiError::bad(INVALID_SETUP));
    }
    tx.commit().await?;
    let correct = auth::verify_password(code, text(&row, "nonce", 128)?).await?;
    let mut tx = account.attempt(&app).await?;
    if !live(&row) || tx.one(TOKENS, filter).await?.as_ref() != Some(&row) {
        return Err(ApiError::bad(INVALID_SETUP));
    }
    if !correct {
        return account
            .reject(tx, ApiError::bad("Invalid verification code"))
            .await;
    }
    tx.delete(TOKENS, id(&row)?).await?;
    tx.set_setting(&email_setting(account.uid), "true").await?;
    account.clear(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"Email OTP 2FA enabled"})))
}

pub(super) async fn disable(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    let password = text(&input, "password", 256)?;
    let account = Account::current(&app, &actor).await?;
    let mut tx = account.attempt(&app).await?;
    if let Some(hash) = account.user["password_hash"].as_str() {
        tx.commit().await?;
        let verified = auth::verify_password(password, hash).await?;
        tx = account.attempt(&app).await?;
        if !verified {
            return account
                .reject(tx, ApiError::unauthorized("Invalid password"))
                .await;
        }
    }
    tx.set_setting(&email_setting(account.uid), "false").await?;
    tx.update_where(
        CODES,
        json!({"user_id":account.uid,"used":false}),
        json!({"used":true}),
    )
    .await?;
    tx.delete_where(TOKENS, json!({"token_type":SETUP,"username":account.name}))
        .await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"Email OTP 2FA disabled"})))
}

pub(super) async fn verify(app: &App, account: &Account, code: &str) -> ApiResult<Tx> {
    let mut tx = account.attempt(app).await?;
    let latest = tx
        .find(CODES, json!({"user_id":account.uid,"used":false}))
        .await?
        .into_iter()
        .filter(live)
        .max_by_key(|r| (super::timestamp(&r["created_at"]), r["id"].as_i64()));
    let Some(row) = latest else {
        return account.reject(tx, ApiError::unauthorized(NO_OTP)).await;
    };
    if !enabled(&mut tx, account.uid).await? {
        return account.reject(tx, ApiError::unauthorized(NO_OTP)).await;
    }
    tx.commit().await?;
    let correct = auth::verify_password(code, text(&row, "code_hash", 255)?).await?;
    let mut tx = account.attempt(app).await?;
    let code_id = id(&row)?;
    let current = tx
        .one(
            CODES,
            json!({"id":code_id,"user_id":account.uid,"used":false,"code_hash":row["code_hash"]}),
        )
        .await?;
    let Some(current) = current.filter(live) else {
        return account.reject(tx, ApiError::unauthorized(NO_OTP)).await;
    };
    let attempts = current["attempts"]
        .as_u64()
        .ok_or_else(|| ApiError::internal("Invalid OTP attempts"))?;
    if attempts >= 5 {
        tx.update(CODES, code_id, json!({"used":true})).await?;
        return account
            .reject(
                tx,
                ApiError::unauthorized("OTP code has been invalidated after too many attempts"),
            )
            .await;
    }
    if !correct {
        tx.update(CODES, code_id, json!({"attempts":attempts+1}))
            .await?;
        return account
            .reject(tx, ApiError::unauthorized("Invalid OTP code"))
            .await;
    }
    tx.update(CODES, code_id, json!({"used":true})).await?;
    Ok(tx)
}
