use super::*;
use crate::profiles::{BUILTINS, cloud_detail};
use assignments::{Slot, array, tray};

pub(super) fn builtin(code: &str) -> Option<&'static str> {
    BUILTINS
        .iter()
        .find(|(key, _)| *key == code)
        .map(|(_, name)| *name)
}

const MATERIALS: &[(&str, &str, i32, i32)] = &[
    ("PLA", "GFL99", 190, 230),
    ("PETG", "GFG99", 220, 260),
    ("ABS", "GFB99", 240, 270),
    ("ASA", "GFB98", 240, 270),
    ("PC", "GFC99", 250, 280),
    ("PA", "GFN99", 260, 290),
    ("NYLON", "GFN99", 200, 240),
    ("TPU", "GFU99", 200, 240),
    ("PVA", "GFS99", 190, 210),
    ("HIPS", "GFS98", 200, 240),
    ("PLA-CF", "GFL98", 210, 240),
    ("PETG-CF", "GFG98", 240, 270),
    ("PA-CF", "GFN98", 270, 300),
    ("PETG HF", "GFG96", 200, 240),
];

fn material(name: &str) -> Option<(&'static str, i32, i32)> {
    MATERIALS
        .iter()
        .find(|(kind, ..)| kind.eq_ignore_ascii_case(name.trim()))
        .map(|&(_, id, min, max)| (id, min, max))
}
fn setting_id(code: &str) -> String {
    match code.strip_prefix("GF") {
        Some(suffix) if !suffix.starts_with('S') && suffix.len() >= 2 => format!("GFS{suffix}"),
        _ => code.to_owned(),
    }
}
fn filament_id(code: &str) -> String {
    match code.strip_prefix("GFS") {
        Some(suffix) if suffix.len() >= 2 => format!("GF{suffix}"),
        _ => code.to_owned(),
    }
}
fn base(raw: &str) -> &str {
    raw.trim().split('_').next().unwrap_or_default()
}
fn cloud_id(code: &str) -> bool {
    code.starts_with("PFUS") || code.starts_with("PFCN")
}

pub(super) async fn remember(
    tx: &mut Tx,
    slot: Slot,
    row: &Value,
    code: &str,
    description: &str,
) -> ApiResult<()> {
    let raw = base(text(row, "slicer_filament"));
    let (source, key) = if raw.parse::<i64>().is_ok() {
        ("local", format!("local_{raw}"))
    } else {
        ("cloud", setting_id(code))
    };
    if key.is_empty() {
        return Ok(());
    }
    let name = row["slicer_filament_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(if description.is_empty() {
            text(row, "material")
        } else {
            description
        });
    tx.upsert(
        "slot_preset_mappings",
        json!(slot),
        json!({"preset_id":key,"preset_name":name,"preset_source":source}),
    )
    .await?;
    Ok(())
}

pub(super) fn matching_profile<'a>(
    slot: Slot,
    row: &'a Value,
    status: &Value,
) -> Option<&'a Value> {
    let diameter = status["nozzles"][0]["nozzle_diameter"]
        .as_str()
        .unwrap_or("0.4");
    let ext = if slot.ams_id == 255 {
        Some(1 - slot.tray_id)
    } else {
        number(&status["ams_extruder_map"][slot.ams_id.to_string()])
    };
    array(&row["k_profiles"])
        .iter()
        .filter(|p| p["printer_id"] == slot.printer_id && p["nozzle_diameter"] == diameter)
        .min_by_key(|r| u8::from(r["extruder"].as_i64() != ext))
}

async fn configure(
    app: &App,
    actor: Option<&Actor>,
    slot: Slot,
    row: &Value,
    status: &Value,
    assignment: &Value,
) -> ApiResult<()> {
    let live = tray(status, slot).unwrap_or(&Value::Null);
    let kind = text(row, "material");
    let raw = base(text(row, "slicer_filament"));
    let mut description = ["brand", "material", "subtype"]
        .into_iter()
        .map(|k| text(row, k))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut code = filament_id(raw);
    let mut setting = setting_id(raw);
    if let Ok(local_id) = raw.parse::<i64>() {
        code.clear();
        setting.clear();
        if let Some(local) = app
            .db
            .one(
                "local_presets",
                json!({"id":local_id,"preset_type":"filament"}),
            )
            .await?
        {
            if let Ok(data) = serde_json::from_str::<Value>(text(&local, "setting")) {
                code = text(&data, "filament_id").to_owned();
            }
            if let Some(name) = text(&local, "name")
                .split('@')
                .next()
                .filter(|n| !n.trim().is_empty())
            {
                description = name.trim().to_owned();
            }
        }
    }
    // A user cloud preset can reference a different base filament. Offline
    // resolution below never sends a cloud setting ID as a tray filament ID.
    if (cloud_id(raw) || raw.starts_with("GFS"))
        && let Some(actor) = actor
        && let Ok(detail) = cloud_detail(app, actor, raw).await
    {
        if !text(&detail, "filament_id").is_empty() {
            code = text(&detail, "filament_id").to_owned();
            if let Some(name) = text(&detail, "name")
                .split('@')
                .next()
                .filter(|s| !s.trim().is_empty())
            {
                description = name.trim().to_owned();
            }
        } else if !text(&detail, "base_id").is_empty() {
            code = filament_id(base(text(&detail, "base_id")));
        }
    }
    if builtin(&code).is_some_and(|name| name != text(row, "slicer_filament_name"))
        && let Some((id, _)) = BUILTINS
            .iter()
            .find(|(_, name)| *name == text(row, "slicer_filament_name"))
    {
        code = (*id).to_owned();
        setting = setting_id(&code);
    }
    if material(&code).is_some() {
        code.clear();
        setting.clear();
    }
    if cloud_id(&code) {
        code.clear();
    }
    if code.is_empty() {
        let current = text(live, "tray_info_idx");
        let generic = material(kind).or_else(|| material(kind.split(['-', ' ']).next()?));
        code = if !current.is_empty()
            && !cloud_id(current)
            && material(current).is_none()
            && !MATERIALS.iter().any(|(_, id, ..)| *id == current)
            && text(live, "tray_type").eq_ignore_ascii_case(kind)
        {
            current.to_owned()
        } else {
            generic
                .map(|(code, ..)| code.to_owned())
                .unwrap_or_default()
        };
    }
    if setting.is_empty() {
        setting = setting_id(&code);
    }
    let (_, min, max) = material(kind).unwrap_or(("", 200, 240));
    let diameter = status["nozzles"][0]["nozzle_diameter"]
        .as_str()
        .unwrap_or("0.4");
    let kp = matching_profile(slot, row, status).unwrap_or(&Value::Null);
    let index = kp["cali_idx"].as_i64().unwrap_or(-1);
    let printer_profile = array(&status["kprofiles"])
        .iter()
        .find(|p| index >= 0 && p["slot_id"] == index && p["nozzle_diameter"] == diameter)
        .unwrap_or(&Value::Null);
    let profile_setting = printer_profile["setting_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or(kp["setting_id"].as_str())
        .unwrap_or_default();
    if !profile_setting.is_empty() {
        setting = profile_setting.to_owned();
    }
    let profile_id = text(printer_profile, "filament_id");
    let mut body = json!(slot);
    body = overlay(
        body,
        json!({
            "tray_info_idx":code,"setting_id":setting,"tray_sub_brands":description,"tray_type":kind,
            "tray_color":row["rgba"].as_str().filter(|s|!s.is_empty()).unwrap_or("FFFFFFFF"),
            "nozzle_temp_min":row["nozzle_temp_min"].as_i64().unwrap_or(i64::from(min)),
            "nozzle_temp_max":row["nozzle_temp_max"].as_i64().unwrap_or(i64::from(max)),
            "nozzle_diameter":diameter,"cali_idx":index,"rfid_slot":rfid::bambu(live),
            "kprofile_filament_id":profile_id,"kprofile_setting_id":profile_setting
        }),
    );
    let assigned = |a: &Value| {
        a["id"] == assignment["id"]
            && a["spool_id"] == row["id"]
            && a["created_at"] == assignment["created_at"]
    };
    if !app
        .db
        .one("spool_assignment", json!(slot))
        .await?
        .as_ref()
        .is_some_and(assigned)
    {
        return Err(ApiError::conflict("Assignment changed"));
    }
    let op = format!("slots/{}/{}/configure", slot.ams_id, slot.tray_id);
    body["inventory_assignment"] = generation(assignment);
    let result = app.command(slot.printer_id, &op, body).await?;
    if result["success"] == false {
        return Err(ApiError::unavailable("Slot configuration failed"));
    }
    let mut tx = app.db.begin().await?;
    if tx
        .one("spool_assignment", json!(slot))
        .await?
        .as_ref()
        .is_some_and(assigned)
    {
        remember(&mut tx, slot, row, &code, &description).await?;
    }
    tx.commit().await
}

pub(super) async fn apply(
    app: &App,
    actor: Option<&Actor>,
    slot: Slot,
    row: &Value,
    status: &Value,
    assignment: &Value,
) -> bool {
    match configure(app, actor, slot, row, status, assignment).await {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(printer_id=slot.printer_id,status=?e.status,"Spool assigned but slot configuration was not confirmed");
            false
        }
    }
}

fn generation(row: &Value) -> Value {
    fields(row, &["id", "spool_id", "created_at"])
}

/// Keep the same writer lock used by assignment changes until all tray
/// messages have been sent. Connect to the printer before taking this lock.
pub(crate) async fn guard_assignment(
    app: &App,
    pid: i64,
    operation: &str,
    payload: &Value,
) -> ApiResult<Option<Tx>> {
    let Some(expected) = payload.get("inventory_assignment") else {
        return Ok(None);
    };
    let slot = Slot::read(payload)?;
    if slot.printer_id != pid
        || operation != format!("slots/{}/{}/configure", slot.ams_id, slot.tray_id)
    {
        return Err(invalid("slot"));
    }
    let mut tx = app.db.begin().await?;
    if !tx
        .one("spool_assignment", json!(slot))
        .await?
        .is_some_and(|a| generation(&a) == *expected)
    {
        return Err(ApiError::conflict("Assignment changed"));
    }
    Ok(Some(tx))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn queued_configuration_rejects_replaced_or_removed_assignment() {
        let s = crate::testing::Server::start().await;
        let p = s
            .app
            .db
            .insert("printers", json!({"name":"Fixture","provider":"bambu"}))
            .await
            .unwrap();
        let spool = s
            .app
            .db
            .insert("spool", json!({"material":"PLA"}))
            .await
            .unwrap();
        let slot = Slot {
            printer_id: id(&p).unwrap(),
            ams_id: 1,
            tray_id: 2,
        };
        let mut tx = s.app.db.begin().await.unwrap();
        let a = slot
            .save(&mut tx, id(&spool).unwrap(), None, false)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let mut payload = json!(slot);
        payload["inventory_assignment"] = fields(&a, &["id", "spool_id", "created_at"]);
        let guard = || guard_assignment(&s.app, slot.printer_id, "slots/1/2/configure", &payload);
        let lock = guard().await.unwrap();
        assert!(lock.is_some());
        drop(lock);
        let mut tx = s.app.db.begin().await.unwrap();
        slot.save(&mut tx, id(&spool).unwrap(), None, false)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert!(guard().await.is_err());
        s.app
            .db
            .delete_where("spool_assignment", json!(slot))
            .await
            .unwrap();
        assert!(guard().await.is_err());
    }
}
