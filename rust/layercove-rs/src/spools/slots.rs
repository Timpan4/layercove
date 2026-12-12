use super::*;
use remote::{mapped, remote_id};
use std::collections::{HashMap, HashSet};

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/spoolman/inventory/slot-assignments/all", all);
    r.get("/spoolman/inventory/slot-assignments", get);
    r.post("/spoolman/inventory/slot-assignments", assign);
    r.delete(
        "/spoolman/inventory/slot-assignments/{spoolman_spool_id}",
        unassign,
    );
    r.post("/spoolman/inventory/sync-ams-weights", weights);
    r.get(
        "/spoolman/inventory/spools/{spool_id}/k-profiles",
        get_profiles,
    );
    r.put(
        "/spoolman/inventory/spools/{spool_id}/k-profiles",
        set_profiles,
    );
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct Slot {
    pub printer_id: i64,
    pub ams_id: i64,
    pub tray_id: i64,
}
impl Slot {
    pub fn parse(v: &Value) -> ApiResult<Self> {
        serde_json::from_value(v.clone())
            .map_err(|_| ApiError::invalid("Expected printer_id, ams_id and tray_id"))
    }
    pub fn check(self, actor: &Actor) -> ApiResult<()> {
        actor.printer(positive(self.printer_id)?)?;
        self.validate()
    }
    pub fn validate(self) -> ApiResult<()> {
        if !matches!(self.ams_id,0..=7|128..=191|255) || !(0..=3).contains(&self.tray_id) {
            return Err(ApiError::invalid("Invalid AMS or tray ID"));
        }
        Ok(())
    }
    pub async fn printer(self, app: &App, actor: &Actor) -> ApiResult<Value> {
        self.check(actor)?;
        let printer = app.db.get("printers", self.printer_id).await?;
        if printer["provider"] != "bambu" {
            return Err(ApiError::bad(
                "Printer does not support AMS slot assignments",
            ));
        }
        Ok(printer)
    }
    pub fn key(self) -> Value {
        json!({"printer_id":self.printer_id,"ams_id":self.ams_id,"tray_id":self.tray_id})
    }
    pub async fn store(self, app: &App, spool: i64) -> ApiResult<()> {
        app.db
            .upsert(SLOTS, self.key(), json!({"spoolman_spool_id":spool}))
            .await?;
        Ok(())
    }
    pub fn tray(self, status: &Value) -> Option<&Value> {
        if self.ams_id == 255 {
            return list(&status["vt_tray"])
                .iter()
                .find(|t| integer(&t["id"]) == Some(254 + self.tray_id));
        }
        let unit = unit(status, self.ams_id)?;
        list(&unit["tray"])
            .iter()
            .find(|t| integer(&t["id"]) == Some(self.tray_id))
    }
    pub fn fallback(self, serial: &str) -> String {
        if serial.trim().is_empty() {
            return String::new();
        }
        // Legacy FNV-1a serial hash followed by two fixed-width slot indices.
        let hash = serial
            .trim()
            .to_uppercase()
            .chars()
            .fold(0x811c9dc5u32, |h, c| {
                (h ^ u32::from(c)).wrapping_mul(0x01000193)
            });
        format!("{hash:08X}{:04X}{:04X}", self.ams_id, self.tray_id)
    }
}

pub(super) fn units(status: &Value) -> &[Value] {
    let ams = &status["ams"];
    if ams.is_array() {
        list(ams)
    } else if ams["tray"].is_array() {
        std::slice::from_ref(ams)
    } else {
        list(&ams["ams"])
    }
}
fn unit(status: &Value, ams: i64) -> Option<&Value> {
    units(status)
        .iter()
        .find(|a| integer(&a["id"]).unwrap_or(0) == ams)
}
pub(super) fn percent(t: &Value) -> Option<f64> {
    number(&t["remain"]).filter(|n| (0.0..=100.0).contains(n))
}

#[derive(Deserialize)]
struct Filter {
    printer_id: Option<i64>,
}
async fn all(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Filter>,
) -> Reply {
    actor.require(READ)?;
    let rows = if let Some(pid) = q.printer_id {
        actor.printer(positive(pid)?)?;
        app.db.find(SLOTS, json!({"printer_id":pid})).await?
    } else {
        app.db.list(SLOTS).await?
    };
    let mut out = Vec::new();
    let mut statuses = HashMap::new();
    let labels: HashMap<_, _> = app
        .db
        .list("ams_labels")
        .await?
        .into_iter()
        .map(|r| {
            (
                string(&r["ams_serial_number"]).to_owned(),
                r["label"].clone(),
            )
        })
        .collect();
    for row in rows {
        let slot = Slot::parse(&row)?;
        let pid = slot.printer_id;
        if actor.printer(pid).is_err() {
            continue;
        }
        if let std::collections::hash_map::Entry::Vacant(entry) = statuses.entry(pid) {
            entry.insert((
                app.db.get("printers", pid).await?["name"].clone(),
                app.status(pid).await?,
            ));
        }
        let (name, status) = &statuses[&pid];
        let serial = unit(status, slot.ams_id)
            .and_then(|u| {
                nonempty(string(&u["serial_number"])).or_else(|| nonempty(string(&u["sn"])))
            })
            .map(str::to_owned)
            .unwrap_or_else(|| format!("p{pid}a{}", slot.ams_id));
        let mut item = slot.key();
        item["spoolman_spool_id"] = row["spoolman_spool_id"].clone();
        item["printer_name"] = name.clone();
        item["ams_label"] = labels.get(&serial).cloned().unwrap_or_default();
        out.push(item);
    }
    Ok(Json(Value::Array(out)))
}
async fn get(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(slot): Query<Slot>,
) -> Reply {
    actor.require(READ)?;
    slot.printer(&app, &actor).await?;
    let sm = Spoolman::new(&app).await?;
    let Some(row) = app.db.one(SLOTS, slot.key()).await? else {
        return Ok(Json(Value::Null));
    };
    match sm.spool(input_id(&row["spoolman_spool_id"])?).await {
        Ok(raw) => Ok(Json(mapped(&raw)?)),
        Err(e) if e.status == StatusCode::NOT_FOUND => {
            app.db
                .delete_where(SLOTS, fields(&row, &["id", "spoolman_spool_id"]))
                .await?;
            Ok(Json(Value::Null))
        }
        Err(e) => Err(e),
    }
}
async fn assign(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    let slot = Slot::parse(&v)?;
    let spool = input_id(&v["spoolman_spool_id"])?;
    let printer = slot.printer(&app, &actor).await?;
    let sm = Spoolman::new(&app).await?;
    let row = mapped(&sm.spool(spool).await?)?;
    slot.store(&app, spool).await?;
    let tag = slot.fallback(string(&printer["serial_number"]));
    if !tag.is_empty()
        && exclusive(&app, "metadata", async {
            sm.clear_others(&tag, spool, &sm.spools(false).await?).await
        })
        .await
        .is_err()
    {
        tracing::warn!(spool, "Could not clear previous slot tag");
    }
    configure(&app, slot, &row, false).await;
    Ok(Json(row))
}

pub(super) async fn remove(app: &App, actor: &Actor, spool: i64) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    let filter = json!({"spoolman_spool_id":spool});
    for row in tx.find(SLOTS, filter.clone()).await? {
        actor.printer(input_id(&row["printer_id"])?)?;
    }
    tx.delete_where(SLOTS, filter).await?;
    tx.commit().await
}
async fn unassign(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
) -> Reply {
    actor.require(UPDATE)?;
    positive(spool)?;
    let sm = Spoolman::new(&app).await?;
    remove(&app, &actor, spool).await?;
    match sm.spool(spool).await {
        Ok(raw) => Ok(Json(mapped(&raw)?)),
        Err(e) if e.status == StatusCode::NOT_FOUND => Ok(Json(json!({"id":spool}))),
        Err(e) => Err(e),
    }
}

async fn weights(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require(UPDATE)?;
    let sm = Spoolman::new(&app).await?;
    let label: HashMap<_, _> = sm
        .spools(false)
        .await?
        .iter()
        .filter_map(|row| {
            Some((
                remote_id(row).ok()?,
                number(&row["filament"]["weight"]).unwrap_or(1000.),
            ))
        })
        .collect();
    let mut statuses = HashMap::new();
    let (mut synced, mut skipped) = (0, 0);
    for row in app.db.list(SLOTS).await? {
        let slot = Slot::parse(&row)?;
        if actor.printer(slot.printer_id).is_err() {
            continue;
        }
        let spool = input_id(&row["spoolman_spool_id"])?;
        if let std::collections::hash_map::Entry::Vacant(e) = statuses.entry(slot.printer_id) {
            e.insert(app.status(slot.printer_id).await?);
        }
        let remain = slot.tray(&statuses[&slot.printer_id]).and_then(percent);
        if let (Some(weight), Some(pct)) = (label.get(&spool).filter(|w| **w > 0.), remain)
            && sm
                .patch(
                    spool,
                    json!({"remaining_weight":(weight*pct/10.).round_ties_even()/10.}),
                )
                .await
                .is_ok()
        {
            synced += 1;
        } else {
            skipped += 1;
        }
    }
    Ok(Json(json!({"synced":synced,"skipped":skipped})))
}

pub(super) fn profile(mut row: Value) -> Value {
    let spool = row["spoolman_spool_id"].take();
    if let Some(obj) = row.as_object_mut() {
        obj.remove("spoolman_spool_id");
    }
    row["spool_id"] = spool;
    row
}
pub(super) async fn profiles(app: &App, actor: &Actor, spool: i64) -> ApiResult<Value> {
    let rows = app
        .db
        .find(PROFILES, json!({"spoolman_spool_id":spool}))
        .await?;
    Ok(Value::Array(
        rows.into_iter()
            .filter(|row| integer(&row["printer_id"]).is_some_and(|p| actor.printer(p).is_ok()))
            .map(profile)
            .collect(),
    ))
}

async fn get_profiles(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
) -> Reply {
    actor.require(READ)?;
    positive(spool)?;
    Spoolman::new(&app).await?;
    Ok(Json(profiles(&app, &actor, spool).await?))
}
async fn set_profiles(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
    Json(rows): Json<Vec<Value>>,
) -> Reply {
    actor.require(UPDATE)?;
    positive(spool)?;
    let mut unique = HashSet::new();
    let mut records = Vec::new();
    let invalid = || {
        ApiError::invalid("Duplicate or invalid K-profile (check printer_id and nozzle uniqueness)")
    };
    for row in rows {
        validate_text(
            &row,
            &[
                ("nozzle_diameter", 10),
                ("nozzle_type", 50),
                ("setting_id", 50),
                ("name", 100),
            ],
        )?;
        let pid = input_id(&row["printer_id"])?;
        actor.printer(pid)?;
        let nozzle = match row.get("nozzle_diameter") {
            None => "0.4",
            Some(v) => v.as_str().ok_or_else(invalid)?,
        };
        let ext = row
            .get("extruder")
            .map(int32)
            .transpose()?
            .unwrap_or_default();
        if !matches!(ext, 0 | 1)
            || !row["k_value"].is_number()
            || !unique.insert((pid, ext, nozzle.to_owned()))
        {
            return Err(invalid());
        }
        if !row["cali_idx"].is_null() {
            int32(&row["cali_idx"])?;
        }
        let mut record = fields(
            &row,
            &[
                "printer_id",
                "nozzle_type",
                "k_value",
                "name",
                "cali_idx",
                "setting_id",
            ],
        );
        record["extruder"] = json!(ext);
        record["nozzle_diameter"] = json!(nozzle);
        record["spoolman_spool_id"] = json!(spool);
        records.push(record);
    }
    get_spool(&app, spool).await?;
    let mut tx = app.db.begin().await?;
    for row in tx
        .find(PROFILES, json!({"spoolman_spool_id":spool}))
        .await?
    {
        if actor.printer(input_id(&row["printer_id"])?).is_ok() {
            tx.delete(PROFILES, id(&row)?).await?;
        }
    }
    let mut saved = Vec::new();
    for record in records {
        if tx
            .one("printers", json!({"id":record["printer_id"]}))
            .await?
            .is_none()
        {
            return Err(invalid());
        }
        saved.push(profile(tx.insert(PROFILES, record).await?));
    }
    tx.commit().await?;
    Ok(Json(Value::Array(saved)))
}

pub(super) async fn configure(app: &App, slot: Slot, row: &Value, preserve_live: bool) {
    if let Err(e) = apply(app, slot, row, preserve_live).await {
        tracing::warn!(?slot,status=?e.status,"Spool assigned but slot configuration failed");
    }
}

pub(super) fn preset(raw: &str) -> (String, String) {
    let raw = raw.split('_').next().unwrap_or_default();
    if let Some(tail) = raw.strip_prefix("GFS")
        && raw.len() > 5
    {
        return (format!("GF{tail}"), raw.to_owned());
    }
    if raw.starts_with("GFS") {
        return (raw.to_owned(), raw.to_owned());
    }
    if let Some(tail) = raw.strip_prefix("GF") {
        return (raw.to_owned(), format!("GFS{tail}"));
    }
    (raw.to_owned(), raw.to_owned())
}

async fn apply(app: &App, slot: Slot, row: &Value, preserve_live: bool) -> ApiResult<()> {
    let Slot {
        printer_id: pid,
        ams_id: ams,
        tray_id: tray,
    } = slot;
    let status = app.status(pid).await?;
    if status["connected"] != true {
        return Ok(());
    }
    let material = string(&row["material"]);
    let (low, high) = match material.to_ascii_uppercase().as_str() {
        "PLA" => (190, 230),
        "PETG" => (220, 260),
        "ABS" | "ASA" | "PETG-CF" => (240, 270),
        "PA" => (260, 290),
        "PC" => (250, 280),
        "PVA" => (190, 210),
        "PLA-CF" => (210, 240),
        "PA-CF" => (270, 300),
        _ => (200, 240),
    };
    let name = ["brand", "material", "subtype"]
        .into_iter()
        .filter_map(|k| nonempty(string(&row[k])))
        .collect::<Vec<_>>()
        .join(" ");
    let nozzle = nonempty(string(&status["nozzles"][0]["nozzle_diameter"])).unwrap_or("0.4");
    let ext = if ams == 255 {
        Some(1 - tray)
    } else {
        integer(&status["ams_extruder_map"][ams.to_string()])
    };
    let rows = app
        .db
        .find(
            PROFILES,
            json!({"printer_id":pid,"spoolman_spool_id":row["id"]}),
        )
        .await?;
    let profile = rows
        .iter()
        .filter(|kp| kp["nozzle_diameter"] == nozzle && kp["cali_idx"].is_i64())
        .min_by_key(|kp| integer(&kp["extruder"]) != ext)
        .unwrap_or(&Value::Null);
    let live = slot.tray(&status).and_then(|t| integer(&t["cali_idx"]));
    let idx = integer(&profile["cali_idx"])
        .or(live.filter(|_| preserve_live))
        .unwrap_or(-1);
    let table = list(&status["kprofiles"])
        .iter()
        .find(|kp| kp["slot_id"] == idx && kp["nozzle_diameter"] == nozzle)
        .unwrap_or(&Value::Null);
    let (mut filament, mut setting) = preset(string(&row["slicer_filament"]));
    if let Some(s) =
        nonempty(string(&table["setting_id"])).or_else(|| nonempty(string(&profile["setting_id"])))
    {
        let (f, _) = preset(s);
        if !f.starts_with("PFUS") {
            filament = f;
        }
        setting = s.to_owned();
    }
    let payload = json!({"tray_info_idx":filament,"tray_type":material,"tray_sub_brands":name,
        "tray_color":row["rgba"],"nozzle_temp_min":integer(&row["nozzle_temp_min"]).unwrap_or(low),
        "nozzle_temp_max":high,"setting_id":setting,"cali_idx":idx,"nozzle_diameter":nozzle,
        "kprofile_filament_id":table["filament_id"],"kprofile_setting_id":table["setting_id"]});
    if app
        .db
        .one(SLOTS, slot.key())
        .await?
        .is_some_and(|s| s["spoolman_spool_id"] == row["id"])
    {
        app.command(pid, &format!("slots/{ams}/{tray}/configure"), payload)
            .await?;
    }
    Ok(())
}
