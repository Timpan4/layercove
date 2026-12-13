//! Keep the Python calibration layout readable, including slot metadata.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, GrayImage, Rgb, imageops};
use serde::Serialize;
use std::{
    fs as disk,
    io::{ErrorKind, Write},
    path::Path as FsPath,
};

const MAX: usize = 5;

struct References {
    dir: PathBuf,
    pid: i64,
    meta: Value,
    slots: Vec<usize>,
}
impl References {
    fn path(&self, index: usize) -> PathBuf {
        self.dir
            .join(format!("printer_{}_ref_{index}.jpg", self.pid))
    }
    fn metadata(&self) -> PathBuf {
        self.dir.join(format!("printer_{}_metadata.json", self.pid))
    }
    fn save(&self) -> ApiResult<()> {
        self.replace(
            &self.metadata(),
            &serde_json::to_vec(&json!({"references":self.meta}))?,
        )
    }
    fn replace(&self, path: &FsPath, data: &[u8]) -> ApiResult<()> {
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(data)?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    fn get(&self, index: usize) -> ApiResult<Vec<u8>> {
        if !self.slots.contains(&index) {
            return Err(missing());
        }
        let path = self.path(index);
        if disk::symlink_metadata(&path)?.len() > 16 * 1024 * 1024 {
            return Err(no_frame());
        }
        Ok(disk::read(path)?)
    }
    fn remove(&mut self, index: usize) -> ApiResult<()> {
        if !self.slots.contains(&index) {
            return Err(missing());
        }
        disk::remove_file(self.path(index))?;
        let mut compact = json!({});
        for (next, &old) in self.slots.iter().filter(|&&slot| slot != index).enumerate() {
            if old != next {
                disk::rename(self.path(old), self.path(next))?;
            }
            compact[next.to_string()] = self.meta[old.to_string()].clone();
        }
        self.meta = compact;
        self.slots = (0..self.slots.len() - 1).collect();
        Ok(())
    }
}
fn missing() -> ApiError {
    ApiError::not_found("Reference not found")
}

async fn references_for<T: Send + 'static>(
    app: &App,
    pid: i64,
    work: impl FnOnce(&mut References) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let dir = app.data_dir.join("plate_calibration");
    capture::images(move || {
        disk::create_dir_all(&dir)?;
        let lock = disk::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join(format!("printer_{pid}.lock")))?;
        lock.lock()?;
        let mut refs = References {
            dir,
            pid,
            meta: json!({}),
            slots: Vec::new(),
        };
        match disk::read(refs.metadata()) {
            Ok(data) => {
                let mut meta: Value = serde_json::from_slice(&data)?;
                if meta["references"].is_object() {
                    refs.meta = meta["references"].take();
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        for i in 0..MAX {
            match disk::symlink_metadata(refs.path(i)) {
                Ok(meta) if meta.is_file() => refs.slots.push(i),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                _ => return Err(ApiError::internal("Invalid calibration image")),
            }
        }
        work(&mut refs)
    })
    .await
}

async fn printer(app: &App, actor: &Actor, pid: i64) -> ApiResult<Value> {
    view(actor, pid)?;
    app.db.get("printers", pid).await
}

#[derive(Deserialize, Default)]
pub(super) struct Options {
    label: Option<String>,
    plate_type: Option<String>,
    use_external: Option<bool>,
    #[serde(default)]
    include_debug_image: bool,
}

async fn photo(
    app: &App,
    printer: &Value,
    external: Option<bool>,
) -> ApiResult<(&'static str, Vec<u8>)> {
    let pid = id(printer)?;
    if external != Some(false)
        && let Ok(source) = capture::Source::select(app, pid, None).await
        && !source.is_builtin()
        && let Ok(frame) = fanout::snapshot(app, &source).await
    {
        return Ok(("external", frame));
    }
    if printer["provider"] == "moonraker" {
        return Err(no_frame());
    }
    let source = capture::Source::builtin(app, printer)?;
    Ok(("built-in", fanout::snapshot(app, &source).await?))
}

pub(super) async fn calibrate(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(q): Query<Options>,
) -> JsonResult {
    let p = printer(&app, &actor, pid).await?;
    let label = q.label.unwrap_or_default();
    if label.len() > 256 {
        return Err(ApiError::invalid("Label is too long"));
    }
    let Ok((source, frame)) = photo(&app, &p, q.use_external).await else {
        return Ok(Json(
            json!({"success":false,"message":"Failed to capture camera frame for calibration","index":-1}),
        ));
    };
    let warning = app.status(pid).await?["chamber_light"] == false;
    let Ok(frame) = capture::images(move || {
        let _ = capture::decode(&frame)?;
        Ok(frame)
    })
    .await
    else {
        return Ok(Json(
            json!({"success":false,"message":"Failed to decode image","index":-1}),
        ));
    };
    let slot = references_for(&app, pid, move |refs| {
        if refs.slots.len() >= MAX {
            refs.remove(0)?;
        }
        let index = (0..MAX)
            .find(|i| !refs.slots.contains(i))
            .ok_or_else(|| ApiError::internal("Missing calibration slot"))?;
        refs.replace(&refs.path(index), &frame)?;
        refs.meta[index.to_string()] = json!({"label":label,"timestamp":now()});
        refs.save()?;
        Ok(index)
    })
    .await?;
    let warning = if warning {
        " (Warning: Chamber light was off)"
    } else {
        ""
    };
    Ok(Json(
        json!({"success":true,"message":format!("[{source}] Calibration saved ({}/{MAX} references){warning}",slot+1),"index":slot}),
    ))
}

pub(super) async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(q): Query<Options>,
) -> JsonResult {
    printer(&app, &actor, pid).await?;
    let count = references_for(&app, pid, |r| Ok(r.slots.len())).await?;
    let light = app.status(pid).await?["chamber_light"] == true;
    let message = if count > 0 {
        format!("Calibrated with {count}/{MAX} reference(s)")
    } else {
        "Not calibrated - please calibrate with empty plate".into()
    };
    Ok(Json(
        json!({"available":true,"calibrated":count>0,"reference_count":count,"max_references":MAX,"chamber_light":light,"message":message,"plate_type":q.plate_type}),
    ))
}
pub(super) async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(q): Query<Options>,
) -> JsonResult {
    printer(&app, &actor, pid).await?;
    let removed = references_for(&app, pid, |r| {
        for &i in &r.slots {
            disk::remove_file(r.path(i))?;
        }
        r.meta = json!({});
        r.save()?;
        Ok(!r.slots.is_empty())
    })
    .await?;
    let mut message = if removed {
        "Calibration deleted"
    } else {
        "No calibration found"
    }
    .to_owned();
    if let Some(plate) = q.plate_type {
        message.push_str(&format!(" for '{plate}'"))
    }
    Ok(Json(json!({"success":removed,"message":message})))
}
pub(super) async fn references(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> JsonResult {
    printer(&app, &actor, pid).await?;
    references_for(&app,pid,move|r|{
        let refs=r.slots.iter().map(|&i|{
            let meta=&r.meta[i.to_string()];
            json!({"index":i,"label":meta["label"].as_str().unwrap_or_default(),"timestamp":meta["timestamp"].as_str().unwrap_or_default(),"has_image":true,"thumbnail_url":format!("/api/v1/printers/{pid}/camera/plate-detection/references/{i}/thumbnail")})
        }).collect::<Vec<_>>();
        Ok(Json(json!({"references":refs,"max_references":MAX})))
    }).await
}
pub(super) async fn thumbnail(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, index)): Path<(i64, usize)>,
) -> ApiResult<Response> {
    printer(&app, &actor, pid).await?;
    let buf = references_for(&app, pid, move |r| r.get(index)).await?;
    let data =
        capture::images(move || capture::encode(&capture::decode(&buf)?.thumbnail(150, 150), 80))
            .await?;
    Ok(jpeg(data))
}
pub(super) async fn label(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, index)): Path<(i64, usize)>,
    Query(q): Query<Options>,
) -> JsonResult {
    printer(&app, &actor, pid).await?;
    let label = q
        .label
        .filter(|s| s.len() <= 256)
        .ok_or_else(|| ApiError::invalid("Invalid reference label"))?;
    references_for(&app, pid, move |r| {
        if !r.slots.contains(&index) {
            return Err(missing());
        }
        r.meta[index.to_string()]["label"] = json!(label);
        r.save()?;
        Ok(Json(json!({"success":true,"index":index,"label":label})))
    })
    .await
}
pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, index)): Path<(i64, usize)>,
) -> JsonResult {
    printer(&app, &actor, pid).await?;
    references_for(&app, pid, move |r| {
        r.remove(index)?;
        r.save()
    })
    .await?;
    Ok(Json(json!({"success":true,"message":"Reference deleted"})))
}

#[derive(Clone, Copy, Serialize)]
struct Roi {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
impl Roi {
    fn from_printer(p: &Value) -> Self {
        if let [Some(x), Some(y), Some(w), Some(h)] =
            ["x", "y", "w", "h"].map(|k| p[format!("plate_detection_roi_{k}")].as_f64())
            && x >= 0.0
            && y >= 0.0
            && w > 0.0
            && h > 0.0
            && x + w <= 1.000001
            && y + h <= 1.000001
        {
            return Self { x, y, w, h };
        }
        Self {
            x: 0.15,
            y: 0.35,
            w: 0.70,
            h: 0.55,
        }
    }
    fn bounds(&self, frame: &DynamicImage) -> [u32; 4] {
        let (w, h) = (frame.width(), frame.height());
        // Validated unit fractions, truncated to pixels as in the original detector.
        let x = ((f64::from(w) * self.x) as u32).min(w - 1);
        let y = ((f64::from(h) * self.y) as u32).min(h - 1);
        [
            x,
            y,
            ((f64::from(w) * self.w) as u32).clamp(1, w - x),
            ((f64::from(h) * self.h) as u32).clamp(1, h - y),
        ]
    }
}

fn processed(frame: &DynamicImage, [x, y, w, h]: [u32; 4]) -> GrayImage {
    let gray = frame.crop_imm(x, y, w, h).to_luma8();
    // OpenCV's 51px automatic Gaussian kernel corresponds to sigma 8.
    let mut blurred = imageops::blur(&gray, 8.0);
    let lo = blurred.iter().copied().min().unwrap_or_default();
    let hi = blurred.iter().copied().max().unwrap_or_default();
    for value in blurred.iter_mut() {
        *value = if hi == lo {
            0
        } else {
            (u16::from(*value - lo) * 255 / u16::from(hi - lo)) as u8
        };
    }
    blurred
}
fn inconclusive(message: &str, needs_calibration: bool) -> Value {
    json!({"is_empty":true,"confidence":0.0,"difference_percent":0.0,"message":message,"has_debug_image":false,"needs_calibration":needs_calibration})
}
fn compare(frame: &[u8], refs: &[Vec<u8>], roi: Roi, debug: bool) -> ApiResult<Value> {
    let current = capture::decode(frame)?;
    let bounds = roi.bounds(&current);
    let values = processed(&current, bounds);
    let mut best = None;
    for (index, data) in refs.iter().enumerate() {
        let Ok(mut reference) = capture::decode(data) else {
            continue;
        };
        if reference.width() != current.width() || reference.height() != current.height() {
            reference = reference.resize_exact(
                current.width(),
                current.height(),
                imageops::FilterType::Triangle,
            );
        }
        let other = processed(&reference, bounds);
        let sum: u64 = values
            .iter()
            .zip(other.iter())
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        if best.as_ref().is_none_or(|(min, _, _)| sum < *min) {
            best = Some((sum, index, other));
        }
    }
    let Some((sum, index, reference)) = best else {
        return Ok(inconclusive(
            "Failed to load any reference images - please recalibrate",
            true,
        ));
    };
    let difference = sum as f64 * 100.0 / (255.0 * values.len() as f64);
    let empty = difference < 1.0;
    let confidence = if empty {
        1.0 - difference
    } else {
        (difference / 2.0).min(1.0)
    };
    let verdict = if empty {
        "Plate appears empty"
    } else {
        "Objects detected on plate"
    };
    let message = format!(
        "{verdict} (difference: {difference:.1}%, ref {}/{})",
        index + 1,
        refs.len()
    );
    let mut out = json!({"is_empty":empty,"difference_percent":(difference*100.).round()/100.,"confidence":(confidence*100.).round()/100.,"message":message,"has_debug_image":debug,"needs_calibration":false});
    if debug {
        let mut overlay = current.to_rgb8();
        let [x, y, w, h] = bounds;
        for (dx, dy, pixel) in values.enumerate_pixels() {
            let diff = pixel[0]
                .abs_diff(reference.get_pixel(dx, dy)[0])
                .saturating_mul(3);
            let dst = overlay.get_pixel_mut(x + dx, y + dy);
            *dst = if dx.min(dy).min(w - dx - 1).min(h - dy - 1) < 2 {
                Rgb([0, 255, 0])
            } else {
                Rgb([dst[0] / 2 + diff / 2, dst[1] / 2, dst[2] / 2])
            };
        }
        let bytes = capture::encode(&DynamicImage::ImageRgb8(overlay), 85)?;
        out["debug_image_url"] =
            json!(format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)));
    }
    Ok(out)
}

pub(super) async fn analyze(
    app: &App,
    p: &Value,
    external: Option<bool>,
    debug: bool,
) -> ApiResult<Value> {
    let pid = id(p)?;
    let refs = references_for(app, pid, |r| {
        r.slots
            .iter()
            .map(|&i| r.get(i))
            .collect::<ApiResult<Vec<_>>>()
    })
    .await?;
    let count = refs.len();
    let roi = Roi::from_printer(p);
    let mut result = if refs.is_empty() {
        inconclusive(
            "No calibration - please calibrate with empty plate first",
            true,
        )
    } else if let Ok((source, frame)) = photo(app, p, external).await {
        let mut result = capture::images(move || compare(&frame, &refs, roi, debug))
            .await
            .unwrap_or_else(|_| inconclusive("Failed to decode current image", false));
        result["message"] = json!(format!(
            "[{source}] {}",
            result["message"].as_str().unwrap_or_default()
        ));
        result
    } else {
        inconclusive("Failed to capture camera frame from any source", false)
    };
    result["reference_count"] = json!(count);
    result["max_references"] = json!(MAX);
    result["roi"] = json!(roi);
    Ok(result)
}
pub(super) async fn check(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(q): Query<Options>,
) -> JsonResult {
    let p = printer(&app, &actor, pid).await?;
    let mut result = analyze(&app, &p, q.use_external, q.include_debug_image).await?;
    result["light_warning"] = json!(app.status(pid).await?["chamber_light"] == false);
    Ok(Json(result))
}
