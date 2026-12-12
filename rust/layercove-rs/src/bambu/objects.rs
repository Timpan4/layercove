//! Object IDs must come from the active plate, never from the skip request.
use super::*;
use quick_xml::{Reader, events::Event};
use std::{collections::VecDeque, io::Read};
use tokio::fs::File;
use zip::ZipArchive;

const LIMIT: u64 = 4 * 1024 * 1024;

fn member(zip: &mut ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(name).ok()?.take(LIMIT + 1);
    let mut bytes = Vec::new();
    if entry.read_to_end(&mut bytes).ok()? as u64 > LIMIT {
        return None;
    }
    Some(bytes)
}

fn parse(file: std::fs::File, plate: u64) -> Option<Value> {
    let mut zip = ZipArchive::new(file).ok()?;
    let xml = member(&mut zip, "Metadata/slice_info.config")?;
    let mut reader = Reader::from_reader(xml.as_slice());
    reader.config_mut().expand_empty_elements = true;
    let mut selected = false;
    let mut index = 1;
    let mut objects = vec![];
    loop {
        match reader.read_event().ok()? {
            Event::Eof => return None,
            Event::Start(e) => {
                let attr = |field: &str| {
                    e.try_get_attribute(field)
                        .ok()
                        .flatten()?
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .ok()
                        .map(|s| s.into_owned())
                };
                match e.name().as_ref() {
                    "plate" => {
                        if let Some(value) = attr("plate_idx") {
                            index = value.parse().ok()?;
                        }
                        selected = true;
                    }
                    "metadata" if selected && attr("key").as_deref() == Some("index") => {
                        index = attr("value")?.parse().ok()?;
                    }
                    "object"
                        if selected
                            && !attr("skipped").is_some_and(|s| s.eq_ignore_ascii_case("true")) =>
                    {
                        let id = attr("identify_id")?.parse::<u32>().ok()?;
                        let name = attr("name")?;
                        objects
                            .push(json!({"id":id,"name":name,"x":null,"y":null,"skipped":false}));
                    }
                    _ => {}
                }
            }
            Event::End(e) if e.name().as_ref() == "plate" => {
                if selected && plate == index {
                    break;
                }
                selected = false;
                objects.clear();
                index = index.checked_add(1)?;
            }
            _ => {}
        }
    }
    let metadata = member(&mut zip, &format!("Metadata/plate_{index}.json"))
        .and_then(|v| serde_json::from_slice::<Value>(&v).ok())
        .unwrap_or_default();
    let mut boxes: HashMap<&str, VecDeque<&Value>> = HashMap::new();
    for obj in list(&metadata["bbox_objects"]) {
        boxes
            .entry(text(&obj["name"]))
            .or_default()
            .push_back(&obj["bbox"]);
    }
    for obj in &mut objects {
        if let Some(b) = boxes
            .get_mut(text(&obj["name"]))
            .and_then(VecDeque::pop_front)
        {
            for (key, i) in [("x", 0), ("y", 1)] {
                if let (Some(a), Some(b)) = (number(&b[i]), number(&b[i + 2])) {
                    obj[key] = json!((a + b) / 2.0);
                }
            }
        }
    }
    let bbox = list(&metadata["bbox_all"])
        .iter()
        .filter_map(number)
        .collect::<Vec<_>>();
    Some(
        json!({"total":objects.len(),"objects":objects,"bbox_all":if bbox.len()==4{Some(bbox)}else{None}}),
    )
}

pub(super) async fn load(app: &App, d: &Device, status: &Value, port: u16) -> ApiResult<Value> {
    let running = matches!(text(&status["state"]), "RUNNING" | "PAUSE");
    let empty =
        json!({"objects":[],"total":0,"is_printing":running,"skipped_count":0,"bbox_all":null});
    let subtask = text(&status["subtask_name"]);
    if !running || subtask.is_empty() {
        return Ok(empty);
    }
    let Some(plate) = status["current_plate_id"].as_u64().filter(|n| *n > 0) else {
        return Ok(empty);
    };
    let correlation = text(&status["provider_correlation_id"]);
    let candidates = if let Some(remote) = dispatch::remote_name(correlation)
        && dispatch::job_id(correlation).as_deref() == status["provider_job_id"].as_str()
    {
        vec![remote]
    } else {
        let name = ftp::filename(subtask)?;
        let mut candidates = vec![];
        for stem in [name.to_string(), name.replace(' ', "_")] {
            if stem.ends_with(".3mf") {
                candidates.push(stem);
            } else {
                candidates.extend([format!("{stem}.gcode.3mf"), format!("{stem}.3mf")]);
            }
            if !name.contains(' ') {
                break;
            }
        }
        candidates
    };
    let mut ftp = ftp::Ftp::connect(d, port).await?;
    for name in candidates {
        for dir in ["", "/cache", "/model"] {
            let root = app.data_dir.clone();
            let (file, target) = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
                let file = tempfile::tempfile_in(root)?;
                let target = File::from_std(file.try_clone()?);
                Ok((file, target))
            })
            .await
            .map_err(|_| ApiError::internal("Cannot stage plate metadata"))??;
            match ftp.download(&format!("{dir}/{name}"), target).await {
                Ok(()) => {}
                Err(e) if e.status.as_u16() == 404 => continue,
                Err(e) => return Err(e),
            }
            let Some(mut out) = tokio::task::spawn_blocking(move || parse(file, plate))
                .await
                .map_err(|_| ApiError::internal("Cannot read plate metadata"))?
            else {
                continue;
            };
            let current = app.status(d.id).await?;
            if current["provider_correlation_id"] != status["provider_correlation_id"]
                || current["current_plate_id"] != plate
                || current["subtask_name"] != status["subtask_name"]
                || !matches!(text(&current["state"]), "RUNNING" | "PAUSE")
            {
                return Err(ApiError::conflict("Print changed while loading objects"));
            }
            let skipped = app
                .db
                .find(
                    "device_commands",
                    json!({"printer_id":d.id,"operation":"print/skip-objects"}),
                )
                .await?;
            let mut count = 0;
            if let Some(objects) = out["objects"].as_array_mut() {
                for object in objects {
                    if skipped.iter().any(|row| {
                        row["result"]["provider_correlation_id"]
                            == status["provider_correlation_id"]
                            && list(&row["result"]["skipped_objects"]).contains(&object["id"])
                    }) {
                        object["skipped"] = json!(true);
                        count += 1;
                    }
                }
            }
            out["skipped_count"] = json!(count);
            out["is_printing"] = json!(true);
            return Ok(out);
        }
    }
    Ok(empty)
}
