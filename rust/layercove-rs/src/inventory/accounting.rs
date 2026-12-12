use super::*;
use assignments::{Slot, active, tray};
const HISTORY: &str = "spool_usage_history";

pub(super) fn routes(r: &mut Router) {
    r.get("/inventory/spools/{spool_id}/usage", history);
    r.delete("/inventory/spools/{spool_id}/usage", clear);
    r.get("/inventory/usage", all);
    r.post("/inventory/sync-ams-weights", sync);
}

#[derive(Deserialize)]
struct Filter {
    limit: Option<usize>,
    printer_id: Option<i64>,
}

async fn usage(app: &App, actor: &Actor, filter: Value, limit: usize) -> Response {
    let mut tx = app.db.read().await?;
    let mut query = tx.select(HISTORY, &filter)?;
    if let Some(ids) = &actor.printer_ids {
        query.in_ids("printer_id", ids)?;
    }
    query.order("created_at", true)?;
    query.page(limit.min(1000), 0);
    let mut rows = query.rows(&mut tx).await?;
    for row in &mut rows {
        if let Some(obj) = row.as_object_mut() {
            obj.remove("archive_id");
        }
    }
    Ok(Json(Value::Array(rows)))
}

async fn history(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
    Query(q): Query<Filter>,
) -> Response {
    actor.require(READ)?;
    app.db.get("spool", sid).await?;
    usage(&app, &actor, json!({"spool_id":sid}), q.limit.unwrap_or(50)).await
}
async fn all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Filter>,
) -> Response {
    actor.require(READ)?;
    let mut filter = json!({});
    if let Some(pid) = q.printer_id {
        actor.printer(pid)?;
        filter["printer_id"] = json!(pid);
    }
    usage(&app, &actor, filter, q.limit.unwrap_or(100)).await
}
async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
) -> Response {
    actor.require(UPDATE)?;
    let mut tx = app.db.begin().await?;
    if let Some(ids) = actor.printer_ids {
        for pid in ids {
            tx.delete_where(HISTORY, json!({"spool_id":sid,"printer_id":pid}))
                .await?;
        }
    } else {
        tx.delete_where(HISTORY, json!({"spool_id":sid})).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"status":"cleared"})))
}

pub(super) fn remaining_used(tray: &Value, label: f64, manual: bool) -> Option<f64> {
    let remain = number(&tray["remain"]).and_then(|n| i32::try_from(n).ok())?;
    if !(0..=100).contains(&remain) || (!manual && remain == 0) {
        return None;
    }
    Some(
        ((if label == 0. { 1000. } else { label }) * f64::from(100 - remain) / 10.)
            .round_ties_even()
            / 10.,
    )
}
pub(super) fn weight_update(spool: &Value, tray: &Value, manual: bool) -> Option<f64> {
    if spool["weight_locked"] == true {
        return None;
    }
    let used = remaining_used(
        tray,
        spool["label_weight"].as_f64().unwrap_or(1000.),
        manual,
    )?;
    let old = spool["weight_used"].as_f64().unwrap_or_default();
    if manual {
        (used != (old * 10.).round_ties_even() / 10.).then_some(used)
    } else {
        (used > old + 1.).then_some(used)
    }
}

async fn sync(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require(UPDATE)?;
    let mut states = HashMap::new();
    for row in app.db.list("spool_assignment").await? {
        if !accessible(&actor, &row) {
            continue;
        }
        let pid = Slot::read(&row)?.printer_id;
        if let std::collections::hash_map::Entry::Vacant(e) = states.entry(pid) {
            e.insert(app.status(pid).await?);
        }
    }
    let mut synced = 0;
    let mut skipped = 0;
    let mut tx = app.db.begin().await?;
    for a in tx.list("spool_assignment").await? {
        if !accessible(&actor, &a) {
            continue;
        }
        let slot = Slot::read(&a)?;
        let sid = a["spool_id"].as_i64().ok_or_else(|| invalid("spool_id"))?;
        if let Some(status) = states.get(&slot.printer_id)
            && status["connected"] == true
            && !active(status)
            && let Some(live) = tray(status, slot)
            && let Some(used) = weight_update(&spool(&mut tx, sid).await?, live, true)
        {
            tx.update("spool", sid, json!({"weight_used":used})).await?;
            synced += 1;
        } else {
            skipped += 1;
        }
    }
    tx.commit().await?;
    if synced > 0 {
        changed(&app).await?;
    }
    Ok(Json(json!({"synced":synced,"skipped":skipped})))
}

fn metadata<'a>(archive: &'a Value, key: &str) -> &'a Value {
    archive
        .get(key)
        .filter(|v| !v.is_null())
        .unwrap_or(&archive["extra_data"][key])
}

fn global_slot(ams: i64, tray: i64) -> Option<i64> {
    match (ams, tray) {
        (0..=3, 0..=3) => Some(ams * 4 + tray),
        (128..=135, 0) => Some(ams),
        (255, 0..=1) => Some(254 + tray),
        _ => None,
    }
}

fn color<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    text(v, key)
        .trim_start_matches('#')
        .get(..6)
        .filter(|s| valid_hex(s))
}

/// Deduct the completed run inside the queue's serialized terminal transition.
/// The caller controls once-per-run delivery. Reprints may share an archive ID.
///
/// # Errors
/// Returns a storage or metadata error so the transition can be rolled back.
pub async fn record_usage(tx: &mut Tx, printer_id: i64, archive: &Value) -> ApiResult<()> {
    if tx
        .setting("spoolman_enabled")
        .await?
        .is_some_and(|s| s.eq_ignore_ascii_case("true"))
    {
        return Ok(());
    }
    let mut assigned = std::collections::BTreeMap::new();
    for a in tx
        .find("spool_assignment", json!({"printer_id":printer_id}))
        .await?
    {
        let slot = Slot::read(&a)?;
        if let Some(global) = global_slot(slot.ams_id, slot.tray_id)
            && let Some(sid) = a["spool_id"].as_i64()
        {
            assigned.insert(global, (slot, spool(tx, sid).await?));
        }
    }
    if assigned.is_empty() {
        return Ok(());
    }
    let status = archive["status"].as_str().unwrap_or("completed");
    let scale = if matches!(status, "completed" | "success" | "finished") {
        1.
    } else {
        metadata(archive, "last_progress")
            .as_f64()
            .or_else(|| metadata(archive, "progress").as_f64())
            .unwrap_or_default()
            .clamp(0., 100.)
            / 100.
    };
    if scale <= 0. {
        return Ok(());
    }
    let total = archive["filament_used_grams"].as_f64().unwrap_or_default();
    let fallback = json!([{"slot_id":1,"used_g":total,"color":archive["filament_color"]}]);
    let slots = metadata(archive, "filament_slots")
        .as_array()
        .filter(|v| !v.is_empty())
        .or_else(|| fallback.as_array())
        .ok_or_else(|| invalid("filament_slots"))?;
    let raw = metadata(archive, "ams_mapping");
    let parsed;
    let mapping = if let Some(s) = raw.as_str() {
        parsed = serde_json::from_str::<Value>(s).unwrap_or_default();
        &parsed
    } else {
        raw
    };
    let default_price = tx
        .setting("default_filament_cost")
        .await?
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.)
        .unwrap_or_default();
    let mut records = Vec::new();
    let mut tracked = 0.;
    let mut cost = 0.;
    let mut actual_colors = Vec::new();
    for entry in slots {
        let Some(slot_id) = number(&entry["slot_id"]).filter(|id| *id > 0) else {
            continue;
        };
        let grams = entry["used_g"].as_f64().unwrap_or_default() * scale;
        if grams <= 0. || !grams.is_finite() {
            continue;
        }
        let index = slot_id - 1;
        let mapped = usize::try_from(index)
            .ok()
            .and_then(|i| mapping.get(i))
            .and_then(number)
            .filter(|n| *n >= 0);
        // Never redirect explicitly mapped, untracked material to another spool.
        let global = mapped
            .or_else(|| {
                let hex = color(entry, "color")?;
                assigned.iter().find_map(|(&k, (_, row))| {
                    color(row, "rgba")
                        .is_some_and(|s| s.eq_ignore_ascii_case(hex))
                        .then_some(k)
                })
            })
            .or_else(|| {
                (slots.len() == 1 && assigned.len() == 1)
                    .then(|| assigned.keys().next().copied())
                    .flatten()
            })
            .unwrap_or(index);
        let Some((slot, row)) = assigned.get(&global) else {
            continue;
        };
        let sid = id(row)?;
        let price = row["cost_per_kg"].as_f64().unwrap_or(default_price);
        let amount = if price > 0. {
            Some(filaments::rounded_cost(grams, price)?)
        } else {
            None
        };
        let label = row["label_weight"]
            .as_f64()
            .filter(|n| *n > 0.)
            .unwrap_or(1000.);
        let percent = (grams / label * 100.).round_ties_even();
        if percent > f64::from(i32::MAX) {
            return Err(invalid("percent_used"));
        }
        let percent = percent as i32;
        let used = (grams * 10.).round_ties_even() / 10.;
        let previous = spool(tx, sid).await?["weight_used"]
            .as_f64()
            .unwrap_or_default();
        tx.update(
            "spool",
            sid,
            json!({"weight_used":previous+grams,"last_used":now()}),
        )
        .await?;
        tx.insert(HISTORY,json!({"spool_id":sid,"printer_id":printer_id,"archive_id":archive["id"],"print_name":archive["print_name"].as_str().or(archive["filename"].as_str()),"status":status,"percent_used":percent,"weight_used":used,"cost":amount})).await?;
        let hex = color(row, "rgba").map(|s| format!("#{}", s.to_uppercase()));
        if let Some(ref hex) = hex
            && !actual_colors.contains(hex)
        {
            actual_colors.push(hex.clone());
        }
        records.push(json!({"spool_id":sid,"weight_used":used,"percent_used":percent,"ams_id":slot.ams_id,"tray_id":slot.tray_id,"material":row["material"],"cost":amount,"slot_id":slot_id,"color":hex}));
        cost += amount.unwrap_or_default();
        tracked += grams;
    }
    if records.is_empty() {
        return Ok(());
    }
    if let Some(aid) = archive["id"].as_i64()
        && tx
            .one("print_log_entries", json!({"archive_id":aid}))
            .await?
            .is_none()
    {
        cost += (total * scale - tracked).max(0.) / 1000. * default_price;
        let mut changes = json!({});
        if cost > 0. {
            changes["cost"] = json!((cost * 100.).round_ties_even() / 100.);
        }
        if slots.len() == records.len() && !actual_colors.is_empty() {
            changes["filament_color"] = json!(actual_colors.join(","));
        }
        if changes != json!({}) {
            tx.update("print_archives", aid, changes).await?;
        }
    }
    tx.insert(
        "app_events",
        json!({"event":{"type":"spool_usage_logged","printer_id":printer_id,"usage":records}}),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn restricted_history_filters_before_limiting() {
        let s = crate::testing::Server::start().await;
        let spool = s
            .app
            .db
            .insert("spool", json!({"material":"PLA"}))
            .await
            .unwrap();
        let mut ids = Vec::new();
        for name in ["Visible", "Hidden"] {
            let pid = id(&s
                .app
                .db
                .insert("printers", json!({"name":name,"provider":"bambu"}))
                .await
                .unwrap())
            .unwrap();
            ids.push(pid);
            s.app.db.insert(HISTORY,json!({"printer_id":pid,"spool_id":spool["id"],"print_name":name,"weight_used":1,"percent_used":1,"status":"completed"})).await.unwrap();
        }
        let mut actor = Actor {
            user_id: None,
            username: None,
            api_key_id: None,
            printer_ids: Some(vec![ids[0]]),
            is_admin: false,
            auth_enabled: true,
            permissions: HashSet::new(),
        };
        assert_eq!(
            usage(&s.app, &actor, json!({}), 1).await.unwrap().0[0]["print_name"],
            "Visible"
        );
        actor.printer_ids = Some(vec![]);
        assert_eq!(
            usage(&s.app, &actor, json!({}), 1).await.unwrap().0,
            json!([])
        );
    }
}
