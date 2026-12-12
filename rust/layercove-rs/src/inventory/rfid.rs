use super::*;
use assignments::{Slot, active, array, units};
use sha2::{Digest, Sha256};
use std::time::Duration;

fn tag(tray: &Value, key: &str) -> Option<String> {
    let s = spools::normalize_tag(text(tray, key), key == "tray_uuid");
    s.bytes().any(|b| b != b'0').then_some(s)
}
pub(super) fn valid(tray: &Value) -> bool {
    tag(tray, "tag_uid").is_some() || tag(tray, "tray_uuid").is_some()
}
pub(super) fn bambu(tray: &Value) -> bool {
    tag(tray, "tray_uuid").is_some()
        || (!text(tray, "tray_info_idx").is_empty() && tag(tray, "tag_uid").is_some())
}

fn filament(tray: &Value) -> (&str, Option<&str>) {
    let kind = text(tray, "tray_type");
    let full = text(tray, "tray_sub_brands");
    let (material, mut subtype) = match full.split_once(' ') {
        Some((base, variant)) if base.eq_ignore_ascii_case(kind) => (kind, Some(variant)),
        _ if !full.is_empty() && !full.eq_ignore_ascii_case(kind) => (full, None),
        _ => (kind, None),
    };
    if let Some((prefix, code)) = text(tray, "tray_id_name").split_once('-') {
        if code.starts_with('M') {
            subtype = Some(if prefix == "A05" {
                "Dual Color"
            } else {
                "Gradient"
            });
        } else if code.starts_with('T') {
            subtype = Some("Tri Color");
        }
    }
    (material, subtype)
}

pub(super) async fn spool_fields(tx: &mut Tx, tray: &Value) -> ApiResult<Value> {
    let (material, subtype) = filament(tray);
    let brand = text(tray, "tray_sub_brands");
    let code = text(tray, "tray_info_idx");
    let rgba = text(tray, "tray_color").trim_start_matches('#');
    let color = if rgba.len() == 8 && rgba.ends_with("00") {
        Some("Clear".to_owned())
    } else if let Some(hex) = rgba.get(..6) {
        let key = format!("#{hex}");
        tx.list("color_catalog")
            .await?
            .iter()
            .filter(|r| {
                text(r, "manufacturer").eq_ignore_ascii_case("Bambu Lab")
                    && text(r, "hex_color").eq_ignore_ascii_case(&key)
                    && (brand.is_empty() || text(r, "material").eq_ignore_ascii_case(brand))
            })
            .min_by_key(|r| r["id"].as_i64())
            .map(|r| text(r, "color_name").to_owned())
    } else {
        None
    };
    let name = color.or_else(|| {
        tray["tray_id_name"]
            .as_str()
            .filter(|s| !s.is_empty() && !s.contains('-'))
            .map(str::to_owned)
    });
    let core = tx
        .list("spool_catalog")
        .await?
        .iter()
        .filter(|r| text(r, "name").to_lowercase().starts_with("bambu lab"))
        .min_by_key(|r| r["id"].as_i64())
        .and_then(|r| r["weight"].as_i64())
        .unwrap_or(250);
    let weight = number(&tray["tray_weight"])
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| *n > 0)
        .unwrap_or(1000);
    let rgba = match rgba.len() {
        6 if valid_hex(rgba) => Some(format!("{rgba}FF")),
        8 if valid_hex(rgba) => Some(rgba.to_owned()),
        _ => None,
    };
    let preset_name =
        preset::builtin(code).or_else(|| (!code.is_empty() && !brand.is_empty()).then_some(brand));
    spools::payload(
        &json!({
            "material":material,"subtype":subtype,"color_name":name,"brand":"Bambu Lab","rgba":rgba,
            "label_weight":weight,"core_weight":core,"weight_used":accounting::remaining_used(tray,f64::from(weight),true).unwrap_or_default(),
            "slicer_filament":(!code.is_empty()).then_some(code),"slicer_filament_name":preset_name,
            "nozzle_temp_min":number(&tray["nozzle_temp_min"]).filter(|n|*n>0),"nozzle_temp_max":number(&tray["nozzle_temp_max"]).filter(|n|*n>0),
            "tag_uid":tag(tray,"tag_uid"),"tray_uuid":tag(tray,"tray_uuid"),"data_origin":"rfid_auto","tag_type":"bambulab"
        }),
        true,
    )
}

fn same_tag(row: &Value, tray: &Value) -> bool {
    ["tray_uuid", "tag_uid"]
        .iter()
        .any(|k| tag(tray, k).is_some_and(|s| text(row, k).eq_ignore_ascii_case(&s)))
}

async fn match_spool(tx: &mut Tx, live: &Value, auto: bool) -> ApiResult<Option<Value>> {
    let mut rows = tx.find("spool", json!({"archived_at":null})).await?;
    rows.sort_by_key(|r| r["id"].as_i64());
    for key in ["tray_uuid", "tag_uid"] {
        if let Some(wanted) = tag(live, key)
            && let Some(row) = rows
                .iter()
                .find(|r| text(r, key).eq_ignore_ascii_case(&wanted))
        {
            return Ok(Some(row.clone()));
        }
    }
    if let Some(uid) = tag(live, "tag_uid").filter(|s| s.len() >= 8) {
        let mut candidates = rows.iter().filter(|r| {
            tag(r, "tag_uid").is_some_and(|stored| {
                stored.len() >= 8
                    && (stored.ends_with(&uid)
                        || uid.ends_with(&stored)
                        || (uid.len() == 8 && stored[1..8] == uid[1..8]))
            })
        });
        if let Some(row) = candidates.next()
            && candidates.next().is_none()
        {
            return Ok(Some(row.clone()));
        }
    }
    let (kind, subtype) = filament(live);
    let color = text(live, "tray_color");
    let candidate = rows
        .iter()
        .filter(|r| {
            r["tag_uid"].is_null()
                && r["tray_uuid"].is_null()
                && !color.is_empty()
                && text(r, "material").eq_ignore_ascii_case(kind)
                && text(r, "rgba").eq_ignore_ascii_case(color)
                && (r["brand"].is_null() || text(r, "brand").to_lowercase().contains("bambu"))
                && (r["subtype"].is_null()
                    || subtype.is_some_and(|s| text(r, "subtype").eq_ignore_ascii_case(s)))
        })
        .min_by_key(|r| (r["subtype"].is_null(), r["id"].as_i64()));
    if let Some(row) = candidate {
        let mut changes = json!({"tag_uid":tag(live,"tag_uid"),"tray_uuid":tag(live,"tray_uuid"),"data_origin":"rfid_linked","tag_type":"bambulab"});
        let code = text(live, "tray_info_idx");
        if !code.is_empty() && text(row, "slicer_filament").is_empty() {
            changes["slicer_filament"] = json!(code);
            if text(row, "slicer_filament_name").is_empty() {
                changes["slicer_filament_name"] = json!(preset::builtin(code));
            }
        }
        return Ok(Some(tx.update("spool", id(row)?, changes).await?));
    }
    if !auto {
        return Ok(None);
    }
    let data = spool_fields(tx, live).await?;
    Ok(Some(tx.insert("spool", data).await?))
}

fn loaded(tray: &Value) -> bool {
    number(&tray["state"]) == Some(11)
        || (!matches!(number(&tray["state"]), Some(9 | 10))
            && !text(tray, "tray_type").trim().is_empty())
}

fn fingerprint(tray: &Value) -> Value {
    json!({"fingerprint_color":text(tray,"tray_color"),"fingerprint_type":text(tray,"tray_type")})
}

async fn reconcile(
    app: &App,
    slot: Slot,
    live: &Value,
    status: &Value,
    count: usize,
    auto: bool,
    digest: &str,
) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let assignment = tx.one("spool_assignment", json!(slot)).await?;
    let mut configure = None;
    let mut event = None;
    let mut assigned = false;
    if let Some(a) = assignment {
        let sid = a["spool_id"].as_i64().ok_or_else(|| invalid("spool_id"))?;
        let mut row = spool(&mut tx, sid).await?;
        let pending = assignments::pending_for(&a, tx.setting(&slot.key()).await?.as_deref());
        let tagged = tag(live, "tray_uuid").is_some();
        let same = tagged && same_tag(&row, live);
        let same_type = text(&a, "fingerprint_type").eq_ignore_ascii_case(text(live, "tray_type"));
        let same_color =
            text(&a, "fingerprint_color").eq_ignore_ascii_case(text(live, "tray_color"));
        let matches_spool = text(&row, "material").eq_ignore_ascii_case(text(live, "tray_type"))
            && text(&row, "rgba").eq_ignore_ascii_case(text(live, "tray_color"));
        let stale = if tagged {
            !same && !pending
        } else {
            !pending
                && !text(&a, "fingerprint_type").is_empty()
                && !matches_spool
                && (!same_type || !same_color)
        };
        if stale {
            tx.delete("spool_assignment", id(&a)?).await?;
            tx.delete_where("settings", json!({"key":slot.key()}))
                .await?;
            event = Some(slot.event("spool_assignment_changed"));
        } else {
            assigned = true;
            if pending && loaded(live) {
                // Consume the durable pending marker before sending a physical
                // command. An uncertain command result must not trigger retries.
                tx.delete_where("settings", json!({"key":slot.key()}))
                    .await?;
            }
            if loaded(live) && (!same_type || !same_color) {
                tx.update("spool_assignment", id(&a)?, fingerprint(live))
                    .await?;
            }
            if loaded(live) && row["archived_at"].is_null() {
                if let Some(used) = accounting::weight_update(&row, live, false) {
                    tx.update("spool", sid, json!({"weight_used":used})).await?;
                    event = Some(json!({"type":"inventory_changed"}));
                }
                if pending || bambu(live) {
                    row["k_profiles"] = Value::Array(
                        tx.find(
                            "spool_k_profile",
                            json!({"spool_id":sid,"printer_id":slot.printer_id}),
                        )
                        .await?,
                    );
                    if pending || needs_profile(slot, &row, status, live) {
                        configure = Some((row, a));
                    }
                }
            }
        }
    }
    if !assigned && loaded(live) && valid(live) && !text(live, "tray_type").is_empty() {
        let found = if bambu(live) {
            match_spool(&mut tx, live, auto).await?
        } else {
            None
        };
        if let Some(mut row) = found {
            let sid = id(&row)?;
            let assignment = slot.save(&mut tx, sid, Some(live), false).await?;
            preset::remember(
                &mut tx,
                slot,
                &row,
                text(live, "tray_info_idx"),
                text(live, "tray_sub_brands"),
            )
            .await?;
            let mut msg = slot.event("spool_auto_assigned");
            msg["spool_id"] = json!(sid);
            event = Some(msg);
            row["k_profiles"] = Value::Array(
                tx.find(
                    "spool_k_profile",
                    json!({"spool_id":sid,"printer_id":slot.printer_id}),
                )
                .await?,
            );
            if needs_profile(slot, &row, status, live) {
                configure = Some((row, assignment));
            }
        } else {
            let mut msg = overlay(
                slot.event("unknown_tag"),
                fields(
                    live,
                    &[
                        "tag_uid",
                        "tray_uuid",
                        "tray_type",
                        "tray_color",
                        "tray_sub_brands",
                    ],
                ),
            );
            msg["tray_count"] = json!(count);
            event = Some(msg);
        }
    }
    tx.upsert(
        "app_metadata",
        json!({"key":slot.observed_key()}),
        json!({"value":digest}),
    )
    .await?;
    tx.commit().await?;
    if let Some(msg) = event {
        app.publish(msg).await?;
    }
    if let Some((row, a)) = configure {
        preset::apply(app, None, slot, &row, status, &a).await;
    }
    Ok(())
}

fn needs_profile(slot: Slot, row: &Value, status: &Value, live: &Value) -> bool {
    preset::matching_profile(slot, row, status)
        .and_then(|p| p["cali_idx"].as_i64())
        .is_some_and(|idx| idx >= 0 && live["cali_idx"] != idx)
}

async fn scan(app: &App) -> ApiResult<()> {
    if app
        .db
        .setting("spoolman_enabled")
        .await?
        .is_some_and(|s| s.eq_ignore_ascii_case("true"))
    {
        return Ok(());
    }
    let auto = app
        .db
        .setting("auto_add_unknown_rfid")
        .await?
        .is_none_or(|s| s.eq_ignore_ascii_case("true"));
    for printer in app
        .db
        .find("printers", json!({"is_active":true,"provider":"bambu"}))
        .await?
    {
        let pid = id(&printer)?;
        let status = app.status(pid).await?;
        if status["connected"] != true || active(&status) {
            continue;
        }
        let mut trays = Vec::new();
        for unit in units(&status) {
            let Some(ams_id) = number(&unit["id"]) else {
                continue;
            };
            let group = array(&unit["tray"]);
            for live in group {
                if let Some(tray_id) = number(&live["id"]) {
                    trays.push((
                        Slot {
                            printer_id: pid,
                            ams_id,
                            tray_id,
                        },
                        live,
                        group.len(),
                    ));
                }
            }
        }
        for live in array(&status["vt_tray"]) {
            let Some(id @ 254..=255) = number(&live["id"]) else {
                continue;
            };
            trays.push((
                Slot {
                    printer_id: pid,
                    ams_id: 255,
                    tray_id: id - 254,
                },
                live,
                1,
            ));
        }
        for (slot, live, count) in trays {
            if !slot.valid() {
                continue;
            }
            // Deduplicate changes across worker failovers. Ignore humidity,
            // temperatures and other telemetry unrelated to spool identity.
            let observed = fields(
                live,
                &[
                    "tray_type",
                    "tray_color",
                    "tag_uid",
                    "tray_uuid",
                    "tray_info_idx",
                    "remain",
                    "cali_idx",
                    "state",
                ],
            );
            let digest = hex::encode(Sha256::digest(serde_json::to_vec(&(observed, auto))?));
            if app
                .db
                .one(
                    "app_metadata",
                    json!({"key":slot.observed_key(),"value":digest}),
                )
                .await?
                .is_some()
            {
                continue;
            }
            if let Err(e) = reconcile(app, slot, live, &status, count, auto, &digest).await {
                tracing::warn!(printer_id=pid,status=?e.status,"Inventory slot reconciliation failed");
            }
        }
    }
    Ok(())
}

/// Reconcile changed AMS trays on the elected worker until shutdown.
///
/// # Errors
/// Transient snapshot/database failures are logged and retried on the next tick.
pub async fn worker(app: App) -> ApiResult<()> {
    let mut interval = tokio::time::interval(Duration::from_secs(5));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _=app.shutdown.cancelled()=>return Ok(()),
            _=interval.tick()=>{}
        }
        tokio::select! {
            _=app.shutdown.cancelled()=>return Ok(()),
            result=scan(&app)=>if let Err(e)=result{tracing::warn!(status=?e.status,"Inventory reconciliation failed");}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn enabling_registration_reconsiders_unchanged_tag() {
        let s = crate::testing::Server::start().await;
        let p = s
            .app
            .db
            .insert(
                "printers",
                json!({"name":"Fixture","provider":"bambu","is_active":true}),
            )
            .await
            .unwrap();
        s.app.db.insert("printer_snapshots",json!({"printer_id":p["id"],"updated_at":now(),"status":{"connected":true,"state":"IDLE","ams":[{"id":1,"tray":[{"id":2,"state":11,"tray_type":"PLA","tag_uid":"01:23:AB:CD","tray_info_idx":"GFA00"}]}]}})).await.unwrap();
        s.app
            .db
            .set_setting("auto_add_unknown_rfid", "false")
            .await
            .unwrap();
        scan(&s.app).await.unwrap();
        assert_eq!(s.app.db.count("spool", json!({})).await.unwrap(), 0);
        s.app
            .db
            .set_setting("auto_add_unknown_rfid", "true")
            .await
            .unwrap();
        scan(&s.app).await.unwrap();
        assert_eq!(
            s.app
                .db
                .count("spool", json!({"tag_uid":"0123ABCD"}))
                .await
                .unwrap(),
            1
        );
    }
}
