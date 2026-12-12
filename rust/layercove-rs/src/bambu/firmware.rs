//! Only the catalog owner supplies firmware paths. This provider never
//! downloads a client URL or performs a firmware install.
use super::*;
use tokio::fs::File;

const RESERVE: u64 = 100 * 1024 * 1024;

pub(super) struct Progress<'a> {
    app: &'a App,
    id: i64,
    filename: &'a str,
    version: &'a str,
}
impl Progress<'_> {
    pub async fn update(&self, status: &str, progress: u64) -> ApiResult<()> {
        let message = match status {
            "complete" => "Firmware uploaded to the printer SD card",
            "error" => "Firmware upload failed",
            _ => "Uploading firmware to printer",
        };
        let mut data = json!({"status":status,"progress":progress,"message":message,"error":if status=="error"{Some(message)}else{None},
            "firmware_filename":self.filename,"firmware_version":self.version});
        self.app
            .db
            .set_setting(&key(self.id), &data.to_string())
            .await?;
        data["type"] = json!("firmware_upload_progress");
        data["printer_id"] = json!(self.id);
        self.app.publish(data).await
    }
}
fn key(id: i64) -> String {
    format!("bambu_firmware_upload_{id}")
}

pub(super) async fn execute(
    app: &App,
    device: &Device,
    port: u16,
    op: &str,
    p: &Value,
) -> ApiResult<Value> {
    if op == "firmware/upload/status" {
        return match app.db.setting(&key(device.id)).await? {
            Some(saved) => Ok(serde_json::from_str(&saved)?),
            None => Ok(
                json!({"status":"idle","progress":0,"message":"","error":null,"firmware_filename":null,"firmware_version":null}),
            ),
        };
    }
    let status = app.status(device.id).await?;
    let card = status["sdcard"] == true;
    let version = text(&p["version"]);
    let target = p["target_version"].as_str().filter(|s| !s.is_empty());
    let filename = text(&p["filename"]);
    if text(&p["model"]).trim().to_ascii_uppercase() != device.model {
        return Err(ApiError::conflict("Firmware model changed"));
    }
    let available = !filename.is_empty()
        && !version.is_empty()
        && p["update_available"] == true
        && target.is_none_or(|t| version == t);
    let mut errors = vec![];
    if status["connected"] != true {
        errors.push("Printer not connected");
    }
    if !card {
        errors.push("No SD card inserted in printer");
    }
    if !available {
        errors.push("No matching firmware update available");
    }
    let path = if op == "firmware/upload" {
        let relative = text(&p["file_path"]);
        let identity = relative
            .strip_prefix("firmware/")
            .and_then(|tail| tail.split_once('/'));
        let name = ftp::filename(filename)?;
        if !identity.is_some_and(|(digest, base)| {
            base == name
                && digest.len() == 64
                && digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) {
            return Err(ApiError::bad("Firmware file mismatch"));
        }
        Some(app.file(relative)?)
    } else {
        None
    };
    let size = if let Some(path) = &path {
        tokio::fs::metadata(path).await?.len()
    } else {
        p["firmware_size"].as_u64().unwrap_or(RESERVE)
    };
    let mut ftp = if card && status["connected"] == true {
        Some(ftp::Ftp::connect(device, port).await?)
    } else {
        None
    };
    let free = if let Some(conn) = &mut ftp {
        conn.available().await?
    } else {
        None
    };
    let sufficient = card && free.is_none_or(|n| n >= size.saturating_add(RESERVE));
    if card && !sufficient {
        errors.push("Insufficient free space on SD card");
    }
    if op == "firmware/prepare" {
        return Ok(
            json!({"can_proceed":errors.is_empty(),"sd_card_present":card,"sd_card_free_space":free.map_or(json!(-1),Value::from),
            "firmware_size":size,"space_sufficient":sufficient,"update_available":available,
            "current_version":status["firmware_version"],"latest_version":p["latest_version"],"target_version":target,
            "firmware_filename":p["filename"],"errors":errors}),
        );
    }
    if let Some(error) = errors.first() {
        return Err(ApiError::bad(*error));
    }
    let path = path.ok_or_else(|| ApiError::bad("Firmware download unavailable"))?;
    if path.file_name().and_then(|s| s.to_str()) != Some(ftp::filename(filename)?) {
        return Err(ApiError::bad("Firmware file mismatch"));
    }
    let mut ftp = ftp.ok_or_else(|| ApiError::unavailable("Printer disconnected"))?;
    let progress = Progress {
        app,
        id: device.id,
        filename,
        version,
    };
    let file = File::open(path).await?;
    progress.update("uploading", 0).await?;
    if let Err(e) = ftp.upload(file, filename, Some(&progress)).await {
        progress.update("error", 0).await?;
        return Err(e);
    }
    progress.update("complete", 100).await?;
    Ok(json!({"started":true,"message":"Firmware uploaded to the printer SD card"}))
}
