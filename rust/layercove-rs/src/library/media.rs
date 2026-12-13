use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use std::fs::File;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
};
use storage::Archive;

const METADATA_LIMIT: u64 = 16 * 1024 * 1024;

fn member(zip: &mut Archive, name: &str) -> Option<Vec<u8>> {
    let file = zip.by_name(name).ok()?;
    if file.size() > METADATA_LIMIT {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(METADATA_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= METADATA_LIMIT).then_some(bytes)
}
fn config(zip: &mut Archive, name: &str) -> Value {
    member(zip, name)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn attr(node: &BytesStart<'_>, name: &str) -> String {
    node.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .and_then(|a| {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|s| s.into_owned())
        })
        .unwrap_or_default()
}
fn first(value: &Value) -> &Value {
    value.get(0).unwrap_or(value)
}
fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn number(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|n| n.is_finite())
}
fn integer(value: &Value) -> Option<usize> {
    value
        .as_u64()
        .and_then(|v| v.try_into().ok())
        .or_else(|| value.as_str()?.parse().ok())
}
fn printer(raw: &str) -> &str {
    match raw.trim().trim_start_matches("Bambu Lab ") {
        "C11" | "X1 Carbon" => "X1C",
        "C12" => "X1",
        "C13" => "X1E",
        "N6" => "X2D",
        "N9" => "A2L",
        "A11" | "N2S" => "A1",
        "A12" | "N1" | "A04" | "A1M" | "A1 mini" => "A1 Mini",
        "O1D" => "H2D",
        "O1E" | "O2D" => "H2D Pro",
        "O1C" | "O1C2" => "H2C",
        "O1S" => "H2S",
        other => other,
    }
}

#[derive(Default)]
struct Plate {
    groups: HashMap<usize, usize>,
    name: Option<String>,
    seconds: Option<u64>,
    grams: Option<f64>,
    objects: Vec<String>,
    ids: Vec<String>,
    filaments: Vec<Value>,
}
#[derive(Default)]
struct Model {
    settings: Value,
    plates: BTreeMap<u32, Plate>,
    indices: BTreeSet<u32>,
    thumbnails: BTreeSet<u32>,
    object_names: HashMap<String, String>,
    model: Option<String>,
    bed: Option<String>,
}

impl Model {
    fn parse(zip: &mut Archive) -> Self {
        let mut model = Self {
            settings: config(zip, "Metadata/project_settings.config"),
            ..Self::default()
        };
        let mut alternatives = BTreeSet::new();
        for path in zip.file_names().flatten() {
            let Some((index, ext)) = path
                .strip_prefix("Metadata/plate_")
                .and_then(|s| s.split_once('.'))
            else {
                continue;
            };
            let Ok(index) = index.parse::<u32>() else {
                continue;
            };
            match ext {
                "gcode" => {
                    model.indices.insert(index);
                }
                "png" => {
                    model.thumbnails.insert(index);
                    alternatives.insert(index);
                }
                "json" => {
                    alternatives.insert(index);
                }
                _ => {}
            }
        }
        if model.indices.is_empty() {
            model.indices = alternatives;
        }
        for name in [
            "Metadata/model_settings.config",
            "Metadata/slice_info.config",
        ] {
            if let Some(data) = member(zip, name) {
                model.parse_xml(&data);
            }
        }
        model
    }

    fn parse_xml(&mut self, bytes: &[u8]) -> bool {
        let mut xml = Reader::from_reader(bytes);
        let mut plate = Plate::default();
        let mut seen_names = std::collections::HashSet::new();
        let mut seen_ids = std::collections::HashSet::new();
        let mut index = None;
        let mut object = None;
        let mut in_plate = false;
        loop {
            match xml.read_event() {
                Ok(Event::Start(e) | Event::Empty(e)) => match e.local_name().as_ref() {
                    "plate" => {
                        in_plate = true;
                        plate = Plate::default();
                        seen_names.clear();
                        seen_ids.clear();
                        index = None;
                    }
                    "object" if !in_plate => {
                        object = Some(attr(&e, "id"));
                    }
                    "object" => {
                        let name = attr(&e, "name");
                        if !name.is_empty() && seen_names.insert(name.clone()) {
                            plate.objects.push(name);
                        }
                    }
                    "metadata" => {
                        let value = attr(&e, "value");
                        if value.is_empty() {
                            continue;
                        }
                        match attr(&e, "key").as_str() {
                            "index" | "plater_id" => index = value.parse::<u32>().ok(),
                            "plater_name" => plate.name = Some(value.trim().to_owned()),
                            "name" if let Some(ref id) = object => {
                                self.object_names.insert(id.clone(), value);
                            }
                            "object_id" if seen_ids.insert(value.clone()) => plate.ids.push(value),
                            "prediction" => {
                                plate.seconds = value.parse::<u32>().ok().map(u64::from)
                            }
                            "weight" => plate.grams = number(&value),
                            "printer_model_id" => self.model = Some(printer(&value).to_owned()),
                            "curr_bed_type" => self.bed = Some(value),
                            _ => {}
                        }
                    }
                    "filament" => {
                        let Ok(slot) = attr(&e, "id").parse::<usize>() else {
                            continue;
                        };
                        if let Ok(group) = attr(&e, "group_id").parse() {
                            plate.groups.insert(slot, group);
                        }
                        let grams = number(&attr(&e, "used_g")).unwrap_or_default();
                        if grams > 0.0 {
                            plate.filaments.push(json!({"slot_id":slot,"type":attr(&e,"type"),"color":attr(&e,"color"),
                                "used_grams":(grams*10.).round()/10.,"used_meters":number(&attr(&e,"used_m")).unwrap_or_default(),
                                "tray_info_idx":attr(&e,"tray_info_idx"),"used_in_plate":true}));
                        }
                    }
                    _ => {}
                },
                Ok(Event::End(e)) if e.local_name().as_ref() == "object" => object = None,
                Ok(Event::End(e)) if e.local_name().as_ref() == "plate" => {
                    in_plate = false;
                    if let Some(index) = index {
                        let prev = self.plates.entry(index).or_default();
                        if let Some(name) = plate.name.take() {
                            prev.name = Some(name);
                        }
                        prev.groups.extend(plate.groups.drain());
                        prev.ids.append(&mut plate.ids);
                        prev.objects.append(&mut plate.objects);
                        prev.filaments.append(&mut plate.filaments);
                        prev.filaments.sort_by_key(|r| r["slot_id"].as_u64());
                        prev.seconds = plate.seconds.or(prev.seconds);
                        prev.grams = plate.grams.or(prev.grams);
                    }
                }
                Ok(Event::Eof) => return !in_plate,
                Err(_) => return false,
                _ => {}
            }
        }
    }

    fn metadata(&self) -> Value {
        let mut metadata = json!({});
        let mut time = None;
        let mut grams = None;
        let mut slots = Vec::new();
        for plate in self.plates.values() {
            if let Some(n) = plate.seconds {
                *time.get_or_insert(0u64) += n;
            }
            if let Some(n) = plate.grams {
                *grams.get_or_insert(0.) += n;
            }
            for f in &plate.filaments {
                slots.push(json!({"slot_id":f["slot_id"],"used_g":f["used_grams"],"type":f["type"],"color":f["color"]}));
            }
        }
        if let Some(time) = time {
            metadata["print_time_seconds"] = json!(time);
        }
        if let Some(grams) = grams {
            metadata["filament_used_grams"] = json!((grams * 100.).round() / 100.);
        }
        if let Some(model) = first(&self.settings["printer_model"])
            .as_str()
            .or(self.model.as_deref())
        {
            metadata["sliced_for_model"] = json!(printer(model));
        }
        if let Some(bed) = self
            .bed
            .as_deref()
            .or_else(|| self.settings["curr_bed_type"].as_str())
        {
            metadata["bed_type"] = json!(bed);
        }
        for key in [
            "nozzle_diameter",
            "layer_height",
            "nozzle_temperature",
            "bed_temperature",
        ] {
            let value = first(&self.settings[key]);
            if let Some(n) = value.as_f64().or_else(|| number(value.as_str()?)) {
                metadata[key] = json!(n);
            }
        }
        for (src, dst, sep) in [
            ("filament_type", "filament_type", ", "),
            ("filament_colour", "filament_color", ","),
        ] {
            let values: Vec<_> = if slots.is_empty() {
                array(&self.settings[src])
                    .iter()
                    .filter_map(Value::as_str)
                    .collect()
            } else {
                let key = if src == "filament_type" {
                    "type"
                } else {
                    "color"
                };
                slots.iter().map(|v| string(v, key)).collect()
            };
            let mut seen = HashSet::new();
            let joined = values
                .into_iter()
                .filter(|s| !s.is_empty() && seen.insert(*s))
                .collect::<Vec<_>>()
                .join(sep);
            if !joined.is_empty() {
                metadata[dst] = json!(joined);
            }
        }
        if !slots.is_empty() {
            metadata["filament_slots"] = Value::Array(slots);
        }
        if self.plates.len() == 1 {
            metadata["_plate_index"] = json!(self.plates.keys().next());
        }
        metadata
    }

    fn plate_list(&self, zip: &mut Archive, file_id: i64) -> Vec<Value> {
        let mut out = Vec::new();
        let mut remaining = METADATA_LIMIT;
        for i in &self.indices {
            let fallback = Plate::default();
            let p = self.plates.get(i).unwrap_or(&fallback);
            let mut names = p.objects.clone();
            if names.is_empty() && remaining > 0 {
                let path = format!("Metadata/plate_{i}.json");
                if let Some(bytes) = member(zip, &path) {
                    remaining = remaining.saturating_sub(bytes.len() as u64);
                    if let Ok(data) = serde_json::from_slice::<Value>(&bytes) {
                        for obj in array(&data["bbox_objects"]) {
                            if let Some(name) = obj["name"].as_str()
                                && !names.iter().any(|s| s == name)
                            {
                                names.push(name.to_owned());
                            }
                        }
                    }
                }
            }
            if names.is_empty() {
                names = p
                    .ids
                    .iter()
                    .map(|id| {
                        self.object_names
                            .get(id)
                            .cloned()
                            .unwrap_or_else(|| format!("Object {id}"))
                    })
                    .collect();
            }
            let has = self.thumbnails.contains(i);
            let thumb = has.then(|| format!("/api/v1/library/files/{file_id}/plate-thumbnail/{i}"));
            let materials: Vec<_> = p
                .filaments
                .iter()
                .map(|f| {
                    fields(
                        f,
                        &["slot_id", "type", "color", "used_grams", "used_meters"],
                    )
                })
                .collect();
            out.push(json!({"index":i,"name":p.name.as_ref().or_else(||names.first()),"objects":names,"object_ids":p.ids,"object_count":names.len(),
                "has_thumbnail":has,"thumbnail_url":thumb,"print_time_seconds":p.seconds,"filament_used_grams":p.grams,"filaments":materials}));
        }
        out
    }

    fn materials(&self, index: Option<u32>) -> Vec<Value> {
        let mut slots = BTreeMap::new();
        for (i, p) in &self.plates {
            if index.is_some_and(|id| id != *i) {
                continue;
            }
            for f in &p.filaments {
                let Some(slot) = integer(&f["slot_id"]) else {
                    continue;
                };
                let entry = slots.entry(slot).or_insert_with(|| f.clone());
                if entry["used_grams"].as_f64() < f["used_grams"].as_f64() {
                    *entry = f.clone();
                }
            }
        }
        if slots.is_empty() {
            let types = array(&self.settings["filament_type"]);
            let colors = array(&self.settings["filament_colour"]);
            for i in 0..types.len().max(colors.len()) {
                slots.insert(i+1,json!({"slot_id":i+1,"type":types.get(i).and_then(Value::as_str).unwrap_or_default(),
                    "color":colors.get(i).and_then(Value::as_str).unwrap_or_default(),"used_grams":0,"used_meters":0,"used_in_plate":true}));
            }
        }
        let mut groups = HashMap::new();
        for (i, p) in &self.plates {
            if index.is_none_or(|id| id == *i) {
                groups.extend(&p.groups);
            }
        }
        super::apply_nozzles(&self.settings, &groups, &mut slots);
        slots.into_values().collect()
    }
}

pub(crate) fn apply_nozzles(
    settings: &Value,
    groups: &HashMap<usize, usize>,
    slots: &mut BTreeMap<usize, Value>,
) {
    let physical = array(&settings["physical_extruder_map"]);
    if physical.len() > 1 {
        let active: Vec<_> = array(&settings["extruder_nozzle_stats"])
            .iter()
            .enumerate()
            .filter_map(|(i, stats)| {
                stats
                    .as_str()?
                    .split('|')
                    .any(|pair| {
                        pair.split_once('#')
                            .is_some_and(|(_, v)| !v.is_empty() && v != "0")
                    })
                    .then_some(i)
            })
            .collect();
        let single = active.len() == 1 && groups.values().collect::<HashSet<_>>().len() <= 1;
        for (slot, f) in slots {
            let group = if single {
                active.first().copied()
            } else {
                groups
                    .get(slot)
                    .copied()
                    .or_else(|| integer(settings["filament_nozzle_map"].get(slot.checked_sub(1)?)?))
            };
            if let Some(nozzle) = group.and_then(|g| physical.get(g)).and_then(integer) {
                f["nozzle_id"] = json!(nozzle);
            }
        }
    }
}

/// Read a printer download on the caller's blocking thread. Printer files have
/// their own thumbnail route, so the caller supplies the corresponding URL.
pub fn printer_plates(path: &DiskPath) -> ApiResult<Vec<Value>> {
    let mut zip = storage::archive(File::open(path)?)?;
    let model = Model::parse(&mut zip);
    let mut plates = model.plate_list(&mut zip, 0);
    for plate in &mut plates {
        plate["thumbnail_url"] = Value::Null;
    }
    Ok(plates)
}

fn model_preview(file: File) -> ApiResult<(Value, Option<Vec<u8>>)> {
    let mut zip = storage::archive(file)?;
    let model = Model::parse(&mut zip);
    let mut thumbnail = model
        .thumbnails
        .first()
        .and_then(|idx| member(&mut zip, &format!("Metadata/plate_{idx}.png")));
    if thumbnail.is_none() {
        thumbnail = [
            "Metadata/thumbnail.png",
            "Metadata/model_thumbnail.png",
            "Auxiliaries/.thumbnails/thumbnail_middle.png",
            "Auxiliaries/.thumbnails/thumbnail_small.png",
            "Auxiliaries/.thumbnails/thumbnail_3mf.png",
        ]
        .iter()
        .find_map(|s| member(&mut zip, s));
    }
    Ok((model.metadata(), thumbnail))
}

fn gcode_preview(file: File) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    file.take(METADATA_LIMIT).read_to_end(&mut text).ok()?;
    let mut thumbnail = String::new();
    let mut collecting = false;
    for line in String::from_utf8_lossy(&text).lines() {
        let line = line.trim_start_matches(';').trim();
        if line.contains("thumbnail begin") {
            collecting = true;
        } else if line.contains("thumbnail end") {
            break;
        } else if collecting {
            thumbnail.push_str(line);
        }
    }
    if thumbnail.is_empty() {
        None
    } else {
        STANDARD.decode(thumbnail).ok()
    }
}

fn image_preview(file: File) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::new(std::io::BufReader::new(file))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut out = Cursor::new(Vec::new());
    reader
        .decode()
        .ok()?
        .thumbnail(256, 256)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

pub(super) async fn inspect(
    file: File,
    kind: &str,
    generate_stl: bool,
) -> ApiResult<(Value, Option<Vec<u8>>)> {
    let kind = kind.to_owned();
    blocking(move || {
        let thumbnail = match kind.as_str() {
            "3mf" | "gcode.3mf" => return model_preview(file),
            "gcode" => gcode_preview(file),
            "stl" if generate_stl => stl::render(file).ok(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tiff" | "tif" => image_preview(file),
            _ => None,
        };
        Ok((Value::Null, thumbnail))
    })
    .await
}

pub(super) async fn plates(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Reply {
    let row = read_file(&app, &actor, fid).await?;
    let file = storage::source(&app, &row).await?;
    let mut out = json!({"file_id":fid,"filename":row["filename"],"plates":[],"is_multi_plate":false,"embedded_printer":null,"embedded_process":null});
    if string(&row, "filename").to_lowercase().ends_with(".3mf") {
        out = blocking(move || {
            let mut zip = storage::archive(file)?;
            let model = Model::parse(&mut zip);
            let plates = model.plate_list(&mut zip, fid);
            out["embedded_printer"] = first(&model.settings["printer_settings_id"]).clone();
            out["embedded_process"] = first(&model.settings["print_settings_id"]).clone();
            out["is_multi_plate"] = json!(plates.len() > 1);
            out["plates"] = Value::Array(plates);
            Ok(out)
        })
        .await?;
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
pub(super) struct Requirements {
    plate_id: Option<u32>,
    request_id: Option<String>,
}

// Project settings describe every slot, even on a single plate. The
// non-persisting embedded-settings preview tells us which slots that plate
// uses. A missing sidecar leaves the complete project selection available.
async fn preview_slots(
    app: &App,
    file: File,
    name: &str,
    plate: u32,
    request_id: Option<String>,
) -> ApiResult<HashSet<usize>> {
    use reqwest::multipart::{Form, Part};
    use std::time::Duration;
    static PREVIEWS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _permit = PREVIEWS
        .try_acquire()
        .map_err(|_| ApiError::unavailable("Preview busy"))?;
    let base = match app.db.setting("preferred_slicer").await?.as_deref() {
        Some("orcaslicer") => crate::slicer::orca_url(app).await?,
        None | Some("bambu_studio") => app
            .db
            .setting("bambu_studio_api_url")
            .await?
            .filter(|s| !s.trim().is_empty())
            .or_else(|| std::env::var("BAMBU_STUDIO_API_URL").ok())
            .unwrap_or_else(|| "http://localhost:3001".into()),
        _ => return Ok(HashSet::new()),
    };
    let invalid = || ApiError::unavailable("Slice preview unavailable");
    let url = url::Url::parse(base.trim()).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    check_name(name)?;
    // A cloned descriptor shares its offset with the parser.
    let mut file = tokio::fs::File::from_std(file);
    tokio::io::AsyncSeekExt::rewind(&mut file).await?;
    let len = file.metadata().await?.len();
    let part = Part::stream_with_length(file, len)
        .file_name(name.to_owned())
        .mime_str("application/octet-stream")?;
    let mut form = Form::new()
        .part("file", part)
        .text("plate", plate.to_string())
        .text("exportType", "3mf");
    if let Some(request) = request_id.filter(|s| {
        s.len() <= 128
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    }) {
        form = form.text("requestId", request);
    }
    let mut response = app
        .http
        .post(format!("{}/slice", url.as_str().trim_end_matches('/')))
        .timeout(Duration::from_secs(300))
        .multipart(form)
        .send()
        .await?
        .error_for_status()?;
    if response.status() != StatusCode::OK {
        return Err(invalid());
    }
    let mut output = storage::Writer::new(app, storage::MAX_BYTES).await?;
    while let Some(chunk) = response.chunk().await? {
        output.push(&chunk).await?;
    }
    let preview = output.finish().await?;
    blocking(move || {
        let mut zip = storage::archive(File::open(&preview.path)?)?;
        let mut model = Model::default();
        let info = member(&mut zip, "Metadata/slice_info.config").ok_or_else(invalid)?;
        if !model.parse_xml(&info) {
            return Err(invalid());
        }
        Ok(model
            .plates
            .get(&plate)
            .into_iter()
            .flat_map(|p| &p.filaments)
            .filter_map(|f| integer(&f["slot_id"]))
            .collect())
    })
    .await
}

pub(super) async fn requirements(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
    Query(Requirements {
        plate_id,
        request_id,
    }): Query<Requirements>,
) -> Reply {
    let row = read_file(&app, &actor, fid).await?;
    let file = storage::source(&app, &row).await?;
    let mut preview_status = "not_required";
    let filaments = if string(&row, "filename").to_lowercase().ends_with(".3mf") {
        let source = file.try_clone()?;
        let (mut materials, unsliced) = blocking(move || {
            let model = Model::parse(&mut storage::archive(source)?);
            if let Some(idx) = plate_id
                && !model.indices.contains(&idx)
                && !model.plates.contains_key(&idx)
            {
                return Err(ApiError::bad(format!("Plate {idx} not found in file")));
            }
            let unsliced = plate_id.is_some_and(|idx| {
                model
                    .plates
                    .get(&idx)
                    .is_none_or(|p| p.filaments.is_empty())
            });
            Ok((model.materials(plate_id), unsliced))
        })
        .await?;
        if unsliced
            && !materials.is_empty()
            && let Some(plate) = plate_id
        {
            preview_status = "unavailable";
            if let Ok(used) =
                preview_slots(&app, file, string(&row, "filename"), plate, request_id).await
                && !used.is_empty()
            {
                preview_status = "verified";
                for filament in &mut materials {
                    filament["used_in_plate"] =
                        json!(integer(&filament["slot_id"]).is_some_and(|id| used.contains(&id)));
                }
            }
        }
        materials
    } else {
        Vec::new()
    };
    Ok(Json(
        json!({"file_id":fid,"filename":row["filename"],"plate_id":plate_id,"filaments":filaments,"preview_status":preview_status}),
    ))
}
pub(super) async fn plate_thumbnail(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((fid, index)): Path<(i64, u32)>,
) -> ApiResult<Response> {
    let row = read_file(&app, &actor, fid).await?;
    let file = storage::source(&app, &row).await?;
    let bytes = blocking(move || {
        let mut zip = storage::archive(file)?;
        member(&mut zip, &format!("Metadata/plate_{index}.png"))
            .ok_or_else(|| ApiError::not_found("Plate thumbnail not found"))
    })
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "private, no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response())
}

pub(super) async fn gcode(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> ApiResult<Response> {
    let row = read_file(&app, &actor, fid).await?;
    let file = storage::source(&app, &row).await?;
    if matches!(string(&row, "file_type"), "3mf" | "gcode.3mf")
        || string(&row, "filename")
            .to_lowercase()
            .ends_with(".gcode.3mf")
    {
        // Spool to an anonymous file. The response owns the handle, so closing
        // the connection also frees the temporary storage.
        let (file, len) = blocking(move || {
            let mut zip = storage::archive(file)?;
            let idx = zip
                .file_names()
                .position(|name| name.is_ok_and(|s| s.ends_with(".gcode")))
                .ok_or_else(|| ApiError::not_found("No gcode found in 3MF file"))?;
            let src = zip
                .by_index(idx)
                .map_err(|_| ApiError::bad("Invalid 3MF file"))?;
            let mut out = tempfile::tempfile()?;
            let len = std::io::copy(&mut src.take(storage::MAX_BYTES + 1), &mut out)?;
            if len > storage::MAX_BYTES {
                return Err(ApiError::new(413, "G-code too large"));
            }
            std::io::Seek::rewind(&mut out)?;
            Ok((out, len))
        })
        .await?;
        let body = axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(
            tokio::fs::File::from_std(file),
        ));
        Ok((
            [
                (header::CONTENT_TYPE, "text/plain".to_owned()),
                (header::CONTENT_LENGTH, len.to_string()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
            ],
            body,
        )
            .into_response())
    } else if row["file_type"] == "gcode" {
        storage::stream(file, "text/plain", None).await
    } else {
        Err(ApiError::bad("Unsupported file type"))
    }
}
