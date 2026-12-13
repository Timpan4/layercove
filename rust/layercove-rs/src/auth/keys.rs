use super::*;

pub(super) fn routes(r: &mut Router) {
    r.get("/api-keys", list);
    r.post("/api-keys", create);
    r.get("/api-keys/{key_id}", show);
    r.patch("/api-keys/{key_id}", update);
    r.delete("/api-keys/{key_id}", delete);
}

fn present(key: &Value) -> Value {
    let mut out = fields(
        key,
        &[
            "id",
            "name",
            "key_prefix",
            "user_id",
            "enabled",
            "printer_ids",
            "created_at",
            "last_used",
            "expires_at",
            "can_update_energy_cost",
        ],
    );
    for &(scope, _) in permissions::SCOPES {
        out[scope] = key[scope].clone()
    }
    out
}

fn printer_ids(value: &Value) -> ApiResult<Option<Vec<i64>>> {
    serde_json::from_value(value.clone())
        .map_err(|_| ApiError::invalid("printer_ids must be an array of printer IDs"))
}

fn changes(data: &Value, create: bool) -> ApiResult<Value> {
    let mut out = json!({});
    if create || !data["name"].is_null() {
        out["name"] = json!(bounded(data, "name", 100)?);
    }
    for scope in permissions::SCOPES
        .iter()
        .map(|(s, _)| *s)
        .chain(["can_update_energy_cost", "enabled"])
    {
        if create && scope == "enabled" {
            out[scope] = json!(true);
        } else if !data[scope].is_null() {
            out[scope] = json!(
                data[scope]
                    .as_bool()
                    .ok_or_else(|| ApiError::invalid(format!("Invalid {scope}")))?
            );
        } else if create {
            out[scope] = json!(!matches!(
                scope,
                "can_access_cloud" | "can_control_printer" | "can_update_energy_cost"
            ));
        }
    }
    if !data["printer_ids"].is_null() {
        out["printer_ids"] = json!(printer_ids(&data["printer_ids"])?);
    }
    if !data["expires_at"].is_null() {
        out["expires_at"] = json!(datetime(&data["expires_at"])?);
    }
    Ok(out)
}

fn from_key(key: &Value) -> ApiResult<Actor> {
    if key["enabled"] != true
        || (!key["expires_at"].is_null() && datetime(&key["expires_at"])? <= Utc::now())
    {
        return Err(invalid_credentials());
    }
    let mut actor = anonymous(true);
    actor.api_key_id = Some(id(key)?);
    actor.printer_ids = printer_ids(&key["printer_ids"])?;
    actor.user_id = key["user_id"].as_i64();
    for &(scope, perms) in permissions::SCOPES {
        if key[scope] == true && (scope != "can_access_cloud" || actor.user_id.is_some()) {
            actor
                .permissions
                .extend(perms.iter().map(|s| s.to_string()));
        }
    }
    Ok(actor)
}

pub(super) async fn actor(app: &App, key: &Value) -> ApiResult<Actor> {
    let actor = from_key(key)?;
    if let Some(uid) = actor.user_id
        && app
            .db
            .one("users", json!({"id":uid,"is_active":true}))
            .await?
            .is_none()
    {
        return Err(invalid_credentials());
    }
    Ok(actor)
}

pub(super) async fn by_id(app: &App, kid: i64) -> ApiResult<Actor> {
    let key = app
        .db
        .one("api_keys", json!({"id":kid}))
        .await?
        .ok_or_else(invalid_credentials)?;
    actor(app, &key).await
}

pub(super) async fn authenticate(app: &App, raw: &str) -> ApiResult<Actor> {
    if raw.len() < 8 || raw.len() > 256 || !raw.is_ascii() {
        return Err(invalid_credentials());
    }
    let prefix = &raw[..8];
    let mut candidates = app
        .db
        .find(
            "api_keys",
            json!({"key_prefix":format!("{prefix}..."),"enabled":true}),
        )
        .await?;
    if candidates.is_empty() {
        candidates = app
            .db
            .find("api_keys", json!({"key_prefix":prefix,"enabled":true}))
            .await?;
    }
    for key in candidates {
        if verify_password(raw, required(&key, "key_hash")?).await? {
            // A key can expire, change scopes, or be revoked while PBKDF2
            // is running. Record last use only for an accepted credential.
            let mut tx = app.db.begin().await?;
            let live = tx
                .one(
                    "api_keys",
                    json!({"id":id(&key)?,"key_hash":key["key_hash"]}),
                )
                .await?
                .ok_or_else(invalid_credentials)?;
            let actor = from_key(&live)?;
            if let Some(uid) = actor.user_id
                && tx
                    .one("users", json!({"id":uid,"is_active":true}))
                    .await?
                    .is_none()
            {
                return Err(invalid_credentials());
            }
            tx.update("api_keys", id(&live)?, json!({"last_used":now()}))
                .await?;
            tx.commit().await?;
            return Ok(actor);
        }
    }
    Err(ApiError::unauthorized("Invalid API key"))
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Value>>> {
    actor.require("api_keys:read")?;
    let mut keys = app.db.list("api_keys").await?;
    keys.sort_by(|a, b| b["created_at"].as_str().cmp(&a["created_at"].as_str()));
    Ok(Json(keys.iter().map(present).collect()))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(kid): Path<i64>,
) -> ApiResult<Json<Value>> {
    actor.require("api_keys:read")?;
    Ok(Json(present(&app.db.get("api_keys", kid).await?)))
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(data): Json<Value>,
) -> ApiResult<Json<Value>> {
    actor.require("api_keys:create")?;
    let mut row = changes(&data, true)?;
    if row["can_access_cloud"] == true && actor.user_id.is_none() {
        return Err(ApiError::bad(
            "can_access_cloud requires authentication to be enabled (per-user cloud tokens)",
        ));
    }
    row["user_id"] = json!(actor.user_id);
    let raw = generate(&mut row).await?;
    let mut out = present(&app.db.insert("api_keys", row).await?);
    out["key"] = json!(raw);
    Ok(Json(out))
}

async fn generate(row: &mut Value) -> ApiResult<String> {
    let raw = format!("bb_{}", credentials::random_token());
    row["key_prefix"] = json!(format!("{}...", &raw[..8]));
    row["key_hash"] = json!(hash_password(&raw).await?);
    Ok(raw)
}

/// Only credentials designated for a SpoolBuddy station with exactly the
/// two installer scopes can be installed from a kiosk link.
pub(crate) async fn is_kiosk(app: &App, key: &Value) -> ApiResult<bool> {
    if key["can_update_energy_cost"] == true
        || !permissions::SCOPES.iter().all(|&(scope, _)| {
            (key[scope] == true) == matches!(scope, "can_read_status" | "can_manage_inventory")
        })
    {
        return Ok(false);
    }
    if key["name"] == "spoolbuddy-kiosk" {
        return Ok(true);
    }
    let marker = json!({"key":format!("kiosk.key.{}",id(key)?)});
    let digest = sessions::fingerprint(key)?;
    Ok(app
        .db
        .one("app_metadata", marker)
        .await?
        .is_some_and(|row| row["value"] == digest))
}

/// Provision the local touchscreen without starting a web or printer worker.
/// The installer captures the only copy of the plaintext key on stdout.
pub async fn bootstrap_kiosk(app: &App, name: &str, force: bool) -> ApiResult<String> {
    let mut row = json!({"name": name, "enabled": true, "can_update_energy_cost": false});
    bounded(&row, "name", 100)?;
    for &(scope, _) in permissions::SCOPES {
        row[scope] = json!(matches!(scope, "can_read_status" | "can_manage_inventory"));
    }
    let raw = generate(&mut row).await?;
    let mut tx = app.db.begin().await?;
    let matches = tx.find("api_keys", json!({"name":name})).await?;
    match matches.as_slice() {
        [] => {}
        [old] if force => {
            // The installed station follows a deliberate local rotation.
            // Matching the fingerprint avoids reusing bindings after ID recycling.
            tx.update_where(
                "app_metadata",
                json!({"value":format!("spoolbuddy.key.{}",sessions::fingerprint(old)?)}),
                json!({"value":format!("spoolbuddy.key.{}",sessions::fingerprint(&row)?)}),
            )
            .await?;
            let kid = id(old)?;
            tokens::clear_key(&mut tx, kid).await?;
            tx.delete_where("app_metadata", json!({"key":format!("kiosk.key.{kid}")}))
                .await?;
            tx.delete("api_keys", kid).await?;
        }
        [_] => {
            return Err(ApiError::conflict(
                "Key already exists. Use --force to rotate it.",
            ));
        }
        _ => {
            return Err(ApiError::conflict(
                "Multiple keys share this name. Choose a unique name.",
            ));
        }
    }
    let key = tx.insert("api_keys", row).await?;
    tx.upsert(
        "app_metadata",
        json!({"key":format!("kiosk.key.{}",id(&key)?)}),
        json!({"value":sessions::fingerprint(&key)?}),
    )
    .await?;
    tx.set_setting("setup_completed", "true").await?;
    tx.commit().await?;
    Ok(raw)
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(kid): Path<i64>,
    Json(data): Json<Value>,
) -> ApiResult<Json<Value>> {
    actor.require("api_keys:update")?;
    let changes = changes(&data, false)?;
    let mut tx = app.db.begin().await?;
    let key = tx.get("api_keys", kid).await?;
    if changes["can_access_cloud"] == true && key["user_id"].is_null() {
        return Err(ApiError::bad(
            "can_access_cloud requires the API key to have an owner; recreate the key after upgrading",
        ));
    }
    let key = if changes == json!({}) {
        key
    } else {
        tx.update("api_keys", kid, changes).await?
    };
    tx.commit().await?;
    Ok(Json(present(&key)))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(kid): Path<i64>,
) -> ApiResult<Json<Value>> {
    actor.require("api_keys:delete")?;
    let mut tx = app.db.begin().await?;
    let key = tx.get("api_keys", kid).await?;
    tx.delete_where(
        "app_metadata",
        json!({"value":format!("spoolbuddy.key.{}",sessions::fingerprint(&key)?)}),
    )
    .await?;
    tokens::clear_key(&mut tx, kid).await?;
    tx.delete_where("app_metadata", json!({"key":format!("kiosk.key.{kid}")}))
        .await?;
    tx.delete("api_keys", kid).await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"API key deleted"})))
}
