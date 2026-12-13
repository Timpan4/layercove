//! Optional cumulative extrusion for split trays and interrupted jobs.
//! Stream the selected plate instead of loading the decompressed G-code.
use super::*;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Read},
    path::PathBuf,
};
use tokio::sync::Semaphore;

pub(super) async fn inspect(
    path: PathBuf,
    plate: Option<i64>,
) -> ApiResult<Option<(Value, Value)>> {
    static PARSERS: Semaphore = Semaphore::const_new(2);
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("3mf"))
    {
        return Ok(None);
    }
    let permit = PARSERS
        .acquire()
        .await
        .map_err(|_| ApiError::unavailable("Layer reader unavailable"))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        read(path, plate)
    })
    .await
    .map_err(|_| ApiError::internal("Cannot read layer metadata"))
}

fn read(path: PathBuf, plate: Option<i64>) -> Option<(Value, Value)> {
    let mut zip = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let name = if let Some(index) = plate {
        format!("Metadata/plate_{index}.gcode")
    } else {
        zip.file_names()
            .filter_map(Result::ok)
            .find(|f| f.ends_with(".gcode"))?
            .into_owned()
    };
    let mut props = json!({});
    if let Ok(settings) = zip.by_name("Metadata/project_settings.config")
        && settings.size() <= 8 * 1024 * 1024
        && let Ok(config) = serde_json::from_reader::<_, Value>(settings.take(8 * 1024 * 1024))
    {
        for (i, d) in list(&config["filament_density"])
            .iter()
            .take(256)
            .enumerate()
        {
            let density = number(d).filter(|n| *n > 0.).unwrap_or(1.24);
            let diameter = number(&config["filament_diameter"][i])
                .filter(|n| *n > 0.)
                .unwrap_or(1.75);
            props[(i + 1).to_string()] = json!({"density":density,"diameter":diameter});
        }
    }
    const LIMIT: u64 = 512 * 1024 * 1024;
    let file = zip.by_name(&name).ok()?;
    if file.size() > LIMIT {
        return None;
    }
    let mut reader = BufReader::new(file.take(LIMIT + 1));
    let mut lines = Vec::new();
    let mut current = 0u32;
    let mut active = None;
    let mut lengths = BTreeMap::<u8, f64>::new();
    let mut layers = json!({});
    let mut entries = 0;
    let mut consumed = 0u64;
    loop {
        lines.clear();
        let size = (&mut reader)
            .take(65537)
            .read_until(b'\n', &mut lines)
            .ok()?;
        if size == 0 {
            break;
        }
        consumed += u64::try_from(size).ok()?;
        if size > 65536 || consumed > LIMIT {
            return None;
        }
        let code = lines.split(|c| *c == b';').next()?;
        let Ok(line) = std::str::from_utf8(code) else {
            continue;
        };
        let mut words = line.split_ascii_whitespace();
        let Some(cmd) = words.next() else { continue };
        let arg = |letter: char| words.clone().find_map(|s| s.strip_prefix(letter));
        // Absolute E (including G92 resets) needs a position-aware parser.
        // Discard the whole partial map and let accounting use job progress.
        if cmd.eq_ignore_ascii_case("M82") {
            return None;
        }
        match cmd {
            "M73" => {
                let Some(layer) = arg('L').and_then(|v| v.parse::<u32>().ok()) else {
                    continue;
                };
                if !lengths.is_empty() {
                    entries += lengths.len();
                    if entries > 250_000 {
                        return None;
                    }
                    layers[current.to_string()] = json!(lengths);
                }
                current = layer;
            }
            "M620" => {
                if let Some(id) = arg('S').and_then(|s| {
                    s.trim_end_matches(|c: char| !c.is_ascii_digit())
                        .parse::<u8>()
                        .ok()
                }) {
                    active = (id != 255).then_some(id);
                }
            }
            "G0" | "G1" | "G2" | "G3" => {
                if let Some(id) = active
                    && let Some(delta) = arg('E')
                        .and_then(|v| v.parse::<f64>().ok())
                        .filter(|n| n.is_finite() && *n > 0.)
                {
                    *lengths.entry(id).or_default() += delta;
                }
            }
            _ => {}
        }
    }
    if lengths.is_empty() {
        return None;
    }
    layers[current.to_string()] = json!(lengths);
    Some((layers, props))
}
