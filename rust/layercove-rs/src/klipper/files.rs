//! File commands are confined to Moonraker's gcodes root.
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use super::{
    artifact::MAX_BYTES,
    client::{
        Client, TIMEOUT, TRANSFER_TIMEOUT, checked, invalid_response, send, timed_out, transport,
    },
};
use crate::{ApiError, ApiResult, App};

pub(super) fn safe_relative(path: &str) -> bool {
    !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}

fn modified(value: &Value) -> ApiResult<String> {
    let time = Duration::try_from_secs_f64(value.as_f64().ok_or_else(invalid_response)?)
        .map_err(|_| invalid_response())?;
    let seconds = i64::try_from(time.as_secs()).map_err(|_| invalid_response())?;
    DateTime::<Utc>::from_timestamp(seconds, time.subsec_nanos())
        .map(|date| date.to_rfc3339())
        .ok_or_else(invalid_response)
}

async fn directory(client: &Client, path: &str, storage: bool) -> ApiResult<Value> {
    let root = format!("gcodes{path}");
    let response = send(
        client
            .request(Method::GET, "/server/files/directory")
            .await?
            .query(&[("path", root.trim_end_matches('/'))]),
    )
    .await?;
    let data = &response["result"];
    if data["root_info"]["name"] != "gcodes" {
        return Err(invalid_response());
    }
    let mut usage = json!({});
    for key in ["used", "free", "total"] {
        if key == "total" && data["disk_usage"][key].is_null() {
            continue;
        }
        usage[key] = json!(
            data["disk_usage"][key]
                .as_u64()
                .ok_or_else(invalid_response)?
        );
    }
    if storage {
        return Ok(json!({"used_bytes":usage["used"],"free_bytes":usage["free"]}));
    }
    let mut files = Vec::new();
    for (group, key) in [("dirs", "dirname"), ("files", "filename")] {
        for entry in data[group].as_array().ok_or_else(invalid_response)? {
            let name = entry[key]
                .as_str()
                .filter(|s| !s.contains('/') && safe_relative(s))
                .ok_or_else(invalid_response)?;
            match entry["permissions"].as_str() {
                Some("") => continue,
                Some("r" | "rw") => {}
                _ => return Err(invalid_response()),
            }
            files.push(json!({"name":name,"path":format!("{}/{name}",path.trim_end_matches('/')),
                "is_directory":group=="dirs","size":entry["size"].as_u64().ok_or_else(invalid_response)?,
                "mtime":modified(&entry["modified"])?,"permissions":entry["permissions"]}));
        }
    }
    Ok(json!({"path":path,"files":files,"disk_usage":usage}))
}

fn media_type(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "3mf" => "application/vnd.ms-package.3dmanufacturing-3dmodel+xml",
        "gcode" | "txt" => "text/plain",
        "mp4" => "video/mp4",
        "avi" => "video/x-msvideo",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

async fn download(app: &App, client: &Client, relative: &str) -> ApiResult<Value> {
    let request = client
        .file_request(Method::GET, relative)
        .await?
        .timeout(TRANSFER_TIMEOUT);
    let mut response = checked(
        tokio::time::timeout(TIMEOUT, request.send())
            .await
            .map_err(|_| timed_out())?
            .map_err(transport)?,
    )?;
    // The guard unlinks partial files even when the request is cancelled.
    let (file, guard) = tempfile::NamedTempFile::new_in(&app.data_dir)?.into_parts();
    let mut output = tokio::fs::File::from_std(file);
    let mut remaining = MAX_BYTES;
    while let Some(chunk) = tokio::time::timeout(TIMEOUT, response.chunk())
        .await
        .map_err(|_| timed_out())?
        .map_err(transport)?
    {
        remaining = remaining
            .checked_sub(chunk.len() as u64)
            .ok_or_else(|| ApiError::new(413, "Printer file exceeds size limit."))?;
        output.write_all(&chunk).await?;
    }
    output.flush().await?;
    drop(output);
    let name = relative.rsplit('/').next().ok_or_else(invalid_response)?;
    let path = guard
        .keep()
        .map_err(|_| ApiError::internal("Could not stage printer file."))?;
    Ok(json!({"file_path":path,"filename":name,"media_type":media_type(name)}))
}

pub(super) async fn execute(
    app: &App,
    client: &Client,
    op: &str,
    payload: &Value,
) -> ApiResult<Value> {
    let path = payload["path"].as_str().unwrap_or("/");
    if op == "storage" {
        return directory(client, "/", true).await;
    }
    if op == "files" && path == "/" {
        return directory(client, path, false).await;
    }
    let relative = path
        .strip_prefix('/')
        .filter(|p| safe_relative(p))
        .ok_or_else(|| ApiError::bad("Printer file path must stay within the G-code root."))?;
    match op {
        "files" => directory(client, path, false).await,
        "files/download" => download(app, client, relative).await,
        "files/delete" => {
            let response = send(client.file_request(Method::DELETE, relative).await?).await?;
            let result = &response["result"];
            if result["action"] != "delete_file"
                || result["item"]["root"] != "gcodes"
                || result["item"]["path"] != relative
            {
                return Err(invalid_response());
            }
            Ok(json!({"status":"deleted","path":path}))
        }
        _ => Err(ApiError::bad("Unsupported Moonraker file command.")),
    }
}
