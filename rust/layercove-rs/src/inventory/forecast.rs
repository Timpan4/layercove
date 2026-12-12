use super::*;
const SETTINGS: &str = "filament_sku_settings";
const SHOPPING: &str = "filament_shopping_list";

pub(super) fn routes(r: &mut Router) {
    r.get("/inventory/sku-settings", settings);
    r.post("/inventory/sku-settings", save);
    r.get("/inventory/shopping-list", items);
    r.post("/inventory/shopping-list", add);
    r.patch("/inventory/shopping-list/{item_id}/status", status);
    r.delete("/inventory/shopping-list/{item_id}", remove);
    r.delete("/inventory/shopping-list", clear);
}

fn read(actor: &Actor) -> ApiResult<()> {
    if actor.has("inventory:forecast_read") {
        Ok(())
    } else {
        actor.require(READ)
    }
}
fn write(actor: &Actor) -> ApiResult<()> {
    if actor.has("inventory:forecast_write") {
        Ok(())
    } else {
        actor.require(UPDATE)
    }
}

fn sku(input: &Value) -> ApiResult<Value> {
    required(input, "material")?;
    validate_text(
        input,
        &[
            ("material", 50),
            ("subtype", 50),
            ("brand", 100),
            ("color_name", 100),
        ],
    )?;
    Ok(
        json!({"material":input["material"],"subtype":input["subtype"],"brand":input["brand"],"color_name":input["color_name"]}),
    )
}
fn view(row: &Value) -> Value {
    fields(
        row,
        &[
            "id",
            "material",
            "subtype",
            "brand",
            "color_name",
            "lead_time_days",
            "safety_margin_value",
            "safety_margin_unit",
            "alerts_snoozed",
        ],
    )
}
async fn settings(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    read(&actor)?;
    let mut rows = app.db.list(SETTINGS).await?;
    sort_by(&mut rows, &["material", "brand"]);
    Ok(Json(Value::Array(rows.iter().map(view).collect())))
}
async fn save(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    write(&actor)?;
    let keys = sku(&input)?;
    let changes = overlay(
        json!({"lead_time_days":0,"safety_margin_value":14,"safety_margin_unit":"days","alerts_snoozed":false}),
        fields(
            &input,
            &[
                "lead_time_days",
                "safety_margin_value",
                "safety_margin_unit",
                "alerts_snoozed",
            ],
        ),
    );
    validate_numbers(&changes, &["lead_time_days", "safety_margin_value"], &[])?;
    validate_text(&changes, &[("safety_margin_unit", 10)])?;
    if changes["lead_time_days"].is_null()
        || changes["safety_margin_value"].is_null()
        || changes["safety_margin_unit"].is_null()
        || !changes["alerts_snoozed"].is_boolean()
    {
        return Err(invalid("SKU settings"));
    }
    // SQL unique constraints permit duplicate NULLs. Match all four keys
    // under the shared write lock even when the variant fields are absent.
    let mut tx = app.db.begin().await?;
    let row = if let Some(row) = tx.one(SETTINGS, keys.clone()).await? {
        tx.update(SETTINGS, id(&row)?, changes).await?
    } else {
        tx.insert(SETTINGS, overlay(keys, changes)).await?
    };
    tx.commit().await?;
    Ok(Json(view(&row)))
}
async fn items(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    read(&actor)?;
    let mut rows = app.db.list(SHOPPING).await?;
    sort_by(&mut rows, &["added_at"]);
    rows.reverse();
    Ok(Json(Value::Array(rows)))
}
async fn add(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    write(&actor)?;
    validate_text(&input, &[("note", 500)])?;
    validate_numbers(&input, &["quantity_spools"], &[])?;
    if input.get("quantity_spools").is_some_and(Value::is_null) {
        return Err(invalid("quantity_spools"));
    }
    let data = overlay(sku(&input)?, fields(&input, &["quantity_spools", "note"]));
    Ok(Json(app.db.insert(SHOPPING, data).await?))
}
async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    write(&actor)?;
    let status = required(&input, "status")?;
    if !matches!(status, "pending" | "purchased" | "received") {
        return Err(ApiError::bad("Invalid status"));
    }
    let mut tx = app.db.begin().await?;
    let prev = tx.get(SHOPPING, item).await?;
    let mut changes = json!({"status":status});
    if status == "pending" {
        changes["purchased_at"] = Value::Null;
    } else if prev["purchased_at"].is_null() {
        changes["purchased_at"] = json!(now());
    }
    let row = tx.update(SHOPPING, item, changes).await?;
    tx.commit().await?;
    Ok(Json(row))
}
async fn remove(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item): Path<i64>,
) -> Response {
    write(&actor)?;
    if app.db.delete_where(SHOPPING, json!({"id":item})).await? == 0 {
        return Err(ApiError::not_found("Item not found"));
    }
    Ok(deleted())
}
async fn clear(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    write(&actor)?;
    let deleted = app.db.delete_where(SHOPPING, json!({})).await?;
    Ok(Json(json!({"deleted":deleted})))
}
