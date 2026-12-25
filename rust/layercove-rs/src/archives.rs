//! Print archives, artifact access and run-based reports.
use crate::{Actor, ApiError, ApiResult, App, Tx, fields, id, now};
use axum::{
    Extension, Json,
    body::Body,
    extract::{Multipart, Path, Query},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::PathBuf,
};
use tokio::fs;

mod comparison;
mod export;
mod files;
mod metrics;
mod model;
mod retention;
mod stats;
mod timelapse;
pub use retention::worker;

const ARCHIVES: &str = "print_archives";
const RUNS: &str = "print_log_entries";
type Data = ApiResult<Json<Value>>;

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/metrics", metrics::show);
    r.get("/archives", list);
    r.get("/archives/slim", stats::slim);
    r.get("/archives/no-3mf-warning", warning);
    r.get("/archives/search", search);
    r.post("/archives/search/rebuild-index", rebuild);
    r.get("/archives/analysis/failures", stats::failures);
    r.get("/archives/compare", comparison::compare);
    r.get("/archives/export", export::archives);
    r.get("/archives/stats/export", export::stats);
    r.get("/archives/stats", stats::totals);
    r.get("/archives/tags", tags);
    r.put("/archives/tags/{tag_name}", rename_tag);
    r.delete("/archives/tags/{tag_name}", delete_tag);
    r.get("/archives/purge/preview", retention::preview);
    r.post("/archives/purge", retention::purge);
    r.get("/archives/purge/settings", retention::settings);
    r.put("/archives/purge/settings", retention::save_settings);
    r.post("/archives/upload", files::upload);
    r.post("/archives/upload-bulk", files::bulk);
    r.post("/archives/upload-source", files::source_by_name);
    r.post("/archives/rescan-all", files::rescan_all);
    r.post("/archives/backfill-hashes", files::hashes);
    r.post("/archives/recalculate-costs", files::costs);
    r.get("/archives/{archive_id}", show);
    r.patch("/archives/{archive_id}", update);
    r.delete("/archives/{archive_id}", retention::delete);
    r.get("/archives/{archive_id}/delete-impact", retention::impact);
    r.get("/archives/{archive_id}/runs", runs);
    r.get("/archives/{archive_id}/similar", comparison::similar);
    r.get("/archives/{archive_id}/duplicates", comparison::duplicates);
    r.post("/archives/{archive_id}/favorite", favorite);
    r.post("/archives/{archive_id}/rescan", files::rescan);
    r.post("/archives/{archive_id}/slice", slice);
    r.post("/archives/{archive_id}/reprint", retired);
    r.get("/archives/{archive_id}/download", files::download);
    r.get("/archives/{archive_id}/file/{filename}", files::named);
    r.post("/archives/{archive_id}/slicer-token", files::token);
    r.get(
        "/archives/{archive_id}/dl/{token}/{filename}",
        files::redeem,
    );
    r.get("/archives/{archive_id}/thumbnail", files::thumbnail);
    r.get("/archives/{archive_id}/qrcode", files::qr);
    r.get("/archives/{archive_id}/capabilities", model::capabilities);
    r.get("/archives/{archive_id}/gcode", model::gcode);
    r.get("/archives/{archive_id}/plate-preview", model::preview);
    r.get("/archives/{archive_id}/plates", model::plates);
    r.get(
        "/archives/{archive_id}/plate-thumbnail/{plate_index}",
        model::thumbnail,
    );
    r.get(
        "/archives/{archive_id}/filament-requirements",
        model::requirements,
    );
    r.get("/archives/{archive_id}/project-page", model::page);
    r.patch("/archives/{archive_id}/project-page", model::edit);
    r.get(
        "/archives/{archive_id}/project-image/{*image_path}",
        model::image,
    );
    r.post("/archives/{archive_id}/photos", files::add_photo);
    r.get("/archives/{archive_id}/photos/{filename}", files::photo);
    r.delete(
        "/archives/{archive_id}/photos/{filename}",
        files::delete_photo,
    );
    r.post("/archives/{archive_id}/source", files::add_source);
    r.get("/archives/{archive_id}/source", files::source);
    r.get(
        "/archives/{archive_id}/source/{filename}",
        files::named_source,
    );
    r.post(
        "/archives/{archive_id}/source-slicer-token",
        files::source_token,
    );
    r.get(
        "/archives/{archive_id}/source-dl/{token}/{filename}",
        files::redeem_source,
    );
    r.delete("/archives/{archive_id}/source", files::delete_source);
    r.post("/archives/{archive_id}/f3d", files::add_design);
    r.get("/archives/{archive_id}/f3d", files::design);
    r.delete("/archives/{archive_id}/f3d", files::delete_design);
    r.get("/archives/{archive_id}/timelapse", files::video);
    r.delete("/archives/{archive_id}/timelapse", files::delete_video);
    r.post("/archives/{archive_id}/timelapse/scan", timelapse::scan);
    r.post("/archives/{archive_id}/timelapse/select", timelapse::select);
    r.post("/archives/{archive_id}/timelapse/upload", files::add_video);
    r.get("/archives/{archive_id}/timelapse/info", timelapse::info);
    r.get(
        "/archives/{archive_id}/timelapse/thumbnails",
        timelapse::thumbnails,
    );
    r.post(
        "/archives/{archive_id}/timelapse/process",
        timelapse::process,
    );
}

fn string<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}
fn number(row: &Value, key: &str) -> f64 {
    row[key].as_f64().unwrap_or_default()
}
fn rounded(v: f64, scale: f64) -> f64 {
    (v * scale).round_ties_even() / scale
}
fn timestamp(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.to_utc())
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|d| d.and_utc())
        })
}
fn elapsed(row: &Value) -> Option<i64> {
    let d = timestamp(string(row, "completed_at"))? - timestamp(string(row, "started_at"))?;
    (d.num_seconds() > 0).then_some(d.num_seconds())
}
fn newest(rows: &mut [Value], key: &str) {
    rows.sort_by(|a, b| {
        string(b, key)
            .cmp(string(a, key))
            .then_with(|| b["id"].as_i64().cmp(&a["id"].as_i64()))
    });
}
fn absent() -> ApiError {
    ApiError::not_found("Archive not found")
}
fn scoped(actor: &Actor, row: &Value) -> bool {
    actor
        .printer_ids
        .as_ref()
        .is_none_or(|ids| row["printer_id"].as_i64().is_some_and(|p| ids.contains(&p)))
}
fn can_read(actor: &Actor, row: &Value) -> bool {
    row["deleted_at"].is_null()
        && scoped(actor, row)
        && (actor.has("archives:read_all")
            || (actor.has("archives:read_own") && actor.owns(row["created_by_id"].as_i64())))
}
fn reader(actor: &Actor) -> ApiResult<()> {
    if !actor.has("archives:read_all") {
        actor.require("archives:read_own")?;
    }
    Ok(())
}
async fn visible(app: &App, actor: &Actor, i: i64) -> ApiResult<Value> {
    reader(actor)?;
    app.db
        .one(ARCHIVES, json!({"id":i,"deleted_at":null}))
        .await?
        .filter(|a| can_read(actor, a))
        .ok_or_else(absent)
}
/// Columns `can_read` and `newest` need on every row of a scan.
const ACCESS: &[&str] = &[
    "id",
    "printer_id",
    "created_by_id",
    "created_at",
    "deleted_at",
];
/// Every archive the actor can read, newest first. Only the access columns and
/// the requested ones are present on the rows.
async fn visible_rows(app: &App, actor: &Actor, columns: &[&str]) -> ApiResult<Vec<Value>> {
    visible_since(app, actor, columns, None).await
}
async fn visible_since(
    app: &App,
    actor: &Actor,
    columns: &[&str],
    since: Option<DateTime<Utc>>,
) -> ApiResult<Vec<Value>> {
    reader(actor)?;
    let mut filter = json!({"deleted_at":null});
    if !actor.has("archives:read_all") {
        filter["created_by_id"] = json!(actor.user_id.ok_or_else(absent)?);
    }
    let columns = [ACCESS, columns].concat();
    let mut tx = app.db.read().await?;
    let mut query = tx.select_only(ARCHIVES, &columns, &filter)?;
    if let Some(time) = since {
        query.at_or_after("created_at", &time.to_rfc3339())?;
    }
    let mut rows = query.rows(&mut tx).await?;
    rows.retain(|a| can_read(actor, a));
    newest(&mut rows, "created_at");
    Ok(rows)
}
fn authorize(actor: &Actor, row: &Value, action: &str) -> ApiResult<()> {
    if !row["deleted_at"].is_null() || !scoped(actor, row) {
        return Err(absent());
    }
    actor.access(action, row["created_by_id"].as_i64())
}
async fn writable(tx: &mut Tx, actor: &Actor, i: i64, action: &str) -> ApiResult<Value> {
    let row = tx.get(ARCHIVES, i).await?;
    authorize(actor, &row, action)?;
    Ok(row)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Filters {
    printer_id: Option<i64>,
    project_id: Option<i64>,
    created_by_id: Option<i64>,
    date_from: Option<String>,
    date_to: Option<String>,
    status: Option<String>,
    q: Option<String>,
    search: Option<String>,
    limit: Option<usize>,
    offset: usize,
    all_time: bool,
    days: Option<i64>,
    format: Option<String>,
    fields: Option<String>,
}
#[derive(Clone, Copy)]
struct Range {
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
}
impl Range {
    fn contains(&self, row: &Value) -> bool {
        if self.from.is_none() && self.to.is_none() {
            return true;
        }
        timestamp(string(row, "created_at")).is_some_and(|t| {
            self.from.is_none_or(|low| t >= low) && self.to.is_none_or(|high| t <= high)
        })
    }
}
impl Filters {
    fn range(&self) -> ApiResult<Range> {
        let parse = |s: &str, end: bool| {
            let dt = if let Ok(day) = s.parse::<NaiveDate>() {
                if end {
                    day.and_hms_nano_opt(23, 59, 59, 999_999_999)
                } else {
                    day.and_hms_opt(0, 0, 0)
                }
                .map(|d| d.and_utc())
            } else {
                timestamp(s)
            };
            dt.ok_or_else(|| ApiError::invalid("Invalid date format"))
        };
        Ok(Range {
            from: self
                .date_from
                .as_deref()
                .map(|s| parse(s, false))
                .transpose()?,
            to: self
                .date_to
                .as_deref()
                .map(|s| parse(s, true))
                .transpose()?,
        })
    }
    fn matches(&self, row: &Value, range: Range) -> bool {
        range.contains(row)
            && self.printer_id.is_none_or(|v| row["printer_id"] == v)
            && self.project_id.is_none_or(|v| row["project_id"] == v)
            && self.status.as_ref().is_none_or(|v| row["status"] == *v)
    }
}
const SEARCH_FIELDS: &[&str] = &[
    "print_name",
    "filename",
    "tags",
    "notes",
    "designer",
    "filament_type",
];
fn searchable(row: &Value) -> String {
    SEARCH_FIELDS
        .iter()
        .map(|k| string(row, k))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
) -> Data {
    query(&app, &actor, f, false).await
}
async fn search(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
) -> Data {
    query(&app, &actor, f, true).await
}
async fn query(app: &App, actor: &Actor, f: Filters, search: bool) -> Data {
    let range = f.range()?;
    let term =
        f.q.as_deref()
            .unwrap_or("")
            .trim()
            .trim_end_matches('*')
            .to_lowercase();
    if search && term.chars().count() < 2 {
        return Err(ApiError::invalid(
            "Search query must contain at least two characters",
        ));
    }
    reader(actor)?;
    let mut visibility = json!({"deleted_at":null});
    if !actor.has("archives:read_all") {
        visibility["created_by_id"] = json!(actor.user_id.ok_or_else(absent)?);
    }
    let mut tx = app.db.read().await?;
    let mut q = tx.select(ARCHIVES, &visibility)?;
    if let Some(ids) = &actor.printer_ids {
        q.in_ids("printer_id", ids)?;
    }
    if let Some(id) = f.printer_id {
        q.filter(&json!({"printer_id":id}))?;
    }
    if let Some(id) = f.project_id {
        q.filter(&json!({"project_id":id}))?;
    }
    if let Some(status) = f.status {
        q.filter(&json!({"status":status}))?;
    }
    if let Some(start) = range.from {
        q.at_or_after("created_at", &start.to_rfc3339())?;
    }
    if let Some(end) = range.to {
        if let Some(next) = end
            .checked_add_signed(TimeDelta::nanoseconds(1))
            .filter(|_| {
                f.date_to
                    .as_deref()
                    .is_some_and(|s| s.parse::<NaiveDate>().is_ok())
            })
        {
            q.before("created_at", &next.to_rfc3339())?;
        } else {
            q.archive_through(&end.to_rfc3339())?;
        }
    }
    if search {
        q.archive_terms(&term)?;
    }
    q.order("created_at", true)?;
    q.page(f.limit.unwrap_or(50), f.offset);
    let mut page = q.rows(&mut tx).await?;
    let duplicates = tx
        .archive_duplicates(&visibility, actor.printer_ids.as_deref(), &page)
        .await?;
    drop(tx);
    let mut by_id = duplicates
        .into_iter()
        .map(|d| Ok((id(&d)?, d)))
        .collect::<ApiResult<HashMap<_, _>>>()?;
    for row in &mut page {
        if let Some(mut d) = by_id.remove(&id(row)?) {
            for key in [
                "duplicate_count",
                "duplicate_sequence",
                "original_archive_id",
            ] {
                row[key] = d[key].take();
            }
        }
    }
    Ok(Json(Value::Array(responses(app, actor, page).await?)))
}
async fn rebuild(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Data {
    actor.require("archives:update_all")?;
    let count = app.db.rebuild_archive_index().await?;
    Ok(Json(
        json!({"message": format!("Search index rebuilt with {count} entries")}),
    ))
}

#[derive(Default)]
struct Aggregate {
    count: usize,
    completed: usize,
    failed: usize,
    grams: f64,
    last: Option<String>,
}
async fn names(
    app: &App,
    table: &str,
    key: &str,
    ids: HashSet<i64>,
) -> ApiResult<HashMap<i64, Value>> {
    let mut values = HashMap::new();
    if !ids.is_empty() {
        let mut tx = app.db.read().await?;
        let mut q = tx.select(table, &json!({}))?;
        q.in_ids("id", &ids.into_iter().collect::<Vec<_>>())?;
        for row in q.rows(&mut tx).await? {
            values.insert(id(&row)?, row[key].clone());
        }
    }
    Ok(values)
}

pub(crate) async fn responses(
    app: &App,
    actor: &Actor,
    mut rows: Vec<Value>,
) -> ApiResult<Vec<Value>> {
    if rows.is_empty() {
        return Ok(rows);
    }
    let wanted = rows.iter().map(id).collect::<ApiResult<Vec<_>>>()?;
    let users = names(
        app,
        "users",
        "username",
        rows.iter()
            .flat_map(|r| [r["created_by_id"].as_i64(), r["reprinted_by_id"].as_i64()])
            .flatten()
            .collect(),
    )
    .await?;
    let projects = names(
        app,
        "projects",
        "name",
        rows.iter()
            .filter_map(|r| r["project_id"].as_i64())
            .collect(),
    )
    .await?;
    let mut tx = app.db.read().await?;
    let mut logs = tx.select(RUNS, &json!({}))?;
    logs.in_ids("archive_id", &wanted)?;
    if let Some(ids) = &actor.printer_ids {
        logs.in_ids("printer_id", ids)?;
    }
    let mut aggregates = HashMap::<i64, Aggregate>::new();
    for run in logs.rows(&mut tx).await? {
        let Some(i) = run["archive_id"].as_i64() else {
            continue;
        };
        let a = aggregates.entry(i).or_default();
        a.count += 1;
        a.completed += usize::from(run["status"] == "completed");
        a.failed += usize::from(run["status"] == "failed");
        a.grams += number(&run, "filament_used_grams");
        if let Some(dt) = run["started_at"].as_str()
            && a.last.as_deref().is_none_or(|prev| prev < dt)
        {
            a.last = Some(dt.to_owned())
        }
    }
    for r in &mut rows {
        if let Some(obj) = r.as_object_mut() {
            for k in [
                "energy_start_kwh",
                "bambuddy_forced_timelapse",
                "subtask_id",
                "deleted_at",
            ] {
                obj.remove(k);
            }
        }
        r["created_by_username"] = json!(r["created_by_id"].as_i64().and_then(|i| users.get(&i)));
        r["reprinted_by_username"] =
            json!(r["reprinted_by_id"].as_i64().and_then(|i| users.get(&i)));
        r["project_name"] = json!(r["project_id"].as_i64().and_then(|i| projects.get(&i)));
        r["object_count"] = json!(
            r["extra_data"]["printable_objects"]
                .as_object()
                .filter(|m| !m.is_empty())
                .map(|m| m.len())
        );
        let ag = aggregates.remove(&id(r)?).unwrap_or_default();
        r["run_count"] = json!(ag.count);
        r["last_run_at"] = json!(ag.last);
        r["total_filament_actual_grams"] = json!((ag.grams != 0.).then_some(ag.grams));
        r["successful_run_count"] = json!(ag.completed);
        r["failed_run_count"] = json!(ag.failed);
        let actual = elapsed(r).filter(|_| ag.count <= 1 && r["status"] == "completed");
        r["actual_time_seconds"] = json!(actual);
        r["time_accuracy"] = json!(
            actual
                .map(|secs| number(r, "print_time_seconds") / secs as f64 * 100.)
                .filter(|a| (5.0..=500.).contains(a))
                .map(|a| rounded(a, 10.))
        );
        for (k, v) in [
            ("duplicates", Value::Null),
            ("duplicate_count", json!(0)),
            ("duplicate_sequence", json!(0)),
            ("original_archive_id", Value::Null),
        ] {
            if r.get(k).is_none() {
                r[k] = v;
            }
        }
    }
    Ok(rows)
}
async fn response(app: &App, actor: &Actor, row: Value) -> Data {
    Ok(Json(
        responses(app, actor, vec![row])
            .await?
            .pop()
            .ok_or_else(absent)?,
    ))
}
async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    let mut a = visible(&app, &actor, i).await?;
    let d = comparison::matches(&app, &actor, &a).await?;
    a["duplicate_count"] = json!(d.len());
    a["duplicates"] = Value::Array(d);
    response(&app, &actor, a).await
}
async fn warning(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Data {
    let cutoff = Utc::now() - TimeDelta::days(30);
    let fallback = visible_since(&app, &actor, &["extra_data"], Some(cutoff))
        .await?
        .iter()
        .any(|a| a["extra_data"]["no_3mf_available"] == true);
    Ok(Json(json!({"has_fallback":fallback})))
}
async fn runs(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    visible(&app, &actor, i).await?;
    let mut items = app.db.find(RUNS, json!({"archive_id":i})).await?;
    items.retain(|r| scoped(&actor, r));
    newest(&mut items, "started_at");
    Ok(Json(json!({"total":items.len(),"items":items})))
}
async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Json(input): Json<Value>,
) -> Data {
    let mut tx = app.db.begin().await?;
    let row = writable(&mut tx, &actor, i, "archives:update").await?;
    let changes = fields(
        &input,
        &[
            "print_name",
            "is_favorite",
            "tags",
            "notes",
            "cost",
            "failure_reason",
            "quantity",
            "external_url",
            "printer_id",
            "project_id",
            "status",
        ],
    );
    if !input.is_object() {
        return Err(ApiError::invalid("Expected archive updates"));
    }
    if let Some(p) = changes["printer_id"].as_i64() {
        actor.printer(p)?;
        tx.get("printers", p).await?;
    }
    if let Some(p) = changes["project_id"].as_i64() {
        tx.get("projects", p).await?;
    }
    if changes.get("printer_id").is_some_and(Value::is_null) && actor.printer_ids.is_some() {
        return Err(ApiError::forbidden("Printer is outside API key scope"));
    }
    for (field, v) in changes.as_object().into_iter().flatten() {
        let valid = match field.as_str() {
            "is_favorite" => v.is_boolean(),
            "quantity" => v.is_i64(),
            "printer_id" | "project_id" => v.is_null() || v.is_i64(),
            "cost" => v.is_null() || v.is_number(),
            "status" => v.is_string(),
            _ => v.is_null() || v.is_string(),
        };
        if !valid {
            return Err(ApiError::invalid(format!("Invalid {field}")));
        }
    }
    let mirror = fields(&changes, &["failure_reason", "status"]);
    if mirror.as_object().is_some_and(|m| !m.is_empty())
        && let Some(last) = tx
            .find(RUNS, json!({"archive_id":i}))
            .await?
            .iter()
            .max_by_key(|r| r["id"].as_i64())
        && scoped(&actor, last)
    {
        tx.update(RUNS, id(last)?, mirror).await?;
    }
    let updated = if changes == json!({}) {
        row
    } else {
        tx.update(ARCHIVES, i, changes).await?
    };
    tx.commit().await?;
    response(&app, &actor, updated).await
}
async fn favorite(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
) -> Data {
    let mut tx = app.db.begin().await?;
    let a = writable(&mut tx, &actor, i, "archives:update").await?;
    let row = tx
        .update(ARCHIVES, i, json!({"is_favorite":a["is_favorite"]!=true}))
        .await?;
    tx.commit().await?;
    response(&app, &actor, row).await
}
fn split(s: &str) -> impl Iterator<Item = &str> {
    s.split(',').map(str::trim).filter(|v| !v.is_empty())
}
async fn tags(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Data {
    let rows = visible_rows(&app, &actor, &["tags"]).await?;
    let mut counts = BTreeMap::new();
    for a in &rows {
        for t in split(string(a, "tags")) {
            *counts.entry(t).or_insert(0usize) += 1;
        }
    }
    let mut tags = counts.into_iter().collect::<Vec<_>>();
    tags.sort_by_key(|(name, n)| (std::cmp::Reverse(*n), name.to_lowercase()));
    Ok(Json(Value::Array(
        tags.into_iter()
            .map(|(name, count)| json!({"name":name,"count":count}))
            .collect(),
    )))
}
async fn rename_tag(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tag): Path<String>,
    Json(body): Json<Value>,
) -> Data {
    let new = string(&body, "new_name").trim();
    if new.is_empty() {
        return Err(ApiError::bad("new_name is required"));
    }
    change_tags(&app, &actor, &tag, Some(new)).await
}
async fn delete_tag(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tag): Path<String>,
) -> Data {
    change_tags(&app, &actor, &tag, None).await
}
async fn change_tags(app: &App, actor: &Actor, tag: &str, new: Option<&str>) -> Data {
    actor.require("archives:update_all")?;
    if new == Some(tag) {
        return Ok(Json(json!({"affected":0})));
    }
    let mut tx = app.db.begin().await?;
    let mut affected = 0;
    for a in tx.find(ARCHIVES, json!({"deleted_at":null})).await? {
        let tags = string(&a, "tags");
        if !scoped(actor, &a) || !split(tags).any(|s| s == tag) {
            continue;
        }
        let mut seen = HashSet::new();
        let tags = split(tags)
            .filter_map(|s| if s == tag { new } else { Some(s) })
            .filter(|s| seen.insert(*s))
            .collect::<Vec<_>>()
            .join(", ");
        tx.update(
            ARCHIVES,
            id(&a)?,
            json!({"tags":(!tags.is_empty()).then_some(tags)}),
        )
        .await?;
        affected += 1;
    }
    tx.commit().await?;
    Ok(Json(json!({"affected":affected})))
}
async fn slice(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(i): Path<i64>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.require("library:upload")?;
    let a = visible(&app, &actor, i).await?;
    let path = a["source_3mf_path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| string(&a, "file_path"));
    if path.is_empty() {
        return Err(ApiError::bad("Archive has no source file to slice"));
    }
    let source = app.file(path)?;
    if !source.is_file() {
        return Err(ApiError::not_found("Archive source file missing on disk"));
    }
    if !["stl", "3mf", "step", "stp"].iter().any(|ext| {
        source
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case(ext))
    }) {
        return Err(ApiError::bad(
            "Archive's source file must be STL, 3MF, or STEP to slice",
        ));
    }
    if let Some(p) = input["printer_id"].as_i64() {
        actor.printer(p)?;
    }
    let job = crate::slicer::slice(&app, &actor, "archive", i, input).await?;
    Ok((StatusCode::ACCEPTED, Json(job)))
}
async fn retired(Extension(actor): Extension<Actor>, Query(f): Query<Filters>) -> Data {
    actor.require("queue:create")?;
    f.printer_id
        .ok_or_else(|| ApiError::invalid("printer_id is required"))?;
    Err(ApiError::new(
        410,
        "Direct archive reprint has been removed. Create a print queue item with POST /queue/.",
    ))
}
