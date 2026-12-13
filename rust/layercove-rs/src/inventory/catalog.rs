use super::*;
use axum::response::{IntoResponse, Sse, sse::Event};
use std::convert::Infallible;
use std::time::Duration;

const COLORS: &str = "color_catalog";
const CORES: &str = "spool_catalog";

pub(super) fn routes(r: &mut Router) {
    r.get("/inventory/catalog", list::<false>);
    r.post("/inventory/catalog", create::<false>);
    r.put("/inventory/catalog/{entry_id}", update::<false>);
    r.delete("/inventory/catalog/{entry_id}", delete::<false>);
    r.post("/inventory/catalog/bulk-delete", delete_bulk::<false>);
    r.post("/inventory/catalog/reset", reset::<false>);
    r.get("/inventory/colors", list::<true>);
    r.post("/inventory/colors", create::<true>);
    r.put("/inventory/colors/{entry_id}", update::<true>);
    r.delete("/inventory/colors/{entry_id}", delete::<true>);
    r.post("/inventory/colors/bulk-delete", delete_bulk::<true>);
    r.post("/inventory/colors/reset", reset::<true>);
    r.get("/inventory/colors/map", color_map);
    r.get("/inventory/colors/lookup", lookup);
    r.get("/inventory/colors/by-material", by_material);
    r.get("/inventory/colors/search", search);
    r.post("/inventory/colors/sync", sync);
}

fn table(color: bool) -> &'static str {
    if color { COLORS } else { CORES }
}

async fn populate(tx: &mut Tx, color: bool) -> ApiResult<()> {
    // Embedded data preserves the existing catalog order and tie-breaking.
    if color {
        let defaults: Vec<(&str, &str, &str, &str)> =
            serde_json::from_str(include_str!("color_catalog.json"))?;
        for (manufacturer, name, hex, material) in defaults {
            tx.insert(COLORS,json!({"manufacturer":manufacturer,"color_name":name,"hex_color":hex,"material":material,"is_default":true})).await?;
        }
    } else {
        let defaults: Vec<(&str, i32)> = serde_json::from_str(include_str!("spool_catalog.json"))?;
        for (name, weight) in defaults {
            tx.insert(
                CORES,
                json!({"name":name,"weight":weight,"is_default":true}),
            )
            .await?;
        }
    }
    Ok(())
}

/// Populate missing catalogs during first installation without replacing user entries.
///
/// # Errors
/// Returns any database or bundled data parsing error to the migration transaction.
pub async fn seed(tx: &mut Tx) -> ApiResult<()> {
    for color in [false, true] {
        if tx.one(table(color), json!({})).await?.is_none() {
            populate(tx, color).await?;
        }
    }
    Ok(())
}

fn view(row: &Value, color: bool) -> Value {
    if color {
        fields(
            row,
            &[
                "id",
                "manufacturer",
                "color_name",
                "hex_color",
                "material",
                "is_default",
                "extra_colors",
                "effect_type",
            ],
        )
    } else {
        fields(row, &["id", "name", "weight", "is_default"])
    }
}
fn payload(v: &Value, color: bool) -> ApiResult<Value> {
    if color {
        required(v, "manufacturer")?;
        required(v, "color_name")?;
        validate_text(
            v,
            &[
                ("manufacturer", 200),
                ("color_name", 200),
                ("material", 100),
            ],
        )?;
        if !text(v, "hex_color")
            .strip_prefix('#')
            .is_some_and(valid_hex)
        {
            return Err(invalid("hex_color"));
        }
        let mut row = json!({"manufacturer":v["manufacturer"],"color_name":v["color_name"],"hex_color":v["hex_color"],"material":v["material"],"extra_colors":v["extra_colors"],"effect_type":v["effect_type"]});
        normalize_colors(&mut row)?;
        Ok(row)
    } else {
        required(v, "name")?;
        validate_text(v, &[("name", 200)])?;
        validate_numbers(v, &["weight"], &[])?;
        if v["weight"].is_null() {
            return Err(invalid("weight"));
        }
        Ok(fields(v, &["name", "weight"]))
    }
}

async fn list<const COLOR: bool>(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Response {
    actor.require(READ)?;
    let mut rows = app.db.list(table(COLOR)).await?;
    sort_by(
        &mut rows,
        if COLOR {
            &["manufacturer", "material", "color_name"]
        } else {
            &["name"]
        },
    );
    Ok(Json(Value::Array(
        rows.iter().map(|r| view(r, COLOR)).collect(),
    )))
}
async fn create<const COLOR: bool>(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(v): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    let row = app.db.insert(table(COLOR), payload(&v, COLOR)?).await?;
    Ok(Json(view(&row, COLOR)))
}
async fn update<const COLOR: bool>(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(eid): Path<i64>,
    Json(v): Json<Value>,
) -> Response {
    actor.require(UPDATE)?;
    let row = app
        .db
        .update(table(COLOR), eid, payload(&v, COLOR)?)
        .await?;
    Ok(Json(view(&row, COLOR)))
}
async fn delete<const COLOR: bool>(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(eid): Path<i64>,
) -> Response {
    actor.require(UPDATE)?;
    if app.db.delete_where(table(COLOR), json!({"id":eid})).await? == 0 {
        return Err(ApiError::not_found("Entry not found"));
    }
    Ok(deleted())
}
#[derive(Deserialize)]
struct Entries {
    ids: Vec<i64>,
}
async fn delete_bulk<const COLOR: bool>(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Entries>,
) -> Response {
    actor.require(UPDATE)?;
    let mut tx = app.db.begin().await?;
    let mut count = 0;
    for eid in input.ids {
        count += tx.delete_where(table(COLOR), json!({"id":eid})).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"deleted":count})))
}
async fn reset<const COLOR: bool>(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Response {
    actor.require(UPDATE)?;
    let mut tx = app.db.begin().await?;
    tx.delete_where(table(COLOR), json!({})).await?;
    populate(&mut tx, COLOR).await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"reset"})))
}

fn priority(row: &Value) -> u8 {
    2 * u8::from(
        text(row, "manufacturer")
            .trim()
            .eq_ignore_ascii_case("bambu lab"),
    ) + u8::from(row["is_default"] == true)
}

// These two name lookups are available to all authenticated views, including
// the printer and queue pages for actors without inventory:read.
async fn color_map(
    Extension(app): Extension<App>,
    Extension(_actor): Extension<Actor>,
) -> Response {
    let mut map = HashMap::<String, (String, u8)>::new();
    let mut rows = app.db.list(COLORS).await?;
    rows.sort_by_key(|r| r["id"].as_i64());
    for row in rows {
        let Some(key) = text(&row, "hex_color").trim_start_matches('#').get(..6) else {
            continue;
        };
        let key = key.to_ascii_lowercase();
        let score = priority(&row);
        if !text(&row, "color_name").is_empty() && map.get(&key).is_none_or(|(_, old)| *old < score)
        {
            map.insert(key, (text(&row, "color_name").into(), score));
        }
    }
    let colors: HashMap<_, _> = map.into_iter().map(|(k, (v, _))| (k, v)).collect();
    Ok(Json(json!({"colors":colors})))
}

#[derive(Deserialize)]
struct Material {
    hex: String,
    material: Option<String>,
}
async fn by_material(
    Extension(app): Extension<App>,
    Extension(_actor): Extension<Actor>,
    Query(q): Query<Material>,
) -> Response {
    let mut best = None;
    if let Some(hex) = q.hex.trim_start_matches('#').get(..6) {
        let material = q.material.as_deref().unwrap_or("").trim();
        let mut rows = app.db.list(COLORS).await?;
        rows.sort_by_key(|r| r["id"].as_i64());
        let mut score = None;
        for row in rows {
            if !text(&row, "hex_color")
                .trim_start_matches('#')
                .get(..6)
                .is_some_and(|rgb| rgb.eq_ignore_ascii_case(hex))
                || text(&row, "color_name").is_empty()
            {
                continue;
            }
            if !material.is_empty() && text(&row, "material").trim().eq_ignore_ascii_case(material)
            {
                best = Some(row["color_name"].clone());
                break;
            }
            if score.is_none_or(|old| old < priority(&row)) {
                score = Some(priority(&row));
                best = Some(row["color_name"].clone());
            }
        }
    }
    Ok(Json(json!({"color_name":best})))
}

#[derive(Deserialize)]
struct Lookup {
    manufacturer: String,
    color_name: String,
    material: Option<String>,
}
async fn lookup(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Lookup>,
) -> Response {
    actor.require(READ)?;
    let mut filter = json!({"manufacturer":q.manufacturer,"color_name":q.color_name});
    if let Some(mat) = q.material.filter(|m| !m.is_empty()) {
        filter["material"] = json!(mat);
    }
    let result = app.db.one(COLORS, filter).await?;
    let row = result.as_ref().unwrap_or(&Value::Null);
    Ok(Json(
        json!({"found":result.is_some(),"hex_color":row["hex_color"],"material":row["material"]}),
    ))
}

#[derive(Deserialize)]
struct Search {
    manufacturer: Option<String>,
    material: Option<String>,
}
async fn search(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Search>,
) -> Response {
    actor.require(READ)?;
    let mfg = q.manufacturer.unwrap_or_default().to_lowercase();
    let mat = q.material.unwrap_or_default().to_lowercase();
    let mut rows = app.db.list(COLORS).await?;
    rows.retain(|r| {
        text(r, "manufacturer").to_lowercase().contains(&mfg)
            && text(r, "material").to_lowercase().contains(&mat)
    });
    sort_by(&mut rows, &["manufacturer", "color_name"]);
    Ok(Json(Value::Array(
        rows.iter().take(100).map(|row| view(row, true)).collect(),
    )))
}

async fn sync_page(
    app: &App,
    endpoint: &str,
    page: u64,
) -> ApiResult<(u64, u64, Option<u64>, bool)> {
    let res = app
        .http
        .get(endpoint)
        .query(&[("page", page)])
        .header(
            "user-agent",
            "Bambuddy/1.0 (+https://github.com/maziggy/bambuddy)",
        )
        .timeout(Duration::from_secs(120))
        .send()
        .await?
        .error_for_status()?;
    let data: Value = res.json().await?;
    let results = data["results"]
        .as_array()
        .ok_or_else(|| ApiError::new(502, "Invalid swatch response"))?;
    let mut added = 0;
    let mut skipped = 0;
    let mut tx = app.db.begin().await?;
    for swatch in results {
        let keys = json!({"manufacturer":swatch["manufacturer"]["name"],"color_name":swatch["color_name"],"material":swatch["filament_type"]["name"]});
        let hex = text(swatch, "hex_color")
            .trim_start_matches('#')
            .to_ascii_uppercase();
        let mut row = keys.clone();
        row["hex_color"] = json!(format!("#{hex}"));
        if payload(&row, true).is_err() || tx.one(COLORS, keys).await?.is_some() {
            skipped += 1;
            continue;
        }
        tx.insert(COLORS, row).await?;
        added += 1;
    }
    tx.commit().await?;
    Ok((
        added,
        skipped,
        data["count"].as_u64(),
        !text(&data, "next").is_empty(),
    ))
}

async fn sync(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<axum::response::Response> {
    actor.require(UPDATE)?;
    Ok(sync_from(
        app,
        "https://filamentcolors.xyz/api/swatch/".into(),
    ))
}

fn sync_from(app: App, endpoint: String) -> axum::response::Response {
    const MAX_PAGES: u64 = 1000;
    let stream = async_stream::stream! {
        let (mut added,mut skipped,mut total)=(0,0,0);
        for page in 1..=MAX_PAGES {
            let result=tokio::select!{_=app.shutdown.cancelled()=>break,result=sync_page(&app,&endpoint,page)=>result};
            let Ok((new,duplicates,count,more))=result else{
                yield Ok::<_,Infallible>(Event::default().data(json!({"type":"error","error":"Failed to sync FilamentColors.xyz"}).to_string()));
                break;
            };
            added+=new;skipped+=duplicates;total=count.unwrap_or(total);
            let mut stats=json!({"type":"progress","added":added,"skipped":skipped,"total_fetched":added+skipped,"total_available":total});
            if new+duplicates>0{yield Ok(Event::default().data(stats.to_string()));}
            if !more {
                stats["type"]=json!("complete");
                yield Ok(Event::default().data(stats.to_string()));
                break;
            }
            if page == MAX_PAGES {
                yield Ok(Event::default().data(json!({"type":"error","error":"Swatch page limit exceeded"}).to_string()));
            }
        }
    };
    Sse::new(stream).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn next_page_is_authoritative_when_count_is_missing_or_stale() {
        let s = crate::testing::Server::start().await;
        let fixture=axum::Router::new().route("/",axum::routing::get(|Query(q):Query<HashMap<String,u64>>|async move{
            let page=q["page"];
            let mut data=json!({"results":[{"manufacturer":{"name":"Fixture"},"filament_type":{"name":"PLA"},"color_name":format!("Page {page}"),"hex_color":"123456"}],"next":(page<3).then_some("next")});
            if page>1 { data["count"]=json!(1); }
            Json(data)
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, fixture).await.unwrap() });
        let response = sync_from(s.app.clone(), url);
        let body = axum::body::to_bytes(response.into_body(), 8192)
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&body).contains("\"type\":\"complete\""));
        assert_eq!(
            s.app
                .db
                .count(COLORS, json!({"manufacturer":"Fixture"}))
                .await
                .unwrap(),
            3
        );
        task.abort();
    }
}
