use super::*;

pub(super) const COPY_FIELDS: &[&str] = &[
    "name",
    "quantity_needed",
    "unit_price",
    "sourcing_url",
    "stl_filename",
    "remarks",
    "sort_order",
];
pub(super) const EXPORT: &[&str] = &[
    "name",
    "quantity_needed",
    "quantity_acquired",
    "unit_price",
    "sourcing_url",
    "stl_filename",
    "remarks",
];

pub(super) fn complete(item: &Value) -> bool {
    item["quantity_acquired"].as_i64().unwrap_or_default()
        >= item["quantity_needed"].as_i64().unwrap_or(1)
}

pub(super) fn validate(data: &Value) -> ApiResult<()> {
    validate_fields(
        data,
        &["name", "sourcing_url", "stl_filename", "remarks"],
        Value::is_string,
    )?;
    validate_fields(
        data,
        &["quantity_needed", "quantity_acquired", "archive_id"],
        Value::is_i64,
    )?;
    validate_fields(data, &["unit_price"], Value::is_number)
}

pub(super) async fn items(app: &App, pid: i64) -> ApiResult<Vec<Value>> {
    let mut items = app.db.find(BOM, json!({"project_id":pid})).await?;
    items.sort_by_key(|r| (r["sort_order"].as_i64(), r["id"].as_i64()));
    Ok(items)
}

fn present(mut row: Value, name: Option<&Value>) -> Value {
    row["archive_name"] = name.cloned().unwrap_or(Value::Null);
    row["is_complete"] = json!(complete(&row));
    row
}

pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    actor.require("projects:read")?;
    project(&app, pid).await?;
    let mut out = Vec::new();
    let mut names = HashMap::new();
    for row in items(&app, pid).await? {
        let name = if let Some(aid) = row["archive_id"].as_i64() {
            if let std::collections::hash_map::Entry::Vacant(slot) = names.entry(aid) {
                let a = app.db.one(ARCHIVES, json!({"id":aid})).await?;
                slot.insert(
                    a.filter(|a| allowed_printer(&actor, a))
                        .map(|mut a| a["print_name"].take())
                        .unwrap_or_default(),
                );
            }
            names.get(&aid)
        } else {
            None
        };
        out.push(present(row, name));
    }
    Ok(Json(Value::Array(out)))
}

pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    save(&app, &actor, pid, None, input).await
}

pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, iid)): Path<(i64, i64)>,
    Json(input): Json<Value>,
) -> Reply {
    save(&app, &actor, pid, Some(iid), input).await
}

async fn item(tx: &mut Tx, pid: i64, iid: i64) -> ApiResult<Value> {
    tx.one(BOM, json!({"id":iid,"project_id":pid}))
        .await?
        .ok_or_else(|| ApiError::not_found("BOM item not found"))
}

async fn save(app: &App, actor: &Actor, pid: i64, iid: Option<i64>, input: Value) -> Reply {
    actor.require("projects:update")?;
    validate(&input)?;
    let mut data = fields(&input, EXPORT);
    if let Some(fields) = data.as_object_mut() {
        fields.retain(|_, v| !v.is_null());
    }
    if !input["archive_id"].is_null() {
        data["archive_id"] = input["archive_id"].clone();
    }
    let mut tx = app.db.begin().await?;
    let row = if let Some(iid) = iid {
        let previous = item(&mut tx, pid, iid).await?;
        for key in ["sourcing_url", "stl_filename", "remarks"] {
            if data[key] == "" {
                data[key] = Value::Null;
            }
        }
        if data["unit_price"].as_f64() == Some(0.0) {
            data["unit_price"] = Value::Null;
        }
        if data["archive_id"] == 0 {
            data["archive_id"] = Value::Null;
        }
        Some(previous)
    } else {
        current(&mut tx, pid).await?;
        required(&data, "name")?;
        let order = tx
            .find(BOM, json!({"project_id":pid}))
            .await?
            .iter()
            .filter_map(|r| r["sort_order"].as_i64())
            .max()
            .unwrap_or_default()
            .checked_add(1)
            .ok_or_else(|| ApiError::bad("BOM item order too large"))?;
        data["project_id"] = json!(pid);
        data["sort_order"] = json!(order);
        data["quantity_acquired"] = json!(0);
        None
    };
    let archive_id = data
        .get("archive_id")
        .or_else(|| row.as_ref().map(|r| &r["archive_id"]))
        .and_then(Value::as_i64);
    let name = if let Some(aid) = archive_id {
        let archive = tx
            .one(ARCHIVES, json!({"id":aid}))
            .await?
            .ok_or_else(|| ApiError::bad("Archive not found"))?;
        if let Some(pid) = archive["printer_id"].as_i64() {
            actor.printer(pid)?;
        }
        Some(archive["print_name"].clone())
    } else {
        None
    };
    let row = if let Some(row) = row {
        if data == json!({}) {
            row
        } else {
            tx.update(BOM, id(&row)?, data).await?
        }
    } else {
        tx.insert(BOM, data).await?
    };
    tx.commit().await?;
    Ok(Json(present(row, name.as_ref())))
}

pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path((pid, iid)): Path<(i64, i64)>,
) -> Reply {
    actor.require("projects:update")?;
    let mut tx = app.db.begin().await?;
    item(&mut tx, pid, iid).await?;
    tx.delete(BOM, iid).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"success","message":"BOM item deleted"}),
    ))
}
