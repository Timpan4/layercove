use super::*;
use axum::{
    extract::Multipart,
    response::{IntoResponse, Response},
};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::io::Cursor;

const PHOTO_LIMIT: usize = 10 * 1024 * 1024;
const TABLE: &str = "calibration_evidence";

fn dto(row: &Value) -> Value {
    fields(
        row,
        &[
            "id",
            "session_id",
            "step",
            "source",
            "run_id",
            "print_id",
            "created_at",
        ],
    )
}
pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    load(&app, &actor, key, false).await?;
    let mut rows = app.db.find(TABLE, json!({"session_id":key})).await?;
    rows.sort_by_key(|r| std::cmp::Reverse(r["id"].as_i64()));
    Ok(Json(Value::Array(rows.iter().map(dto).collect())))
}

fn clean(bytes: Vec<u8>) -> ApiResult<Vec<u8>> {
    let bad = || invalid("Use a valid JPEG, PNG, or WebP photo");
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| bad())?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        return Err(bad());
    }
    let mut decoder = reader.into_decoder().map_err(|_| bad())?;
    let (width, height) = decoder.dimensions();
    // Reject oversized pixel buffers before allocating the decoded bitmap.
    if u64::from(width) * u64::from(height) > 89_478_485 {
        return Err(bad());
    }
    let orientation = decoder.orientation().map_err(|_| bad())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| bad())?;
    image.apply_orientation(orientation);
    let mut png = Cursor::new(Vec::new());
    image
        .into_rgb8()
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| bad())?;
    if png.get_ref().len() > PHOTO_LIMIT {
        return Err(invalid("Normalized photo exceeds the image size limit"));
    }
    Ok(png.into_inner())
}

pub(super) async fn upload(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, step)): Path<(i64, String)>,
    mut form: Multipart,
) -> Created {
    step_index(&step)?;
    let session = load(&app, &actor, key, true).await?;
    if !session["saved_profile_id"].is_null() {
        return Err(ApiError::conflict(
            "This calibration session is already saved",
        ));
    }
    let mut bytes = Vec::new();
    let mut source = String::from("upload");
    let mut seen = false;
    while let Some(mut f) = form.next_field().await? {
        match f.name() {
            Some("file") if !seen => {
                seen = true;
                while let Some(chunk) = f.chunk().await? {
                    if chunk.len() > PHOTO_LIMIT - bytes.len() {
                        return Err(ApiError::new(413, "Calibration photo exceeds size limit"));
                    }
                    bytes.extend_from_slice(&chunk);
                }
            }
            Some("source") => {
                let mut value = Vec::new();
                while let Some(chunk) = f.chunk().await? {
                    if value.len() + chunk.len() > 6 {
                        return Err(invalid("Invalid photo source"));
                    }
                    value.extend_from_slice(&chunk);
                }
                source = String::from_utf8(value).map_err(|_| invalid("Invalid photo source"))?;
                if !matches!(source.as_str(), "upload" | "camera") {
                    return Err(invalid("Invalid photo source"));
                }
            }
            _ => return Err(invalid("Invalid calibration attachment")),
        }
    }
    let png = tokio::task::spawn_blocking(move || clean(bytes))
        .await
        .map_err(|_| invalid("Invalid calibration image"))??;
    let filename = format!("{}.png", uuid::Uuid::new_v4().simple());
    let dir = app.file(&format!("calibration/{key}"))?;
    tokio::fs::create_dir_all(&dir).await?;
    let temp = tempfile::NamedTempFile::new_in(&dir)?;
    tokio::fs::write(temp.path(), png).await?;
    let mut tx = app.db.begin().await?;
    let current = checked(tx.one(SESSIONS, json!({"id":key})).await?, &actor)?;
    if current["version"] != session["version"] || !current["saved_profile_id"].is_null() {
        return Err(ApiError::conflict(CHANGED));
    }
    let row = tx
        .insert(
            TABLE,
            json!({"session_id":key,"step":step,"source":source,"filename":filename,
        "run_id":current["runs"][&step],"print_id":current["prints"][&step]}),
        )
        .await?;
    let dest = dir.join(filename);
    temp.persist_noclobber(&dest).map_err(|e| e.error)?;
    let guard = tempfile::TempPath::try_from_path(dest)?;
    tx.commit().await?;
    guard
        .keep()
        .map_err(|_| ApiError::internal("Cannot retain calibration image"))?;
    Ok((StatusCode::CREATED, Json(dto(&row))))
}

pub(super) async fn image(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((key, evidence)): Path<(i64, i64)>,
) -> ApiResult<Response> {
    load(&app, &actor, key, false).await?;
    let missing = || ApiError::not_found("Calibration photo not found");
    let row = app
        .db
        .one(TABLE, json!({"session_id":key,"id":evidence}))
        .await?
        .ok_or_else(missing)?;
    let filename = string(&row["filename"]);
    if !filename
        .strip_suffix(".png")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(missing());
    }
    let path = app.file(&format!("calibration/{key}/{filename}"))?;
    let bytes = tokio::fs::read(path).await.map_err(|_| missing())?;
    Ok((
        [
            ("content-type", "image/png"),
            ("cache-control", "private, no-store"),
        ],
        bytes,
    )
        .into_response())
}
