use super::*;
use remote::{mapped, tag_of, valid_hex};

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.post("/spoolbuddy/nfc/tag-scanned", scan);
    r.post("/spoolbuddy/nfc/tag-removed", removed);
    r.post("/spoolbuddy/nfc/write-tag", write);
    r.post("/spoolbuddy/nfc/write-result", result);
    r.post("/spoolbuddy/devices/{device_id}/cancel-write", cancel);
}

// OpenTag3D v1.000, short NDEF MIME record on a Type 2 tag.
fn encode(row: &Value) -> String {
    let mut payload = [0u8; 102];
    payload[..2].copy_from_slice(&1000u16.to_be_bytes());
    for (field, range) in [
        ("material", 2..7),
        ("subtype", 7..12),
        ("brand", 27..43),
        ("color_name", 43..75),
    ] {
        let slot = &mut payload[range];
        slot.fill(b' ');
        let src = string(&row[field]);
        let len = src.floor_char_boundary(slot.len());
        slot[..len].copy_from_slice(&src.as_bytes()[..len]);
    }
    let rgba = string(&row["rgba"]);
    if valid_hex(rgba) && rgba.len() <= 8 {
        let _ = hex::decode_to_slice(format!("{rgba:0<8}"), &mut payload[75..79]);
    }
    payload[92..94].copy_from_slice(&1750u16.to_be_bytes());
    let weight = integer(&row["label_weight"]).unwrap_or(0).clamp(0, 65535) as u16;
    payload[94..96].copy_from_slice(&weight.to_be_bytes());
    payload[96] = (integer(&row["nozzle_temp_min"]).unwrap_or(0) / 5).clamp(0, 255) as u8;
    let mut buf = vec![0xe1, 0x10, 0x12, 0, 3, 126, 0xd2, 21, 102];
    buf.extend_from_slice(b"application/opentag3d");
    buf.extend_from_slice(&payload);
    buf.push(0xfe);
    hex::encode(buf)
}

fn normalized(raw: &str) -> String {
    let hex = raw
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_uppercase();
    hex[hex.len().saturating_sub(16)..].to_string()
}

async fn local_match(app: &App, uid: &str, uuid: &str) -> ApiResult<Option<Value>> {
    let uid = normalized(uid);
    let valid_uid = uid.bytes().any(|b| b != b'0');
    let valid_uuid = uuid.bytes().any(|b| b != b'0');
    if !valid_uid && !valid_uuid {
        return Ok(None);
    }
    let rows = app.db.find("spool", json!({"archived_at":null})).await?;
    let best = rows
        .into_iter()
        .filter_map(|s| {
            let stored = normalized(string(&s["tag_uid"]));
            let score = if valid_uuid && string(&s["tray_uuid"]).eq_ignore_ascii_case(uuid) {
                0
            } else if valid_uid && stored == uid {
                1
            } else if valid_uid
                && stored.len() >= 8
                && uid.len() >= 8
                && (stored.ends_with(&uid) || uid.ends_with(&stored))
            {
                2
            } else if valid_uid
                && uid.len() >= 8
                && stored.len() >= uid.len()
                && (uid.len() == 8 || stored.len() == uid.len())
                && stored[1..uid.len()] == uid[1..]
            {
                3
            } else {
                return None;
            };
            Some((score, s))
        })
        .min_by_key(|(score, _)| *score);
    Ok(best.map(|(_, s)| s))
}

fn scan_fields(v: &Value) -> ApiResult<(&str, &str)> {
    validate_text(
        v,
        &[
            ("device_id", 50),
            ("tag_uid", 32),
            ("tray_uuid", 32),
            ("tag_type", 50),
        ],
    )?;
    let key = required(v, "device_id")?;
    let uid = v["tag_uid"]
        .as_str()
        .ok_or_else(|| ApiError::invalid("Expected tag_uid"))?;
    Ok((key, uid))
}

async fn scan(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    let (key, uid) = scan_fields(&v)?;
    buddy::station(&app, &actor, key).await?.0.commit().await?;
    let uuid = string(&v["tray_uuid"]);
    if (!uuid.is_empty() && !valid_hex(uuid))
        || (!v["sak"].is_null() && !v["sak"].is_i64())
        || (!v["raw_blocks"].is_null() && !v["raw_blocks"].is_object())
    {
        return Err(ApiError::invalid("Invalid tag data"));
    }
    let miss = json!({"status":"ok","matched":false,"spool_id":null});
    let spool = match Spoolman::optional(&app).await {
        Ok(None) => local_match(&app, uid, uuid).await?,
        Ok(Some(sm)) => {
            let Ok(rows) = sm.spools(false).await else {
                app.publish(json!({"type":"spoolman_unavailable","device_id":key,"context":"nfc_tag_scanned"})).await?;
                return Ok(Json(miss));
            };
            let found = [uuid, uid]
                .into_iter()
                .filter(|s| s.bytes().any(|b| b != b'0'))
                .find_map(|s| rows.iter().find(|row| tag_of(row).eq_ignore_ascii_case(s)));
            match found.map(mapped).transpose() {
                Ok(value) => value,
                Err(_) => return Ok(Json(miss)),
            }
        }
        Err(e) if e.status == StatusCode::BAD_REQUEST => {
            app.publish(json!({"type":"spoolman_ssrf_blocked","detail":"Spoolman URL was rejected by the SSRF guard"})).await?;
            local_match(&app, uid, uuid).await?
        }
        Err(e) => return Err(e),
    };
    if let Some(row) = spool {
        let summary = fields(
            &row,
            &[
                "id",
                "material",
                "subtype",
                "color_name",
                "rgba",
                "brand",
                "label_weight",
                "core_weight",
                "weight_used",
            ],
        );
        app.publish(json!({"type":"spoolbuddy_tag_matched","device_id":key,"tag_uid":uid,"tray_uuid":v["tray_uuid"],"spool":summary})).await?;
        Ok(Json(
            json!({"status":"ok","matched":true,"spool_id":row["id"]}),
        ))
    } else {
        app.publish(json!({"type":"spoolbuddy_unknown_tag","device_id":key,"tag_uid":uid,"tray_uuid":v["tray_uuid"],"sak":v["sak"],"tag_type":v["tag_type"]})).await?;
        Ok(Json(miss))
    }
}
async fn removed(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    let (key, uid) = scan_fields(&v)?;
    buddy::station(&app, &actor, key).await?.0.commit().await?;
    app.publish(json!({"type":"spoolbuddy_tag_removed","device_id":key,"tag_uid":uid}))
        .await?;
    ok()
}

async fn write(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, &[("device_id", 50), ("data_origin", 20)])?;
    let key = required(&v, "device_id")?;
    let spool = input_id(&v["spool_id"])?;
    if !v["data_origin"].is_null() && !matches!(string(&v["data_origin"]), "local" | "spoolman") {
        return Err(ApiError::invalid("Invalid data origin"));
    }
    buddy::operator(&app, &actor, key).await?;
    buddy::device(&app, key).await?;
    let local = if v["data_origin"] == "spoolman" {
        None
    } else {
        app.db.one("spool", json!({"id":spool})).await?
    };
    let mut out = json!({"status":"queued"});
    let (row, origin) = if let Some(row) = local {
        (row, "local")
    } else {
        let missing = || ApiError::not_found("Spool not found");
        if v["data_origin"] == "local" {
            return Err(missing());
        }
        let sm = Spoolman::optional(&app).await?.ok_or_else(missing)?;
        let raw = sm.spool(spool).await?;
        let row = mapped(&raw)?;
        if string(&row["material"]).is_empty() {
            return Err(ApiError::bad(
                "Spoolman spool has no material set — cannot encode NFC tag",
            ));
        }
        let mut warnings = Vec::new();
        if string(&raw["filament"]["color_name"]).is_empty() {
            warnings.push("color_name not set in Spoolman — tag encodes empty color name");
        }
        for (field, message) in [
            (
                "nozzle_temp_min",
                "nozzle_temp_min not set in Spoolman — tag encodes 0 °C",
            ),
            (
                "subtype",
                "subtype not set in Spoolman — tag encodes empty subtype",
            ),
            (
                "brand",
                "brand/vendor not set in Spoolman — tag encodes empty brand",
            ),
            (
                "label_weight",
                "label_weight not set in Spoolman — tag encodes 0 g",
            ),
        ] {
            if row[field].is_null() || row[field] == 0 {
                warnings.push(message);
            }
        }
        if !warnings.is_empty() {
            out["warnings"] = json!(warnings);
        }
        (row, "spoolman")
    };
    let payload = json!({"spool_id":spool,"ndef_data_hex":encode(&row),"data_origin":origin});
    buddy::queue(
        &app,
        key,
        "write_tag",
        json!({"pending_write_payload":payload.to_string()}),
        false,
    )
    .await?;
    Ok(Json(out))
}

async fn result(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    validate_text(&v, &[("device_id", 50), ("tag_uid", 30), ("message", 500)])?;
    let key = required(&v, "device_id")?;
    let spool = input_id(&v["spool_id"])?;
    let uid = required(&v, "tag_uid")?;
    if uid.len() < 8 || !valid_hex(uid) || !v["success"].is_boolean() {
        return Err(ApiError::invalid("Invalid write result"));
    }
    let (mut tx, device) = buddy::station(&app, &actor, key).await?;
    let payload =
        serde_json::from_str::<Value>(string(&device["pending_write_payload"])).unwrap_or_default();
    // Stations registered before payload persistence only recorded write_tag.
    if device["pending_command"] != "write_tag"
        || (!device["pending_write_payload"].is_null() && payload["spool_id"] != spool)
    {
        return Err(ApiError::conflict(
            "Tag write is not pending for this spool",
        ));
    }
    tx.update(
        DEVICES,
        id(&device)?,
        json!({"pending_command":null,"pending_write_payload":null}),
    )
    .await?;
    if v["success"] == false {
        tx.commit().await?;
        app.publish(json!({"type":"spoolbuddy_tag_write_failed","device_id":key,"spool_id":spool,"message":v["message"]})).await?;
        return ok();
    }
    if payload["data_origin"] == "spoolman" {
        tx.commit().await?;
        let link = async {
            let sm = Spoolman::optional(&app)
                .await?
                .ok_or_else(|| ApiError::bad("Spoolman not configured"))?;
            sm.bind(&app, spool, &uid.to_ascii_uppercase(), true).await
        }
        .await;
        if let Err(e) = link {
            let reason = if e.status == StatusCode::BAD_REQUEST {
                "Spoolman not configured"
            } else {
                "Spoolman link failed"
            };
            app.publish(json!({"type":"spoolbuddy_tag_link_failed","device_id":key,"spool_id":spool,"tag_uid":uid,"message":reason})).await?;
            return Err(ApiError::new(
                502,
                format!("Tag written to NFC but {reason}"),
            ));
        }
    } else {
        let count=tx.update_where("spool",json!({"id":spool}),json!({"tag_uid":uid.to_ascii_uppercase(),"tag_type":"ntag","data_origin":"opentag3d","encode_time":now()})).await?;
        tx.commit().await?;
        if count == 0 {
            app.publish(json!({"type":"spoolbuddy_tag_link_failed","device_id":key,"spool_id":spool,"message":"Spool not found"})).await?;
            return Ok(Json(
                json!({"status":"ok","linked":false,"message":"Spool not found"}),
            ));
        }
    }
    app.publish(
        json!({"type":"spoolbuddy_tag_written","device_id":key,"spool_id":spool,"tag_uid":uid}),
    )
    .await?;
    ok()
}

async fn cancel(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    actor.require(UPDATE)?;
    buddy::operator(&app, &actor, &key).await?;
    let mut tx = app.db.begin().await?;
    let row = buddy::locked(&mut tx, &key).await?;
    if row["pending_command"] == "write_tag" {
        tx.update(
            DEVICES,
            id(&row)?,
            json!({"pending_command":null,"pending_write_payload":null}),
        )
        .await?;
    }
    tx.commit().await?;
    ok()
}
