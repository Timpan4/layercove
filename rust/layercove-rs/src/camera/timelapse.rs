//! Observe persisted printer snapshots under the cluster worker lease. A
//! session records its archive identity before we accept the first layer.
use super::*;
use futures_util::{StreamExt, stream::FuturesUnordered};
use serde::Serialize;
use std::{collections::HashSet, io::ErrorKind, path::Path as FsPath, process::Stdio};
use tokio::{io::AsyncWriteExt, process::Command};

#[derive(Deserialize, Serialize)]
struct Session {
    key: String,
    archive: Option<i64>,
    started_at: Value,
    layer: Option<u64>,
    checked: bool,
    frames: Uuid,
}
impl Session {
    async fn save(&self, root: &FsPath) -> ApiResult<()> {
        fs::create_dir_all(root).await?;
        fs::write(root.join("session.tmp"), serde_json::to_vec(self)?).await?;
        fs::rename(root.join("session.tmp"), root.join("session.json")).await?;
        Ok(())
    }
    async fn clear(&self, root: &FsPath) -> ApiResult<()> {
        let dir = root.join(self.frames.to_string());
        if fs::try_exists(&dir).await? {
            fs::remove_dir_all(dir).await?;
        }
        fs::remove_file(root.join("session.json")).await?;
        Ok(())
    }
}

fn identity(status: &Value) -> String {
    ["provider_correlation_id", "provider_job_id", "subtask_id"]
        .iter()
        .find_map(|k| status[k].as_str().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| print_name(status))
        .to_owned()
}

async fn archive(app: &App, pid: i64, status: &Value) -> ApiResult<Option<Value>> {
    let mut aid = status["current_archive_id"].as_i64();
    if aid.is_none()
        && let Some(correlation) = status["provider_correlation_id"].as_str()
    {
        aid = app
            .db
            .one(
                "print_queue",
                json!({"printer_id":pid,"provider_correlation_id":correlation}),
            )
            .await?
            .and_then(|row| row["archive_id"].as_i64());
    }
    if let Some(aid) = aid {
        return app
            .db
            .one(
                "print_archives",
                json!({"id":aid,"printer_id":pid,"deleted_at":null}),
            )
            .await;
    }
    let candidates = app
        .db
        .find(
            "print_archives",
            json!({"printer_id":pid,"status":"printing","deleted_at":null}),
        )
        .await?;
    let mut matches = candidates.into_iter().filter(|row| {
        !print_name(status).is_empty()
            && (row["filename"] == print_name(status) || row["print_name"] == print_name(status))
    });
    Ok(matches.next().filter(|_| matches.next().is_none()))
}

async fn check_plate(app: &App, p: &Value, status: &Value) -> ApiResult<()> {
    let pid = id(p)?;
    let light = p["provider"] == "bambu"
        && status["chamber_light"] == false
        && app
            .command(pid, "chamber-light", json!({"on":true}))
            .await
            .is_ok();
    if light {
        tokio::time::sleep(Duration::from_millis(2500)).await;
    }
    let result = plate::analyze(app, p, None, false).await;
    if light
        && app
            .command(pid, "chamber-light", json!({"on":false}))
            .await
            .is_err()
    {
        tracing::warn!(pid, "Could not restore chamber light after plate check");
    }
    let result = result?;
    if result["is_empty"] == false && result["needs_calibration"] == false {
        let latest = app.status(pid).await?;
        if !printing(&latest) || identity(&latest) != identity(status) {
            return Ok(());
        }
        let paused = app.command(pid, "pause", json!({})).await.is_ok();
        let difference = result["difference_percent"].as_f64().unwrap_or_default();
        let action = if paused {
            "Print paused."
        } else {
            "Could not pause print."
        };
        app.publish(json!({"type":"plate_not_empty","printer_id":pid,"printer_name":p["name"],
            "difference_percent":difference,"message":format!("Objects detected on build plate! {action} (Diff: {difference:.1}%)")})).await?;
    }
    Ok(())
}

async fn process(app: &App, p: Value, pid: i64) -> ApiResult<()> {
    let root = app.data_dir.join("timelapse_frames").join(pid.to_string());
    let saved: Option<Session> = match fs::read(root.join("session.json")).await {
        Ok(data) => Some(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    if saved.is_none()
        && p["plate_detection_enabled"] != true
        && p["external_camera_enabled"] != true
        && p["provider"] != "moonraker"
    {
        return Ok(());
    }
    let status = app.status(pid).await?;
    if status["connected"] != true {
        return Ok(());
    }
    let key = identity(&status);
    if !printing(&status) {
        let Some(session) = saved else { return Ok(()) };
        match status["state"].as_str() {
            Some("completed" | "FINISH" | "complete" | "COMPLETED") => {
                if let Some(aid) = session.archive
                    && session.layer.is_some()
                    && (key.is_empty() || key == session.key)
                    && status["current_archive_id"]
                        .as_i64()
                        .is_none_or(|current| current == aid)
                {
                    attach(app, &root, &session, pid, aid).await?;
                }
            }
            Some("cancelled" | "failed" | "STOPPED" | "FAILED" | "CANCELLED" | "IDLE" | "idle") => {
            }
            _ => return Ok(()),
        }
        return session.clear(&root).await;
    }
    if key.is_empty() {
        return Ok(());
    }
    let mut session = match saved {
        Some(s) if s.key == key => s,
        previous => {
            if let Some(old) = previous {
                old.clear(&root).await?;
            }
            Session {
                key,
                archive: None,
                started_at: Value::Null,
                layer: None,
                checked: false,
                frames: Uuid::new_v4(),
            }
        }
    };
    let layer = status["layer_num"].as_u64();
    let early = status["progress"].as_f64().unwrap_or_default() <= 1.0;
    if !session.checked && (layer.is_some() || !early) {
        session.checked = true;
        session.save(&root).await?;
        // Never pause a job already well underway when this worker starts.
        if p["plate_detection_enabled"] == true && layer.is_some_and(|n| n <= 1) && early {
            check_plate(app, &p, &status).await?;
        }
    }
    let Some(layer) =
        layer.filter(|&n| n > 0 && n <= 1_000_000 && session.layer.is_none_or(|last| last < n))
    else {
        return Ok(());
    };
    if session.archive.is_none() {
        let Some(row) = archive(app, pid, &status).await? else {
            return Ok(());
        };
        session.archive = Some(id(&row)?);
        session.started_at = row["started_at"].clone();
    }
    if status["current_archive_id"]
        .as_i64()
        .is_some_and(|current| Some(current) != session.archive)
    {
        return session.clear(&root).await;
    }
    session.layer = Some(layer);
    session.save(&root).await?;
    let source = capture::Source::select(app, pid, None).await?;
    if source.is_builtin() {
        return Ok(());
    }
    let frame = fanout::snapshot(app, &source).await?;
    let dir = root.join(session.frames.to_string());
    fs::create_dir_all(&dir).await?;
    fs::write(dir.join("frame.tmp"), frame).await?;
    fs::rename(
        dir.join("frame.tmp"),
        dir.join(format!("layer_{layer:07}.jpg")),
    )
    .await?;
    Ok(())
}

async fn attach(app: &App, root: &FsPath, session: &Session, pid: i64, aid: i64) -> ApiResult<()> {
    let dir = root.join(session.frames.to_string());
    if !fs::try_exists(&dir).await? {
        return Ok(());
    }
    let filters = json!({"id":aid,"printer_id":pid,"started_at":session.started_at,"deleted_at":null,"timelapse_path":null});
    if app
        .db
        .one("print_archives", filters.clone())
        .await?
        .is_none()
    {
        return Ok(());
    }
    let mut entries = fs::read_dir(&dir).await?;
    let mut paths = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        if entry.file_type().await?.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|s| s.starts_with("layer_") && s.ends_with(".jpg"))
        {
            paths.push(entry.path());
        }
    }
    if paths.is_empty() {
        return Ok(());
    }
    paths.sort_unstable();
    let relative = format!("timelapse_frames/{pid}/layer_{}.mp4", session.frames);
    let movie = app.data_dir.join(&relative);
    let tmp = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(root)?
        .into_temp_path();
    let mut child = Command::new("ffmpeg")
        .kill_on_drop(true)
        .args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "image2pipe",
            "-framerate",
            "30",
            "-vcodec",
            "mjpeg",
            "-i",
            "pipe:0",
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-threads",
            "2",
            "-crf",
            "23",
            "-movflags",
            "+faststart",
        ])
        .arg(&tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().ok_or_else(no_frame)?;
    let encode = async {
        for path in paths {
            let mut file = fs::File::open(path).await?;
            tokio::io::copy(&mut file, &mut input).await?;
        }
        input.shutdown().await?;
        drop(input);
        if !child.wait().await?.success() {
            return Err(ApiError::internal("Could not encode timelapse"));
        }
        Ok(())
    };
    timeout(Duration::from_secs(300), encode)
        .await
        .map_err(|_| ApiError::unavailable("Timelapse encoding timed out"))??;
    tmp.persist(&movie).map_err(|e| e.error)?;
    // Re-check the original print and attachment under the atomic update, since a
    // reprint, upload or deletion may have happened during encoding.
    if app
        .db
        .update_where(
            "print_archives",
            filters,
            json!({"timelapse_path":relative}),
        )
        .await?
        == 0
    {
        fs::remove_file(movie).await?;
    }
    Ok(())
}

pub(super) async fn run(app: &App) -> ApiResult<()> {
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut active = HashSet::new();
    let mut work = FuturesUnordered::new();
    loop {
        tokio::select! {
            _=interval.tick()=>{
                for printer in app.db.list("printers").await?{
                    let pid=id(&printer)?;
                    if active.insert(pid){
                        work.push(async move{(pid,process(app,printer,pid).await)});
                    }
                }
            },
            Some((pid,result))=work.next(),if !work.is_empty()=>{
                active.remove(&pid);
                if result.is_err(){tracing::warn!(printer_id=pid,"Camera automation failed");}
            }
        }
    }
}

#[tokio::test]
async fn unknown_layer_defers_plate_check_until_layer_one() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let server = crate::testing::Server::start().await;
    let app = &server.app;
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/still", socket.local_addr().unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let routes = axum::Router::new().route(
        "/still",
        axum::routing::get(move || async move {
            count.fetch_add(1, Ordering::SeqCst);
            capture::encode(&image::DynamicImage::new_rgb8(160, 120), 85).unwrap()
        }),
    );
    let mut tasks = tokio::task::JoinSet::new();
    tasks.spawn(async move { axum::serve(socket, routes).await.unwrap() });
    let printer = app.db.insert("printers",json!({"id":1,"name":"Test","plate_detection_enabled":true,"external_camera_enabled":true,"external_camera_type":"snapshot","external_camera_url":url})).await.unwrap();
    let calibration: Value = server
        .client
        .post(server.url("/api/v1/printers/1/camera/plate-detection/calibrate"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(calibration["success"], true);
    for (layer, expected) in [(None, 1), (Some(1), 2), (Some(1), 2)] {
        app.db.upsert("printer_snapshots",json!({"printer_id":1}),json!({"status":{"connected":true,"state":"RUNNING","current_print":"test","layer_num":layer}})).await.unwrap();
        network::test_scope(process(app, printer.clone(), 1))
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), expected);
    }
}
