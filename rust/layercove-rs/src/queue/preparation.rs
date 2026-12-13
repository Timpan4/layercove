//! Optional Bambu preparation runs only on the task that acquired the dispatch
//! claim. Neither a worker restart nor a timeout replays any of these commands.
use super::*;
use openssl::hash::{Hasher, MessageDigest};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::LazyLock;
use tempfile::NamedTempFile;
use tokio::time::{Duration, Instant};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn chamber_target(item: &Value, status: &Value, configured: &Value) -> i64 {
    if let Some(target) = item["preheat_chamber_target_override"].as_i64() {
        return target.clamp(0, 60);
    }
    array(&status["ams"])
        .iter()
        .flat_map(|u| array(&u["tray"]))
        .filter_map(|t| {
            let kind = text(&t["tray_type"])
                .split_whitespace()
                .next()?
                .to_ascii_uppercase();
            if configured.is_object() {
                configured[&kind]
                    .as_i64()
                    .or_else(|| configured["DEFAULT"].as_i64())
                    .or_else(|| configured["default"].as_i64())
            } else {
                Some(match kind.as_str() {
                    "PETG-CF" => 40,
                    "ABS" | "ASA" => 45,
                    "PA" | "PC" | "PC-FR" => 50,
                    "PA-CF" => 55,
                    _ => 0,
                })
            }
        })
        .max()
        .unwrap_or_default()
        .clamp(0, 60)
}

pub(super) async fn validated_status(app: &App, pid: i64, item: &Value) -> ApiResult<Value> {
    let printer = app.db.get("printers", pid).await?;
    let status = app.status(pid).await?;
    let current = app.db.get(QUEUE, id(item)?).await?;
    if current["status"] != "printing"
        || current["printer_id"] != pid
        || current["provider_correlation_id"] != item["provider_correlation_id"]
        || !current["cancel_requested_at"].is_null()
        || current["start_reconcile_after"].is_null()
        || !scheduler::ready(&printer, &status)
        || printer["awaiting_plate_clear"] == true
        || app.shutdown.is_cancelled()
    {
        return Err(ApiError::conflict("Print preparation interrupted"));
    }
    Ok(status)
}

fn supports_airduct(model: &str) -> bool {
    let model = model
        .trim()
        .trim_start_matches("Bambu Lab ")
        .to_ascii_uppercase();
    matches!(
        source::model(&model),
        "P2S" | "N7" | "X2D" | "H2C" | "H2D" | "H2D Pro" | "H2D PRO" | "H2D-PRO" | "H2DPRO" | "H2S"
    )
}

pub(super) async fn preheat(
    app: &App,
    printer: &Value,
    item: &Value,
    archive: &Value,
) -> ApiResult<()> {
    let pid = id(printer)?;
    let Some(bed) = archive["bed_temperature"]
        .as_i64()
        .filter(|n| (1..=140).contains(n))
    else {
        return Ok(());
    };
    if item["preheat_override"] == "off"
        || (item["preheat_override"] != "on" && !material::enabled(app, "preheat_enabled").await?)
    {
        return Ok(());
    }
    let wait = app
        .db
        .setting("preheat_max_wait_seconds")
        .await?
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(900)
        .clamp(60, 3600);
    let soak = app
        .db
        .setting("preheat_soak_seconds")
        .await?
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(300)
        .min(1800);
    let configured = app
        .db
        .setting("preheat_filament_targets")
        .await?
        .and_then(|v| serde_json::from_str::<Value>(&v).ok())
        .unwrap_or_default();
    let status = validated_status(app, pid, item).await?;
    let chamber = chamber_target(item, &status, &configured);
    let deadline = Utc::now() + chrono::Duration::seconds(i64::from(wait + soak) + 270);
    let filter = json!({"id":item["id"],"printer_id":pid,"status":"printing","provider_correlation_id":item["provider_correlation_id"],"cancel_requested_at":null});
    if app
        .db
        .update_where(
            QUEUE,
            filter.clone(),
            json!({"start_reconcile_after":deadline}),
        )
        .await?
        != 1
    {
        return Err(ApiError::conflict("Print preparation interrupted"));
    }
    app.command(pid, "temperature/bed", json!({"target":bed}))
        .await?;
    // The flap retains its previous setting independently of the heater. Even
    // printers without an active chamber heater (P2S) can need it closed.
    let live = validated_status(app, pid, item).await?;
    if supports_airduct(text(&printer["model"])) && live["airduct_mode"] != i64::from(chamber > 0) {
        let mode = if chamber > 0 { "heating" } else { "cooling" };
        if let Err(e) = app.command(pid, "airduct-mode", json!({"mode":mode})).await {
            tracing::warn!(printer_id=pid, mode, status=?e.status, "Preheat airduct adjustment failed");
        }
    }
    if chamber > 0 && live["supports_chamber_heater"] == true {
        validated_status(app, pid, item).await?;
        app.command(pid, "temperature/chamber", json!({"target":chamber}))
            .await?;
    }
    let deadline = Instant::now() + Duration::from_secs(wait.into());
    let mut soaking = None;
    loop {
        let live = validated_status(app, pid, item).await?;
        let temps = &live["temperatures"];
        let at_target = temps["bed"].as_f64().is_some_and(|t| t >= (bed - 2) as f64)
            && temps["chamber"]
                .as_f64()
                .is_none_or(|t| t >= (chamber - 2) as f64);
        let time = Instant::now();
        if (at_target || time >= deadline) && soaking.is_none() {
            soaking = Some(time + Duration::from_secs(soak.into()));
        }
        if soaking.is_some_and(|end| time >= end) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    if app
        .db
        .update_where(
            QUEUE,
            filter,
            json!({"start_reconcile_after":Utc::now()+chrono::Duration::seconds(270)}),
        )
        .await?
        != 1
    {
        return Err(ApiError::conflict("Print preparation interrupted"));
    }
    Ok(())
}

pub(super) async fn inject(
    app: &App,
    item: &Value,
    printer: &Value,
    archive: &Value,
) -> ApiResult<Option<NamedTempFile>> {
    if item["gcode_injection"] != true {
        return Ok(None);
    }
    let Some(raw) = app.db.setting("gcode_snippets").await? else {
        return Ok(None);
    };
    let settings: Value = serde_json::from_str(&raw)?;
    let config = &settings[text(&printer["model"])];
    let start = text(&config["start_gcode"]).trim().to_owned();
    let end = text(&config["end_gcode"]).trim().to_owned();
    if start.is_empty() && end.is_empty() {
        return Ok(None);
    }
    let path = app.file(text(&archive["file_path"]))?;
    let root = app.data_dir.clone();
    let plate = item["plate_id"].as_i64().unwrap_or(1);
    let stop = app.shutdown.clone();
    tokio::task::spawn_blocking(move || rewrite(root, path, plate, start, end, stop))
        .await
        .map_err(|_| invalid())?
        .map(Some)
}
fn invalid() -> ApiError {
    ApiError::bad("Unable to prepare the selected 3MF plate")
}

fn substitute(s: &str, header: &BTreeMap<String, String>) -> String {
    static VARIABLE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\{([a-zA-Z_][a-zA-Z0-9_]*)\}")
            .expect("constant header placeholder pattern")
    });
    VARIABLE
        .replace_all(s, |c: &regex::Captures<'_>| {
            let key = match &c[1] {
                "max_layer_z" | "max_print_height" => "max_z_height",
                "total_layers" => "total_layer_number",
                k => k,
            };
            header
                .get(&c[1])
                .or_else(|| header.get(key))
                .cloned()
                .unwrap_or_else(|| c[0].to_owned())
        })
        .into_owned()
}

fn rewrite(
    root: PathBuf,
    path: PathBuf,
    plate: i64,
    start: String,
    end: String,
    stop: tokio_util::sync::CancellationToken,
) -> ApiResult<NamedTempFile> {
    const LIMIT: u64 = 1024 * 1024 * 1024;
    let mut input = ZipArchive::new(std::fs::File::open(path)?).map_err(|_| invalid())?;
    let target = format!("Metadata/plate_{plate}.gcode");
    let checksum = format!("{target}.md5");
    let mut tmp = tempfile::Builder::new()
        .prefix("queue-")
        .suffix(".3mf")
        .tempfile_in(root)?;
    let mut output = ZipWriter::new(&mut tmp);
    for i in 0..input.len() {
        if stop.is_cancelled() {
            return Err(invalid());
        }
        let entry = input.by_index(i).map_err(|_| invalid())?;
        let name = entry.name().map_err(|_| invalid())?;
        if name != target && name != checksum {
            output.raw_copy_file(entry).map_err(|_| invalid())?;
        }
    }
    let part = input.by_name(&target).map_err(|_| invalid())?;
    if part.size() > LIMIT {
        return Err(invalid());
    }
    // Locate markers and parse the header without materializing a print-sized string.
    let mut reader = BufReader::new(part);
    let mut header = BTreeMap::new();
    let mut offset = 0;
    let mut begin = None;
    let mut finish = None;
    let mut in_header = false;
    let mut buf = Vec::new();
    loop {
        if stop.is_cancelled() {
            return Err(invalid());
        }
        buf.clear();
        let size = reader
            .by_ref()
            .take(1024 * 1024)
            .read_until(b'\n', &mut buf)?;
        if size == 0 {
            break;
        }
        if size >= 1024 * 1024 || offset > LIMIT {
            return Err(invalid());
        }
        let line = String::from_utf8_lossy(&buf);
        match line.trim() {
            "; HEADER_BLOCK_START" => in_header = true,
            "; HEADER_BLOCK_END" => in_header = false,
            "; MACHINE_START_GCODE_END" if begin.is_none() => begin = Some(offset),
            "; EXECUTABLE_BLOCK_END" if finish.is_none() => finish = Some(offset),
            s if in_header && header.len() < 512 && s.len() <= 1024 => {
                if let Some((key, value)) = s.strip_prefix(';').and_then(|s| s.split_once(':')) {
                    let key = key
                        .split('[')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase()
                        .replace(' ', "_");
                    header.insert(key, value.trim().to_owned());
                }
            }
            _ => (),
        }
        offset += u64::try_from(size).map_err(|_| invalid())?;
    }
    drop(reader);
    let begin = begin.unwrap_or(0);
    let finish = finish.unwrap_or(offset);
    if begin > finish || offset > LIMIT {
        return Err(invalid());
    }
    let mut source = input.by_name(&target).map_err(|_| invalid())?;
    output
        .start_file(&target, SimpleFileOptions::default())
        .map_err(|_| invalid())?;
    let mut digest = Hasher::new(MessageDigest::md5()).map_err(|_| invalid())?;
    let mut emit = |bytes: &[u8]| -> ApiResult<()> {
        digest.update(bytes).map_err(|_| invalid())?;
        output.write_all(bytes)?;
        Ok(())
    };
    let mut written = 0;
    let mut block = vec![0; 64 * 1024];
    for (to, snippet) in [
        (begin, start.as_str()),
        (finish, end.as_str()),
        (offset, ""),
    ] {
        while written < to {
            if stop.is_cancelled() {
                return Err(invalid());
            }
            let n = source.by_ref().take(to - written).read(&mut block)?;
            if n == 0 {
                return Err(invalid());
            }
            emit(&block[..n])?;
            written += u64::try_from(n).map_err(|_| invalid())?;
        }
        if !snippet.is_empty() {
            if to == offset {
                emit(b"\n")?;
            }
            emit(substitute(snippet, &header).as_bytes())?;
            emit(b"\n")?;
        }
    }
    let md5 = hex::encode_upper(digest.finish().map_err(|_| invalid())?);
    output
        .start_file(&checksum, SimpleFileOptions::default())
        .map_err(|_| invalid())?;
    output.write_all(md5.as_bytes())?;
    output.finish().map_err(|_| invalid())?;
    Ok(tmp)
}
