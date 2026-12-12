use super::*;

pub(super) fn routes(r: &mut Router) {
    r.get("/inventory/spools", list);
    r.get("/inventory/spools/by-tag", by_tag);
    r.get("/inventory/spools/{spool_id}", show);
    r.post("/inventory/spools", create);
    r.post("/inventory/spools/bulk", create_bulk);
    r.patch("/inventory/spools/{spool_id}", update);
    r.delete("/inventory/spools/{spool_id}", delete);
    r.post("/inventory/spools/{spool_id}/archive", archive);
    r.post("/inventory/spools/{spool_id}/restore", restore);
    r.post("/inventory/spools/{spool_id}/reset-consumed-counter", reset);
    r.post("/inventory/spools/reset-consumed-counter-bulk", reset_bulk);
    r.post("/inventory/spools/bulk-update", update_bulk);
    r.post("/inventory/spools/bulk-delete", delete_bulk);
    r.post("/inventory/spools/bulk-archive", archive_bulk);
    r.post("/inventory/spools/bulk-restore", restore_bulk);
    r.patch("/inventory/spools/{spool_id}/link-tag", link);
    r.get("/inventory/spools/{spool_id}/k-profiles", profiles);
    r.put("/inventory/spools/{spool_id}/k-profiles", replace_profiles);
}

const WRITABLE: &[&str] = &[
    "material",
    "subtype",
    "color_name",
    "rgba",
    "extra_colors",
    "effect_type",
    "brand",
    "label_weight",
    "core_weight",
    "core_weight_catalog_id",
    "weight_used",
    "slicer_filament",
    "slicer_filament_name",
    "nozzle_temp_min",
    "nozzle_temp_max",
    "note",
    "tag_uid",
    "tray_uuid",
    "data_origin",
    "tag_type",
    "cost_per_kg",
    "weight_locked",
    "category",
    "low_stock_threshold_pct",
    "storage_location",
    "location_id",
];

pub(super) fn payload(input: &Value, creating: bool) -> ApiResult<Value> {
    if !input.is_object() {
        return Err(invalid("spool"));
    }
    let mut row = fields(input, WRITABLE);
    if creating {
        row = overlay(
            json!({"label_weight":1000,"core_weight":250,"weight_used":0.0,"weight_locked":false}),
            row,
        );
        for key in ["last_scale_weight", "last_weighed_at"] {
            if let Some(v) = input.get(key) {
                row[key] = v.clone();
            }
        }
        if let Some(s) = row["last_weighed_at"].as_str()
            && !csv_io::valid_date(s)
        {
            return Err(invalid("last_weighed_at"));
        }
    } else if row.get("weight_used").is_some() && row.get("weight_locked").is_none() {
        row["weight_locked"] = json!(true);
    }
    if creating || row.get("material").is_some() {
        required(&row, "material")?;
    }
    for k in [
        "weight_locked",
        "weight_used",
        "label_weight",
        "core_weight",
    ] {
        if row.get(k).is_some_and(Value::is_null) {
            return Err(invalid(k));
        }
    }
    validate_text(
        &row,
        &[
            ("material", 50),
            ("subtype", 50),
            ("color_name", 100),
            ("brand", 100),
            ("slicer_filament", 50),
            ("slicer_filament_name", 100),
            ("note", 500),
            ("tag_uid", 32),
            ("tray_uuid", 32),
            ("data_origin", 20),
            ("tag_type", 20),
            ("category", 50),
            ("storage_location", 255),
            ("last_weighed_at", 64),
        ],
    )?;
    validate_numbers(
        &row,
        &[
            "label_weight",
            "core_weight",
            "core_weight_catalog_id",
            "nozzle_temp_min",
            "nozzle_temp_max",
            "low_stock_threshold_pct",
            "location_id",
            "last_scale_weight",
        ],
        &["weight_used", "cost_per_kg"],
    )?;
    if row.get("weight_locked").is_some_and(|v| !v.is_boolean()) {
        return Err(invalid("weight_locked"));
    }
    if row["cost_per_kg"].as_f64().is_some_and(|n| n < 0.) {
        return Err(invalid("cost_per_kg"));
    }
    if row["location_id"].as_i64().is_some_and(|n| n <= 0) {
        return Err(invalid("location_id"));
    }
    if row["low_stock_threshold_pct"]
        .as_i64()
        .is_some_and(|n| !(1..=99).contains(&n))
    {
        return Err(invalid("low_stock_threshold_pct"));
    }
    if !row["rgba"].is_null()
        && !row["rgba"]
            .as_str()
            .is_some_and(|s| s.len() == 8 && valid_hex(s))
    {
        return Err(invalid("rgba"));
    }
    normalize_colors(&mut row)?;
    Ok(row)
}

pub(super) fn hydrate(rows: &mut [Value], profiles: Vec<Value>, actor: &Actor) {
    let mut by_spool: HashMap<i64, Vec<Value>> = HashMap::new();
    for p in profiles {
        if accessible(actor, &p)
            && let Some(sid) = p["spool_id"].as_i64()
        {
            by_spool.entry(sid).or_default().push(p);
        }
    }
    for row in rows {
        row["k_profiles"] = Value::Array(
            row["id"]
                .as_i64()
                .and_then(|i| by_spool.remove(&i))
                .unwrap_or_default(),
        );
    }
}

pub(super) async fn with_profiles(tx: &mut Tx, actor: &Actor, mut row: Value) -> ApiResult<Value> {
    let profiles = tx
        .find("spool_k_profile", json!({"spool_id":id(&row)?}))
        .await?;
    hydrate(std::slice::from_mut(&mut row), profiles, actor);
    Ok(row)
}

#[derive(Deserialize, Default)]
struct Filter {
    #[serde(default)]
    include_archived: bool,
    tag_uid: Option<String>,
    tray_uuid: Option<String>,
}

pub(super) async fn sorted(app: &App, archived: bool) -> ApiResult<Vec<Value>> {
    let mut rows = if archived {
        app.db.list("spool").await?
    } else {
        app.db.find("spool", json!({"archived_at":null})).await?
    };
    sort_by(&mut rows, &["material", "brand", "color_name"]);
    Ok(rows)
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Response {
    actor.require(READ)?;
    let mut rows = sorted(&app, filter.include_archived).await?;
    hydrate(&mut rows, app.db.list("spool_k_profile").await?, &actor);
    Ok(Json(Value::Array(rows)))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
) -> Response {
    actor.require(READ)?;
    let row = app
        .db
        .one("spool", json!({"id":sid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Spool not found"))?;
    load_profiles(&app, &actor, row).await
}

async fn load_profiles(app: &App, actor: &Actor, mut row: Value) -> Response {
    let profiles = app
        .db
        .find("spool_k_profile", json!({"spool_id":id(&row)?}))
        .await?;
    hydrate(std::slice::from_mut(&mut row), profiles, actor);
    Ok(Json(row))
}

pub(super) fn normalize_tag(s: &str, uuid: bool) -> String {
    let mut hex: String = s
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if uuid {
        hex.truncate(32);
    } else if hex.len() > 16 {
        hex.drain(..hex.len() - 16);
    }
    hex
}

async fn by_tag(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Response {
    if !actor.has(UPDATE) {
        actor.require(READ)?;
    }
    let uuid = normalize_tag(filter.tray_uuid.as_deref().unwrap_or_default(), true);
    let uid = normalize_tag(filter.tag_uid.as_deref().unwrap_or_default(), false);
    if uuid.is_empty() && uid.is_empty() {
        return Err(ApiError::bad("Provide tray_uuid and/or tag_uid"));
    }
    let rows = app.db.list("spool").await?;
    for (key, tag) in [("tray_uuid", uuid), ("tag_uid", uid)] {
        if !tag.is_empty()
            && let Some(row) = rows
                .iter()
                .filter(|r| {
                    (filter.include_archived || r["archived_at"].is_null())
                        && text(r, key).eq_ignore_ascii_case(&tag)
                })
                .min_by_key(|r| r["id"].as_i64())
        {
            return load_profiles(&app, &actor, row.clone()).await;
        }
    }
    Err(ApiError::not_found("Spool not found"))
}

async fn link(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    if !input.is_object() {
        return Err(invalid("tag"));
    }
    validate_text(&input, &[("tag_type", 20), ("data_origin", 20)])?;
    let mut tx = app.db.begin().await?;
    if !spool(&mut tx, sid).await?["archived_at"].is_null() {
        return Err(ApiError::bad("Cannot link tag to archived spool"));
    }
    let mut changes = json!({});
    if input.get("data_origin").is_none() {
        changes["data_origin"] = json!("nfc_link");
    }
    for key in ["tag_type", "data_origin"] {
        if !input[key].is_null() {
            changes[key] = input[key].clone();
        }
    }
    let rows = tx.list("spool").await?;
    for (key, label) in [("tag_uid", "Tag UID"), ("tray_uuid", "Tray UUID")] {
        if input[key].is_null() {
            continue;
        }
        let raw = input[key].as_str().ok_or_else(|| invalid(key))?.trim();
        if raw.is_empty() {
            changes[key] = Value::Null;
            continue;
        }
        let tag = normalize_tag(raw, key == "tray_uuid");
        if tag.is_empty() {
            return Err(ApiError::invalid(format!(
                "{key} must contain hexadecimal characters"
            )));
        }
        if !tag.len().is_multiple_of(2) {
            return Err(ApiError::invalid(format!(
                "{key} must have an even number of hex characters"
            )));
        }
        if key == "tray_uuid" && tag.len() != 32 {
            return Err(ApiError::invalid(
                "tray_uuid must be exactly 32 hex characters",
            ));
        }
        for r in &rows {
            if r["id"] == sid || !text(r, key).eq_ignore_ascii_case(&tag) {
                continue;
            }
            if r["archived_at"].is_null() {
                return Err(ApiError::conflict(format!(
                    "{label} already linked to another active spool"
                )));
            }
            tx.update("spool", id(r)?, json!({(key):null})).await?;
        }
        changes[key] = Value::String(tag);
    }
    finish_update(&app, &actor, tx, sid, changes).await
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    let mut rows = insert(&app, &input, 1).await?;
    Ok(Json(rows.remove(0)))
}

#[derive(Deserialize)]
struct BulkCreate {
    spool: Value,
    quantity: Option<u32>,
}

async fn create_bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<BulkCreate>,
) -> Response {
    actor.require(UPDATE)?;
    let count = input.quantity.unwrap_or(1);
    if !(1..=100).contains(&count) {
        return Err(invalid("quantity"));
    }
    Ok(Json(Value::Array(insert(&app, &input.spool, count).await?)))
}

async fn insert(app: &App, input: &Value, count: u32) -> ApiResult<Vec<Value>> {
    let mut data = payload(input, true)?;
    let mut tx = app.db.begin().await?;
    locations::resolve(&mut tx, &mut data).await?;
    let mut rows = Vec::new();
    for _ in 0..count {
        let mut row = tx.insert("spool", data.clone()).await?;
        row["k_profiles"] = json!([]);
        rows.push(row);
    }
    tx.commit().await?;
    changed(app).await?;
    Ok(rows)
}

async fn finish_update(app: &App, actor: &Actor, mut tx: Tx, sid: i64, changes: Value) -> Response {
    let row = if changes == json!({}) {
        spool(&mut tx, sid).await?
    } else {
        tx.update("spool", sid, changes).await?
    };
    let row = with_profiles(&mut tx, actor, row).await?;
    tx.commit().await?;
    changed(app).await?;
    Ok(Json(row))
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    let mut changes = payload(&input, false)?;
    let mut tx = app.db.begin().await?;
    spool(&mut tx, sid).await?;
    locations::resolve(&mut tx, &mut changes).await?;
    finish_update(&app, &actor, tx, sid, changes).await
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
) -> Response {
    actor.require(UPDATE)?;
    let mut tx = app.db.begin().await?;
    spool(&mut tx, sid).await?;
    tx.delete("spool", sid).await?;
    tx.commit().await?;
    changed(&app).await?;
    Ok(deleted())
}

async fn archive(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
) -> Response {
    actor.require(UPDATE)?;
    finish_update(
        &app,
        &actor,
        app.db.begin().await?,
        sid,
        json!({"archived_at":now()}),
    )
    .await
}
async fn restore(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
) -> Response {
    actor.require(UPDATE)?;
    finish_update(
        &app,
        &actor,
        app.db.begin().await?,
        sid,
        json!({"archived_at":null}),
    )
    .await
}
async fn reset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
) -> Response {
    actor.require(UPDATE)?;
    let mut tx = app.db.begin().await?;
    let row = spool(&mut tx, sid).await?;
    finish_update(
        &app,
        &actor,
        tx,
        sid,
        json!({"weight_used_baseline":row["weight_used"]}),
    )
    .await
}

#[derive(Deserialize)]
struct Batch {
    ids: Vec<i64>,
    update: Option<Value>,
}

enum Mutation {
    Update(Value),
    Delete,
    Archive,
    Restore,
    Reset,
}
async fn bulk(app: &App, actor: &Actor, ids: Vec<i64>, mut action: Mutation) -> Response {
    actor.require(UPDATE)?;
    if !matches!(action, Mutation::Reset) && !(1..=500).contains(&ids.len()) {
        return Err(invalid("ids"));
    }
    let mut tx = app.db.begin().await?;
    if let Mutation::Update(changes) = &mut action {
        *changes = payload(changes, false)?;
        if *changes == json!({}) {
            return Err(ApiError::bad("update must include at least one field"));
        }
        locations::resolve(&mut tx, changes).await?;
    }
    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    let mut already = Vec::new();
    let mut count = 0;
    let time = now();
    for sid in ids {
        if seen.contains(&sid) {
            continue;
        }
        let Some(row) = tx.one("spool", json!({"id":sid})).await? else {
            missing.push(sid);
            continue;
        };
        seen.insert(sid);
        let change = match &action {
            Mutation::Update(changes) => changes.clone(),
            Mutation::Delete => {
                tx.delete("spool", sid).await?;
                count += 1;
                continue;
            }
            Mutation::Archive if row["archived_at"].is_null() => json!({"archived_at":time}),
            Mutation::Restore if !row["archived_at"].is_null() => json!({"archived_at":null}),
            Mutation::Reset => json!({"weight_used_baseline":row["weight_used"]}),
            _ => {
                already.push(sid);
                continue;
            }
        };
        tx.update("spool", sid, change).await?;
        count += 1;
    }
    tx.commit().await?;
    if count > 0 {
        changed(app).await?;
    }
    Ok(Json(match action {
        Mutation::Delete => json!({"deleted":count,"not_found":missing}),
        Mutation::Update(_) => json!({"updated":count,"not_found":missing}),
        Mutation::Archive => {
            json!({"archived":count,"already_archived":already,"not_found":missing})
        }
        Mutation::Restore => json!({"restored":count,"already_active":already,"not_found":missing}),
        Mutation::Reset => json!({"reset":count}),
    }))
}
async fn update_bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(b): Json<Batch>,
) -> Response {
    bulk(
        &app,
        &actor,
        b.ids,
        Mutation::Update(b.update.ok_or_else(|| invalid("update"))?),
    )
    .await
}
async fn delete_bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(b): Json<Batch>,
) -> Response {
    bulk(&app, &actor, b.ids, Mutation::Delete).await
}
async fn archive_bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(b): Json<Batch>,
) -> Response {
    bulk(&app, &actor, b.ids, Mutation::Archive).await
}
async fn restore_bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(b): Json<Batch>,
) -> Response {
    bulk(&app, &actor, b.ids, Mutation::Restore).await
}
async fn reset_bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    let ids = input["spool_ids"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or_else(|| ApiError::bad("spool_ids must be a non-empty list"))?;
    let ids = ids
        .iter()
        .map(|x| {
            x.as_i64()
                .ok_or_else(|| ApiError::bad("spool_ids must contain integers"))
        })
        .collect::<ApiResult<Vec<_>>>()?;
    bulk(&app, &actor, ids, Mutation::Reset).await
}

async fn profiles(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
) -> Response {
    actor.require(READ)?;
    let mut rows = app
        .db
        .find("spool_k_profile", json!({"spool_id":sid}))
        .await?;
    rows.retain(|row| accessible(&actor, row));
    Ok(Json(Value::Array(rows)))
}

async fn replace_profiles(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(sid): Path<i64>,
    Json(input): Json<Vec<Value>>,
) -> Response {
    actor.require(UPDATE)?;
    let mut tx = app.db.begin().await?;
    spool(&mut tx, sid).await?;
    for previous in tx.find("spool_k_profile", json!({"spool_id":sid})).await? {
        if accessible(&actor, &previous) {
            tx.delete("spool_k_profile", id(&previous)?).await?;
        }
    }
    let mut rows = Vec::new();
    for p in input {
        let pid = p["printer_id"]
            .as_i64()
            .ok_or_else(|| invalid("printer_id"))?;
        actor.printer(pid)?;
        if !p["k_value"].is_number() {
            return Err(invalid("k_value"));
        }
        validate_numbers(&p, &["extruder", "cali_idx"], &[])?;
        validate_text(
            &p,
            &[
                ("nozzle_diameter", 10),
                ("nozzle_type", 50),
                ("name", 100),
                ("setting_id", 50),
            ],
        )?;
        let data = overlay(
            json!({"spool_id":sid,"extruder":0,"nozzle_diameter":"0.4"}),
            fields(
                &p,
                &[
                    "printer_id",
                    "extruder",
                    "nozzle_diameter",
                    "nozzle_type",
                    "k_value",
                    "name",
                    "cali_idx",
                    "setting_id",
                ],
            ),
        );
        tx.get("printers", pid).await?;
        rows.push(tx.insert("spool_k_profile", data).await?);
    }
    tx.commit().await?;
    Ok(Json(Value::Array(rows)))
}
