use super::*;
use remote::{clean_url, remote_id, tag_of, valid_hex};
use reqwest::Method;
use slots::Slot;
use std::collections::HashSet;

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/spoolman/status", status);
    r.post("/spoolman/connect", connect);
    r.post("/spoolman/disconnect", disconnect);
    r.post("/spoolman/sync/{printer_id}", sync);
    r.post("/spoolman/sync-all", sync_all);
    r.get("/spoolman/spools", spools);
    r.get("/spoolman/filaments", filaments);
    r.get("/spoolman/spools/unlinked", unlinked);
    r.get("/spoolman/spools/linked", linked);
    r.post("/spoolman/spools/{spool_id}/link", link);
    r.post("/spoolman/spools/{spool_id}/unlink", unlink);
    r.post("/spoolman/spools/from-slot", from_slot);
}

const DISCONNECTED: &str = "_spools:disconnected";
async fn status(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("filaments:read")?;
    let enabled = enabled(&app, "spoolman_enabled").await?;
    let url = app
        .db
        .setting("spoolman_url")
        .await?
        .filter(|s| clean_url(s).is_ok());
    let disconnected = app.db.setting(DISCONNECTED).await?.is_some_and(|s| {
        !s.is_empty() && url.as_deref().is_some_and(|u| s == u.trim_end_matches('/'))
    });
    let connected = if enabled
        && !disconnected
        && let Ok(Some(sm)) = Spoolman::optional(&app).await
    {
        sm.health().await.is_ok()
    } else {
        false
    };
    Ok(Json(
        json!({"enabled":enabled,"url":url,"connected":connected}),
    ))
}
async fn connect(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:update")?;
    let sm = Spoolman::new(&app).await?;
    for field in ["tag", "bambu_slicer_filament", "bambu_slicer_filament_name"] {
        if sm.ensure(field).await.is_err() {
            tracing::warn!(field, "Could not verify Spoolman extra field");
        }
    }
    app.db.set_setting(DISCONNECTED, "").await?;
    Ok(Json(
        json!({"success":true,"message":format!("Connected to Spoolman at {}",sm.base)}),
    ))
}
async fn disconnect(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:update")?;
    let url = app
        .db
        .setting("spoolman_url")
        .await?
        .filter(|s| clean_url(s).is_ok())
        .unwrap_or_default();
    app.db
        .set_setting(DISCONNECTED, url.trim_end_matches('/'))
        .await?;
    Ok(Json(
        json!({"success":true,"message":"Disconnected from Spoolman"}),
    ))
}
async fn spools(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("filaments:read")?;
    Ok(Json(
        json!({"spools":Spoolman::new(&app).await?.spools(false).await?}),
    ))
}
async fn filaments(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("filaments:read")?;
    Ok(Json(
        json!({"filaments":Spoolman::new(&app).await?.rows("filament").await?}),
    ))
}
async fn unlinked(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("filaments:read")?;
    let assigned: HashSet<_> = app
        .db
        .list(SLOTS)
        .await?
        .iter()
        .filter_map(|s| integer(&s["spoolman_spool_id"]))
        .collect();
    let mut out = Vec::new();
    for row in Spoolman::new(&app).await?.spools(false).await? {
        let Ok(spool) = remote_id(&row) else { continue };
        if assigned.contains(&spool) {
            continue;
        }
        let f = &row["filament"];
        out.push(json!({"id":spool,"filament_name":f["name"],"filament_vendor":f["vendor"]["name"],"filament_material":f["material"],"filament_color_hex":f["color_hex"],"remaining_weight":row["remaining_weight"],"location":row["location"]}));
    }
    Ok(Json(Value::Array(out)))
}
async fn linked(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("filaments:read")?;
    let mut out = json!({});
    for row in Spoolman::new(&app).await?.spools(false).await? {
        if let Some(tag) = nonempty(tag_of(&row)) {
            out[tag.to_ascii_uppercase()] = json!({"id":row["id"],"remaining_weight":row["remaining_weight"],"filament_weight":row["filament"]["weight"]});
        }
    }
    Ok(Json(json!({"linked":out})))
}

async fn link(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require("filaments:update")?;
    positive(spool)?;
    let tag = ["spool_tag", "tray_uuid", "tag_uid"]
        .into_iter()
        .find_map(|k| nonempty(string(&v[k]).trim()))
        .ok_or_else(|| ApiError::bad("Missing spool tag (tray_uuid or tag_uid)"))?;
    if !matches!(tag.len(), 16 | 32) || !valid_hex(tag) || tag.bytes().all(|b| b == b'0') {
        return Err(ApiError::bad(
            "Invalid spool tag format (must be 16 or 32 nonzero hex characters)",
        ));
    }
    let slot = if ["printer_id", "ams_id", "tray_id"]
        .iter()
        .all(|k| !v[*k].is_null())
    {
        let slot = Slot::parse(&v)?;
        slot.printer(&app, &actor).await?;
        Some(slot)
    } else {
        None
    };
    let sm = Spoolman::new(&app).await?;
    let row = sm.bind(&app, spool, tag, true).await?;
    if let Some(slot) = slot {
        slot.store(&app, spool).await?;
        slots::configure(&app, slot, &remote::mapped(&row)?, true).await;
    }
    Ok(Json(
        json!({"success":true,"message":format!("Spool {spool} linked to AMS tag")}),
    ))
}
async fn unlink(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
) -> Reply {
    actor.require("filaments:update")?;
    positive(spool)?;
    for s in app
        .db
        .find(SLOTS, json!({"spoolman_spool_id":spool}))
        .await?
    {
        actor.printer(input_id(&s["printer_id"])?)?;
    }
    let sm = Spoolman::new(&app).await?;
    exclusive(&app, "metadata", async {
        let row = sm.spool(spool).await?;
        sm.patch(spool, json!({"extra":remote::with_tag(&row,"")}))
            .await?;
        slots::remove(&app, &actor, spool).await
    })
    .await?;
    Ok(Json(
        json!({"success":true,"message":format!("Spool {spool} unlinked from AMS")}),
    ))
}

pub(super) fn tag(tray: &Value) -> Option<&str> {
    ["tray_uuid", "tag_uid"]
        .into_iter()
        .map(|k| string(&tray[k]).trim())
        .find(|s| s.bytes().any(|b| b != b'0'))
}
fn readable(tray: &Value) -> bool {
    !string(&tray["tray_type"]).trim().is_empty() && !string(&tray["tray_color"]).trim().is_empty()
}

async fn from_slot(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require("filaments:update")?;
    let slot = Slot::parse(&v)?;
    slot.printer(&app, &actor).await?;
    let status = app.status(slot.printer_id).await?;
    if status["connected"] == false {
        return Err(ApiError::not_found(
            "Printer not connected or no state available",
        ));
    }
    let tray = slot
        .tray(&status)
        .filter(|t| readable(t))
        .ok_or_else(|| ApiError::bad("Slot is empty or has no readable tray data"))?;
    let tag = tag(tray).ok_or_else(|| ApiError::bad("Slot has no RFID tag"))?;
    let sm = Spoolman::new(&app).await?;
    let spool = exclusive(&app, "metadata", async {
        let rows = sm.spools(false).await?;
        let row = if let Some(row) = rows
            .iter()
            .find(|row| tag_of(row).eq_ignore_ascii_case(tag))
        {
            sm.patch(remote_id(row)?, json!({"last_used":now()}))
                .await?
        } else {
            create_from_tray(&app, &sm, slot, tray, tag).await?
        };
        let spool = remote_id(&row)?;
        slot.store(&app, spool).await?;
        Ok(spool)
    })
    .await?;
    Ok(Json(json!({"success":true,"spool_id":spool})))
}

async fn create_from_tray(
    app: &App,
    sm: &Spoolman,
    slot: Slot,
    tray: &Value,
    tag: &str,
) -> ApiResult<Value> {
    let bambu = matches!(tag.len(), 16 | 32) && valid_hex(tag);
    let material = string(&tray["tray_type"]).trim();
    let sub = nonempty(string(&tray["tray_sub_brands"]).trim()).unwrap_or(material);
    let weight = number(&tray["tray_weight"])
        .filter(|n| *n > 0.)
        .unwrap_or(1000.);
    let brand = if bambu {
        Some("Bambu Lab")
    } else {
        (material != sub).then_some(sub)
    };
    let data = json!({"brand":brand,"material":material,"label_weight":weight,"rgba":tray["tray_color"],"subtype":if bambu{remote::subtype(sub,material)}else{""}});
    let fid = exclusive(
        app,
        "filaments",
        inventory::filament(sm, &data, None, bambu),
    )
    .await?;
    let mut body = json!({"filament_id":fid,"comment":"Created by Bambuddy","extra":remote::with_tag(&Value::Null,tag)});
    if let Some(pct) = slots::percent(tray) {
        body["remaining_weight"] = json!(weight * pct / 100.);
    } else if let Some(a) = app.db.one("spool_assignment", slot.key()).await?
        && let Some(s) = app.db.one("spool", json!({"id":a["spool_id"]})).await?
        && let Some(label) = number(&s["label_weight"]).filter(|n| *n > 0.)
    {
        body["remaining_weight"] = json!((label - number(&s["weight_used"]).unwrap_or(0.)).max(0.));
    }
    sm.call(Method::POST, "spool", body).await
}

async fn sync(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    actor.require("filaments:update")?;
    actor.printer(positive(pid)?)?;
    let printer = app.db.get("printers", pid).await?;
    if printer["provider"] != "bambu" {
        return Err(ApiError::bad("Printer does not support AMS sync"));
    }
    sync_printers(&app, Some(&actor), vec![printer], true).await
}
async fn sync_all(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("filaments:update")?;
    sync_printers(
        &app,
        Some(&actor),
        app.db.find("printers", json!({"provider":"bambu"})).await?,
        false,
    )
    .await
}

async fn sync_printers(
    app: &App,
    actor: Option<&Actor>,
    printers: Vec<Value>,
    single: bool,
) -> Reply {
    let sm = Spoolman::new(app).await?;
    let auto = app
        .db
        .setting("auto_add_unknown_rfid")
        .await?
        .is_none_or(|s| s.eq_ignore_ascii_case("true"));
    let mut synced = 0;
    let mut skipped = Vec::new();
    let mut errors = Vec::new();
    let mut rows = sm.spools(false).await?;
    for printer in printers {
        let pid = id(&printer)?;
        if actor.is_some_and(|identity| identity.printer(pid).is_err()) {
            continue;
        }
        let status = app.status(pid).await?;
        let units = slots::units(&status);
        if status["connected"] == false {
            if single {
                return Err(ApiError::not_found("Printer not connected"));
            }
            continue;
        }
        if single && units.is_empty() {
            return Err(ApiError::bad("No AMS data available"));
        }
        let prefix = if single {
            String::new()
        } else {
            format!("{} ", string(&printer["name"]))
        };
        for unit in units {
            let ams = integer(&unit["id"]).unwrap_or(0);
            for t in list(&unit["tray"]) {
                let Some(tray) = integer(&t["id"]) else {
                    continue;
                };
                let slot = Slot {
                    printer_id: pid,
                    ams_id: ams,
                    tray_id: tray,
                };
                slot.validate()?;
                if !readable(t) {
                    app.db.delete_where(SLOTS, slot.key()).await?;
                    continue;
                }
                let tag = tag(t);
                let found = if let Some(tag) = tag {
                    rows.iter()
                        .find(|s| tag_of(s).eq_ignore_ascii_case(tag))
                        .and_then(|row| remote_id(row).ok())
                } else {
                    app.db
                        .one(SLOTS, slot.key())
                        .await?
                        .and_then(|s| integer(&s["spoolman_spool_id"]))
                };
                let result = if let Some(spool) = found {
                    // Normal sync only touches last_used. Weight sync is explicit.
                    sm.patch(spool, json!({"last_used":now()})).await
                } else if let Some(tag) = tag.filter(|_| auto) {
                    exclusive(app, "metadata", async {
                        if let Some(row) = sm
                            .spools(false)
                            .await?
                            .into_iter()
                            .find(|s| tag_of(s).eq_ignore_ascii_case(tag))
                        {
                            return Ok(row);
                        }
                        create_from_tray(app, &sm, slot, t, tag).await
                    })
                    .await
                } else {
                    if tag.is_some() {
                        app.db.delete_where(SLOTS, slot.key()).await?;
                    }
                    if actor.is_none() && tag.is_some() {
                        app.publish(json!({"type":"unknown_tag","printer_id":pid,"ams_id":ams,"tray_id":tray,
                            "tag_uid":string(&t["tag_uid"]),"tray_uuid":string(&t["tray_uuid"]),"tray_type":t["tray_type"],
                            "tray_color":t["tray_color"],"tray_sub_brands":t["tray_sub_brands"],"tray_count":list(&unit["tray"]).len()})).await?;
                    }
                    let reason = if tag.is_some() {
                        "Auto-add disabled; add to inventory manually"
                    } else {
                        "No RFID tag and no slot assignment"
                    };
                    skipped.push(json!({"location":format!("{prefix}AMS {ams} T{tray}"),"reason":reason,"filament_type":t["tray_type"],"color":string(&t["tray_color"]).get(..6)}));
                    continue;
                };
                match result {
                    Ok(row) => {
                        let spool = remote_id(&row)?;
                        if actor.is_none()
                            && let Some(code) = nonempty(string(&t["tray_info_idx"]))
                        {
                            let name = [
                                &row["filament"]["name"],
                                &row["filament"]["material"],
                                &t["tray_sub_brands"],
                                &t["tray_type"],
                            ]
                            .into_iter()
                            .find_map(|s| nonempty(string(s)))
                            .unwrap_or_default();
                            app.db.upsert("slot_preset_mappings",slot.key(),json!({"preset_id":slots::preset(code).1,"preset_name":name,"preset_source":"cloud"})).await?;
                        }
                        if found.is_none() {
                            rows.push(row);
                        }
                        slot.store(app, spool).await?;
                        synced += 1;
                    }
                    Err(e) => errors.push(format!("{prefix}AMS {ams}:{tray}: {}", e.detail)),
                }
            }
        }
    }
    Ok(Json(
        json!({"success":errors.is_empty(),"synced_count":synced,"skipped_count":skipped.len(),"skipped":skipped,"errors":errors}),
    ))
}

/// The elected worker compares stable spool identities only. Humidity, remaining
/// percentage and heater telemetry must never cause a Spoolman write.
pub(super) async fn automatic(app: &App) -> ApiResult<()> {
    use sha2::{Digest, Sha256};
    if !enabled(app, "spoolman_enabled").await?
        || app
            .db
            .setting("spoolman_sync_mode")
            .await?
            .is_some_and(|s| !s.is_empty() && s != "auto")
    {
        return Ok(());
    }
    let Some(url) = app
        .db
        .setting("spoolman_url")
        .await?
        .filter(|s| !s.is_empty())
    else {
        return Ok(());
    };
    if app
        .db
        .setting(DISCONNECTED)
        .await?
        .is_some_and(|s| s == url.trim_end_matches('/'))
    {
        return Ok(());
    }
    let auto = app.db.setting("auto_add_unknown_rfid").await?;
    let mut dirty = Vec::new();
    let mut fingerprints = Vec::new();
    for printer in app
        .db
        .find("printers", json!({"is_active":true,"provider":"bambu"}))
        .await?
    {
        let pid = id(&printer)?;
        let status = app.status(pid).await?;
        if status["connected"] != true || slots::units(&status).is_empty() {
            continue;
        }
        let mut hash = Sha256::new();
        hash.update(url.as_bytes());
        hash.update(auto.as_deref().unwrap_or("true").as_bytes());
        for unit in slots::units(&status) {
            hash.update(unit["id"].to_string());
            for tray in list(&unit["tray"]) {
                hash.update(
                    fields(
                        tray,
                        &[
                            "id",
                            "tray_uuid",
                            "tag_uid",
                            "tray_info_idx",
                            "tray_type",
                            "tray_color",
                            "tray_sub_brands",
                        ],
                    )
                    .to_string(),
                );
            }
        }
        let fingerprint = hex::encode(hash.finalize());
        let key = format!("_spools:ams:{pid}");
        if app.db.setting(&key).await?.as_deref() != Some(fingerprint.as_str()) {
            dirty.push(printer);
            fingerprints.push((key, fingerprint));
        }
    }
    if !dirty.is_empty() {
        let Json(report) = sync_printers(app, None, dirty, false).await?;
        if report["success"] == true {
            let mut tx = app.db.begin().await?;
            for (key, fingerprint) in fingerprints {
                tx.set_setting(&key, &fingerprint).await?;
            }
            tx.commit().await?;
        }
    }
    Ok(())
}
