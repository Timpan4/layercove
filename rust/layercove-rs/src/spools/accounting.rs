//! Capture physical spool identity at print start. Claim each snapshot once
//! before sending non-idempotent /use requests to the external accounting owner.
use super::*;
use remote::{remote_id, tag_of};
use reqwest::Method;
use slots::Slot;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const ACTIVE: &str = "active_print_spoolman";
pub(super) fn global(ams: i64, tray: i64) -> Option<i64> {
    match (ams, tray) {
        (0..=7, 0..=3) => Some(4 * ams + tray),
        (128..=191, 0) => Some(ams),
        (255, 0..=1) => Some(254 + tray),
        _ => None,
    }
}
fn slot(pid: i64, gid: i64) -> Slot {
    let (ams_id, tray_id) = match gid {
        254..=255 => (255, gid - 254),
        128..=191 => (gid, 0),
        _ => (gid / 4, gid % 4),
    };
    Slot {
        printer_id: pid,
        ams_id,
        tray_id,
    }
}
fn key(s: Slot) -> String {
    format!("{}-{}", s.ams_id, s.tray_id)
}
fn trays(status: &Value) -> BTreeMap<i64, &Value> {
    let mut result = BTreeMap::new();
    for unit in slots::units(status) {
        let Some(ams) = integer(&unit["id"]) else {
            continue;
        };
        for tray in list(&unit["tray"]) {
            if let Some(gid) = integer(&tray["id"]).and_then(|t| global(ams, t)) {
                result.insert(gid, tray);
            }
        }
    }
    for t in list(&status["vt_tray"]) {
        if let Some(gid @ 254..=255) = integer(&t["id"])
            && nonempty(string(&t["tray_type"])).is_some()
        {
            result.insert(gid, t);
        }
    }
    result
}
fn array_value(v: &Value) -> Value {
    if v.is_array() {
        return v.clone();
    }
    serde_json::from_str::<Value>(string(v))
        .ok()
        .filter(Value::is_array)
        .unwrap_or_default()
}
async fn assignments(app: &App, pid: i64) -> ApiResult<HashMap<i64, i64>> {
    let mut out = HashMap::new();
    for row in app.db.find(SLOTS, json!({"printer_id":pid})).await? {
        let slot = Slot::parse(&row)?;
        if let Some(g) = global(slot.ams_id, slot.tray_id) {
            out.insert(g, input_id(&row["spoolman_spool_id"])?);
        }
    }
    Ok(out)
}

pub async fn print_started(
    app: &App,
    printer_id: i64,
    archive_id: i64,
    status: &Value,
    mapping: Option<&Value>,
) -> ApiResult<()> {
    if !enabled(app, "spoolman_enabled").await? {
        return Ok(());
    }
    let printer = app.db.get("printers", printer_id).await?;
    let archive = app.db.get("print_archives", archive_id).await?;
    let item = app
        .db
        .one(
            "print_queue",
            json!({"printer_id":printer_id,"archive_id":archive_id,"status":"printing"}),
        )
        .await?
        .unwrap_or_default();
    let mut total = number(&archive["filament_used_grams"]).unwrap_or(0.);
    let filter = json!({"printer_id":printer_id,"archive_id":archive_id});
    let mut snapshot = json!({"provider":printer["provider"],"ams_trays":{},"slot_to_tray":null,
        "layer_usage":null,"filament_properties":null,"tray_remain_start":null,"spoolman_spool_id":null});
    if printer["provider"] == "moonraker" {
        let config = app
            .db
            .one(
                "moonraker_printer_configs",
                json!({"printer_id":printer_id}),
            )
            .await?
            .unwrap_or_default();
        if config["spoolman_accounting_owner"] != "layercove"
            || config["spoolman_spool_id"].is_null()
        {
            return Ok(());
        }
        if total <= 0.
            && let Some(lid) = integer(&item["library_file_id"])
        {
            let file = app.db.get("library_files", lid).await?;
            total = number(&file["file_metadata"]["filament_used_grams"]).unwrap_or(0.);
        }
        if total <= 0. {
            return Ok(());
        }
        snapshot["spoolman_spool_id"] = config["spoolman_spool_id"].clone();
        snapshot["filament_usage"] = json!([{"slot_id":1,"used_g":total}]);
    } else {
        let assigned = assignments(app, printer_id).await?;
        let mut remain = json!({});
        for (gid, t) in trays(status) {
            let mut identity = fields(t, &["tray_uuid", "tag_uid", "tray_type"]);
            identity["spool_id"] = json!(assigned.get(&gid));
            snapshot["ams_trays"][gid.to_string()] = identity;
            if let Some(pct) = slots::percent(t) {
                remain[key(slot(printer_id, gid))] = json!({"remain":pct,"tray_uuid":t["tray_uuid"],"tag_uid":t["tag_uid"],"spool_id":assigned.get(&gid),"active":integer(&status["tray_now"])==Some(gid)});
            }
        }
        let extra = &archive["extra_data"];
        let plate = &item["plate_id"];
        let slice = crate::queue::source::inspect(app, &archive, plate).await?;
        let mut usage = Vec::new();
        let filaments = if slice.filaments.is_empty() {
            list(&extra["filament_slots"])
        } else {
            &slice.filaments
        };
        for f in filaments {
            if let (Some(slot), Some(grams)) = (
                integer(&f["slot_id"]).filter(|n| *n > 0),
                number(&f["used_grams"])
                    .or_else(|| number(&f["used_g"]))
                    .filter(|n| *n > 0.),
            ) {
                usage.push(json!({"slot_id":slot,"used_g":grams,"type":f["type"]}));
            }
        }
        if usage.is_empty() && total > 0. && !slice.missing_plate {
            usage.push(json!({"slot_id":1,"used_g":total,"type":archive["filament_type"]}));
        }
        if usage.is_empty() && remain == json!({}) {
            return Ok(());
        }
        let map = [
            mapping,
            Some(&item["ams_mapping"]),
            Some(&extra["ams_mapping"]),
        ];
        snapshot["slot_to_tray"] = map
            .into_iter()
            .flatten()
            .map(array_value)
            .find(|v| !list(v).is_empty())
            .unwrap_or_default();
        if !usage.is_empty() {
            snapshot["filament_usage"] = Value::Array(usage);
        }
        if remain != json!({}) {
            snapshot["tray_remain_start"] = remain;
        }
        if let Some(path) = slice.path
            && let Some((layers, properties)) = super::layers::inspect(path, integer(plate)).await?
        {
            snapshot["layer_usage"] = layers;
            snapshot["filament_properties"] = properties;
        }
    }
    let mut tx = app.db.begin().await?;
    // A repeated start callback must not replace the original tray identities.
    if tx.one(ACTIVE, filter.clone()).await?.is_none() {
        tx.upsert(ACTIVE, filter, snapshot).await?;
        let history = active_tray(status)
            .map(|tray| vec![(tray, 0)])
            .unwrap_or_default();
        tx.set_setting(
            &format!("_spools:history:{printer_id}"),
            &json!({"archive":archive_id,"tray_change_log":history}).to_string(),
        )
        .await?;
    }
    tx.commit().await
}

fn active_tray(status: &Value) -> Option<i64> {
    // 255 is the printer's unloaded sentinel.
    integer(&status["tray_now"]).filter(|n| matches!(n,0..=31|128..=191|254))
}

/// Persist only actual changes. Reading full snapshots here would repeatedly
/// deserialize the entire per-layer map for every active print.
pub(super) async fn observe(app: &App) -> ApiResult<()> {
    if !enabled(app, "spoolman_enabled").await? {
        return Ok(());
    }
    for job in app
        .db
        .find("print_queue", json!({"status":"printing"}))
        .await?
    {
        let (Some(pid), Some(aid)) = (integer(&job["printer_id"]), integer(&job["archive_id"]))
        else {
            continue;
        };
        let status = app.status(pid).await?;
        let Some(gid) = active_tray(&status) else {
            continue;
        };
        let key = format!("_spools:history:{pid}");
        let Some(raw) = app.db.setting(&key).await? else {
            continue;
        };
        let mut history: Value = serde_json::from_str(&raw)?;
        if history["archive"] != aid {
            continue;
        }
        let Some(log) = history["tray_change_log"].as_array_mut() else {
            continue;
        };
        if log.last().is_some_and(|last| last[0] == gid) || log.len() >= 4096 {
            continue;
        }
        let layer = if log.is_empty() {
            0
        } else {
            integer(&status["layer_num"]).unwrap_or(0)
        };
        if log
            .last()
            .is_some_and(|last| integer(&last[1]).is_some_and(|l| l > layer))
        {
            continue;
        }
        log.push(json!([gid, layer]));
        app.db
            .update_where(
                "settings",
                json!({"key":key,"value":raw}),
                json!({"value":history.to_string()}),
            )
            .await?;
    }
    Ok(())
}

fn global_for(snapshot: &Value, slot_id: i64) -> Option<i64> {
    let idx = usize::try_from(slot_id.checked_sub(1)?).ok()?;
    let mapped = list(&snapshot["slot_to_tray"]).get(idx).and_then(integer);
    if let Some(g @ 0..=255) = mapped {
        return Some(g);
    }
    let mut ids: Vec<i64> = snapshot["ams_trays"]
        .as_object()?
        .keys()
        .filter_map(|s| s.parse().ok())
        .collect();
    ids.sort_unstable();
    if mapped == Some(-1) {
        let mut ext = ids.iter().copied().filter(|n| matches!(n, 254 | 255));
        if let Some(g) = ext.next()
            && ext.next().is_none()
        {
            return Some(g);
        }
    }
    ids.get(idx).copied().or_else(|| i64::try_from(idx).ok())
}

fn ratio(status: &Value, success: bool) -> f64 {
    if success {
        return 1.;
    }
    let layer = number(&status["layer_num"]).filter(|n| *n > 0.);
    let total = number(&status["total_layers"]).filter(|n| *n > 0.);
    if let (Some(current), Some(total)) = (layer, total) {
        return (current / total).clamp(0., 1.);
    }
    number(&status["progress"])
        .or_else(|| number(&status["last_progress"]))
        .unwrap_or_default()
        .clamp(0., 100.)
        / 100.
}
fn changes(status: &Value) -> Vec<(i64, i64)> {
    list(&status["tray_change_log"])
        .iter()
        .filter_map(|c| {
            let tray = integer(&c[0]).filter(|t| matches!(t,0..=31|128..=191|254|255))?;
            let layer = integer(&c[1]).filter(|l| *l >= 0)?;
            Some((tray, layer))
        })
        .collect()
}
fn segments(
    snapshot: &Value,
    status: &Value,
    success: bool,
    history: &[(i64, i64)],
) -> Vec<(i64, i64, f64)> {
    let usage = list(&snapshot["filament_usage"]);
    let mut result = Vec::new();
    let layer = integer(&status["layer_num"]).unwrap_or(0);
    let total_layers = number(&status["total_layers"])
        .filter(|n| *n > 0.)
        .or_else(|| number(&status["layer_num"]))
        .unwrap_or_default();
    let mut layers = BTreeMap::new();
    if let Some(m) = snapshot["layer_usage"].as_object() {
        for (k, v) in m {
            if let Ok(layer) = k.parse::<i64>() {
                layers.insert(layer, v);
            }
        }
    }
    for item in usage {
        let Some(sid) = integer(&item["slot_id"]).filter(|n| *n > 0) else {
            continue;
        };
        let Some(grams) = number(&item["used_g"]).filter(|g| *g > 0.) else {
            continue;
        };
        let props = &snapshot["filament_properties"][sid.to_string()];
        let density = number(&props["density"]).unwrap_or(1.24);
        let diameter = number(&props["diameter"]).unwrap_or(1.75);
        let cumulative = |at: i64| {
            let (_, row) = layers.range(..=at).next_back()?;
            let length = number(&row[(sid - 1).to_string()]).unwrap_or_default();
            Some(length * std::f64::consts::PI * (diameter / 2.).powi(2) * density / 1000.)
        };
        let charged = if !success
            && layer > 0
            && let Some(g) = cumulative(layer)
        {
            g.clamp(0., grams)
        } else {
            grams * ratio(status, success)
        };
        if success && usage.len() == 1 && history.len() > 1 {
            let mut remaining = charged;
            for (i, &(gid, start)) in history.iter().enumerate() {
                let part = if let Some(&(_, end)) = history.get(i + 1) {
                    if let Some(end_g) = cumulative(end) {
                        end_g - cumulative(start).unwrap_or(0.)
                    } else if total_layers > 0. {
                        charged * ((end - start) as f64) / total_layers
                    } else {
                        charged / history.len() as f64
                    }
                } else {
                    remaining
                };
                let part = part.clamp(0., remaining);
                remaining -= part;
                result.push((sid, gid, part));
            }
        } else if let Some(gid) = global_for(snapshot, sid) {
            result.push((sid, gid, charged));
        }
    }
    result
}

async fn consume(sm: &Spoolman, spool: i64, grams: f64) -> ApiResult<()> {
    let grams = (grams * 100.).round_ties_even() / 100.;
    if grams.is_finite() && grams > 0. {
        sm.call(
            Method::PUT,
            &format!("spool/{spool}/use"),
            json!({"use_weight":grams}),
        )
        .await?;
    }
    Ok(())
}

const META: &str = "app_metadata";
const PREFIX: &str = "spoolman.finish.";

// Move the snapshot and final observations together in the queue's terminal
// transaction. A later print can immediately reuse the same printer/archive.
pub(crate) async fn stage_finish(
    tx: &mut Tx,
    printer_id: i64,
    archive_id: i64,
    status: &Value,
    success: bool,
) -> ApiResult<Option<String>> {
    let filter = json!({"printer_id":printer_id,"archive_id":archive_id});
    let Some(snapshot) = tx.one(ACTIVE, filter).await? else {
        return Ok(None);
    };
    tx.delete(ACTIVE, id(&snapshot)?).await?;
    if !tx
        .setting("spoolman_enabled")
        .await?
        .is_some_and(|s| s.eq_ignore_ascii_case("true"))
        || (!success
            && tx
                .setting("spoolman_report_partial_usage")
                .await?
                .is_some_and(|s| s.eq_ignore_ascii_case("false")))
    {
        return Ok(None);
    }
    let mut final_status = fields(
        status,
        &[
            "progress",
            "last_progress",
            "layer_num",
            "total_layers",
            "tray_change_log",
            "ams",
            "vt_tray",
        ],
    );
    if changes(status).is_empty()
        && let Some(raw) = tx.setting(&format!("_spools:history:{printer_id}")).await?
        && let Ok(saved) = serde_json::from_str::<Value>(&raw)
        && saved["archive"] == archive_id
    {
        final_status["tray_change_log"] = saved["tray_change_log"].clone();
    }
    let key = format!("{PREFIX}{}", uuid::Uuid::new_v4());
    let job = json!({"snapshot":snapshot,"status":final_status,"success":success,
        "url":tx.setting("spoolman_url").await?,"finished_at":now()});
    tx.insert(META, json!({"key":key,"value":job.to_string()}))
        .await?;
    Ok(Some(key))
}

pub async fn print_finished(
    app: &App,
    printer_id: i64,
    archive_id: i64,
    status: &Value,
    success: bool,
) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let key = stage_finish(&mut tx, printer_id, archive_id, status, success).await?;
    tx.commit().await?;
    if let Some(key) = key {
        deliver(app, &key).await?;
    }
    Ok(())
}

pub(super) async fn resume(app: &App) -> ApiResult<()> {
    if !enabled(app, "spoolman_enabled").await? {
        return Ok(());
    }
    for row in app.db.list(META).await? {
        let key = string(&row["key"]);
        if key.starts_with(PREFIX)
            && let Err(e) = deliver(app, key).await
        {
            tracing::warn!(job=key,status=?e.status,"Spoolman accounting pending reconciliation");
        }
    }
    Ok(())
}

pub(crate) async fn deliver(app: &App, key: &str) -> ApiResult<()> {
    let Some(row) = app.db.one(META, json!({"key":key})).await? else {
        return Ok(());
    };
    let mut job: Value = serde_json::from_str(required(&row, "value")?)?;
    if let Some(debits) = job["debits"].as_object()
        && !debits.values().any(|d| d["state"] == "pending")
    {
        if debits.values().all(|d| d["state"] == "confirmed") {
            return finalize(app, key).await;
        }
        return Ok(());
    }
    if app.db.setting("spoolman_url").await?.as_deref() != job["url"].as_str() {
        return Err(ApiError::conflict("Accounting target changed"));
    }
    let sm = Spoolman::new(app).await?;
    if remote::clean_url(string(&job["url"]))?
        .as_str()
        .trim_end_matches('/')
        != sm.base
    {
        return Err(ApiError::conflict("Accounting target changed"));
    }
    if !job["debits"].is_object() {
        let prepared = prepare(&sm, &job).await?;
        let mut tx = app.db.begin().await?;
        if tx
            .update_where(
                META,
                fields(&row, &["key", "value"]),
                json!({"value":prepared.to_string()}),
            )
            .await?
            != 1
        {
            return Ok(());
        }
        tx.commit().await?;
        job = prepared;
    }
    let mut failure = None;
    for (spool, debit) in job["debits"]
        .as_object()
        .ok_or_else(|| ApiError::internal("Invalid debit batch"))?
    {
        if debit["state"] != "pending" {
            continue;
        }
        let id = positive(
            spool
                .parse()
                .map_err(|_| ApiError::internal("Invalid debit ID"))?,
        )?;
        let grams =
            number(&debit["grams"]).ok_or_else(|| ApiError::internal("Invalid debit amount"))?;
        // A crash from here until confirmation leaves an uncertain record.
        // Spoolman /use has no idempotency key. Never replay that request.
        if !transition(app, key, spool, "pending", "uncertain").await? {
            continue;
        }
        match consume(&sm, id, grams).await {
            Ok(()) => {
                transition(app, key, spool, "uncertain", "confirmed").await?;
            }
            Err(e) => failure = Some(e),
        }
    }
    if let Some(e) = failure {
        return Err(e);
    }
    finalize(app, key).await
}

async fn finalize(app: &App, key: &str) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    if let Some(current) = tx.one(META, json!({"key":key})).await? {
        let batch: Value = serde_json::from_str(required(&current, "value")?)?;
        if batch["debits"]
            .as_object()
            .is_some_and(|m| m.values().all(|d| d["state"] == "confirmed"))
        {
            if let Some(color) = batch["color"].as_str() {
                tx.update_where(
                    "print_archives",
                    json!({"id":batch["archive_id"]}),
                    json!({"filament_color":color}),
                )
                .await?;
            }
            tx.delete_where(META, json!({"key":key})).await?;
        }
    }
    tx.commit().await
}

async fn transition(app: &App, key: &str, spool: &str, from: &str, to: &str) -> ApiResult<bool> {
    let mut tx = app.db.begin().await?;
    let Some(row) = tx.one(META, json!({"key":key})).await? else {
        return Ok(false);
    };
    let mut job: Value = serde_json::from_str(required(&row, "value")?)?;
    if job["debits"][spool]["state"] != from {
        return Ok(false);
    }
    job["debits"][spool]["state"] = json!(to);
    tx.update_where(META, json!({"key":key}), json!({"value":job.to_string()}))
        .await?;
    tx.commit().await?;
    Ok(true)
}

async fn prepare(sm: &Spoolman, job: &Value) -> ApiResult<Value> {
    let snapshot = &job["snapshot"];
    let status = &job["status"];
    let success = job["success"] == true;
    let printer_id = input_id(&snapshot["printer_id"])?;
    let mut amounts = BTreeMap::<i64, f64>::new();
    let mut colors = BTreeMap::new();
    if snapshot["provider"] == "moonraker" {
        let grams: f64 = list(&snapshot["filament_usage"])
            .iter()
            .filter_map(|u| number(&u["used_g"]))
            .sum();
        let fraction = if success {
            1.
        } else {
            number(&status["progress"])
                .unwrap_or_default()
                .clamp(0., 100.)
                / 100.
        };
        amounts.insert(input_id(&snapshot["spoolman_spool_id"])?, grams * fraction);
    } else {
        let rows = sm.spools(false).await?;
        let by_id: HashMap<_, _> = rows
            .iter()
            .filter_map(|r| Some((remote_id(r).ok()?, r)))
            .collect();
        let mut tags = HashMap::new();
        for row in &rows {
            if let Some(tag) = nonempty(tag_of(row)) {
                tags.entry(tag.to_ascii_uppercase())
                    .and_modify(|id| *id = None) // Duplicate tags are ambiguous.
                    .or_insert(remote_id(row).ok());
            }
        }
        let resolve = |start: &Value| {
            integer(&start["spool_id"]).or_else(|| {
                let tag = integration::tag(start)?;
                tags.get(&tag.to_ascii_uppercase()).copied().flatten()
            })
        };
        let history = changes(status);
        let mut handled = BTreeSet::new();
        for (sid, gid, grams) in segments(snapshot, status, success, &history) {
            handled.insert(gid);
            if grams <= 0. {
                continue;
            }
            let t = &snapshot["ams_trays"][gid.to_string()];
            let Some(spool) = resolve(t) else {
                continue;
            };
            *amounts.entry(spool).or_default() += grams;
            if let Some(raw) = by_id.get(&spool)
                && let Some(hex) = string(&raw["filament"]["color_hex"])
                    .trim_start_matches('#')
                    .get(..6)
                    .filter(|s| remote::valid_hex(s))
            {
                colors
                    .entry(sid)
                    .or_insert_with(|| format!("#{}", hex.to_ascii_uppercase()));
            }
        }
        // Only supplement slots unaccounted for by the slicer, and never
        // interpret a different spool or a refill as consumption.
        if let Some(start) = snapshot["tray_remain_start"].as_object() {
            let mut used: BTreeSet<_> = history
                .into_iter()
                .map(|(gid, _)| key(slot(printer_id, gid)))
                .collect();
            for (key, t) in start {
                if t["active"] == true {
                    used.insert(key.clone());
                }
            }
            for gid in list(&snapshot["slot_to_tray"]).iter().filter_map(integer) {
                if gid == -1 {
                    used.extend(["255-0".to_owned(), "255-1".to_owned()]);
                } else if gid >= 0 {
                    used.insert(key(slot(printer_id, gid)));
                }
            }
            for (gid, t) in trays(status) {
                let k = key(slot(printer_id, gid));
                if handled.contains(&gid) || (!used.is_empty() && !used.contains(&k)) {
                    continue;
                }
                let Some(before) = start.get(&k) else {
                    continue;
                };
                let identity = &snapshot["ams_trays"][gid.to_string()];
                if ["tray_uuid", "tag_uid"].iter().any(|field| {
                    let old = string(&identity[*field]);
                    let new = string(&t[*field]);
                    !old.eq_ignore_ascii_case(new)
                }) {
                    continue;
                }
                let (Some(a), Some(b)) = (slots::percent(before), slots::percent(t)) else {
                    continue;
                };
                if a <= b {
                    continue;
                }
                let Some(spool) = resolve(identity) else {
                    continue;
                };
                if let Some(weight) = by_id
                    .get(&spool)
                    .and_then(|s| number(&s["filament"]["weight"]))
                    .filter(|n| *n > 0.)
                {
                    *amounts.entry(spool).or_default() += (a - b) * weight / 100.;
                }
            }
        }
    }
    let mut batch = json!({"printer_id":printer_id,"finished_at":job["finished_at"],"archive_id":snapshot["archive_id"],"url":job["url"],"debits":{}});
    for (spool, grams) in amounts {
        batch["debits"][spool.to_string()] = json!({"grams":grams,"state":"pending"});
    }
    if success && !colors.is_empty() && colors.len() == list(&snapshot["filament_usage"]).len() {
        let mut unique = Vec::new();
        for color in colors.into_values() {
            if !unique.contains(&color) {
                unique.push(color);
            }
        }
        let value = unique.join(",");
        if value.len() <= 200 {
            batch["color"] = json!(value);
        }
    }
    Ok(batch)
}
