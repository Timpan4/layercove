use super::*;
use reqwest::Method;
pub(crate) const BUILTINS: &[(&str, &str)] = &[
    ("GFA00", "Bambu PLA Basic"),
    ("GFA01", "Bambu PLA Matte"),
    ("GFA02", "Bambu PLA Metal"),
    ("GFA05", "Bambu PLA Silk"),
    ("GFA06", "Bambu PLA Silk+"),
    ("GFA07", "Bambu PLA Marble"),
    ("GFA08", "Bambu PLA Sparkle"),
    ("GFA09", "Bambu PLA Tough"),
    ("GFA11", "Bambu PLA Aero"),
    ("GFA12", "Bambu PLA Glow"),
    ("GFA13", "Bambu PLA Dynamic"),
    ("GFA15", "Bambu PLA Galaxy"),
    ("GFA16", "Bambu PLA Wood"),
    ("GFA50", "Bambu PLA-CF"),
    ("GFB00", "Bambu ABS"),
    ("GFB01", "Bambu ASA"),
    ("GFB02", "Bambu ASA-Aero"),
    ("GFB50", "Bambu ABS-GF"),
    ("GFB51", "Bambu ASA-CF"),
    ("GFB60", "PolyLite ABS"),
    ("GFB61", "PolyLite ASA"),
    ("GFB98", "Generic ASA"),
    ("GFB99", "Generic ABS"),
    ("GFC00", "Bambu PC"),
    ("GFC01", "Bambu PC FR"),
    ("GFC99", "Generic PC"),
    ("GFG00", "Bambu PETG Basic"),
    ("GFG01", "Bambu PETG Translucent"),
    ("GFG02", "Bambu PETG HF"),
    ("GFG50", "Bambu PETG-CF"),
    ("GFG60", "PolyLite PETG"),
    ("GFG96", "Generic PETG HF"),
    ("GFG97", "Generic PCTG"),
    ("GFG98", "Generic PETG-CF"),
    ("GFG99", "Generic PETG"),
    ("GFL00", "PolyLite PLA"),
    ("GFL01", "PolyTerra PLA"),
    ("GFL03", "eSUN PLA+"),
    ("GFL04", "Overture PLA"),
    ("GFL05", "Overture Matte PLA"),
    ("GFL06", "Fiberon PETG-ESD"),
    ("GFL50", "Fiberon PA6-CF"),
    ("GFL51", "Fiberon PA6-GF"),
    ("GFL52", "Fiberon PA12-CF"),
    ("GFL53", "Fiberon PA612-CF"),
    ("GFL54", "Fiberon PET-CF"),
    ("GFL55", "Fiberon PETG-rCF"),
    ("GFL95", "Generic PLA High Speed"),
    ("GFL96", "Generic PLA Silk"),
    ("GFL98", "Generic PLA-CF"),
    ("GFL99", "Generic PLA"),
    ("GFN03", "Bambu PA-CF"),
    ("GFN04", "Bambu PAHT-CF"),
    ("GFN05", "Bambu PA6-CF"),
    ("GFN06", "Bambu PPA-CF"),
    ("GFN08", "Bambu PA6-GF"),
    ("GFN96", "Generic PPA-GF"),
    ("GFN97", "Generic PPA-CF"),
    ("GFN98", "Generic PA-CF"),
    ("GFN99", "Generic PA"),
    ("GFP95", "Generic PP-GF"),
    ("GFP96", "Generic PP-CF"),
    ("GFP97", "Generic PP"),
    ("GFP98", "Generic PE-CF"),
    ("GFP99", "Generic PE"),
    ("GFR98", "Generic PHA"),
    ("GFR99", "Generic EVA"),
    ("GFS00", "Bambu Support W"),
    ("GFS01", "Bambu Support G"),
    ("GFS02", "Bambu Support For PLA"),
    ("GFS03", "Bambu Support For PA/PET"),
    ("GFS04", "Bambu PVA"),
    ("GFS05", "Bambu Support For PLA/PETG"),
    ("GFS06", "Bambu Support for ABS"),
    ("GFS97", "Generic BVOH"),
    ("GFS98", "Generic HIPS"),
    ("GFS99", "Generic PVA"),
    ("GFT01", "Bambu PET-CF"),
    ("GFT02", "Bambu PPS-CF"),
    ("GFT97", "Generic PPS"),
    ("GFT98", "Generic PPS-CF"),
    ("GFU00", "Bambu TPU 95A HF"),
    ("GFU01", "Bambu TPU 95A"),
    ("GFU02", "Bambu TPU for AMS"),
    ("GFU98", "Generic TPU for AMS"),
    ("GFU99", "Generic TPU"),
];
const AUTH: &str = "cloud:auth";
const SETTINGS: &str = "/v1/iot-service/api/slicer/setting";
const VERSION: &str = "1.0.0.0";
const BAMBU_KEYS: [&str; 3] = ["cloud_token", "cloud_email", "cloud_region"];
pub(super) fn routes(r: &mut Router) {
    r.get("/cloud/status", status);
    r.post("/cloud/login", login);
    r.post("/cloud/verify", verify);
    r.post("/cloud/token", token);
    r.post("/cloud/logout", logout);
    r.get("/cloud/settings", settings);
    r.get("/cloud/settings/{setting_id}", setting);
    r.post("/cloud/settings", create);
    r.put("/cloud/settings/{setting_id}", update);
    r.delete("/cloud/settings/{setting_id}", delete);
    r.get("/cloud/filaments", filaments);
    r.post("/cloud/filament-info", info);
    r.get("/cloud/devices", devices);
    r.get("/cloud/firmware-updates", firmware);
    r.get("/cloud/builtin-filaments", builtins);
    r.get("/cloud/filament-id-map", filament_map);
    r.get("/cloud/fields/{preset_type}", definitions);
    r.get("/cloud/fields", all_fields);
}

pub(super) fn gate(a: &Actor, permission: &str, write: bool) -> ApiResult<()> {
    if a.api_key_id.is_some() {
        if a.user_id.is_none() {
            return Err(ApiError::unauthorized(
                "Recreate this legacy key to use cloud access",
            ));
        }
        if !a.has(AUTH) {
            return Err(ApiError::forbidden(
                "This API key does not allow cloud access",
            ));
        }
        if write {
            return Err(ApiError::forbidden(
                "API keys cannot change cloud credentials or presets",
            ));
        }
    }
    if a.auth_enabled && a.user_id.is_none() {
        return Err(ApiError::unauthorized("Authentication required"));
    }
    a.require(permission)
}
fn global(k: &str) -> String {
    if k.starts_with("orca_") {
        k.into()
    } else {
        format!("bambu_{k}")
    }
}
fn secret(k: &str) -> bool {
    k.ends_with("_token") || k.ends_with("_verifier") || k.ends_with("_state")
}
pub(super) async fn load(app: &App, a: &Actor, keys: &[&str]) -> ApiResult<Value> {
    let mut tx = app.db.begin().await?;
    let mut row = read(&mut tx, app, a, keys).await?;
    tx.commit().await?;
    if row["cloud_region"] != "china" {
        row["cloud_region"] = json!("global")
    }
    Ok(row)
}
pub(super) async fn read(tx: &mut Tx, app: &App, a: &Actor, keys: &[&str]) -> ApiResult<Value> {
    let mut data = if let Some(uid) = a.user_id {
        fields(&tx.get("users", uid).await?, keys)
    } else {
        let mut row = json!({});
        for k in keys {
            if let Some(value) = tx.one("settings", json!({"key":global(k)})).await? {
                row[*k] = value["value"].clone();
            }
        }
        row
    };
    for k in keys {
        if secret(k)
            && let Some(s) = data[*k].as_str()
        {
            data[*k] = json!(app.decrypt(s)?)
        }
    }
    Ok(data)
}
pub(super) async fn write(tx: &mut Tx, app: &App, a: &Actor, mut changes: Value) -> ApiResult<()> {
    let values = changes
        .as_object_mut()
        .ok_or_else(|| ApiError::internal("Expected credential object"))?;
    for (k, v) in values {
        if secret(k)
            && let Some(s) = v.as_str()
        {
            *v = json!(app.encrypt(s)?)
        }
        if a.user_id.is_none() {
            let keys = json!({"key":global(k)});
            if v.is_null() {
                tx.delete_where("settings", keys).await?;
            } else {
                tx.upsert("settings", keys, json!({"value":v})).await?;
            }
        }
    }
    if let Some(uid) = a.user_id {
        tx.update("users", uid, changes).await?;
    }
    Ok(())
}
pub(super) async fn save(app: &App, a: &Actor, changes: Value) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    write(&mut tx, app, a, changes).await?;
    tx.commit().await
}

pub(super) async fn endpoint(_app: &App, base: &str, path: &str) -> ApiResult<String> {
    #[cfg(test)]
    if let Some(fake) = _app.db.setting("test_profile_provider").await? {
        if !fake.starts_with("http://127.0.0.1:") {
            return Err(ApiError::internal("Loopback fake required"));
        }
        return Ok(format!("{fake}{path}"));
    }
    Ok(format!("{base}{path}"))
}
pub(super) async fn send(req: reqwest::RequestBuilder) -> ApiResult<reqwest::Response> {
    req.header(
        "User-Agent",
        "Bambuddy/1.0 (+https://github.com/maziggy/bambuddy)",
    )
    .timeout(std::time::Duration::from_secs(30))
    .send()
    .await
    .map_err(|_| ApiError::new(502, "Cloud service unreachable"))
}
fn region(v: &Value) -> ApiResult<&str> {
    match v.get("region").map(string).unwrap_or("global") {
        s @ ("global" | "china") => Ok(s),
        _ => Err(ApiError::invalid("Unknown region")),
    }
}
fn host(region: &str) -> &'static str {
    if region == "china" {
        "https://api.bambulab.cn"
    } else {
        "https://api.bambulab.com"
    }
}
async fn status(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    gate(&a, AUTH, false)?;
    let v = load(&app, &a, &BAMBU_KEYS).await?;
    let ok = !string(&v["cloud_token"]).is_empty();
    Ok(Json(json!({
        "is_authenticated": ok,
        "email": ok.then_some(&v["cloud_email"]),
        "region": ok.then_some(&v["cloud_region"])
    })))
}
async fn login(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    authenticate(&app, &a, &body, false).await
}
async fn verify(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    authenticate(&app, &a, &body, true).await
}
async fn authenticate(app: &App, a: &Actor, body: &Value, verify: bool) -> Reply {
    gate(a, AUTH, true)?;
    let region = region(body)?;
    let email = required(body, "email")?;
    let key = if verify { "code" } else { "password" };
    required(body, key)?;
    let totp = verify && !string(&body["tfa_key"]).is_empty();
    let (base, path, input) = if totp {
        (
            if region == "china" {
                "https://bambulab.cn"
            } else {
                "https://bambulab.com"
            },
            "/api/sign-in/tfa",
            json!({"tfaKey":body["tfa_key"],"tfaCode":body["code"]}),
        )
    } else {
        (
            host(region),
            "/v1/user-service/user/login",
            json!({"account":email,(key):body[key]}),
        )
    };
    let resp = send(app.http.post(endpoint(app, base, path).await?).json(&input)).await?;
    let ok = resp.status().is_success();
    let cookie = resp
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next()?.split_once('='))
        .find(|(k, _)| k.to_ascii_lowercase().contains("token"))
        .map(|(_, v)| v.to_owned());
    let data = response_json(resp).await?;
    let mut result = json!({
        "success": false,
        "needs_verification": false,
        "message": "Login failed",
        "verification_type": null,
        "tfa_key": null
    });
    if ok && !verify && data["loginType"] == "verifyCode" {
        merge(
            &mut result,
            json!({"needs_verification":true,"verification_type":"email","message":"Verification code sent to email"}),
        );
    } else if ok && !verify && (data["loginType"] == "tfa" || !string(&data["tfaKey"]).is_empty()) {
        merge(
            &mut result,
            json!({
                "needs_verification": true,
                "verification_type": "totp",
                "tfa_key": data["tfaKey"],
                "message": "Enter the code from your authenticator app"
            }),
        );
    } else if ok
        && let Some(token) = data["accessToken"]
            .as_str()
            .or_else(|| data["token"].as_str())
            .or(cookie.as_deref().filter(|_| totp))
            .filter(|s| !s.is_empty())
    {
        save(
            app,
            a,
            json!({"cloud_token":token,"cloud_region":region,"cloud_email":email}),
        )
        .await?;
        merge(
            &mut result,
            json!({"success":true,"message":"Login successful"}),
        );
    }
    Ok(Json(result))
}
async fn token_identity(app: &App, region: &str, token: &str) -> ApiResult<Option<String>> {
    let url = endpoint(app, host(region), "/v1/design-user-service/my/preference").await?;
    let resp = send(app.http.get(url).bearer_auth(token)).await?;
    if !resp.status().is_success() {
        return Err(ApiError::unauthorized("Invalid token"));
    }
    if resp.status() == StatusCode::NO_CONTENT {
        return Ok(None);
    }
    let data = response_json(resp).await?;
    Ok([&data, &data["data"]].into_iter().find_map(|user| {
        ["uid", "user_id", "userId"]
            .into_iter()
            .find_map(|key| scalar(&user[key]).filter(|v| !v.trim().is_empty()))
    }))
}
async fn token(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    gate(&a, AUTH, true)?;
    let region = region(&body)?;
    let token = required(&body, "access_token")?;
    // A valid session remains usable even if this provider omits its account ID.
    if token_identity(&app, region, token).await?.is_none() {
        tracing::warn!("Bambu sign-in succeeded without a catalog identity");
    }
    save(
        &app,
        &a,
        json!({"cloud_token":token,"cloud_region":region,"cloud_email":"token-auth"}),
    )
    .await?;
    Ok(Json(
        json!({"is_authenticated":true,"email":"token-auth","region":null}),
    ))
}
async fn logout(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    gate(&a, AUTH, true)?;
    save(
        &app,
        &a,
        json!({"cloud_token":null,"cloud_region":null,"cloud_email":null}),
    )
    .await?;
    Ok(Json(json!({"success":true})))
}
struct Bambu<'a> {
    app: &'a App,
    actor: &'a Actor,
    creds: Value,
}
impl<'a> Bambu<'a> {
    async fn new(app: &'a App, a: &'a Actor, perm: &str, write: bool) -> ApiResult<Self> {
        gate(a, perm, write)?;
        let creds = load(app, a, &BAMBU_KEYS).await?;
        Ok(Self {
            app,
            actor: a,
            creds,
        })
    }
    fn connected(&self) -> bool {
        !string(&self.creds["cloud_token"]).is_empty()
    }
    async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> ApiResult<Value> {
        if !self.connected() {
            return Err(ApiError::unauthorized("Not authenticated"));
        }
        let token = string(&self.creds["cloud_token"]);
        let base = host(string(&self.creds["cloud_region"]));
        let url = endpoint(self.app, base, path).await?;
        let mut req = self
            .app
            .http
            .request(method, url)
            .query(query)
            .bearer_auth(token);
        if let Some(data) = body {
            req = req.json(&data)
        }
        let resp = send(req).await?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            let mut tx = self.app.db.begin().await?;
            if read(&mut tx, self.app, self.actor, &["cloud_token"]).await?["cloud_token"] == token
            {
                write(
                    &mut tx,
                    self.app,
                    self.actor,
                    json!({"cloud_token":null,"cloud_email":null,"cloud_region":null}),
                )
                .await?;
            }
            tx.commit().await?;
            return Err(ApiError::unauthorized("Authentication expired"));
        }
        if !resp.status().is_success() {
            return Err(ApiError::new(502, "Bambu Cloud request failed"));
        }
        if resp.status() == StatusCode::NO_CONTENT {
            return Ok(json!({}));
        }
        response_json(resp).await
    }
    async fn rows(&self, version: &str) -> ApiResult<Value> {
        let data = self
            .request(Method::GET, SETTINGS, &[("version", version)], None)
            .await?;
        if !data.is_object()
            || !["filament", "print", "printer"]
                .iter()
                .any(|k| data[*k].is_object())
        {
            return Err(ApiError::new(502, "Invalid cloud preset list"));
        }
        let mut out = slots();
        for (key, kind) in [
            ("filament", "filament"),
            ("print", "process"),
            ("printer", "printer"),
        ] {
            let mut rows = Vec::new();
            for origin in ["private", "public"] {
                let entries = &data[key][origin];
                if !entries.is_null() && !entries.is_array() {
                    return Err(ApiError::new(502, "Invalid cloud preset list"));
                }
                for e in list(entries) {
                    let Some(id) = scalar(&e["setting_id"]).or_else(|| scalar(&e["id"])) else {
                        continue;
                    };
                    rows.push(json!({
                        "setting_id": id,
                        "type": kind,
                        "name": e["name"].as_str().unwrap_or("Unknown"),
                        "version": scalar(&e["version"]),
                        "user_id": scalar(&e["user_id"]),
                        "updated_time": scalar(&e["updated_time"]),
                        "is_custom": origin=="private"
                    }));
                }
            }
            out[kind] = Value::Array(rows);
        }
        Ok(out)
    }
    async fn detail(&self, key: &str) -> ApiResult<Value> {
        let data = self
            .request(
                Method::GET,
                &setting_path(key)?,
                &[("version", VERSION)],
                None,
            )
            .await?;
        public_detail(&data)
    }
    async fn create(&self, payload: Value) -> ApiResult<Value> {
        public_detail(
            &self
                .request(Method::POST, SETTINGS, &[], Some(payload))
                .await?,
        )
    }
    async fn delete(&self, key: &str) -> ApiResult<()> {
        self.request(
            Method::DELETE,
            &setting_path(key)?,
            &[("version", VERSION)],
            None,
        )
        .await?;
        Ok(())
    }
}
fn public_detail(v: &Value) -> ApiResult<Value> {
    if let Some(setting) = v.get("setting") {
        validate_content(setting)?
    }
    Ok(fields(
        v,
        &[
            "public",
            "version",
            "type",
            "name",
            "update_time",
            "nickname",
            "base_id",
            "setting",
            "filament_id",
            "setting_id",
            "code",
        ],
    ))
}
fn setting_path(key: &str) -> ApiResult<String> {
    if key.is_empty()
        || key.len() > 512
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(ApiError::invalid("Invalid setting id"));
    }
    Ok(format!("{SETTINGS}/{key}"))
}
#[derive(Deserialize)]
struct Version {
    version: Option<String>,
}
async fn settings(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Query(q): Query<Version>,
) -> Reply {
    Ok(Json(
        Bambu::new(&app, &a, AUTH, false)
            .await?
            .rows(q.version.as_deref().unwrap_or(VERSION))
            .await?,
    ))
}
async fn filaments(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Query(q): Query<Version>,
) -> Reply {
    Ok(Json(
        Bambu::new(&app, &a, "filaments:read", false)
            .await?
            .rows(q.version.as_deref().unwrap_or(VERSION))
            .await?["filament"]
            .take(),
    ))
}
pub(super) async fn preset_rows(app: &App, a: &Actor) -> ApiResult<Value> {
    let cloud = Bambu::new(app, a, AUTH, false).await?;
    if !cloud.connected() {
        return Err(ApiError::bad("Not authenticated"));
    }
    cloud.rows(VERSION).await
}
pub(crate) async fn detail(app: &App, a: &Actor, key: &str) -> ApiResult<Value> {
    let cloud = Bambu::new(app, a, AUTH, false).await?;
    if !cloud.connected() {
        return Err(ApiError::bad("Bambu Cloud is not connected"));
    }
    cloud.detail(key).await
}
async fn setting(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    Ok(Json(
        Bambu::new(&app, &a, AUTH, false)
            .await?
            .detail(&key)
            .await?,
    ))
}
async fn create(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    let cloud = Bambu::new(&app, &a, AUTH, true).await?;
    let mut payload = fields(&body, &["type", "name", "version", "base_id", "setting"]);
    for k in ["type", "name", "base_id"] {
        required(&payload, k)?;
    }
    if payload["setting"].is_null() {
        payload["setting"] = json!({})
    }
    validate_content(&payload["setting"])?;
    if payload["setting"]["updated_time"].is_null() {
        payload["setting"]["updated_time"] = json!(chrono::Utc::now().timestamp().to_string())
    }
    if payload["version"].is_null() {
        payload["version"] = json!("2.0.0.0")
    }
    Ok(Json(cloud.create(payload).await?))
}
async fn update(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<String>,
    Json(body): Json<Value>,
) -> Reply {
    let cloud = Bambu::new(&app, &a, AUTH, true).await?;
    let current = cloud.detail(&key).await?;
    let mut setting = if body["setting"].is_null() {
        current["setting"].clone()
    } else {
        body["setting"].clone()
    };
    validate_content(&setting)?;
    let name_key = match string(&current["type"]) {
        "print" => "print_settings_id",
        "printer" => "printer_settings_id",
        _ => "filament_settings_id",
    };
    let name = setting[name_key]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| body["name"].as_str())
        .or_else(|| current["name"].as_str())
        .unwrap_or("Untitled")
        .trim_matches('"')
        .to_owned();
    setting["updated_time"] = json!(chrono::Utc::now().timestamp().to_string());
    setting[name_key] = json!(format!("\"{name}\""));
    let payload = json!({
        "type": current["type"],
        "version": current["version"].as_str().unwrap_or("2.0.0.0"),
        "base_id": current["base_id"],
        "name": name,
        "setting": setting
    });
    // A failed or ambiguous creation must always leave the original intact.
    let replacement = cloud.create(payload.clone()).await?;
    let new_key = scalar(&replacement["setting_id"])
        .ok_or_else(|| ApiError::new(502, "Cloud did not confirm replacement"))?;
    let confirmed = cloud.detail(&new_key).await?;
    if ["name", "type", "base_id", "setting"]
        .iter()
        .any(|k| confirmed[*k] != payload[*k])
        || scalar(&confirmed["setting_id"]).is_some_and(|id| id != new_key)
    {
        // A successful POST alone does not establish that the preset exists.
        return Err(ApiError::new(502, "Cloud did not confirm replacement"));
    }
    if new_key != key {
        cloud.delete(&key).await?;
    }
    Ok(Json(replacement))
}
async fn delete(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<String>,
) -> Reply {
    Bambu::new(&app, &a, AUTH, true).await?.delete(&key).await?;
    Ok(Json(json!({"success":true,"message":"Setting deleted"})))
}
async fn devices(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    let cloud = Bambu::new(&app, &a, "printers:read", false).await?;
    let data = cloud
        .request(Method::GET, "/v1/iot-service/api/user/bind", &[], None)
        .await?;
    let rows: Vec<_> = list(&data["devices"])
        .iter()
        .map(|d| {
            json!({
                "dev_id": string(&d["dev_id"]),
                "name": d["name"].as_str().unwrap_or("Unknown"),
                "dev_model_name": d["dev_model_name"],
                "dev_product_name": d["dev_product_name"],
                "online": d["online"]==true
            })
        })
        .collect();
    Ok(Json(json!(rows)))
}
async fn firmware(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    let cloud = Bambu::new(&app, &a, "firmware:read", false).await?;
    tokio::time::timeout(std::time::Duration::from_secs(30), firmware_checks(&cloud))
        .await
        .map_err(|_| ApiError::new(504, "Firmware checks timed out"))?
}
async fn firmware_checks(cloud: &Bambu<'_>) -> Reply {
    use futures_util::{StreamExt, TryStreamExt, stream};
    let mut data = cloud
        .request(Method::GET, "/v1/iot-service/api/user/bind", &[], None)
        .await?;
    let invalid = || ApiError::new(502, "Invalid firmware response");
    let Value::Array(devices) = data.get_mut("devices").ok_or_else(invalid)?.take() else {
        return Err(invalid());
    };
    let updates: Vec<Value> = stream::iter(devices)
        .map(|d| async move {
            let key = d["dev_id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(invalid)?;
            let result = cloud
                .request(
                    Method::GET,
                    "/v1/iot-service/api/user/device/version",
                    &[("device_id", key)],
                    None,
                )
                .await?;
            let fw = result.get("data").unwrap_or(&result);
            let available = fw["update_available"].as_bool().ok_or_else(invalid)?;
            Ok::<_, ApiError>(json!({
                "device_id":key,
                "device_name":d["name"].as_str().unwrap_or("Unknown"),
                "current_version":fw["current_version"],
                "latest_version":fw["latest_version"],
                "update_available":available,
                "release_notes":fw["release_notes"]
            }))
        })
        .buffered(4)
        .try_collect()
        .await?;
    let count = updates
        .iter()
        .filter(|row| row["update_available"] == true)
        .count();
    Ok(Json(json!({"updates":updates,"updates_available":count})))
}
async fn builtins(Extension(a): Extension<Actor>) -> Reply {
    gate(&a, "filaments:read", false)?;
    Ok(Json(Value::Array(
        BUILTINS
            .iter()
            .map(|(key, name)| json!({"filament_id":key,"name":name}))
            .collect(),
    )))
}
async fn info(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(ids): Json<Vec<String>>,
) -> Reply {
    let cloud = Bambu::new(&app, &a, "filaments:read", false).await?;
    if ids.len() > 512 {
        return Err(ApiError::invalid("Too many filament IDs"));
    }
    let mut local = HashMap::new();
    for p in app
        .db
        .find(LOCAL, json!({"preset_type":"filament"}))
        .await?
    {
        if let Ok(data) = serde_json::from_str::<Value>(string(&p["setting"]))
            && let Some(key) = data["setting_id"].as_str()
        {
            local.insert(
                key.to_owned(),
                json!({"name":p["name"],"k":number(first(&data["pressure_advance"]))}),
            );
        }
    }
    let mut out = json!({});
    for key in ids
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<BTreeSet<_>>()
    {
        let sid = if key.starts_with("GF") && !key.starts_with("GFS") && key.len() >= 4 {
            format!("GFS{}", &key[2..])
        } else {
            key.clone()
        };
        let mut k = None;
        if cloud.connected()
            && let Ok(row) = cloud.detail(&sid).await
        {
            k = number(first(&row["setting"]["pressure_advance"]));
            if !string(&row["name"]).is_empty() {
                out[&key] = json!({"name":row["name"],"k":k});
                continue;
            }
        }
        let name = BUILTINS
            .iter()
            .find(|(id, _)| *id == key)
            .map(|p| p.1)
            .unwrap_or_default();
        out[&key] = local
            .get(&sid)
            .or_else(|| local.get(&key))
            .cloned()
            .unwrap_or_else(|| json!({"name":name,"k":k}));
    }
    Ok(Json(out))
}
async fn filament_map(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    let cloud = Bambu::new(&app, &a, "filaments:read", false).await?;
    let mut out = json!({});
    if cloud.connected()
        && let Ok(rows) = cloud.rows(VERSION).await
    {
        for entry in list(&rows["filament"]) {
            if entry["is_custom"] == true
                && let Ok(data) = cloud.detail(string(&entry["setting_id"])).await
                && let (Some(key), Some(name)) =
                    (data["filament_id"].as_str(), data["name"].as_str())
            {
                out[key] = json!(name.split(" @").next().unwrap_or_default().trim())
            }
        }
    }
    Ok(Json(out))
}
fn definition(kind: &str) -> ApiResult<Value> {
    let bytes = match kind {
        "printer" => include_str!("printer_fields.json"),
        "filament" => include_str!("filament_fields.json"),
        "process" | "print" => include_str!("process_fields.json"),
        _ => return Err(ApiError::invalid("Unknown preset type")),
    };
    Ok(serde_json::from_str(bytes)?)
}
async fn definitions(Extension(a): Extension<Actor>, Path(kind): Path<String>) -> Reply {
    gate(&a, AUTH, false)?;
    Ok(Json(definition(&kind)?))
}
async fn all_fields(Extension(a): Extension<Actor>) -> Reply {
    gate(&a, AUTH, false)?;
    Ok(Json(
        json!({"printer":definition("printer")?,"process":definition("process")?,"filament":definition("filament")?}),
    ))
}
pub(super) async fn sync_catalog(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
) -> Reply {
    let cloud = Bambu::new(&app, &a, AUTH, true).await?;
    let email = string(&cloud.creds["cloud_email"]).trim();
    if email.is_empty() {
        return Err(ApiError::conflict("Cloud account identity is unavailable"));
    }
    let region = string(&cloud.creds["cloud_region"]);
    let remote = if email == "token-auth" {
        // Revalidate the exact credential used for this snapshot, including legacy tokens.
        let uid = token_identity(&app, region, string(&cloud.creds["cloud_token"]))
            .await?
            .ok_or_else(|| ApiError::conflict("Cloud account identity is unavailable"))?;
        format!("{region}:token:{}", digest(&json!([a.user_id, uid])))
    } else {
        format!("{region}:{}", email.to_lowercase())
    };
    let current = sync::before(&app, "cloud", &remote, a.user_id).await?;
    let result = async {
        let slots = presets::bambu_slots(&cloud.rows(VERSION).await?);
        let mut items = Vec::new();
        for kind in KINDS {
            for row in list(&slots[kind]) {
                items.push(sync::Item::new(
                    string(&row["id"]).to_owned(),
                    string(&row["name"]).to_owned(),
                    kind,
                    json!({}),
                    Value::Null,
                )?)
            }
        }
        let snapshot = sync::Snapshot {
            source: "cloud",
            remote: &remote,
            name: email,
            owner: a.user_id,
            cursor: Some(presets::cursor(&items, false)),
            items,
            partial: false,
        };
        sync::commit(&app, &a, snapshot, current.as_ref()).await
    }
    .await;
    if result.is_err() {
        sync::failed(&app, current.as_ref()).await?
    }
    result.map(Json)
}
