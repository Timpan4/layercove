//! Orthographic, depth-buffered thumbnails for binary and ASCII STL files.
use super::*;
use image::{Rgba, RgbaImage};
use std::io::{BufRead, BufReader, Cursor, Read, Seek};

type Point = [f32; 3];
type Triangle = [Point; 3];
const SIDE: u32 = 256;
const MAX_TRIANGLES: usize = 1_000_000;
fn invalid() -> ApiError {
    ApiError::bad("Cannot render STL thumbnail")
}

fn project([x, y, z]: Point) -> ApiResult<Point> {
    let p = [
        (x - y) * 0.707_106_77,
        (x + y - 2. * z) * 0.408_248_3,
        (x + y + z) * 0.577_350_26,
    ];
    if p.iter().all(|v| v.is_finite() && v.abs() < 1e12) {
        Ok(p)
    } else {
        Err(invalid())
    }
}
fn triangles(file: std::fs::File) -> ApiResult<Vec<Triangle>> {
    let mut file = BufReader::new(file);
    let len = file.get_ref().metadata()?.len();
    if len < 84 {
        return Err(invalid());
    }
    let mut header = [0; 84];
    file.read_exact(&mut header)?;
    let count = u32::from_le_bytes(header[80..].try_into().map_err(|_| invalid())?);
    let mut out = Vec::new();
    if u64::from(count) * 50 + 84 == len {
        if count as usize > MAX_TRIANGLES {
            return Err(invalid());
        }
        let mut record = [0; 50];
        for _ in 0..count {
            file.read_exact(&mut record)?;
            let mut tri = [[0.; 3]; 3];
            for (p, bytes) in tri.iter_mut().zip(record[12..48].as_chunks::<12>().0) {
                for (v, b) in p.iter_mut().zip(bytes.as_chunks::<4>().0) {
                    *v = f32::from_le_bytes(*b);
                }
                *p = project(*p)?;
            }
            out.push(tri);
        }
    } else {
        file.rewind()?;
        if len > 256 * 1024 * 1024 {
            return Err(invalid());
        }
        let mut tri = [[0.; 3]; 3];
        let mut vertex = 0;
        let mut line = String::new();
        loop {
            line.clear();
            if (&mut file).take(4097).read_line(&mut line)? == 0 {
                break;
            }
            if line.len() > 4096 {
                return Err(invalid());
            }
            let mut parts = line.split_whitespace();
            if parts.next() != Some("vertex") {
                continue;
            }
            for v in &mut tri[vertex] {
                *v = parts
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(invalid)?;
            }
            tri[vertex] = project(tri[vertex])?;
            vertex += 1;
            if vertex == 3 {
                if out.len() >= MAX_TRIANGLES {
                    return Err(invalid());
                }
                out.push(tri);
                vertex = 0;
            }
        }
        if vertex != 0 {
            return Err(invalid());
        }
    }
    if out.is_empty() {
        return Err(invalid());
    }
    Ok(out)
}

fn bounds<'a>(points: impl Iterator<Item = &'a Point>) -> ([f32; 2], [f32; 2]) {
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for p in points {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

pub(super) fn render(file: std::fs::File) -> ApiResult<Vec<u8>> {
    let triangles = triangles(file)?;
    let (lo, hi) = bounds(triangles.iter().flatten());
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if extent < f32::EPSILON {
        return Err(invalid());
    }
    let scale = 230. / extent;
    let mut image = RgbaImage::new(SIDE, SIDE);
    let mut depth = vec![f32::NEG_INFINITY; (SIDE * SIDE) as usize];
    let mut work = 0u64;
    let mut drawn = false;
    for mut tri in triangles {
        for p in &mut tri {
            for i in 0..2 {
                p[i] = (p[i] - (lo[i] + hi[i]) * 0.5) * scale + 128.;
            }
            p[2] *= scale;
        }
        let [a, b, c] = tri;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let area = u[0] * v[1] - v[0] * u[1];
        if area.abs() < f32::EPSILON {
            continue;
        }
        let nx = u[1] * v[2] - u[2] * v[1];
        let ny = u[2] * v[0] - u[0] * v[2];
        let light = ((area - 0.45 * nx - 0.6 * ny).abs() / nx.hypot(ny).hypot(area)).min(1.25);
        let shade = (65. + light * 120.) as u8;
        let color = Rgba([shade / 2, shade, shade.saturating_add(32), 255]);
        let (min, max) = bounds(tri.iter());
        let [x0, y0] = min.map(|v| v.floor().clamp(0., 255.) as u32);
        let [x1, y1] = max.map(|v| v.ceil().clamp(0., 255.) as u32);
        work += u64::from((x1 - x0 + 1) * (y1 - y0 + 1));
        if work > 64_000_000 {
            return Err(invalid());
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - a[0];
                let dy = y as f32 + 0.5 - a[1];
                let s = (dx * v[1] - dy * v[0]) / area;
                let t = (dy * u[0] - dx * u[1]) / area;
                if s < 0. || t < 0. || s + t > 1. {
                    continue;
                }
                let z = a[2] + s * u[2] + t * v[2];
                let pos = (y * SIDE + x) as usize;
                if z > depth[pos] {
                    image.put_pixel(x, y, color);
                    depth[pos] = z;
                    drawn = true;
                }
            }
        }
    }
    if !drawn {
        return Err(invalid());
    }
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|_| invalid())?;
    Ok(bytes.into_inner())
}

#[derive(Deserialize)]
pub(super) struct Batch {
    file_ids: Option<HashSet<i64>>,
    folder_id: Option<i64>,
    #[serde(default)]
    all_missing: bool,
}
pub(super) async fn regenerate(app: &App, row: &Value) -> ApiResult<()> {
    let file = storage::source(app, row).await?;
    let png = blocking(move || render(file)).await?;
    let (name, thumb) = storage::thumbnail_file(app, Some(png))
        .await?
        .ok_or_else(invalid)?;
    let filter = fields(row, &["id", "file_path", "thumbnail_path", "deleted_at"]);
    let mut tx = app.db.begin().await?;
    if tx
        .update_where(FILES, filter, json!({"thumbnail_path":name}))
        .await?
        != 1
    {
        return Err(ApiError::conflict(
            "File changed during thumbnail generation",
        ));
    }
    storage::keep(thumb)?;
    tx.commit().await?;
    storage::remove_managed(app, &fields(row, &["id", "thumbnail_path"])).await;
    Ok(())
}
pub(super) async fn generate(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Batch>,
) -> Reply {
    actor.require("library:update_all")?;
    let mut results = Vec::new();
    let mut succeeded = 0usize;
    for row in app
        .db
        .find(FILES, json!({"file_type":"stl","deleted_at":null}))
        .await?
    {
        let fid = id(&row)?;
        if let Some(ids) = input.file_ids.as_ref().filter(|s| !s.is_empty()) {
            if !ids.contains(&fid) {
                continue;
            }
        } else if input.folder_id.is_some_and(|id| row["folder_id"] != id)
            || (input.folder_id.is_none() && !input.all_missing)
            || (input.all_missing && !row["thumbnail_path"].is_null())
        {
            continue;
        }
        let result = regenerate(&app, &row).await;
        if result.is_ok() {
            succeeded += 1
        }
        results.push(json!({"file_id":fid,"filename":row["filename"],"success":result.is_ok(),"error":result.err().map(|e|e.detail)}));
    }
    Ok(Json(
        json!({"processed":results.len(),"succeeded":succeeded,"failed":results.len()-succeeded,"results":results}),
    ))
}
