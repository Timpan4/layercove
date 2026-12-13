use super::*;
use credentials::random_token;
use rand::distr::{Alphanumeric, SampleString};

pub(super) fn routes(r: &mut Router) {
    r.post("/auth/ws-token", ws_token);
    for base in ["/auth/tokens", "/auth/long-lived-tokens"] {
        r.get(base, list);
        r.post(base, create);
        r.get(&format!("{base}/all"), list_all);
        r.delete(&format!("{base}/{{token_id}}"), revoke);
    }
}

async fn insert(
    app: &App,
    kind: &str,
    expires: DateTime<Utc>,
    username: Option<&str>,
    nonce: Option<&str>,
    api_key_id: Option<i64>,
) -> ApiResult<String> {
    let raw = random_token();
    let mut tx = app.db.begin().await?;
    if rand::random::<u8>() == 0 {
        credentials::prune(&mut tx).await?;
    }
    let fingerprint = if let Some(kid) = api_key_id {
        Some(sessions::fingerprint(&tx.get("api_keys", kid).await?)?)
    } else {
        None
    };
    tx.insert(
        "auth_ephemeral_tokens",
        json!({
            "token_type":kind,"token":raw,"username":username,"nonce":nonce,
            "challenge_id":fingerprint,"expires_at":expires
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(raw)
}

pub async fn slicer_download_token(app: &App, resource: &str, id: i64) -> ApiResult<String> {
    insert(
        app,
        "slicer_download",
        Utc::now() + Duration::minutes(5),
        None,
        Some(&format!("{resource}:{id}")),
        None,
    )
    .await
}

pub async fn consume_slicer_download(
    app: &App,
    resource: &str,
    id: i64,
    token: &str,
) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let filter =
        json!({"token":token,"token_type":"slicer_download","nonce":format!("{resource}:{id}")});
    let row = tx
        .one("auth_ephemeral_tokens", filter.clone())
        .await?
        .ok_or_else(invalid_credentials)?;
    if datetime(&row["expires_at"])? <= Utc::now()
        || tx.delete_where("auth_ephemeral_tokens", filter).await? != 1
    {
        return Err(invalid_credentials());
    }
    tx.commit().await
}

pub async fn camera_stream_token(app: &App, actor: &Actor) -> ApiResult<String> {
    actor.require("camera:view")?;
    if !actor.auth_enabled && actor.api_key_id.is_none() {
        // The anonymous stream does not need a credential. Never let a token
        // acquired before setup remain usable after authentication is enabled.
        return Ok(random_token());
    }
    let owner = actor
        .api_key_id
        .map_or_else(|| "user".to_owned(), |id| format!("api_key:{id}"));
    let uid = actor.user_id.map(|i| i.to_string());
    insert(
        app,
        "camera_stream",
        Utc::now() + Duration::hours(1),
        Some(&owner),
        uid.as_deref(),
        actor.api_key_id,
    )
    .await
}

async fn ws_token(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    actor.require("websocket:connect")?;
    let mut expires = Utc::now() + Duration::hours(1);
    let binding = if let Some(kid) = actor.api_key_id {
        format!("api_key:{kid}")
    } else if actor.auth_enabled {
        let session = sessions::decode(
            &app,
            session_token(&headers).ok_or_else(invalid_credentials)?,
            false,
        )?;
        let exp = session["exp"]
            .as_i64()
            .and_then(|t| DateTime::from_timestamp(t, 0))
            .ok_or_else(invalid_credentials)?;
        expires = expires.min(exp);
        format!(
            "session:{}",
            session["jti"].as_str().ok_or_else(invalid_credentials)?
        )
    } else {
        return Ok(Json(json!({"token":random_token()})));
    };
    let token = insert(
        &app,
        "websocket",
        expires,
        actor.username.as_deref(),
        Some(&binding),
        actor.api_key_id,
    )
    .await?;
    Ok(Json(json!({"token":token})))
}

async fn ephemeral(app: &App, token: &str, kind: &str) -> ApiResult<Value> {
    let row = app
        .db
        .one(
            "auth_ephemeral_tokens",
            json!({"token":token,"token_type":kind}),
        )
        .await?
        .ok_or_else(invalid_credentials)?;
    if datetime(&row["expires_at"])? <= Utc::now() {
        return Err(invalid_credentials());
    }
    Ok(row)
}

fn key_binding(value: &Value) -> Option<i64> {
    value.as_str()?.strip_prefix("api_key:")?.parse().ok()
}

// SQLite can reuse a deleted key's numeric ID. New tokens pin its hash,
// while deletion also clears legacy tokens that only reference an ID.
async fn bound_key(app: &App, row: &Value, kid: i64) -> ApiResult<Actor> {
    let key = app
        .db
        .one("api_keys", json!({"id":kid}))
        .await?
        .ok_or_else(invalid_credentials)?;
    if !row["challenge_id"].is_null() && row["challenge_id"] != sessions::fingerprint(&key)? {
        return Err(invalid_credentials());
    }
    keys::actor(app, &key).await
}

pub(super) async fn clear_key(tx: &mut Tx, kid: i64) -> ApiResult<()> {
    let binding = format!("api_key:{kid}");
    tx.delete_where(
        "auth_ephemeral_tokens",
        json!({"token_type":"camera_stream","username":binding}),
    )
    .await?;
    tx.delete_where(
        "auth_ephemeral_tokens",
        json!({"token_type":"websocket","nonce":binding}),
    )
    .await?;
    Ok(())
}

pub(super) async fn websocket_actor(app: &App, token: &str) -> ApiResult<Actor> {
    let row = ephemeral(app, token, "websocket").await?;
    let actor = if let Some(kid) = key_binding(&row["nonce"]) {
        bound_key(app, &row, kid).await?
    } else {
        let jti = row["nonce"]
            .as_str()
            .and_then(|v| v.strip_prefix("session:"))
            .filter(|v| !v.is_empty())
            .ok_or_else(invalid_credentials)?;
        sessions::check_revocation(app, jti).await?;
        let name = row["username"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(invalid_credentials)?;
        let user = app
            .db
            .one("users", json!({"username":name}))
            .await?
            .ok_or_else(invalid_credentials)?;
        account(&user, &user_groups(app, id(&user)?).await?)?
    };
    actor.require("websocket:connect")?;
    Ok(actor)
}

async fn camera_user(app: &App, uid: i64) -> ApiResult<Actor> {
    let user = app
        .db
        .one("users", json!({"id":uid}))
        .await?
        .ok_or_else(invalid_credentials)?;
    let mut actor = account(&user, &user_groups(app, uid).await?)?;
    actor.require("camera:view")?;
    actor.is_admin = false;
    actor.permissions = HashSet::from(["camera:view".to_owned()]);
    Ok(actor)
}

pub(super) async fn camera_actor(app: &App, token: &str, long_lived: bool) -> ApiResult<Actor> {
    if token.starts_with("bblt_") {
        if !long_lived {
            return Err(invalid_credentials());
        }
        return long_lived_actor(app, token).await;
    }
    let row = ephemeral(app, token, "camera_stream").await?;
    if let Some(kid) = key_binding(&row["username"]) {
        let actor = bound_key(app, &row, kid).await?;
        actor.require("camera:view")?;
        return Ok(actor);
    }
    if row["username"] != "user" {
        return Err(invalid_credentials());
    }
    if let Some(uid) = row["nonce"].as_str().and_then(|v| v.parse().ok()) {
        return camera_user(app, uid).await;
    }
    // Older camera tokens carry only the literal "user", with no user ID.
    let mut actor = anonymous(true);
    actor.permissions.insert("camera:view".into());
    Ok(actor)
}

async fn long_lived_actor(app: &App, token: &str) -> ApiResult<Actor> {
    let (prefix, _) = token
        .strip_prefix("bblt_")
        .and_then(|s| s.split_once('_'))
        .filter(|(p, _)| p.len() == 8 && token.len() <= 128)
        .ok_or_else(invalid_credentials)?;
    let rows = app
        .db
        .find(
            "long_lived_tokens",
            json!({"lookup_prefix":prefix,"scope":"camera_stream","revoked_at":null}),
        )
        .await?;
    for row in rows {
        if datetime(&row["expires_at"])? <= Utc::now()
            || !verify_password(token, required(&row, "secret_hash")?).await?
        {
            continue;
        }
        let uid = row["user_id"].as_i64().ok_or_else(invalid_credentials)?;
        let actor = camera_user(app, uid).await?;
        if row["last_used_at"].is_null()
            || datetime(&row["last_used_at"])? + Duration::minutes(1) <= Utc::now()
        {
            let changed = app
                .db
                .update_where(
                    "long_lived_tokens",
                    json!({"id":id(&row)?,"revoked_at":null}),
                    json!({"last_used_at":now()}),
                )
                .await?;
            if changed != 1 {
                return Err(invalid_credentials());
            }
        }
        return Ok(actor);
    }
    Err(invalid_credentials())
}

fn interactive(actor: &Actor) -> ApiResult<i64> {
    actor.require("camera:view")?;
    actor
        .user_id
        .filter(|_| actor.auth_enabled && actor.api_key_id.is_none())
        .ok_or_else(|| {
            ApiError::forbidden("Long-lived tokens require authentication to be enabled")
        })
}

fn present(row: &Value, token: Option<&str>) -> Value {
    let mut result = fields(
        row,
        &[
            "id",
            "user_id",
            "name",
            "scope",
            "lookup_prefix",
            "created_at",
            "expires_at",
            "last_used_at",
        ],
    );
    result["token"] = json!(token);
    result
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let uid = interactive(&actor)?;
    let name = input["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= 100)
        .ok_or_else(|| ApiError::bad("name is required and must be 100 chars or fewer"))?;
    let days = input["expires_in_days"]
        .as_i64()
        .filter(|d| (1..=365).contains(d))
        .ok_or_else(|| ApiError::bad("expires_in_days must be a positive integer (max 365)"))?;
    if input.get("scope").is_some_and(|s| s != "camera_stream") {
        return Err(ApiError::bad("unsupported scope"));
    }
    let prefix = hex::encode(rand::random::<[u8; 4]>());
    let raw = format!(
        "bblt_{prefix}_{}",
        Alphanumeric.sample_string(&mut rand::rng(), 32)
    );
    let hash = hash_password(&raw).await?;
    let record=app.db.insert("long_lived_tokens",json!({"user_id":uid,"name":name,"lookup_prefix":prefix,"secret_hash":hash,"scope":"camera_stream","expires_at":Utc::now()+Duration::days(days)})).await?;
    Ok((StatusCode::CREATED, Json(present(&record, Some(&raw)))))
}

#[derive(Deserialize)]
struct Filter {
    user_id: Option<i64>,
}

async fn records(app: &App, uid: Option<i64>) -> ApiResult<Json<Vec<Value>>> {
    let mut filter = json!({"revoked_at":null});
    if let Some(uid) = uid {
        filter["user_id"] = json!(uid);
    }
    let mut rows = app.db.find("long_lived_tokens", filter).await?;
    rows.sort_by(|a, b| b["created_at"].as_str().cmp(&a["created_at"].as_str()));
    Ok(Json(rows.iter().map(|row| present(row, None)).collect()))
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> ApiResult<Json<Vec<Value>>> {
    let uid = interactive(&actor)?;
    if filter.user_id.is_some_and(|target| target != uid) {
        actor.admin()?;
    }
    records(&app, Some(filter.user_id.unwrap_or(uid))).await
}

async fn list_all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Value>>> {
    interactive(&actor)?;
    actor.admin()?;
    records(&app, None).await
}

async fn revoke(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
) -> ApiResult<StatusCode> {
    let uid = interactive(&actor)?;
    let row = app.db.get("long_lived_tokens", tid).await?;
    if row["user_id"] != uid {
        actor.admin()?;
    }
    if app
        .db
        .update_where(
            "long_lived_tokens",
            json!({"id":tid,"revoked_at":null}),
            json!({"revoked_at":now()}),
        )
        .await?
        != 1
    {
        return Err(ApiError::not_found("Token not found or already revoked"));
    }
    Ok(StatusCode::NO_CONTENT)
}
