use super::*;
use std::time::Duration;
use url::Url;

const DUPLICATE: &str = "A location with this name already exists";
const RENAMING: &str = "_inventory:location_rename";

pub(super) fn routes(r: &mut Router) {
    r.get("/inventory/locations", list);
    r.post("/inventory/locations", create);
    r.patch("/inventory/locations/{location_id}", update);
    r.delete("/inventory/locations/{location_id}", delete);
}

fn name_fields(raw: &str) -> ApiResult<Value> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > 255
        || name.to_lowercase().chars().count() > 255
        || name.contains('\0')
    {
        return Err(invalid("name"));
    }
    Ok(json!({"name":name,"name_key":name.to_lowercase()}))
}

async fn check_available(tx: &mut Tx) -> ApiResult<()> {
    if tx
        .setting(RENAMING)
        .await?
        .and_then(|v| v.split(':').next()?.parse::<i64>().ok())
        .is_some_and(|t| t > chrono::Utc::now().timestamp())
    {
        return Err(ApiError::conflict("A location rename is in progress"));
    }
    Ok(())
}

// The explicit ID wins, including an explicit null. Legacy callers can still
// supply a name, which is resolved case-insensitively in the spool transaction.
pub(crate) async fn resolve(tx: &mut Tx, row: &mut Value) -> ApiResult<()> {
    let loc = if let Some(location_id) = row.get("location_id") {
        if location_id.is_null() {
            Value::Null
        } else {
            tx.one("locations", json!({"id":location_id}))
                .await?
                .ok_or_else(|| ApiError::bad(format!("Location {location_id} not found")))?
        }
    } else if row.get("storage_location").is_some() {
        let name = text(row, "storage_location");
        if name.is_empty() {
            Value::Null
        } else {
            let info = name_fields(name).map_err(|_| ApiError::bad("name must not be empty"))?;
            match tx
                .one("locations", json!({"name_key":info["name_key"]}))
                .await?
            {
                Some(loc) => loc,
                None => {
                    check_available(tx).await?;
                    tx.insert("locations", info).await?
                }
            }
        }
    } else {
        return Ok(());
    };
    row["location_id"] = loc["id"].clone();
    row["storage_location"] = loc["name"].clone();
    Ok(())
}

async fn rename(remote: &crate::spools::Spoolman, old: &str, new: &str) -> ApiResult<()> {
    if !matches!(old, "." | "..") {
        let mut url = Url::parse(&format!("{}/api/v1/location", remote.base))
            .map_err(|_| invalid("location"))?;
        url.path_segments_mut()
            .map_err(|_| invalid("location"))?
            .push(old);
        let res = remote
            .http
            .patch(url)
            .json(&json!({"name":new}))
            .timeout(Duration::from_secs(15))
            .send()
            .await?;
        if res.status().is_success() {
            return Ok(());
        }
        if !matches!(res.status().as_u16(), 404 | 405) {
            return Err(ApiError::new(502, "Spoolman rename failed"));
        }
    }
    // Older Spoolman versions have no bulk location endpoint.
    for spool in remote.spools(true).await? {
        if text(&spool, "location").trim() == old {
            remote.patch(id(&spool)?, json!({"location":new})).await?;
        }
    }
    Ok(())
}

fn response(location: &Value, count: usize) -> Value {
    let mut row = fields(
        location,
        &["id", "name", "identifier", "created_at", "updated_at"],
    );
    row["spool_count"] = json!(count);
    row
}

async fn remote_counts(app: &App) -> ApiResult<Option<HashMap<String, usize>>> {
    let Some(remote) = crate::spools::Spoolman::optional(app).await? else {
        return Ok(None);
    };
    let mut counts = HashMap::new();
    for row in remote.spools(false).await? {
        if row["archived"] != true {
            *counts
                .entry(text(&row, "location").trim().to_lowercase())
                .or_default() += 1;
        }
    }
    Ok(Some(counts))
}

async fn counted(app: &App, rows: Vec<Value>) -> ApiResult<Vec<Value>> {
    if let Ok(Some(remote)) = remote_counts(app).await {
        return Ok(rows
            .iter()
            .map(|loc| {
                response(
                    loc,
                    remote
                        .get(text(loc, "name_key"))
                        .copied()
                        .unwrap_or_default(),
                )
            })
            .collect());
    }
    let mut local = HashMap::new();
    for spool in app.db.find("spool", json!({"archived_at":null})).await? {
        if let Some(lid) = spool["location_id"].as_i64() {
            *local.entry(lid).or_default() += 1;
        }
    }
    rows.iter()
        .map(|loc| {
            Ok(response(
                loc,
                local.get(&id(loc)?).copied().unwrap_or_default(),
            ))
        })
        .collect()
}

async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require(READ)?;
    let mut rows = app.db.list("locations").await?;
    sort_by(&mut rows, &["name"]);
    Ok(Json(Value::Array(counted(&app, rows).await?)))
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.require(UPDATE)?;
    validate_text(&input, &[("identifier", 100), ("name", 255)])?;
    let mut data = name_fields(required(&input, "name")?)?;
    data["identifier"] = input["identifier"].clone();
    let mut tx = app.db.begin().await?;
    check_available(&mut tx).await?;
    if tx
        .one("locations", json!({"name_key":data["name_key"]}))
        .await?
        .is_some()
    {
        return Err(ApiError::conflict(DUPLICATE));
    }
    let loc = tx.insert("locations", data).await?;
    tx.commit().await?;
    changed(&app).await?;
    Ok((StatusCode::CREATED, Json(response(&loc, 0))))
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(lid): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    validate_text(&input, &[("identifier", 100), ("name", 255)])?;
    let mut data = json!({});
    if let Some(s) = input["identifier"].as_str() {
        data["identifier"] = json!((!s.is_empty()).then_some(s));
    }
    let remote = if input["name"].is_string() {
        crate::spools::Spoolman::optional(&app).await?
    } else {
        None
    };
    let mut tx = app.db.begin().await?;
    check_available(&mut tx).await?;
    let loc = tx.get("locations", lid).await?;
    if let Some(name) = input["name"].as_str()
        && name.trim() != text(&loc, "name")
    {
        data = overlay(data, name_fields(name)?);
        if tx
            .one("locations", json!({"name_key":data["name_key"]}))
            .await?
            .is_some_and(|r| r["id"] != lid)
        {
            return Err(ApiError::conflict(DUPLICATE));
        }
        if let Some(remote) = remote {
            // Reserve the namespace across replicas without holding a database
            // transaction open during the remote call. Expire after a crash.
            let token = format!(
                "{}:{}",
                chrono::Utc::now().timestamp() + 90,
                uuid::Uuid::new_v4()
            );
            tx.set_setting(RENAMING, &token).await?;
            tx.commit().await?;
            let result = tokio::time::timeout(
                Duration::from_secs(75),
                rename(&remote, text(&loc, "name"), text(&data, "name")),
            )
            .await;
            tx = app.db.begin().await?;
            if tx
                .delete_where("settings", json!({"key":RENAMING,"value":token}))
                .await?
                != 1
            {
                return Err(ApiError::conflict("Location changed during rename"));
            }
            if !matches!(result, Ok(Ok(()))) {
                tx.commit().await?;
                return Err(ApiError::new(
                    502,
                    "Spoolman rename failed; local rename rolled back",
                ));
            }
        }
        tx.update_where(
            "spool",
            json!({"location_id":lid}),
            json!({"storage_location":data["name"]}),
        )
        .await?;
        for spool in tx.find("spool", json!({"location_id":null})).await? {
            if text(&spool, "storage_location").trim().to_lowercase() == text(&loc, "name_key") {
                tx.update(
                    "spool",
                    id(&spool)?,
                    json!({"storage_location":data["name"],"location_id":lid}),
                )
                .await?;
            }
        }
    }
    let loc = if data == json!({}) {
        loc
    } else {
        tx.update("locations", lid, data).await?
    };
    tx.commit().await?;
    changed(&app).await?;
    Ok(Json(counted(&app, vec![loc]).await?.remove(0)))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(lid): Path<i64>,
) -> Response {
    actor.require(UPDATE)?;
    let remote = remote_counts(&app).await?;
    let mut tx = app.db.begin().await?;
    check_available(&mut tx).await?;
    let loc = tx.get("locations", lid).await?;
    let busy = if let Some(counts) = remote {
        counts.contains_key(text(&loc, "name_key"))
    } else {
        tx.one("spool", json!({"location_id":lid,"archived_at":null}))
            .await?
            .is_some()
    };
    if busy {
        return Err(ApiError::conflict(
            "Location has spools assigned and cannot be deleted",
        ));
    }
    tx.update_where(
        "spool",
        json!({"location_id":lid}),
        json!({"location_id":null}),
    )
    .await?;
    tx.delete("locations", lid).await?;
    tx.commit().await?;
    changed(&app).await?;
    Ok(deleted())
}
