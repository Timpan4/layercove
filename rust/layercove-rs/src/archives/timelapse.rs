use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{path::Path as DiskPath, process::Stdio, time::Duration};
use tempfile::{NamedTempFile, TempPath};
use tokio::{io::AsyncWriteExt, process::Command};

fn closest<'a>(videos: &'a [Value], row: &Value) -> Option<&'a Value> {
    let name = string(row, "filename")
        .trim_end_matches(".3mf")
        .to_lowercase();
    if !name.is_empty()
        && let Some(v) = videos
            .iter()
            .find(|f| string(f, "name").to_lowercase().contains(&name))
    {
        return Some(v);
    }
    if let Some(start) = timestamp(string(row, "started_at")) {
        let re =
            regex::Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}_[0-9]{2}-[0-9]{2}-[0-9]{2}").ok()?;
        let mut candidates = videos
            .iter()
            .filter_map(|f| {
                let date = re.find(string(f, "name"))?;
                let at = NaiveDateTime::parse_from_str(date.as_str(), "%Y-%m-%d_%H-%M-%S")
                    .ok()?
                    .and_utc();
                let delta = [0, 8, -8, 7, -7, 1, -1]
                    .into_iter()
                    .map(|offset| (at - start - TimeDelta::hours(offset)).abs())
                    .min()?;
                (delta <= TimeDelta::hours(4)).then_some((delta, f))
            })
            .collect::<Vec<_>>();
        candidates.sort_by_key(|(delta, _)| *delta);
        if let Some((best, item)) = candidates.first()
            && candidates
                .get(1)
                .is_none_or(|(second, _)| *second - *best >= TimeDelta::minutes(15))
        {
            return Some(item);
        }
    }
    let end =
        timestamp(string(row, "completed_at")).or_else(|| timestamp(string(row, "created_at")))?;
    let near = videos
        .iter()
        .filter_map(|v| Some(((timestamp(string(v, "mtime"))? - end).abs(), v)))
        .min_by_key(|(delta, _)| *delta);
    if let Some((dt, file)) = near
        && dt < TimeDelta::hours(2)
    {
        return Some(file);
    }
    if videos.len() == 1 && Utc::now() - end < TimeDelta::hours(1) {
        return videos.first();
    }
    None
}
async fn remote(app: &App, actor: &Actor, i: i64, filename: Option<&str>) -> Data {
    actor.require("archives:update_all")?;
    let a = app.db.get(ARCHIVES, i).await?;
    authorize(actor, &a, "archives:update")?;
    if filename.is_none() && !string(&a, "timelapse_path").is_empty() {
        return Ok(Json(
            json!({"status":"exists","message":"Timelapse already attached"}),
        ));
    }
    let printer = a["printer_id"]
        .as_i64()
        .ok_or_else(|| ApiError::bad("Archive has no associated printer"))?;
    actor.printer(printer)?;
    let p = app.db.get("printers", printer).await?;
    if p["provider"] != "bambu" {
        return Err(ApiError::bad(
            "Printer does not support timelapse downloads",
        ));
    }
    let mut found = false;
    for dir in ["/timelapse", "/timelapse/video", "/record", "/recording"] {
        let list = match app.command(printer, "files", json!({"path":dir})).await {
            Ok(data) => data,
            Err(e) if e.status == StatusCode::NOT_FOUND => continue,
            Err(e) => return Err(e),
        };
        let Some(items) = list["files"].as_array().filter(|files| !files.is_empty()) else {
            continue;
        };
        found = true;
        let mut videos = items
            .iter()
            .filter(|f| {
                let name = string(f, "name");
                f["is_directory"] != true
                    && !name.contains(['\\', '/'])
                    && !name.chars().any(char::is_control)
                    && matches!(files::mime(name), "video/mp4" | "video/x-msvideo")
            })
            .map(|f| fields(f, &["name", "path", "mtime", "size"]))
            .collect::<Vec<_>>();
        let selected = if let Some(name) = filename {
            videos.iter().find(|f| f["name"] == name)
        } else {
            closest(&videos, &a)
        };
        let Some(item) = selected else {
            if filename.is_some() {
                continue;
            }
            newest(&mut videos, "mtime");
            return Ok(Json(
                json!({"status":"not_found","message":"No matching timelapse found - please select manually","available_files":videos}),
            ));
        };
        let name = string(item, "name");
        let downloaded = app
            .command(
                printer,
                "files/download",
                json!({"path":format!("{dir}/{name}")}),
            )
            .await?;
        let temp = TempPath::try_from_path(app.file(crate::required(&downloaded, "file_path")?)?)?;
        let Json(mut out) = files::remote_video(app, actor, i, temp, name).await?;
        out["message"] = json!(format!("Timelapse '{name}' attached successfully"));
        return Ok(Json(out));
    }
    if found || filename.is_some() {
        Err(ApiError::not_found("Timelapse not found on printer"))
    } else {
        Err(ApiError::internal("No timelapse directory found"))
    }
}
pub(super) async fn scan(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    remote(&app, &actor, i, None).await
}
#[derive(Deserialize)]
pub(super) struct Select {
    filename: String,
}
pub(super) async fn select(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(q): Query<Select>,
) -> Data {
    remote(&app, &actor, i, Some(&q.filename)).await
}

static ENCODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
fn program(name: &str) -> Command {
    let mut cmd = Command::new(name);
    cmd.kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-format_whitelist",
            "mov,avi,matroska,webm",
        ]);
    cmd
}
async fn run(app: &App, cmd: &mut Command, seconds: u64) -> ApiResult<Vec<u8>> {
    let _permit = ENCODERS
        .acquire()
        .await
        .map_err(|_| ApiError::unavailable("Video processor unavailable"))?;
    let output = tokio::select! {
        _=app.shutdown.cancelled()=>return Err(ApiError::unavailable("Shutting down")),
        result = tokio::time::timeout(Duration::from_secs(seconds),cmd.output()) => result
            .map_err(|_|ApiError::new(504,"Video processor timed out"))?
            .map_err(|_|ApiError::unavailable("Video processor unavailable"))?
    };
    if !output.status.success() {
        return Err(ApiError::internal("Video processing failed"));
    }
    Ok(output.stdout)
}
async fn probe(app: &App, file: &DiskPath) -> ApiResult<Value> {
    let mut cmd = program("ffprobe");
    cmd.args([
        "-of",
        "json",
        "-show_entries",
        "format=duration,size:stream=codec_type,width,height,r_frame_rate,codec_name",
    ])
    .arg(file);
    let data: Value = serde_json::from_slice(&run(app, &mut cmd, 30).await?)?;
    let streams = data["streams"]
        .as_array()
        .ok_or_else(|| ApiError::bad("Missing video streams"))?;
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .ok_or_else(|| ApiError::bad("No video track"))?;
    let fps = string(video, "r_frame_rate")
        .split_once('/')
        .and_then(|(n, d)| Some(n.parse::<f64>().ok()? / d.parse::<f64>().ok()?))
        .filter(|n| n.is_finite())
        .unwrap_or(30.);
    let duration = string(&data["format"], "duration")
        .parse::<f64>()
        .unwrap_or_default();
    Ok(json!({
        "duration":duration,
        "width":video["width"],
        "height":video["height"],
        "fps":fps,
        "codec":video["codec_name"],
        "file_size":fs::metadata(file).await?.len(),
        "has_audio":streams.iter().any(|s|s["codec_type"]=="audio")
    }))
}
async fn video(app: &App, actor: &Actor, i: i64) -> ApiResult<PathBuf> {
    files::path(app, &visible(app, actor, i).await?, "timelapse_path")
}
pub(super) async fn info(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    Ok(Json(probe(&app, &video(&app, &actor, i).await?).await?))
}
#[derive(Deserialize)]
pub(super) struct FrameQuery {
    count: Option<u32>,
    width: Option<u32>,
}
pub(super) async fn thumbnails(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(q): Query<FrameQuery>,
) -> Data {
    let count = q.count.unwrap_or(10);
    let width = q.width.unwrap_or(160);
    if !(1..=30).contains(&count) || !(80..=320).contains(&width) {
        return Err(ApiError::invalid("Invalid thumbnail count or width"));
    }
    let path = video(&app, &actor, i).await?;
    let secs = number(&probe(&app, &path).await?, "duration");
    let mut images = vec![];
    let mut times = vec![];
    if secs > 0. {
        for index in 0..count {
            let time = f64::from(index) * secs / f64::from(count);
            let mut cmd = program("ffmpeg");
            cmd.args(["-ss", &time.to_string(), "-i"]).arg(&path).args([
                "-vframes",
                "1",
                "-vf",
                &format!("scale={width}:-1"),
                "-q:v",
                "5",
                "-f",
                "image2pipe",
                "-vcodec",
                "mjpeg",
                "pipe:1",
            ]);
            let data = run(&app, &mut cmd, 30).await?;
            if !data.is_empty() {
                images.push(STANDARD.encode(data));
                times.push(time);
            }
        }
    }
    Ok(Json(json!({"thumbnails":images,"timestamps":times})))
}
async fn form_data(mut form: Multipart) -> ApiResult<(HashMap<String, String>, Option<TempPath>)> {
    let mut audio = None;
    let mut options = HashMap::new();
    while let Some(mut f) = form.next_field().await? {
        let key = f.name().unwrap_or("").to_owned();
        if key == "audio" {
            let name = f.file_name().unwrap_or("").to_ascii_lowercase();
            if ![".mp3", ".wav", ".m4a", ".aac", ".ogg"]
                .iter()
                .any(|ext| name.ends_with(ext))
            {
                return Err(ApiError::bad(
                    "Audio must be .mp3, .wav, .m4a, .aac, or .ogg",
                ));
            }
            let (file, path) = NamedTempFile::new()?.into_parts();
            let mut file = fs::File::from_std(file);
            let mut size = 0u64;
            while let Some(chunk) = f.chunk().await? {
                size += chunk.len() as u64;
                if size > files::MAX_BYTES {
                    return Err(ApiError::new(413, "Audio too large"));
                }
                file.write_all(&chunk).await?;
            }
            file.flush().await?;
            audio = Some(path);
        } else if matches!(
            key.as_str(),
            "trim_start" | "trim_end" | "speed" | "output_filename" | "save_mode"
        ) {
            let mut data = vec![];
            while let Some(chunk) = f.chunk().await? {
                if data.len() + chunk.len() > 1024 {
                    return Err(ApiError::invalid("Invalid video option"));
                }
                data.extend_from_slice(&chunk);
            }
            options.insert(
                key,
                String::from_utf8(data).map_err(|_| ApiError::invalid("Invalid video option"))?,
            );
        }
    }
    Ok((options, audio))
}
pub(super) async fn process(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    form: Multipart,
) -> Data {
    actor.require("archives:update_all")?;
    let row = app.db.get(ARCHIVES, i).await?;
    authorize(&actor, &row, "archives:update")?;
    let path = files::path(&app, &row, "timelapse_path")?;
    let (opts, audio) = form_data(form).await?;
    let parse = |k: &str, default: f64| -> ApiResult<f64> {
        match opts.get(k) {
            Some(s) => s
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.)
                .ok_or_else(|| ApiError::bad("Invalid video option")),
            None => Ok(default),
        }
    };
    let start = parse("trim_start", 0.)?;
    let end = parse("trim_end", 0.)?;
    let speed = parse("speed", 1.)?;
    if !(0.25..=4.0).contains(&speed) {
        return Err(ApiError::bad("Speed must be between 0.25 and 4.0"));
    }
    let replace = match opts.get("save_mode").map_or("new", String::as_str) {
        "replace" => true,
        "new" => false,
        _ => return Err(ApiError::bad("save_mode must be 'replace' or 'new'")),
    };
    let mut filename = opts.get("output_filename").cloned().unwrap_or_else(|| {
        format!(
            "{}_edited.mp4",
            row["print_name"].as_str().unwrap_or("timelapse")
        )
    });
    filename.retain(|c| c.is_alphanumeric() || "._- ".contains(c));
    if filename.is_empty() || filename.starts_with('.') || filename.contains("..") {
        filename = format!("timelapse_{i}_edited");
    }
    if !filename.ends_with(".mp4") {
        filename.push_str(".mp4");
    }
    let dir = path.parent().ok_or_else(absent)?;
    let target = if replace {
        path.with_extension("mp4")
    } else {
        dir.join(&filename)
    };
    let temp = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(dir)?
        .into_temp_path();
    let mut cmd = program("ffmpeg");
    cmd.args(["-y", "-ss", &start.to_string(), "-i"]).arg(&path);
    if let Some(audio) = audio.as_ref() {
        cmd.args([
            "-protocol_whitelist",
            "file,pipe",
            "-format_whitelist",
            "mp3,wav,mov,aac,ogg",
            "-i",
        ])
        .arg(audio)
        .args(["-map", "0:v", "-map", "1:a", "-shortest"]);
    }
    if end > start {
        cmd.args(["-t", &((end - start) / speed).to_string()]);
    }
    if speed != 1. {
        cmd.args(["-vf", &format!("setpts=PTS/{speed}")]);
        if audio.is_none() {
            cmd.args([
                "-af",
                &format!("atempo={},atempo={}", speed.sqrt(), speed.sqrt()),
            ]);
        }
    }
    cmd.args([
        "-c:v",
        "libx264",
        "-preset",
        "fast",
        "-crf",
        "23",
        "-c:a",
        "aac",
        "-b:a",
        "128k",
        "-movflags",
        "+faststart",
    ])
    .arg(&temp);
    run(&app, &mut cmd, 1800).await?;
    let mut tx = app.db.begin().await?;
    let current = writable(&mut tx, &actor, i, "archives:update").await?;
    if current["timelapse_path"] != row["timelapse_path"] {
        return Err(ApiError::conflict("Timelapse changed during processing"));
    }
    let (message, output) = if replace {
        let mut output = row["timelapse_path"].clone();
        if target != path {
            if target.exists() {
                return Err(ApiError::conflict(
                    "A different file already uses this name",
                ));
            }
            output = json!(files::relative(&app, &target)?);
            tx.update(ARCHIVES, i, json!({"timelapse_path":output}))
                .await?;
        }
        ("Timelapse replaced successfully".to_owned(), output)
    } else {
        let rel = target
            .strip_prefix(app.data_dir.canonicalize()?)
            .map_err(|_| ApiError::bad("Invalid output path"))?;
        (format!("Saved as {filename}"), json!(rel))
    };
    files::commit_file(tx, replace.then_some(path.as_path()), Some((temp, &target))).await?;
    Ok(Json(
        json!({"status":"completed","message":message,"output_path":output}),
    ))
}
