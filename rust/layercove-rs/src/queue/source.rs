use super::*;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, io::Read, path::PathBuf};
use tokio::sync::Semaphore;

pub(super) const DETAILS: &[&str] = &[
    "print_time_seconds",
    "filament_used_grams",
    "filament_type",
    "filament_color",
    "layer_height",
    "nozzle_diameter",
    "sliced_for_model",
    "bed_type",
];

pub(super) fn key(row: &Value) -> ApiResult<(&'static str, i64)> {
    if let Some(i) = row["archive_id"].as_i64() {
        Ok((ARCHIVES, i))
    } else if let Some(i) = row["library_file_id"].as_i64() {
        Ok((LIBRARY, i))
    } else {
        Err(ApiError::bad(
            "Either archive_id or library_file_id must be provided",
        ))
    }
}
pub(super) fn metadata(src: &Value) -> &Value {
    if src.get("file_metadata").is_some() {
        &src["file_metadata"]
    } else {
        src
    }
}
pub(super) fn name(src: &Value) -> &str {
    metadata(src)["print_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| text(&src["filename"]))
}
pub(super) fn filename(src: &Value) -> ApiResult<&str> {
    let s = text(&src["filename"]);
    if s.trim().is_empty()
        || s.ends_with([' ', '.'])
        || s.len() > 255
        || s.chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return Err(ApiError::bad("Invalid print filename"));
    }
    Ok(s)
}
pub(super) fn compatible(src: &Value, printer: &Value) -> ApiResult<()> {
    let meta = if src.get("file_metadata").is_some() {
        &src["file_metadata"]
    } else {
        &src["extra_data"]
    };
    let kind = &meta["destination_artifact_kind"];
    let path = text(&src["file_path"]).to_ascii_lowercase();
    let matches = match text(&printer["provider"]) {
        "moonraker" => {
            (path.ends_with(".gcode") || path.ends_with(".3mf"))
                && (kind.is_null() || kind == "klipper_gcode")
        }
        "bambu" => path.ends_with(".3mf") && (kind.is_null() || kind == "bambu_3mf"),
        _ => false,
    };
    if matches {
        Ok(())
    } else {
        Err(ApiError::bad(
            "Source artifact is not compatible with the selected printer. Re-slice for the selected printer.",
        ))
    }
}

pub(super) fn model(value: &str) -> &str {
    let model = value.trim().trim_start_matches("Bambu Lab ").trim();
    match model {
        "X1 Carbon" | "C11" => "X1C",
        "C12" => "X1",
        "C13" => "X1E",
        "N6" => "X2D",
        "N9" => "A2L",
        "A11" | "N2S" => "A1",
        "A1 mini" | "A1M" | "A12" | "N1" | "A04" => "A1 Mini",
        "O1D" => "H2D",
        "O1E" | "O2D" => "H2D Pro",
        "O1C" | "O1C2" => "H2C",
        "O1S" => "H2S",
        _ => model,
    }
}

#[derive(Default)]
pub(crate) struct Slice {
    pub path: Option<PathBuf>,
    snapshot: Option<tempfile::TempPath>,
    pub filaments: Vec<Value>,
    pub seconds: Option<i64>,
    pub bed: Option<String>,
    pub missing_plate: bool,
}

impl Slice {
    pub(super) fn bind_path(&mut self, path: Option<PathBuf>) {
        self.path = path;
        self.snapshot = None;
    }

    pub fn detail(&self, row: &mut Value) {
        if let Some(t) = self.seconds {
            row["print_time_seconds"] = json!(t);
        }
        if let Some(s) = &self.bed {
            row["bed_type"] = json!(s);
        }
        let total: f64 = self
            .filaments
            .iter()
            .filter_map(|f| f["used_grams"].as_f64())
            .sum();
        if total > 0.0 {
            row["filament_used_grams"] = json!(total);
        }
    }
    pub async fn digest(&self) -> ApiResult<String> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| ApiError::bad("Source file is unavailable."))?;
        let mut file = tokio::fs::File::open(path).await?;
        let mut buffer = vec![0; 64 * 1024];
        let mut hash = Sha256::new();
        loop {
            let n = tokio::io::AsyncReadExt::read(&mut file, &mut buffer).await?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        Ok(hex::encode(hash.finalize()))
    }
}

pub(crate) async fn inspect(app: &App, src: &Value, plate: &Value) -> ApiResult<Slice> {
    let mut snapshot = None;
    let resolved = if src["is_external"] == true {
        crate::library::snapshot(app, src).await.map(|guard| {
            let path = guard.to_path_buf();
            snapshot = Some(guard);
            path
        })
    } else {
        app.file(text(&src["file_path"]))
    };
    let Ok(path) = resolved else {
        return Ok(Slice::default());
    };
    if !tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_file()) {
        return Ok(Slice::default());
    }
    let mut result = Slice::default();
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("3mf"))
    {
        // Limit concurrent archive decompression. The permit stays with blocking I/O on cancellation.
        static READERS: Semaphore = Semaphore::const_new(4);
        let permit = READERS
            .acquire()
            .await
            .map_err(|_| ApiError::unavailable("Metadata reader unavailable"))?;
        let source = path.clone();
        let wanted = plate.as_i64();
        let parsed = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            read_slice(source, wanted)
        })
        .await
        .map_err(|_| ApiError::internal("Cannot read plate metadata"))?;
        let Some(slice) = parsed else {
            // A present but invalid archive must never produce a confirmable advisory.
            return Ok(Slice::default());
        };
        result = slice;
    }
    result.snapshot = snapshot;
    result.path = Some(path);
    Ok(result)
}

fn member(zip: &mut zip::ZipArchive<File>, name: &str) -> Option<Vec<u8>> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let file = zip.by_name(name).ok()?;
    if file.size() > LIMIT {
        return None;
    }
    let mut data = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut data).ok()?;
    (data.len() <= 8 * 1024 * 1024).then_some(data)
}

fn attr(element: &BytesStart<'_>, key: &str) -> Option<String> {
    element
        .try_get_attribute(key)
        .ok()??
        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
        .ok()
        .map(|s| s.into_owned())
}

#[derive(Default)]
struct Plate {
    index: Option<i64>,
    seconds: Option<i64>,
    bed: Option<String>,
    slots: Vec<(usize, Option<usize>, Value)>,
}
fn read_slice(path: PathBuf, wanted: Option<i64>) -> Option<Slice> {
    let mut zip = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    if let Some(index) = wanted
        && !zip
            .by_name(&format!("Metadata/plate_{index}.gcode"))
            .is_ok_and(|entry| entry.is_file() && entry.size() > 0)
    {
        return Some(Slice {
            missing_plate: true,
            ..Slice::default()
        });
    }
    let settings = if zip
        .index_for_name("Metadata/project_settings.config")
        .is_some()
    {
        let bytes = member(&mut zip, "Metadata/project_settings.config")?;
        let settings: Value = serde_json::from_slice(&bytes).ok()?;
        settings.as_object()?;
        settings
    } else {
        Value::Null
    };
    if zip.index_for_name("Metadata/slice_info.config").is_none() {
        return Some(Slice::default());
    }
    let xml = member(&mut zip, "Metadata/slice_info.config")?;
    let map = array(&settings["physical_extruder_map"]);
    let active: Vec<_> = array(&settings["extruder_nozzle_stats"])
        .iter()
        .enumerate()
        .filter_map(|(i, stats)| {
            text(stats)
                .split('|')
                .any(|s| {
                    s.split_once('#')
                        .is_some_and(|(_, n)| !matches!(n, "" | "0"))
                })
                .then_some(i)
        })
        .collect();
    let mut reader = Reader::from_reader(xml.as_slice());
    let mut plates = Vec::new();
    let mut plate = Plate::default();
    let mut groups = std::collections::BTreeSet::new();
    let mut depth = 0usize;
    let mut root = false;
    loop {
        let event = reader.read_event().ok()?;
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                if depth == 0 {
                    if root || e.name().as_ref() != "config" {
                        return None;
                    }
                    root = true;
                }
                for attribute in e.attributes() {
                    attribute
                        .ok()?
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .ok()?;
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                }
            }
            Event::End(_) => depth = depth.checked_sub(1)?,
            Event::Text(t) if depth == 0 && !t.as_ref().trim().is_empty() => {
                return None;
            }
            Event::Eof if depth != 0 || !root => return None,
            _ => (),
        }
        match event {
            Event::Eof => break,
            Event::End(e) if e.name().as_ref() == "plate" => {
                plates.push(std::mem::take(&mut plate))
            }
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                "metadata" => {
                    if let Some(v) = attr(&e, "value") {
                        match attr(&e, "key").as_deref() {
                            Some("index") => plate.index = Some(v.parse().ok()?),
                            Some("prediction") => {
                                plate.seconds =
                                    v.parse::<i32>().ok().filter(|n| *n >= 0).map(i64::from)
                            }
                            Some("curr_bed_type") if !v.is_empty() => plate.bed = Some(v),
                            _ => (),
                        }
                    }
                }
                "filament" => {
                    let Some(slot) = attr(&e, "id")
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|s| (1..=256).contains(s))
                    else {
                        continue;
                    };
                    let Some(grams) = attr(&e, "used_g")
                        .and_then(|s| s.parse::<f64>().ok())
                        .filter(|n| n.is_finite() && *n > 0.0)
                    else {
                        continue;
                    };
                    let group = attr(&e, "group_id").and_then(|s| s.parse::<usize>().ok());
                    groups.extend(group);
                    let slot_info = json!({"slot_id":slot,"type":attr(&e,"type").unwrap_or_default(),"color":attr(&e,"color").unwrap_or_default(),"tray_info_idx":attr(&e,"tray_info_idx").unwrap_or_default(),"used_grams":grams});
                    plate.slots.push((slot, group, slot_info));
                }
                _ => (),
            },
            _ => (),
        }
    }
    if plates.is_empty() {
        plates.push(plate);
    }
    let mut result = Slice::default();
    let mut slots = BTreeMap::<usize, Value>::new();
    result.missing_plate = wanted.is_some()
        && plates.iter().any(|p| p.index.is_some())
        && !plates.iter().any(|p| p.index == wanted);
    for plate in plates
        .into_iter()
        .filter(|p| wanted.is_none() || p.index == wanted)
    {
        result.seconds = result.seconds.or(plate.seconds);
        result.bed = result.bed.or(plate.bed);
        for (slot, group, mut row) in plate.slots {
            if map.len() > 1 {
                let tool = if active.len() == 1 && groups.len() <= 1 {
                    Some(active[0])
                } else {
                    group
                };
                if let Some(nozzle) = tool
                    .and_then(|i| map.get(i))
                    .and_then(|v| v.as_u64().or_else(|| text(v).parse().ok()))
                {
                    row["nozzle_id"] = json!(nozzle);
                }
            }
            if slots
                .get(&slot)
                .is_none_or(|old| old["used_grams"].as_f64() < row["used_grams"].as_f64())
            {
                slots.insert(slot, row);
            }
        }
    }
    result.filaments = slots.into_values().collect();
    Some(result)
}
