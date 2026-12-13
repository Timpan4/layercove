use super::{
    metadata::Metadata,
    service::{Instance, Socket},
    *,
};
use crate::Tx;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    net::IpAddr,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};

pub(super) const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;

pub(super) async fn receive(
    vp: &Instance,
    mut socket: Socket,
    peer: IpAddr,
    name: &str,
) -> ApiResult<()> {
    let mode = mode(text(&vp.row["mode"]))?;
    let parent = match mode {
        "review" => format!("virtual_printer/uploads/{}", vp.id),
        "archive" | "queue" => "archive/unassigned".to_owned(),
        _ => return Err(ApiError::bad("Unsupported upload mode")),
    };
    let root = vp.app.data_dir.clone();
    let dir = tokio::task::spawn_blocking(move || {
        tempfile::Builder::new()
            .prefix("vp-")
            .tempdir_in(private_dir(&root, &parent)?)
    })
    .await
    .map_err(|_| ApiError::internal("Upload directory unavailable"))??;
    // Keep the original display filename but never let repeated uploads of
    // the same name overwrite data that another pending row still references.
    let path = dir.path().join(name);
    let mut file = tokio::fs::File::create_new(&path).await?;
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut buffer = vec![0u8; 65536];
    loop {
        let read = tokio::select! {
            _=vp.stop.cancelled()=>return Err(ApiError::conflict("Upload cancelled")),
            result=timeout(Duration::from_secs(60),socket.read(&mut buffer))=>result.map_err(|_|ApiError::bad("Data connection timed out"))?,
        };
        let n = match read {
            Ok(0) => break,
            // Some slicers disconnect without TLS close_notify. A partial
            // ZIP still fails central-directory validation below.
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            result => result?,
        };
        size += n as u64;
        if size > MAX_BYTES {
            return Err(ApiError::bad("Upload too large"));
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n]).await?;
    }
    let _ = timeout(Duration::from_secs(5), socket.shutdown()).await;
    drop(socket);
    file.sync_all().await?;
    drop(file);
    let relative = path
        .strip_prefix(&vp.app.data_dir)
        .map_err(|_| ApiError::bad("Invalid file path"))?
        .to_string_lossy()
        .into_owned();
    let mut meta = tokio::task::spawn_blocking(move || metadata::inspect(&path))
        .await
        .map_err(|_| ApiError::internal("3MF inspection failed"))??;
    let mut data = json!({"filename":name,"file_path":relative,"file_size":size});
    if mode != "review"
        && let Some(image) = meta.thumbnail.take()
    {
        let thumb = dir.path().join("thumbnail.png");
        tokio::fs::write(&thumb, image).await?;
        data["thumbnail_path"] = json!(
            thumb
                .strip_prefix(&vp.app.data_dir)
                .map_err(|_| ApiError::bad("Invalid thumbnail path"))?
        );
    }
    let mut tx = vp.app.db.begin().await?;
    vp.current(&mut tx).await?;
    if mode == "review" {
        data["source_ip"] = json!(peer);
        data["metadata_print_name"] = json!(meta.title);
        data["status"] = json!("pending");
        data["uploaded_at"] = json!(crate::now());
        tx.insert("pending_uploads", data).await?;
        tx.commit().await?;
        let _ = dir.keep();
        return Ok(());
    }
    let stem = if name.to_ascii_lowercase().ends_with(".gcode.3mf") {
        &name[..name.len() - 10]
    } else {
        &name[..name.len() - 4]
    };
    let prefer_file = tx
        .setting("virtual_printer_archive_name_source")
        .await?
        .as_deref()
        == Some("filename");
    data["print_name"] = json!(if prefer_file {
        stem
    } else {
        meta.title.as_deref().unwrap_or(stem)
    });
    data["content_hash"] = json!(hex::encode(hash.finalize()));
    data["status"] = json!("archived");
    data["completed_at"] = json!(crate::now());
    if let Some(p) = meta.plates.first() {
        data["print_time_seconds"] = json!(p.seconds);
        if p.grams > 0. {
            data["filament_used_grams"] = json!(p.grams);
        }
        let kinds = p.types.iter().cloned().collect::<Vec<_>>().join(", ");
        if !kinds.is_empty() && kinds.len() <= 50 {
            data["filament_type"] = json!(kinds);
        }
    }
    data["extra_data"] =
        json!({"source":"virtual_printer","source_ip":peer,"print_name":meta.title});
    let archive = tx.insert("print_archives", data).await?;
    if mode == "queue" {
        let mut options = vp.options.lock().await;
        let early = options.take(peer, name).and_then(|entry| match entry {
            Message::Options(v) => Some(v),
            _ => None,
        });
        let archive_id = id(&archive)?;
        enqueue(&mut tx, &vp.row, archive_id, meta, early.as_ref()).await?;
        tx.commit().await?;
        let _ = dir.keep();
        if early.is_none() {
            options.remember(peer, name, Message::Archive(archive_id));
        }
    } else {
        tx.commit().await?;
        let _ = dir.keep();
    }
    let event = json!({"type":"archive_created","data":fields(&archive,&["id","printer_id","filename","print_name","status"])});
    if vp.app.publish(event).await.is_err() {
        tracing::warn!(vp = vp.id, "Archive notification failed");
    }
    Ok(())
}

const FLAGS: [(&str, &str, bool); 5] = [
    ("bed_leveling", "bed_levelling", true),
    ("flow_cali", "flow_cali", false),
    ("vibration_cali", "vibration_cali", true),
    ("layer_inspect", "layer_inspect", false),
    ("timelapse", "timelapse", false),
];

// The upload transaction already owns the serialized write lock. Create
// the archive and every plate atomically, in the same scope as manual jobs.
async fn enqueue(
    tx: &mut Tx,
    row: &Value,
    archive_id: i64,
    meta: Metadata,
    options: Option<&Value>,
) -> ApiResult<()> {
    let target = &row["target_printer_id"];
    let mut position = tx
        .find(
            "print_queue",
            json!({"printer_id":target,"status":"pending"}),
        )
        .await?
        .iter()
        .filter_map(|v| v["position"].as_i64())
        .max()
        .unwrap_or(0);
    let mut base = json!({"printer_id":target,"archive_id":archive_id,"status":"pending",
        "manual_start":row["auto_dispatch"]!=true,"gcode_injection":row["gcode_injection"]==true});
    if target.is_null() {
        base["target_model"] = json!(model_name(model_code(row)));
    }
    for (_, field, fallback) in FLAGS {
        let setting = tx.setting(&format!("default_{field}")).await?;
        base[field] = json!(setting.map_or(fallback, |s| s.eq_ignore_ascii_case("true")));
    }
    if let Some(selected) = options.and_then(Value::as_object) {
        for (k, v) in selected {
            base[k] = v.clone();
        }
    } else if row["auto_dispatch"] == true {
        // Slicers send MQTT after receiving 226. Give that command the same
        // five-second window as the Python manager without keeping a DB
        // transaction open or losing the queue item on worker failover.
        base["scheduled_time"] =
            json!((chrono::Utc::now() + chrono::Duration::seconds(5)).to_rfc3339());
    }
    for plate in meta.plates {
        position = position
            .checked_add(1)
            .ok_or_else(|| ApiError::conflict("Queue position overflow"))?;
        let mut job = base.clone();
        job["position"] = json!(position);
        job["plate_id"] = json!(plate.number);
        if !plate.types.is_empty() {
            job["required_filament_types"] = json!(serde_json::to_string(&plate.types)?);
        }
        if row["queue_force_color_match"] == true && !plate.overrides.is_empty() {
            job["filament_overrides"] = json!(serde_json::to_string(&plate.overrides)?);
        }
        tx.insert("print_queue", job).await?;
    }
    Ok(())
}

enum Message {
    Options(Value),
    Archive(i64),
}
#[derive(Default)]
pub(super) struct Options(VecDeque<(Instant, IpAddr, String, Message)>);

impl Options {
    fn take(&mut self, peer: IpAddr, name: &str) -> Option<Message> {
        self.0
            .retain(|(at, _, _, _)| at.elapsed() < Duration::from_secs(30));
        let index = self
            .0
            .iter()
            .position(|(_, p, n, _)| *p == peer && n == name)?;
        self.0.remove(index).map(|(_, _, _, v)| v)
    }
    fn remember(&mut self, peer: IpAddr, name: &str, value: Message) {
        if self.0.len() >= 128 {
            self.0.pop_front();
        }
        self.0
            .push_back((Instant::now(), peer, name.to_owned(), value));
    }
}

fn selected(command: &Value) -> Value {
    let mut result = json!({});
    for (wire, field, _) in FLAGS {
        if let Some(flag) = command[wire]
            .as_bool()
            .or_else(|| command[wire].as_i64().map(|n| n != 0))
        {
            result[field] = json!(flag);
        }
    }
    let raw = &command["nozzle_mapping"];
    let parsed = raw
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    if let Some(values) = parsed
        .as_ref()
        .unwrap_or(raw)
        .as_array()
        .filter(|v| v.len() <= 256 && v.iter().all(Value::is_i64))
    {
        result["nozzle_mapping"] = json!(json!(values).to_string());
    }
    result
}

pub(super) async fn command(
    vp: &Instance,
    peer: IpAddr,
    name: &str,
    command: &Value,
) -> ApiResult<()> {
    if mode(text(&vp.row["mode"]))? != "queue" {
        return Ok(());
    }
    let selected = selected(command);
    // Acquire in the same order as receive(). Only pending jobs for this
    // upload may inherit late options, never a started job or another peer.
    let mut tx = vp.app.db.begin().await?;
    vp.current(&mut tx).await?;
    let mut options = vp.options.lock().await;
    if let Some(Message::Archive(archive)) = options.take(peer, name) {
        if selected.as_object().is_some_and(|o| !o.is_empty()) {
            tx.update_where(
                "print_queue",
                json!({"archive_id":archive,"status":"pending"}),
                selected,
            )
            .await?;
        }
        tx.commit().await?;
    } else {
        options.remember(peer, name, Message::Options(selected));
        tx.commit().await?;
    }
    Ok(())
}
