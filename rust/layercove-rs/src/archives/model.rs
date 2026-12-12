//! Read 3MF entries in place. Only bounded metadata and previews are buffered.
//! Large G-code and geometry members are streamed.
use super::*;
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use regex::Regex;
use std::{
    fs::File,
    io::{Read, Seek, Write},
    path::Path as DiskPath,
    sync::LazyLock,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

type Archive = ZipArchive<File>;
const MODEL: &str = "3D/3dmodel.model";
const SLICE: &str = "Metadata/slice_info.config";
const PROJECT: &str = "Metadata/project_settings.config";
const CONFIG_LIMIT: u64 = 16 * 1024 * 1024;
pub(super) const COLUMNS: &[&str] = &[
    "print_name",
    "print_time_seconds",
    "filament_used_grams",
    "filament_type",
    "filament_color",
    "layer_height",
    "total_layers",
    "nozzle_diameter",
    "bed_temperature",
    "nozzle_temperature",
    "bed_type",
    "sliced_for_model",
    "makerworld_url",
    "designer",
];
fn invalid(_: zip::result::ZipError) -> ApiError {
    ApiError::bad("Invalid 3MF file. Expected a valid ZIP container")
}
fn open(path: &DiskPath) -> ApiResult<Archive> {
    let z = Archive::new(File::open(path)?).map_err(invalid)?;
    crate::package::check_size(&z, files::MAX_BYTES)?;
    if z.is_empty() {
        return Err(ApiError::bad("Empty 3MF file"));
    }
    Ok(z)
}
pub(super) fn validate(p: &DiskPath) -> ApiResult<()> {
    open(p).map(drop)
}
fn read(z: &mut Archive, name: &str) -> ApiResult<Vec<u8>> {
    if z.index_for_name(name).is_none() {
        return Err(ApiError::not_found("Archive entry not found"));
    }
    let member = z.by_name(name).map_err(invalid)?;
    if member.size() > CONFIG_LIMIT {
        return Err(ApiError::new(413, "Archive entry too large"));
    }
    let mut bytes = vec![];
    member.take(CONFIG_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > CONFIG_LIMIT {
        return Err(ApiError::new(413, "Archive entry too large"));
    }
    Ok(bytes)
}
fn prefix(z: &mut Archive, name: &str, n: u64) -> Vec<u8> {
    let mut data = vec![];
    if let Ok(entry) = z.by_name(name)
        && entry.take(n).read_to_end(&mut data).is_err()
    {
        data.clear();
    }
    data
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn first(v: &Value) -> &Value {
    v.get(0).unwrap_or(v)
}
fn float(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}
fn numeric(v: &Value) -> Option<f64> {
    let v = first(v);
    v.as_f64().or_else(|| float(v.as_str()?))
}
fn integer(v: &Value) -> Option<usize> {
    v.as_u64()
        .and_then(|n| n.try_into().ok())
        .or_else(|| v.as_str()?.parse().ok())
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
fn printer(s: &str) -> &str {
    match s.trim().trim_start_matches("Bambu Lab ") {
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
        v => v,
    }
}
#[derive(Default)]
struct Plate {
    name: Option<String>,
    seconds: Option<u32>,
    grams: Option<f64>,
    bed: Option<String>,
    objects: Vec<String>,
    ids: Vec<String>,
    printable: BTreeMap<i64, String>,
    filaments: Vec<Value>,
}
#[derive(Default)]
struct Document {
    settings: Value,
    plates: BTreeMap<u32, Plate>,
    sliced: Vec<u32>,
    printer: Option<String>,
    object_names: HashMap<String, String>,
    groups: HashMap<usize, usize>,
    codes: BTreeSet<u32>,
    previews: BTreeSet<u32>,
    alternatives: BTreeSet<u32>,
}
fn index(name: &str) -> Option<(u32, &str)> {
    let (n, suffix) = name.strip_prefix("Metadata/plate_")?.split_once('.')?;
    Some((n.parse().ok()?, suffix))
}
impl Document {
    fn parse(z: &mut Archive) -> Self {
        let mut doc = Self {
            settings: read(z, PROJECT)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default(),
            ..Self::default()
        };
        for path in z.file_names().flatten() {
            if let Some((i, ext)) = index(&path) {
                match ext {
                    "gcode" => {
                        doc.codes.insert(i);
                    }
                    "png" => {
                        doc.previews.insert(i);
                        doc.alternatives.insert(i);
                    }
                    "json" => {
                        doc.alternatives.insert(i);
                    }
                    _ => (),
                }
            }
        }
        for name in ["Metadata/model_settings.config", SLICE] {
            if let Ok(data) = read(z, name) {
                doc.xml(&data, name == SLICE);
            }
        }
        doc
    }
    fn xml(&mut self, data: &[u8], slice: bool) {
        let mut xml = Reader::from_reader(data);
        let mut current = Plate::default();
        let mut object = None;
        let mut plate_index = None;
        let mut in_plate = false;
        let mut objects = HashSet::new();
        let mut ids = HashSet::new();
        loop {
            match xml.read_event() {
                Ok(Event::Start(node) | Event::Empty(node)) => match node.local_name().as_ref() {
                    "plate" => {
                        in_plate = true;
                        current = Plate::default();
                        plate_index = None;
                        objects.clear();
                        ids.clear();
                    }
                    "metadata" => {
                        let key = attr(&node, "key");
                        let val = attr(&node, "value");
                        if val.is_empty() {
                            continue;
                        }
                        match key.as_str() {
                            "index" | "plater_id" if in_plate => {
                                plate_index = val.parse::<u32>().ok()
                            }
                            "plater_name" => current.name = Some(val.trim().to_owned()),
                            "curr_bed_type" => current.bed = Some(val),
                            "prediction" => current.seconds = val.parse().ok(),
                            "weight" => current.grams = float(&val),
                            "printer_model_id" => self.printer = Some(printer(&val).to_owned()),
                            "object_id" if in_plate && ids.insert(val.clone()) => {
                                current.ids.push(val)
                            }
                            "name" if let Some(ref id) = object => {
                                self.object_names.entry(String::clone(id)).or_insert(val);
                            }
                            _ => (),
                        }
                    }
                    "object" if !in_plate => object = Some(attr(&node, "id")),
                    "object" => {
                        let name = attr(&node, "name");
                        if name.is_empty() {
                            continue;
                        }
                        if objects.insert(name.clone()) {
                            current.objects.push(name.clone());
                        }
                        if !attr(&node, "skipped").eq_ignore_ascii_case("true")
                            && let Ok(i) = attr(&node, "identify_id").parse::<i64>()
                        {
                            current.printable.insert(i, name);
                        }
                    }
                    "filament" if slice => {
                        let Ok(slot) = attr(&node, "id").parse::<usize>() else {
                            continue;
                        };
                        if let Ok(group) = attr(&node, "group_id").parse() {
                            self.groups.insert(slot, group);
                        }
                        let Some(grams) = float(&attr(&node, "used_g")).filter(|v| *v > 0.) else {
                            continue;
                        };
                        current.filaments.push(json!({
                            "slot_id":slot,
                            "type":attr(&node,"type"),
                            "color":attr(&node,"color"),
                            "used_grams":grams,
                            "used_meters":float(&attr(&node,"used_m")).unwrap_or_default(),
                            "tray_info_idx":attr(&node,"tray_info_idx")
                        }));
                    }
                    _ => (),
                },
                Ok(Event::End(e)) if e.local_name().as_ref() == "object" => object = None,
                Ok(Event::End(e)) if e.local_name().as_ref() == "plate" => {
                    in_plate = false;
                    let i = plate_index.unwrap_or(1);
                    let dest = self.plates.entry(i).or_default();
                    if slice {
                        self.sliced.push(i);
                        current.filaments.sort_by_key(|f| f["slot_id"].as_u64());
                        current.ids = std::mem::take(&mut dest.ids);
                        current.name = dest.name.take();
                        *dest = std::mem::take(&mut current);
                    } else {
                        *dest = std::mem::take(&mut current);
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => (),
            }
        }
        if slice && !current.filaments.is_empty() && self.sliced.is_empty() {
            self.plates.entry(1).or_default().filaments = current.filaments;
        }
    }
    fn preview(&self, z: &mut Archive) -> Option<Vec<u8>> {
        let idx = self.sliced.first().copied().unwrap_or(1);
        let thumb = format!("Metadata/plate_{idx}.png");
        let fallback = self
            .previews
            .first()
            .map(|i| format!("Metadata/plate_{i}.png"));
        [
            &thumb[..],
            "Metadata/plate_1.png",
            "Metadata/thumbnail.png",
            "Metadata/model_thumbnail.png",
            "Auxiliaries/.thumbnails/thumbnail_middle.png",
            "Auxiliaries/.thumbnails/thumbnail_small.png",
            "Auxiliaries/.thumbnails/thumbnail_3mf.png",
            fallback.as_deref().unwrap_or(""),
        ]
        .into_iter()
        .find_map(|p| read(z, p).ok())
    }
    fn metadata(&self) -> Value {
        let mut m = json!({});
        let cfg = &self.settings;
        let mut grams = None;
        let mut time = None;
        let mut slots = vec![];
        for p in self.plates.values() {
            if let Some(g) = p.grams {
                *grams.get_or_insert(0.) += g;
            }
            if let Some(t) = p.seconds {
                *time.get_or_insert(0u64) += u64::from(t);
            }
            if let Some(b) = &p.bed
                && m["bed_type"].is_null()
            {
                m["bed_type"] = json!(b);
            }
            for f in &p.filaments {
                slots.push(json!({"slot_id":f["slot_id"],"used_g":rounded(number(f,"used_grams"),100.),"type":f["type"],"color":f["color"]}));
            }
        }
        if let Some(t) = time {
            m["print_time_seconds"] = json!(t);
        }
        if let Some(g) = grams {
            m["filament_used_grams"] = json!(rounded(g, 100.));
        }
        if let [i] = self.sliced.as_slice()
            && let Some(p) = self.plates.get(i)
            && !p.printable.is_empty()
        {
            m["printable_objects"] = json!(p.printable);
        }
        if m["bed_type"].is_null()
            && let Some(b) = cfg["curr_bed_type"].as_str()
        {
            m["bed_type"] = json!(b.trim());
        }
        for k in ["layer_height", "nozzle_diameter"] {
            if let Some(v) = numeric(&cfg[k]) {
                m[k] = json!(v);
            }
        }
        for k in ["bed_temperature", "nozzle_temperature"] {
            if let Some(v) =
                numeric(&cfg[format!("{k}_initial_layer")]).or_else(|| numeric(&cfg[k]))
            {
                m[k] = json!(v as i32);
            }
        }
        if let Some(s) = first(&cfg["printer_model"])
            .as_str()
            .or(self.printer.as_deref())
        {
            m["sliced_for_model"] = json!(printer(s));
        }
        for (src, k, dst, sep) in [
            ("filament_type", "type", "filament_type", ", "),
            ("filament_colour", "color", "filament_color", ","),
        ] {
            let mut list = slots
                .iter()
                .map(|f| string(f, k))
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>();
            if list.is_empty() {
                list.extend(array(&cfg[src]).iter().filter_map(Value::as_str));
            }
            let mut seen = HashSet::new();
            list.retain(|v| !v.is_empty() && seen.insert(*v));
            if !list.is_empty() {
                m[dst] = json!(list.join(sep));
            }
        }
        if !slots.is_empty() {
            m["filament_slots"] = Value::Array(slots);
        }
        m
    }
    fn colors(&self) -> Vec<String> {
        let mut values = Vec::new();
        for f in self.plates.values().flat_map(|p| &p.filaments) {
            if let Some(i) = integer(&f["slot_id"]).filter(|n| (1..=256).contains(n))
                && let Some(color) = f["color"].as_str().filter(|s| !s.is_empty())
            {
                if i > values.len() {
                    values.resize(i, "#00AE42".to_owned());
                }
                values[i - 1] = color.to_owned();
            }
        }
        if values.is_empty() {
            values.extend(
                array(&self.settings["filament_colour"])
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned),
            );
        }
        values
    }
    fn volume(&self) -> Value {
        let mut volume = json!({"x":256,"y":256,"z":256});
        for axis in ["x", "y"] {
            let max = array(&self.settings["printable_area"])
                .iter()
                .filter_map(|s| s.as_str()?.split_once('x'))
                .filter_map(|(x, y)| {
                    if axis == "x" {
                        x.parse::<u32>().ok()
                    } else {
                        y.parse().ok()
                    }
                })
                .max();
            if let Some(n) = max.filter(|n| *n > 0) {
                volume[axis] = json!(n);
            }
        }
        if let Some(h) = integer(&self.settings["printable_height"]) {
            volume["z"] = json!(h);
        }
        volume
    }
    fn list(&self, z: &mut Archive, archive_id: i64) -> Vec<Value> {
        let indices = if self.codes.is_empty() {
            &self.alternatives
        } else {
            &self.codes
        };
        let mut budget = CONFIG_LIMIT;
        let mut result = Vec::with_capacity(indices.len());
        for &i in indices {
            let empty = Plate::default();
            let p = self.plates.get(&i).unwrap_or(&empty);
            let mut objects = p.objects.clone();
            if objects.is_empty()
                && budget > 0
                && let Ok(bytes) = read(z, &format!("Metadata/plate_{i}.json"))
            {
                budget = budget.saturating_sub(bytes.len() as u64);
                if let Ok(data) = serde_json::from_slice::<Value>(&bytes) {
                    let mut seen = HashSet::new();
                    for name in array(&data["bbox_objects"])
                        .iter()
                        .filter_map(|o| o["name"].as_str())
                    {
                        if seen.insert(name) {
                            objects.push(name.to_owned());
                        }
                    }
                }
            }
            if objects.is_empty() {
                objects.extend(p.ids.iter().map(|id| {
                    self.object_names
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| format!("Object {id}"))
                }));
            }
            let thumb = self.previews.contains(&i);
            let filaments = p
                .filaments
                .iter()
                .map(|f| {
                    let mut out = fields(f, &["slot_id", "type", "color", "used_meters"]);
                    out["used_grams"] = json!(rounded(number(f, "used_grams"), 10.));
                    out
                })
                .collect::<Vec<_>>();
            result.push(json!({
                "index":i,
                "name":p.name.as_ref().or_else(||objects.first()),
                "objects":objects,
                "object_ids":p.ids,
                "object_count":objects.len(),
                "has_thumbnail":thumb,
                "thumbnail_url":thumb.then(||format!("/api/v1/archives/{archive_id}/plate-thumbnail/{i}")),
                "print_time_seconds":p.seconds,
                "filament_used_grams":p.grams,
                "filaments":filaments,
                "bed_type":p.bed
            }));
        }
        result
    }
    fn requirements(&self, plate: Option<u32>) -> ApiResult<Vec<Value>> {
        if let Some(i) = plate
            && !(self.plates.contains_key(&i)
                || self.alternatives.contains(&i)
                || self.codes.contains(&i)
                || (i == 1
                    && self.plates.is_empty()
                    && self.alternatives.is_empty()
                    && self.codes.is_empty()))
        {
            return Err(ApiError::bad(format!("Plate {i} not found in archive")));
        }
        let mut by_slot = BTreeMap::new();
        for (i, p) in &self.plates {
            if plate.is_some_and(|n| n != *i) {
                continue;
            }
            for f in &p.filaments {
                let Some(slot) = integer(&f["slot_id"]) else {
                    continue;
                };
                let old = by_slot.entry(slot).or_insert(Value::Null);
                if number(old, "used_grams") < number(f, "used_grams") {
                    *old = f.clone();
                }
            }
        }
        let cfg = &self.settings;
        if by_slot.is_empty() {
            let types = array(&cfg["filament_type"]);
            let colors = array(&cfg["filament_colour"]);
            for i in 0..types.len().max(colors.len()) {
                by_slot.insert(
                    i + 1,
                    json!({
                        "slot_id":i+1,
                        "type":types.get(i).and_then(Value::as_str).unwrap_or_default(),
                        "color":colors.get(i).and_then(Value::as_str).unwrap_or_default(),
                        "used_grams":0,
                        "used_meters":0
                    }),
                );
            }
        }
        let physical = array(&cfg["physical_extruder_map"]);
        let active = array(&cfg["extruder_nozzle_stats"])
            .iter()
            .enumerate()
            .filter(|(_, v)| {
                v.as_str().is_some_and(|s| {
                    s.split('|').any(|p| {
                        p.split_once('#')
                            .is_some_and(|(_, n)| n != "0" && !n.is_empty())
                    })
                })
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        let single_group = self.groups.values().collect::<HashSet<_>>().len() <= 1;
        for (&slot, f) in &mut by_slot {
            f["used_grams"] = json!(rounded(number(f, "used_grams"), 10.));
            f["used_in_plate"] = json!(true);
            if physical.len() > 1 {
                let group = if active.len() == 1 && single_group {
                    active.first().copied()
                } else {
                    self.groups.get(&slot).copied().or_else(|| {
                        integer(array(&cfg["filament_nozzle_map"]).get(slot.checked_sub(1)?)?)
                    })
                };
                if let Some(nozzle) = group.and_then(|n| physical.get(n)).and_then(integer) {
                    f["nozzle_id"] = json!(nozzle);
                }
            }
        }
        Ok(by_slot.into_values().collect())
    }
}

const PAGE_KEYS: &[(&str, &str)] = &[
    ("Title", "title"),
    ("Description", "description"),
    ("Designer", "designer"),
    ("License", "license"),
    ("Copyright", "copyright"),
    ("ProfileTitle", "profile_title"),
    ("ProfileDescription", "profile_description"),
    ("DesignerUserId", "designer_user_id"),
    ("CreationDate", "creation_date"),
    ("ModificationDate", "modification_date"),
    ("Origin", "origin"),
    ("ProfileCover", "profile_cover"),
    ("ProfileUserId", "profile_user_id"),
    ("ProfileUserName", "profile_user_name"),
    ("DesignModelId", "design_model_id"),
    ("DesignProfileId", "design_profile_id"),
    ("DesignRegion", "design_region"),
];
fn unescape(raw: &str) -> String {
    let mut text = raw.trim().to_owned();
    for _ in 0..4 {
        let Ok(next) = quick_xml::escape::unescape(&text) else {
            break;
        };
        if next == text {
            break;
        }
        text = next.into_owned();
    }
    text.replace('\u{a0}', " ")
}
fn page_fields(xml: &[u8]) -> Value {
    let mut out = json!({});
    for &(_, k) in PAGE_KEYS {
        out[k] = Value::Null;
    }
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.local_name().as_ref() == "metadata" => {
                let name = attr(&e, "name");
                if let Some(&(_, k)) = PAGE_KEYS.iter().find(|(n, _)| *n == name)
                    && let Ok(value) = reader.read_text(e.name())
                {
                    let s = unescape(value.as_ref());
                    if !s.is_empty() {
                        out[k] = json!(s);
                    }
                }
            }
            Ok(Event::Start(e)) if matches!(e.local_name().as_ref(), "resources" | "build") => {
                break;
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => (),
        }
    }
    out
}
fn project_page(z: &mut Archive, i: i64) -> Value {
    let mut data = page_fields(&prefix(z, MODEL, CONFIG_LIMIT));
    for (prefix, key) in [
        ("Auxiliaries/Model Pictures/", "model_pictures"),
        ("Auxiliaries/Profile Pictures/", "profile_pictures"),
        ("Auxiliaries/.thumbnails/", "thumbnails"),
    ] {
        let mut images = vec![];
        for name in z
            .file_names()
            .flatten()
            .filter(|n| n.starts_with(prefix) && !n.ends_with('/'))
        {
            images.push(json!({"name":name.rsplit('/').next(),"path":name,"url":format!("/api/v1/archives/{i}/project-image/{}",files::encoded(&name))}));
        }
        data[key] = Value::Array(images);
    }
    data
}
fn model_metadata(z: &mut Archive, m: &mut Value, doc: &Document) {
    let raw = prefix(z, MODEL, CONFIG_LIMIT);
    let page = page_fields(&raw);
    if let Some(title) = page["title"].as_str() {
        let mut title = title.to_owned();
        if let [i] = doc.sliced.as_slice()
            && *i > 1
            && !title.contains(&format!("Plate {i}"))
        {
            title.push_str(&format!(" - Plate {i}"));
        }
        m["print_name"] = json!(title);
    }
    if page["designer"].is_string() {
        m["designer"] = page["designer"].clone();
    }
    static URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"https?://makerworld\.com/[^\s<>"']+/models/([0-9]+)"#).unwrap()
    });
    static DSM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"DSM0+([0-9]+)").unwrap());
    let xml = String::from_utf8_lossy(&raw);
    if let Some(c) = URL.captures(&xml) {
        m["makerworld_url"] = json!(&c[0]);
        m["makerworld_model_id"] = json!(&c[1]);
    } else if let Some(c) = DSM.captures(&xml) {
        m["makerworld_url"] = json!(format!("https://makerworld.com/en/models/{}", &c[1]));
        m["makerworld_model_id"] = json!(&c[1]);
    }
}
fn gcode_header(z: &mut Archive, m: &mut Value) {
    let code = z
        .file_names()
        .flatten()
        .find(|n| n.ends_with(".gcode"))
        .map(|v| v.into_owned());
    let Some(name) = code else { return };
    let bytes = prefix(z, &name, 4096);
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Some((key, value)) = line.trim_start_matches(';').trim().split_once([':', '=']) else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            "total layer number" => {
                if let Ok(v) = value.trim().parse::<u32>() {
                    m["total_layers"] = json!(v);
                }
            }
            "total filament weight [g]" if m["filament_used_grams"].is_null() => {
                if let Some(v) = float(value) {
                    m["filament_used_grams"] = json!(v);
                }
            }
            "total filament length [mm]" => {
                if let Some(v) = float(value) {
                    m["filament_used_mm"] = json!(v);
                }
            }
            "printer_model" if m["sliced_for_model"].is_null() => {
                m["sliced_for_model"] = json!(printer(value))
            }
            _ => (),
        }
    }
}
pub(super) fn metadata(path: &DiskPath) -> ApiResult<(Value, Option<Vec<u8>>)> {
    let mut z = open(path)?;
    let doc = Document::parse(&mut z);
    let mut m = doc.metadata();
    gcode_header(&mut z, &mut m);
    model_metadata(&mut z, &mut m, &doc);
    Ok((m, doc.preview(&mut z)))
}
fn mesh(z: &mut Archive) -> bool {
    let names = z
        .file_names()
        .flatten()
        .filter(|s| s.ends_with(".model"))
        .map(|n| n.into_owned())
        .collect::<Vec<_>>();
    let mut budget = CONFIG_LIMIT;
    for name in names {
        if budget == 0 {
            break;
        }
        let data = prefix(z, &name, budget.min(1024 * 1024));
        budget -= data.len() as u64;
        let xml = String::from_utf8_lossy(&data);
        if xml.contains("<mesh") || xml.contains("<vertex") {
            return true;
        }
    }
    false
}
pub(super) async fn capabilities(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    let row = visible(&app, &actor, i).await?;
    let path = files::path(&app, &row, "file_path")?;
    let source = files::path(&app, &row, "source_3mf_path").ok();
    files::blocking(move || {
        let mut volume = json!({"x":256,"y":256,"z":256});
        let mut colors = vec![];
        let mut model = false;
        if let Some(path) = &source
            && let Ok(mut z) = open(path)
        {
            let doc = Document::parse(&mut z);
            volume = doc.volume();
            colors = doc.colors();
            model = mesh(&mut z);
        }
        let mut gcode = files::raw(&row);
        if !gcode {
            let mut z = open(&path)?;
            gcode = z
                .file_names()
                .flatten()
                .any(|n| n.starts_with("Metadata/") && n.ends_with(".gcode"));
            model = model || mesh(&mut z);
            let d = Document::parse(&mut z);
            if colors.is_empty() {
                colors = d.colors();
            }
            if volume["x"] == 256 && volume["y"] == 256 {
                volume = d.volume();
            }
        }
        Ok(Json(json!({
            "has_model":model,
            "has_gcode":gcode,
            "has_source":source.is_some(),
            "build_volume":volume,
            "filament_colors":colors
        })))
    })
    .await
}
pub(super) async fn plates(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    let row = visible(&app, &actor, i).await?;
    let path = files::path(&app, &row, "file_path")?;
    files::blocking(move || {
        let mut out = json!({
            "archive_id":i,
            "filename":row["filename"],
            "plates":[],
            "is_multi_plate":false,
            "has_gcode":true,
            "embedded_printer":null,
            "embedded_process":null
        });
        if !files::raw(&row) {
            let mut z = open(&path)?;
            let doc = Document::parse(&mut z);
            let plates = doc.list(&mut z, i);
            out["is_multi_plate"] = json!(plates.len() > 1);
            out["plates"] = Value::Array(plates);
            out["has_gcode"] = json!(!doc.codes.is_empty());
            out["embedded_printer"] = json!(first(&doc.settings["printer_settings_id"]).as_str());
            out["embedded_process"] = json!(first(&doc.settings["print_settings_id"]).as_str());
        }
        Ok(Json(out))
    })
    .await
}
#[derive(Deserialize)]
pub(super) struct PlateQuery {
    plate: Option<i64>,
    plate_id: Option<u32>,
}
pub(super) async fn requirements(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(q): Query<PlateQuery>,
) -> Data {
    let row = visible(&app, &actor, i).await?;
    let path = files::path(&app, &row, "file_path")?;
    files::blocking(move || {
        let slots = if files::raw(&row) {
            vec![]
        } else {
            Document::parse(&mut open(&path)?).requirements(q.plate_id)?
        };
        Ok(Json(json!({
            "archive_id":i,
            "filename":row["filename"],
            "plate_id":q.plate_id,
            "filaments":slots
        })))
    })
    .await
}
pub(super) async fn gcode(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(q): Query<PlateQuery>,
    h: HeaderMap,
) -> ApiResult<Response> {
    let row = visible(&app, &actor, i).await?;
    let path = files::path(&app, &row, "file_path")?;
    if q.plate.is_some_and(|p| p < 1) {
        return Err(ApiError::bad("Plate index must be >= 1"));
    }
    if files::raw(&row) {
        if q.plate.is_some_and(|p| p != 1) {
            return Err(ApiError::not_found("Plate not found in this archive"));
        }
        return files::serve(path, h, "text/plain; charset=utf-8", None, true).await;
    }
    let file = files::blocking(move || {
        let mut z = open(&path)?;
        let name = z
            .file_names()
            .flatten()
            .find(|s| {
                s.starts_with("Metadata/")
                    && s.ends_with(".gcode")
                    && q.plate
                        .is_none_or(|p| index(s).is_some_and(|(n, _)| i64::from(n) == p))
            })
            .map(|s| s.into_owned())
            .ok_or_else(|| ApiError::not_found("No G-code found for this plate"))?;
        let mut code = z
            .by_name(&name)
            .map_err(invalid)?
            .take(files::MAX_BYTES + 1);
        let mut temp = tempfile::tempfile()?;
        if std::io::copy(&mut code, &mut temp)? > files::MAX_BYTES {
            return Err(ApiError::new(413, "G-code exceeds the extraction limit"));
        }
        temp.rewind()?;
        Ok(temp)
    })
    .await?;
    let body = Body::from_stream(tokio_util::io::ReaderStream::new(fs::File::from_std(file)));
    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        body,
    )
        .into_response())
}
async fn picture(app: &App, actor: &Actor, i: i64, name: Option<String>) -> ApiResult<Response> {
    let path = files::path(app, &visible(app, actor, i).await?, "file_path")?;
    files::blocking(move || {
        let mut z = open(&path)?;
        if let Some(n) = name {
            return Ok(files::bytes(read(&mut z, &n)?, files::mime(&n)));
        }
        let data = Document::parse(&mut z)
            .preview(&mut z)
            .ok_or_else(|| ApiError::not_found("No plate preview found in 3MF file"))?;
        Ok(files::bytes(data, "image/png"))
    })
    .await
}
pub(super) async fn preview(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> ApiResult<Response> {
    picture(&app, &actor, i, None).await
}
pub(super) async fn thumbnail(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((i, n)): Path<(i64, u32)>,
) -> ApiResult<Response> {
    picture(&app, &actor, i, Some(format!("Metadata/plate_{n}.png"))).await
}
pub(super) async fn image(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((i, n)): Path<(i64, String)>,
) -> ApiResult<Response> {
    if !n.starts_with("Auxiliaries/") || !files::mime(&n).starts_with("image/") {
        return Err(ApiError::not_found("Image not found in 3MF file"));
    }
    picture(&app, &actor, i, Some(n)).await
}
pub(super) async fn page(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    let path = files::path(&app, &visible(&app, &actor, i).await?, "file_path")?;
    files::blocking(move || Ok(Json(project_page(&mut open(&path)?, i)))).await
}

// Preserve the geometry stream byte-for-byte, including namespace prefixes.
// Only rewrite the bounded metadata header. Copy unrelated ZIP entries raw.
fn patch_model(mut input: impl Read, mut output: impl Write, updates: &Value) -> ApiResult<()> {
    let mut buf = vec![];
    input.by_ref().take(CONFIG_LIMIT).read_to_end(&mut buf)?;
    let mut reader = Reader::from_reader(buf.as_slice());
    let mut copied = 0;
    let mut pending = BTreeMap::new();
    for &(name, k) in &PAGE_KEYS[..7] {
        if let Some(v) = updates[k].as_str() {
            pending.insert(name, quick_xml::escape::escape(v));
        } else if !updates[k].is_null() {
            return Err(ApiError::invalid(format!("Invalid {k}")));
        }
    }
    let mut model = false;
    loop {
        let start = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) if e.local_name().as_ref() == "model" => model = true,
            Ok(Event::Start(e)) if e.local_name().as_ref() == "metadata" => {
                let key = attr(&e, "name");
                if let Some(value) = pending.remove(key.as_str()) {
                    output.write_all(&buf[copied..reader.buffer_position() as usize])?;
                    output.write_all(value.as_bytes())?;
                    let span = reader
                        .read_to_end(e.name())
                        .map_err(|_| ApiError::bad("Invalid project metadata"))?;
                    copied = span.end as usize;
                }
            }
            Ok(event)
                if match &event {
                    Event::Start(e) | Event::Empty(e) => {
                        matches!(e.local_name().as_ref(), "resources" | "build")
                    }
                    Event::End(e) => e.local_name().as_ref() == "model",
                    _ => false,
                } =>
            {
                output.write_all(&buf[copied..start])?;
                for (key, value) in pending {
                    write!(output, "<metadata name=\"{key}\">{value}</metadata>")?;
                }
                copied = start;
                break;
            }
            Ok(Event::Eof) | Err(_) => {
                return Err(ApiError::bad("Invalid or oversized project metadata"));
            }
            _ => (),
        }
    }
    if !model {
        return Err(ApiError::bad("Missing model"));
    }
    output.write_all(&buf[copied..])?;
    if std::io::copy(&mut input.take(files::MAX_BYTES + 1), &mut output)? > files::MAX_BYTES {
        return Err(ApiError::new(413, "Model too large"));
    }
    Ok(())
}
pub(super) async fn edit(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Json(updates): Json<Value>,
) -> Data {
    let row = app.db.get(ARCHIVES, i).await?;
    authorize(&actor, &row, "archives:update")?;
    let path = files::path(&app, &row, "file_path")?;
    let dest = path.clone();
    let (temp, hash, page, size) = files::blocking(move || {
        let mut z = open(&path)?;
        let model = z
            .index_for_name(MODEL)
            .ok_or_else(|| ApiError::bad("No 3D model in archive"))?;
        let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(absent)?)?;
        let mut out = ZipWriter::new(temp.as_file_mut());
        for index in 0..z.len() {
            let entry = z.by_index(index).map_err(invalid)?;
            if index == model {
                out.start_file(MODEL, SimpleFileOptions::default())
                    .map_err(invalid)?;
                patch_model(entry, &mut out, &updates)?;
            } else {
                out.raw_copy_file(entry).map_err(invalid)?;
            }
        }
        out.finish().map_err(invalid)?.sync_all()?;
        let size = temp.as_file().metadata()?.len();
        let hash = files::file_hash(temp.path())?;
        let page = project_page(&mut open(temp.path())?, i);
        Ok((temp, hash, page, size))
    })
    .await?;
    let mut tx = app.db.begin().await?;
    let current = writable(&mut tx, &actor, i, "archives:update").await?;
    if current["file_path"] != row["file_path"] || current["content_hash"] != row["content_hash"] {
        return Err(ApiError::conflict("Archive changed during edit"));
    }
    tx.update(ARCHIVES, i, json!({"content_hash":hash,"file_size":size}))
        .await?;
    files::commit_file(tx, Some(&dest), Some((temp.into_temp_path(), &dest))).await?;
    Ok(Json(page))
}
