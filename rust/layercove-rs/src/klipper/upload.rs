//! Streaming HTTP upload and separate, single-attempt start.
use std::time::Duration;

use futures_util::TryStreamExt;
use reqwest::{
    Body, Method,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use tokio::{
    fs::File,
    io::AsyncReadExt,
    sync::watch,
    time::{Instant, timeout},
};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use super::{
    artifact,
    client::{
        Client, TIMEOUT, TRANSFER_TIMEOUT, checked, config, invalid_response, json_response, send,
        timed_out, transport,
    },
    files::safe_relative,
    require_state,
};
use crate::{ApiError, ApiResult, App, required};

const STARTABLE: &[&str] = &["idle", "completed", "cancelled"];

// Moonraker replies only after up to three metadata runs. Object processing
// sets a five-minute minimum per run. Zero disables the metadata deadline.
async fn reply_timeout(client: &Client) -> ApiResult<Duration> {
    let response = send(client.request(Method::GET, "/server/config").await?).await?;
    let settings = response["result"]["config"]
        .as_object()
        .ok_or_else(invalid_response)?;
    let Some(manager) = settings.get("file_manager") else {
        return Ok(TIMEOUT + Duration::from_secs(60));
    };
    let manager = manager.as_object().ok_or_else(invalid_response)?;
    let mut seconds = match manager.get("default_metadata_parser_timeout") {
        None => 20.0,
        Some(value) => value.as_f64().ok_or_else(invalid_response)?,
    };
    match manager.get("enable_object_processing") {
        Some(Value::Bool(true)) => seconds = seconds.max(300.0),
        None | Some(Value::Bool(false)) => {}
        _ => return Err(invalid_response()),
    }
    if seconds == 0.0 {
        return Ok(TRANSFER_TIMEOUT);
    }
    let limit =
        (seconds.max(0.0) * 3.0 + TIMEOUT.as_secs_f64()).min(TRANSFER_TIMEOUT.as_secs_f64());
    Duration::try_from_secs_f64(limit).map_err(|_| invalid_response())
}

async fn progress(app: &App, item: &Value, sent: u64, total: u64) {
    let Some(queue_item_id) = item["id"].as_i64() else {
        return;
    };
    let user = item["created_by_id"]
        .as_i64()
        .or_else(|| item["started_by_id"].as_i64());
    // Both counts are bounded by the 4 GiB upload limit. Reading bytes is
    // progress only; the worker waits for Moonraker's separate acknowledgement.
    let event = json!({"type":"queue_item_upload_progress","_user_id":user,
        "queue_item_id":queue_item_id,"bytes_transferred":sent,"total_bytes":total,
        "pct":(100*sent+total/2)/total});
    if app.publish(event).await.is_err() {
        tracing::debug!(queue_item_id, "Moonraker upload progress unavailable");
    }
}

async fn upload(
    app: &App,
    item: &Value,
    client: &Client,
    file: File,
    size: u64,
    name: &str,
    directory: Option<&str>,
) -> ApiResult<String> {
    let processing = reply_timeout(client).await?;
    let (counter, mut receiver) = watch::channel(0_u64);
    let stream =
        ReaderStream::with_capacity(file.take(size), artifact::CHUNK).inspect_ok(move |chunk| {
            counter.send_modify(|sent| *sent += chunk.len() as u64);
        });
    let part = Part::stream_with_length(Body::wrap_stream(stream), size)
        .file_name(name.to_owned())
        .mime_str("application/octet-stream")?;
    let mut form = Form::new().text("root", "gcodes");
    if let Some(path) = directory {
        form = form.text("path", path.to_owned());
    }
    let request = client
        .request(Method::POST, "/server/files/upload")
        .await?
        .timeout(TRANSFER_TIMEOUT)
        .multipart(form.part("file", part));
    let response = request.send();
    tokio::pin!(response);
    // Transfer progress extends the write deadline, never the overall deadline.
    // Bytes read from disk do not imply Moonraker accepted the upload.
    let mut last_update = Instant::now();
    let response = loop {
        let sent = *receiver.borrow_and_update();
        if sent == size {
            break timeout(processing, &mut response)
                .await
                .map_err(|_| timed_out())?
                .map_err(transport)?;
        }
        if sent > 0 && last_update.elapsed() >= Duration::from_millis(500) {
            progress(app, item, sent, size).await;
            last_update = Instant::now();
        }
        tokio::select! {
            result = &mut response => break result.map_err(transport)?,
            changed = receiver.changed() => if changed.is_err() {
                break timeout(TIMEOUT, &mut response).await.map_err(|_| timed_out())?.map_err(transport)?
            },
            _ = tokio::time::sleep(TIMEOUT) => return Err(timed_out())
        }
    };
    let reply = timeout(TIMEOUT, json_response(response))
        .await
        .map_err(|_| timed_out())??;
    let remote = reply["item"]["path"]
        .as_str()
        .ok_or_else(invalid_response)?;
    if *receiver.borrow() != size
        || reply["item"]["root"] != "gcodes"
        || !safe_relative(remote)
        || !remote.to_ascii_lowercase().ends_with(".gcode")
        || directory.is_some_and(|dir| remote != format!("{dir}/{name}"))
    {
        return Err(ApiError::coded(
            502,
            "invalid_response",
            "Moonraker did not confirm a safe upload path.",
        ));
    }
    progress(app, item, size, size).await;
    Ok(remote.to_owned())
}

async fn verify_queue_claim(
    app: &App,
    pid: i64,
    options: &Value,
    correlation: &str,
) -> ApiResult<()> {
    if let Some(id) = options["id"].as_i64() {
        let job = app.db.get("print_queue", id).await?;
        if job["printer_id"] != pid
            || job["provider_correlation_id"] != correlation
            || job["status"] != "printing"
            || !job["cancel_requested_at"].is_null()
        {
            return Err(ApiError::conflict(
                "Queue item cancelled or changed before print start.",
            ));
        }
    }
    Ok(())
}

pub(super) async fn run(
    app: &App,
    pid: i64,
    client: &Client,
    settings: &Value,
    payload: &Value,
    dispatch: bool,
) -> ApiResult<Value> {
    let start = match payload.get("start") {
        Some(Value::Bool(value)) => *value,
        None => false,
        _ => {
            return Err(ApiError::coded(
                400,
                "invalid_start",
                "start must be true or false.",
            ));
        }
    };
    let options = &payload["options"];
    let source = payload["filename"]
        .as_str()
        .ok_or_else(|| ApiError::bad("Filename required."))?;
    let name = artifact::filename(source, dispatch)?;
    let plate = match &options["plate_id"] {
        Value::Null => None,
        value => Some(
            value
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or_else(|| ApiError::bad("Invalid plate number."))?,
        ),
    };
    let correlation = if dispatch {
        let uuid = match &options["provider_correlation_id"] {
            Value::Null => Uuid::new_v4(),
            value => value
                .as_str()
                .and_then(|v| Uuid::parse_str(v).ok())
                .ok_or_else(|| ApiError::bad("Invalid Moonraker dispatch identity."))?,
        };
        Some(uuid.to_string())
    } else {
        None
    };
    let directory = correlation.as_ref().map(|id| format!("layercove/{id}"));
    let path = app.file(required(payload, "file_path")?)?;
    let container = dispatch
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("3mf"));
    if dispatch
        && !container
        && !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gcode"))
    {
        return Err(ApiError::bad(
            "Moonraker dispatch requires G-code or a sliced 3MF.",
        ));
    }
    require_state(app, pid, STARTABLE, start).await?;
    if let Some(id) = &correlation {
        verify_queue_claim(app, pid, options, id).await?;
    }
    let (file, size) = artifact::prepare(path, container, plate, &app.shutdown).await?;
    let remote = upload(
        app,
        options,
        client,
        file,
        size,
        &name,
        directory.as_deref(),
    )
    .await?;
    let mut uncertain = false;
    if start {
        let request = client
            .request(Method::POST, "/printer/print/start")
            .await?
            .query(&[("filename", &remote)]);
        // Upload/metadata parsing can take minutes. Recheck all mutable gates
        // after that wait and before sending the only physical start command.
        require_state(app, pid, STARTABLE, true).await?;
        if config(app, pid).await? != *settings {
            return Err(ApiError::conflict(
                "Printer configuration changed during upload.",
            ));
        }
        if let Some(id) = &correlation {
            verify_queue_claim(app, pid, options, id).await?;
        }
        uncertain = match request.send().await {
            Err(_) => true,
            Ok(response) if response.status().is_server_error() => true,
            Ok(response) => {
                let response = checked(response)?;
                !matches!(json_response(response).await,Ok(reply) if reply["result"]=="ok")
            }
        };
        if uncertain && !dispatch {
            return Err(ApiError::coded(
                502,
                "invalid_response",
                "Moonraker start was not confirmed. Check the printer before retrying.",
            ));
        }
    }
    if !dispatch {
        return Ok(json!({"success":true,"started":start,"path":remote}));
    }
    Ok(
        json!({"success":!uncertain,"started":start && !uncertain,"uncertain":uncertain,
        "filename":name,"path":remote,"provider_job_id":remote,"provider_correlation_id":correlation}),
    )
}
