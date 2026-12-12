use super::*;
use std::net::{Ipv4Addr, Ipv6Addr};

pub(super) fn routes(r: &mut Router) {
    r.get("/network-sites", list);
    r.post("/network-sites", create);
    r.patch("/network-sites/{site_id}", update);
    r.delete("/network-sites/{site_id}", remove);
}
fn network(value: &Value) -> ApiResult<Ipv4Addr> {
    value
        .as_str()
        .and_then(|v| v.strip_suffix("/24"))
        .and_then(|v| v.parse::<Ipv4Addr>().ok())
        .filter(|v| v.is_private() && v.octets()[3] == 0)
        .ok_or_else(|| ApiError::invalid("must be a private IPv4 network-base /24"))
}
fn site_number(v: &Value) -> ApiResult<u16> {
    v.as_u64()
        .and_then(|v| u16::try_from(v).ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| ApiError::invalid("Invalid site number"))
}
pub(super) fn host(site: &Value, lan: &Value) -> ApiResult<String> {
    let address = lan
        .as_str()
        .and_then(|s| s.parse::<Ipv4Addr>().ok())
        .ok_or_else(|| ApiError::bad("must be an IPv4 address inside the selected network site"))?;
    if address.octets()[..3] != network(&site["ipv4_cidr"])?.octets()[..3]
        || matches!(address.octets()[3], 0 | 255)
    {
        return Err(ApiError::bad(
            "must be a usable IPv4 address inside the selected network site",
        ));
    }
    Ok(format!(
        "{}-via-{}",
        address.to_string().replace('.', "-"),
        site_number(&site["site_number"])?
    ))
}
fn response(site: &Value, count: usize) -> ApiResult<Value> {
    let [a, b, c, d] = network(&site["ipv4_cidr"])?.octets();
    let ip = Ipv6Addr::new(
        0xfd7a,
        0x115c,
        0xa1e0,
        0xb1a,
        0,
        site_number(&site["site_number"])?,
        u16::from_be_bytes([a, b]),
        u16::from_be_bytes([c, d]),
    );
    let mut result = fields(site, &["id", "name", "site_number", "ipv4_cidr"]);
    result["four_via_six_cidr"] = json!(format!("{ip}/120"));
    result["printer_count"] = json!(count);
    Ok(result)
}
async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("printers:read")?;
    let mut counts = HashMap::new();
    for p in app.db.list("printers").await? {
        if let Some(site) = p["network_site_id"].as_i64()
            && actor.printer(id(&p)?).is_ok()
        {
            *counts.entry(site).or_default() += 1usize;
        }
    }
    let mut sites = app.db.list("network_sites").await?;
    sites.sort_by_cached_key(|s| s["name"].as_str().unwrap_or_default().to_lowercase());
    let rows = sites
        .iter()
        .map(|s| response(s, counts.get(&id(s)?).copied().unwrap_or_default()))
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(Json(rows.into()))
}
async fn validate(tx: &mut Tx, data: &Value, current: Option<i64>) -> ApiResult<Value> {
    let mut changes = fields(data, &["site_number", "name", "ipv4_cidr"]);
    if current.is_none() || data.get("name").is_some() {
        let name = string(data, "name", 100)?.trim();
        if name.is_empty() {
            return Err(ApiError::invalid("must not be blank"));
        }
        changes["name"] = json!(name);
    }
    if current.is_none() || data.get("ipv4_cidr").is_some() {
        network(&data["ipv4_cidr"])?;
    }
    if current.is_none() || data.get("site_number").is_some() {
        site_number(&data["site_number"])?;
    }
    for site in tx.list("network_sites").await? {
        if Some(id(&site)?) != current
            && (changes["site_number"] == site["site_number"]
                || changes["name"].as_str().is_some_and(|name| {
                    name.to_lowercase() == site["name"].as_str().unwrap_or_default().to_lowercase()
                }))
        {
            return Err(ApiError::conflict(
                "Network site name or site number already exists",
            ));
        }
    }
    Ok(changes)
}
async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.require("printers:create")?;
    let mut tx = app.db.begin().await?;
    let changes = validate(&mut tx, &input, None).await?;
    let site = tx.insert("network_sites", changes).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(response(&site, 0)?)))
}
async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("printers:update")?;
    let mut tx = app.db.begin().await?;
    let mut site = tx.get("network_sites", key).await?;
    let changes = validate(&mut tx, &input, Some(key)).await?;
    let count = tx
        .find("printers", json!({"network_site_id":key}))
        .await?
        .len();
    if count != 0 && (changes.get("site_number").is_some() || changes.get("ipv4_cidr").is_some()) {
        return Err(ApiError::conflict(
            "Remove assigned printers before changing the site number or subnet",
        ));
    }
    if changes != json!({}) {
        site = tx.update("network_sites", key, changes).await?;
    }
    tx.commit().await?;
    Ok(Json(response(&site, count)?))
}
async fn remove(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
) -> ApiResult<StatusCode> {
    actor.require("printers:delete")?;
    let mut tx = app.db.begin().await?;
    tx.get("network_sites", key).await?;
    if tx
        .one("printers", json!({"network_site_id":key}))
        .await?
        .is_some()
    {
        return Err(ApiError::conflict(
            "Remove assigned printers before deleting this network site",
        ));
    }
    tx.delete("network_sites", key).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
