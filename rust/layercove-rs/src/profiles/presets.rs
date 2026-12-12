use super::*;
use sync::Item;
pub(super) fn routes(r: &mut Router) {
    r.get("/slicer/printer-models", models);
    r.get("/slicer/presets", presets);
    r.get("/slicer/preview-progress/{request_id}", progress);
}
async fn models() -> Json<Value> {
    Json(json!({    "Bambu Lab X1 Carbon": "X1C",
    "Bambu Lab X1": "X1",
    "Bambu Lab X1E": "X1E",
    "Bambu Lab P1S": "P1S",
    "Bambu Lab P1P": "P1P",
    "Bambu Lab P2S": "P2S",
    "Bambu Lab A1": "A1",
    "Bambu Lab A1 Mini": "A1 Mini",
    "Bambu Lab A1 mini": "A1 Mini",
    "Bambu Lab A1M": "A1 Mini",
    "Bambu Lab H2D": "H2D",
    "Bambu Lab H2D Pro": "H2D Pro",
    "Bambu Lab H2C": "H2C",
    "Bambu Lab H2S": "H2S",
    "Bambu Lab X2D": "X2D",
    "Bambu Lab A2L": "A2L",}))
}

async fn sidecar(app: &App, orca: bool) -> ApiResult<String> {
    let preferred = app
        .db
        .setting("preferred_slicer")
        .await?
        .unwrap_or_else(|| "bambu_studio".into());
    if orca || preferred == "orcaslicer" {
        return crate::slicer::orca_url(app).await;
    }
    if preferred != "bambu_studio" {
        return Err(ApiError::conflict("Slicer sidecar is not configured"));
    }
    let configured = app
        .db
        .setting("bambu_studio_api_url")
        .await?
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("BAMBU_STUDIO_API_URL").ok())
        .unwrap_or_else(|| "http://localhost:3001".into());
    let url = url::Url::parse(configured.trim())
        .map_err(|_| ApiError::conflict("Slicer sidecar is not configured"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.password().is_some()
        || !url.username().is_empty()
    {
        return Err(ApiError::conflict("Invalid slicer sidecar URL"));
    }
    Ok(url.as_str().trim_end_matches('/').into())
}
async fn progress(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    if !a.has("library:read_all") && !a.has("library:read_own") {
        return Err(ApiError::forbidden("Library read permission required"));
    }
    if key.len() > 256
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(ApiError::invalid("Invalid request id"));
    }
    let base = sidecar(&app, false)
        .await
        .map_err(|_| ApiError::unavailable("No slicer sidecar configured"))?;
    let resp = app
        .http
        .get(format!("{base}/slice/progress/{key}"))
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .map_err(|_| ApiError::unavailable("Slicer sidecar unreachable"))?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Err(ApiError::not_found("Progress unavailable"));
    }
    if !resp.status().is_success() {
        return Err(ApiError::unavailable("Slicer sidecar unreachable"));
    }
    Ok(Json(response_json(resp).await?))
}
pub(super) async fn bundled(app: &App, orca: bool) -> ApiResult<Value> {
    let base = sidecar(app, orca).await?;
    let err = || ApiError::new(502, "Bundled profile catalog unavailable");
    let resp = app
        .http
        .get(format!("{base}/profiles/bundled"))
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| err())?;
    if !resp.status().is_success() {
        return Err(err());
    }
    let raw = response_json(resp).await?;
    if !raw.is_object()
        || KINDS.iter().any(|k| {
            raw.get(*k).is_some_and(|v| {
                !v.is_array() || list(v).iter().any(|e| string(&e["name"]).trim().is_empty())
            })
        })
    {
        return Err(err());
    }
    Ok(raw)
}
pub(super) fn standard(kind: &str, e: &Value) -> ApiResult<Item> {
    let key = e["stable_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| e["content_hash"].as_str())
        .ok_or_else(|| {
            ApiError::invalid("standard profile requires sidecar stable_id or content_hash")
        })?;
    if !e["content_hash"].is_null() && e["content_hash"] != digest(&e["content"]) {
        return Err(ApiError::invalid(
            "standard profile content hash does not match resolved content",
        ));
    }
    Item::new(
        key.into(),
        e["name"].as_str().unwrap_or(key).into(),
        kind,
        e["content"].clone(),
        e["content_hash"].clone(),
    )
}
pub(super) fn cursor(items: &[Item], standard: bool) -> String {
    let mut sorted: Vec<_> = items.iter().collect();
    sorted.sort_by_key(|i| (&i.kind, &i.key));
    let profiles: Vec<_> = sorted
        .into_iter()
        .map(|i| {
            let mut p = json!({"id":i.key,"type":i.kind,"name":i.name,"content":i.content});
            if standard {
                merge(&mut p, json!({"metadata":i.meta,"revision":i.version}))
            }
            p
        })
        .collect();
    digest(&json!({"profiles":profiles}))
}
pub(super) async fn sync_standard(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
) -> Reply {
    a.require("settings:update")?;
    let current = sync::before(&app, "standard", "bundled", None).await?;
    let raw = bundled(&app, false).await?;
    let mut items = vec![];
    for kind in KINDS {
        for e in list(&raw[kind]) {
            items.push(standard(kind, e)?);
        }
    }
    let snapshot = sync::Snapshot {
        source: "standard",
        remote: "bundled",
        name: "Standard",
        owner: None,
        cursor: Some(cursor(&items, true)),
        items,
        partial: false,
    };
    sync::commit(&app, &a, snapshot, current.as_ref())
        .await
        .map(Json)
}

fn add(slots: &mut Value, kind: &str, key: &str, name: &str, source: &str, data: &Value) {
    let Some(slot) = slots[kind].as_array_mut() else {
        return;
    };
    let filament = kind == "filament";
    let colour = if source == "orca_cloud" {
        "default_filament_colour"
    } else {
        "filament_colour"
    };
    slot.push(json!({"id":key,"name":name,"source":source,
 "filament_type":first(&data["filament_type"]).as_str().filter(|_|filament),
 "filament_colour":first(&data[colour]).as_str().filter(|_|filament),
 "compatible_printers":string_list(&data["compatible_printers"])}))
}
pub(super) fn bambu_slots(raw: &Value) -> Value {
    let mut out = slots();
    for kind in KINDS {
        let mut seen = HashSet::new();
        for e in list(&raw[kind]) {
            let name = string(&e["name"]);
            let key = string(&e["setting_id"]);
            if !name.is_empty() && !key.is_empty() && seen.insert(name) {
                add(&mut out, kind, key, name, "cloud", &Value::Null)
            }
        }
    }
    out
}
fn status(err: &ApiError) -> &'static str {
    match err.status.as_u16() {
        400 | 403 => "not_authenticated",
        401 => "expired",
        _ => "unreachable",
    }
}
async fn presets(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("library:upload")?;
    let mut rows = app.db.list(LOCAL).await?;
    sort_name(&mut rows, "name");
    let mut local = slots();
    for p in rows {
        let kind = string(&p["preset_type"]);
        let mut data = serde_json::from_str::<Value>(string(&p["setting"]))
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        data["compatible_printers"] = if kind == "printer" {
            Value::Null
        } else {
            serde_json::from_str(string(&p["compatible_printers"])).unwrap_or_default()
        };
        add(
            &mut local,
            kind,
            &id(&p)?.to_string(),
            string(&p["name"]),
            "local",
            &data,
        );
    }
    let (raw, cloud_result, orca_result) = tokio::join!(
        bundled(&app, false),
        cloud::preset_rows(&app, &a),
        orca::preset_rows(&app, &a)
    );
    let mut standard = slots();
    let raw = raw.inspect_err(|err| {
        tracing::warn!(
            status = err.status.as_u16(),
            "Bundled profile catalog unavailable"
        )
    });
    if let Ok(raw) = raw {
        for k in KINDS {
            for e in list(&raw[k]) {
                let name = string(&e["name"]);
                add(&mut standard, k, name, name, "standard", e)
            }
        }
    }
    let mut orca_cloud = slots();
    let orca_status = match orca_result {
        Ok(rows) => {
            for e in rows {
                if let Some(kind) = profile_kind(string(&e["content"]["type"]))
                    && let Some(key) = scalar(&e["id"])
                {
                    add(
                        &mut orca_cloud,
                        kind,
                        &key,
                        e["name"].as_str().unwrap_or(&key),
                        "orca_cloud",
                        &e["content"],
                    )
                }
            }
            "ok"
        }
        Err(err) => status(&err),
    };
    let (mut cloud, cloud_status) = match cloud_result {
        Ok(rows) => (bambu_slots(&rows), "ok"),
        Err(err) => (slots(), status(&err)),
    };
    let mut lookup = HashMap::new();
    for tier in [&local, &orca_cloud, &standard] {
        for f in list(&tier["filament"]) {
            if !f["filament_type"].is_null() || !f["filament_colour"].is_null() {
                lookup.entry(string(&f["name"])).or_insert(f);
            }
        }
    }
    if let Some(rows) = cloud["filament"].as_array_mut() {
        for f in rows {
            if let Some(source) = lookup.get(string(&f["name"])) {
                for k in ["filament_type", "filament_colour"] {
                    f[k] = source[k].clone()
                }
            }
        }
    }
    Ok(Json(json!({
        "local": local,
        "standard": standard,
        "cloud": cloud,
        "orca_cloud": orca_cloud,
        "cloud_status": cloud_status,
        "orca_cloud_status": orca_status
    })))
}
