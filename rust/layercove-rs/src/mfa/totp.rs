use axum::{Extension, Json, body::Bytes};
use chrono::Utc;
use rand::Rng;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use totp_rs::{Builder, Secret};

use super::{Account, TOKENS, live, optional_body, text, token};
use crate::{Actor, ApiError, ApiResult, App, Tx, auth, id};

const ISSUER: &str = "Bambuddy";
const TABLE: &str = "user_totp";
const NO_SECRET: &str = "TOTP secret unavailable";
static QR_WORKERS: Semaphore = Semaphore::const_new(4);

pub(super) fn hashes(row: &Value) -> ApiResult<Vec<String>> {
    match row["backup_codes_json"].as_str() {
        None | Some("") => Ok(Vec::new()),
        Some(s) => {
            serde_json::from_str(s).map_err(|_| ApiError::internal("Backup codes unavailable"))
        }
    }
}

async fn backup_codes() -> ApiResult<(Vec<String>, String)> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut codes = Vec::with_capacity(10);
    let mut hashes = Vec::with_capacity(10);
    for _ in 0..10 {
        let code: String = (0..8)
            .map(|_| char::from(ALPHABET[rand::rng().random_range(0..ALPHABET.len())]))
            .collect();
        hashes.push(auth::hash_password(&code).await?);
        codes.push(code);
    }
    Ok((codes, serde_json::to_string(&hashes)?))
}

async fn backup_match(record: &Value, code: &str) -> ApiResult<Option<String>> {
    if code.len() != 8 {
        return Ok(None);
    }
    let mut matched = None;
    // Check the whole set regardless of the position of a match.
    for hash in hashes(record)? {
        if auth::verify_password(code, &hash).await? && matched.is_none() {
            matched = Some(hash);
        }
    }
    Ok(matched)
}

fn counter(app: &App, row: &Value, code: &str) -> ApiResult<Option<u64>> {
    let missing = || ApiError::internal(NO_SECRET);
    let secret = app
        .decrypt(row["secret"].as_str().ok_or_else(missing)?)
        .map_err(|_| missing())?;
    let key = Secret::try_from_base32(secret).map_err(|_| missing())?;
    // Older PyOTP installations may have issued keys shorter than the
    // recommended 20 bytes. Never generate short keys for new enrollments.
    if key.as_bytes().is_empty() {
        return Err(missing());
    }
    let totp = Builder::new().with_secret(key).build_noncompliant();
    let seconds = u64::try_from(Utc::now().timestamp()).map_err(|_| missing())?;
    let step = totp.check(code, seconds);
    if let (Some(new), Some(last)) = (step, row["last_totp_counter"].as_u64())
        && new <= last
    {
        return Err(ApiError::bad("TOTP code already used"));
    }
    Ok(step)
}

pub(super) async fn setup(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    bytes: Bytes,
) -> ApiResult<Json<Value>> {
    let account = Account::current(&app, &actor).await?;
    if !actor.auth_enabled {
        return Err(ApiError::bad("Authentication is not enabled"));
    }
    let body = optional_body(&bytes)?;
    let code = if body["code"].is_null() {
        ""
    } else {
        text(&body, "code", 8)?
    };
    let mut tx = account.lock(&app).await?;
    let filter = json!({"user_id":account.uid});
    let existing = tx.one(TABLE, filter.clone()).await?;
    if let Some(record) = existing.as_ref().filter(|r| r["is_enabled"] == true) {
        account.check_limit(&mut tx, "2fa_attempt").await?;
        if counter(&app, record, code)?.is_none() {
            return account
                .reject(
                    tx,
                    ApiError::bad("Current TOTP code required to replace an active authenticator"),
                )
                .await;
        }
    }
    tx.commit().await?;
    let name = account.name.clone();
    let permit = QR_WORKERS
        .try_acquire()
        .map_err(|_| ApiError::unavailable("Authentication busy"))?;
    let (secret, qr) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let totp = Builder::new()
            .with_secret(Secret::new_stack(rand::random()))
            .with_account_name(name)
            .with_issuer(Some(ISSUER))
            .build()?;
        Ok::<_, totp_rs::TotpError>((totp.secret().to_base32(), totp.to_qr_base64()?))
    })
    .await
    .map_err(|_| ApiError::internal("Failed to generate QR code"))?
    .map_err(|_| ApiError::internal("Failed to generate QR code"))?;
    let mut tx = account.lock(&app).await?;
    if tx.one(TABLE, filter.clone()).await? != existing {
        return Err(ApiError::bad("Authenticator changed. Please try again."));
    }
    let encrypted = app.encrypt(&secret)?;
    if existing.is_some_and(|r| r["is_enabled"] == true) {
        account.clear(&mut tx).await?;
        tx.delete_where(TOKENS, pending_filter(&account)).await?;
        // Fernet output is ASCII and exceeds the 128-character nonce column.
        let (first, rest) = encrypted.split_at(encrypted.len().min(128));
        tx.insert(
            TOKENS,
            json!({
                "username":account.name,"token_type":"totp_setup","token":token(),
                "nonce":first,"code_verifier":rest,
                "expires_at":Utc::now()+chrono::Duration::minutes(10)
            }),
        )
        .await?;
    } else {
        tx.upsert(
            TABLE,
            filter,
            json!({
                "secret":encrypted,"is_enabled":false,
                "last_totp_counter":null,"backup_codes_json":"[]"
            }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(
        json!({"secret":secret,"qr_code_b64":qr,"issuer":ISSUER}),
    ))
}

fn pending_filter(account: &Account) -> Value {
    json!({"username":account.name,"token_type":"totp_setup"})
}

// Recheck the snapshot after computing slow hashes without the DB write lock.
// A rotation, consumption or reset on a different replica invalidates it.
async fn unchanged(app: &App, account: &Account, snapshot: &Value) -> ApiResult<Tx> {
    let mut tx = account.attempt(app).await?;
    let current = tx.one(TABLE, json!({"user_id":account.uid})).await?;
    if current.as_ref() != Some(snapshot) {
        return Err(ApiError::bad("Authenticator changed. Please try again."));
    }
    Ok(tx)
}

pub(super) async fn enable(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    let code = text(&input, "code", 128)?.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::invalid("TOTP code must be exactly 6 digits"));
    }
    let account = Account::current(&app, &actor).await?;
    let mut tx = account.attempt(&app).await?;
    let record = tx
        .one(TABLE, json!({"user_id":account.uid}))
        .await?
        .ok_or_else(|| {
            ApiError::bad("TOTP setup not initiated. Call /auth/2fa/totp/setup first.")
        })?;
    let pending = if record["is_enabled"] == true {
        Some(
            tx.one(TOKENS, pending_filter(&account))
                .await?
                .filter(live)
                .ok_or_else(|| ApiError::bad("Start authenticator replacement first"))?,
        )
    } else {
        None
    };
    let candidate = if let Some(row) = &pending {
        json!({"secret":format!("{}{}",text(row,"nonce",128)?,text(row,"code_verifier",128)?)})
    } else {
        record.clone()
    };
    if counter(&app, &candidate, code)?.is_none() {
        return account.reject(tx, ApiError::bad("Invalid TOTP code")).await;
    }
    tx.commit().await?;
    let (plain, hashes) = backup_codes().await?;
    let mut tx = unchanged(&app, &account, &record).await?;
    // Initial enrollment proves possession but does not count as a login.
    let mut fields = json!({"is_enabled":true,"backup_codes_json":hashes});
    if let Some(snapshot) = pending {
        let current = tx.one(TOKENS, pending_filter(&account)).await?.filter(live);
        if current.as_ref() != Some(&snapshot) {
            return Err(ApiError::bad("Authenticator changed. Please try again."));
        }
        tx.delete(TOKENS, id(&snapshot)?).await?;
        fields["secret"] = candidate["secret"].clone();
        fields["last_totp_counter"] = Value::Null;
    }
    tx.update(TABLE, id(&record)?, fields).await?;
    account.clear(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"message":"TOTP enabled successfully. Store your backup codes in a safe place.","backup_codes":plain}),
    ))
}

pub(super) async fn disable(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    manage(&app, &actor, text(&input, "code", 128)?, false).await
}

pub(super) async fn regenerate(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<Json<Value>> {
    manage(&app, &actor, text(&input, "code", 128)?, true).await
}

async fn manage(app: &App, actor: &Actor, code: &str, regenerate: bool) -> ApiResult<Json<Value>> {
    let account = Account::current(app, actor).await?;
    let mut tx = account.attempt(app).await?;
    let record = tx
        .one(TABLE, json!({"user_id":account.uid}))
        .await?
        .filter(|r| r["is_enabled"] == true)
        .ok_or_else(|| ApiError::bad("TOTP is not enabled"))?;
    // A recovery code must work even when a legacy Fernet key is unavailable.
    let step = if code.len() == 8 {
        None
    } else {
        counter(app, &record, code)?
    };
    tx.commit().await?;
    if step.is_none() && backup_match(&record, code).await?.is_none() {
        let tx = account.attempt(app).await?;
        let detail = if regenerate {
            "Invalid TOTP or backup code"
        } else {
            "Invalid code"
        };
        return account.reject(tx, ApiError::bad(detail)).await;
    }
    if regenerate {
        let (plain, hashes) = backup_codes().await?;
        let mut tx = unchanged(app, &account, &record).await?;
        let mut fields = json!({"backup_codes_json":hashes});
        if let Some(step) = step {
            fields["last_totp_counter"] = json!(step)
        }
        tx.update(TABLE, id(&record)?, fields).await?;
        tx.commit().await?;
        Ok(Json(
            json!({"backup_codes":plain,"message":"Backup codes regenerated. Store them safely — they will not be shown again."}),
        ))
    } else {
        let mut tx = unchanged(app, &account, &record).await?;
        tx.delete_where(TOKENS, pending_filter(&account)).await?;
        tx.delete(TABLE, id(&record)?).await?;
        tx.commit().await?;
        Ok(Json(json!({"message":"TOTP disabled"})))
    }
}

pub(super) async fn verify(
    app: &App,
    account: &Account,
    code: &str,
    backup: bool,
) -> ApiResult<Tx> {
    let mut tx = account.attempt(app).await?;
    let filter = json!({"user_id":account.uid,"is_enabled":true});
    let Some(record) = tx.one(TABLE, filter.clone()).await? else {
        return account
            .reject(tx, ApiError::bad("TOTP is not enabled for this user"))
            .await;
    };
    if backup {
        tx.commit().await?;
        let matched = backup_match(&record, code).await?;
        tx = account.attempt(app).await?;
        let current = tx.one(TABLE, filter).await?.unwrap_or(Value::Null);
        let mut hashes = hashes(&current)?;
        let Some(index) = hashes
            .iter()
            .position(|hash| Some(hash) == matched.as_ref())
        else {
            return account
                .reject(tx, ApiError::unauthorized("Invalid backup code"))
                .await;
        };
        hashes.remove(index);
        tx.update(
            TABLE,
            id(&current)?,
            json!({"backup_codes_json":serde_json::to_string(&hashes)?}),
        )
        .await?;
    } else {
        let Some(step) = counter(app, &record, code)? else {
            return account
                .reject(tx, ApiError::unauthorized("Invalid TOTP code"))
                .await;
        };
        tx.update(TABLE, id(&record)?, json!({"last_totp_counter":step}))
            .await?;
    }
    Ok(tx)
}
