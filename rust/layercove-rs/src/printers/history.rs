use super::*;
use chrono::{Duration, Utc};

pub(super) fn routes(r: &mut Router) {
    r.get("/ams-history/{printer_id}/{ams_id}", ams);
    r.get("/printer-sensor-history/{printer_id}", heaters);
    r.delete("/ams-history/{printer_id}", delete_ams);
    r.delete("/printer-sensor-history/{printer_id}", delete_heaters);
}
const AMS: &str = "ams_sensor_history";
const HEATERS: &str = "printer_sensor_history";
async fn recent(app: &App, table: &str, filter: Value, q: &Params) -> ApiResult<Vec<Value>> {
    let since = Utc::now() - Duration::hours(number(q, "hours", Some(24), 1, 168)?);
    let mut tx = app.db.read().await?;
    let mut query = tx.select(table, &filter)?;
    query.at_or_after("recorded_at", &since.to_rfc3339())?;
    query.order("recorded_at", false)?;
    let rows = query.rows(&mut tx).await?;
    tx.commit().await?;
    Ok(rows)
}
fn stats(out: &mut Value, points: &[Value], key: &str) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut count = 0.0;
    let mut sum = 0.0;
    for v in points.iter().filter_map(|p| p[key].as_f64()) {
        min = min.min(v);
        max = max.max(v);
        sum += v;
        count += 1.0;
    }
    out[format!("min_{key}")] = json!((count > 0.0).then_some(min));
    out[format!("max_{key}")] = json!((count > 0.0).then_some(max));
    out[format!("avg_{key}")] = json!(
        (count > 0.0 && (key == "value" || sum != 0.0))
            .then(|| ((sum / count) * 10.0).round_ties_even() / 10.0)
    );
}
async fn ams(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((printer, unit)): Path<(i64, i64)>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, printer, "ams_history:read")?;
    let mut out = json!({"printer_id":printer,"ams_id":unit});
    let rows = recent(&app, AMS, out.clone(), &q).await?;
    stats(&mut out, &rows, "humidity");
    stats(&mut out, &rows, "temperature");
    out["data"] = Value::Array(
        rows.iter()
            .map(|row| {
                fields(
                    row,
                    &["recorded_at", "humidity", "humidity_raw", "temperature"],
                )
            })
            .collect(),
    );
    Ok(Json(out))
}
async fn heaters(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(printer): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, printer, "printer_sensor_history:read")?;
    let mut series = Vec::new();
    let rows = recent(&app, HEATERS, json!({"printer_id":printer}), &q).await?;
    for kind in ["bed", "chamber", "nozzle", "nozzle_2"] {
        if q.get("kinds")
            .is_some_and(|v| !v.is_empty() && !v.split(',').any(|k| k.trim() == kind))
        {
            continue;
        }
        let mut out = json!({"sensor_kind":kind});
        let data = rows
            .iter()
            .filter(|r| r["sensor_kind"] == kind)
            .map(|r| fields(r, &["recorded_at", "value", "target"]))
            .collect::<Vec<_>>();
        stats(&mut out, &data, "value");
        out["data"] = Value::Array(data);
        series.push(out);
    }
    Ok(Json(json!({"printer_id":printer,"series":series})))
}
async fn delete_ams(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(printer): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, printer, "settings:update")?;
    purge(&app, printer, AMS, &q).await
}
async fn delete_heaters(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(printer): Path<i64>,
    Query(q): Query<Params>,
) -> Reply {
    authorize(&actor, printer, "settings:update")?;
    purge(&app, printer, HEATERS, &q).await
}
async fn purge(app: &App, printer: i64, table: &str, q: &Params) -> Reply {
    let days = number(q, "days", Some(30), 1, 365)?;
    let cutoff = Utc::now() - Duration::days(days);
    let mut tx = app.db.begin().await?;
    let count = tx
        .delete_before(
            table,
            &json!({"printer_id":printer}),
            "recorded_at",
            &cutoff.to_rfc3339(),
        )
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"deleted":count,"message":format!("Deleted {count} records older than {days} days")}),
    ))
}
