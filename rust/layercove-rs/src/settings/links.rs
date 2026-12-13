use super::*;
use axum::{
    extract::{Multipart, Path},
    response::IntoResponse,
};
use std::path::PathBuf;
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
};
use uuid::Uuid;

const TABLE: &str = "external_links";
const MAX_ICON: u64 = 2 * 1024 * 1024;

pub(super) fn routes(r: &mut Router) {
    r.get("/external-links", list);
    r.post("/external-links", create);
    r.get("/external-links/{link_id}", show);
    r.patch("/external-links/{link_id}", update);
    r.delete("/external-links/{link_id}", delete);
    r.put("/external-links/reorder", reorder);
    r.get("/external-links/{link_id}/icon", icon);
    r.post("/external-links/{link_id}/icon", upload);
    r.delete("/external-links/{link_id}/icon", remove);
}

fn input(body: &Value, create: bool) -> ApiResult<Value> {
    if !body.is_object() {
        return Err(ApiError::invalid("Expected external link object"));
    }
    let mut out = fields(body, &["name", "url", "icon", "open_in_new_tab"]);
    for (field, max) in [("name", 50), ("url", 500), ("icon", 50)] {
        if out.get(field).is_none() && (!create || field == "icon") {
            continue;
        }
        let value = crate::required(&out, field)?;
        if value.chars().count() > max || value.chars().any(char::is_control) {
            return Err(ApiError::invalid(format!("Invalid {field}")));
        }
        if field == "url"
            && !url::Url::parse(value).is_ok_and(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
            })
        {
            return Err(ApiError::invalid("URL must start with http:// or https://"));
        }
        out[field] = json!(value);
    }
    if out.get("open_in_new_tab").is_some_and(|v| !v.is_boolean()) {
        return Err(ApiError::invalid("Invalid open_in_new_tab"));
    }
    Ok(out)
}

fn sorted(mut links: Vec<Value>) -> Json<Value> {
    links.sort_by_key(|r| (r["sort_order"].as_i64(), r["id"].as_i64()));
    Json(Value::Array(links))
}

async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("external_links:read")?;
    Ok(sorted(app.db.list(TABLE).await?))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> Reply {
    actor.require("external_links:read")?;
    Ok(Json(app.db.get(TABLE, id).await?))
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    actor.require("external_links:create")?;
    let mut data = input(&body, true)?;
    let mut tx = app.db.begin().await?;
    let last = tx
        .list(TABLE)
        .await?
        .iter()
        .filter_map(|r| r["sort_order"].as_i64())
        .max()
        .unwrap_or(-1);
    data["sort_order"] = json!(
        last.checked_add(1)
            .ok_or_else(|| ApiError::conflict("Cannot append another external link"))?
    );
    let link = tx.insert(TABLE, data).await?;
    tx.commit().await?;
    Ok(Json(link))
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    actor.require("external_links:update")?;
    let data = input(&body, false)?;
    Ok(Json(app.db.update(TABLE, id, data).await?))
}

#[derive(Deserialize)]
struct Order {
    ids: Vec<i64>,
}
async fn reorder(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(order): Json<Order>,
) -> Reply {
    actor.require("external_links:update")?;
    let mut tx = app.db.begin().await?;
    let positions: std::collections::HashMap<_, _> = order
        .ids
        .into_iter()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    for row in tx.list(TABLE).await? {
        let id = id(&row)?;
        if let Some(position) = positions.get(&id) {
            tx.update(TABLE, id, json!({"sort_order":position})).await?;
        }
    }
    let links = tx.list(TABLE).await?;
    tx.commit().await?;
    Ok(sorted(links))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> Reply {
    actor.require("external_links:delete")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(TABLE, id).await?;
    tx.delete(TABLE, id).await?;
    tx.commit().await?;
    cleanup(&app, &row).await;
    Ok(Json(
        json!({"message":format!("External link '{}' deleted",row["name"].as_str().unwrap_or_default())}),
    ))
}

fn mime(ext: &str) -> ApiResult<&'static str> {
    match ext {
        "png" => Ok("image/png"),
        "jpg" | "jpeg" => Ok("image/jpeg"),
        "gif" => Ok("image/gif"),
        "webp" => Ok("image/webp"),
        "svg" => Ok("image/svg+xml"),
        "ico" => Ok("image/x-icon"),
        _ => Err(ApiError::bad("File type not allowed")),
    }
}

async fn icon_file(app: &App, row: &Value) -> ApiResult<(PathBuf, &'static str)> {
    let missing = || ApiError::not_found("Icon file not found");
    let name = row["custom_icon"]
        .as_str()
        .ok_or_else(|| ApiError::not_found("No custom icon set"))?;
    let (stem, ext) = name.rsplit_once('.').ok_or_else(missing)?;
    if Uuid::parse_str(stem).is_err() {
        return Err(missing());
    }
    let file = app.data_dir.join("icons").join(name);
    if !fs::symlink_metadata(app.data_dir.join("icons"))
        .await
        .is_ok_and(|m| m.is_dir())
        || !fs::symlink_metadata(&file).await.is_ok_and(|m| m.is_file())
    {
        return Err(missing());
    }
    Ok((file, mime(ext)?))
}

async fn cleanup(app: &App, row: &Value) {
    if let Ok((file, _)) = icon_file(app, row).await
        && fs::remove_file(file).await.is_err()
    {
        tracing::warn!("Failed to remove a detached sidebar icon");
    }
}

async fn icon(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<axum::response::Response> {
    actor.require("external_links:read")?;
    let row = app.db.get(TABLE, id).await?;
    let (path, content_type) = icon_file(&app, &row).await?;
    let mut data = Vec::new();
    fs::File::open(path)
        .await?
        .take(MAX_ICON + 1)
        .read_to_end(&mut data)
        .await?;
    if data.len() as u64 > MAX_ICON {
        return Err(ApiError::new(413, "Icon too large"));
    }
    Ok((
        [
            ("cache-control", "private, no-store"),
            ("content-type", content_type),
            ("x-content-type-options", "nosniff"),
            (
                "content-security-policy",
                "sandbox; default-src 'none'; style-src 'unsafe-inline'",
            ),
        ],
        data,
    )
        .into_response())
}

async fn replace(app: &App, id: i64, name: Option<&str>) -> Reply {
    let mut tx = app.db.begin().await?;
    let previous = tx.get(TABLE, id).await?;
    let link = tx.update(TABLE, id, json!({"custom_icon":name})).await?;
    tx.commit().await?;
    cleanup(app, &previous).await;
    Ok(Json(link))
}

async fn remove(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> Reply {
    actor.require("external_links:update")?;
    replace(&app, id, None).await
}

async fn upload(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    mut multipart: Multipart,
) -> Reply {
    actor.require("external_links:update")?;
    app.db.get(TABLE, id).await?;
    while let Some(mut file) = multipart.next_field().await? {
        if file.name() != Some("file") {
            continue;
        }
        let ext = file
            .file_name()
            .and_then(|s| s.rsplit_once('.'))
            .map(|(_, e)| e.to_ascii_lowercase())
            .ok_or_else(|| ApiError::bad("No filename provided"))?;
        mime(&ext)?;
        let mut bytes = Vec::new();
        while let Some(chunk) = file.chunk().await? {
            if (bytes.len() + chunk.len()) as u64 > MAX_ICON {
                return Err(ApiError::new(413, "Icon too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return Err(ApiError::bad("Empty icon"));
        }
        let dir = app.data_dir.join("icons");
        fs::create_dir_all(&dir).await?;
        if !fs::symlink_metadata(&dir).await?.is_dir() {
            return Err(ApiError::bad("Invalid icons directory"));
        }
        let name = format!("{}.{ext}", Uuid::new_v4().simple());
        let path = dir.join(&name);
        let mut output = fs::File::create_new(&path).await?;
        let result = async {
            output.write_all(&bytes).await?;
            output.flush().await?;
            replace(&app, id, Some(&name)).await
        }
        .await;
        if result.is_err() {
            let _ = fs::remove_file(path).await;
        }
        return result;
    }
    Err(ApiError::invalid("Missing file"))
}
