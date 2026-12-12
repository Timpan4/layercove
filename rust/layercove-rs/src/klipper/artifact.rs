//! Validate the selected plate before initiating any printer I/O.
use std::{
    fs::File,
    io::{BufRead, BufReader, BufWriter, Read, Seek, Write},
    path::PathBuf,
};

use serde_json::Value;
use tokio_util::sync::CancellationToken;
use zip::{read::ZipFile, unstable::read::ZipIterable};

use crate::{ApiError, ApiResult};

pub(super) const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_METADATA: u64 = 8 * 1024 * 1024;
pub(super) const CHUNK: usize = 64 * 1024;

fn unsafe_char(ch: char) -> bool {
    ch.is_control() || r#"<>:"/\|?*"#.contains(ch)
}

pub(super) fn filename(name: &str, dispatch: bool) -> ApiResult<String> {
    if !dispatch {
        if name.len() > 255
            || name.chars().any(unsafe_char)
            || !name.to_ascii_lowercase().ends_with(".gcode")
        {
            return Err(ApiError::coded(
                400,
                "invalid_filename",
                "Moonraker requires a single .gcode filename.",
            ));
        }
        return Ok(name.to_owned());
    }
    // Normalize legacy queue names. Preserve spaces and one complete UTF-8 suffix.
    let mut stem = name.rsplit(['/', '\\']).next().unwrap_or_default();
    while let Some((base, ext)) = stem.rsplit_once('.') {
        if !ext.eq_ignore_ascii_case("3mf") && !ext.eq_ignore_ascii_case("gcode") {
            break;
        }
        stem = base;
    }
    let stem = stem.replace(unsafe_char, "_");
    let stem = stem.trim_matches([' ', '.', '_']);
    let stem =
        stem[..stem.floor_char_boundary(255 - ".gcode".len())].trim_end_matches([' ', '.', '_']);
    Ok(format!(
        "{}.gcode",
        if stem.is_empty() { "print" } else { stem }
    ))
}

fn invalid() -> ApiError {
    ApiError::bad(
        "Could not read the selected 3MF plate. Re-slice the model for this Klipper printer.",
    )
}

fn incompatible() -> ApiError {
    ApiError::bad(
        "Cannot confirm this 3MF contains compatible Klipper G-code. Re-slice the model for this printer.",
    )
}

fn size_limit() -> ApiError {
    ApiError::coded(
        413,
        "upload_too_large",
        "G-code exceeds the Moonraker upload size limit.",
    )
}

fn validate_text(data: &[u8]) -> ApiResult<()> {
    if data.trim_ascii().is_empty()
        || data.contains(&0)
        || data.starts_with(b"PK\x03\x04")
        || data.starts_with(b"PK\x05\x06")
        || data.starts_with(b"\x1f\x8b")
        || data.starts_with(b"GCDE")
    {
        return Err(ApiError::bad(
            "Expected raw text G-code, received empty or packaged/binary data.",
        ));
    }
    Ok(())
}

fn project_flavor(member: ZipFile<'_, File>) -> ApiResult<bool> {
    if member.size() > MAX_METADATA || !member.is_file() {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    member
        .take(MAX_METADATA + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_METADATA {
        return Err(invalid());
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    match data.as_object().ok_or_else(invalid)?.get("gcode_flavor") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(flavor)) if flavor.trim().eq_ignore_ascii_case("klipper") => Ok(true),
        _ => Err(incompatible()),
    }
}

fn plate_number(path: &str) -> Option<u64> {
    let name = path.strip_prefix("Metadata/").unwrap_or(path);
    let number = name.strip_prefix("plate_")?.strip_suffix(".gcode")?;
    if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse().ok()
}

fn extract(file: File, plate: Option<u64>, cancel: &CancellationToken) -> ApiResult<File> {
    // Keep only the two selected entries. A container can have many unrelated
    // parts and duplicate names must remain visible for ambiguity checks.
    let mut bundle = ZipIterable::try_new(file, Default::default())
        .map_err(|_| invalid())?
        .enforce_header_consistency(true);
    let entries = bundle.files().map_err(|_| invalid())?;
    let mut metadata = None;
    let mut selected = None;
    for entry in entries.by_ref() {
        if cancel.is_cancelled() {
            return Err(ApiError::unavailable("Plate preparation interrupted."));
        }
        let entry = entry.map_err(|_| invalid())?;
        let name = entry.name().map_err(|_| invalid())?;
        if name == "Metadata/project_settings.config" {
            if metadata.replace(entry).is_some() {
                return Err(invalid());
            }
        } else if let Some(number) = plate_number(&name)
            && plate.is_none_or(|id| id == number)
            && selected.replace(entry).is_some()
        {
            return Err(ApiError::bad("Select exactly one G-code plate."));
        }
    }
    let mut klipper = if let Some(entry) = metadata {
        project_flavor(
            entry
                .with_reader(entries.reader_mut(), Default::default())
                .map_err(|_| invalid())?,
        )?
    } else {
        false
    };
    let member = selected
        .ok_or_else(|| ApiError::bad("Selected plate has no G-code."))?
        .with_reader(entries.reader_mut(), Default::default())
        .map_err(|_| invalid())?;
    if member.size() > MAX_BYTES {
        return Err(size_limit());
    }
    if member.size() == 0 || !member.is_file() {
        return Err(invalid());
    }
    let expected = member.size();
    let mut input = BufReader::with_capacity(CHUNK, member);
    let mut output = BufWriter::with_capacity(CHUNK, tempfile::tempfile()?);
    let mut line = Vec::new();
    let mut total = 0;
    let mut beginning = true;
    loop {
        if cancel.is_cancelled() {
            return Err(ApiError::unavailable("Plate preparation interrupted."));
        }
        line.clear();
        // Limit even a single unterminated line, and count actual decompressed bytes.
        let count = input
            .by_ref()
            .take(CHUNK as u64)
            .read_until(b'\n', &mut line)
            .map_err(|_| invalid())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > expected {
            return Err(invalid());
        }
        let trimmed = line.trim_ascii();
        if !trimmed.is_empty() {
            validate_text(trimmed)?;
        }
        if beginning
            && let Some(comment) = trimmed.strip_prefix(b";")
            && let Some(flavor) = comment.trim_ascii_start().strip_prefix(b"gcode_flavor")
            && let Some(value) = flavor.trim_ascii_start().strip_prefix(b"=")
        {
            if !value.trim_ascii().eq_ignore_ascii_case(b"klipper") {
                return Err(incompatible());
            }
            klipper = true;
        }
        beginning = line.ends_with(b"\n");
        output.write_all(&line)?;
    }
    if total != expected {
        return Err(invalid());
    }
    if !klipper {
        return Err(incompatible());
    }
    output.into_inner().map_err(|_| invalid())
}

pub(super) async fn prepare(
    path: PathBuf,
    container: bool,
    plate: Option<u64>,
    shutdown: &CancellationToken,
) -> ApiResult<(tokio::fs::File, u64)> {
    let cancel = shutdown.child_token();
    let _guard = cancel.clone().drop_guard();
    let (file, size) = tokio::task::spawn_blocking(move || {
        let file = File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(ApiError::bad("G-code source is not a file."));
        }
        let mut file = if container {
            extract(file, plate, &cancel)?
        } else {
            file
        };
        let size = file.metadata()?.len();
        if size > MAX_BYTES {
            return Err(size_limit());
        }
        file.rewind()?;
        let mut prefix = Vec::new();
        (&mut file).take(CHUNK as u64).read_to_end(&mut prefix)?;
        validate_text(&prefix)?;
        file.rewind()?;
        Ok((file, size))
    })
    .await
    .map_err(|_| ApiError::internal("G-code preparation failed."))??;
    Ok((tokio::fs::File::from_std(file), size))
}
