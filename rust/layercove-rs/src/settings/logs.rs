use super::*;
use regex::Regex;
use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::mpsc;
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
use tracing_subscriber::{Layer, layer::Context};

const MAX_LOG: u64 = 10 * 1024 * 1024;
const ENABLED: &str = "debug_logging_enabled";
const ENABLED_AT: &str = "debug_logging_enabled_at";
static DEBUG: AtomicBool = AtomicBool::new(false);
static SINK: Mutex<Option<mpsc::Sender<String>>> = Mutex::new(None);

struct LogLayer;
pub fn log_layer<S: Subscriber>() -> impl Layer<S> {
    LogLayer
}

#[derive(Default)]
struct Message(String);
impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        // Never log arbitrary structured fields (headers, bodies or tokens).
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl<S: Subscriber> Layer<S> for LogLayer {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let meta = event.metadata();
        let target = meta.target();
        if !target.starts_with("layercove")
            || *meta.level() == tracing::Level::TRACE
            || (*meta.level() == tracing::Level::DEBUG && !DEBUG.load(Ordering::Relaxed))
        {
            return;
        }
        let Some(sender) = SINK.lock().ok().and_then(|s| s.clone()) else {
            return;
        };
        let mut message = Message::default();
        event.record(&mut message);
        if message.0.is_empty() {
            return;
        }
        let level = if *meta.level() == tracing::Level::WARN {
            "WARNING"
        } else {
            meta.level().as_str()
        };
        let mut text = message.0.replace(['\r', '\n'], " ");
        text.truncate(text.floor_char_boundary(8192));
        let _ = sender.try_send(format!(
            "{} {level} [{target}] {text}\n",
            Utc::now().format("%F %T,%3f")
        ));
    }
}

fn directory(base: &Path, create: bool) -> io::Result<PathBuf> {
    let dir = base.join("logs");
    if create {
        fs::create_dir_all(&dir)?
    }
    if !dir.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("Invalid log directory"));
    }
    Ok(dir.join("bambuddy.log"))
}

fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .mode(0o600);
    }
    options
}

fn append(base: &Path, lines: Vec<String>) -> io::Result<()> {
    let path = directory(base, true)?;
    let mut file = options().create(true).append(true).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Invalid log file"));
    }
    file.lock()?;
    if file.metadata()?.len() >= MAX_LOG {
        file.set_len(0)?;
    }
    for line in lines {
        file.write_all(sanitize(&line).as_bytes())?;
    }
    file.flush()
}

/// Each API process drains its own bounded tracing queue into the shared
/// application log. DB state controls the log level on all replicas.
pub async fn worker(app: App) -> ApiResult<()> {
    let (sender, mut receiver) = mpsc::channel(512);
    *SINK
        .lock()
        .map_err(|_| ApiError::internal("Logging unavailable"))? = Some(sender);
    let mut timer = tokio::time::interval(std::time::Duration::from_secs(2));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let mut lines = Vec::new();
        tokio::select! {
            biased;
            _=app.shutdown.cancelled()=>{receiver.close();while let Ok(line)=receiver.try_recv(){lines.push(line)}}
            _=timer.tick()=>{
                if let Ok(value)=app.db.setting(ENABLED).await{DEBUG.store(value.as_deref()==Some("true"),Ordering::Relaxed);}
                continue
            }
            n=receiver.recv_many(&mut lines,64)=>if n==0{break},
        }
        let root = app.data_dir.clone();
        if !lines.is_empty()
            && !matches!(
                tokio::task::spawn_blocking(move || append(&root, lines)).await,
                Ok(Ok(()))
            )
        {
            eprintln!("Cannot append to the application log");
        }
        if receiver.is_closed() && receiver.is_empty() {
            break;
        }
    }
    Ok(())
}

pub(super) struct Redactor(Vec<(String, &'static str)>);
impl Redactor {
    pub(super) async fn load(app: &App) -> ApiResult<Self> {
        let mut values = Vec::new();
        let mut add = |value: &str, label| {
            if value.len() >= 3 {
                values.push((value.to_owned(), label));
            }
        };
        for (table, columns) in [
            (
                "printers",
                &[
                    ("name", "[PRINTER]"),
                    ("serial_number", "[SERIAL]"),
                    ("ip_address", "[IP]"),
                    ("access_code", "[ACCESS_CODE]"),
                    ("external_camera_url", "[CAMERA]"),
                ][..],
            ),
            (
                "virtual_printers",
                &[
                    ("name", "[VIRTUAL_PRINTER]"),
                    ("access_code", "[ACCESS_CODE]"),
                ],
            ),
            ("users", &[("username", "[USER]"), ("email", "[EMAIL]")]),
            (
                "moonraker_printer_configs",
                &[
                    ("api_key_ciphertext", "[MOONRAKER_API_KEY]"),
                    ("authorization_ciphertext", "[MOONRAKER_AUTHORIZATION]"),
                ],
            ),
        ] {
            for row in app.db.list(table).await? {
                for &(column, label) in columns {
                    if let Some(raw) = row[column].as_str() {
                        if raw.starts_with("fernet:") {
                            if let Ok(plain) = app.decrypt(raw) {
                                add(&plain, label);
                            }
                        } else {
                            add(raw, label);
                        }
                    }
                }
            }
        }
        for row in app.db.list("settings").await? {
            let key = row["key"].as_str().unwrap_or_default();
            if SECRETS.contains(&key)
                || [
                    "password",
                    "secret",
                    "token",
                    "api_key",
                    "access_code",
                    "email",
                ]
                .iter()
                .any(|suffix| key.ends_with(suffix))
            {
                let raw = row["value"].as_str().unwrap_or_default();
                if let Ok(value) = app.decrypt(raw) {
                    add(&value, "[SECRET]");
                }
            }
        }
        add(&app.encryption_key, "[SECRET]");
        add(&app.jwt_secret, "[SECRET]");
        if let Some(token) = configured("HA_TOKEN") {
            add(&token, "[SECRET]");
        }
        values.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
        Ok(Self(values))
    }

    pub(super) fn clean(&self, text: &str) -> String {
        let mut result = sanitize(text);
        for (raw, label) in &self.0 {
            if result.contains(raw) {
                result = result.replace(raw, label);
            }
        }
        result
    }
}

fn sanitize(text: &str) -> String {
    static RULES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
        (r"(?i)((?:https?|rtsps?|mqtts?)://)[^/@\s]+@","${1}[CREDENTIALS]@"),
        (r"fernet:[A-Za-z0-9_-]+={0,2}","[SECRET]"),
        (r#"(?i)(\bx-api-key\b["']?\s*[:=]\s*["']?)[^"'\s,;}]+"#,"${1}[MOONRAKER_API_KEY]"),
        (r#"(?i)(\bauthorization\b["']?\s*[:=]\s*["']?)(?:(?:bearer|basic)\s+)?[^"'\s,;}]+"#,"${1}[MOONRAKER_AUTHORIZATION]"),
        (r#"(?i)(\b(?:[a-z_]*(?:token|password|secret|access_code|api_key)|jwt)\b["']?\s*[:=]\s*)(?:"[^"]*"|'[^']*'|[^&,\s;}]+)"#,"${1}[SECRET]"),
        (r"(?i)\b(?:bb_[a-z0-9_-]{8,}|eyJ[A-Za-z0-9_.-]+)\b","[SECRET]"),
        (r"(?i)\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b","[EMAIL]"),
        (r"(?i)\b0[0-3][A-Z0-9]{10,14}\b","[SERIAL]"),
        (r"\b(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]\d|\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]\d|\d)\b","[IP]"),
        (r"/(home|Users|opt)/[^/\s]+/","/${1}/[user]/"),
    ].into_iter().map(|(pattern,replace)|(Regex::new(pattern).unwrap(),replace)).collect()
    });
    let mut clean = text.to_owned();
    for (pattern, replace) in RULES.iter() {
        if let std::borrow::Cow::Owned(next) = pattern.replace_all(&clean, *replace) {
            clean = next;
        }
    }
    clean
}

fn tail(base: &Path) -> io::Result<Option<String>> {
    let opened = directory(base, false).and_then(|path| options().read(true).open(path));
    let mut file = match opened {
        Ok(f) => f,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("Invalid log file"));
    }
    let offset = meta.len().saturating_sub(MAX_LOG);
    file.seek(SeekFrom::Start(offset))?;
    let mut data = Vec::new();
    file.take(MAX_LOG).read_to_end(&mut data)?;
    let start = if offset > 0 {
        data.iter()
            .position(|&b| b == b'\n')
            .map_or(data.len(), |i| i + 1)
    } else {
        0
    };
    Ok(Some(String::from_utf8_lossy(&data[start..]).into_owned()))
}

pub(super) async fn content(app: &App) -> ApiResult<Option<String>> {
    let base = app.data_dir.clone();
    let redactor = Redactor::load(app).await?;
    read_sanitized(base, redactor).await
}

pub(super) async fn read_sanitized(base: PathBuf, redactor: Redactor) -> ApiResult<Option<String>> {
    tokio::task::spawn_blocking(move || tail(&base).map(|s| s.map(|s| redactor.clean(&s))))
        .await
        .map_err(|_| ApiError::internal("Unable to read log"))?
        .map_err(Into::into)
}

#[derive(Deserialize, Default)]
pub(super) struct LogQuery {
    limit: Option<usize>,
    level: Option<String>,
    search: Option<String>,
}

#[derive(serde::Serialize)]
struct Entry {
    timestamp: String,
    level: String,
    logger_name: String,
    message: String,
}

fn entries(text: &str, query: &LogQuery, limit: usize) -> Vec<Entry> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(\d{4}-\d\d-\d\d\s+\d\d:\d\d:\d\d,\d{3})\s+(\w+)\s+\[([^\]]+)\]\s+(.*)$")
            .unwrap()
    });
    let search = query
        .search
        .as_ref()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let mut found = Vec::new();
    let mut extra = Vec::new();
    for line in text.lines().rev() {
        let Some(parts) = LINE.captures(line.trim()) else {
            if !line.trim().is_empty() {
                extra.push(line.trim_end());
            }
            continue;
        };
        if query
            .level
            .as_ref()
            .is_some_and(|s| !s.is_empty() && !parts[2].eq_ignore_ascii_case(s))
        {
            extra.clear();
            continue;
        }
        let mut message = parts[4].to_owned();
        for line in extra.drain(..).rev() {
            message.push('\n');
            message.push_str(line);
        }
        if !search.is_empty()
            && !message.to_lowercase().contains(&search)
            && !parts[3].to_lowercase().contains(&search)
        {
            continue;
        }
        found.push(Entry {
            timestamp: parts[1].to_owned(),
            level: parts[2].to_owned(),
            logger_name: parts[3].to_owned(),
            message,
        });
        if found.len() == limit {
            break;
        }
    }
    found
}

pub(super) async fn read(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<LogQuery>,
) -> Reply {
    actor.require("settings:read")?;
    let limit = query.limit.unwrap_or(200);
    if !(1..=1000).contains(&limit) {
        return Err(ApiError::invalid("limit must be between 1 and 1000"));
    }
    let text = content(&app).await?.unwrap_or_default();
    let result = tokio::task::spawn_blocking(move || {
        let rows = entries(&text, &query, limit);
        json!({"total_in_file":text.lines().count(),"filtered_count":rows.len(),"entries":rows})
    })
    .await
    .map_err(|_| ApiError::internal("Log search failed"))?;
    Ok(Json(result))
}

pub(super) async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    require_update(&actor)?;
    let result = tokio::task::spawn_blocking(move || -> io::Result<()> {
        let file = options()
            .write(true)
            .open(directory(&app.data_dir, false)?)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("Invalid log file"));
        }
        file.lock()?;
        file.set_len(0)
    })
    .await
    .map_err(|_| ApiError::internal("Cannot clear log"))?;
    match result {
        Ok(()) => Ok(Json(json!({"message":"Logs cleared successfully"}))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            Ok(Json(json!({"message":"Log file does not exist"})))
        }
        Err(_) => Err(ApiError::internal(
            "Failed to clear logs. Check server logs for details.",
        )),
    }
}

fn state(enabled: bool, since: &str) -> Json<Value> {
    let at = timestamp(since).filter(|_| enabled);
    Json(
        json!({"enabled":enabled,"enabled_at":at,"duration_seconds":at.map(|at|(Utc::now()-at).num_seconds().max(0))}),
    )
}

pub(super) async fn enabled(app: &App) -> ApiResult<bool> {
    Ok(app.db.setting(ENABLED).await?.as_deref().and_then(boolean) == Some(true))
}

pub(super) async fn debug(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("settings:read")?;
    Ok(state(
        enabled(&app).await?,
        &app.db.setting(ENABLED_AT).await?.unwrap_or_default(),
    ))
}

async fn set(tx: &mut Tx, enabled: bool) -> ApiResult<Json<Value>> {
    let since = if enabled { crate::now() } else { String::new() };
    tx.set_setting(ENABLED, &enabled.to_string()).await?;
    tx.set_setting(ENABLED_AT, &since).await?;
    Ok(state(enabled, &since))
}

#[derive(Deserialize)]
pub(super) struct Toggle {
    enabled: bool,
}
pub(super) async fn toggle(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Toggle>,
) -> Reply {
    require_update(&actor)?;
    let mut tx = app.db.begin().await?;
    let response = set(&mut tx, input.enabled).await?;
    tx.commit().await?;
    DEBUG.store(input.enabled, Ordering::Relaxed);
    Ok(response)
}

pub(super) async fn start(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    require_update(&actor)?;
    let mut tx = app.db.begin().await?;
    let was_debug = tx.setting(ENABLED).await?.as_deref().and_then(boolean) == Some(true);
    if !was_debug {
        let _ = set(&mut tx, true).await?;
    }
    tx.commit().await?;
    DEBUG.store(true, Ordering::Relaxed);
    Ok(Json(json!({"started":true,"was_debug":was_debug})))
}

#[derive(Deserialize)]
pub(super) struct Stop {
    #[serde(default)]
    was_debug: bool,
}

pub(super) async fn stop(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(input): Query<Stop>,
) -> Reply {
    actor.require("settings:read")?;
    if !input.was_debug {
        require_update(&actor)?;
        let mut tx = app.db.begin().await?;
        let _ = set(&mut tx, false).await?;
        tx.commit().await?;
        DEBUG.store(false, Ordering::Relaxed);
    }
    let text = content(&app).await?.unwrap_or_default();
    let mut lines = text.lines().rev().take(200).collect::<Vec<_>>();
    lines.reverse();
    Ok(Json(json!({"logs":lines.join("\n")})))
}

struct Signature {
    id: &'static str,
    logger: &'static str,
    patterns: &'static [&'static str],
    count: usize,
    anchor: &'static str,
}

const CATALOG: &[Signature] = &[
    Signature {
        id: "ftp-auth-rejected",
        logger: "bambu_ftp",
        patterns: &["ftp connection permission error"],
        count: 1,
        anchor: "wrong-access-code",
    },
    Signature {
        id: "ftp-connection-timeout",
        logger: "bambu_ftp",
        patterns: &["ftp connection timed out"],
        count: 3,
        anchor: "ftps-port-990-blocked",
    },
    Signature {
        id: "ftp-ssl-error",
        logger: "bambu_ftp",
        patterns: &["ftp ssl error connecting"],
        count: 3,
        anchor: "ftps-tls-failure",
    },
    Signature {
        id: "mqtt-connection-flapping",
        logger: "bambu_mqtt",
        patterns: &["forcing mqtt reconnect", "hard reset reconnect failed"],
        count: 5,
        anchor: "mqtt-connection-unstable",
    },
    Signature {
        id: "camera-connection-refused",
        logger: "camera",
        patterns: &[
            "chamber image: connection refused",
            "chamber image: connection timeout",
            "camera connection test failed",
        ],
        count: 3,
        anchor: "camera-rtsps-port-322",
    },
    Signature {
        id: "database-locked",
        logger: "",
        patterns: &["database is locked"],
        count: 1,
        anchor: "database-is-locked",
    },
];

fn scan(content: Option<String>) -> Value {
    let rows = entries(
        content.as_deref().unwrap_or_default(),
        &LogQuery::default(),
        4000,
    );
    let mut hits: [Vec<&Entry>; CATALOG.len()] = std::array::from_fn(|_| Vec::new());
    for row in &rows {
        if !matches!(
            row.level.as_str(),
            "WARN" | "WARNING" | "ERROR" | "CRITICAL"
        ) {
            continue;
        }
        let message = row.message.to_lowercase();
        for (i, sig) in CATALOG.iter().enumerate() {
            let logger = &row.logger_name;
            let source = sig.logger.is_empty()
                || logger.starts_with(&format!("backend.app.services.{}", sig.logger))
                || logger.starts_with(if sig.logger == "camera" {
                    "layercove_rs::camera"
                } else {
                    "layercove_rs::bambu"
                });
            if source && sig.patterns.iter().any(|p| message.contains(p)) {
                hits[i].push(row)
            }
        }
    }
    let mut findings = Vec::new();
    let mut environment = 0;
    for (sig, matches) in CATALOG.iter().zip(hits) {
        if matches.len() < sig.count {
            continue;
        }
        let newest = matches[0];
        let first = newest.message.lines().next().unwrap_or_default();
        let mut sample: String = first.chars().take(400).collect();
        if first.len() > sample.len() {
            sample.push('…')
        }
        let category = if sig.logger.is_empty() {
            environment += 1;
            "environment"
        } else {
            "layer8"
        };
        findings.push(json!({"signature_id":sig.id,"severity":if sig.count==1{"error"}else{"warning"},
            "category":category,"wiki_anchor":sig.anchor,"count":matches.len(),"last_seen":newest.timestamp,
            "first_seen":matches[matches.len()-1].timestamp,"sample":sample}));
    }
    findings.sort_by_key(|v| {
        (
            v["category"] != "layer8",
            v["severity"] != "error",
            std::cmp::Reverse(v["count"].as_u64()),
        )
    });
    json!({"findings":findings,"scanned_entries":rows.len(),"log_available":content.is_some(),
        "summary":{"total":findings.len(),"layer8":findings.len()-environment,"environment":environment,"bug":0}})
}

pub(super) async fn health(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("system:read")?;
    let text = content(&app).await?;
    let health = tokio::task::spawn_blocking(move || scan(text))
        .await
        .map_err(|_| ApiError::internal("Health scan failed"))?;
    Ok(Json(health))
}
