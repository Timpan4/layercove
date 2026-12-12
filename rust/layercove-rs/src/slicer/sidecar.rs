use super::*;
use reqwest::{
    Response,
    multipart::{Form, Part},
};
use std::path::PathBuf;
use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;

async fn configured(app: &App, key: &str, env: &str, default: &str) -> ApiResult<String> {
    let value = app
        .db
        .setting(key)
        .await?
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var(env).ok())
        .unwrap_or_else(|| default.into());
    let url = url::Url::parse(value.trim()).map_err(|_| sidecar_error())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.password().is_some()
        || !url.username().is_empty()
    {
        return Err(sidecar_error());
    }
    Ok(url.as_str().trim_end_matches('/').into())
}

pub async fn orca_url(app: &App) -> ApiResult<String> {
    configured(
        app,
        "orcaslicer_api_url",
        "SLICER_API_URL",
        "http://localhost:3003",
    )
    .await
}

async fn read_bounded(mut resp: Response, limit: usize) -> ApiResult<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| sidecar_error())? {
        if chunk.len() > limit - bytes.len() {
            return Err(mismatch());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
pub(super) async fn discovery(app: &App, url: &str, path: &str) -> ApiResult<Value> {
    let resp = app
        .http
        .get(format!("{url}/{path}"))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| sidecar_error())?;
    if resp.status().is_server_error() {
        return Err(sidecar_error());
    }
    if !resp.status().is_success() {
        return Err(mismatch());
    }
    let limit = if path == "profiles/bundled" {
        32 * 1024 * 1024
    } else {
        8 * 1024 * 1024
    };
    let bytes = read_bounded(resp, limit).await?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| mismatch())?;
    if !data.is_object() {
        return Err(mismatch());
    }
    Ok(data)
}
fn identity(v: &Value) -> ApiResult<()> {
    if v["contract_version"] != "1"
        || v["engine"]["name"] != "OrcaSlicer"
        || v["engine"]["version"] != "2.4.2"
        || v["engine"]["commit"] != "8500fcdccaa10b5099ac20d252af3a7c560046f1"
        || !string(&v["image_identity"]["digest"])
            .strip_prefix("sha256:")
            .is_some_and(is_digest)
        || !is_digest(string(&v["schema_hash"]))
        || ["process_schema", "model_state", "progress", "cancel"]
            .iter()
            .any(|k| !v["capabilities"][k].is_boolean())
        || !v["supported_scopes"].is_array()
        || array(&v["supported_scopes"]).len() > 2
        || array(&v["supported_scopes"])
            .iter()
            .any(|x| !matches!(string(x), "global" | "object"))
    {
        return Err(mismatch());
    }
    Ok(())
}
pub(super) async fn contract(app: &App, url: &str) -> ApiResult<Value> {
    let data = discovery(app, url, "capabilities").await?;
    identity(&data)?;
    Ok(fields(
        &data,
        &[
            "contract_version",
            "engine",
            "image_identity",
            "schema_hash",
            "capabilities",
            "supported_scopes",
            "calibration",
        ],
    ))
}

fn bounded(value: &Value, depth: usize) -> bool {
    depth <= 16
        && match value {
            Value::Array(a) => a.len() <= 4096 && a.iter().all(|v| bounded(v, depth + 1)),
            Value::Object(o) => {
                o.len() <= 4096
                    && o.iter()
                        .all(|(k, v)| k.len() <= 16384 && bounded(v, depth + 1))
            }
            Value::String(s) => s.len() <= 16384,
            _ => true,
        }
}
pub(super) async fn load_schema(app: &App, url: &str, kind: &str) -> ApiResult<Value> {
    if !matches!(kind, "process" | "filament" | "printer") {
        return Err(invalid("Invalid profile schema"));
    }
    let caps = contract(app, url).await?;
    let data = discovery(app, url, &format!("schema/{kind}")).await?;
    identity(&data)?;
    let payload = fields(&data, &["pages", "options", "scopes", "samples"]);
    if data["image_identity"] != caps["image_identity"]
        || kind == "process" && data["schema_hash"] != caps["schema_hash"]
        || !data["pages"].is_array()
        || array(&data["pages"]).len() > 128
        || !data["options"].is_array()
        || array(&data["options"]).iter().any(|v| !v.is_object())
        || data["scopes"].as_object().is_none_or(|map| {
            map.values().any(|scope| {
                !scope.is_string()
                    && (!scope.is_array() || array(scope).iter().any(|s| !s.is_string()))
            })
        })
        || !data["samples"].is_object()
        || !["pages", "options", "scopes", "samples"]
            .iter()
            .all(|k| bounded(&payload[k], 0))
        || digest(&payload) != data["schema_hash"]
    {
        return Err(mismatch());
    }
    for p in array(&data["pages"]) {
        if string(&p["name"]).is_empty()
            || string(&p["name"]).len() > 256
            || !p["groups"].is_array()
            || array(&p["groups"]).len() > 256
            || array(&p["groups"]).iter().any(|g| {
                string(&g["name"]).is_empty()
                    || !g["options"].is_array()
                    || array(&g["options"]).iter().any(|v| !v.is_string())
            })
        {
            return Err(mismatch());
        }
    }
    Ok(data)
}
pub(super) async fn capabilities(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    actor.require("library:upload")?;
    Ok(Json(contract(&app, &orca_url(&app).await?).await?))
}
pub(super) async fn process_schema(
    app: Extension<App>,
    actor: Extension<Actor>,
) -> ApiResult<Json<Value>> {
    // Discovery always reads the live schema, including refresh=true.
    schema(app, actor, Path("process".to_owned())).await
}
pub(super) async fn schema(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(kind): Path<String>,
) -> ApiResult<Json<Value>> {
    actor.require("library:upload")?;
    Ok(Json(
        load_schema(&app, &orca_url(&app).await?, &kind).await?,
    ))
}
pub(super) async fn profile(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(kind): Path<String>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    actor.require("library:upload")?;
    if !matches!(kind.as_str(), "printer" | "process" | "filament") {
        return Err(ApiError::not_found("Slicer profile type not found"));
    }
    let mut v = request::preset(&json!(q), 512)?;
    catalog::cloud_access(&actor, &json!({"printer_preset":v}))?;
    v["values"] = crate::profiles::resolve_preset(&app, &actor, &kind, &v).await?;
    v["preset_type"] = json!(kind);
    Ok(Json(v))
}

pub(super) struct Profiles {
    pub printer: Value,
    pub process: Value,
    pub filaments: Vec<Value>,
    pub standard: bool,
}

pub(super) struct Output {
    pub file: NamedTempFile,
    pub seconds: u64,
    pub grams: f64,
    pub mm: f64,
    pub embedded: bool,
    pub mismatch: bool,
}

struct Slice<'a> {
    app: &'a App,
    job: i64,
    url: String,
    req: &'a Value,
    model: Option<PathBuf>,
    filename: &'a str,
    profiles: Profiles,
    overrides: Value,
    arrange: bool,
    export: bool,
    plates: u64,
}

fn json_part(data: &Value, name: String) -> ApiResult<Part> {
    Ok(Part::text(data.to_string())
        .file_name(name)
        .mime_str("application/json")?)
}
impl Slice<'_> {
    async fn form(&self, plate: Option<u64>, request_id: &str, embedded: bool) -> ApiResult<Form> {
        let mut f = Form::new().text("requestId", request_id.to_owned());
        if let Some(path) = &self.model {
            let mime = match self.filename.to_ascii_lowercase().rsplit('.').next() {
                Some("3mf") => "model/3mf",
                Some("stl") => "model/stl",
                Some("step" | "stp") => "model/step",
                _ => "application/octet-stream",
            };
            f = f.part(
                "file",
                Part::file(path)
                    .await?
                    .file_name(self.filename.to_owned())
                    .mime_str(mime)?,
            );
        } else {
            f = f.text("calibration", self.req["calibration"].to_string());
        }
        if let Some(n) = plate {
            f = f.text("plate", n.to_string());
        }
        if self.export {
            f = f.text("exportType", "3mf");
        }
        if embedded {
            return Ok(f);
        }
        f = f
            .part(
                "printerProfile",
                json_part(&self.profiles.printer, "printer.json".into())?,
            )
            .part(
                "presetProfile",
                json_part(&self.profiles.process, "preset.json".into())?,
            );
        for (i, p) in self.profiles.filaments.iter().enumerate() {
            f = f.part(
                "filamentProfile",
                json_part(p, format!("filament_{}.json", i + 1))?,
            );
        }
        if self.arrange {
            f = f.text("arrange", "true");
        }
        if let Some(hash) = self.req["schema_hash"].as_str() {
            f = f.text("schemaHash", hash.to_string());
        }
        if self.req["model_state"].is_object() {
            f = f.text("modelState", self.req["model_state"].to_string());
        }
        if self.profiles.standard && self.overrides.as_object().is_some_and(|o| !o.is_empty()) {
            f = f.text("processOverrides", self.overrides.to_string());
        }
        Ok(f)
    }

    async fn progress(&self, request_id: &str, plate: Option<u64>) -> ApiResult<()> {
        let resp = self
            .app
            .http
            .get(format!("{}/slice/progress/{request_id}", self.url))
            .timeout(Duration::from_secs(5))
            .send()
            .await?;
        if resp.status() != StatusCode::OK {
            return Ok(());
        }
        let mut frame: Value = serde_json::from_slice(&read_bounded(resp, 64 * 1024).await?)?;
        if !frame.is_object() {
            return Ok(());
        }
        if self.plates > 0 {
            frame["multi_plate_index"] = json!(plate);
            frame["multi_plate_count"] = json!(self.plates);
        }
        self.app
            .db
            .update_where(
                "slice_jobs",
                json!({"id":self.job,"status":"running","sidecar_request_id":request_id}),
                json!({"progress":frame}),
            )
            .await?;
        Ok(())
    }

    async fn post(&self, plate: Option<u64>, embedded: bool) -> Result<Output, Failure> {
        let request_id = uuid::Uuid::new_v4().to_string();
        let form = self.form(plate, &request_id, embedded).await?;
        let running = self
            .app
            .db
            .update_where(
                "slice_jobs",
                json!({"id":self.job,"status":"running"}),
                json!({"sidecar_request_id":request_id}),
            )
            .await?;
        if running != 1 {
            return Err(ApiError::conflict("Slice cancelled").into());
        }
        let request = self
            .app
            .http
            .post(format!("{}/slice", self.url))
            .timeout(Duration::from_secs(300))
            .multipart(form)
            .send();
        tokio::pin!(request);
        let poll = async {
            loop {
                let _ = self.progress(&request_id, plate).await;
                tokio::time::sleep(Duration::from_secs(1)).await;
                if let Ok(row) = self.app.db.get("slice_jobs", self.job).await
                    && row["status"] != "running"
                {
                    return;
                }
            }
        };
        let response = tokio::select! {
            r=&mut request=>r.map_err(|_|sidecar_error())?,
            _=poll=>{
                if let Ok(caps)=contract(self.app,&self.url).await && caps["capabilities"]["cancel"]==true{
                    let _=self.app.http.post(format!("{}/slice/cancel/{request_id}",self.url))
                        .timeout(Duration::from_secs(10)).send().await;
                }
                return Err(ApiError::conflict("Slice cancelled").into());
            },
            _=self.app.shutdown.cancelled()=>return Err(ApiError::unavailable("Slicer worker stopped").into())
        };
        if !response.status().is_success() {
            let server = response.status().is_server_error();
            let raw = read_bounded(response, 64 * 1024)
                .await
                .map_err(|_| sidecar_error())?;
            let body = String::from_utf8_lossy(&raw);
            let detail = if let Ok(v) = serde_json::from_slice::<Value>(&raw) {
                format!("{} {}", string(&v["message"]), string(&v["details"]))
            } else {
                body.to_string()
            };
            let rejection = detail.split_once("Slicing failed with error from slicer:");
            if server && rejection.is_none() {
                return Err(Failure::Engine);
            }
            let reason = rejection
                .map_or(&*detail, |(_, r)| r)
                .trim()
                .lines()
                .next()
                .unwrap_or_default()
                .split(": Slicer process failed")
                .next()
                .unwrap_or_default();
            return Err(ApiError::bad(format!(
                "Slicer rejected input: {}",
                reason.chars().take(500).collect::<String>()
            ))
            .into());
        }
        tokio::select! {
            r=download(response, embedded)=>Ok(r?),
            _=self.app.shutdown.cancelled()=>Err(ApiError::unavailable("Slicer worker stopped").into())
        }
    }
}

enum Failure {
    Engine,
    Other(ApiError),
}
impl From<ApiError> for Failure {
    fn from(v: ApiError) -> Self {
        Self::Other(v)
    }
}
impl Failure {
    fn error(self) -> ApiError {
        match self {
            Self::Engine => ApiError::new(502, "Slicer CLI failed"),
            Self::Other(e) => e,
        }
    }
}

async fn download(mut response: Response, embedded: bool) -> ApiResult<Output> {
    let header = |key: &str| {
        response
            .headers()
            .get(key)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    let float = |key: &str| {
        header(key)
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.)
            .unwrap_or(0.)
    };
    let result = Output {
        file: NamedTempFile::new()?,
        seconds: header("x-print-time-seconds").parse().unwrap_or(0),
        grams: float("x-filament-used-g"),
        mm: float("x-filament-used-mm"),
        embedded,
        mismatch: false,
    };
    let mut dest = tokio::fs::File::from_std(result.file.reopen()?);
    let mut len = 0u64;
    while let Some(bytes) = response.chunk().await.map_err(|_| sidecar_error())? {
        len += bytes.len() as u64;
        if len > project::MAX_BYTES {
            return Err(ApiError::new(502, "Slicer artifact exceeds upload limit"));
        }
        dest.write_all(&bytes).await?;
    }
    dest.flush().await?;
    if len == 0 {
        return Err(ApiError::new(502, "Slicer returned an empty artifact"));
    }
    Ok(result)
}

pub(super) async fn execute(
    app: &App,
    job: &Value,
    source: &jobs::Source,
    mut profiles: Profiles,
) -> ApiResult<Output> {
    let req = &job["request_snapshot"];
    let export = req["destination_artifact_kind"] != "klipper_gcode";
    let url = if !export || !req["schema_hash"].is_null() {
        orca_url(app).await?
    } else {
        match app.db.setting("preferred_slicer").await?.as_deref() {
            Some("orcaslicer") => orca_url(app).await?,
            Some("bambu_studio" | "") | None => {
                configured(
                    app,
                    "bambu_studio_api_url",
                    "BAMBU_STUDIO_API_URL",
                    "http://localhost:3001",
                )
                .await?
            }
            _ => return Err(ApiError::bad("Unknown preferred slicer")),
        }
    };
    let mut overrides = req.get("process_overrides").cloned().unwrap_or(json!({}));
    if !string(&req["bed_type"]).is_empty() {
        overrides["curr_bed_type"] = req["bed_type"].clone();
    }
    let mut arrange = req["arrange"] == true || req["model_state"]["arrange"] == true;
    let plate = req["plate"].as_u64();
    let mut plates = 0;
    let mut model = source.path.clone();
    let mut project = None;
    if source.filename.to_ascii_lowercase().ends_with(".3mf")
        && let Some(path) = model.clone()
    {
        let p = project::prepare(path, plate).await?;
        if let Some(file) = &p.sanitized {
            model = Some(file.path().to_owned());
        }
        arrange |= p.cross_class(&profiles);
        if export {
            p.patch(&mut profiles, &mut overrides);
            if arrange && plate == Some(0) {
                plates = p.count;
                if plates == 0 {
                    return Err(ApiError::bad("Cannot determine source plate count"));
                }
            }
        }
        project = Some(p);
    }
    if !profiles.standard {
        merge(&mut profiles.process, overrides.clone());
    }
    if let Some(hash) = req["schema_hash"].as_str() {
        let schema = load_schema(app, &url, "process").await?;
        if schema["schema_hash"] != hash {
            return Err(mismatch());
        }
        request::validate_scope(
            if profiles.standard {
                &overrides
            } else {
                &req["process_overrides"]
            },
            &schema,
            "global",
        )?;
        if req["model_state"].is_object() && schema["capabilities"]["model_state"] != true {
            return Err(ApiError::bad("Slicer does not support model state"));
        }
        for obj in array(&req["model_state"]["objects"]) {
            request::validate_scope(&obj["overrides"], &schema, "object")?;
        }
    } else if profiles.standard && overrides.as_object().is_some_and(|o| !o.is_empty()) {
        return Err(ApiError::bad(
            "schema_hash is required for standard process overrides",
        ));
    }
    let slice = Slice {
        app,
        job: id(job)?,
        url,
        req,
        model,
        filename: &source.filename,
        profiles,
        overrides,
        arrange,
        export,
        plates,
    };
    if plates > 0 {
        let mut results = Vec::new();
        let mut size = 0;
        for n in 1..=plates {
            let output = slice.post(Some(n), false).await.map_err(Failure::error)?;
            size += output.file.as_file().metadata()?.len();
            if size > project::MAX_BYTES {
                return Err(ApiError::new(502, "Combined slice exceeds upload limit"));
            }
            results.push(output);
        }
        return project::combine(results, source.path.clone()).await;
    }
    match slice.post(plate, false).await {
        Err(Failure::Engine) if export && req["schema_hash"].is_null() && project.is_some() => {
            let mut out = slice.post(plate, true).await.map_err(Failure::error)?;
            out.mismatch = project.is_some_and(|p| p.mismatch(&slice.profiles));
            Ok(out)
        }
        result => result.map_err(Failure::error),
    }
}
