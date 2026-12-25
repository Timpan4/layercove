use super::*;
use std::time::Duration;
use url::Url;

const API: &str = "https://api.bambulab.com/v1";
const MAX_3MF: u64 = 200 * 1024 * 1024;
const MAX_IMAGE: usize = 10 * 1024 * 1024;

async fn cloud_token(app: &App, actor: &Actor) -> ApiResult<Option<String>> {
    if actor.api_key_id.is_some() && !actor.has("cloud:auth") {
        return Ok(None);
    }
    let encrypted = if let Some(uid) = actor.user_id {
        app.db.get("users", uid).await?["cloud_token"]
            .as_str()
            .map(str::to_owned)
    } else if !actor.auth_enabled && actor.api_key_id.is_none() {
        app.db.setting("bambu_cloud_token").await?
    } else {
        None
    };
    encrypted
        .filter(|s| !s.trim().is_empty())
        .map(|s| app.decrypt(&s))
        .transpose()
}
pub(super) async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("makerworld:view")?;
    let present = cloud_token(&app, &actor)
        .await?
        .is_some_and(|s| !s.is_empty());
    Ok(Json(
        json!({"has_cloud_token":present,"can_download":present}),
    ))
}

fn canonical(model: u64, profile: Option<u64>) -> String {
    let base = format!("https://makerworld.com/models/{model}");
    if let Some(pid) = profile {
        format!("{base}#profileId-{pid}")
    } else {
        base
    }
}
fn leading_id(s: &str) -> Option<u64> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().ok().filter(|id| *id > 0)
}
fn parse(raw: &str) -> ApiResult<(u64, Option<u64>)> {
    let raw = raw.trim();
    let url = if raw.contains("://") {
        Url::parse(raw)
    } else {
        Url::parse(&format!("https://{raw}"))
    }
    .map_err(|_| ApiError::bad("Invalid MakerWorld URL"))?;
    let host = url.host_str().unwrap_or_default();
    if !matches!(url.scheme(), "http" | "https")
        || !(host == "makerworld.com" || host.ends_with(".makerworld.com"))
    {
        return Err(ApiError::bad("Expected a makerworld.com model URL"));
    }
    let id = url
        .path()
        .split_once("/models/")
        .and_then(|(_, part)| leading_id(part))
        .ok_or_else(|| ApiError::bad("Missing model ID"))?;
    let profile = url
        .fragment()
        .and_then(|s| {
            s.strip_prefix("profileId-")
                .or_else(|| s.strip_prefix("profileId="))
        })
        .and_then(leading_id);
    Ok((id, profile))
}
fn cdn(raw: &str, download: bool) -> ApiResult<Url> {
    let url = Url::parse(raw).map_err(|_| ApiError::bad("Invalid MakerWorld CDN URL"))?;
    let host = url.host_str().unwrap_or_default();
    let allowed = matches!(host, "makerworld.bblmw.com" | "public-cdn.bblmw.com")
        || (download && host.ends_with(".amazonaws.com"));
    if !allowed
        || url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(ApiError::bad("Invalid MakerWorld CDN URL"));
    }
    Ok(url)
}
fn upstream() -> ApiError {
    ApiError::new(502, "Unexpected response from MakerWorld")
}
async fn bounded(mut response: reqwest::Response, limit: usize) -> ApiResult<Vec<u8>> {
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(upstream());
    }
    let mut buffer = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > limit - buffer.len() {
            return Err(upstream());
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(buffer)
}

async fn get(
    app: &App,
    path: &str,
    token: Option<&str>,
    model_id: Option<&str>,
) -> ApiResult<Value> {
    let mut retried = false;
    loop {
        let mut req = app
            .http
            .get(format!("{API}/{path}"))
            .timeout(Duration::from_secs(30))
            .header(header::USER_AGENT, "Layercove/1.0")
            .header(header::ACCEPT, "application/json")
            .header(header::REFERER, "https://makerworld.com/");
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        if let Some(model_id) = model_id {
            req = req.query(&[("model_id", model_id)]);
        }
        let response = req.send().await.map_err(|_| upstream())?;
        match response.status().as_u16() {
            200 => {
                let bytes = bounded(response, 16 * 1024 * 1024).await?;
                return serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .filter(Value::is_object)
                    .ok_or_else(upstream);
            }
            401 => {
                return Err(ApiError::unauthorized(
                    "MakerWorld rejected the Bambu Cloud token",
                ));
            }
            403 => {
                return Err(ApiError::forbidden(
                    "MakerWorld refused access to this resource",
                ));
            }
            404 => return Err(ApiError::not_found("MakerWorld resource not found")),
            418 if !retried && model_id.is_none() => {
                retried = true;
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }
            _ => return Err(upstream()),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Link {
    url: String,
}
pub(super) async fn thumbnail(
    Extension(app): Extension<App>,
    Query(input): Query<Link>,
) -> ApiResult<Response> {
    let url = cdn(&input.url, false)?;
    let response = app
        .http
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| upstream())?;
    if response.status() != StatusCode::OK {
        return Err(upstream());
    }
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if mime.starts_with("text/") || mime.starts_with("application/json") {
        return Err(upstream());
    }
    let bytes = bounded(response, MAX_IMAGE).await?;
    let content_type = match image::guess_format(&bytes).ok() {
        Some(image::ImageFormat::Png) => "image/png",
        Some(image::ImageFormat::Jpeg) => "image/jpeg",
        Some(image::ImageFormat::Gif) => "image/gif",
        Some(image::ImageFormat::WebP) => "image/webp",
        Some(image::ImageFormat::Avif) => "image/avif",
        _ => return Err(upstream()),
    };
    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=86400, immutable"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response())
}

fn instances(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(super) async fn resolve(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Link>,
) -> Reply {
    actor.require("makerworld:view")?;
    let (model, profile) = parse(&input.url)?;
    let token = cloud_token(&app, &actor).await?;
    let path = format!("design-service/design/{model}");
    let design = get(&app, &path, token.as_deref(), None).await?;
    let envelope = get(&app, &format!("{path}/instances"), token.as_deref(), None).await?;
    let mut hits = instances(&envelope["hits"]).to_vec();
    let mut by_id = HashMap::new();
    for inst in instances(&design["instances"]) {
        if let Some(id) = inst["id"].as_i64() {
            by_id.insert(id, &inst["extention"]["modelInfo"]);
        }
    }
    hits.retain(Value::is_object);
    for hit in &mut hits {
        if let Some(info) = hit["id"].as_i64().and_then(|id| by_id.get(&id)) {
            hit["compatibility"] = info["compatibility"].clone();
            hit["otherCompatibility"] = info["otherCompatibility"].clone();
        }
    }
    let base = canonical(model, None);
    let prefix = format!("{base}#profileId-");
    let ids: Vec<_> = visible_files(&app, &actor, &["source_url"])
        .await?
        .iter()
        .filter(|r| r["source_url"] == base || string(r, "source_url").starts_with(&prefix))
        .filter_map(|row| row["id"].as_i64())
        .collect();
    Ok(Json(
        json!({"model_id":model,"profile_id":profile,"design":design,"instances":hits,"already_imported_library_ids":ids}),
    ))
}

#[derive(Deserialize)]
pub(super) struct Import {
    model_id: u64,
    profile_id: Option<u64>,
    folder_id: Option<i64>,
}
fn first_profile(rows: &Value) -> Option<u64> {
    instances(rows)
        .iter()
        .filter_map(|v| v["profileId"].as_u64())
        .find(|id| *id > 0)
}
fn imported(row: &Value, profile: u64, existing: bool) -> Json<Value> {
    Json(
        json!({"library_file_id":row["id"],"filename":row["filename"],"folder_id":row["folder_id"],"profile_id":profile,"was_existing":existing}),
    )
}
fn decoded_name(raw: &str) -> Option<String> {
    let query = format!("name={}", raw.replace('+', "%2B").replace('&', "%26"));
    let name = url::form_urlencoded::parse(query.as_bytes())
        .next()?
        .1
        .into_owned();
    let name = name.rsplit(['/', '\\']).next()?;
    (name.to_lowercase().ends_with(".3mf") && check_name(name).is_ok()).then(|| name.to_owned())
}
async fn cached(
    app: &App,
    actor: &Actor,
    model: u64,
    profile: u64,
) -> ApiResult<Option<Json<Value>>> {
    let source = canonical(model, Some(profile));
    if let Some(row) = app
        .db
        .find(FILES, json!({"deleted_at":null,"source_url":source}))
        .await?
        .into_iter()
        .find(|r| visible(actor, r))
    {
        return Ok(Some(imported(&row, profile, true)));
    }
    Ok(None)
}
pub(super) async fn import(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Import>,
) -> Reply {
    actor.require("makerworld:import")?;
    if input.model_id == 0 || input.profile_id == Some(0) {
        return Err(ApiError::invalid("Invalid model or profile ID"));
    }
    storage::folder(&app, input.folder_id).await?;
    if let Some(profile) = input.profile_id
        && let Some(hit) = cached(&app, &actor, input.model_id, profile).await?
    {
        return Ok(hit);
    }
    let token = cloud_token(&app, &actor).await?.ok_or_else(|| {
        ApiError::unauthorized("Downloading files from MakerWorld requires a Bambu Cloud login")
    })?;
    let path = format!("design-service/design/{}", input.model_id);
    let design = get(&app, &path, Some(&token), None).await?;
    let profile = if let Some(pid) = input
        .profile_id
        .or_else(|| first_profile(&design["instances"]))
    {
        pid
    } else {
        let envelope = get(&app, &format!("{path}/instances"), Some(&token), None).await?;
        first_profile(&envelope["hits"])
            .ok_or_else(|| ApiError::new(502, "MakerWorld returned no instances for this model"))?
    };
    if input.profile_id.is_none()
        && let Some(hit) = cached(&app, &actor, input.model_id, profile).await?
    {
        return Ok(hit);
    }
    let model = design["modelId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(upstream)?;
    let source = canonical(input.model_id, Some(profile));
    let manifest = get(
        &app,
        &format!("iot-service/api/user/profile/{profile}"),
        Some(&token),
        Some(model),
    )
    .await?;
    let url = cdn(manifest["url"].as_str().ok_or_else(upstream)?, true)?;
    let name = decoded_name(string(&manifest, "name"))
        .or_else(|| decoded_name(url.path()))
        .unwrap_or_else(|| format!("makerworld-{}.3mf", input.model_id));
    // The CDN receives the signed URL only. Never send the cloud bearer there.
    let mut response = app
        .http
        .get(url)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|_| upstream())?;
    if response.status() != StatusCode::OK || response.content_length().is_some_and(|n| n > MAX_3MF)
    {
        return Err(upstream());
    }
    let mut file = storage::Writer::new(&app, MAX_3MF).await?;
    while let Some(chunk) = response.chunk().await? {
        file.push(&chunk).await.map_err(|e| {
            if e.status == StatusCode::PAYLOAD_TOO_LARGE {
                upstream()
            } else {
                e
            }
        })?;
    }
    let file = file.finish().await?;
    let folder_id = match input.folder_id {
        Some(id) => id,
        None => {
            let mut tx = app.db.begin().await?;
            let (id, _) = folders::get_or_create(&mut tx, None, "MakerWorld").await?;
            tx.commit().await?;
            id
        }
    };
    let (row, existing) = storage::save(
        &app,
        &actor,
        file,
        storage::Import {
            name: &name,
            folder_id: Some(folder_id),
            stl: false,
            makerworld: Some(&source),
        },
    )
    .await?;
    Ok(imported(&row, profile, existing))
}
#[derive(Deserialize)]
pub(super) struct Recent {
    limit: Option<i64>,
}
pub(super) async fn recent(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(input): Query<Recent>,
) -> Reply {
    actor.require("makerworld:view")?;
    let mut rows = app
        .db
        .find(FILES, json!({"deleted_at":null,"source_type":"makerworld"}))
        .await?;
    rows.retain(|r| visible(&actor, r));
    rows.sort_by(|a, b| string(b, "created_at").cmp(string(a, "created_at")));
    let out = rows
        .into_iter()
        .take(input.limit.unwrap_or(10).clamp(1, 50) as usize)
        .map(|row| {
            let mut item = fields(
                &row,
                &[
                    "filename",
                    "folder_id",
                    "thumbnail_path",
                    "source_url",
                    "created_at",
                ],
            );
            item["library_file_id"] = row["id"].clone();
            item
        })
        .collect();
    Ok(Json(Value::Array(out)))
}
