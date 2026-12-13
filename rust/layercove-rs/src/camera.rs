//! Printer cameras, shared media, calibration and print monitoring.
mod catalog;
pub use catalog::sync_moonraker_cameras;
mod capture;
mod fanout;
mod obico;
mod plate;
mod timelapse;

use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, network, now};
use axum::{
    Extension, Json,
    body::Body,
    extract::{Path, Query},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};
use tokio::{
    fs,
    time::{Instant, timeout},
};
use url::Url;
use uuid::Uuid;

type JsonResult = ApiResult<Json<Value>>;
const CACHE: &str = "no-cache, no-store, must-revalidate";

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/printers/{printer_id}/cameras", catalog::list);
    r.post("/printers/{printer_id}/cameras/sync", catalog::sync);
    r.patch(
        "/printers/{printer_id}/cameras/{camera_id}",
        catalog::update,
    );
    r.post(
        "/printers/{printer_id}/cameras/{camera_id}/restore-as-manual",
        catalog::restore,
    );
    r.delete(
        "/printers/{printer_id}/cameras/{camera_id}",
        catalog::delete,
    );
    r.get("/printers/{printer_id}/cameras/{camera_id}/snapshot", photo);
    r.get("/printers/{printer_id}/cameras/{camera_id}/stream", stream);
    r.post("/printers/camera/stream-token", stream_token);
    r.get("/printers/{printer_id}/camera/snapshot", photo);
    r.get("/printers/{printer_id}/camera/stream", stream);
    r.get("/printers/{printer_id}/camera/stop", fanout::stop);
    r.post("/printers/{printer_id}/camera/stop", fanout::stop);
    r.get("/printers/{printer_id}/camera/status", fanout::status);
    r.get("/printers/{printer_id}/camera/test", test);
    r.post("/printers/{printer_id}/camera/diagnose", diagnose);
    r.post("/printers/{printer_id}/camera/external/test", test_external);
    r.get("/printers/{printer_id}/camera/check-plate", plate::check);
    r.get(
        "/printers/{printer_id}/camera/plate-detection/status",
        plate::status,
    );
    r.post(
        "/printers/{printer_id}/camera/plate-detection/calibrate",
        plate::calibrate,
    );
    r.delete(
        "/printers/{printer_id}/camera/plate-detection/calibrate",
        plate::clear,
    );
    r.get(
        "/printers/{printer_id}/camera/plate-detection/references",
        plate::references,
    );
    r.get(
        "/printers/{printer_id}/camera/plate-detection/references/{index}/thumbnail",
        plate::thumbnail,
    );
    r.put(
        "/printers/{printer_id}/camera/plate-detection/references/{index}",
        plate::label,
    );
    r.delete(
        "/printers/{printer_id}/camera/plate-detection/references/{index}",
        plate::delete,
    );
    r.get("/obico/status", obico::status);
    r.post("/obico/test-connection", obico::test);
    r.get("/obico/cached-frame/{nonce}", obico::cached_frame);
}

pub async fn worker(app: App) -> ApiResult<()> {
    tokio::select! {
        _=app.shutdown.cancelled()=>Ok(()),
        result=catalog::run(&app)=>result,
        result=obico::run(&app)=>result,
        result=timelapse::run(&app)=>result,
    }
}

fn view(actor: &Actor, pid: i64) -> ApiResult<()> {
    actor.require("camera:view")?;
    actor.printer(pid)
}

fn jpeg(data: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, CACHE),
        ],
        data,
    )
        .into_response()
}

fn no_frame() -> ApiError {
    ApiError::unavailable("Failed to capture frame from camera")
}

async fn stream_token(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> JsonResult {
    actor.require("camera:view")?;
    Ok(Json(
        json!({"token":crate::auth::camera_stream_token(&app,&actor).await?}),
    ))
}

#[derive(Deserialize)]
struct CameraPath {
    printer_id: i64,
    camera_id: Option<i64>,
}

#[derive(Deserialize)]
struct StreamOptions {
    fps: Option<i32>,
}

async fn stream(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(path): Path<CameraPath>,
    Query(opts): Query<StreamOptions>,
) -> ApiResult<Response> {
    view(&actor, path.printer_id)?;
    let source = capture::Source::select(&app, path.printer_id, path.camera_id).await?;
    let fps = opts.fps.unwrap_or(10).clamp(1, source.max_fps());
    fanout::stream(app, source, fps).await
}

async fn photo(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(path): Path<CameraPath>,
) -> ApiResult<Response> {
    view(&actor, path.printer_id)?;
    let source = capture::Source::select(&app, path.printer_id, path.camera_id).await?;
    let mut res = jpeg(fanout::snapshot(&app, &source).await?);
    if path.camera_id.is_none() {
        let name = format!("inline; filename=\"snapshot_{}.jpg\"", path.printer_id);
        res.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            name.parse()
                .map_err(|_| ApiError::internal("Invalid snapshot filename"))?,
        );
    }
    Ok(res)
}

/// Capture from the printer's effective camera. Internal callers must authorize the printer first.
pub async fn snapshot(app: &App, printer_id: i64) -> ApiResult<Vec<u8>> {
    let source = capture::Source::select(app, printer_id, None).await?;
    fanout::snapshot(app, &source).await
}

async fn test(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> JsonResult {
    view(&actor, pid)?;
    let printer = app.db.get("printers", pid).await?;
    let success = match capture::Source::builtin(&app, &printer) {
        Ok(source) => fanout::snapshot(&app, &source).await.is_ok(),
        Err(_) => false,
    };
    Ok(Json(if success {
        json!({"success":true,"message":"Camera connection successful"})
    } else {
        json!({"success":false,"error":"Failed to capture frame from camera. Ensure the printer is powered on, camera is enabled, and Developer Mode is active."})
    }))
}

#[derive(Deserialize)]
struct ExternalTest {
    url: String,
    camera_type: String,
}
async fn test_external(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(q): Query<ExternalTest>,
) -> JsonResult {
    view(&actor, pid)?;
    app.db.get("printers", pid).await?;
    let attempt = async {
        let source = capture::Source::external(pid, &q.camera_type, &q.url, None)?;
        capture::first(&source).await
    };
    if let Ok(Ok(bytes)) = timeout(Duration::from_secs(10), attempt).await {
        let resolution =
            image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg)
                .into_dimensions()
                .ok()
                .map(|(w, h)| format!("{w}x{h}"));
        return Ok(Json(json!({"success":true,"resolution":resolution})));
    }
    Ok(Json(
        json!({"success":false,"error":"Failed to capture frame from camera"}),
    ))
}

async fn diagnose(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> JsonResult {
    view(&actor, pid)?;
    let printer = app.db.get("printers", pid).await?;
    if printer["provider"] == "moonraker" {
        return Err(ApiError::new(
            501,
            "Moonraker camera diagnostics are unavailable",
        ));
    }
    let profile = capture::Profile::new(&printer);
    let port = profile.port();
    let mut result = json!({"printer_id":pid,"protocol":if port==322 {"rtsp"}else{"chamber_image"},"port":port,"profile":profile.label(),"overall_status":"ok","summary_code":"all_ok"});
    let stage = |name: &str, status: &str, elapsed: Duration, code: Option<&str>| json!({"name":name,"status":status,"duration_ms":elapsed.as_millis(),"code":code});
    let source = capture::Source::builtin(&app, &printer);
    if let Ok(src) = &source
        && fanout::live_frame_age(&app, src)
            .await?
            .is_some_and(|age| age < Duration::from_secs(10))
    {
        result["stages"] = json!([stage("live_stream_active", "ok", Duration::ZERO, None)]);
        result["summary_code"] = json!("live_stream_active_healthy");
        return Ok(Json(result));
    }
    let started = Instant::now();
    let host = printer["ip_address"].as_str().unwrap_or_default();
    let tcp = async {
        let peers = network::peers(host, port)
            .await
            .map_err(|_| "tcp_unreachable")?;
        tokio::net::TcpStream::connect(&peers[..])
            .await
            .map_err(|err| {
                if err.kind() == std::io::ErrorKind::ConnectionRefused {
                    "tcp_refused"
                } else {
                    "tcp_unreachable"
                }
            })
    };
    let code = timeout(Duration::from_secs(3), tcp)
        .await
        .map_or(Some("tcp_timeout"), Result::err);
    if let Some(code) = code {
        result["overall_status"] = json!("failed");
        result["summary_code"] = json!(if code == "tcp_refused" {
            "camera_port_closed"
        } else {
            "printer_unreachable"
        });
        result["stages"] = json!([
            stage("tcp_reachable", "failed", started.elapsed(), Some(code)),
            stage("first_frame", "skipped", Duration::ZERO, None)
        ]);
    } else {
        let tcp = stage("tcp_reachable", "ok", started.elapsed(), None);
        let start = Instant::now();
        let ok = match source {
            Ok(src) => fanout::snapshot(&app, &src).await.is_ok(),
            Err(_) => false,
        };
        if !ok {
            result["overall_status"] = json!("failed");
            result["summary_code"] = json!("no_frame");
        }
        result["stages"] = json!([
            tcp,
            stage(
                "first_frame",
                if ok { "ok" } else { "failed" },
                start.elapsed(),
                (!ok).then_some("no_frame")
            )
        ]);
    }
    Ok(Json(result))
}

// Bound actual bytes, including chunked responses with no Content-Length.
async fn body(mut resp: reqwest::Response, limit: usize) -> ApiResult<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| no_frame())? {
        if chunk.len() > limit - out.len() {
            return Err(ApiError::bad("Camera response too large"));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn printing(status: &Value) -> bool {
    status["connected"] == true
        && matches!(
            status["state"].as_str(),
            Some("printing" | "RUNNING" | "PRINTING")
        )
}

fn print_name(status: &Value) -> &str {
    ["current_print", "subtask_name", "gcode_file", "filename"]
        .into_iter()
        .find_map(|k| status[k].as_str().filter(|s| !s.is_empty()))
        .unwrap_or_default()
}
