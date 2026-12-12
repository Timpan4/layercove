use super::{lease, require, schedule::local_run};
use crate::{Actor, ApiError, ApiResult, App, settings};
use axum::{
    Extension, Json,
    body::Body,
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path as FsPath, PathBuf},
};
use tokio_util::io::ReaderStream;

const LOCK: &str = ".local-backup.lock";
const STATE: &str = ".local-backup-state.json";
const BACKUP: &str = "settings:backup";

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/local-backup/status", status);
    r.post("/local-backup/run", run);
    r.get("/local-backup/backups", list);
    r.get("/local-backup/backups/{filename}/download", download);
    r.post("/local-backup/backups/{filename}/restore", restore);
    r.delete("/local-backup/backups/{filename}", delete);
}

struct Config {
    enabled: bool,
    schedule: String,
    time: String,
    retention: usize,
    path: String,
    zone: Tz,
}

impl Config {
    async fn load(app: &App) -> ApiResult<Self> {
        let mut tx = app.db.begin().await?;
        let config = Self {
            enabled: tx
                .setting("local_backup_enabled")
                .await?
                .is_some_and(|s| s.eq_ignore_ascii_case("true")),
            schedule: tx
                .setting("local_backup_schedule")
                .await?
                .unwrap_or_else(|| "daily".into()),
            time: tx
                .setting("local_backup_time")
                .await?
                .unwrap_or_else(|| "03:00".into()),
            retention: tx
                .setting("local_backup_retention")
                .await?
                .as_deref()
                .unwrap_or("5")
                .parse::<i64>()
                .map_err(|_| ApiError::invalid("Invalid local backup retention"))?
                .max(1)
                .try_into()
                .map_err(|_| ApiError::invalid("Invalid local backup retention"))?,
            path: tx.setting("local_backup_path").await?.unwrap_or_default(),
            zone: std::env::var("TZ")
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(chrono_tz::UTC),
        };
        tx.commit().await?;
        Ok(config)
    }

    fn directory(&self, app: &App) -> ApiResult<PathBuf> {
        let path = match self.path.trim() {
            "" => app.data_dir.join("backups"),
            configured => app.data_dir.join(configured),
        };
        if path.components().any(|c| c == Component::ParentDir) || path.parent().is_none() {
            return Err(ApiError::invalid("Invalid backup directory"));
        }
        // Never recursively include snapshots in the next ZIP or place one
        // inside a directory that restore replaces.
        for name in [
            "archive",
            "projects",
            "icons",
            "plate_calibration",
            "virtual_printer",
        ] {
            if path.starts_with(app.data_dir.join(name)) {
                return Err(ApiError::invalid(
                    "The backup directory is inside the backup source",
                ));
            }
        }
        Ok(path)
    }

    fn next(&self) -> Option<DateTime<Utc>> {
        self.enabled
            .then(|| local_run(Utc::now(), &self.schedule, &self.time, self.zone))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    schedule: Option<(String, String, String)>,
    next_run: Option<DateTime<Utc>>,
    last_backup_at: Option<DateTime<Utc>>,
    last_status: Option<String>,
    last_message: Option<String>,
}

impl State {
    async fn read(app: &App) -> ApiResult<Self> {
        let path = app.data_dir.join(STATE);
        match tokio::fs::read(path).await {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn refresh(&mut self, cfg: &Config) -> bool {
        let schedule = cfg
            .enabled
            .then(|| (cfg.schedule.clone(), cfg.time.clone(), cfg.zone.to_string()));
        if self.schedule == schedule && self.next_run.is_some() == cfg.enabled {
            return false;
        }
        self.schedule = schedule;
        self.next_run = cfg.next();
        true
    }

    async fn write(&self, app: &App, guard: &File) -> ApiResult<()> {
        let dir = app.data_dir.clone();
        let data = serde_json::to_vec(self)?;
        let guard = guard.try_clone()?;
        blocking(move || {
            let _guard = guard;
            let mut out = tempfile::NamedTempFile::new_in(&dir)?;
            out.write_all(&data)?;
            out.as_file().sync_all()?;
            out.persist(dir.join(STATE)).map_err(|e| e.error)?;
            Ok(())
        })
        .await
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ApiError::internal("Backup file operation failed"))?
}

async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require(&actor, BACKUP)?;
    let cfg = Config::load(&app).await?;
    let mut state = State::read(&app).await?;
    state.refresh(&cfg);
    Ok(Json(json!({
        "is_running":lease(&app,LOCK).await?.is_none(),
        "last_backup_at":state.last_backup_at,"last_status":state.last_status,"last_message":state.last_message,
        "next_run":state.next_run,"enabled":cfg.enabled,"schedule":cfg.schedule,"time":cfg.time,
        "retention":cfg.retention,"path":cfg.path,"default_path":app.data_dir.join("backups"),"timezone":cfg.zone.to_string()
    })))
}

async fn run(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require(&actor, BACKUP)?;
    let Some(guard) = lease(&app, LOCK).await? else {
        return Ok(Json(failure("Backup already in progress")));
    };
    let cfg = Config::load(&app).await?;
    let mut state = State::read(&app).await?;
    state.refresh(&cfg);
    Ok(Json(snapshot(&app, &cfg, state, &guard).await?))
}

pub(super) async fn tick(app: &App) -> ApiResult<()> {
    let Some(guard) = lease(app, LOCK).await? else {
        return Ok(());
    };
    let cfg = Config::load(app).await?;
    let mut state = State::read(app).await?;
    if state.refresh(&cfg) {
        state.write(app, &guard).await?;
    } else if state.next_run.is_some_and(|time| time <= Utc::now()) {
        // Record the claim before starting so a replacement worker cannot
        // repeat a completed but unacknowledged run.
        state.next_run = cfg.next();
        state.write(app, &guard).await?;
        snapshot(app, &cfg, state, &guard).await?;
    }
    Ok(())
}

async fn snapshot(app: &App, cfg: &Config, mut state: State, guard: &File) -> ApiResult<Value> {
    let result = match create(app, cfg, guard).await {
        Ok(name) => {
            state.last_status = Some("success".into());
            state.last_message = Some(name.clone());
            json!({"success":true,"message":"Backup created","filename":name})
        }
        Err(_) => {
            let message = "Backup failed. Check the backup path, available space, and database.";
            state.last_status = Some("failed".into());
            state.last_message = Some(message.into());
            failure(message)
        }
    };
    state.last_backup_at = Some(Utc::now());
    state.write(app, guard).await?;
    Ok(result)
}

async fn create(app: &App, cfg: &Config, guard: &File) -> ApiResult<String> {
    let dir = cfg.directory(app)?;
    let temp = blocking(move || {
        check_directory(&dir)?;
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&dir)?;
        check_directory(&dir)?;
        // The settings service atomically replaces the requested path. Keep
        // the name, not a handle to the original (empty) inode.
        Ok(tempfile::NamedTempFile::new_in(dir)?.into_temp_path())
    })
    .await?;
    settings::create_backup_zip(app, &temp).await?;
    let dir = cfg.directory(app)?;
    let retention = cfg.retention;
    let guard = guard.try_clone()?;
    blocking(move || {
        let _guard = guard;
        check_directory(&dir)?;
        let meta = temp.symlink_metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.len() == 0 || meta.mode() & 0o077 != 0 {
            return Err(ApiError::internal("Incomplete or insecure backup file"));
        }
        // A failed write must never replace a good ZIP or trigger pruning.
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let mut name = format!("layercove-backup-{stamp}.zip");
        if dir.join(&name).try_exists()? {
            name = format!(
                "layercove-backup-{stamp}-{}.zip",
                uuid::Uuid::new_v4().simple()
            );
        }
        temp.persist_noclobber(dir.join(&name))
            .map_err(|e| e.error)?;
        // Always retain the new file, including on filesystems with coarse mtimes.
        match entries(&dir) {
            Ok(all) => {
                for old in all
                    .into_iter()
                    .filter(|e| e.filename != name)
                    .skip(retention - 1)
                {
                    if fs::remove_file(dir.join(old.filename)).is_err() {
                        tracing::warn!("Could not prune an old local backup");
                    }
                }
            }
            Err(_) => tracing::warn!("Could not enumerate backups for retention"),
        }
        Ok(name)
    })
    .await
}

fn check_directory(dir: &FsPath) -> ApiResult<()> {
    // An explicitly configured absolute path may be a separate mounted volume.
    // Do not follow symlinks in a configurable path or in backup entries.
    for path in dir.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        match path.symlink_metadata() {
            Ok(meta) if !meta.is_dir() => {
                return Err(ApiError::invalid("Invalid backup directory"));
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn valid(name: &str) -> bool {
    name.starts_with("layercove-backup-")
        && name.ends_with(".zip")
        && !name.contains("..")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
}

#[derive(Serialize)]
struct Entry {
    filename: String,
    size: u64,
    created_at: DateTime<Utc>,
}

fn entries(dir: &FsPath) -> ApiResult<Vec<Entry>> {
    check_directory(dir)?;
    let files = match fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut all = vec![];
    for file in files {
        let file = file?;
        let Ok(filename) = file.file_name().into_string() else {
            continue;
        };
        if !valid(&filename) {
            continue;
        }
        let meta = match file.metadata() {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if meta.is_file() && meta.nlink() == 1 {
            all.push(Entry {
                filename,
                size: meta.len(),
                created_at: meta.modified()?.into(),
            });
        }
    }
    all.sort_unstable_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.filename.cmp(&a.filename))
    });
    Ok(all)
}

fn open(dir: &FsPath, name: &str) -> ApiResult<Option<File>> {
    if !valid(name) {
        return Ok(None);
    }
    check_directory(dir)?;
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join(name))
    {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound || e.raw_os_error() == Some(libc::ELOOP) => {
            return Ok(None);
        }
        Err(e) => return Err(e.into()),
    };
    let meta = file.metadata()?;
    Ok((meta.is_file() && meta.nlink() == 1).then_some(file))
}

fn failure(message: &str) -> Value {
    json!({"success":false,"message":message})
}
fn missing() -> Response {
    (StatusCode::NOT_FOUND, Json(failure("Backup not found"))).into_response()
}

async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Entry>>> {
    require(&actor, BACKUP)?;
    let dir = Config::load(&app).await?.directory(&app)?;
    blocking(move || entries(&dir)).await.map(Json)
}

async fn download(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
) -> ApiResult<Response> {
    require(&actor, BACKUP)?;
    let dir = Config::load(&app).await?.directory(&app)?;
    let disposition = format!("attachment; filename=\"{name}\"");
    let Some(file) = blocking(move || open(&dir, &name)).await? else {
        return Ok(missing());
    };
    let file = tokio::fs::File::from_std(file);
    let len = file.metadata().await?.len();
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (header::CONTENT_LENGTH, len.to_string()),
            (header::CACHE_CONTROL, "private, no-store".to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        Body::from_stream(ReaderStream::new(file)),
    )
        .into_response())
}

async fn restore(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
) -> ApiResult<Response> {
    require(&actor, "settings:restore")?;
    let _guard = lease(&app, LOCK)
        .await?
        .ok_or_else(|| ApiError::conflict("Backup already in progress"))?;
    let dir = Config::load(&app).await?.directory(&app)?;
    let Some(file) = blocking(move || open(&dir, &name)).await? else {
        return Ok(missing());
    };
    Ok(Json(settings::restore_backup_zip(&app, file).await?).into_response())
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
) -> ApiResult<Json<Value>> {
    require(&actor, BACKUP)?;
    let Some(_guard) = lease(&app, LOCK).await? else {
        return Ok(Json(failure("Backup already in progress")));
    };
    let dir = Config::load(&app).await?.directory(&app)?;
    blocking(move || {
        if !valid(&name) {
            return Ok(failure("Invalid filename"));
        }
        if open(&dir, &name)?.is_none() {
            return Ok(failure("Backup not found"));
        }
        if fs::remove_file(dir.join(name)).is_err() {
            return Ok(failure("Could not delete backup"));
        }
        Ok(json!({"success":true,"message":"Backup deleted"}))
    })
    .await
    .map(Json)
}
