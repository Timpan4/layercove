use super::*;
use axum::{
    http::{HeaderMap, header},
    response::IntoResponse,
};
use qrcode::{Color, EcLevel, QrCode};
use std::fmt::Write;

pub(super) fn routes(r: &mut Router) {
    r.post("/inventory/labels", render::<false>);
    r.post("/spoolman/labels", render::<true>);
}

#[derive(Deserialize)]
struct Request {
    spool_ids: Vec<i64>,
    template: String,
    #[serde(default)]
    monochrome: bool,
}

struct Layout {
    page: (f64, f64),
    label: (f64, f64),
    cols: usize,
    rows: usize,
    top: f64,
    left: f64,
    gap: f64,
}

impl Layout {
    fn new(name: &str) -> ApiResult<Self> {
        let single = |size| Self {
            page: size,
            label: size,
            cols: 1,
            rows: 1,
            top: 0.,
            left: 0.,
            gap: 0.,
        };
        Ok(match name {
            "box_40x30" => single((40., 30.)),
            "box_62x29" => single((62., 29.)),
            "ams_holder_74x33" => single((74., 33.)),
            "ams_holder_75x55" => single((75., 55.)),
            "avery_5160" => Self {
                page: (215.9, 279.4),
                label: (66.675, 25.4),
                cols: 3,
                rows: 10,
                top: 12.7,
                left: 4.76,
                gap: 3.175,
            },
            "avery_l7160" => Self {
                page: (210., 297.),
                label: (63.5, 38.1),
                cols: 3,
                rows: 7,
                top: 15.15,
                left: 7.,
                gap: 2.5,
            },
            _ => return Err(invalid("template")),
        })
    }
}

fn remote_data(row: &Value) -> Value {
    let f = &row["filament"];
    let extras = match f["multi_color_hexes"].as_array() {
        Some(parts) => parts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(","),
        None => text(f, "multi_color_hexes").to_owned(),
    };
    json!({"id":row["id"],"brand":f["vendor"]["name"],"material":f["material"],"color_name":f["name"],"rgba":f["color_hex"],"extra_colors":extras,"storage_location":row["location"]})
}

async fn render<const REMOTE: bool>(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    Json(req): Json<Request>,
) -> ApiResult<axum::response::Response> {
    actor.require(READ)?;
    let layout = Layout::new(&req.template)?;
    if !(1..=500).contains(&req.spool_ids.len()) {
        return Err(invalid("spool_ids"));
    }
    let spools = if REMOTE {
        if !app
            .db
            .setting("spoolman_enabled")
            .await?
            .is_some_and(|s| s.eq_ignore_ascii_case("true"))
        {
            return Err(ApiError::bad("Spoolman integration is not enabled"));
        }
        let remote = crate::spools::Spoolman::optional(&app)
            .await?
            .ok_or_else(|| ApiError::unavailable("Spoolman not reachable"))?;
        remote.health().await?;
        remote
            .spools(false)
            .await
            .map_err(|_| ApiError::new(502, "Failed to fetch spools from Spoolman"))?
    } else {
        app.db.list("spool").await?
    };
    let mut by_id = HashMap::new();
    for row in spools {
        if let Some(sid) = number(&row["id"]) {
            by_id.insert(sid, if REMOTE { remote_data(&row) } else { row });
        }
    }
    let missing: Vec<_> = req
        .spool_ids
        .iter()
        .filter(|sid| !by_id.contains_key(sid))
        .collect();
    if !missing.is_empty() {
        let suffix = if REMOTE { " in Spoolman" } else { "" };
        return Err(ApiError::not_found(format!(
            "Spool(s) not found{suffix}: {missing:?}"
        )));
    }
    let mut base = app
        .db
        .setting("external_url")
        .await?
        .as_deref()
        .and_then(canonical_url)
        .unwrap_or_default();
    if base.is_empty() {
        base = fallback_url(&headers, std::env::var("APP_URL").ok().as_deref())?;
    }
    let mut seen = HashSet::new();
    let ids: Vec<i64> = req
        .spool_ids
        .into_iter()
        .filter(|id| REMOTE || seen.insert(*id))
        .collect();
    let pdf = tokio::task::spawn_blocking(move || {
        let mut pages = Vec::new();
        for group in ids.chunks(layout.rows * layout.cols) {
            let mut page = String::new();
            for (i, sid) in group.iter().enumerate() {
                let url = format!("{base}/inventory?spool={sid}");
                draw(&mut page, &layout, i, &by_id[sid], &url, req.monochrome)?;
            }
            pages.push(page);
        }
        Ok::<_, ApiError>(document(layout.page, pages))
    })
    .await
    .map_err(|_| ApiError::internal("Unable to render labels"))??;
    let prefix = if REMOTE { "spoolman-" } else { "" };
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_owned()),
            (header::CACHE_CONTROL, "no-store".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "inline; filename=\"bambuddy-labels-{prefix}{}.pdf\"",
                    req.template
                ),
            ),
        ],
        pdf,
    )
        .into_response())
}

const MM: f64 = 72. / 25.4;

// PDF's built-in Helvetica fonts accept one-byte WinAnsi characters.
// Escape delimiters and non-ASCII bytes before interpolating a literal.
fn line(out: &mut String, x: f64, y: f64, width: f64, size: f64, font: u8, label: &str) {
    if label.is_empty() {
        return;
    }
    let mut data = String::new();
    let mut used = 0.;
    let mut remaining = label.chars().peekable();
    while let Some(c) = remaining.next() {
        let em = match c {
            'i' | 'l' | ' ' | '.' | ',' | ':' | '!' => 0.29,
            'f' | 'r' | 't' | '-' | '/' => 0.4,
            '0'..='9' | '#' => 0.556,
            'm' | 'M' | 'w' | 'W' | '@' => 0.96,
            'A'..='Z' => 0.78,
            _ => 0.62,
        };
        let room = if remaining.peek().is_some() { size } else { 0. };
        if used + em * size + room > width {
            data.push_str("...");
            break;
        }
        used += em * size;
        match c {
            '(' | ')' | '\\' => {
                data.push('\\');
                data.push(c);
            }
            ' '..='~' => data.push(c),
            '\u{a0}'..='\u{ff}' => write!(data, "\\{:03o}", u32::from(c)).unwrap(),
            _ => data.push('?'),
        }
    }
    writeln!(out, "BT /F{font} {size} Tf {x:.3} {y:.3} Td ({data}) Tj ET").unwrap();
}

fn rgb(raw: &str) -> Option<&str> {
    let s = raw.trim().trim_start_matches('#');
    valid_hex(s).then(|| &s[..6])
}

// Draw QR modules as vector runs. Upscaling a one-bit image blurs the edges
// in common PDF renderers, especially on 203 dpi thermal printers.
fn qr(out: &mut String, url: &str, right: f64, center: f64, max_size: f64) -> ApiResult<f64> {
    let code = QrCode::with_error_correction_level(url.as_bytes(), EcLevel::L)
        .map_err(|_| invalid("label URL"))?;
    let side = f64::from(u32::try_from(code.width() + 8).map_err(|_| invalid("label URL"))?);
    // Include four quiet modules along each edge. Prefer at least three
    // thermal dots per module when the template and URL allow it.
    let pitch = (3.0_f64 * 72. / 203.).min(max_size / side);
    let size = side * pitch;
    let left = right - size + 4. * pitch;
    let top = center + size / 2. - 4. * pitch;
    writeln!(out, "q {pitch:.6} 0 0 -{pitch:.6} {left:.4} {top:.4} cm").unwrap();
    for y in 0..code.width() {
        let mut x = 0;
        while x < code.width() {
            if code[(x, y)] != Color::Dark {
                x += 1;
                continue;
            }
            let start = x;
            while x < code.width() && code[(x, y)] == Color::Dark {
                x += 1;
            }
            writeln!(out, "{start} {y} {} 1 re", x - start).unwrap();
        }
    }
    out.push_str("f Q\n");
    Ok(size)
}

fn draw(
    out: &mut String,
    layout: &Layout,
    i: usize,
    row: &Value,
    url: &str,
    mono: bool,
) -> ApiResult<()> {
    let col = f64::from(u32::try_from(i % layout.cols).map_err(|_| invalid("column"))?);
    let line_no = f64::from(u32::try_from(i / layout.cols).map_err(|_| invalid("row"))?);
    let x = (layout.left + col * (layout.label.0 + layout.gap) + 1.2) * MM;
    let y = (layout.page.1 - layout.top - (line_no + 1.) * layout.label.1 + 1.2) * MM;
    let w = (layout.label.0 - 2.4) * MM;
    let h = (layout.label.1 - 2.4) * MM;
    let swatch = if mono {
        0.
    } else {
        (w * 0.18).min(h).min(16. * MM)
    };
    if !mono {
        let colors: Vec<_> = std::iter::once(rgb(text(row, "rgba")).unwrap_or("808080"))
            .chain(text(row, "extra_colors").split(',').filter_map(rgb).take(8))
            .collect();
        let stripe =
            swatch / f64::from(u32::try_from(colors.len()).map_err(|_| invalid("colors"))?);
        let mut start = x;
        for hex in colors {
            let mut channels = [0; 3];
            hex::decode_to_slice(hex, &mut channels).map_err(|_| invalid("color"))?;
            let [r, g, b] = channels.map(|v| f64::from(v) / 255.);
            writeln!(
                out,
                "{r:.4} {g:.4} {b:.4} rg {start:.3} {y:.3} {stripe:.3} {h:.3} re f"
            )
            .unwrap();
            start += stripe;
        }
        writeln!(out, "0 g 0.3 w {x:.3} {y:.3} {swatch:.3} {h:.3} re S").unwrap();
    }
    let size = qr(out, url, x + w, y + h / 2., (18. * MM).min(h).min(w * 0.45))?;
    let left = x + swatch + 1.5 * MM;
    let width = x + w - size - left - 1.5 * MM;
    let brand = text(row, "brand");
    let material = [text(row, "material"), text(row, "subtype")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let hex = rgb(text(row, "rgba"))
        .map(|s| format!("#{}", s.to_uppercase()))
        .unwrap_or_default();
    let name = ["color_name", "slicer_filament_name", "material"]
        .into_iter()
        .map(|k| text(row, k))
        .find(|s| !s.is_empty() && *s != brand)
        .unwrap_or_default();
    let mut top = y + h;
    for (content, size, font) in [
        (brand, 8., 2),
        (material.as_str(), 7., 1),
        (hex.as_str(), 6.5, 1),
        (name, 9., 2),
        (text(row, "storage_location"), 6.5, 3),
    ] {
        if !content.is_empty() {
            top -= size;
            line(out, left, top, width, size, font, content);
            top -= 1.2;
        }
    }
    let label = format!("#{}", id(row)?);
    let id_size = 16.0_f64
        .min(width / (0.56 * f64::from(u32::try_from(label.len()).map_err(|_| invalid("id"))?)));
    line(out, left, y + 0.5, width, id_size, 2, &label);
    Ok(())
}

// All streams above are ASCII. Length and cross-reference offsets are byte
// offsets from the PDF header, independent of user-supplied label content.
fn document(page: (f64, f64), pages: Vec<String>) -> Vec<u8> {
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    let mut object = |body: &str| {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj\n{body}\nendobj", offsets.len()).unwrap();
    };
    object("<< /Type /Catalog /Pages 2 0 R >>");
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R ", 6 + 2 * i))
        .collect::<String>();
    object(&format!(
        "<< /Type /Pages /Count {} /Kids [{kids}] /MediaBox [0 0 {:.4} {:.4}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >>",
        pages.len(),
        page.0 * MM,
        page.1 * MM
    ));
    for name in ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique"] {
        object(&format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>"
        ));
    }
    for (i, stream) in pages.into_iter().enumerate() {
        object(&format!(
            "<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>",
            7 + 2 * i
        ));
        object(&format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    let xref = out.len();
    let count = offsets.len() + 1;
    writeln!(out, "xref\n0 {count}\n0000000000 65535 f ").unwrap();
    for offset in offsets {
        writeln!(out, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        out,
        "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )
    .unwrap();
    out.into_bytes()
}

fn canonical_url(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none())
    .then(|| url.as_str().trim_end_matches('/').to_owned())
}

fn fallback_url(headers: &HeaderMap, app_url: Option<&str>) -> ApiResult<String> {
    if let Some(base) = app_url.and_then(canonical_url) {
        return Ok(base);
    }
    // HTTP middleware has validated Host against this deployment's trusted hosts.
    // Forwarded headers alone cannot establish the public scheme.
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse::<axum::http::uri::Authority>().ok())
        .ok_or_else(|| invalid("Host"))?;
    canonical_url(&format!("http://{host}")).ok_or_else(|| invalid("Host"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_label_url_precedes_forwarded_headers() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "localhost:8001".parse().unwrap());
        headers.insert("x-forwarded-proto", "https".parse().unwrap());
        assert_eq!(
            fallback_url(&headers, Some("https://labels.example.test/base/")).unwrap(),
            "https://labels.example.test/base"
        );
        for bad in [
            None,
            Some("file:///local"),
            Some("https://user@host/"),
            Some("https://example.test/?q=1"),
        ] {
            assert_eq!(
                fallback_url(&headers, bad).unwrap(),
                "http://localhost:8001"
            );
        }
    }
}
