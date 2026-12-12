//! 3MF operations on the blocking pool. Pass compressed members through
//! unchanged and only inflate bounded configuration and preview members.
use super::sidecar::{Output, Profiles};
use super::*;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub(super) const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const SETTINGS: &str = "Metadata/project_settings.config";
const INFO: &str = "Metadata/slice_info.config";
const METADATA_LIMIT: u64 = 8 * 1024 * 1024;
pub(super) struct Project {
    settings: Value,
    pub count: u64,
    pub sanitized: Option<NamedTempFile>,
    used: HashSet<usize>,
}
fn corrupt(_: zip::result::ZipError) -> ApiError {
    ApiError::bad("Invalid 3MF file")
}
fn archive(file: File) -> ApiResult<ZipArchive<File>> {
    let z = ZipArchive::new(file).map_err(corrupt)?;
    crate::package::check_size(&z, MAX_BYTES)?;
    Ok(z)
}

fn member(z: &mut ZipArchive<File>, key: &str, limit: u64) -> Option<Vec<u8>> {
    let f = z.by_name(key).ok()?;
    if f.size() > limit {
        return None;
    }
    let mut buffer = Vec::new();
    f.take(limit + 1).read_to_end(&mut buffer).ok()?;
    (buffer.len() as u64 <= limit).then_some(buffer)
}
fn config(z: &mut ZipArchive<File>) -> Value {
    member(z, SETTINGS, METADATA_LIMIT)
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_default()
}
fn attr(node: &BytesStart<'_>, key: &str) -> String {
    node.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == key)
        .and_then(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|s| s.into_owned())
        })
        .unwrap_or_default()
}

fn plate_info(bytes: &[u8], plate: Option<u64>) -> (u64, HashSet<usize>, HashSet<String>) {
    let mut reader = Reader::from_reader(bytes);
    let mut objects = HashMap::<String, HashSet<usize>>::new();
    let mut selected = HashSet::new();
    let mut object = None;
    let mut current = None;
    let mut count = 0u64;
    let mut ids = 0;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => match e.local_name().as_ref() {
                "plate" => {
                    count += 1;
                    current = Some(count);
                }
                "object" => object = Some(attr(&e, "id")),
                "metadata" => {
                    let value = attr(&e, "value");
                    match attr(&e, "key").as_str() {
                        "plater_id" => {
                            current = value.parse().ok();
                            ids += 1;
                        }
                        "object_id" if current == plate && plate.is_some() => {
                            selected.insert(value);
                        }
                        "extruder" => {
                            if let (Some(k), Ok(n)) = (&object, value.parse::<usize>())
                                && n > 0
                            {
                                objects.entry(k.clone()).or_default().insert(n);
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) if e.local_name().as_ref() == "object" => object = None,
            Ok(Event::End(e)) if e.local_name().as_ref() == "plate" => current = None,
            Ok(Event::Eof) => break,
            Err(_) => return (0, HashSet::new(), HashSet::new()),
            _ => {}
        }
    }
    let used = selected
        .iter()
        .filter_map(|k| objects.get(k))
        .flatten()
        .copied()
        .collect();
    (ids.max(count), used, selected)
}

fn painted(z: &mut ZipArchive<File>, selected: &HashSet<String>, used: &mut HashSet<usize>) {
    if selected.is_empty() {
        return;
    }
    let Some(model) = member(z, "3D/3dmodel.model", 64 * 1024 * 1024) else {
        return;
    };
    let mut xml = Reader::from_reader(model.as_slice());
    let mut active = false;
    let mut paths = HashSet::new();
    loop {
        match xml.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => match e.local_name().as_ref() {
                "object" => active = selected.contains(&attr(&e, "id")),
                "component" if active => {
                    paths.insert(attr(&e, "path").trim_start_matches('/').to_owned());
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    for path in paths {
        let Some(data) = member(z, &path, 64 * 1024 * 1024) else {
            continue;
        };
        let mut counts = [0usize; 15];
        let mut total = 0;
        for text in String::from_utf8_lossy(&data)
            .split("paint_color=\"")
            .skip(1)
        {
            let mut found = [false; 15];
            for n in text
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .filter_map(|c| c.to_digit(16))
            {
                if (1..15).contains(&n) {
                    found[n as usize] = true;
                }
            }
            total += 1;
            for (i, present) in found.iter().enumerate() {
                counts[i] += usize::from(*present);
            }
        }
        for (i, n) in counts.iter().enumerate() {
            if *n >= (total / 20).max(1) {
                used.insert(i);
            }
        }
    }
}

pub(super) async fn prepare(path: PathBuf, plate: Option<u64>) -> ApiResult<Project> {
    tokio::task::spawn_blocking(move || {
        let mut z = archive(File::open(path)?)?;
        let mut settings = config(&mut z);
        let metadata =
            member(&mut z, "Metadata/model_settings.config", METADATA_LIMIT).unwrap_or_default();
        let (count, mut used, selected) = plate_info(&metadata, plate);
        painted(&mut z, &selected, &mut used);
        if plate.is_some_and(|p| p > 0) {
            for k in ["support_filament", "support_interface_filament"] {
                let v = &settings[k];
                if let Some(slot) = v
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .or_else(|| string(v).parse().ok())
                    && slot > 0
                {
                    used.insert(slot);
                }
            }
        }
        let mut changed = false;
        for k in [
            "raft_first_layer_expansion",
            "tree_support_wall_count",
            "prime_tower_brim_width",
        ] {
            if settings[k] == "-1"
                && let Some(o) = settings.as_object_mut()
            {
                o.remove(k);
                changed = true;
            }
        }
        let sanitized = if changed {
            let file = NamedTempFile::new()?;
            let mut writer = ZipWriter::new(file.reopen()?);
            for i in 0..z.len() {
                let item = z.by_index_raw(i).map_err(corrupt)?;
                if item.name_raw() == SETTINGS.as_bytes() {
                    writer
                        .start_file(SETTINGS, SimpleFileOptions::default())
                        .map_err(corrupt)?;
                    writer.write_all(settings.to_string().as_bytes())?;
                } else {
                    writer.raw_copy_file(item).map_err(corrupt)?;
                }
            }
            writer.finish().map_err(corrupt)?;
            Some(file)
        } else {
            None
        };
        Ok(Project {
            settings,
            count,
            sanitized,
            used,
        })
    })
    .await
    .map_err(|_| ApiError::internal("Failed to prepare source 3MF"))?
}

fn model_name(profile: &Value) -> &str {
    ["printer_model", "printer_settings_id", "name"]
        .iter()
        .find_map(|k| profile[k].as_str())
        .unwrap_or_default()
}
fn dual(s: &str) -> bool {
    s.to_ascii_uppercase().split_whitespace().any(|w| {
        matches!(
            w,
            "H2D" | "H2DPRO" | "H2C" | "X2D" | "O1D" | "O1E" | "O2D" | "O1C" | "O1C2" | "N6"
        )
    })
}
impl Project {
    pub fn cross_class(&self, p: &Profiles) -> bool {
        let from = model_name(&self.settings);
        let to = model_name(&p.printer);
        !from.is_empty() && !to.is_empty() && dual(from) != dual(to)
    }
    pub fn patch(&self, p: &mut Profiles, overrides: &mut Value) {
        for k in [
            "enable_support",
            "support_filament",
            "support_interface_filament",
            "support_type",
        ] {
            if let Some(v) = self.settings.get(k) {
                overrides[k] = match (p.standard, k) {
                    (true, "enable_support") => match v
                        .to_string()
                        .trim_matches('"')
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "1" | "true" => json!(true),
                        "0" | "false" => json!(false),
                        _ => v.clone(),
                    },
                    (true, "support_filament" | "support_interface_filament") => string(v)
                        .trim()
                        .parse::<i64>()
                        .map_or_else(|_| v.clone(), Value::from),
                    _ => v.clone(),
                };
            }
        }
        if !self.used.is_empty() && p.filaments.len() > 1 {
            for i in 1..p.filaments.len() {
                if !self.used.contains(&(i + 1)) {
                    p.filaments[i] = p.filaments[0].clone();
                }
            }
        }
    }
    pub fn mismatch(&self, p: &Profiles) -> bool {
        for (profile, key) in [
            (&p.printer, "printer_settings_id"),
            (&p.process, "print_settings_id"),
        ] {
            if let (Some(selected), Some(found)) = (
                profile["name"].as_str().or(profile[key].as_str()),
                self.settings[key].as_str(),
            ) && selected != found
            {
                return true;
            }
        }
        let ids = &self.settings["filament_settings_id"];
        if ids.is_null() {
            return false;
        }
        let found = if ids.is_array() {
            array(ids)
        } else {
            std::slice::from_ref(ids)
        };
        found.len() != p.filaments.len()
            || found.iter().zip(&p.filaments).any(|(f, chosen)| {
                chosen["name"]
                    .as_str()
                    .or(chosen["filament_settings_id"].as_str())
                    .is_some_and(|n| f != n)
            })
    }
}

pub(super) async fn combine(results: Vec<Output>, source: Option<PathBuf>) -> ApiResult<Output> {
    tokio::task::spawn_blocking(move || {
        let mut result = Output {
            file: NamedTempFile::new()?,
            seconds: 0,
            grams: 0.,
            mm: 0.,
            embedded: false,
            mismatch: false,
        };
        let mut writer = ZipWriter::new(result.file.reopen()?);
        let mut preview = source
            .map(File::open)
            .transpose()?
            .map(archive)
            .transpose()?;
        let mut info = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n");
        let mut written = HashSet::new();
        for (i, output) in results.into_iter().enumerate() {
            let n = i + 1;
            result.seconds = result
                .seconds
                .checked_add(output.seconds)
                .ok_or_else(sidecar_error)?;
            result.grams += output.grams;
            result.mm += output.mm;
            let mut z = archive(output.file.reopen()?).map_err(|_| sidecar_error())?;
            if let Some(xml) = member(&mut z, INFO, METADATA_LIMIT) {
                let text = String::from_utf8_lossy(&xml);
                if let Some((_, tail)) = text.split_once("<plate>")
                    && let Some((body, _)) = tail.split_once("</plate>")
                {
                    info.push_str(&format!("<plate>{body}</plate>\n"));
                    if info.len() as u64 > METADATA_LIMIT {
                        return Err(sidecar_error());
                    }
                }
            }
            let prefix = format!("Metadata/plate_{n}");
            for idx in 0..z.len() {
                let item = z.by_index_raw(idx).map_err(corrupt)?;
                let name = item.name().map_err(corrupt)?.into_owned();
                if name == INFO || written.contains(&name) {
                    continue;
                }
                let specific = name.strip_prefix(&prefix).is_some_and(|s| {
                    matches!(s, ".gcode" | ".gcode.md5" | ".json" | ".png" | "_small.png")
                }) || ["plate_no_light", "top", "pick"]
                    .iter()
                    .any(|k| name == format!("Metadata/{k}_{n}.png"));
                if specific
                    || n == 1
                        && !name.starts_with("Metadata/plate_")
                        && !name.starts_with("Metadata/top_")
                        && !name.starts_with("Metadata/pick_")
                {
                    writer.raw_copy_file(item).map_err(corrupt)?;
                    written.insert(name);
                }
            }
            if !has_gcode(&mut z, n as u64) {
                return Err(ApiError::new(502, format!("Slicer omitted plate {n}")));
            }
            if let Some(src) = preview.as_mut() {
                for name in [format!("{prefix}.png"), format!("{prefix}_small.png")] {
                    if !written.contains(&name)
                        && let Some(bytes) = member(src, &name, METADATA_LIMIT)
                    {
                        writer
                            .start_file(&name, SimpleFileOptions::default())
                            .map_err(corrupt)?;
                        writer.write_all(&bytes)?;
                        written.insert(name);
                    }
                }
            }
        }
        info.push_str("</config>\n");
        writer
            .start_file(INFO, SimpleFileOptions::default())
            .map_err(corrupt)?;
        writer.write_all(info.as_bytes())?;
        writer.finish().map_err(corrupt)?;
        Ok(result)
    })
    .await
    .map_err(|_| ApiError::internal("Failed to merge slice outputs"))?
}

#[derive(Default)]
pub(super) struct Summary {
    pub settings: Value,
    pub materials: Vec<String>,
    pub colors: Vec<String>,
    pub grams: f64,
    pub mm: f64,
    pub preview: Option<Vec<u8>>,
}
fn has_gcode(z: &mut ZipArchive<File>, plate: u64) -> bool {
    z.by_name(&format!("Metadata/plate_{}.gcode", plate.max(1)))
        .is_ok_and(|entry| entry.size() > 0)
}

pub(super) fn inspect_output(file: File, plate: u64) -> ApiResult<Summary> {
    let mut z = archive(file)?;
    if !has_gcode(&mut z, plate) {
        return Err(ApiError::new(502, "Missing or empty plate G-code"));
    }
    summarize(z, plate)
}

pub(super) fn inspect(file: File, plate: u64) -> ApiResult<Summary> {
    summarize(archive(file)?, plate)
}

fn summarize(mut z: ZipArchive<File>, plate: u64) -> ApiResult<Summary> {
    let mut summary = Summary {
        settings: config(&mut z),
        ..Default::default()
    };
    if let Some(data) = member(&mut z, INFO, METADATA_LIMIT) {
        let mut xml = Reader::from_reader(data.as_slice());
        let mut selected = true;
        loop {
            match xml.read_event() {
                Ok(Event::Start(e) | Event::Empty(e))
                    if e.local_name().as_ref() == "metadata" && attr(&e, "key") == "index" =>
                {
                    selected = plate == 0 || attr(&e, "value").parse() == Ok(plate);
                }
                Ok(Event::Start(e) | Event::Empty(e))
                    if selected && e.local_name().as_ref() == "filament" =>
                {
                    let grams = attr(&e, "used_g").parse::<f64>().unwrap_or_default();
                    if grams.is_finite() && grams > 0. {
                        summary.grams += grams;
                        summary.mm += 1000. * attr(&e, "used_m").parse::<f64>().unwrap_or_default();
                        summary.materials.push(attr(&e, "type"));
                        summary.colors.push(attr(&e, "color"));
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
    if summary.materials.is_empty() {
        summary.materials = array(&summary.settings["filament_type"])
            .iter()
            .map(|v| string(v).to_owned())
            .collect();
        summary.colors = array(&summary.settings["filament_colour"])
            .iter()
            .map(|v| string(v).to_owned())
            .collect();
    }
    summary.preview = member(
        &mut z,
        &format!("Metadata/plate_{}.png", plate.max(1)),
        METADATA_LIMIT,
    )
    .or_else(|| member(&mut z, "Metadata/thumbnail.png", METADATA_LIMIT));
    Ok(summary)
}
