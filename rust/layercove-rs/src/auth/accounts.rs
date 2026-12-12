use super::*;
use credentials::{clear, complexity, invalidate_challenges, reserve};
use std::collections::HashMap;

pub(super) fn routes(r: &mut Router) {
    r.get("/users", list);
    r.post("/users", create);
    r.get("/users/{user_id}", show);
    r.patch("/users/{user_id}", update);
    r.delete("/users/{user_id}", delete);
    r.get("/users/{user_id}/items-count", items);
    r.post("/users/me/change-password", change_password);
}

pub(super) async fn unique(
    tx: &mut Tx,
    skip: Option<i64>,
    username: Option<&str>,
    email: Option<&str>,
) -> ApiResult<()> {
    if username.is_none() && email.is_none() {
        return Ok(());
    }
    let username = username.map(str::to_lowercase);
    let email = email.map(str::to_lowercase);
    for row in tx.list("users").await? {
        if Some(id(&row)?) == skip {
            continue;
        }
        if username.is_some() && row["username"].as_str().map(str::to_lowercase) == username {
            return Err(ApiError::bad("Username already exists"));
        }
        if email.is_some() && row["email"].as_str().map(str::to_lowercase) == email {
            return Err(ApiError::bad("Email already exists"));
        }
    }
    Ok(())
}

pub(super) async fn ensure_admin(tx: &mut Tx, message: &str) -> ApiResult<()> {
    let active = tx.find("users", json!({"is_active":true})).await?;
    if active.iter().any(|u| u["role"] == "admin") {
        return Ok(());
    }
    if let Some(admins) = tx.one("groups", json!({"name":"Administrators"})).await? {
        let members = tx
            .find("user_groups", json!({"group_id":id(&admins)?}))
            .await?;
        if members
            .iter()
            .any(|m| active.iter().any(|u| u["id"] == m["user_id"]))
        {
            return Ok(());
        }
    }
    Err(ApiError::bad(message))
}

async fn set_groups(tx: &mut Tx, uid: i64, input: &Value) -> ApiResult<()> {
    if input.is_null() {
        return Ok(());
    }
    let ids: Vec<i64> = serde_json::from_value(input.clone())
        .map_err(|_| ApiError::invalid("Invalid group_ids"))?;
    let mut valid: HashSet<_> = tx
        .list("groups")
        .await?
        .iter()
        .filter_map(|row| row["id"].as_i64())
        .collect();
    if ids.iter().any(|gid| !valid.remove(gid)) {
        return Err(ApiError::bad("One or more group IDs are invalid"));
    }
    tx.delete_where("user_groups", json!({"user_id":uid}))
        .await?;
    for gid in ids {
        tx.insert("user_groups", json!({"user_id":uid,"group_id":gid}))
            .await?;
    }
    Ok(())
}

fn validate(data: &Value) -> ApiResult<()> {
    optional_text(data, "username", 100)?;
    optional_text(data, "email", 254)?;
    optional_text(data, "password", 256)?;
    if !data["role"].is_null() && !matches!(data["role"].as_str(), Some("user" | "admin")) {
        return Err(ApiError::bad("Role must be 'admin' or 'user'"));
    }
    if let Some(password) = data["password"].as_str() {
        complexity(password, 0)?;
    }
    Ok(())
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Value>>> {
    actor.require("users:read")?;
    let mut users = app.db.list("users").await?;
    users.sort_by(|a, b| a["created_at"].as_str().cmp(&b["created_at"].as_str()));
    let mut groups = HashMap::new();
    for g in app.db.list("groups").await? {
        groups.insert(id(&g)?, g);
    }
    let mut memberships = HashMap::<i64, Vec<Value>>::new();
    for row in app.db.list("user_groups").await? {
        if let (Some(uid), Some(g)) = (
            row["user_id"].as_i64(),
            row["group_id"].as_i64().and_then(|gid| groups.get(&gid)),
        ) {
            memberships.entry(uid).or_default().push(g.clone());
        }
    }
    let mut result = Vec::with_capacity(users.len());
    for u in &users {
        result.push(present_user(
            u,
            memberships
                .get(&id(u)?)
                .map(Vec::as_slice)
                .unwrap_or_default(),
        ));
    }
    Ok(Json(result))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
) -> ApiResult<Json<Value>> {
    actor.require("users:read")?;
    Ok(Json(
        user_response(&app, &app.db.get("users", uid).await?).await?,
    ))
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(data): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.admin()?;
    actor.require("users:create")?;
    validate(&data)?;
    let username = bounded(&data, "username", 100)?;
    let email = data["email"].as_str();
    let advanced = enabled(app.db.setting("advanced_auth_enabled").await?);
    let password = if advanced {
        if email.is_none() {
            return Err(ApiError::bad(
                "Email is required when advanced authentication is enabled",
            ));
        }
        format!("Aa1!{}", credentials::random_token())
    } else {
        data["password"]
            .as_str()
            .ok_or_else(|| {
                ApiError::bad("Password is required when advanced authentication is disabled")
            })?
            .to_owned()
    };
    let hash = hash_password(&password).await?;
    let mut tx = app.db.begin().await?;
    if advanced != enabled(tx.setting("advanced_auth_enabled").await?) {
        return Err(ApiError::conflict(
            "Authentication settings changed. Retry.",
        ));
    }
    unique(&mut tx, None, Some(username), email).await?;
    let user = tx
        .insert(
            "users",
            json!({"username":username,"email":email,"password_hash":hash,
        "role":data["role"].as_str().unwrap_or("user"),"auth_source":"local","is_active":true}),
        )
        .await?;
    set_groups(&mut tx, id(&user)?, &data["group_ids"]).await?;
    tx.commit().await?;
    if advanced
        && let Some(recipient) = email
        && mail::welcome(&app, username, recipient, &password)
            .await
            .is_err()
    {
        tracing::warn!("Could not deliver welcome email");
    }
    Ok((StatusCode::CREATED, Json(user_response(&app, &user).await?)))
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
    Json(data): Json<Value>,
) -> ApiResult<Json<Value>> {
    actor.admin()?;
    actor.require("users:update")?;
    validate(&data)?;
    let mut changes = fields(&data, &["username", "email", "role", "is_active"]);
    if let Some(obj) = changes.as_object_mut() {
        obj.retain(|key, v| key == "email" || !v.is_null());
    }
    if !changes["is_active"].is_null() && !changes["is_active"].is_boolean() {
        return Err(ApiError::invalid("Invalid is_active"));
    }
    if let Some(password) = data["password"].as_str() {
        changes["password_hash"] = json!(hash_password(password).await?);
    }
    let mut tx = app.db.begin().await?;
    let before = tx.get("users", uid).await?;
    unique(
        &mut tx,
        Some(uid),
        data["username"].as_str(),
        data["email"].as_str(),
    )
    .await?;
    if !changes["password_hash"].is_null() && before["auth_source"] != "local" {
        return Err(ApiError::bad("Cannot set password for LDAP or OIDC users"));
    }
    let admin_group = tx.one("groups", json!({"name":"Administrators"})).await?;
    let was_admin = before["role"] == "admin"
        || if let Some(g) = admin_group {
            tx.one("user_groups", json!({"user_id":uid,"group_id":id(&g)?}))
                .await?
                .is_some()
        } else {
            false
        };
    if changes["role"] == "user"
        && before["role"] == "admin"
        && tx
            .find("users", json!({"role":"admin","is_active":true}))
            .await?
            .len()
            <= 1
    {
        return Err(ApiError::bad("Cannot change role of the last admin user"));
    }
    if !changes["password_hash"].is_null()
        || changes["is_active"] == false
        || (!changes["username"].is_null() && changes["username"] != before["username"])
    {
        changes["password_changed_at"] = json!(now());
        invalidate_challenges(&mut tx, required(&before, "username")?).await?;
    }
    set_groups(&mut tx, uid, &data["group_ids"]).await?;
    let user = if changes == json!({}) {
        before.clone()
    } else {
        tx.update("users", uid, changes).await?
    };
    if was_admin && before["is_active"] == true {
        ensure_admin(
            &mut tx,
            if user["is_active"] == false {
                "Cannot deactivate the last admin user"
            } else {
                "Cannot remove the last admin user"
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(user_response(&app, &user).await?))
}

async fn items(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
) -> ApiResult<Json<Value>> {
    actor.require("users:read")?;
    app.db.get("users", uid).await?;
    let archives = app
        .db
        .count("print_archives", json!({"created_by_id":uid}))
        .await?;
    let queue = app
        .db
        .count("print_queue", json!({"created_by_id":uid}))
        .await?;
    let files = app
        .db
        .count(
            "library_files",
            json!({"created_by_id":uid,"deleted_at":null}),
        )
        .await?;
    Ok(Json(
        json!({"archives":archives,"queue_items":queue,"library_files":files}),
    ))
}

#[derive(Deserialize)]
struct DeleteOptions {
    #[serde(default)]
    delete_items: bool,
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(uid): Path<i64>,
    Query(options): Query<DeleteOptions>,
) -> ApiResult<StatusCode> {
    actor.admin()?;
    actor.require("users:delete")?;
    let mut tx = app.db.begin().await?;
    let user = tx.get("users", uid).await?;
    if actor.user_id == Some(uid) {
        return Err(ApiError::bad("Cannot delete your own account"));
    }
    let was_admin = user["role"] == "admin"
        || if let Some(g) = tx.one("groups", json!({"name":"Administrators"})).await? {
            tx.one("user_groups", json!({"group_id":id(&g)?,"user_id":uid}))
                .await?
                .is_some()
        } else {
            false
        };
    if was_admin {
        tx.update("users", uid, json!({"is_active":false})).await?;
        ensure_admin(&mut tx, "Cannot delete the last admin user").await?;
    }
    retire_calibrations(&mut tx, uid).await?;
    remove_private_copies(&mut tx, uid).await?;
    for table in [
        "print_queue",
        "print_archives",
        "library_files",
        "print_batches",
    ] {
        let filter = json!({"created_by_id":uid});
        if options.delete_items {
            tx.delete_where(table, filter).await?;
        } else {
            tx.update_where(table, filter, json!({"created_by_id":null}))
                .await?;
        }
    }
    invalidate_challenges(&mut tx, required(&user, "username")?).await?;
    for key in tx.find("api_keys", json!({"user_id":uid})).await? {
        tokens::clear_key(&mut tx, id(&key)?).await?;
    }
    tx.delete_where(
        "auth_ephemeral_tokens",
        json!({"token_type":"camera_stream","username":"user","nonce":uid.to_string()}),
    )
    .await?;
    for table in [
        "user_groups",
        "api_keys",
        "user_oidc_links",
        "user_totp",
        "user_otp_codes",
        "long_lived_tokens",
        "printer_owners",
        "user_email_preferences",
        "user_slicer_preferences",
        "sponsor_toast_state",
    ] {
        tx.delete_where(table, json!({"user_id":uid})).await?;
    }
    tx.delete_where(
        "settings",
        json!({"key":format!("user_{uid}_email_2fa_enabled")}),
    )
    .await?;
    tx.delete("users", uid).await?;
    tx.commit().await?;
    retry_calibration_cleanup(&app).await;
    Ok(StatusCode::NO_CONTENT)
}

const CLEANUP: &str = "calibration.cleanup.";

pub(crate) async fn queue_calibration_cleanup(tx: &mut Tx, sid: i64) -> ApiResult<()> {
    tx.insert(
        "app_metadata",
        json!({"key":format!("{CLEANUP}{}",uuid::Uuid::new_v4()),"value":sid.to_string()}),
    )
    .await?;
    Ok(())
}

pub(crate) async fn retry_calibration_cleanup(app: &App) {
    let Ok(rows) = app.db.list("app_metadata").await else {
        tracing::warn!("Could not load calibration cleanup queue");
        return;
    };
    for row in rows {
        let Some(job) = row["key"]
            .as_str()
            .and_then(|k| k.strip_prefix(CLEANUP))
            .and_then(|s| s.parse::<uuid::Uuid>().ok())
        else {
            continue;
        };
        let Some(sid) = row["value"].as_str().and_then(|v| v.parse::<i64>().ok()) else {
            continue;
        };
        if let Err(error) = cleanup_calibration(app, job, sid).await {
            tracing::warn!(sid,status=?error.status,"Calibration cleanup deferred until next startup or account deletion");
        }
    }
}

async fn cleanup_calibration(app: &App, job: uuid::Uuid, sid: i64) -> ApiResult<()> {
    let filter = json!({"key":format!("{CLEANUP}{job}"),"value":sid.to_string()});
    let mut tx = app.db.begin().await?;
    if tx.one("app_metadata", filter.clone()).await?.is_none() {
        return Ok(());
    }
    // SQLite can reuse IDs. Detach the directory while writers are excluded,
    // then do recursive I/O only on the unique retired path outside the lock.
    let retired = app.file(&format!("calibration/.retired-{job}"))?;
    if !retired.try_exists()?
        && tx
            .one("calibration_sessions", json!({"id":sid}))
            .await?
            .is_none()
    {
        let path = app.file(&format!("calibration/{sid}"))?;
        if path.try_exists()? {
            if !path.is_dir() {
                return Err(ApiError::bad("Invalid calibration directory"));
            }
            std::fs::rename(path, &retired)?;
        }
    }
    tx.commit().await?;
    match tokio::fs::remove_dir_all(retired).await {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    app.db.delete_where("app_metadata", filter).await?;
    Ok(())
}

fn active_job(job: &Value) -> bool {
    matches!(
        job["status"].as_str(),
        Some("pending" | "running" | "cancel-requested")
    )
}

async fn retire_calibrations(tx: &mut Tx, uid: i64) -> ApiResult<()> {
    for session in tx
        .find("calibration_sessions", json!({"owner_id":uid}))
        .await?
    {
        let sid = id(&session)?;
        if let Some(runs) = session["runs"].as_object() {
            for jid in runs.values().filter_map(Value::as_i64) {
                let Some(job) = tx.one("slice_jobs", json!({"id":jid})).await? else {
                    continue;
                };
                if active_job(&job) {
                    return Err(ApiError::conflict("Wait for the test generation to finish"));
                }
                if job["result_artifact_kind"] == "library_file"
                    && let Some(fid) = job["result_artifact_id"].as_i64()
                {
                    let queued = tx
                        .find("print_queue", json!({"library_file_id":fid}))
                        .await?;
                    if !queued
                        .iter()
                        .any(|q| matches!(q["status"].as_str(), Some("pending" | "printing")))
                    {
                        tx.update_where(
                            "library_files",
                            json!({"id":fid,"deleted_at":null}),
                            json!({"deleted_at":now()}),
                        )
                        .await?;
                    }
                }
            }
        }
        tx.delete_where("calibration_evidence", json!({"session_id":sid}))
            .await?;
        tx.delete("calibration_sessions", sid).await?;
        super::queue_calibration_cleanup(tx, sid).await?;
    }
    Ok(())
}

async fn remove_private_copies(tx: &mut Tx, uid: i64) -> ApiResult<()> {
    let accounts = tx
        .find(
            "slicer_profile_accounts",
            json!({"user_id":uid,"source":"local","sharing_state":"private"}),
        )
        .await?;
    if accounts.is_empty() {
        return Ok(());
    }
    let mut copies = vec![];
    let mut revisions = HashSet::new();
    for account in &accounts {
        for profile in tx
            .find("slicer_profiles", json!({"account_id":id(account)?}))
            .await?
        {
            let pid = id(&profile)?;
            copies.push(pid);
            for r in tx
                .find("slicer_profile_revisions", json!({"profile_id":pid}))
                .await?
            {
                revisions.insert(id(&r)?);
            }
        }
    }
    for p in tx.list("slicer_job_provenance").await? {
        if p["filament_revision_ids"].as_array().is_some_and(|ids| {
            ids.iter()
                .filter_map(Value::as_i64)
                .any(|i| revisions.contains(&i))
        }) {
            let job = tx
                .get(
                    "slice_jobs",
                    p["slice_job_id"]
                        .as_i64()
                        .ok_or_else(|| ApiError::internal("Invalid job reference"))?,
                )
                .await?;
            if active_job(&job) {
                return Err(ApiError::conflict(
                    "Wait for the slice jobs using this user's private filament copies to finish",
                ));
            }
            if job["owner_id"] == uid && p["provenance_state"] == "resolved" {
                tx.update("slicer_job_provenance",id(&p)?,json!({"provenance_state":"provenance_unknown","printer_revision_id":null,"process_revision_id":null,"filament_revision_ids":null})).await?;
            }
        }
    }
    for pid in copies {
        for table in [
            "slicer_profile_activation_events",
            "slicer_profile_activations",
            "slicer_profile_source_revisions",
            "slicer_compatibility_mappings",
            "slicer_filament_rules",
            "slicer_profile_revisions",
        ] {
            let column = if table == "slicer_filament_rules" {
                "filament_profile_id"
            } else {
                "profile_id"
            };
            tx.delete_where(table, json!({(column):pid})).await?;
        }
        tx.delete("slicer_profiles", pid).await?;
    }
    for account in accounts {
        tx.delete_where(
            "slicer_profile_review_batches",
            json!({"account_id":id(&account)?}),
        )
        .await?;
        tx.delete("slicer_profile_accounts", id(&account)?).await?;
    }
    Ok(())
}

async fn change_password(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    Json(data): Json<Value>,
) -> ApiResult<Json<Value>> {
    let uid = actor.user_id.ok_or_else(invalid_credentials)?;
    let current = bounded(&data, "current_password", 256)?;
    let next = bounded(&data, "new_password", 256)?;
    complexity(next, 8)?;
    let user = app.db.get("users", uid).await?;
    if user["auth_source"] != "local" {
        return Err(ApiError::bad("Cannot change password for LDAP/OIDC users"));
    }
    let stored = user["password_hash"]
        .as_str()
        .ok_or_else(|| ApiError::bad("Account has no local password set"))?;
    let username = required(&user, "username")?;
    let bucket = [(username, "password_change", 5)];
    reserve(&app, &bucket).await?;
    if !verify_password(current, stored).await? {
        return Err(ApiError::bad("Current password is incorrect"));
    }
    let hash = hash_password(next).await?;
    let mut tx = app.db.begin().await?;
    let changed = tx
        .update_where(
            "users",
            json!({"id":uid,"password_hash":stored,"is_active":true}),
            json!({"password_hash":hash,"password_changed_at":now()}),
        )
        .await?;
    if changed != 1 {
        return Err(invalid_credentials());
    }
    clear(&mut tx, &bucket).await?;
    invalidate_challenges(&mut tx, username).await?;
    sessions::revoke(&mut tx, &app, &headers).await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"Password changed successfully"})))
}
