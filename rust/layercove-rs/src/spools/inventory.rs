use super::*;
use remote::{mapped, remote_id, valid_hex};
use reqwest::Method;
use std::collections::HashMap;

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/spoolman/inventory/spools", index);
    r.get("/spoolman/inventory/spools/{spool_id}", show);
    r.post("/spoolman/inventory/spools", create);
    r.post("/spoolman/inventory/spools/bulk", create_many);
    r.patch("/spoolman/inventory/spools/{spool_id}", update);
    r.delete("/spoolman/inventory/spools/{spool_id}", delete);
    r.post("/spoolman/inventory/spools/{spool_id}/archive", archive);
    r.post("/spoolman/inventory/spools/{spool_id}/restore", restore);
    r.post(
        "/spoolman/inventory/spools/{spool_id}/reset-consumed-counter",
        reset,
    );
    r.post("/spoolman/inventory/spools/bulk-update", bulk_update);
    r.post("/spoolman/inventory/spools/bulk-delete", bulk_delete);
    r.post("/spoolman/inventory/spools/bulk-archive", bulk_archive);
    r.post("/spoolman/inventory/spools/bulk-restore", bulk_restore);
    r.post(
        "/spoolman/inventory/spools/reset-consumed-counter-bulk",
        bulk_reset,
    );
    r.patch("/spoolman/inventory/spools/{spool_id}/weight", weight);
    r.patch("/spoolman/inventory/spools/{spool_id}/tag", link_tag);
    r.get("/spoolman/inventory/filaments", filaments);
    r.patch(
        "/spoolman/inventory/filaments/{filament_id}",
        patch_filament,
    );
}

#[derive(Deserialize)]
struct Filter {
    #[serde(default)]
    include_archived: bool,
}
async fn index(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Reply {
    actor.require(READ)?;
    let raw = Spoolman::new(&app)
        .await?
        .spools(filter.include_archived)
        .await?;
    let mut profiles: HashMap<i64, Vec<Value>> = HashMap::new();
    for row in app.db.list(PROFILES).await? {
        if actor.printer(input_id(&row["printer_id"])?).is_ok() {
            profiles
                .entry(input_id(&row["spoolman_spool_id"])?)
                .or_default()
                .push(slots::profile(row));
        }
    }
    let mut locations: HashMap<String, Value> = app
        .db
        .list("locations")
        .await?
        .into_iter()
        .map(|row| (string(&row["name_key"]).to_owned(), row["id"].clone()))
        .collect();
    let mut rows = Vec::with_capacity(raw.len());
    for spool in raw {
        let Ok(mut row) = mapped(&spool) else {
            continue;
        };
        if let Some(items) = profiles.remove(&id(&row)?) {
            row["k_profiles"] = Value::Array(items);
        }
        let key = string(&row["storage_location"]).trim().to_lowercase();
        if !key.is_empty() && key.chars().count() <= 255 && !key.contains(['\n', '\r', '\0']) {
            if let Some(loc) = locations.get(&key) {
                row["location_id"] = loc.clone();
            } else {
                let mut tx = app.db.begin().await?;
                let mut loc = fields(&row, &["storage_location"]);
                crate::inventory::locations::resolve(&mut tx, &mut loc).await?;
                tx.commit().await?;
                row["location_id"] = loc["location_id"].clone();
                locations.insert(key, loc["location_id"].take());
            }
        }
        rows.push(row);
    }
    Ok(Json(Value::Array(rows)))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
) -> Reply {
    actor.require(READ)?;
    let mut row = mapped(&get_spool(&app, positive(spool)?).await?)?;
    row["k_profiles"] = slots::profiles(&app, &actor, spool).await?;
    let key = string(&row["storage_location"]).trim().to_lowercase();
    if !key.is_empty()
        && let Some(loc) = app.db.one("locations", json!({"name_key":key})).await?
    {
        row["location_id"] = loc["id"].clone();
    }
    Ok(Json(row))
}

const METADATA: [(&str, &str); 3] = [
    ("color_name", "bambu_color_name"),
    ("slicer_filament", "bambu_slicer_filament"),
    ("slicer_filament_name", "bambu_slicer_filament_name"),
];
const EDITABLE: &[&str] = &[
    "material",
    "subtype",
    "brand",
    "color_name",
    "rgba",
    "label_weight",
    "core_weight",
    "weight_used",
    "note",
    "cost_per_kg",
    "tag_uid",
    "tray_uuid",
    "storage_location",
    "location_id",
    "slicer_filament",
    "slicer_filament_name",
];

fn validate(v: &Value, create: bool) -> ApiResult<Value> {
    validate_text(
        v,
        &[
            ("material", 64),
            ("subtype", 64),
            ("brand", 128),
            ("color_name", 64),
            ("rgba", 9),
            ("note", 1000),
            ("storage_location", 255),
            ("slicer_filament", 128),
            ("slicer_filament_name", 255),
        ],
    )?;
    let mut data = fields(v, EDITABLE);
    if create {
        if !v["spoolman_filament_id"].is_null() {
            data["spoolman_filament_id"] = json!(input_id(&v["spoolman_filament_id"])?);
        } else {
            required(v, "material")?;
        }
        if v.get("label_weight").is_none() {
            data["label_weight"] = json!(1000);
        }
        if v.get("weight_used").is_none() {
            data["weight_used"] = json!(0.0);
        }
    } else if !v["tag_uid"].is_null() || !v["tray_uuid"].is_null() {
        return Err(ApiError::invalid(
            "Use PATCH /spools/{id}/tag to write tags",
        ));
    }
    if !data["material"].is_null() {
        required(&data, "material")?;
    }
    if !data["location_id"].is_null() {
        input_id(&data["location_id"])?;
    }
    if string(&v["storage_location"]).contains(['\n', '\r']) {
        return Err(ApiError::invalid("Invalid storage location"));
    }
    if let Some(color) = v["rgba"].as_str() {
        let rgb = color.strip_prefix('#').unwrap_or(color);
        if !matches!(rgb.len(), 6 | 8) || !valid_hex(rgb) {
            return Err(ApiError::invalid("Invalid RGBA color"));
        }
        data["rgba"] = json!(rgb.to_ascii_uppercase());
    }
    for (field, min, max, whole) in [
        ("label_weight", 1., 100000., true),
        ("core_weight", 0., 10000., true),
        ("weight_used", 0., 100000., false),
        ("cost_per_kg", 0., 1000000., false),
    ] {
        if data[field].is_null() && (!create || !matches!(field, "label_weight" | "weight_used")) {
            continue;
        }
        bounded(&data[field], min, max)?;
        if whole {
            int32(&data[field])?;
        }
    }
    if let (Some(used), Some(label)) = (number(&data["weight_used"]), number(&data["label_weight"]))
        && used > label
    {
        return Err(ApiError::invalid(
            "weight_used must not exceed label_weight",
        ));
    }
    Ok(data)
}
async fn resolve(app: &App, data: &mut Value) -> ApiResult<()> {
    if data.get("storage_location").is_some() || data.get("location_id").is_some() {
        let mut tx = app.db.begin().await?;
        crate::inventory::locations::resolve(&mut tx, data).await?;
        tx.commit().await?;
    }
    Ok(())
}

pub(super) fn density(material: &str) -> f64 {
    match material
        .to_ascii_uppercase()
        .split('-')
        .next()
        .unwrap_or_default()
    {
        "PETG" => 1.27,
        "ABS" | "HIPS" => 1.04,
        "ASA" => 1.07,
        "TPU" => 1.21,
        "PA" => 1.14,
        "PC" => 1.20,
        "PVA" => 1.23,
        "PP" => 0.9,
        "PET" => 1.38,
        _ => 1.24,
    }
}
async fn vendor(sm: &Spoolman, name: &str) -> ApiResult<i64> {
    if let Some(row) = sm
        .rows("vendor")
        .await?
        .iter()
        .find(|r| string(&r["name"]).trim().eq_ignore_ascii_case(name.trim()))
    {
        return remote_id(row);
    }
    remote_id(
        &sm.call(Method::POST, "vendor", json!({"name":name.trim()}))
            .await?,
    )
}
fn rgb(v: &Value) -> String {
    string(v)
        .trim_start_matches('#')
        .get(..6)
        .filter(|s| valid_hex(s))
        .unwrap_or("808080")
        .to_ascii_uppercase()
}
pub(super) async fn filament(
    sm: &Spoolman,
    data: &Value,
    existing: Option<(&Value, i64)>,
    bambu: bool,
) -> ApiResult<i64> {
    if let Some(fid) = integer(&data["spoolman_filament_id"]) {
        return Ok(fid);
    }
    let material = required(data, "material")?;
    let subtype = string(&data["subtype"]).trim();
    let brand = string(&data["brand"]).trim();
    let weight = number(&data["label_weight"]).unwrap_or(1000.);
    let color = rgb(&data["rgba"]);
    let name = format!("{material} {subtype}").trim().to_owned();
    let matches = |f: &Value| {
        string(&f["material"]).eq_ignore_ascii_case(material)
            && rgb(&f["color_hex"]) == color
            && (brand.is_empty()
                || string(&f["vendor"]["name"])
                    .trim()
                    .eq_ignore_ascii_case(brand))
            && (bambu
                || remote::subtype(string(&f["name"]), material).eq_ignore_ascii_case(subtype))
    };
    let mut data = json!({"name":name,"material":material,"color_hex":color,"weight":weight});
    if let Some((cur, owner)) = existing
        && let Ok(fid) = remote_id(cur)
    {
        if matches(cur) && number(&cur["weight"]) == Some(weight) {
            return Ok(fid);
        }
        let shared = sm
            .spools(true)
            .await?
            .iter()
            .any(|row| row["id"] != owner && row["filament"]["id"] == fid);
        if !shared {
            if !brand.is_empty() {
                data["vendor_id"] = json!(vendor(sm, brand).await?);
            }
            sm.call(Method::PATCH, &format!("filament/{fid}"), data)
                .await?;
            return Ok(fid);
        }
    }
    let rows = sm.rows("filament").await?;
    if let Some(f) = rows
        .iter()
        .find(|f| matches(f) && (existing.is_none() || number(&f["weight"]) == Some(weight)))
    {
        return remote_id(f);
    }
    if !brand.is_empty() {
        data["vendor_id"] = json!(vendor(sm, brand).await?);
    }
    data["diameter"] = json!(1.75);
    data["density"] = json!(density(material));
    if bambu && let Ok(catalog) = sm.rows("external/filament").await {
        let candidates = catalog.iter().filter(|f| {
            (string(&f["manufacturer"]).eq_ignore_ascii_case("Bambu Lab")
                || string(&f["id"]).to_lowercase().starts_with("bambulab_"))
                && string(&f["material"]).eq_ignore_ascii_case(material)
                && rgb(&f["color_hex"]) == color
        });
        if let Some(f) = candidates.min_by_key(|f| !string(&f["name"]).eq_ignore_ascii_case(&name))
        {
            if let Some(name) = nonempty(string(&f["name"])) {
                data["name"] = json!(name);
            }
            for k in ["weight", "density"] {
                if let Some(n) = number(&f[k]).filter(|x| *x > 0.) {
                    data[k] = json!(n);
                }
            }
        }
    }
    remote_id(&sm.call(Method::POST, "filament", data).await?)
}

async fn metadata(
    sm: &Spoolman,
    data: &Value,
    current: &Value,
    create: bool,
) -> ApiResult<Option<Value>> {
    let mut extra = current["extra"].as_object().cloned().unwrap_or_default();
    let mut modified = false;
    for (field, name) in METADATA {
        if let Some(v) = data.get(field)
            && (!create || !v.is_null())
        {
            if sm.ensure(name).await.is_err() {
                tracing::warn!(name, "Unable to verify Spoolman extra field");
            }
            extra.insert(name.into(), json!(json!(string(v)).to_string()));
            modified = true;
        }
    }
    if !create && (data.get("tag_uid").is_some() || data.get("tray_uuid").is_some()) {
        extra.insert("tag".into(), json!("\"\""));
        modified = true;
    }
    Ok(modified.then_some(Value::Object(extra)))
}

type Created = ApiResult<(StatusCode, Json<Value>)>;
async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Created {
    actor.require(UPDATE)?;
    create_batch(&app, &v, None).await
}
async fn create_many(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Created {
    actor.require(UPDATE)?;
    let n = v.get("quantity").map(int32).transpose()?.unwrap_or(1);
    if !(1..=50).contains(&n) {
        return Err(ApiError::invalid("quantity must be 1 to 50"));
    }
    create_batch(&app, &v["spool"], Some(n)).await
}
async fn create_batch(app: &App, v: &Value, quantity: Option<i32>) -> Created {
    let mut data = validate(v, true)?;
    let sm = Spoolman::new(app).await?;
    resolve(app, &mut data).await?;
    let fid = exclusive(app, "filaments", filament(&sm, &data, None, false)).await?;
    let remaining = number(&data["label_weight"]).unwrap_or(1000.)
        - number(&data["weight_used"]).unwrap_or_default();
    let mut body = json!({"filament_id":fid,"remaining_weight":remaining});
    if let Some(location) = nonempty(string(&data["storage_location"])) {
        body["location"] = json!(location);
    }
    if let Some(note) = nonempty(string(&data["note"])) {
        body["comment"] = json!(note);
    }
    if let Some(extra) = metadata(&sm, &data, &Value::Null, true).await? {
        body["extra"] = extra;
    }
    let mut created = Vec::new();
    let mut failures = Vec::new();
    let count = quantity.unwrap_or(1);
    for _ in 0..count {
        let mut raw = match sm.call(Method::POST, "spool", body.clone()).await {
            Ok(row) => row,
            Err(_) if quantity.is_some() => {
                failures.push("spool creation failed");
                continue;
            }
            Err(e) if e.status == StatusCode::NOT_FOUND => {
                return Err(ApiError::not_found(format!(
                    "Filament {fid} not found in Spoolman"
                )));
            }
            Err(e) => return Err(e),
        };
        if !data["cost_per_kg"].is_null() {
            match sm
                .patch(remote_id(&raw)?, json!({"price":data["cost_per_kg"]}))
                .await
            {
                Ok(row) => raw = row,
                Err(e) if e.status == StatusCode::NOT_FOUND => {
                    if quantity.is_none() {
                        let mut row = mapped(&raw)?;
                        row["warnings"] =
                            json!(["price_not_set: Spoolman rejected the price update (HTTP 404)"]);
                        changed(app).await?;
                        return Ok((StatusCode::MULTI_STATUS, Json(row)));
                    }
                }
                Err(_) if quantity.is_some() => {
                    failures.push("spool created but price update failed");
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
        created.push(mapped(&raw)?);
    }
    if created.is_empty() {
        return Err(ApiError::internal(
            "Failed to create any spools in Spoolman",
        ));
    }
    changed(app).await?;
    if !failures.is_empty() {
        return Ok((
            StatusCode::MULTI_STATUS,
            Json(
                json!({"created":created,"requested_count":count,"failed_count":failures.len(),"failures":failures}),
            ),
        ));
    }
    Ok((
        StatusCode::OK,
        Json(if quantity.is_none() {
            created.remove(0)
        } else {
            Value::Array(created)
        }),
    ))
}

async fn edit(app: &App, sm: &Spoolman, spool: i64, data: &Value) -> ApiResult<Value> {
    exclusive(app, "metadata", async {
        let current = sm.spool(spool).await?;
        let mut desired = mapped(&current)?;
        let mut patch = json!({});
        let mut update_filament = false;
        for key in ["material", "subtype", "brand", "rgba", "label_weight"] {
            if !data[key].is_null() && data[key] != desired[key] {
                desired[key] = data[key].clone();
                update_filament = true;
            }
        }
        if update_filament {
            patch["filament_id"] = json!(
                exclusive(
                    app,
                    "filaments",
                    filament(sm, &desired, Some((&current["filament"], spool)), false)
                )
                .await?
            );
        }
        if let Some(used) = number(&data["weight_used"]) {
            patch["remaining_weight"] =
                json!((number(&desired["label_weight"]).unwrap_or(1000.) - used).max(0.));
        }
        if let Some(note) = data["note"].as_str() {
            patch["comment"] = json!(nonempty(note));
        }
        if let Some(loc) = data.get("storage_location") {
            patch["location"] = loc.clone();
        }
        if !data["cost_per_kg"].is_null() {
            patch["price"] = data["cost_per_kg"].clone();
        }
        if let Some(extra) = metadata(sm, data, &current, false).await? {
            patch["extra"] = extra;
        }
        if patch == json!({}) {
            return mapped(&current);
        }
        mapped(&sm.patch(spool, patch).await?)
    })
    .await
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    positive(spool)?;
    let mut data = validate(&v, false)?;
    let sm = Spoolman::new(&app).await?;
    resolve(&app, &mut data).await?;
    let out = edit(&app, &sm, spool, &data).await?;
    changed(&app).await?;
    Ok(Json(out))
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Delete,
    Archive,
    Restore,
    Reset,
    Edit,
}
impl Action {
    fn counter(self) -> &'static str {
        match self {
            Self::Delete => "deleted",
            Self::Archive => "archived",
            Self::Restore => "restored",
            Self::Reset => "reset",
            Self::Edit => "updated",
        }
    }
    async fn apply(self, app: &App, sm: &Spoolman, spool: i64, data: &Value) -> ApiResult<Value> {
        positive(spool)?;
        match self {
            Self::Delete => {
                sm.call(Method::DELETE, &format!("spool/{spool}"), Value::Null)
                    .await?;
                Ok(json!({"status":"deleted"}))
            }
            Self::Edit => edit(app, sm, spool, data).await,
            Self::Reset => mapped(&sm.patch(spool, json!({"used_weight":0})).await?),
            Self::Archive | Self::Restore => mapped(
                &sm.patch(spool, json!({"archived":self==Self::Archive}))
                    .await?,
            ),
        }
    }
}

async fn bulk(app: &App, v: &Value, action: Action) -> Reply {
    let key = if action == Action::Reset {
        "spool_ids"
    } else {
        "ids"
    };
    let ids = list(&v[key]);
    if ids.is_empty() || ids.len() > 500 || ids.iter().any(|id| !id.is_i64()) {
        return Err(ApiError::new(
            if action == Action::Reset { 400 } else { 422 },
            format!("{key} must contain 1 to 500 integers"),
        ));
    }
    let mut data = if action == Action::Edit {
        validate(&v["update"], false)?
    } else {
        Value::Null
    };
    if data == json!({}) {
        return Err(ApiError::bad("update must include at least one field"));
    }
    let sm = Spoolman::new(app).await?;
    if action == Action::Edit {
        resolve(app, &mut data).await?;
    }
    let mut count = 0;
    let mut errors = Vec::new();
    for sid in ids.iter().filter_map(Value::as_i64) {
        match action.apply(app, &sm, sid, &data).await {
            Ok(_) => count += 1,
            Err(e) => errors.push(json!({"id":sid,"detail":e.detail,"status":e.status.as_u16()})),
        }
    }
    if count > 0 {
        changed(app).await?;
    }
    let mut response = json!({(action.counter()):count});
    if action != Action::Reset {
        response["errors"] = Value::Array(errors);
    }
    Ok(Json(response))
}

macro_rules! actions {
    ($action:ident,$one:ident,$many:ident) => {
        async fn $one(
            Extension(app): Extension<App>,
            Extension(actor): Extension<Actor>,
            Path(spool): Path<i64>,
        ) -> Reply {
            actor.require(UPDATE)?;
            positive(spool)?;
            let sm = Spoolman::new(&app).await?;
            let out = Action::$action
                .apply(&app, &sm, spool, &Value::Null)
                .await?;
            changed(&app).await?;
            Ok(Json(out))
        }
        async fn $many(
            Extension(app): Extension<App>,
            Extension(actor): Extension<Actor>,
            Json(v): Json<Value>,
        ) -> Reply {
            actor.require(UPDATE)?;
            bulk(&app, &v, Action::$action).await
        }
    };
}
actions!(Archive, archive, bulk_archive);
actions!(Restore, restore, bulk_restore);
actions!(Reset, reset, bulk_reset);
actions!(Delete, delete, bulk_delete);
async fn bulk_update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    bulk(&app, &v, Action::Edit).await
}
async fn weight(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    positive(spool)?;
    let grams = bounded(&v["weight_grams"], 0., 100000.)?;
    let reply = Spoolman::new(&app)
        .await?
        .weigh(spool, grams, false)
        .await?;
    changed(&app).await?;
    Ok(Json(reply))
}
async fn link_tag(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(spool): Path<i64>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    positive(spool)?;
    validate_text(&v, &[("tray_uuid", 32), ("tag_uid", 30)])?;
    for (field, min) in [("tray_uuid", 32), ("tag_uid", 8)] {
        if let Some(tag) = v[field].as_str()
            && (!valid_hex(tag) || tag.len() < min || tag.bytes().all(|b| b == b'0'))
        {
            return Err(ApiError::invalid("Invalid tag"));
        }
    }
    let tag = nonempty(string(&v["tray_uuid"]))
        .or_else(|| nonempty(string(&v["tag_uid"])))
        .ok_or_else(|| ApiError::invalid("tag_uid or tray_uuid is required"))?;
    let row = Spoolman::new(&app)
        .await?
        .bind(&app, spool, tag, false)
        .await?;
    changed(&app).await?;
    Ok(Json(mapped(&row)?))
}

fn normalize(row: &Value) -> Option<Value> {
    let id = remote_id(row).ok()?;
    let vendor = &row["vendor"];
    let vendor = remote_id(vendor).ok().map(
        |id| json!({"id":id,"name":nonempty(string(&vendor["name"]).trim()).unwrap_or("Unknown")}),
    );
    Some(json!({"id":id,"name":string(&row["name"]),"vendor":vendor,
        "color_hex":nonempty(string(&row["color_hex"])),"color_name":nonempty(string(&row["color_name"])),
        "material":nonempty(string(&row["material"])),"weight":number(&row["weight"]).map(|n|n as i64).filter(|n|*n!=0),
        "spool_weight":number(&row["spool_weight"])}))
}
async fn filaments(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require(READ)?;
    let rows = Spoolman::new(&app).await?.get("filament").await?;
    Ok(Json(Value::Array(
        list(&rows).iter().filter_map(normalize).collect(),
    )))
}

async fn patch_filament(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
    Json(v): Json<Value>,
) -> Reply {
    actor.require(UPDATE)?;
    positive(fid)?;
    validate_text(&v, &[("name", 200)])?;
    if !v["name"].is_null() {
        required(&v, "name")?;
    }
    let keep = boolean(&v, "keep_existing_spools", false)?;
    if keep || !v["spool_weight"].is_null() {
        bounded(&v["spool_weight"], 0., 10_000.)?;
    }
    let sm = Spoolman::new(&app).await?;
    let path = format!("filament/{fid}");
    let body = fields(&v, &["name", "spool_weight"]);
    exclusive(&app, "filaments", async {
        let current = sm.get(&path).await?;
        if body == json!({}) {
            return Ok(Json(
                normalize(&current).ok_or_else(|| ApiError::not_found("Filament not found"))?,
            ));
        }
        let updated = sm.call(Method::PATCH, &path, body).await?;
        if v.get("spool_weight").is_some() {
            let stamp = if keep {
                json!(number(&current["spool_weight"]))
            } else {
                v["spool_weight"].clone()
            };
            let mut attempted = 0;
            let mut succeeded = 0;
            for row in sm.spools(false).await? {
                if row["filament"]["id"] != fid
                    || (keep && (!row["spool_weight"].is_null() || stamp.is_null()))
                    || (!keep && stamp.is_null() && row["spool_weight"].is_null())
                {
                    continue;
                }
                attempted += 1;
                if sm
                    .patch(remote_id(&row)?, json!({"spool_weight":stamp}))
                    .await
                    .is_ok()
                {
                    succeeded += 1;
                }
            }
            if attempted != succeeded {
                let operation = if keep {
                    "spool_weight stamp (option A)"
                } else if stamp.is_null() {
                    "spool_weight clear (option B null)"
                } else {
                    "spool_weight stamp (option B)"
                };
                return Err(ApiError::new(
                    502,
                    format!(
                        "{operation} partially applied: {succeeded}/{attempted} spools updated"
                    ),
                ));
            }
        }
        Ok(Json(normalize(&updated).ok_or_else(|| {
            ApiError::new(502, "Spoolman returned malformed filament data")
        })?))
    })
    .await
}
