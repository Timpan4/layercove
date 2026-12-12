use super::*;

pub(super) fn mark_duplicates(rows: &mut [Value]) {
    let mut groups = HashMap::<String, Vec<usize>>::new();
    for (n, row) in rows.iter().enumerate().rev() {
        if let Some(hash) = row["content_hash"].as_str().filter(|s| !s.is_empty()) {
            groups.entry(hash.into()).or_default().push(n);
        }
    }
    for positions in groups.values().filter(|g| g.len() > 1) {
        let first = rows[positions[0]]["id"].clone();
        for (sequence, &pos) in positions.iter().enumerate() {
            rows[pos]["duplicate_count"] = json!(positions.len() - 1);
            rows[pos]["duplicate_sequence"] = json!(sequence);
            rows[pos]["original_archive_id"] = first.clone();
        }
    }
}
fn same(a: &Value, b: &Value, key: &str) -> bool {
    !string(a, key).is_empty() && a[key] == b[key]
}
pub(super) async fn matches(app: &App, actor: &Actor, a: &Value) -> ApiResult<Vec<Value>> {
    let mut exact = vec![];
    let mut similar = vec![];
    let candidates = visible_rows(app, actor).await?;
    for b in candidates.iter().filter(|b| b["id"] != a["id"]) {
        let mut info = fields(b, &["id", "print_name", "created_at"]);
        if same(a, b, "content_hash") {
            if exact.len() < 10 {
                info["match_type"] = json!("exact");
                exact.push(info);
            }
        } else if similar.len() < 10
            && ((string(a, "content_hash").is_empty()
                && !string(a, "print_name").is_empty()
                && string(a, "print_name").to_lowercase()
                    == string(b, "print_name").to_lowercase())
                || same(&a["extra_data"], &b["extra_data"], "makerworld_model_id"))
        {
            info["match_type"] = json!("similar");
            similar.push(info);
        }
    }
    exact.extend(similar);
    Ok(exact)
}
pub(super) async fn duplicates(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    let row = visible(&app, &actor, i).await?;
    let d = matches(&app, &actor, &row).await?;
    Ok(Json(json!({"count":d.len(),"duplicates":d})))
}
fn summary(a: &Value) -> Value {
    let mut data = fields(a, &["id", "print_name", "created_at", "status"]);
    if string(a, "print_name").is_empty() {
        data["print_name"] = a["filename"].clone();
    }
    data
}
pub(super) async fn similar(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Query(f): Query<Filters>,
) -> Data {
    let a = visible(&app, &actor, i).await?;
    let rows = visible_rows(&app, &actor).await?;
    let mut result = vec![];
    let mut selected = HashSet::new();
    for (key, score, reason) in [
        ("print_name", 100, "Same print name".to_owned()),
        ("content_hash", 95, "Same file content".to_owned()),
        (
            "filament_type",
            50,
            format!("Same filament type ({})", string(&a, "filament_type")),
        ),
    ] {
        for b in &rows {
            if result.len() >= f.limit.unwrap_or(10) {
                break;
            }
            if b["id"] != i && same(&a, b, key) && selected.insert(id(b)?) {
                result
                    .push(json!({"archive":summary(b),"match_reason":reason,"match_score":score}));
            }
        }
    }
    Ok(Json(Value::Array(result)))
}
const FIELDS: &[(&str, &str, Option<&str>)] = &[
    ("layer_height", "Layer Height", Some("mm")),
    ("nozzle_diameter", "Nozzle Diameter", Some("mm")),
    ("bed_temperature", "Bed Temperature", Some("°C")),
    ("nozzle_temperature", "Nozzle Temperature", Some("°C")),
    ("filament_type", "Filament Type", None),
    ("filament_used_grams", "Filament Used", Some("g")),
    ("print_time_seconds", "Print Time", None),
    ("total_layers", "Total Layers", None),
    ("status", "Status", None),
];
fn format_value(k: &str, v: &Value) -> Value {
    if k == "print_time_seconds"
        && let Some(s) = v.as_i64()
    {
        return Value::String(match s {
            1..60 => format!("{s}s"),
            3600.. => format!("{}h {}m", s / 3600, s % 3600 / 60),
            _ => format!("{}m", s / 60),
        });
    }
    if v.is_f64() {
        return json!(rounded(v.as_f64().unwrap_or_default(), 100.));
    }
    v.clone()
}
fn correlate(rows: &[Value]) -> Value {
    let by_status = |status: &str| {
        rows.iter()
            .filter(|r| r["status"] == status)
            .collect::<Vec<_>>()
    };
    let good = by_status("completed");
    let bad = by_status("failed");
    if good.is_empty() || bad.is_empty() {
        return json!({"has_both_outcomes":false,"message":"Need both successful and failed prints to analyze correlation"});
    }
    let mut insights = vec![];
    for &(k, label, _) in FIELDS {
        if k == "status" {
            continue;
        }
        if k == "filament_type" {
            let unique = |rs: &[&Value]| {
                rs.iter()
                    .filter_map(|r| r[k].as_str().map(str::to_owned))
                    .collect::<BTreeSet<_>>()
            };
            let a = unique(&good);
            let b = unique(&bad);
            if !a.is_empty() && !b.is_empty() && a != b {
                insights.push(json!({"field":k,"label":label,"success_values":a,"failed_values":b,"insight":format!("Different {label} used in successful vs failed prints")}));
            }
        } else {
            let avg = |rs: &[&Value]| {
                let mut n = 0.;
                let mut sum = 0.;
                for v in rs.iter().filter_map(|r| r[k].as_f64()) {
                    sum += v;
                    n += 1.;
                }
                (n > 0.).then(|| sum / n)
            };
            if let (Some(a), Some(b)) = (avg(&good), avg(&bad))
                && (a - b).abs() > 0.1 * a.abs().max(b.abs()).max(0.01)
            {
                let direction = if a > b { "higher" } else { "lower" };
                insights.push(json!({"field":k,"label":label,"success_avg":rounded(a,100.),"failed_avg":rounded(b,100.),"insight":format!("Successful prints had {direction} {label}")}));
            }
        }
    }
    json!({"has_both_outcomes":true,"successful_count":good.len(),"failed_count":bad.len(),"insights":insights})
}
#[derive(Deserialize)]
pub(super) struct Compare {
    archive_ids: String,
}
pub(super) async fn compare(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Compare>,
) -> Data {
    let ids = q
        .archive_ids
        .split(',')
        .map(|s| s.trim().parse::<i64>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ApiError::bad("Invalid archive IDs format"))?;
    if ids.len() < 2 {
        return Err(ApiError::bad("At least 2 archives required for comparison"));
    }
    if ids.len() > 5 {
        return Err(ApiError::bad("Maximum 5 archives can be compared at once"));
    }
    if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err(ApiError::bad("Archive IDs must be unique"));
    }
    let mut rows = vec![];
    for i in ids {
        rows.push(visible(&app, &actor, i).await?);
    }
    let projects = names(
        &app,
        "projects",
        "name",
        rows.iter()
            .filter_map(|r| r["project_id"].as_i64())
            .collect(),
    )
    .await?;
    let archives = rows
        .iter()
        .map(|a| {
            let mut info = summary(a);
            info["printer_id"] = a["printer_id"].clone();
            info["project_name"] = json!(a["project_id"].as_i64().and_then(|i| projects.get(&i)));
            info
        })
        .collect::<Vec<_>>();
    let mut comparison = vec![];
    for &(k, label, unit) in FIELDS {
        let raw = rows.iter().map(|r| &r[k]).collect::<Vec<_>>();
        let mut present = raw.iter().filter(|v| !v.is_null());
        let different = present
            .next()
            .is_some_and(|first| present.any(|v| v != first));
        let values = raw.iter().map(|v| format_value(k, v)).collect::<Vec<_>>();
        comparison.push(json!({"field":k,"label":label,"unit":unit,"raw_values":raw,"values":values,"has_difference":different}));
    }
    let differences = comparison
        .iter()
        .filter(|f| f["has_difference"] == true)
        .collect::<Vec<_>>();
    Ok(Json(
        json!({"archives":archives,"comparison":comparison,"differences":differences,"success_correlation":correlate(&rows)}),
    ))
}
