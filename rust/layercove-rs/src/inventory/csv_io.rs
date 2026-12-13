use super::*;
use axum::{extract::Multipart, http::header, response::IntoResponse};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use csv::{ReaderBuilder, StringRecord, Terminator, WriterBuilder};

const COLUMNS: &[&str] = &[
    "material",
    "brand",
    "subtype",
    "color_name",
    "rgba",
    "extra_colors",
    "effect_type",
    "label_weight",
    "weight_used",
    "remaining",
    "cost_per_kg",
    "nozzle_temp_min",
    "nozzle_temp_max",
    "last_used",
    "note",
    "storage_location",
    "category",
    "low_stock_threshold_pct",
];
const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_RESULT_BYTES: usize = 4 * 1024 * 1024;
const MAX_RESULT_ROWS: usize = 10_000;
const BATCH_SIZE: usize = 128;
static IMPORTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

pub(super) fn routes(r: &mut Router) {
    r.get("/inventory/spools/export", export);
    r.post("/inventory/spools/import", import);
}

fn formula(s: &str) -> bool {
    s.starts_with(['=', '+', '-', '@', '\t', '\r'])
}
fn cell(row: &Value, key: &str) -> String {
    let s = if key == "remaining" {
        (row["label_weight"].as_f64().unwrap_or_default()
            - row["weight_used"].as_f64().unwrap_or_default())
        .round_ties_even()
        .max(0.)
        .to_string()
    } else {
        match &row[key] {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            Value::Number(n) => n.as_f64().map(|n| n.to_string()).unwrap_or_default(),
            v => v.to_string(),
        }
    };
    if formula(&s) { format!("'{s}") } else { s }
}

async fn export(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<axum::response::Response> {
    actor.require(READ)?;
    let rows = spools::sorted(&app, false).await?;
    let mut writer = WriterBuilder::new()
        .terminator(Terminator::CRLF)
        .from_writer(Vec::new());
    let error = |_| ApiError::internal("Could not encode inventory CSV");
    writer.write_record(COLUMNS).map_err(error)?;
    for row in rows {
        writer
            .write_record(COLUMNS.iter().map(|k| cell(&row, k)))
            .map_err(error)?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|_| ApiError::internal("Could not finish inventory CSV"))?;
    let filename = format!(
        "attachment; filename=\"bambuddy_inventory_{}.csv\"",
        Utc::now().format("%Y%m%d")
    );
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
            (header::CONTENT_DISPOSITION, filename),
        ],
        bytes,
    )
        .into_response())
}

pub(super) fn valid_date(s: &str) -> bool {
    DateTime::parse_from_rfc3339(s).is_ok()
        || NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
        || [
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%dT%H:%M",
        ]
        .iter()
        .any(|fmt| NaiveDateTime::parse_from_str(s, fmt).is_ok())
}

fn too_large() -> ApiError {
    ApiError::coded(
        413,
        "csv_import_too_large",
        "CSV file exceeds the 5 MB limit.",
    )
}

#[derive(Deserialize)]
struct Options {
    #[serde(default)]
    dry_run: bool,
}

async fn import(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(opts): Query<Options>,
    mut form: Multipart,
) -> Response {
    actor.require(UPDATE)?;
    // The blocking parser can outlive a disconnected client. Hold capacity
    // until both it and the transaction have finished.
    let permit = std::sync::Arc::new(
        IMPORTS
            .try_acquire()
            .map_err(|_| ApiError::new(429, "Too many concurrent CSV imports"))?,
    );
    let mut bytes = Vec::new();
    loop {
        let Some(mut file) = form.next_field().await? else {
            return Err(invalid("file"));
        };
        if file.name() != Some("file") {
            continue;
        }
        while let Some(chunk) = file.chunk().await? {
            if chunk.len() > MAX_BYTES - bytes.len() {
                return Err(too_large());
            }
            bytes.extend_from_slice(&chunk);
        }
        break;
    }
    let colors = app.db.list("color_catalog").await?;
    let active = if opts.dry_run {
        app.db.find("spool", json!({"archived_at":null})).await?
    } else {
        Vec::new()
    };
    let (sender, mut batches) = tokio::sync::mpsc::channel(1);
    let output = (!opts.dry_run).then_some(sender);
    let parser_permit = permit.clone();
    let parser = tokio::task::spawn_blocking(move || {
        let _permit = parser_permit;
        parse(&bytes, colors, active, output)
    });
    let mut tx = if opts.dry_run {
        None
    } else {
        Some(app.db.begin().await?)
    };
    if let Some(tx) = tx.as_mut() {
        while let Some(batch) = batches.recv().await {
            for mut spool in batch {
                locations::resolve(tx, &mut spool).await?;
                tx.insert("spool", spool).await?;
            }
        }
    }
    let mut result = parser
        .await
        .map_err(|_| ApiError::internal("CSV processing failed"))??;
    let Some(tx) = tx else {
        return Ok(Json(result));
    };
    tx.commit().await?;
    if result["valid_count"] != 0 {
        changed(&app).await?;
    }
    let mut summary = json!({"created":result["valid_count"],"skipped":result["skipped_count"],"errors":result["error_count"]});
    summary["error_rows"] = result["rows"].take();
    Ok(Json(summary))
}

type ColorIndex = HashMap<(String, String), Vec<Value>>;
type SpoolKey = (String, String, String);
fn key(row: &Value) -> SpoolKey {
    (
        text(row, "material").trim().to_lowercase(),
        text(row, "brand").trim().to_lowercase(),
        text(row, "color_name").trim().to_lowercase(),
    )
}

fn rgba(raw: &str) -> Option<String> {
    let s = raw.trim_start_matches('#').to_ascii_lowercase();
    valid_hex(&s).then(|| if s.len() == 6 { format!("{s}ff") } else { s })
}

fn prepare(data: &mut Value, colors: &ColorIndex, result: &mut Value) -> Result<Value, String> {
    if text(data, "material").is_empty() {
        return Err("material is required".into());
    }
    for key in [
        "label_weight",
        "nozzle_temp_min",
        "nozzle_temp_max",
        "low_stock_threshold_pct",
    ] {
        if let Some(raw) = data[key].as_str() {
            let n = raw
                .parse::<i32>()
                .map_err(|_| format!("{key} must be a whole number (got '{raw}')"))?;
            data[key] = json!(n);
        }
    }
    for key in ["weight_used", "cost_per_kg"] {
        if let Some(raw) = data[key].as_str() {
            let n = raw
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("{key} must be a number (got '{raw}')"))?;
            data[key] = json!(n);
        }
    }
    if let Some(used) = data["weight_used"].as_f64() {
        let label = data["label_weight"].as_f64().unwrap_or(1000.);
        if used < 0. {
            return Err(format!("weight_used cannot be negative (got {used})"));
        }
        if used > label {
            return Err(format!(
                "weight_used ({used}) exceeds label_weight ({label})"
            ));
        }
    }
    if let Some(last) = data["last_used"].as_str()
        && !valid_date(last)
    {
        return Err(format!("last_used must be an ISO date/time (got '{last}')"));
    }
    let mut resolved = false;
    let mut cross = false;
    if let Some(raw) = data["rgba"].as_str() {
        data["rgba"] =
            json!(rgba(raw).ok_or_else(|| format!("rgba must be 6- or 8-char hex (got '{raw}')"))?);
    } else {
        let (mat, mfg, name) = key(data);
        if let Some(options) = colors.get(&(mfg, name)) {
            let exact = options
                .iter()
                .find(|r| r["material"].is_null() || text(r, "material").to_lowercase() == mat);
            if let Some(row) = exact.or_else(|| options.first())
                && let Some(color) = rgba(text(row, "hex_color"))
            {
                data["rgba"] = json!(color);
                resolved = true;
                cross = exact.is_none();
                for k in ["extra_colors", "effect_type"] {
                    if data[k].is_null() {
                        data[k] = row[k].clone();
                    }
                }
            }
        }
    }
    let mut spool = spools::payload(data, true).map_err(|e| e.detail)?;
    if !data["last_used"].is_null() {
        spool["last_used"] = data["last_used"].clone();
    }
    result["rgba"] = spool["rgba"].clone();
    result["resolved_color"] = json!(resolved);
    result["cross_material_color"] = json!(cross);
    Ok(spool)
}

fn row_result(
    index: usize,
    record: &StringRecord,
    headers: &[(usize, &str)],
    colors: &ColorIndex,
    existing: &HashSet<SpoolKey>,
) -> Value {
    let mut result = json!({"row_number":index+1,"status":"skipped","reason":null,"material":null,"brand":null,"color_name":null,"rgba":null,"resolved_color":false,"cross_material_color":false,"duplicate_of_existing":false,"spool":null});
    if record.iter().all(|s| s.trim().is_empty()) {
        result["reason"] = json!("Empty row");
        return result;
    }
    let mut data = json!({});
    for &(i, k) in headers {
        let s = record.get(i).unwrap_or_default().trim();
        if s.is_empty() || k == "remaining" {
            continue;
        }
        let s = s.strip_prefix('\'').filter(|v| formula(v)).unwrap_or(s);
        data[k] = json!(s);
    }
    for k in ["material", "brand", "color_name"] {
        result[k] = data[k].clone();
    }
    match prepare(&mut data, colors, &mut result) {
        Ok(row) => {
            result["status"] = json!("valid");
            result["duplicate_of_existing"] = json!(existing.contains(&key(&row)));
            result["spool"] = row;
        }
        Err(reason) => {
            result["status"] = json!("error");
            result["reason"] = json!(reason);
        }
    }
    result
}

fn empty(warnings: Vec<String>) -> Value {
    json!({"columns":COLUMNS,"total":0,"valid_count":0,"error_count":0,"skipped_count":0,"rows":[],"warnings":warnings})
}

// The csv reader drops blank records. Make each one explicit without
// changing embedded newlines inside a quoted field or splitting CRLF.
fn keep_empty_lines(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut quoted = false;
    for line in raw.split_inclusive('\n') {
        if !quoted && matches!(line, "\r\n" | "\n") {
            out.push_str("\"\"");
        }
        for c in line.bytes() {
            if c == b'"' {
                quoted = !quoted;
            }
        }
        out.push_str(line);
    }
    out
}

fn result_too_large() -> ApiError {
    ApiError::coded(
        413,
        "csv_import_too_large",
        "CSV preview or error report too large. Split the file into smaller imports.",
    )
}

fn parse(
    bytes: &[u8],
    colors: Vec<Value>,
    active: Vec<Value>,
    output: Option<tokio::sync::mpsc::Sender<Vec<Value>>>,
) -> ApiResult<Value> {
    let Ok(raw) = std::str::from_utf8(bytes) else {
        return Ok(empty(vec!["File is not valid UTF-8 text.".into()]));
    };
    let raw = keep_empty_lines(raw.trim_start_matches('\u{feff}'));
    let mut reader = ReaderBuilder::new()
        .flexible(true)
        .from_reader(raw.as_bytes());
    let bad = |_| ApiError::bad("Invalid CSV data");
    let header = reader.headers().map_err(bad)?;
    if header.is_empty() {
        return Ok(empty(vec!["CSV is empty.".into()]));
    }
    let mut warnings = Vec::new();
    if header.len() > MAX_RESULT_ROWS {
        return Err(result_too_large());
    }
    let mut unknown = Vec::new();
    let mut headers = Vec::new();
    let mut seen = HashSet::new();
    for (i, s) in header.iter().enumerate() {
        let k = s.trim().to_lowercase().replace([' ', '-'], "_");
        if let Some(&known) = COLUMNS.iter().find(|&&c| c == k) {
            if seen.insert(known) {
                headers.push((i, known));
            }
        } else if !k.is_empty() {
            unknown.push(k);
        }
    }
    if !unknown.is_empty() {
        warnings.push(format!("Ignoring unknown columns: {}", unknown.join(", ")));
    }
    let mut remaining = MAX_RESULT_BYTES
        .checked_sub(serde_json::to_vec(&warnings)?.len())
        .ok_or_else(result_too_large)?;
    if !seen.contains("material") {
        warnings.push("Required column 'material' is missing from the header.".into());
        return Ok(empty(warnings));
    }
    let mut catalog = ColorIndex::new();
    for color in colors {
        let key = (
            text(&color, "manufacturer").to_lowercase(),
            text(&color, "color_name").to_lowercase(),
        );
        catalog.entry(key).or_default().push(color);
    }
    let existing: HashSet<_> = active.iter().map(key).collect();
    let (mut valid, mut errors, mut skipped) = (0, 0, 0);
    let mut rows = Vec::new();
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut encoded = Vec::new();
    for (i, record) in reader.records().enumerate() {
        // A 5 MB file consisting only of line feeds can otherwise expand
        // into millions of JSON objects before the first database write.
        if i >= 100_000 {
            return Err(ApiError::coded(
                413,
                "csv_import_too_large",
                "CSV exceeds 100000 rows.",
            ));
        }
        let mut row = row_result(i, &record.map_err(bad)?, &headers, &catalog, &existing);
        match text(&row, "status") {
            "valid" => {
                valid += 1;
                if let Some(sender) = &output {
                    batch.push(row["spool"].take());
                    if batch.len() == BATCH_SIZE {
                        send_batch(sender, std::mem::take(&mut batch))?;
                    }
                    continue;
                }
            }
            "error" => errors += 1,
            _ => {
                skipped += 1;
                if output.is_some() {
                    continue;
                }
            }
        }
        // Bound both the encoded bytes and the overhead of many small objects.
        if rows.len() == MAX_RESULT_ROWS {
            return Err(result_too_large());
        }
        encoded.clear();
        serde_json::to_writer(&mut encoded, &row)?;
        remaining = remaining
            .checked_sub(encoded.len() + 1)
            .ok_or_else(result_too_large)?;
        rows.push(row);
    }
    if let Some(sender) = &output
        && !batch.is_empty()
    {
        send_batch(sender, batch)?;
    }
    let mut result = json!({"columns":COLUMNS,"total":valid+errors+skipped,"valid_count":valid,"error_count":errors,"skipped_count":skipped,"warnings":warnings});
    result["rows"] = Value::Array(rows);
    Ok(result)
}

fn send_batch(sender: &tokio::sync::mpsc::Sender<Vec<Value>>, batch: Vec<Value>) -> ApiResult<()> {
    sender
        .blocking_send(batch)
        .map_err(|_| ApiError::internal("CSV import cancelled"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn busy_imports_reject_before_parsing_and_release_capacity() {
        let s = crate::testing::Server::start().await;
        let busy = IMPORTS.acquire_many(4).await.unwrap();
        let submit = || {
            s.client
                .post(s.url("/api/v1/inventory/spools/import?dry_run=true"))
                .multipart(reqwest::multipart::Form::new().part(
                    "file",
                    reqwest::multipart::Part::text("material\nPLA\n").file_name("inventory.csv"),
                ))
                .send()
        };
        assert_eq!(submit().await.unwrap().status(), 429);
        drop(busy);
        assert_eq!(submit().await.unwrap().status(), 200);
    }
}
