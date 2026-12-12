use super::*;
use super::{preset, rfid};
pub use rfid::worker;

pub(super) fn routes(r: &mut Router) {
    r.get("/inventory/assignments", list);
    r.post("/inventory/assignments", assign);
    r.delete(
        "/inventory/assignments/{printer_id}/{ams_id}/{tray_id}",
        unassign,
    );
    r.post("/inventory/spools/from-slot", from_slot);
}

#[derive(Clone, Copy, Deserialize, serde::Serialize, PartialEq, Eq, Hash)]
pub(super) struct Slot {
    pub printer_id: i64,
    pub ams_id: i64,
    pub tray_id: i64,
}
impl Slot {
    pub fn read(row: &Value) -> ApiResult<Self> {
        let int = |key: &str| row[key].as_i64().ok_or_else(|| invalid(key));
        Ok(Self {
            printer_id: int("printer_id")?,
            ams_id: int("ams_id")?,
            tray_id: int("tray_id")?,
        })
    }
    pub fn valid(self) -> bool {
        matches!(
            (self.ams_id, self.tray_id),
            (0..=3, 0..=3) | (128..=135, 0) | (255, 0..=1)
        )
    }
    pub fn key(self) -> String {
        format!(
            "_inventory:slot:{}:{}:{}",
            self.printer_id, self.ams_id, self.tray_id
        )
    }
    pub fn observed_key(self) -> String {
        format!(
            "_inventory:observed:{}:{}:{}",
            self.printer_id, self.ams_id, self.tray_id
        )
    }
    pub fn event(self, kind: &str) -> Value {
        let mut v = json!(self);
        v["type"] = json!(kind);
        v
    }
    pub async fn save(
        self,
        tx: &mut Tx,
        sid: i64,
        live: Option<&Value>,
        pending: bool,
    ) -> ApiResult<Value> {
        tx.delete_where("spool_assignment", json!(self)).await?;
        let mut row = json!(self);
        row["spool_id"] = json!(sid);
        // SQLite can reuse the deleted row ID even for the same spool.
        row["created_at"] = json!(now());
        row["fingerprint_color"] = json!(live.map(|s| text(s, "tray_color")));
        row["fingerprint_type"] = json!(live.map(|s| text(s, "tray_type")));
        let row = tx.insert("spool_assignment", row).await?;
        if pending {
            // After a reconnect the loaded tray can look exactly like the
            // last snapshot taken before this assignment was made.
            tx.delete_where("app_metadata", json!({"key":self.observed_key()}))
                .await?;
            tx.set_setting(&self.key(), &id(&row)?.to_string()).await?;
        } else {
            tx.delete_where("settings", json!({"key":self.key()}))
                .await?;
        }
        Ok(row)
    }
}

pub(super) fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub(super) fn units(status: &Value) -> &[Value] {
    if status["ams"].is_array() {
        array(&status["ams"])
    } else {
        array(&status["ams"]["ams"])
    }
}
fn unit(status: &Value, ams: i64) -> Option<&Value> {
    units(status).iter().find(|r| number(&r["id"]) == Some(ams))
}
pub(super) fn tray(status: &Value, slot: Slot) -> Option<&Value> {
    if slot.ams_id == 255 {
        return array(&status["vt_tray"])
            .iter()
            .find(|t| number(&t["id"]).unwrap_or(254) == slot.tray_id.saturating_add(254));
    }
    let trays = if slot.ams_id == 0 && status["ams"]["tray"].is_array() {
        array(&status["ams"]["tray"])
    } else {
        array(&unit(status, slot.ams_id)?["tray"])
    };
    trays
        .iter()
        .find(|t| number(&t["id"]) == Some(slot.tray_id))
}
pub(super) fn active(status: &Value) -> bool {
    matches!(
        text(status, "state").to_ascii_uppercase().as_str(),
        "RUNNING" | "PRINTING" | "PAUSE" | "PAUSED" | "PREPARE" | "PREPARING" | "SLICING"
    )
}

#[derive(Deserialize)]
struct Filter {
    printer_id: Option<i64>,
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Response {
    actor.require("inventory:view_assignments")?;
    let mut rows = if let Some(pid) = filter.printer_id {
        actor.printer(pid)?;
        app.db
            .find("spool_assignment", json!({"printer_id":pid}))
            .await?
    } else {
        app.db.list("spool_assignment").await?
    };
    rows.retain(|r| accessible(&actor, r));
    if rows.is_empty() {
        return Ok(Json(json!([])));
    }
    let mut spools = app.db.list("spool").await?;
    spools::hydrate(&mut spools, app.db.list("spool_k_profile").await?, &actor);
    let mut spool_map = HashMap::new();
    for row in spools {
        spool_map.insert(id(&row)?, row);
    }
    let mut printers = HashMap::new();
    let mut labels = HashMap::new();
    for label in app.db.list("ams_labels").await? {
        labels.insert(
            text(&label, "ams_serial_number").to_owned(),
            label["label"].clone(),
        );
    }
    for row in &mut rows {
        let slot = Slot::read(row)?;
        let pid = slot.printer_id;
        let (name, state) = match printers.entry(pid) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert((
                app.db.get("printers", pid).await?["name"].clone(),
                app.status(pid).await?,
            )),
        };
        let serial = unit(state, slot.ams_id)
            .and_then(|u| {
                ["sn", "serial_number"]
                    .into_iter()
                    .map(|k| text(u, k))
                    .find(|s| !s.is_empty())
            })
            .map(str::to_owned)
            .unwrap_or_else(|| format!("p{}a{}", pid, slot.ams_id));
        row["ams_label"] = labels.get(&serial).cloned().unwrap_or_default();
        row["printer_name"] = name.clone();
        row["spool"] = row["spool_id"]
            .as_i64()
            .and_then(|sid| spool_map.get(&sid))
            .cloned()
            .unwrap_or_default();
        row["configured"] = json!(false);
        let marker = app.db.setting(&slot.key()).await?;
        row["pending_config"] = json!(pending_for(row, marker.as_deref()));
    }
    Ok(Json(Value::Array(rows)))
}

pub(super) fn pending_for(row: &Value, marker: Option<&str>) -> bool {
    marker
        .and_then(|v| v.parse::<i64>().ok())
        .is_some_and(|id| row["id"] == id)
}

async fn assign(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    let slot = Slot::read(&input)?;
    actor.printer(slot.printer_id)?;
    if !slot.valid() {
        return Err(invalid("slot"));
    }
    let sid = input["spool_id"]
        .as_i64()
        .ok_or_else(|| invalid("spool_id"))?;
    let status = app.status(slot.printer_id).await?;
    let live = tray(&status, slot);
    let mut tx = app.db.begin().await?;
    let row = spool(&mut tx, sid).await?;
    if !row["archived_at"].is_null() {
        return Err(ApiError::bad("Cannot assign an archived spool"));
    }
    let row = spools::with_profiles(&mut tx, &actor, row).await?;
    let printer = tx.get("printers", slot.printer_id).await?;
    let pending = status["connected"] != true
        || live.is_some_and(|t| matches!(number(&t["state"]), Some(9 | 10)));
    let mut response = slot.save(&mut tx, sid, live, pending).await?;
    tx.commit().await?;
    let configured = if pending || printer["provider"] != "bambu" {
        false
    } else {
        preset::apply(&app, Some(&actor), slot, &row, &status, &response).await
    };
    response["printer_name"] = printer["name"].clone();
    response["spool"] = row;
    response["configured"] = json!(configured);
    response["pending_config"] = json!(pending_for(
        &response,
        app.db.setting(&slot.key()).await?.as_deref()
    ));
    response["ams_label"] = Value::Null;
    app.publish(slot.event("spool_assignment_changed")).await?;
    Ok(Json(response))
}

async fn unassign(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(slot): Path<Slot>,
) -> Response {
    actor.require(UPDATE)?;
    actor.printer(slot.printer_id)?;
    let mut tx = app.db.begin().await?;
    if tx.delete_where("spool_assignment", json!(slot)).await? == 0 {
        return Err(ApiError::not_found("Assignment not found"));
    }
    tx.delete_where("settings", json!({"key":slot.key()}))
        .await?;
    tx.commit().await?;
    app.publish(slot.event("spool_assignment_changed")).await?;
    Ok(deleted())
}

async fn from_slot(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(slot): Json<Slot>,
) -> Response {
    actor.require(UPDATE)?;
    actor.printer(slot.printer_id)?;
    let status = app.status(slot.printer_id).await?;
    if status["connected"] != true {
        return Err(ApiError::not_found(
            "Printer not connected or no state available",
        ));
    }
    let live = tray(&status, slot)
        .filter(|t| !text(t, "tray_type").is_empty())
        .ok_or_else(|| ApiError::bad("Slot is empty or has no readable tray data"))?;
    if !rfid::valid(live) {
        return Err(ApiError::bad("Slot has no RFID tag"));
    }
    let mut tx = app.db.begin().await?;
    tx.get("printers", slot.printer_id).await?;
    let data = rfid::spool_fields(&mut tx, live).await?;
    let mut row = tx.insert("spool", data).await?;
    row["k_profiles"] = json!([]);
    slot.save(&mut tx, id(&row)?, Some(live), false).await?;
    preset::remember(
        &mut tx,
        slot,
        &row,
        text(live, "tray_info_idx"),
        text(live, "tray_sub_brands"),
    )
    .await?;
    tx.commit().await?;
    changed(&app).await?;
    let mut event = slot.event("spool_auto_assigned");
    event["spool_id"] = row["id"].clone();
    app.publish(event).await?;
    Ok(Json(row))
}
