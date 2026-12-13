use super::*;
use super::{jobs::Source, sidecar::Output};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
};
use tempfile::TempPath;

fn duration(s: u64) -> String {
    let s = if s >= 3600 { ((s + 30) / 60) * 60 } else { s };
    let (d, h, m) = (s / 86400, (s / 3600) % 24, (s / 60) % 60);
    if d > 0 {
        format!("{d}d{h}h{m}m")
    } else if h > 0 {
        format!("{h}h{m}m")
    } else if m > 0 {
        format!("{m}m{}s", s % 60)
    } else {
        format!("{s}s")
    }
}
fn unsafe_char(c: char) -> bool {
    c.is_control() || "<>:\"/\\|?*".contains(c)
}
fn initial_material(file: &mut File) -> ApiResult<Option<String>> {
    file.rewind()?;
    let mut header = Vec::new();
    file.take(256 * 1024).read_to_end(&mut header)?;
    file.seek(SeekFrom::Start(
        file.metadata()?.len().saturating_sub(2 * 1024 * 1024),
    ))?;
    let mut tail = Vec::new();
    file.take(2 * 1024 * 1024).read_to_end(&mut tail)?;
    let head = String::from_utf8_lossy(&header);
    let tail = String::from_utf8_lossy(&tail);
    let Some(list) = tail.lines().chain(head.lines()).find_map(|s| {
        let (key, value) = s.strip_prefix(';')?.split_once('=')?;
        (key.trim() == "filament_type").then_some(value)
    }) else {
        return Ok(None);
    };
    let items: Vec<_> = list
        .split(';')
        .map(|s| s.trim().trim_matches('"'))
        .collect();
    if items.iter().any(|s| s.is_empty()) {
        return Ok(None);
    }
    let material = if items.iter().all(|v| *v == items[0]) {
        Some(items[0])
    } else {
        let index = head.lines().find_map(|s| {
            let text = s
                .strip_prefix(";VT")
                .or_else(|| s.strip_prefix('T'))
                .or_else(|| {
                    let (k, v) = s.strip_prefix(';')?.split_once('=')?;
                    matches!(k.trim(), "initial_extruder" | "initial_tool").then_some(v.trim())
                })?;
            text.split([' ', ';', '\t']).next()?.parse::<usize>().ok()
        });
        index.and_then(|i| items.get(i).copied())
    };
    Ok(material.map(|s| s.replace(unsafe_char, "_")))
}
fn output_name(name: &str, material: Option<&str>, seconds: u64, raw: bool) -> ApiResult<String> {
    let stem = if name.to_ascii_lowercase().ends_with(".gcode.3mf") {
        &name[..name.len() - 10]
    } else {
        name.rsplit_once('.').map_or(name, |(s, _)| s)
    };
    let suffix = if raw {
        material.map_or_else(
            || ".gcode".to_owned(),
            |m| format!("_{m}_{}.gcode", duration(seconds)),
        )
    } else {
        ".gcode.3mf".to_owned()
    };
    let stem = stem[..stem.floor_char_boundary(255usize.saturating_sub(suffix.len()))]
        .trim_end_matches([' ', '.']);
    if stem.is_empty() || stem.chars().any(unsafe_char) {
        return Err(ApiError::bad("Invalid sliced filename"));
    }
    Ok(format!("{stem}{suffix}"))
}

// Keep files under RAII ownership through transaction commit, including
// cancellation, conflicts, failed validation and a failed enqueue.
struct Stored {
    row: Value,
    result: Value,
    files: Vec<TempPath>,
}
fn copy_file(path: PathBuf, mut reader: impl Read) -> ApiResult<TempPath> {
    let mut dest = File::create_new(&path)?;
    let guard = TempPath::try_from_path(path)?;
    std::io::copy(&mut reader, &mut dest)?;
    dest.sync_data()?;
    Ok(guard)
}
fn stage(
    app: App,
    source: Source,
    job: &Value,
    mut output: Output,
    archive: bool,
) -> ApiResult<Stored> {
    let request = &job["request_snapshot"];
    let raw = request["destination_artifact_kind"] == "klipper_gcode";
    let size = output.file.as_file().metadata()?.len();
    if size == 0 || size > project::MAX_BYTES || output.seconds > i32::MAX as u64 {
        return Err(sidecar_error());
    }
    let mut file = output.file.reopen()?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 128 * 1024];
    let mut text = false;
    let mut first_chunk = true;
    loop {
        let len = file.read(&mut buf)?;
        if len == 0 {
            break;
        }
        let data = &buf[..len];
        if raw {
            if data.contains(&0)
                || first_chunk
                    && (data.starts_with(b"PK\x03\x04")
                        || data.starts_with(b"PK\x05\x06")
                        || data.starts_with(b"\x1f\x8b")
                        || data.starts_with(b"GCDE"))
            {
                return Err(ApiError::new(502, "Expected raw Klipper G-code"));
            }
            text |= data.iter().any(|b| !b.is_ascii_whitespace());
        }
        hash.update(data);
        first_chunk = false;
    }
    if raw && !text {
        return Err(ApiError::new(502, "Expected nonempty G-code"));
    }
    let content_hash = hex::encode(hash.finalize());
    let mut summary = if raw {
        project::Summary::default()
    } else {
        project::inspect_output(
            output.file.reopen()?,
            request["plate"].as_u64().unwrap_or(1),
        )
        .map_err(|_| ApiError::new(502, "Invalid 3MF artifact"))?
    };
    if output.grams == 0. {
        output.grams = summary.grams;
    }
    if output.mm == 0. {
        output.mm = summary.mm;
    }
    if !output.grams.is_finite() || !output.mm.is_finite() {
        return Err(sidecar_error());
    }
    let material = if raw {
        initial_material(&mut file)?
    } else {
        None
    };
    let filename = output_name(&source.filename, material.as_deref(), output.seconds, raw)?;
    let extension = if raw { "gcode" } else { "gcode.3mf" };
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let (path, thumb) = if archive {
        let printer = source.row["printer_id"]
            .as_i64()
            .map_or_else(|| "unassigned".to_owned(), |n| n.to_string());
        let dir = format!(
            "archive/{printer}/{}_sliced_{nonce}",
            chrono::Utc::now().format("%Y%m%d_%H%M%S")
        );
        (format!("{dir}/{filename}"), format!("{dir}/thumbnail.png"))
    } else {
        (
            format!("archive/library/files/{nonce}.{extension}"),
            format!("archive/library/thumbnails/{nonce}.png"),
        )
    };
    let mut result = json!({"name":filename,"print_time_seconds":output.seconds,"filament_used_g":output.grams,"filament_used_mm":output.mm,
        "used_embedded_settings":output.embedded,"embedded_settings_mismatch":output.mismatch});
    let mut metadata = if archive && source.row["extra_data"].is_object() {
        source.row["extra_data"].clone()
    } else {
        json!({})
    };
    merge(
        &mut metadata,
        fields(
            &result,
            &["print_time_seconds", "filament_used_g", "filament_used_mm"],
        ),
    );
    if raw {
        metadata["destination_artifact_kind"] = json!("klipper_gcode");
    }
    if output.embedded {
        metadata["used_embedded_settings"] = json!(true);
    }
    if source.kind == "calibration_session" {
        metadata["calibration_session_id"] = json!(source.id);
        metadata["calibration_step"] = request["calibration"]["step"].clone();
    } else {
        metadata[format!("sliced_from_{}_id", source.kind)] = json!(source.id);
    }
    if let Some(model) = summary.settings["printer_model"].as_str() {
        metadata["sliced_for_model"] = json!(
            model
                .trim_start_matches("Bambu Lab ")
                .chars()
                .take(50)
                .collect::<String>()
        );
    }
    if !summary.materials.is_empty() {
        metadata["filament_type"] = json!(
            summary
                .materials
                .join(", ")
                .chars()
                .take(50)
                .collect::<String>()
        );
    }
    if !summary.colors.is_empty() {
        metadata["filament_color"] = json!(
            summary
                .colors
                .join(", ")
                .chars()
                .take(200)
                .collect::<String>()
        );
    }
    if let Some(bed) = summary.settings["curr_bed_type"].as_str() {
        metadata["bed_type"] = json!(bed);
    }
    for k in ["layer_height", "nozzle_diameter"] {
        if let Some(n) = number(&summary.settings[k]) {
            metadata[k] = json!(n);
        }
    }
    if (archive || summary.preview.is_none())
        && !raw
        && let Some(path) = source.path
        && let Ok(src) = File::open(path)
        && let Ok(info) = project::inspect(src, request["plate"].as_u64().unwrap_or(1))
        && info.preview.is_some()
    {
        summary.preview = info.preview;
    }
    let mut files = Vec::new();
    let mut row = json!({"filename":filename,"file_path":path,"file_size":size,"created_by_id":job["owner_id"]});
    if archive {
        merge(
            &mut row,
            fields(
                &source.row,
                &[
                    "printer_id",
                    "project_id",
                    "filament_type",
                    "filament_color",
                    "layer_height",
                    "nozzle_diameter",
                    "sliced_for_model",
                    "bed_type",
                    "makerworld_url",
                    "designer",
                ],
            ),
        );
        if !metadata["sliced_for_model"].is_null()
            && !row["sliced_for_model"].is_null()
            && metadata["sliced_for_model"] != row["sliced_for_model"]
        {
            row["printer_id"] = Value::Null;
        }
        merge(
            &mut row,
            fields(
                &metadata,
                &[
                    "sliced_for_model",
                    "bed_type",
                    "filament_type",
                    "filament_color",
                    "layer_height",
                    "nozzle_diameter",
                ],
            ),
        );
        let suffix = " (re-sliced)";
        let print_name = source.row["print_name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(filename.trim_end_matches(if raw { ".gcode" } else { ".gcode.3mf" }));
        result["name"] = json!(format!(
            "{}{suffix}",
            print_name
                .chars()
                .take(255 - suffix.len())
                .collect::<String>()
        ));
        merge(
            &mut row,
            json!({"print_name":result["name"],"content_hash":content_hash,"extra_data":metadata,
            "print_time_seconds":output.seconds,"filament_used_grams":(output.grams>0.).then_some(output.grams)}),
        );
    } else {
        merge(
            &mut row,
            json!({"folder_id":source.row["folder_id"],"file_type":extension,"file_hash":content_hash,"file_metadata":metadata,"source_type":"sliced"}),
        );
    }
    for (name, data) in [(&path, None), (&thumb, summary.preview)] {
        if name == &thumb && data.is_none() {
            continue;
        }
        let destination = app.file(name)?;
        let parent = destination
            .parent()
            .ok_or_else(|| ApiError::internal("Invalid output path"))?;
        std::fs::create_dir_all(parent)?;
        if let Some(bytes) = data {
            files.push(copy_file(destination, bytes.as_slice())?);
            row["thumbnail_path"] = json!(name);
        } else {
            files.push(copy_file(destination, output.file.reopen()?)?);
        }
    }
    Ok(Stored { row, result, files })
}

pub(super) async fn persist(
    app: &App,
    job: &Value,
    source: Source,
    artifact: Output,
) -> ApiResult<()> {
    let key = id(job)?;
    let pipeline = job["request_snapshot"]["_pipeline"].is_object();
    if pipeline && artifact.mismatch {
        return Err(ApiError::conflict(
            "Embedded settings differ from pipeline presets",
        ));
    }
    let archive = !pipeline && source.kind == "archive";
    let root = app.clone();
    let snapshot = job.clone();
    let Stored {
        mut row,
        mut result,
        files,
    } = tokio::task::spawn_blocking(move || stage(root, source, &snapshot, artifact, archive))
        .await
        .map_err(|_| ApiError::internal("Failed to prepare slice artifact"))??;
    if pipeline {
        jobs::authority(app, job).await?;
    }
    let mut tx = app.db.begin().await?;
    let run = pipelines::linked(&mut tx, job).await?;
    if pipeline && run.is_none() {
        return Err(ApiError::conflict("Pipeline run disappeared"));
    }
    if let Some(run) = &run {
        row["file_metadata"]["sliced_via_pipeline_id"] = run["pipeline_id"].clone();
        row["file_metadata"]["sliced_via_pipeline_run_id"] = run["id"].clone();
    }
    let (table, kind) = if archive {
        ("print_archives", "archive")
    } else {
        ("library_files", "library_file")
    };
    let artifact = id(&tx.insert(table, row).await?)?;
    result[format!("{kind}_id")] = json!(artifact);
    let expires = jobs::expiry(&mut tx, key).await?;
    // A competing cancellation must also roll back the staged artifact.
    let running = json!({
        "id":key, "status":"running", "request_fingerprint":job["request_fingerprint"]
    });
    let completed = json!({
        "status":"completed", "result":result, "result_artifact_kind":kind,
        "result_artifact_id":artifact, "progress":{"stage":"Completed","total_percent":100},
        "completed_at":now(), "expires_at":expires
    });
    if tx.update_where("slice_jobs", running, completed).await? != 1 {
        return Err(ApiError::conflict("Slice job no longer running"));
    }
    if let Some(run) = &run {
        pipelines::dispatch(&mut tx, id(run)?, artifact).await?;
    }
    tx.commit().await?;
    for file in files {
        file.keep()
            .map_err(|_| ApiError::internal("Could not retain output"))?;
    }
    if let Some(run) = run {
        pipelines::publish(app, id(&run)?).await;
    }
    Ok(())
}
