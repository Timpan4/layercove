//! Inspect central-directory sizes and selected metadata only. Never extract
//! slicer-controlled archive paths or hold the full print job in memory.
use super::*;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{BufReader, Read},
    path::Path as FilePath,
};
use zip::unstable::read::ZipIterable;

const MAX_XML: u64 = 8 * 1024 * 1024;
const MAX_PLATES: usize = 256;

#[derive(Default)]
pub(super) struct Metadata {
    pub title: Option<String>,
    pub plates: Vec<Plate>,
    pub thumbnail: Option<Vec<u8>>,
}
#[derive(Default)]
pub(super) struct Plate {
    pub number: i32,
    pub types: BTreeSet<String>,
    pub overrides: Vec<Value>,
    pub seconds: Option<i32>,
    pub grams: f64,
}

pub(super) fn inspect(path: &FilePath) -> ApiResult<Metadata> {
    let bad = |_| ApiError::bad("Incomplete 3MF");
    let mut zip =
        ZipIterable::try_new(BufReader::new(File::open(path)?), Default::default()).map_err(bad)?;
    if zip.is_empty() || zip.len() > 65535 {
        return Err(ApiError::bad("Invalid 3MF size"));
    }
    let mut metadata = Metadata::default();
    let mut expanded = 0;
    let mut files = zip
        .files_with_reader(BufReader::new(File::open(path)?), Default::default())
        .map_err(bad)?;
    let mut seen = BTreeSet::new();
    while let Some(file) = files.next() {
        let file = file.map_err(bad)?;
        if file.size() > upload::MAX_BYTES - expanded {
            return Err(ApiError::bad("3MF expands past size limit"));
        }
        expanded += file.size();
        let name = file.name().map_err(bad)?;
        let key = match name.as_ref() {
            "3D/3dmodel.model" => "model",
            "Metadata/slice_info.config" => "slice",
            "Metadata/plate_1.png" => "thumbnail",
            _ => continue,
        };
        if !seen.insert(key) {
            return Err(ApiError::bad("Duplicate metadata entry"));
        }
        let mut bytes = Vec::new();
        file.take(MAX_XML + 1).read_to_end(&mut bytes)?;
        if key == "thumbnail" {
            if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() as u64 <= MAX_XML {
                metadata.thumbnail = Some(bytes);
            }
            continue;
        }
        let Ok(body) = std::str::from_utf8(&bytes) else {
            continue;
        };
        if key == "model" {
            metadata.title = title(body);
        } else if bytes.len() as u64 <= MAX_XML {
            metadata.plates = plates(body)?;
        }
    }
    if metadata.plates.is_empty() {
        metadata.plates.push(Plate {
            number: 1,
            ..Default::default()
        });
    }
    if let Some(title) = &mut metadata.title {
        let n = metadata.plates[0].number;
        if n > 1 && !title.contains(&format!("Plate {n}")) {
            title.push_str(&format!(" - Plate {n}"));
        }
        *title = title.chars().take(255).collect();
    }
    Ok(metadata)
}

fn attr(element: &BytesStart<'_>, name: &str) -> Option<String> {
    let attr = element.try_get_attribute(name).ok()??;
    Some(quick_xml::escape::unescape(&attr.value).ok()?.into_owned())
}

fn title(xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().ok()? {
            Event::Start(e)
                if e.local_name().as_ref() == "metadata"
                    && attr(&e, "name").as_deref() == Some("Title") =>
            {
                let raw = reader.read_text(e.name()).ok()?;
                let raw = raw.as_ref().trim();
                let result = quick_xml::escape::unescape(raw).ok()?;
                return (!result.is_empty()).then(|| result.chars().take(255).collect());
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

fn plates(xml: &str) -> ApiResult<Vec<Plate>> {
    let mut reader = Reader::from_str(xml);
    let mut result = Vec::new();
    let mut current = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.local_name().as_ref() == "plate" => {
                current = Some(Plate::default())
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == "plate" => {
                if let Some(p) = current.take().filter(|p| p.number > 0) {
                    if result.len() >= MAX_PLATES {
                        return Err(ApiError::bad("Too many plates"));
                    }
                    result.push(p);
                }
            }
            Ok(Event::Empty(e) | Event::Start(e)) => {
                let Some(p) = current.as_mut() else { continue };
                match e.local_name().as_ref() {
                    "metadata" => {
                        let number = attr(&e, "value").and_then(|v| v.parse::<i32>().ok());
                        match attr(&e, "key").as_deref() {
                            Some("index") => p.number = number.unwrap_or_default(),
                            Some("prediction") => p.seconds = number,
                            _ => {}
                        }
                    }
                    "filament"
                        if attr(&e, "used_g")
                            .and_then(|v| v.parse::<f64>().ok())
                            .is_some_and(|g| g > 0.) =>
                    {
                        let Some(slot) = attr(&e, "id").and_then(|v| v.parse::<u16>().ok()) else {
                            continue;
                        };
                        let Some(kind) =
                            attr(&e, "type").filter(|v| !v.is_empty() && v.len() <= 100)
                        else {
                            continue;
                        };
                        p.grams += attr(&e, "used_g")
                            .and_then(|v| v.parse::<f64>().ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or_default();
                        if p.types.len() >= 256 || p.overrides.len() >= 256 {
                            return Err(ApiError::bad("Too many filaments"));
                        }
                        if let Some(color) =
                            attr(&e, "color").filter(|v| !v.is_empty() && v.len() <= 32)
                        {
                            p.overrides.push(json!({"slot_id":slot,"type":kind,"color":color,"force_color_match":true}));
                        }
                        p.types.insert(kind);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => return Ok(result),
            Err(_) => return Ok(Vec::new()),
            _ => {}
        }
    }
}
