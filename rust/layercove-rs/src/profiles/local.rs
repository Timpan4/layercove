use super::*;
use std::io::{Cursor, Read};
const BASE: &str = "orca_base_profiles";
const MATERIALS: [&str; 16] = [
    "PLA", "ABS", "ASA", "PETG", "TPU", "PA", "PC", "PVA", "HIPS", "PET", "PP", "PEI", "PEEK",
    "PCTG", "PPA", "POM",
];
pub(super) fn routes(r: &mut Router) {
    r.get("/local-presets", all);
    r.post("/local-presets", create);
    r.get("/local-presets/{preset_id}", show);
    r.put("/local-presets/{preset_id}", update);
    r.delete("/local-presets/{preset_id}", delete);
    r.post("/local-presets/import", import);
    r.get("/local-presets/base-cache/status", cache);
    r.post("/local-presets/base-cache/refresh", refresh);
    r.post("/local-presets/reclassify", reclassify);
    r.post("/slicer/catalog/profiles/{profile_id}/filament-copy", copy);
}

fn summary(mut row: Value) -> Value {
    remove(&mut row, "setting");
    row
}
async fn all(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("settings:read")?;
    let mut grouped = slots();
    let mut rows = app.db.list(LOCAL).await?;
    sort_name(&mut rows, "name");
    for row in rows {
        if let Some(group) = grouped[string(&row["preset_type"])].as_array_mut() {
            group.push(summary(row))
        }
    }
    Ok(Json(grouped))
}
async fn show(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    a.require("settings:read")?;
    let mut row = app.db.get(LOCAL, pid).await?;
    let data = serde_json::from_str(string(&row["setting"])).unwrap_or_else(|_| json!({}));
    validate_content(&data)?;
    row["setting"] = data;
    Ok(Json(row))
}

fn name(input: &Value) -> ApiResult<&str> {
    let name = required(input, "name")?.trim();
    if name.chars().count() > 300 || name.chars().any(char::is_control) {
        return Err(ApiError::invalid("Invalid profile name"));
    }
    Ok(name)
}
fn core(data: &Value) -> ApiResult<Value> {
    validate_content(data)?;
    let as_temp = |x: &Value| scalar(x).and_then(|s| s.parse::<i32>().ok());
    let temps: Vec<_> = list(&data["nozzle_temperature"])
        .iter()
        .filter_map(as_temp)
        .collect();
    let mut row = json!({"setting":data.to_string(),
 "nozzle_temp_min":as_temp(first(&data["nozzle_temperature_range_low"])).or_else(||temps.iter().min().copied()),
 "nozzle_temp_max":as_temp(first(&data["nozzle_temperature_range_high"])).or_else(||temps.iter().max().copied()),
 "compatible_printers":data["compatible_printers"].as_array().map(|_|data["compatible_printers"].to_string())});
    for key in [
        "filament_type",
        "filament_vendor",
        "filament_cost",
        "filament_density",
    ] {
        row[key] = json!(scalar(first(&data[key])));
    }
    for key in ["pressure_advance", "default_filament_colour"] {
        row[key] = if data[key].is_array() {
            json!(data[key].to_string())
        } else {
            json!(scalar(&data[key]))
        };
    }
    Ok(row)
}
async fn create(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    a.require("settings:update")?;
    let kind = required(&input, "preset_type")?;
    if !KINDS.contains(&kind) {
        return Err(ApiError::bad(
            "preset_type must be filament, printer, or process",
        ));
    }
    let mut row = core(&input["setting"])?;
    merge(
        &mut row,
        json!({"name":name(&input)?,"preset_type":kind,"source":"manual"}),
    );
    let mut tx = app.db.begin().await?;
    let inserted = tx.insert(LOCAL, row).await?;
    sync::local(&mut tx, &a).await?;
    tx.commit().await?;
    Ok(Json(summary(inserted)))
}
async fn update(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Reply {
    a.require("settings:update")?;
    let old = app.db.get(LOCAL, pid).await?;
    let mut changes = json!({"updated_at":now()});
    if !input["name"].is_null() {
        changes["name"] = json!(name(&input)?)
    }
    if !input["setting"].is_null() {
        validate_content(&input["setting"])?;
        let setting = resolve(&app, string(&old["preset_type"]), &input["setting"]).await?;
        merge(&mut changes, core(&setting)?);
    }
    let mut tx = app.db.begin().await?;
    if tx.get(LOCAL, pid).await?["preset_type"] != old["preset_type"] {
        return Err(ApiError::conflict("Preset type changed"));
    }
    let row = tx.update(LOCAL, pid, changes).await?;
    sync::local(&mut tx, &a).await?;
    tx.commit().await?;
    Ok(Json(summary(row)))
}
async fn delete(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    a.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    tx.get(LOCAL, pid).await?;
    tx.delete(LOCAL, pid).await?;
    sync::local(&mut tx, &a).await?;
    tx.commit().await?;
    Ok(Json(json!({"success":true})))
}

fn fresh(row: &Value) -> bool {
    let stamp = string(&row["fetched_at"]);
    let fetched = chrono::DateTime::parse_from_rfc3339(stamp)
        .map(|d| d.to_utc())
        .or_else(|_| stamp.parse::<chrono::NaiveDateTime>().map(|d| d.and_utc()));
    fetched.is_ok_and(|d| d >= chrono::Utc::now() - chrono::Duration::days(7))
}
async fn base(app: &App, kind: &str, key: &str, refresh: bool) -> ApiResult<Option<Value>> {
    if key.chars().count() > 300 || key.trim().is_empty() {
        return Ok(None);
    }
    let keys = json!({"name":key,"profile_type":kind});
    if !refresh
        && let Some(row) = app.db.one(BASE, keys.clone()).await?
        && fresh(&row)
        && let Ok(v) = serde_json::from_str::<Value>(string(&row["setting"]))
        && v.is_object()
    {
        return Ok(Some(v));
    }
    let primary = if kind == "printer" { "machine" } else { kind };
    let dirs = if primary == "filament" {
        vec![primary]
    } else {
        vec![primary, "filament"]
    };
    for dir in dirs {
        let mut url = url::Url::parse(
            "https://raw.githubusercontent.com/SoftFever/OrcaSlicer/main/resources/profiles/BBL",
        )
        .map_err(|_| ApiError::internal("Invalid base URL"))?;
        url.path_segments_mut()
            .map_err(|_| ApiError::internal("Invalid base URL"))?
            .extend([dir, &format!("{key}.json")]);
        let Ok(response) = app
            .http
            .get(url)
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await
        else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        if let Ok(data) = response_json(response).await
            && validate_content(&data).is_ok()
        {
            app.db
                .upsert(
                    BASE,
                    keys,
                    json!({"setting":data.to_string(),"fetched_at":now()}),
                )
                .await?;
            return Ok(Some(data));
        }
    }
    Ok(None)
}
async fn resolve(app: &App, kind: &str, data: &Value) -> ApiResult<Value> {
    let mut child = data.clone();
    let mut key = string(&data["inherits"]).to_owned();
    let mut seen = HashSet::new();
    for _ in 0..10 {
        if key.is_empty() || !seen.insert(key.clone()) {
            break;
        }
        let Some(mut parent) = base(app, kind, &key, false).await? else {
            break;
        };
        key = string(&parent["inherits"]).to_owned();
        merge(&mut parent, child);
        child = parent;
    }
    Ok(child)
}
async fn cache(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("settings:read")?;
    let rows = app.db.list(BASE).await?;
    let count = rows.iter().filter(|r| fresh(r)).count();
    Ok(Json(
        json!({"total":rows.len(),"fresh":count,"stale":rows.len()-count,"ttl_days":7}),
    ))
}
async fn refresh(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("settings:update")?;
    let rows = app.db.list(BASE).await?;
    let mut count = 0;
    for row in &rows {
        if base(
            &app,
            string(&row["profile_type"]),
            string(&row["name"]),
            true,
        )
        .await?
        .is_some()
        {
            count += 1
        }
    }
    Ok(Json(
        json!({"total":rows.len(),"refreshed":count,"failed":rows.len()-count}),
    ))
}

fn guess(data: &Value, path: &str) -> &'static str {
    if let Some(kind) = profile_kind(&string(&data["type"]).to_ascii_lowercase()).or_else(|| {
        path.to_ascii_lowercase()
            .split(['/', '\\'])
            .find_map(profile_kind)
    }) {
        return kind;
    }
    for (kind, keys) in [
        ("process", &["print_settings_id"][..]),
        ("filament", &["filament_settings_id"]),
        ("printer", &["printer_settings_id"]),
        (
            "process",
            &[
                "layer_height",
                "first_layer_height",
                "wall_loops",
                "prime_tower_width",
                "prime_tower_max_speed",
                "prime_tower_rib_wall",
                "outer_wall_speed",
                "inner_wall_speed",
                "interlocking_depth",
                "bottom_shell_layers",
                "top_shell_layers",
                "sparse_infill_density",
            ],
        ),
        (
            "printer",
            &["machine_max_speed_x", "printer_model", "bed_shape"],
        ),
        ("filament", &["filament_type", "filament_vendor"]),
    ] {
        if keys.iter().any(|k| data.get(*k).is_some()) {
            return kind;
        }
    }
    let name = string(&data["name"]);
    if name.to_ascii_lowercase().ends_with("process")
        || name.split_whitespace().any(|s| {
            s.strip_suffix("mm")
                .is_some_and(|x| x.contains('.') && x.parse::<f64>().is_ok())
        })
    {
        "process"
    } else {
        "filament"
    }
}
async fn reclassify(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    let rows = tx.list(LOCAL).await?;
    let mut changed = 0;
    for row in &rows {
        let data = serde_json::from_str(string(&row["setting"]))
            .map_err(|_| ApiError::invalid("Invalid preset"))?;
        let kind = guess(&data, "");
        if row["preset_type"] != kind {
            tx.update(LOCAL, id(row)?, json!({"preset_type":kind}))
                .await?;
            changed += 1;
        }
    }
    sync::local(&mut tx, &a).await?;
    tx.commit().await?;
    Ok(Json(json!({"total":rows.len(),"reclassified":changed})))
}
struct Import {
    entries: Vec<(String, Value)>,
    errors: Vec<String>,
}
impl Import {
    fn parse(&mut self, path: &str, bytes: &[u8]) {
        match serde_json::from_slice::<Value>(bytes) {
            Ok(v) if name(&v).is_ok() => self.entries.push((path.to_owned(), v)),
            Ok(_) => self.errors.push(format!("{path}: Preset has no name")),
            Err(_) => self.errors.push(format!("{path}: Invalid JSON")),
        }
    }
}
fn unpack(filename: String, bytes: bytes::Bytes) -> ApiResult<Import> {
    let mut data = Import {
        entries: vec![],
        errors: vec![],
    };
    let ext = filename
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "json" => data.parse(&filename, &bytes),
        "orca_filament" | "zip" | "bbscfg" | "bbsflmt" => {
            let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes)) else {
                data.errors.push("Invalid ZIP/orca_filament archive".into());
                return Ok(data);
            };
            if zip.len() > 4096 {
                return Err(ApiError::new(413, "Too many preset entries"));
            }
            let mut remaining = 32 * 1024 * 1024usize;
            for i in 0..zip.len() {
                let entry = zip
                    .by_index(i)
                    .map_err(|_| ApiError::bad("Invalid archive entry"))?;
                let path = entry
                    .name()
                    .map_err(|_| ApiError::bad("Invalid archive entry name"))?
                    .into_owned();
                if !path.ends_with(".json") || path.contains("bundle_structure") {
                    continue;
                }
                let mut buffer = Vec::new();
                entry
                    .take((remaining + 1) as u64)
                    .read_to_end(&mut buffer)
                    .map_err(|_| ApiError::bad("Unable to read preset"))?;
                remaining = remaining
                    .checked_sub(buffer.len())
                    .ok_or_else(|| ApiError::new(413, "Expanded preset size exceeds 32 MiB"))?;
                data.parse(&path, &buffer);
            }
        }
        _ => data
            .errors
            .push(format!("Unsupported file type: {filename}")),
    }
    Ok(data)
}
fn infer(row: &mut Value, name: &str) {
    let upper = name.to_ascii_uppercase();
    let material = |s: &str| {
        MATERIALS.into_iter().find(|m| {
            s.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|x| x == *m)
        })
    };
    if row["filament_type"].is_null() {
        row["filament_type"] = json!(
            upper
                .split_once("SUPPORT FOR ")
                .and_then(|(_, tail)| material(tail))
                .or_else(|| material(&upper))
        );
    }
    if row["filament_vendor"].is_null() {
        let clean = upper.split('@').next().unwrap_or_default();
        for m in MATERIALS {
            if let Some(i) = clean.find(m)
                && i > 0
                && name[..i].trim().chars().count() > 1
            {
                row["filament_vendor"] = json!(name[..i].trim());
                break;
            }
        }
    }
}
async fn import(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    mut form: Multipart,
) -> Reply {
    a.require("settings:update")?;
    let mut upload = None;
    while let Some(field) = form.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }
        let filename = field
            .file_name()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ApiError::bad("No filename provided"))?
            .to_owned();
        let mut field = field;
        let mut bytes = bytes::BytesMut::new();
        while let Some(chunk) = field.chunk().await? {
            if chunk.len() > 32 * 1024 * 1024 - bytes.len() {
                return Err(ApiError::new(413, "Preset archive exceeds 32 MiB"));
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return Err(ApiError::bad("Empty file"));
        }
        upload = Some((filename, bytes.freeze()));
        break;
    }
    let (filename, bytes) = upload.ok_or_else(|| ApiError::invalid("Missing file"))?;
    let Import { entries, errors } = tokio::task::spawn_blocking(move || unpack(filename, bytes))
        .await
        .map_err(|_| ApiError::internal("Preset decompression failed"))??;
    let mut skipped = 0;
    let mut remaining = 64 * 1024 * 1024usize;
    let mut pending = Vec::new();
    let mut seen = HashSet::new();
    for (path, data) in entries {
        let name = name(&data)?;
        validate_content(&data)?;
        if !seen.insert(name.to_owned()) || app.db.one(LOCAL, json!({"name":name})).await?.is_some()
        {
            skipped += 1;
            continue;
        }
        let kind = guess(&data, &path);
        let mut row = core(&resolve(&app, kind, &data).await?)?;
        remaining = remaining
            .checked_sub(string(&row["setting"]).len())
            .ok_or_else(|| ApiError::new(413, "Resolved presets exceed 64 MiB"))?;
        infer(&mut row, name);
        merge(
            &mut row,
            json!({
                "name": name,
                "source": "orcaslicer",
                "preset_type": kind,
                "inherits": data["inherits"].as_str(),
                "version": scalar(&data["version"])
            }),
        );
        pending.push(row);
    }
    let mut tx = app.db.begin().await?;
    let mut imported = 0;
    for row in pending {
        if tx.one(LOCAL, json!({"name":row["name"]})).await?.is_some() {
            skipped += 1;
            continue;
        }
        tx.insert(LOCAL, row).await?;
        imported += 1;
    }
    sync::local(&mut tx, &a).await?;
    tx.commit().await?;
    Ok(Json(json!({
        "success": imported>0||skipped>0&&errors.is_empty(),
        "imported": imported,
        "skipped": skipped,
        "errors": errors
    })))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyRequest {
    base_revision_id: i64,
    name: String,
    #[serde(default)]
    overrides: BTreeMap<String, Value>,
    #[serde(default)]
    share_local_copy: bool,
}
async fn copy(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    a.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    let result = copy_filament(&mut tx, &a, pid, body).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(result)))
}

/// Create a derived filament and copy its compatibility mappings in the caller's transaction.
/// The caller controls permissions and commits the transaction.
///
/// # Errors
/// Returns an error if the base changed, is inaccessible, or the overrides are invalid.
pub async fn copy_filament(tx: &mut Tx, a: &Actor, pid: i64, body: Value) -> ApiResult<Value> {
    let body: CopyRequest = serde_json::from_value(body)
        .map_err(|_| ApiError::invalid("Invalid filament copy request"))?;
    let name = body.name.trim();
    if name.is_empty()
        || name.chars().count() > 300
        || name.chars().any(char::is_control)
        || body.base_revision_id < 1
    {
        return Err(ApiError::invalid("Invalid name or base revision"));
    }
    if body.overrides.len() > 512 || serde_json::to_vec(&body.overrides)?.len() > 128 * 1024 {
        return Err(ApiError::invalid("Filament changes too large"));
    }
    for (k, v) in &body.overrides {
        if !k.starts_with(|c: char| c.is_ascii_lowercase())
            || !k
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            || k.starts_with("compatible_")
            || matches!(
                k.as_str(),
                "name"
                    | "type"
                    | "from"
                    | "inherits"
                    | "setting_id"
                    | "filament_id"
                    | "filament_settings_id"
                    | "version"
                    | "instantiation"
                    | "is_custom_defined"
                    | "nozzle_diameter"
            )
            || v.is_object()
            || list(v).len() > 64
            || list(v).iter().any(|e| e.is_object() || e.is_array())
        {
            return Err(ApiError::invalid("Invalid filament override"));
        }
    }
    let p = profile(tx, a, pid).await?;
    let acc = account(tx, a, positive(&p["account_id"])?).await?;
    let active = tx
        .one(ACTIVE, json!({"profile_id":pid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Active filament profile not found"))?;
    if p["profile_type"] != "filament" {
        return Err(ApiError::bad("Only filament profiles can be edited here"));
    }
    let r = tx.get(REV, positive(&active["revision_id"])?).await?;
    if !p["tombstoned_at"].is_null()
        || acc["sync_frozen"] == true
        || r["review_state"] != "approved"
        || r["id"] != body.base_revision_id
    {
        return Err(ApiError::conflict(
            "Filament profile changed or unavailable",
        ));
    }
    let mut data = r["content"].clone();
    merge(&mut data, json!(body.overrides));
    data["name"] = json!(name);
    if acc["source"] == "standard" {
        remove(&mut data, "inherits")
    }
    remove(&mut data, "setting_id");
    let key = format!("LC{}", uuid::Uuid::new_v4().simple());
    let data = materialize(data, "filament", &key, name)?;
    let shared = body.share_local_copy || a.user_id.is_none();
    let (remote, item, local_id) = if shared {
        let mut row = core(&data)?;
        merge(
            &mut row,
            json!({"name":name,"source":"manual","preset_type":"filament"}),
        );
        let local = tx.insert(LOCAL, row).await?;
        (
            "installation".to_owned(),
            sync::Item::local(&local)?,
            Some(id(&local)?),
        )
    } else {
        let local = tx
            .one(
                ACCOUNT,
                json!({"source":"local","sharing_state":"private","user_id":a.user_id}),
            )
            .await?;
        let remote = local
            .map(|v| string(&v["remote_account_id"]).to_owned())
            .unwrap_or_else(|| format!("user:{}", uuid::Uuid::new_v4().simple()));
        (
            remote,
            sync::Item::new(key, name.into(), "filament", data, Value::Null)?,
            None,
        )
    };
    let result = sync::ingest(
        tx,
        a,
        sync::Snapshot {
            source: "local",
            remote: &remote,
            name: if shared {
                "LayerCove local presets"
            } else {
                "Private filament copies"
            },
            owner: if shared { None } else { a.user_id },
            cursor: None,
            items: vec![item],
            partial: true,
        },
    )
    .await?;
    let rid = positive(&result["revision_ids"][0])?;
    let new = tx.get(REV, rid).await?;
    for m in tx.find(MAPPING, json!({"profile_id":pid})).await? {
        a.printer(positive(&m["printer_id"])?)?;
        tx.insert(
            MAPPING,
            json!({
                "profile_id": new["profile_id"],
                "printer_id": m["printer_id"],
                "created_by_user_id": a.user_id
            }),
        )
        .await?;
    }
    Ok(json!({"profile_id":new["profile_id"],"revision_id":rid,"local_preset_id":local_id}))
}
