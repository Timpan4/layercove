//! Single-use frame handoff and Obico's per-print probability filter.
use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::ErrorKind,
};
use tokio::time::sleep;

const TTL: Duration = Duration::from_secs(30);
const HISTORY: usize = 50;
const SHORT: usize = 310;
const LONG: usize = 7200;
const WARMUP: u64 = 30;

fn directory(app: &App) -> PathBuf {
    app.data_dir.join("obico")
}

struct Settings {
    enabled: bool,
    ml_url: String,
    external_url: String,
    sensitivity: String,
    action: String,
    interval: u64,
    printers: Option<HashSet<i64>>,
}

impl Settings {
    async fn load(app: &App) -> ApiResult<Self> {
        let db = &app.db;
        let printers = db
            .setting("obico_enabled_printers")
            .await?
            .filter(|s| !s.is_empty())
            .map(|s| serde_json::from_str(&s).unwrap_or_default());
        Ok(Self {
            enabled: db
                .setting("obico_enabled")
                .await?
                .is_some_and(|s| s.eq_ignore_ascii_case("true")),
            ml_url: db
                .setting("obico_ml_url")
                .await?
                .unwrap_or_default()
                .trim_end_matches('/')
                .to_owned(),
            external_url: db
                .setting("external_url")
                .await?
                .unwrap_or_default()
                .trim_end_matches('/')
                .to_owned(),
            sensitivity: db
                .setting("obico_sensitivity")
                .await?
                .unwrap_or_else(|| "medium".into()),
            action: db
                .setting("obico_action")
                .await?
                .unwrap_or_else(|| "notify".into()),
            interval: db
                .setting("obico_poll_interval")
                .await?
                .and_then(|s| s.parse().ok())
                .unwrap_or(10),
            printers,
        })
    }
    fn thresholds(&self) -> (f64, f64) {
        let mult = match self.sensitivity.as_str() {
            "low" => 1.25,
            "high" => 0.75,
            _ => 1.0,
        };
        (0.38 * mult, 0.78 * mult)
    }
}

fn endpoint(base: &str, path: &str) -> ApiResult<Url> {
    let fail = || ApiError::bad("Invalid Obico URL");
    let url = Url::parse(&format!("{}{path}", base.trim_end_matches('/'))).map_err(|_| fail())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(fail());
    }
    Ok(url)
}

pub(super) async fn test(
    Extension(_app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> JsonResult {
    actor.require("settings:update")?;
    let url = input["url"]
        .as_str()
        .ok_or_else(|| ApiError::invalid("URL is required"))?;
    let failure =
        |reason: &str| Json(json!({"ok":false,"status_code":null,"body":null,"error":reason}));
    if url.is_empty() {
        return Ok(failure("URL is empty"));
    }
    let ping = async {
        let url = endpoint(url, "/hc/")?;
        let resp = network::client(&url).await?.get(url)?.send().await?;
        let status = resp.status().as_u16();
        let data = body(resp, 64 * 1024).await?;
        let text = String::from_utf8_lossy(&data);
        let text = text.trim();
        Ok::<_, ApiError>(Json(
            json!({"ok":status==200&&text.eq_ignore_ascii_case("ok"),"status_code":status,"body":text,"error":null}),
        ))
    };
    Ok(match timeout(Duration::from_secs(5), ping).await {
        Ok(Ok(reply)) => reply,
        Ok(Err(_)) => failure("Could not contact Obico ML API"),
        Err(_) => failure("Obico ML API timed out"),
    })
}

fn frame_path(app: &App, nonce: &str) -> PathBuf {
    directory(app).join(format!("{}.jpg", hex::encode(Sha256::digest(nonce))))
}

pub(super) async fn cached_frame(
    Extension(app): Extension<App>,
    Path(nonce): Path<String>,
) -> ApiResult<Response> {
    let missing = || ApiError::not_found("Frame not found or expired");
    if nonce.len() != 43 || URL_SAFE_NO_PAD.decode(&nonce).is_err() {
        return Err(missing());
    }
    let path = frame_path(&app, &nonce);
    // Atomic rename is the consume operation, including across replicas.
    let consumed = directory(&app).join(format!("{}.used", Uuid::new_v4()));
    fs::rename(&path, &consumed).await.map_err(|_| missing())?;
    let consumed = tempfile::TempPath::try_from_path(consumed)?;
    let meta = fs::metadata(&consumed).await?;
    if !meta.is_file()
        || meta.len() > 10_000_000
        || meta.modified()?.elapsed().map_or(true, |age| age > TTL)
    {
        return Err(missing());
    }
    let data = fs::read(&consumed).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        data,
    )
        .into_response())
}

async fn detect(app: &App, settings: &Settings, pid: i64) -> ApiResult<Vec<Value>> {
    let mut url = endpoint(&settings.ml_url, "/p/")?;
    let nonce = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    let img = endpoint(
        &settings.external_url,
        &format!("/api/v1/obico/cached-frame/{nonce}"),
    )?;
    let client = network::client(&url).await?;
    let data = snapshot(app, pid).await?;
    let path = tempfile::TempPath::try_from_path(frame_path(app, &nonce))?;
    fs::write(&path, data).await?;
    url.query_pairs_mut().append_pair("img", img.as_str());
    let resp = client
        .get(url)?
        .timeout(TTL)
        .send()
        .await?
        .error_for_status()?;
    let mut payload: Value = serde_json::from_slice(&body(resp, 1024 * 1024).await?)?;
    let Value::Array(rows) = payload["detections"].take() else {
        return Err(ApiError::bad("Invalid Obico detection response"));
    };
    Ok(rows)
}

#[derive(Default, Serialize, Deserialize)]
struct Print {
    name: String,
    archive: Option<i64>,
    count: u64,
    mean: f64,
    short_sum: f64,
    long_sum: f64,
    values: VecDeque<f64>,
    class: String,
    fired: bool,
}
impl Print {
    fn update(&mut self, p: f64, (low, high): (f64, f64)) -> f64 {
        self.count += 1;
        self.mean = if self.count == 1 {
            p
        } else {
            (2.0 * p + 11.0 * self.mean) / 13.0
        };
        if self.values.len() >= SHORT {
            self.short_sum -= self.values[self.values.len() - SHORT];
        }
        if self.values.len() >= LONG
            && let Some(value) = self.values.pop_front()
        {
            self.long_sum -= value;
        }
        self.values.push_back(p);
        self.short_sum += p;
        self.long_sum += p;
        let score = if self.count <= WARMUP {
            0.0
        } else {
            self.mean.max(
                self.short_sum / self.values.len().min(SHORT) as f64
                    - self.long_sum / self.values.len() as f64,
            )
        };
        self.class = if score >= high {
            "failure"
        } else if score >= low {
            "warning"
        } else {
            "safe"
        }
        .into();
        score
    }
}
fn rounded(x: f64) -> f64 {
    (x * 10000.).round() / 10000.
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    printers: HashMap<i64, Print>,
    history: VecDeque<Value>,
    error: Option<String>,
}
impl State {
    async fn load(app: &App) -> ApiResult<Self> {
        match fs::read(directory(app).join("state.json")).await {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    async fn save(&self, app: &App) -> ApiResult<()> {
        let dir = directory(app);
        let tmp = dir.join("state.tmp");
        fs::write(&tmp, serde_json::to_vec(self)?).await?;
        fs::rename(tmp, dir.join("state.json")).await?;
        Ok(())
    }
    async fn poll(&mut self, app: &App, settings: &Settings) -> ApiResult<()> {
        let mut active = HashSet::new();
        self.error = None;
        for printer in app.db.list("printers").await? {
            let pid = id(&printer)?;
            if settings
                .printers
                .as_ref()
                .is_some_and(|ids| !ids.contains(&pid))
            {
                continue;
            }
            let status = app.status(pid).await?;
            if !printing(&status) {
                continue;
            }
            active.insert(pid);
            let name = print_name(&status);
            let archive = status["current_archive_id"].as_i64();
            let state = self.printers.entry(pid).or_default();
            if state.name != name || state.archive != archive {
                *state = Print {
                    name: name.into(),
                    archive,
                    class: "safe".into(),
                    ..Print::default()
                };
            }
            if settings.external_url.is_empty() {
                self.error = Some("Set External URL so Obico can retrieve the snapshot".into());
                continue;
            }
            let Ok(rows) = detect(app, settings, pid).await else {
                self.error = Some(format!(
                    "Failed to capture or classify camera frame for printer {pid}"
                ));
                continue;
            };
            let probability = rows
                .iter()
                .filter_map(|row| row[1].as_f64().or_else(|| row[1].as_str()?.parse().ok()))
                .filter(|v| v.is_finite())
                .sum::<f64>();
            if !probability.is_finite() {
                self.error = Some("Invalid Obico probability".into());
                continue;
            }
            let score = state.update(probability, settings.thresholds());
            if !rows.is_empty() || state.class != "safe" {
                self.history.push_front(json!({"printer_id":pid,"task_name":name,"timestamp":now(),"current_p":rounded(probability),"score":rounded(score),"class":state.class,"detections":rows.len()}));
                self.history.truncate(HISTORY);
            }
            if state.class == "failure" && !state.fired {
                let latest = app.status(pid).await?;
                if !printing(&latest)
                    || print_name(&latest) != name
                    || latest["current_archive_id"] != status["current_archive_id"]
                {
                    continue;
                }
                // Never repeat an uncertain physical action after a worker handover.
                state.fired = true;
                self.save(app).await?;
                if action(app, &printer, name, score, &settings.action)
                    .await
                    .is_err()
                {
                    self.error = Some(format!("Action dispatch failed for printer {pid}"))
                }
            }
        }
        self.printers.retain(|pid, _| active.contains(pid));
        Ok(())
    }
}

async fn action(app: &App, printer: &Value, name: &str, score: f64, action: &str) -> ApiResult<()> {
    let pid = id(printer)?;
    let mut result = Ok(());
    if matches!(action, "pause" | "pause_and_off") {
        result = app.command(pid, "pause", json!({})).await.map(|_| ());
    }
    if action == "pause_and_off" && result.is_ok() {
        result = crate::notifications::turn_off(app, pid).await;
    }
    app.publish(json!({"type":"ai_failure_detection","printer_id":pid,"printer_name":printer["name"],"task_name":name,"confidence":score,"action":action})).await?;
    result
}

async fn owner(app: &App) -> ApiResult<Option<std::fs::File>> {
    let dir = directory(app);
    fs::create_dir_all(&dir).await?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("worker.lock"))
        .await?
        .into_std()
        .await;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

pub(super) async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> JsonResult {
    actor.require("settings:read")?;
    let settings = Settings::load(&app).await?;
    let (low, high) = settings.thresholds();
    let state = State::load(&app).await?;
    let mut per_printer = json!({});
    for (pid, p) in state.printers {
        if actor.printer(pid).is_ok() {
            per_printer[pid.to_string()] =
                json!({"class":p.class,"frame_count":p.count,"score":rounded(p.mean)});
        }
    }
    let history = state
        .history
        .into_iter()
        .filter(|v| {
            v["printer_id"]
                .as_i64()
                .is_some_and(|pid| actor.printer(pid).is_ok())
        })
        .collect::<Vec<_>>();
    let running = owner(&app).await?.is_none();
    let ml_url = endpoint(&settings.ml_url, "")
        .map(|_| settings.ml_url)
        .unwrap_or_default();
    Ok(Json(
        json!({"is_running":running,"last_error":state.error,"per_printer":per_printer,"thresholds":{"low":low,"high":high},"history":history,
        "enabled":settings.enabled,"ml_url":ml_url,"sensitivity":settings.sensitivity,"action":settings.action,"poll_interval":settings.interval,"external_url_configured":!settings.external_url.is_empty()}),
    ))
}

pub(super) async fn run(app: &App) -> ApiResult<()> {
    let _owner = loop {
        if let Some(file) = owner(app).await? {
            break file;
        }
        sleep(Duration::from_secs(1)).await;
    };
    let mut entries = fs::read_dir(directory(app)).await?;
    while let Some(entry) = entries.next_entry().await? {
        if matches!(
            entry.path().extension().and_then(|s| s.to_str()),
            Some("jpg" | "used")
        ) && entry.file_type().await?.is_file()
        {
            fs::remove_file(entry.path()).await?;
        }
    }
    let mut state = State::load(app).await?;
    loop {
        let settings = Settings::load(app).await?;
        if settings.enabled && !settings.ml_url.is_empty() {
            if state.poll(app, &settings).await.is_err() {
                state.error = Some("Obico polling failed".into())
            }
            state.save(app).await?;
        }
        sleep(Duration::from_secs(settings.interval.clamp(5, 86400))).await;
    }
}

#[tokio::test]
async fn failed_pause_leaves_plug_on() {
    let server = crate::testing::Server::start().await;
    let app = &server.app;
    let printer = app
        .db
        .insert("printers", json!({"id":1,"name":"Test"}))
        .await
        .unwrap();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let off = format!("http://{}/off", socket.local_addr().unwrap());
    app.db.insert("smart_plugs",json!({"name":"Test","printer_id":1,"plug_type":"rest","rest_off_url":off,"enabled":true})).await.unwrap();
    // Reject the command before delivery, while the independent plug remains reachable.
    app.shutdown.cancel();
    let result = network::test_scope(action(app, &printer, "print", 1.0, "pause_and_off"));
    tokio::select! {
        _ = socket.accept() => panic!("plug contacted after failed pause"),
        result = result => assert!(result.is_err()),
    }
}
