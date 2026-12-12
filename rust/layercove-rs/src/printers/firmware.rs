use super::*;
use futures_util::{StreamExt, stream};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
use tokio::{fs, io::AsyncWriteExt};
use url::Url;

const MODELS: &[&str] = &[
    "x1", "p1", "a1", "a1-mini", "h2d", "h2c", "h2s", "p2s", "x1e", "x2d", "h2d-pro", "a2l",
];
const BAMBU: &str = "https://bambulab.com";
const MAX_CATALOG: u64 = 8 * 1024 * 1024;
const MAX_BINARY: u64 = 1024 * 1024 * 1024;

pub(super) fn routes(r: &mut Router) {
    r.get("/firmware/updates", updates);
    r.get("/firmware/latest", latest);
    r.get("/firmware/updates/{printer_id}", single);
    r.get("/firmware/updates/{printer_id}/prepare", prepare);
    r.post("/firmware/updates/{printer_id}/upload", upload);
    r.get("/firmware/updates/{printer_id}/upload/status", status);
}

fn model_key(model: &str) -> Option<&'static str> {
    Some(match model.trim().to_ascii_uppercase().as_str() {
        "X1" | "X1C" | "X1-CARBON" | "X1 CARBON" | "BL-P001" | "BL-P002" => "x1",
        "X1E" | "BL-P003" => "x1e",
        "P1P" | "P1S" | "C11" | "C12" => "p1",
        "A1" | "N2S" => "a1",
        "A1 MINI" | "A1-MINI" | "A1MINI" | "N1" => "a1-mini",
        "A2L" | "N9" => "a2l",
        "P2S" | "N7" | "C13" => "p2s",
        "H2D" | "O1D" => "h2d",
        "H2C" | "O1C" | "O1C2" => "h2c",
        "H2S" | "O1S" => "h2s",
        "X2D" | "N6" => "x2d",
        "H2D PRO" | "H2D-PRO" | "H2DPRO" | "O1E" | "O2D" => "h2d-pro",
        _ => return None,
    })
}
fn version(raw: &str) -> Option<[u32; 4]> {
    let mut parts = [0; 4];
    for (i, s) in raw.split('.').enumerate() {
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *parts.get_mut(i)? = s.parse().ok()?;
    }
    Some(parts)
}
fn trusted_binary(url: &str) -> Option<(Url, String)> {
    let url = Url::parse(url).ok()?;
    let host = url.domain()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !["bambulab.com", "bambulab.cn"]
            .iter()
            .any(|d| host == *d || host.ends_with(&format!(".{d}")))
    {
        return None;
    }
    let name = url.path_segments()?.next_back()?;
    if name.is_empty()
        || name.len() > 255
        || name.starts_with('.')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return None;
    }
    let name = name.to_owned();
    Some((url, name))
}
fn wiki_versions(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for anchor in html
        .split("id=\"h-")
        .skip(1)
        .filter_map(|s| s.split_once('"').map(|v| v.0))
    {
        if !anchor.is_ascii() || !matches!(anchor.len(), 16 | 17) {
            continue;
        }
        let (raw, date) = anchor.split_at(8);
        let date = date.strip_prefix('-').unwrap_or(date);
        if date.len() == 8 && raw.bytes().chain(date.bytes()).all(|b| b.is_ascii_digit()) {
            out.push((
                format!("{}.{}.{}.{}", &raw[..2], &raw[2..4], &raw[4..6], &raw[6..]),
                date.to_owned(),
            ));
        }
    }
    if out.is_empty() {
        for (start, opening) in html.match_indices(['(', '（']) {
            let text = html[..start].trim_end();
            let Some(v) = text.get(text.len().saturating_sub(11)..) else {
                continue;
            };
            let candidate = &html[start + opening.len()..];
            let Some((date, rest)) = candidate.split_at_checked(8) else {
                continue;
            };
            if rest.starts_with([')', '）'])
                && version(v).is_some()
                && v.split('.').all(|s| s.len() == 2)
                && date.bytes().all(|b| b.is_ascii_digit())
            {
                out.push((v.into(), date.into()));
            }
        }
    }
    out
}
async fn page(app: &App, url: String) -> Option<String> {
    let mut response = app
        .http
        .get(url)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() as u64 > MAX_CATALOG - data.len() as u64 {
            return None;
        }
        data.extend_from_slice(&chunk);
    }
    String::from_utf8(data).ok()
}
async fn downloads(app: &App, model: &str) -> Option<Value> {
    let page_html = page(app, format!("{BAMBU}/en/support/firmware-download/all")).await?;
    let build = page_html.split_once("\"buildId\":\"")?.1.split_once('"')?.0;
    if build.is_empty()
        || !build
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return None;
    }
    let body = page(
        app,
        format!("{BAMBU}/_next/data/{build}/en/support/firmware-download/{model}.json"),
    )
    .await?;
    let mut data: Value = serde_json::from_str(&body).ok()?;
    Some(
        data.get_mut("pageProps")?
            .get_mut("printerMap")?
            .get_mut(model)?
            .get_mut("versions")?
            .take(),
    )
}
async fn refresh_catalog(app: &App, model: &str) -> Vec<Value> {
    let path = match model {
        "x1" => "x1/manual/X1-X1C-firmware-release-history".to_owned(),
        "x1e" => "x1/manual/X1E-firmware-release-history".to_owned(),
        "p1" => "p1/manual/p1p-firmware-release-history".to_owned(),
        "h2d-pro" => "h2d-pro/manual/firmware-release-history".to_owned(),
        _ => format!("{model}/manual/{model}-firmware-release-history"),
    };
    let (wiki, files) = tokio::join!(
        page(app, format!("https://wiki.bambulab.com/en/{path}")),
        downloads(app, model)
    );
    let mut entries = BTreeMap::new();
    for (v, date) in wiki_versions(wiki.as_deref().unwrap_or_default()) {
        if let Some(key) = version(&v) {
            entries.insert(key,json!({"version":v,"file_available":false,"download_url":null,"release_notes":null,"release_time":date}));
        }
    }
    for file in array(&files.unwrap_or_default()) {
        let Some(key) = file["version"].as_str().and_then(version) else {
            continue;
        };
        let url = file["url"].as_str().filter(|s| trusted_binary(s).is_some());
        entries.insert(key,json!({"version":file["version"],"file_available":url.is_some(),"download_url":url,"release_notes":file["release_notes_en"],"release_time":file["release_time"]}));
    }
    entries.into_values().rev().collect()
}
async fn catalog(app: &App, model: &str) -> ApiResult<Vec<Value>> {
    let dir = app.data_dir.join("firmware");
    let path = dir.join(format!("catalog-{model}.json"));
    let cached = if let Ok(meta) = fs::metadata(&path).await
        && meta.len() <= MAX_CATALOG
    {
        let data = fs::read(&path).await?;
        serde_json::from_slice::<Vec<Value>>(&data)
            .ok()
            .map(|v| (v, meta.modified().ok().and_then(|t| t.elapsed().ok())))
    } else {
        None
    };
    if cached
        .as_ref()
        .and_then(|(_, age)| *age)
        .is_some_and(|age| age < Duration::from_secs(3600))
    {
        return Ok(cached.map(|v| v.0).unwrap_or_default());
    }
    let rows = refresh_catalog(app, model).await;
    if rows.is_empty() {
        return Ok(cached.map(|v| v.0).unwrap_or_default());
    }
    fs::create_dir_all(&dir).await?;
    let (file, guard) = tempfile::NamedTempFile::new_in(&dir)?.into_parts();
    let mut file = fs::File::from_std(file);
    file.write_all(&serde_json::to_vec(&rows)?).await?;
    file.flush().await?;
    guard.persist(&path).map_err(|e| e.error)?;
    Ok(rows)
}

async fn info(app: &App, p: &Value) -> ApiResult<Value> {
    let id = id(p)?;
    let model = p["model"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown");
    let versions = match model_key(model) {
        Some(key) if p["provider"] == "bambu" => catalog(app, key).await?,
        _ => Vec::new(),
    };
    let status = app.status(id).await?;
    let current = status["firmware_version"]
        .as_str()
        .filter(|v| !v.is_empty());
    let latest = versions
        .first()
        .filter(|_| current.is_some())
        .unwrap_or(&Value::Null);
    let available = latest["version"]
        .as_str()
        .and_then(version)
        .zip(current.and_then(version))
        .is_some_and(|(l, c)| l > c);
    Ok(
        json!({"printer_id":id,"printer_name":p["name"],"model":model,"current_version":current,"latest_version":latest["version"],
        "update_available":available,"download_url":latest["download_url"],"release_notes":latest["release_notes"],"available_versions":versions}),
    )
}
async fn updates(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("firmware:read")?;
    let mut rows = Vec::new();
    for p in app.db.find("printers", json!({"is_active":true})).await? {
        if actor.printer(id(&p)?).is_ok() {
            rows.push(info(&app, &p).await?);
        }
    }
    let count = rows
        .iter()
        .filter(|v| v["update_available"] == true)
        .count();
    Ok(Json(json!({"updates":rows,"updates_available":count})))
}
async fn single(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    let p = checked(&app, &actor, key, "firmware:read").await?;
    Ok(Json(info(&app, &p).await?))
}
async fn latest(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("firmware:read")?;
    let mut rows = Vec::new();
    let app = &app;
    let mut models = stream::iter(0..MODELS.len())
        .map(|index| async move {
            let model = MODELS[index];
            (model, catalog(app, model).await)
        })
        .buffered(3);
    while let Some((key, versions)) = models.next().await {
        if let Some(v) = versions?.first() {
            rows.push(json!({"model_key":key,"version":v["version"],"download_url":v["download_url"].as_str().unwrap_or_default(),"release_notes":v["release_notes"]}));
        }
    }
    Ok(Json(Value::Array(rows)))
}

fn failure(target: Option<&str>, message: &str) -> Value {
    json!({"can_proceed":false,"sd_card_present":false,"sd_card_free_space":-1,"firmware_size":0,"space_sufficient":false,
          "update_available":false,"current_version":null,"latest_version":null,"target_version":target,"firmware_filename":null,"errors":[message]})
}
async fn prepare(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, key, "firmware:read")?;
    let (report, _) = preflight(&app, key, &q).await?;
    Ok(Json(report))
}
struct Download {
    url: Url,
    payload: Value,
}
async fn preflight(app: &App, key: i64, q: &Params) -> ApiResult<(Value, Option<Download>)> {
    let target = q
        .get("version")
        .map(String::as_str)
        .filter(|s| !s.is_empty());
    if target.is_some_and(|v| version(v).is_none()) {
        return Err(ApiError::invalid("Invalid firmware version"));
    }
    let Some(printer) = app.db.one("printers", json!({"id":key})).await? else {
        return Ok((failure(target, "Printer not found"), None));
    };
    bambu(&printer)?;
    let state = app.status(key).await?;
    if state["connected"] != true {
        return Ok((failure(target, "Printer not connected"), None));
    }
    let update = info(app, &printer).await?;
    let rows = array(&update["available_versions"]);
    let latest = rows.first().and_then(|v| v["version"].as_str());
    let selected = rows
        .iter()
        .find(|r| r["version"].as_str() == target.or(latest));
    let Some((url, name)) = selected
        .and_then(|v| v["download_url"].as_str())
        .and_then(trusted_binary)
    else {
        let mut out = failure(target, "Firmware file is not available from Bambu Lab");
        out["current_version"] = state["firmware_version"].clone();
        out["latest_version"] = json!(latest);
        out["sd_card_present"] = state["sdcard"].clone();
        return Ok((out, None));
    };
    let mut data = json!({"filename":name,"version":target.or(latest),"latest_version":latest,"target_version":target,"model":printer["model"],
        "firmware_size":100*1024*1024,"update_available":target.is_some()||state["firmware_version"].is_null()||update["update_available"]==true});
    let report = app.command(key, "firmware/prepare", data.clone()).await?;
    data["file_path"] = json!(artifact_path(&url, &data, &name));
    Ok((report, Some(Download { url, payload: data })))
}
fn artifact_path(url: &Url, payload: &Value, name: &str) -> String {
    let identity = json!([payload["model"], payload["version"], url.as_str()]);
    let digest = hex::encode(Sha256::digest(identity.to_string()));
    format!("firmware/{digest}/{name}")
}

fn publish(guard: tempfile::TempPath, path: &std::path::Path) -> ApiResult<()> {
    // A competing request may have already queued the winner for transfer.
    match guard.persist_noclobber(path) {
        Ok(()) => Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.error.into()),
    }
}
async fn checked_artifact(app: &App, relative: &str) -> ApiResult<PathBuf> {
    let path = app.file(relative)?;
    let stat = fs::metadata(&path).await?;
    if !stat.is_file() || !(1..=MAX_BINARY).contains(&stat.len()) {
        return Err(ApiError::bad("Invalid cached firmware file"));
    }
    Ok(path)
}
async fn binary(app: &App, download: &Download) -> ApiResult<PathBuf> {
    let relative = crate::required(&download.payload, "file_path")?;
    let path = app.file(relative)?;
    if path.try_exists()? {
        return checked_artifact(app, relative).await;
    }
    let dir = path
        .parent()
        .ok_or_else(|| ApiError::bad("Invalid firmware path"))?;
    fs::create_dir_all(dir).await?;
    let error = || ApiError::new(502, "Firmware download failed");
    let mut response = app
        .http
        .get(download.url.clone())
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|_| error())?;
    if response.status() != StatusCode::OK
        || response.content_length().is_some_and(|n| n > MAX_BINARY)
    {
        return Err(error());
    }
    let (file, guard) = tempfile::NamedTempFile::new_in(dir)?.into_parts();
    let mut file = fs::File::from_std(file);
    let mut remaining = MAX_BINARY;
    while let Some(chunk) = response.chunk().await.map_err(|_| error())? {
        remaining = remaining
            .checked_sub(chunk.len() as u64)
            .ok_or_else(error)?;
        file.write_all(&chunk).await?;
    }
    if remaining == MAX_BINARY
        || response
            .content_length()
            .is_some_and(|n| n != MAX_BINARY - remaining)
    {
        return Err(error());
    }
    file.flush().await?;
    publish(guard, &path)?;
    checked_artifact(app, relative).await
}

async fn upload(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, key, "firmware:update")?;
    let (report, download) = preflight(&app, key, &q).await?;
    if report["can_proceed"] != true {
        let errors = array(&report["errors"])
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(ApiError::bad(if errors.is_empty() {
            "Cannot proceed with firmware upload"
        } else {
            &errors
        }));
    }
    let mut download = download.ok_or_else(|| ApiError::bad("Firmware file unavailable"))?;
    let path = binary(&app, &download).await?;
    download.payload["firmware_size"] = json!(fs::metadata(path).await?.len());
    if app.db.get("printers", key).await?["model"] != download.payload["model"] {
        return Err(ApiError::conflict(
            "Printer model changed during firmware download",
        ));
    }
    Ok(Json(
        app.command(key, "firmware/upload", download.payload)
            .await?,
    ))
}
async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    bambu(&checked(&app, &actor, key, "firmware:read").await?)?;
    Ok(Json(
        app.command(key, "firmware/upload/status", json!({}))
            .await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_identity_separates_same_named_firmware() {
        let url = Url::parse("https://bambulab.com/a/update.bin?revision=1").unwrap();
        let path = |url: &Url, model: &str, version: &str| {
            artifact_path(
                url,
                &json!({"model":model,"version":version,"filename":"update.bin"}),
                "update.bin",
            )
        };
        let first = path(&url, "X1C", "1");
        let mut other = url.clone();
        other.set_query(Some("revision=2"));
        assert_ne!(first, path(&other, "X1C", "1"));
        assert_ne!(first, path(&url, "X1C", "2"));
        assert_ne!(first, path(&url, "P1S", "1"));
        assert!(first.ends_with("/update.bin"));
    }

    #[test]
    fn later_publisher_cannot_replace_queued_firmware() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update.bin");
        for bytes in [b"first", b"later"] {
            let guard = tempfile::NamedTempFile::new_in(dir.path())
                .unwrap()
                .into_temp_path();
            std::fs::write(&guard, bytes).unwrap();
            publish(guard, &path).unwrap();
        }
        assert_eq!(std::fs::read(path).unwrap(), b"first");
    }
}
