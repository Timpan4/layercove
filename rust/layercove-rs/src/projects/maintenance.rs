use super::*;
use chrono::{DateTime, NaiveDateTime, Utc};

const TYPES: &str = "maintenance_types";
const ITEMS: &str = "printer_maintenance";
const HISTORY: &str = "maintenance_history";

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/maintenance/types", types);
    r.post("/maintenance/types", create_type);
    r.patch("/maintenance/types/{type_id}", update_type);
    r.delete("/maintenance/types/{type_id}", delete_type);
    r.post("/maintenance/types/restore-defaults", restore);
    r.get("/maintenance/printers/{printer_id}", printer);
    r.get("/maintenance/overview", overview);
    r.get("/maintenance/summary", summary);
    r.patch("/maintenance/printers/{printer_id}/hours", set_hours);
    r.post(
        "/maintenance/printers/{printer_id}/assign/{type_id}",
        assign,
    );
    r.patch("/maintenance/items/{item_id}", update_item);
    r.delete("/maintenance/items/{item_id}", remove);
    r.post("/maintenance/items/{item_id}/perform", perform);
    r.get("/maintenance/items/{item_id}/history", history);
}

#[derive(Clone, Copy, PartialEq)]
enum Hardware {
    All,
    Carbon,
    Steel,
    Rails,
}

use Hardware::*;

const DEFAULTS: &[(&str, &str, f64, &str, Hardware)] = &[
    (
        "Clean Carbon Rods",
        "Wipe carbon rods with a dry cloth",
        100.0,
        "Sparkles",
        Carbon,
    ),
    (
        "Lubricate Steel Rods",
        "Apply lubricant to steel rods for smooth motion",
        50.0,
        "Droplet",
        Steel,
    ),
    (
        "Clean Steel Rods",
        "Wipe steel rods with a dry cloth",
        100.0,
        "Sparkles",
        Steel,
    ),
    (
        "Lubricate Linear Rails",
        "Apply lubricant to linear rails for smooth motion",
        50.0,
        "Droplet",
        Rails,
    ),
    (
        "Clean Linear Rails",
        "Wipe linear rails with a dry cloth to remove dust and debris",
        100.0,
        "Sparkles",
        Rails,
    ),
    (
        "Clean Nozzle/Hotend",
        "Clean nozzle exterior and perform cold pull if needed",
        100.0,
        "Flame",
        All,
    ),
    (
        "Check Belt Tension",
        "Verify and adjust belt tension for X/Y axes",
        200.0,
        "Ruler",
        All,
    ),
    (
        "Clean Build Plate",
        "Deep clean build plate with IPA or soap",
        25.0,
        "Square",
        All,
    ),
    (
        "Check PTFE Tube",
        "Inspect PTFE tube for wear or discoloration",
        500.0,
        "Cable",
        All,
    ),
];

fn hardware(printer: &Value) -> Hardware {
    if printer["provider"] != "bambu" {
        return All;
    }
    match text(printer, "model")
        .trim()
        .to_ascii_uppercase()
        .replace([' ', '-'], "")
        .as_str()
    {
        "X1" | "X1C" | "X1E" | "P1P" | "P1S" | "C11" | "C12" | "C13" => Carbon,
        "P2S" | "X2D" | "N7" | "N6" => Steel,
        "A1" | "A1MINI" | "A2L" | "H2D" | "H2DPRO" | "H2C" | "H2S" | "N1" | "N2S" | "N9"
        | "A04" | "A11" | "A12" | "O1D" | "O1E" | "O2D" | "O1C" | "O1C2" | "O1S" => Rails,
        _ => All,
    }
}

// One writer owns discovery and assignment, including across simultaneous
// first requests. Retain historical rows for obsolete or duplicate system
// types, but only expose the oldest row for each current default.
async fn catalog(tx: &mut Tx, restore: bool) -> ApiResult<(Vec<Value>, usize)> {
    let mut existing = tx.list(TYPES).await?;
    existing.sort_by_key(|row| row["id"].as_i64());
    let mut seen = HashSet::new();
    let mut active = Vec::new();
    let mut restored = 0;
    for mut row in existing {
        if row["is_system"] == true {
            let name = text(&row, "name");
            if !DEFAULTS.iter().any(|d| d.0 == name) || !seen.insert(name.to_owned()) {
                continue;
            }
            if restore && row["is_deleted"] == true {
                row = tx
                    .update(TYPES, id(&row)?, json!({"is_deleted":false}))
                    .await?;
                restored += 1;
            }
        }
        if row["is_deleted"] != true {
            active.push(row);
        }
    }
    for &(name, desc, interval, icon, _) in DEFAULTS {
        if !seen.contains(name) {
            let data = json!({
                "name": name, "description": desc, "default_interval_hours": interval,
                "interval_type": "hours", "icon": icon, "is_system": true, "is_deleted": false
            });
            active.push(tx.insert(TYPES, data).await?);
        }
    }
    Ok((active, restored))
}

fn public_type(row: &Value) -> Value {
    fields(
        row,
        &[
            "id",
            "name",
            "description",
            "default_interval_hours",
            "interval_type",
            "icon",
            "wiki_url",
            "is_system",
            "created_at",
        ],
    )
}

fn public_item(row: &Value, kind: &Value) -> Value {
    let mut out = fields(
        row,
        &[
            "id",
            "printer_id",
            "maintenance_type_id",
            "custom_interval_hours",
            "enabled",
            "last_performed_at",
            "last_performed_hours",
            "created_at",
            "updated_at",
        ],
    );
    out["maintenance_type"] = public_type(kind);
    out
}

async fn types(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("maintenance:read")?;
    let mut tx = app.db.begin().await?;
    let (mut types, _) = catalog(&mut tx, false).await?;
    tx.commit().await?;
    types.sort_by(|a, b| {
        b["is_system"]
            .as_bool()
            .cmp(&a["is_system"].as_bool())
            .then_with(|| text(a, "name").cmp(text(b, "name")))
    });
    Ok(Json(Value::Array(types.iter().map(public_type).collect())))
}

async fn restore(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("maintenance:delete")?;
    let mut tx = app.db.begin().await?;
    let (_, restored) = catalog(&mut tx, true).await?;
    tx.commit().await?;
    Ok(Json(json!({"restored":restored})))
}

fn validate_interval(value: &Value) -> ApiResult<()> {
    if !value.is_null() && !matches!(value.as_str(), Some("days" | "hours")) {
        return Err(ApiError::invalid("Interval type must be hours or days"));
    }
    Ok(())
}

fn type_data(data: &Value, create: bool) -> ApiResult<Value> {
    validate_fields(
        data,
        &["name", "description", "icon", "wiki_url"],
        Value::is_string,
    )?;
    if (create || data.get("name").is_some()) && required(data, "name")?.chars().count() > 100 {
        return Err(ApiError::invalid("Name is too long"));
    }
    if data
        .get("default_interval_hours")
        .is_some_and(|v| v.as_f64().is_none_or(|n| n < 1.0))
    {
        return Err(ApiError::invalid("Default interval must be at least 1"));
    }
    validate_interval(&data["interval_type"])?;
    if data.get("interval_type") == Some(&Value::Null) {
        return Err(ApiError::invalid("Invalid interval type"));
    }
    Ok(fields(
        data,
        &[
            "name",
            "description",
            "default_interval_hours",
            "interval_type",
            "icon",
            "wiki_url",
        ],
    ))
}

async fn get_type(tx: &mut Tx, tid: i64) -> ApiResult<Value> {
    tx.one(TYPES, json!({"id":tid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Maintenance type not found"))
}

async fn create_type(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("maintenance:create")?;
    let data = type_data(&input, true)?;
    Ok(Json(public_type(&app.db.insert(TYPES, data).await?)))
}

async fn update_type(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("maintenance:update")?;
    let data = type_data(&input, false)?;
    let mut tx = app.db.begin().await?;
    let mut row = get_type(&mut tx, tid).await?;
    if data != json!({}) {
        row = tx.update(TYPES, tid, data).await?;
    }
    tx.commit().await?;
    Ok(Json(public_type(&row)))
}

async fn delete_type(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
) -> Reply {
    actor.require("maintenance:delete")?;
    let mut tx = app.db.begin().await?;
    let row = get_type(&mut tx, tid).await?;
    if row["is_system"] == true {
        tx.update(TYPES, tid, json!({"is_deleted":true})).await?;
    } else {
        tx.delete(TYPES, tid).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"status":"deleted"})))
}

async fn get_printer(tx: &mut Tx, pid: i64) -> ApiResult<Value> {
    tx.one("printers", json!({"id":pid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Printer not found"))
}

fn total_hours(p: &Value) -> f64 {
    number(p, "runtime_seconds") / 3600.0 + number(p, "print_hours_offset")
}

fn performed_at(value: &Value) -> ApiResult<Option<DateTime<Utc>>> {
    let Some(s) = value.as_str() else {
        return Ok(None);
    };
    let parsed = s.parse::<DateTime<Utc>>().or_else(|_| {
        NaiveDateTime::parse_from_str(&s.replace('T', " "), "%Y-%m-%d %H:%M:%S%.f")
            .map(|d| d.and_utc())
    });
    parsed
        .map(Some)
        .map_err(|_| ApiError::internal("Invalid maintenance timestamp"))
}

fn status(p: &Value, kind: &Value, item: &Value, at: Option<DateTime<Utc>>) -> ApiResult<Value> {
    let total = total_hours(p);
    let elapsed = total - number(item, "last_performed_hours");
    let interval = item["custom_interval_hours"]
        .as_f64()
        .filter(|n| *n != 0.0)
        .unwrap_or_else(|| number(kind, "default_interval_hours"));
    // The reset response reports the type's unit. Overviews apply the
    // printer's optional override and measure elapsed time from the reset.
    let unit = at
        .and_then(|_| item["custom_interval_type"].as_str())
        .or(kind["interval_type"].as_str())
        .unwrap_or("hours");
    let last = performed_at(&item["last_performed_at"])?;
    let days = (unit == "days").then(|| match (at, last) {
        (None, _) => 0.0,
        (Some(_), None) => interval + 1.0,
        (Some(at), Some(t)) => (at - t).as_seconds_f64() / 86400.0,
    });
    let remaining = interval - days.unwrap_or(elapsed);
    Ok(json!({
        "id": item["id"], "printer_id": p["id"], "printer_name": p["name"],
        "printer_model": p["model"], "printer_provider": p["provider"],
        "maintenance_type_id": kind["id"], "maintenance_type_name": kind["name"],
        "maintenance_type_icon": kind["icon"], "maintenance_type_wiki_url": kind["wiki_url"],
        "enabled": item["enabled"], "interval_hours": interval, "interval_type": unit,
        "current_hours": total, "hours_since_maintenance": elapsed,
        "hours_until_due": if days.is_some() {0.0} else {remaining},
        "days_since_maintenance": days, "days_until_due": days.map(|_| remaining),
        "is_due": at.is_some() && remaining <= 0.0,
        "is_warning": at.is_some() && remaining > 0.0 && remaining <= interval * 0.1,
        "last_performed_at": last
    }))
}

async fn new_item(tx: &mut Tx, pid: i64, tid: i64) -> ApiResult<Value> {
    tx.insert(
        ITEMS,
        json!({
            "printer_id":pid, "maintenance_type_id":tid,
            "enabled":true, "last_performed_hours":0.0
        }),
    )
    .await
}

async fn for_printer(tx: &mut Tx, p: &Value, types: &[Value]) -> ApiResult<Value> {
    let pid = id(p)?;
    let hardware = hardware(p);
    let mut assigned = HashMap::new();
    for row in tx.find(ITEMS, json!({"printer_id":pid})).await? {
        if let Some(tid) = row["maintenance_type_id"].as_i64() {
            assigned.insert(tid, row);
        }
    }
    let at = Utc::now();
    let mut items = Vec::new();
    let mut due = 0;
    let mut warning = 0;
    for kind in types {
        let tid = id(kind)?;
        let system = kind["is_system"] == true;
        if system
            && let Some(def) = DEFAULTS.iter().find(|def| kind["name"] == def.0)
            && def.4 != All
            && def.4 != hardware
        {
            continue;
        }
        let item = match assigned.remove(&tid) {
            Some(item) => item,
            None if system => new_item(tx, pid, tid).await?,
            None => continue,
        };
        let row = status(p, kind, &item, Some(at))?;
        if row["enabled"] == true {
            due += i64::from(row["is_due"] == true);
            warning += i64::from(row["is_warning"] == true);
        }
        items.push(row);
    }
    Ok(
        json!({"printer_id":pid,"printer_name":p["name"],"printer_model":p["model"],"printer_provider":p["provider"],
        "total_print_hours":total_hours(p),"maintenance_items":items,"due_count":due,"warning_count":warning}),
    )
}

async fn one_overview(app: &App, pid: i64) -> ApiResult<Value> {
    let mut tx = app.db.begin().await?;
    let p = get_printer(&mut tx, pid).await?;
    let (types, _) = catalog(&mut tx, false).await?;
    let out = for_printer(&mut tx, &p, &types).await?;
    tx.commit().await?;
    Ok(out)
}

async fn printer(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    actor.require("maintenance:read")?;
    actor.printer(pid)?;
    Ok(Json(one_overview(&app, pid).await?))
}

async fn overviews(app: &App, actor: &Actor) -> ApiResult<Vec<Value>> {
    actor.require("maintenance:read")?;
    let mut tx = app.db.begin().await?;
    let (types, _) = catalog(&mut tx, false).await?;
    let mut out = Vec::new();
    for p in tx.find("printers", json!({"is_active":true})).await? {
        if actor.printer(id(&p)?).is_ok() {
            out.push(for_printer(&mut tx, &p, &types).await?);
        }
    }
    tx.commit().await?;
    Ok(out)
}

async fn overview(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    Ok(Json(Value::Array(overviews(&app, &actor).await?)))
}

async fn summary(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    let mut issues = Vec::new();
    let mut total_due = 0;
    let mut total_warning = 0;
    for row in overviews(&app, &actor).await? {
        let due = row["due_count"].as_i64().unwrap_or_default();
        let warning = row["warning_count"].as_i64().unwrap_or_default();
        total_due += due;
        total_warning += warning;
        if due > 0 || warning > 0 {
            issues.push(fields(
                &row,
                &["printer_id", "printer_name", "due_count", "warning_count"],
            ));
        }
    }
    Ok(Json(
        json!({"total_due":total_due,"total_warning":total_warning,"printers_with_issues":issues}),
    ))
}

fn printer_id(item: &Value) -> ApiResult<i64> {
    item["printer_id"]
        .as_i64()
        .ok_or_else(|| ApiError::internal("Missing printer ID"))
}

async fn get_item(tx: &mut Tx, actor: &Actor, iid: i64) -> ApiResult<(Value, Value)> {
    let item = tx
        .one(ITEMS, json!({"id":iid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Maintenance item not found"))?;
    actor.printer(printer_id(&item)?)?;
    let tid = item["maintenance_type_id"]
        .as_i64()
        .ok_or_else(|| ApiError::internal("Missing maintenance type"))?;
    let kind = get_type(tx, tid).await?;
    Ok((item, kind))
}

async fn assign(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, tid)): Path<(i64, i64)>,
) -> Reply {
    actor.require("maintenance:create")?;
    actor.printer(pid)?;
    let mut tx = app.db.begin().await?;
    get_printer(&mut tx, pid).await?;
    let kind = get_type(&mut tx, tid).await?;
    if tx
        .one(ITEMS, json!({"printer_id":pid,"maintenance_type_id":tid}))
        .await?
        .is_some()
    {
        return Err(ApiError::bad(
            "Maintenance type already assigned to this printer",
        ));
    }
    let item = new_item(&mut tx, pid, tid).await?;
    tx.commit().await?;
    Ok(Json(public_item(&item, &kind)))
}

async fn update_item(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(iid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("maintenance:update")?;
    validate_interval(&input["custom_interval_type"])?;
    validate_fields(&input, &["custom_interval_hours"], Value::is_number)?;
    if input.get("enabled").is_some_and(|v| !v.is_boolean()) {
        return Err(ApiError::invalid("Invalid enabled"));
    }
    let data = fields(
        &input,
        &["custom_interval_hours", "custom_interval_type", "enabled"],
    );
    let mut tx = app.db.begin().await?;
    let (mut item, kind) = get_item(&mut tx, &actor, iid).await?;
    if data != json!({}) {
        item = tx.update(ITEMS, iid, data).await?;
    }
    tx.commit().await?;
    Ok(Json(public_item(&item, &kind)))
}

async fn remove(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(iid): Path<i64>,
) -> Reply {
    actor.require("maintenance:delete")?;
    let mut tx = app.db.begin().await?;
    let (_, kind) = get_item(&mut tx, &actor, iid).await?;
    if kind["is_system"] == true {
        return Err(ApiError::bad("Cannot remove system maintenance types"));
    }
    tx.delete(ITEMS, iid).await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"removed"})))
}

async fn perform(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(iid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("maintenance:update")?;
    validate_fields(&input, &["notes"], Value::is_string)?;
    let mut tx = app.db.begin().await?;
    let (item, kind) = get_item(&mut tx, &actor, iid).await?;
    let pid = printer_id(&item)?;
    let p = get_printer(&mut tx, pid).await?;
    let hours = total_hours(&p);
    let at = now();
    tx.insert(
        HISTORY,
        json!({
            "printer_maintenance_id":iid, "hours_at_maintenance":hours,
            "notes":input["notes"], "performed_at":at
        }),
    )
    .await?;
    let item = tx
        .update(
            ITEMS,
            iid,
            json!({"last_performed_at":at,"last_performed_hours":hours}),
        )
        .await?;
    let result = status(&p, &kind, &item, None)?;
    tx.commit().await?;
    let event = json!({
        "type":"maintenance_reset", "printer_id":pid,
        "printer_name":p["name"], "maintenance_type":kind["name"]
    });
    if let Err(e) = app.publish(event).await {
        tracing::warn!(printer_id=pid,error=%e,"Unable to publish maintenance reset");
    }
    Ok(Json(result))
}

async fn history(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(iid): Path<i64>,
) -> Reply {
    actor.require("maintenance:read")?;
    let Some(item) = app.db.one(ITEMS, json!({"id":iid})).await? else {
        return Ok(Json(json!([])));
    };
    actor.printer(printer_id(&item)?)?;
    let mut rows = app
        .db
        .find(HISTORY, json!({"printer_maintenance_id":iid}))
        .await?;
    rows.sort_by(|a, b| {
        text(b, "performed_at")
            .cmp(text(a, "performed_at"))
            .then_with(|| b["id"].as_i64().cmp(&a["id"].as_i64()))
    });
    Ok(Json(Value::Array(rows)))
}

#[derive(Deserialize)]
struct Hours {
    total_hours: f64,
}

async fn set_hours(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(Hours { total_hours }): Query<Hours>,
) -> Reply {
    actor.require("maintenance:update")?;
    actor.printer(pid)?;
    if !total_hours.is_finite() {
        return Err(ApiError::invalid("Invalid total hours"));
    }
    let mut tx = app.db.begin().await?;
    let p = get_printer(&mut tx, pid).await?;
    let runtime = number(&p, "runtime_seconds") / 3600.0;
    let offset = (total_hours - runtime).max(0.0);
    tx.update("printers", pid, json!({"print_hours_offset":offset}))
        .await?;
    tx.commit().await?;
    if let Err(e) = notify_due(&app, pid).await {
        tracing::warn!(printer_id=pid,error=%e,"Unable to publish maintenance notification");
    }
    Ok(Json(
        json!({"printer_id":pid,"total_hours":total_hours,"runtime_hours":runtime,"offset_hours":offset}),
    ))
}

async fn notify_due(app: &App, pid: i64) -> ApiResult<()> {
    let overview = one_overview(app, pid).await?;
    let items: Vec<_> = overview["maintenance_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| {
            item["enabled"] == true && (item["is_due"] == true || item["is_warning"] == true)
        })
        .map(|item| {
            json!({
                "name":item["maintenance_type_name"],
                "is_due":item["is_due"], "is_warning":item["is_warning"]
            })
        })
        .collect();
    if !items.is_empty() {
        app.publish(json!({
            "type":"maintenance_due", "printer_id":pid,
            "printer_name":overview["printer_name"], "items":items
        }))
        .await?;
    }
    Ok(())
}
