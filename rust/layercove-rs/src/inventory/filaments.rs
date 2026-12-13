use super::*;

pub(super) fn routes(r: &mut Router) {
    r.get("/filament-catalog", list);
    r.post("/filament-catalog", create);
    r.get("/filament-catalog/{filament_id}", show);
    r.patch("/filament-catalog/{filament_id}", update);
    r.delete("/filament-catalog/{filament_id}", delete);
    r.post("/filament-catalog/calculate-cost", cost);
    r.get("/filament-catalog/by-type/{filament_type}", by_type);
    r.post("/filament-catalog/seed-defaults", defaults);
}

fn payload(v: &Value, create: bool) -> ApiResult<Value> {
    if !v.is_object() {
        return Err(invalid("filament"));
    }
    for key in ["name", "type"] {
        if create || v.get(key).is_some() {
            required(v, key)?;
        }
    }
    validate_text(
        v,
        &[
            ("name", 100),
            ("type", 50),
            ("brand", 100),
            ("color", 50),
            ("currency", 3),
        ],
    )?;
    validate_numbers(
        v,
        &[
            "print_temp_min",
            "print_temp_max",
            "bed_temp_min",
            "bed_temp_max",
        ],
        &["cost_per_kg", "spool_weight_g", "density"],
    )?;
    if !v["color_hex"].is_null()
        && !text(v, "color_hex")
            .strip_prefix('#')
            .is_some_and(|s| s.len() == 6 && valid_hex(s))
    {
        return Err(invalid("color_hex"));
    }
    for key in ["cost_per_kg", "spool_weight_g", "currency"] {
        if v.get(key).is_some_and(Value::is_null) {
            return Err(invalid(key));
        }
    }
    Ok(fields(
        v,
        &[
            "name",
            "type",
            "brand",
            "color",
            "color_hex",
            "cost_per_kg",
            "spool_weight_g",
            "currency",
            "density",
            "print_temp_min",
            "print_temp_max",
            "bed_temp_min",
            "bed_temp_max",
        ],
    ))
}

async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("filaments:read")?;
    let mut rows = app.db.list("filaments").await?;
    sort_by(&mut rows, &["type", "name"]);
    Ok(Json(Value::Array(rows)))
}
async fn by_type(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(kind): Path<String>,
) -> Response {
    actor.require("filaments:read")?;
    let kind = kind.to_lowercase();
    let mut rows = app.db.list("filaments").await?;
    rows.retain(|r| text(r, "type").to_lowercase().contains(&kind));
    sort_by(&mut rows, &["name"]);
    Ok(Json(Value::Array(rows)))
}
async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Response {
    actor.require("filaments:read")?;
    Ok(Json(app.db.get("filaments", fid).await?))
}
async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Response {
    actor.require("filaments:create")?;
    Ok(Json(app.db.insert("filaments", payload(&v, true)?).await?))
}
async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
    Json(v): Json<Value>,
) -> Response {
    actor.require("filaments:update")?;
    Ok(Json(
        app.db.update("filaments", fid, payload(&v, false)?).await?,
    ))
}
async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(fid): Path<i64>,
) -> Response {
    actor.require("filaments:delete")?;
    if app.db.delete_where("filaments", json!({"id":fid})).await? == 0 {
        return Err(ApiError::not_found("Filament not found"));
    }
    Ok(deleted())
}
#[derive(Deserialize)]
struct Cost {
    filament_id: i64,
    weight_grams: f64,
}

pub(super) fn rounded_cost(grams: f64, price: f64) -> ApiResult<f64> {
    let cost = (grams / 1000.) * price;
    if !cost.is_finite() {
        return Err(invalid("cost"));
    }
    // Formatting rounds the original binary value once, as Python round(x, 2) does.
    format!("{cost:.2}").parse().map_err(|_| invalid("cost"))
}

async fn cost(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Cost>,
) -> Response {
    actor.require("filaments:read")?;
    let row = app.db.get("filaments", q.filament_id).await?;
    let cost = rounded_cost(
        q.weight_grams,
        row["cost_per_kg"]
            .as_f64()
            .ok_or_else(|| invalid("cost_per_kg"))?,
    )?;
    Ok(Json(
        json!({"filament_id":q.filament_id,"filament_name":row["name"],"weight_grams":q.weight_grams,"cost":cost,"currency":row["currency"]}),
    ))
}

async fn defaults(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("filaments:create")?;
    let mut tx = app.db.begin().await?;
    let mut created = 0;
    for (name, kind, cost, min, max, bed_min, bed_max, density) in [
        ("Generic PLA", "PLA", 20, 190, 220, 50, 60, 1.24),
        ("Generic PETG", "PETG", 25, 230, 250, 70, 80, 1.27),
        ("Generic ABS", "ABS", 22, 230, 260, 90, 110, 1.04),
        ("Generic TPU", "TPU", 35, 220, 250, 40, 60, 1.21),
        ("Generic ASA", "ASA", 28, 240, 260, 90, 110, 1.07),
        ("Bambu PLA Basic", "PLA", 20, 190, 220, 35, 55, 1.24),
        ("Bambu PLA Matte", "PLA", 25, 190, 220, 35, 55, 1.24),
        ("Bambu PETG Basic", "PETG", 25, 250, 270, 70, 80, 1.27),
        ("Bambu ABS", "ABS", 30, 260, 280, 90, 100, 1.04),
    ] {
        if tx
            .one("filaments", json!({"name":name,"type":kind}))
            .await?
            .is_some()
        {
            continue;
        }
        tx.insert("filaments",json!({"name":name,"type":kind,"brand":name.starts_with("Bambu").then_some("Bambu Lab"),"cost_per_kg":cost,"print_temp_min":min,"print_temp_max":max,"bed_temp_min":bed_min,"bed_temp_max":bed_max,"density":density})).await?;
        created += 1;
    }
    tx.commit().await?;
    Ok(Json(
        json!({"created":created,"message":format!("Created {created} default filaments")}),
    ))
}
