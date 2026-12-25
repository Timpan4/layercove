use super::*;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const COLUMNS: &[(&str, &str)] = &[
    ("id", "ID"),
    ("print_name", "Print Name"),
    ("filename", "Filename"),
    ("status", "Status"),
    ("quantity", "Items Printed"),
    ("printer_id", "Printer ID"),
    ("project_name", "Project"),
    ("filament_type", "Filament Type"),
    ("filament_used_grams", "Filament (g)"),
    ("print_time_seconds", "Print Time (s)"),
    ("layer_height", "Layer Height (mm)"),
    ("nozzle_diameter", "Nozzle (mm)"),
    ("bed_temperature", "Bed Temp (°C)"),
    ("nozzle_temperature", "Nozzle Temp (°C)"),
    ("total_layers", "Total Layers"),
    ("cost", "Cost"),
    ("designer", "Designer"),
    ("tags", "Tags"),
    ("notes", "Notes"),
    ("failure_reason", "Failure Reason"),
    ("started_at", "Started At"),
    ("completed_at", "Completed At"),
    ("created_at", "Created At"),
];
type Rows = Vec<Vec<Value>>;
fn format(f: &Filters) -> ApiResult<&str> {
    match f.format.as_deref().unwrap_or("csv") {
        v @ ("csv" | "xlsx") => Ok(v),
        _ => Err(ApiError::bad("Format must be 'csv' or 'xlsx'")),
    }
}
pub(super) async fn archives(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
) -> ApiResult<Response> {
    let fmt = format(&f)?;
    let range = f.range().map_err(|e| ApiError::bad(e.detail))?;
    let search = f.search.as_deref().unwrap_or("").to_lowercase();
    reader(&actor)?;
    let columns = if let Some(spec) = f.fields.as_deref().filter(|s| !s.is_empty()) {
        let mut keys = vec![];
        for k in split(spec) {
            if let Some(&pair) = COLUMNS.iter().find(|(key, _)| *key == k) {
                keys.push(pair)
            } else if [
                "filament_color",
                "bed_type",
                "sliced_for_model",
                "makerworld_url",
                "external_url",
                "energy_kwh",
                "energy_cost",
                "project_id",
                "created_by_id",
                "file_size",
                "is_favorite",
                "content_hash",
            ]
            .contains(&k)
            {
                keys.push((k, k))
            } else {
                return Err(ApiError::bad("Unknown export field"));
            }
        }
        if keys.len() > 64 {
            return Err(ApiError::bad("Too many export fields"));
        }
        keys
    } else {
        COLUMNS.to_vec()
    };
    let mut wanted = SEARCH_FIELDS.to_vec();
    wanted.extend(["project_id", "status"]);
    wanted.extend(columns.iter().map(|(key, _)| *key));
    wanted.retain(|key| *key != "project_name");
    let mut records = visible_rows(&app, &actor, &wanted).await?;
    records
        .retain(|a| f.matches(a, range) && (search.is_empty() || searchable(a).contains(&search)));
    let projects = names(
        &app,
        "projects",
        "name",
        records
            .iter()
            .filter_map(|a| a["project_id"].as_i64())
            .collect(),
    )
    .await?;
    let mut rows: Rows = vec![columns.iter().map(|(_, label)| json!(label)).collect()];
    for a in records {
        rows.push(
            columns
                .iter()
                .map(|&(k, _)| {
                    if k == "project_name" {
                        json!(a["project_id"].as_i64().and_then(|i| projects.get(&i)))
                    } else {
                        a[k].clone()
                    }
                })
                .collect(),
        );
    }
    send(fmt, "archives", rows).await
}
pub(super) async fn stats(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
) -> ApiResult<Response> {
    let fmt = format(&f)?;
    let a = stats::analysis(&app, &actor, &f, false).await?;
    let mut rows = vec![vec![json!("Metric"), json!("Value")]];
    if f.date_from.is_some() || f.date_to.is_some() {
        rows.push(vec![json!("Period"), json!("Date range")]);
        rows.push(vec![
            json!("Start date"),
            json!(f.date_from.as_deref().unwrap_or("Unbounded")),
        ]);
        rows.push(vec![
            json!("End date"),
            json!(f.date_to.as_deref().unwrap_or("Unbounded")),
        ]);
    } else if f.all_time {
        rows.push(vec![json!("Period"), json!("All time")]);
    } else {
        rows.push(vec![json!("Period (days)"), a["period_days"].clone()]);
    }
    for (label, k) in [
        ("Total Prints", "total_prints"),
        ("Failed Prints", "failed_prints"),
        ("Failure Rate (%)", "failure_rate"),
    ] {
        rows.push(vec![json!(label), a[k].clone()]);
    }
    for (label, k) in [
        ("Failures by Reason", "failures_by_reason"),
        ("Failures by Filament", "failures_by_filament"),
        ("Failures by Printer", "failures_by_printer"),
    ] {
        rows.push(vec![json!("")]);
        rows.push(vec![json!(label), json!("")]);
        for (name, count) in a[k].as_object().into_iter().flatten() {
            rows.push(vec![json!(name), count.clone()]);
        }
    }
    rows.push(vec![json!("")]);
    rows.push(vec![json!("Weekly Trend"), json!("")]);
    rows.push(vec![
        json!("Week"),
        json!("Total"),
        json!("Failed"),
        json!("Rate (%)"),
    ]);
    for week in a["trend"].as_array().into_iter().flatten() {
        rows.push(
            [
                "week_start",
                "total_prints",
                "failed_prints",
                "failure_rate",
            ]
            .map(|k| week[k].clone())
            .to_vec(),
        );
    }
    send(fmt, "stats", rows).await
}
fn display(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}
fn csv(rows: Rows) -> ApiResult<Vec<u8>> {
    let mut out = csv::WriterBuilder::new()
        .flexible(true)
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    for row in rows {
        out.write_record(row.iter().map(|v| {
            let mut s = display(v);
            if v.is_string() && s.trim_start().starts_with(['=', '+', '-', '@']) {
                s.insert(0, '\'');
            }
            s
        }))
        .map_err(|_| ApiError::internal("Cannot generate CSV"))?;
    }
    out.into_inner()
        .map_err(|_| ApiError::internal("Cannot finish CSV"))
}
fn zip_error(_: zip::result::ZipError) -> ApiError {
    ApiError::internal("Cannot write workbook")
}
fn workbook(rows: Rows, name: &str) -> ApiResult<Vec<u8>> {
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    let opts = SimpleFileOptions::default();
    z.start_file("[Content_Types].xml", opts)
        .map_err(zip_error)?;
    z.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#)?;
    z.start_file("_rels/.rels", opts).map_err(zip_error)?;
    z.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#)?;
    z.start_file("xl/workbook.xml", opts).map_err(zip_error)?;
    write!(
        z,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{name}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    )?;
    z.start_file("xl/_rels/workbook.xml.rels", opts)
        .map_err(zip_error)?;
    z.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#)?;
    z.start_file("xl/worksheets/sheet1.xml", opts)
        .map_err(zip_error)?;
    z.write_all(br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><sheetData>"#)?;
    for (index, row) in rows.into_iter().enumerate() {
        write!(z, "<row r=\"{}\">", index + 1)?;
        for v in row {
            if v.is_number() {
                write!(z, "<c><v>{v}</v></c>")?;
            } else {
                let s = display(&v)
                    .chars()
                    .filter(|&ch| matches!(ch, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'))
                    .take(32767)
                    .collect::<String>();
                write!(
                    z,
                    r#"<c t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                    quick_xml::escape::escape(&s)
                )?;
            }
        }
        z.write_all(b"</row>")?;
    }
    z.write_all(b"</sheetData></worksheet>")?;
    Ok(z.finish().map_err(zip_error)?.into_inner())
}
async fn send(fmt: &str, which: &'static str, rows: Rows) -> ApiResult<Response> {
    let sheet = fmt == "xlsx";
    let name = format!(
        "attachment; filename=\"{which}_export_{}.{fmt}\"",
        Utc::now().format("%Y%m%d_%H%M%S")
    );
    let body = files::blocking(move || {
        if sheet {
            workbook(
                rows,
                if which == "stats" {
                    "Statistics"
                } else {
                    "Archives"
                },
            )
        } else {
            csv(rows)
        }
    })
    .await?;
    let mime = if sheet {
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    } else {
        "text/csv; charset=utf-8"
    };
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CONTENT_DISPOSITION, name.as_str()),
        ],
        body,
    )
        .into_response())
}
