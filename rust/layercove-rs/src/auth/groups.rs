use super::*;
use std::collections::HashMap;

pub(super) fn routes(r: &mut Router) {
    r.get("/groups/permissions", catalog);
    r.get("/groups", list);
    r.post("/groups", create);
    r.get("/groups/{group_id}", show);
    r.patch("/groups/{group_id}", update);
    r.delete("/groups/{group_id}", delete);
    r.post("/groups/{group_id}/users/{user_id}", add_user);
    r.delete("/groups/{group_id}/users/{user_id}", remove_user);
}

fn title(words: &str) -> String {
    words
        .split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| format!("{}{}", first.to_ascii_uppercase(), chars.as_str()))
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

async fn catalog(Extension(actor): Extension<Actor>) -> ApiResult<Json<Value>> {
    actor.require("groups:read")?;
    let categories = permissions::CATEGORIES
        .iter()
        .map(|(name, perms)| {
            let items = perms
                .iter()
                .map(|p| {
                    let label = p
                        .split_once(':')
                        .map(|(resource, action)| format!("{} {}", title(action), title(resource)))
                        .unwrap_or_else(|| p.to_string());
                    json!({"value":p,"label":label})
                })
                .collect::<Vec<_>>();
            json!({"name":name,"permissions":items})
        })
        .collect::<Vec<_>>();
    Ok(Json(
        json!({"categories":categories,"all_permissions":permissions::all().collect::<Vec<_>>()}),
    ))
}

fn present(group: &Value, count: usize) -> Value {
    let mut out = fields(
        group,
        &[
            "id",
            "name",
            "description",
            "permissions",
            "is_system",
            "created_at",
            "updated_at",
        ],
    );
    out["user_count"] = json!(count);
    out
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Value>>> {
    actor.require("groups:read")?;
    let mut groups = app.db.list("groups").await?;
    groups.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let mut counts = HashMap::<i64, usize>::new();
    for row in app.db.list("user_groups").await? {
        if let Some(gid) = row["group_id"].as_i64() {
            *counts.entry(gid).or_default() += 1;
        }
    }
    let mut out = Vec::with_capacity(groups.len());
    for group in groups {
        out.push(present(&group, *counts.get(&id(&group)?).unwrap_or(&0)));
    }
    Ok(Json(out))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(gid): Path<i64>,
) -> ApiResult<Json<Value>> {
    actor.require("groups:read")?;
    let group = app.db.get("groups", gid).await?;
    let members: HashSet<_> = app
        .db
        .find("user_groups", json!({"group_id":gid}))
        .await?
        .iter()
        .filter_map(|m| m["user_id"].as_i64())
        .collect();
    let mut users = Vec::with_capacity(members.len());
    if !members.is_empty() {
        for user in app.db.list("users").await? {
            if members.contains(&id(&user)?) {
                users.push(fields(&user, &["id", "username", "is_active"]))
            }
        }
    }
    let mut out = present(&group, users.len());
    out["users"] = json!(users);
    Ok(Json(out))
}

async fn changes(tx: &mut Tx, data: &Value, current: Option<&Value>) -> ApiResult<Value> {
    let mut changes = json!({});
    let system = current.is_some_and(|g| g["is_system"] == true);
    if current.is_none() || !data["name"].is_null() {
        let name = bounded(data, "name", 100)?;
        if !current.is_some_and(|g| g["name"] == name) {
            if system {
                return Err(ApiError::bad("Cannot rename system groups"));
            }
            if tx.one("groups", json!({"name":name})).await?.is_some() {
                return Err(ApiError::bad("Group name already exists"));
            }
            changes["name"] = json!(name);
        }
    }
    if !data["description"].is_null() {
        changes["description"] = json!(
            data["description"]
                .as_str()
                .filter(|v| v.chars().count() <= 500)
                .ok_or_else(|| ApiError::invalid("Invalid description"))?
        );
    }
    if !data["permissions"].is_null() {
        if system {
            return Err(ApiError::bad("Cannot modify permissions of system groups"));
        }
        let perms: Vec<String> = serde_json::from_value(data["permissions"].clone())
            .map_err(|_| ApiError::invalid("Invalid permissions"))?;
        let valid: HashSet<_> = permissions::all().collect();
        let invalid = perms
            .iter()
            .map(String::as_str)
            .filter(|p| !valid.contains(p))
            .collect::<Vec<_>>();
        if !invalid.is_empty() {
            return Err(ApiError::bad(format!(
                "Invalid permissions: {}",
                invalid.join(", ")
            )));
        }
        changes["permissions"] = json!(perms);
    } else if current.is_none() {
        changes["permissions"] = json!([]);
    }
    Ok(changes)
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(data): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.admin()?;
    actor.require("groups:create")?;
    let mut tx = app.db.begin().await?;
    let mut row = changes(&mut tx, &data, None).await?;
    row["is_system"] = json!(false);
    let group = tx.insert("groups", row).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(present(&group, 0))))
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(gid): Path<i64>,
    Json(data): Json<Value>,
) -> ApiResult<Json<Value>> {
    actor.admin()?;
    actor.require("groups:update")?;
    let mut tx = app.db.begin().await?;
    let group = tx.get("groups", gid).await?;
    let patch = changes(&mut tx, &data, Some(&group)).await?;
    let group = if patch == json!({}) {
        group
    } else {
        tx.update("groups", gid, patch).await?
    };
    let count = tx.find("user_groups", json!({"group_id":gid})).await?.len();
    tx.commit().await?;
    Ok(Json(present(&group, count)))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(gid): Path<i64>,
) -> ApiResult<StatusCode> {
    actor.admin()?;
    actor.require("groups:delete")?;
    let mut tx = app.db.begin().await?;
    let group = tx.get("groups", gid).await?;
    if group["is_system"] == true {
        return Err(ApiError::bad("Cannot delete system groups"));
    }
    tx.delete_where("user_groups", json!({"group_id":gid}))
        .await?;
    tx.delete("groups", gid).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_user(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((gid, uid)): Path<(i64, i64)>,
) -> ApiResult<StatusCode> {
    actor.admin()?;
    actor.require("groups:update")?;
    let mut tx = app.db.begin().await?;
    tx.get("groups", gid).await?;
    tx.get("users", uid).await?;
    let link = json!({"user_id":uid,"group_id":gid});
    if tx.one("user_groups", link.clone()).await?.is_some() {
        return Err(ApiError::bad("User is already in this group"));
    }
    tx.insert("user_groups", link).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_user(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((gid, uid)): Path<(i64, i64)>,
) -> ApiResult<StatusCode> {
    actor.admin()?;
    actor.require("groups:update")?;
    let mut tx = app.db.begin().await?;
    let group = tx.get("groups", gid).await?;
    let user = tx.get("users", uid).await?;
    if tx
        .delete_where("user_groups", json!({"user_id":uid,"group_id":gid}))
        .await?
        == 0
    {
        return Err(ApiError::bad("User is not in this group"));
    }
    if group["name"] == "Administrators" && user["is_active"] == true {
        accounts::ensure_admin(&mut tx, "Cannot remove the last admin user").await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
