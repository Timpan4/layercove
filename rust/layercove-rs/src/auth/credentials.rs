use super::*;
use openssl::{hash::MessageDigest, pkcs5::pbkdf2_hmac};
use tokio::sync::Semaphore;

const ROUNDS: u32 = 29_000; // Passlib's pbkdf2_sha256 work factor.
static HASH_WORKERS: Semaphore = Semaphore::const_new(8);
static HASH_ADMISSION: Semaphore = Semaphore::const_new(64);

pub(super) fn random_token() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

// Passlib uses the modular crypt format and adapted base64 (no padding,
// '.' instead of '+'). Do not substitute the similarly named PHC format.
fn ab64(input: &[u8]) -> String {
    STANDARD_NO_PAD.encode(input).replace('+', ".")
}

async fn derive(password: &str, salt: Vec<u8>, rounds: u32) -> ApiResult<[u8; 32]> {
    if password.len() > 1024 {
        return Err(ApiError::invalid("Password too long"));
    }
    // Bound both the CPU workers and the requests allowed to wait for one.
    let admitted = HASH_ADMISSION
        .try_acquire()
        .map_err(|_| ApiError::unavailable("Authentication busy"))?;
    let permit = HASH_WORKERS
        .acquire()
        .await
        .map_err(|_| ApiError::unavailable("Authentication shutting down"))?;
    let password = password.to_owned();
    tokio::task::spawn_blocking(move || {
        let _permits = (admitted, permit);
        // OpenSSL stays fast in unoptimized builds. A generic Rust
        // implementation is compiled with this crate and dominated the tests.
        let mut key = [0; 32];
        pbkdf2_hmac(
            password.as_bytes(),
            &salt,
            rounds as usize,
            MessageDigest::sha256(),
            &mut key,
        )
        .map(|()| key)
    })
    .await
    .map_err(|_| ApiError::internal("Password processing failed"))?
    .map_err(|_| ApiError::internal("Password processing failed"))
}

pub async fn hash_password(password: &str) -> ApiResult<String> {
    let salt = rand::random::<[u8; 16]>();
    let hash = derive(password, salt.to_vec(), ROUNDS).await?;
    Ok(format!(
        "$pbkdf2-sha256${ROUNDS}${}${}",
        ab64(&salt),
        ab64(&hash)
    ))
}

pub async fn verify_password(password: &str, password_hash: &str) -> ApiResult<bool> {
    let mut fields = password_hash.split('$');
    let (Some(""), Some("pbkdf2-sha256"), Some(rounds), Some(salt), Some(hash), None) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        return Ok(false);
    };
    let Some(rounds) = rounds
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=2_000_000).contains(n))
    else {
        return Ok(false);
    };
    let Ok(salt) = STANDARD_NO_PAD.decode(salt.replace('.', "+")) else {
        return Ok(false);
    };
    let actual = derive(password, salt, rounds).await?;
    Ok(bool::from(ab64(&actual).as_bytes().ct_eq(hash.as_bytes())))
}

pub(super) fn complexity(password: &str, minimum: usize) -> ApiResult<()> {
    let problem = if password.chars().count() < minimum {
        "Password must contain at least 8 characters"
    } else if !password.chars().any(|c| c.is_ascii_uppercase()) {
        "Password must contain at least one uppercase letter"
    } else if !password.chars().any(|c| c.is_ascii_lowercase()) {
        "Password must contain at least one lowercase letter"
    } else if !password.chars().any(|c| c.is_ascii_digit()) {
        "Password must contain at least one digit"
    } else if password.chars().all(|c| c.is_ascii_alphanumeric()) {
        "Password must contain at least one special character"
    } else {
        return Ok(());
    };
    Err(ApiError::invalid(problem))
}

pub(super) fn local_override() -> bool {
    std::env::var("LAYERCOVE_LOCAL_LOGIN")
        .or_else(|_| std::env::var("BAMBUDDY_LOCAL_LOGIN"))
        .is_ok_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
}

pub(super) fn trusted_peer(headers: &HeaderMap) -> bool {
    let Some(peer) = header_value(headers, "x-layercove-peer-ip") else {
        return false;
    };
    std::env::var("TRUSTED_PROXY_IPS").is_ok_and(|s| s.split(',').any(|ip| ip.trim() == peer))
}

pub(super) fn client_ip(headers: &HeaderMap) -> String {
    let peer = header_value(headers, "x-layercove-peer-ip").unwrap_or("unknown");
    if trusted_peer(headers)
        && let Some(chain) = header_value(headers, "x-forwarded-for")
    {
        let trusted = std::env::var("TRUSTED_PROXY_IPS").unwrap_or_default();
        for ip in chain.split(',').rev().map(str::trim) {
            if !trusted.split(',').any(|v| v.trim() == ip)
                && let Ok(addr) = ip.parse::<std::net::IpAddr>()
            {
                return addr.to_string();
            }
        }
    }
    peer.to_owned()
}

// Reserve a slot before expensive verification, so replicas cannot all pass
// the same count check. Successful logins clear the matching buckets.
pub(super) async fn reserve(app: &App, buckets: &[(&str, &str, usize)]) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    // The relational adapter supports equality predicates. Amortize cleanup
    // across admissions rather than scanning other users' history on each one.
    if rand::random::<u8>() == 0 {
        prune(&mut tx).await?;
    }
    let cutoff = Utc::now() - Duration::minutes(15);
    for &(username, event_type, limit) in buckets {
        let filter = json!({"username":username,"event_type":event_type});
        let mut count = 0;
        for row in tx.find("auth_rate_limit_events", filter.clone()).await? {
            if datetime(&row["occurred_at"])? <= cutoff {
                tx.delete("auth_rate_limit_events", id(&row)?).await?;
            } else {
                count += 1;
            }
        }
        if count >= limit {
            return Err(ApiError::new(
                429,
                "Too many attempts. Please try again later.",
            ));
        }
        let mut record = filter;
        record["occurred_at"] = json!(now());
        tx.insert("auth_rate_limit_events", record).await?;
    }
    tx.commit().await
}

pub(super) async fn prune(tx: &mut Tx) -> ApiResult<()> {
    let now = Utc::now();
    for (table, column, cutoff) in [
        ("auth_ephemeral_tokens", "expires_at", now),
        (
            "auth_rate_limit_events",
            "occurred_at",
            now - Duration::minutes(15),
        ),
    ] {
        for row in tx.list(table).await? {
            if datetime(&row[column]).is_ok_and(|at| at <= cutoff) {
                tx.delete(table, id(&row)?).await?;
            }
        }
    }
    Ok(())
}

pub(super) async fn clear(tx: &mut Tx, buckets: &[(&str, &str, usize)]) -> ApiResult<()> {
    for &(username, event_type, _) in buckets {
        tx.delete_where(
            "auth_rate_limit_events",
            json!({"username":username,"event_type":event_type}),
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn invalidate_challenges(tx: &mut Tx, username: &str) -> ApiResult<()> {
    for kind in [
        "pre_auth",
        "password_reset",
        "oidc_exchange",
        "websocket",
        "email_otp_setup",
        "totp_setup",
    ] {
        tx.delete_where(
            "auth_ephemeral_tokens",
            json!({"username":username,"token_type":kind}),
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn setup_waiting_for_a_hash_worker_does_not_block_writes() {
    use tokio::time::{Duration, timeout};
    let server = crate::testing::Server::start().await;
    let workers = HASH_WORKERS.acquire_many(8).await.unwrap();
    let request = server
        .client
        .post(server.url("/api/v1/auth/setup"))
        .json(&json!({
            "auth_enabled":true,"admin_username":"Owner","admin_password":"Demo-123a"
        }));
    let response = tokio::spawn(request.send());
    timeout(Duration::from_secs(5), async {
        while HASH_ADMISSION.available_permits() == 64 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    timeout(
        Duration::from_secs(2),
        server.app.db.set_setting("auth_enabled", "true"),
    )
    .await
    .expect("unrelated writer blocked during password hashing")
    .unwrap();
    drop(workers);
    assert_eq!(response.await.unwrap().unwrap().status(), 403);
    assert!(server.app.db.list("users").await.unwrap().is_empty());
}
