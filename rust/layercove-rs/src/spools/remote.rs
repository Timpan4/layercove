use super::*;
use reqwest::{Client, Method};
use url::Url;

pub(crate) struct Spoolman {
    pub(crate) http: crate::network::Client,
    pub base: String,
}

pub(super) fn clean_url(raw: &str) -> ApiResult<Url> {
    let bad = || ApiError::bad("Invalid Spoolman URL");
    let raw = raw.trim();
    let url = Url::parse(raw).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
    {
        return Err(bad());
    }
    // The URL parser accepts shortened and numeric representations of IPv4.
    // Only canonical literal addresses are valid in the saved configuration.
    if let Some(url::Host::Ipv4(ip)) = url.host() {
        let host = raw
            .split_once("://")
            .and_then(|(_, v)| v.split([':', '/']).next());
        if host != Some(ip.to_string().as_str()) {
            return Err(bad());
        }
    }
    Ok(url)
}

fn unreachable() -> ApiError {
    ApiError::unavailable("Spoolman server is not reachable")
}
fn malformed() -> ApiError {
    ApiError::new(502, "Spoolman returned malformed spool data")
}
pub(super) fn remote_id(row: &Value) -> ApiResult<i64> {
    integer(&row["id"]).filter(|n| *n > 0).ok_or_else(malformed)
}

impl Spoolman {
    pub async fn optional(app: &App) -> ApiResult<Option<Self>> {
        if !enabled(app, "spoolman_enabled").await? {
            return Ok(None);
        }
        let raw = app.db.setting("spoolman_url").await?.unwrap_or_default();
        if raw.trim().is_empty() {
            return Ok(None);
        }
        Self::at(&raw).await.map(Some)
    }

    pub(crate) async fn at(raw: &str) -> ApiResult<Self> {
        let url = clean_url(raw)?;
        // The bundled Spoolman service publishes only to the loopback
        // interface. Keep this exception local to the inventory integration.
        let http = if matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")) {
            let port = url.port_or_known_default().expect("HTTP port");
            crate::network::Client::for_origin(
                &url,
                Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(8))
                    .timeout(Duration::from_secs(30))
                    .resolve_to_addrs(
                        "localhost",
                        &[
                            std::net::SocketAddr::from(([127, 0, 0, 1], port)),
                            std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port)),
                        ],
                    )
                    .build()?,
            )
        } else {
            crate::network::client(&url).await?
        };
        Ok(Self {
            http,
            base: url.as_str().trim_end_matches('/').to_owned(),
        })
    }

    pub async fn new(app: &App) -> ApiResult<Self> {
        let Some(client) = Self::optional(app).await? else {
            return Err(ApiError::bad(if enabled(app, "spoolman_enabled").await? {
                "Spoolman URL is not configured"
            } else {
                "Spoolman integration is not enabled"
            }));
        };
        client.health().await?;
        Ok(client)
    }

    pub async fn health(&self) -> ApiResult<()> {
        let res = self
            .http
            .get(format!("{}/api/v1/health", self.base))?
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|_| unreachable())?;
        if res.status() != StatusCode::OK {
            return Err(unreachable());
        }
        Ok(())
    }

    pub async fn call(&self, method: Method, path: &str, payload: Value) -> ApiResult<Value> {
        let mut req = self
            .http
            .request(method.clone(), format!("{}/api/v1/{path}", self.base))?
            .timeout(Duration::from_secs(15));
        if !payload.is_null() {
            req = req.json(&payload);
        }
        let mut response = req.send().await.map_err(|_| unreachable())?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND {
            return Err(ApiError::not_found(if path.starts_with("filament/") {
                "Filament not found"
            } else {
                "Spool not found in Spoolman"
            }));
        }
        if status.is_client_error() {
            // The upstream error body can echo configured credentials or request data.
            return Err(ApiError::structured(
                502,
                json!({"message":"Spoolman rejected the request","upstream_status":status.as_u16(),"upstream_body":""}),
            ));
        }
        if !status.is_success() {
            return Err(unreachable());
        }
        if method == Method::DELETE || status == StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unreachable())? {
            if bytes.len() + chunk.len() > 32 * 1024 * 1024 {
                return Err(ApiError::new(502, "Spoolman response too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| malformed())
    }
    pub async fn get(&self, path: &str) -> ApiResult<Value> {
        self.call(Method::GET, path, Value::Null).await
    }
    pub async fn rows(&self, path: &str) -> ApiResult<Vec<Value>> {
        match self.get(path).await? {
            Value::Array(items) => Ok(items),
            _ => Err(malformed()),
        }
    }
    pub async fn spools(&self, archived: bool) -> ApiResult<Vec<Value>> {
        self.rows(if archived {
            "spool?allow_archived=true"
        } else {
            "spool"
        })
        .await
    }
    pub async fn spool(&self, spool: i64) -> ApiResult<Value> {
        let row = self.get(&format!("spool/{spool}")).await?;
        if remote_id(&row)? != spool {
            return Err(malformed());
        }
        Ok(row)
    }
    pub async fn patch(&self, spool: i64, data: Value) -> ApiResult<Value> {
        self.call(Method::PATCH, &format!("spool/{spool}"), data)
            .await
    }
    pub async fn ensure(&self, name: &str) -> ApiResult<()> {
        let path = format!("field/spool/{name}");
        match self.get(&path).await {
            Ok(_) => Ok(()),
            Err(e) if e.status == StatusCode::NOT_FOUND => {
                self.call(
                    Method::POST,
                    &path,
                    json!({"name":name,"field_type":"text","default_value":null}),
                )
                .await?;
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    pub async fn weigh(&self, spool: i64, grams: f64, kiosk: bool) -> ApiResult<Value> {
        let row = self.spool(spool).await?;
        let tare = core_weight(&row);
        let remaining = (grams - tare.unwrap_or(250.)).max(0.);
        let mut changes = json!({"remaining_weight":remaining});
        if kiosk {
            changes["last_used"] = json!(now());
        }
        let updated = self.patch(spool, changes).await?;
        let label = number(&updated["filament"]["weight"])
            .or_else(|| number(&row["filament"]["weight"]))
            .unwrap_or(1000.);
        let mut out = json!({"status":"ok","weight_used":(label-remaining).max(0.)});
        if kiosk && tare.is_none() {
            out["warnings"] = json!([
                "spool_weight_not_set: Spoolman filament has no spool_weight configured; weight estimate uses 250g fallback"
            ]);
        }
        Ok(out)
    }

    // The caller holds the shared metadata reservation. Re-read before clearing
    // a duplicate because another Spoolman client may have moved the tag.
    pub async fn clear_others(&self, tag: &str, keep: i64, rows: &[Value]) -> ApiResult<()> {
        if tag.is_empty() {
            return Ok(());
        }
        for s in rows.iter().filter(|s| tag_of(s).eq_ignore_ascii_case(tag)) {
            let other = remote_id(s)?;
            if other == keep {
                continue;
            }
            let current = self.spool(other).await?;
            if tag_of(&current).eq_ignore_ascii_case(tag) {
                self.patch(other, json!({"extra":with_tag(&current,"")}))
                    .await?;
            }
        }
        Ok(())
    }

    pub async fn bind(&self, app: &App, spool: i64, tag: &str, replace: bool) -> ApiResult<Value> {
        exclusive(app, "metadata", async {
            let rows = self.spools(false).await?;
            let current = self.spool(spool).await?;
            if !replace
                && let Some(other) = rows.iter().find(|s| {
                    tag_of(s).eq_ignore_ascii_case(tag) && remote_id(s).ok() != Some(spool)
                })
            {
                return Err(ApiError::conflict(format!(
                    "Tag is already assigned to spool {}",
                    remote_id(other)?
                )));
            }
            let linked = self
                .patch(spool, json!({"extra":with_tag(&current,tag)}))
                .await?;
            if replace {
                self.clear_others(tag, spool, &rows).await?;
            }
            Ok(linked)
        })
        .await
    }
}

pub(super) fn valid_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn tag_of(row: &Value) -> &str {
    string(&row["extra"]["tag"]).trim_matches('"')
}
pub(super) fn with_tag(row: &Value, tag: &str) -> Value {
    let mut extra = row["extra"].as_object().cloned().unwrap_or_default();
    extra.insert(
        "tag".into(),
        json!(json!(tag.to_ascii_uppercase()).to_string()),
    );
    Value::Object(extra)
}
fn extra(row: &Value, key: &str) -> Option<String> {
    let raw = nonempty(string(&row["extra"][key]))?;
    let value = match serde_json::from_str::<Value>(raw) {
        Ok(Value::String(s)) => s,
        Ok(_) => return None,
        Err(_) => raw.to_owned(),
    };
    (!value.is_empty()).then_some(value)
}
fn core_weight(row: &Value) -> Option<f64> {
    number(if row["spool_weight"].is_null() {
        &row["filament"]["spool_weight"]
    } else {
        &row["spool_weight"]
    })
}

pub(super) fn subtype<'a>(name: &'a str, material: &str) -> &'a str {
    if name
        .get(..material.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(material))
    {
        name[material.len()..].trim()
    } else {
        name.trim()
    }
}

pub(super) fn mapped(row: &Value) -> ApiResult<Value> {
    let spool = remote_id(row)?;
    let f = &row["filament"];
    let name = string(&f["name"]).trim();
    let material = string(&f["material"]).trim();
    let sub = nonempty(subtype(name, material));
    let color = extra(row, "bambu_color_name")
        .or_else(|| nonempty(string(&f["color_name"])).map(str::to_owned));
    let hex = string(&f["color_hex"]).trim_start_matches('#');
    let rgb = if hex.len() == 6 && valid_hex(hex) {
        hex.to_ascii_uppercase()
    } else {
        "808080".to_owned()
    };
    let raw = tag_of(row).to_ascii_uppercase();
    let tag = valid_hex(&raw).then_some(raw.as_str());
    let label = number(&f["weight"]).unwrap_or(1000.).trunc();
    let real = number(&row["used_weight"]).unwrap_or(0.);
    let (used, baseline) = if row["remaining_weight"].is_null() {
        (real, 0.)
    } else {
        let used = (label - number(&row["remaining_weight"]).unwrap_or_default()).max(0.);
        (used, (used - real).max(0.))
    };
    let archived = if row["archived"] == true {
        nonempty(string(&row["last_used"])).or_else(|| nonempty(string(&row["registered"])))
    } else {
        None
    };
    // Spoolman uses decimal grams, the Layercove label and core fields are whole grams.
    let mut out = json!({"id":spool,"material":material,"subtype":sub,"color_name":color.as_deref().or(sub),
        "color_name_is_synthesized":color.is_none()&&sub.is_some(),"rgba":format!("{rgb}FF"),
        "brand":nonempty(string(&f["vendor"]["name"])),"label_weight":label as i64,"core_weight":core_weight(row).unwrap_or(250.) as i64,
        "core_weight_catalog_id":null,"weight_used":used,"weight_used_baseline":baseline,"weight_locked":false,
        "last_scale_weight":null,"last_weighed_at":null,"slicer_filament":extra(row,"bambu_slicer_filament"),
        "slicer_filament_name":extra(row,"bambu_slicer_filament_name").as_deref().or_else(||nonempty(name)),
        "nozzle_temp_min":number(&f["settings_extruder_temp"]).map(|n|n as i64).filter(|n|*n!=0),
        "nozzle_temp_max":null,"note":nonempty(string(&row["comment"])),"added_full":null,"last_used":row["last_used"],
        "encode_time":row["first_used"],"tag_uid":tag.filter(|s|(8..=30).contains(&s.len())),"tray_uuid":tag.filter(|s|s.len()==32),
        "data_origin":"spoolman","tag_type":"spoolman","archived_at":archived,"created_at":row["registered"],"updated_at":row["registered"],
        "cost_per_kg":number(&row["price"]),"storage_location":nonempty(string(&row["location"])),"location_id":null});
    out["k_profiles"] = json!([]);
    Ok(out)
}
