//! The shared volume owns one pending installation. The database decides
//! whether to roll back file moves, including after an ambiguous COMMIT.
use super::*;
use uuid::Uuid;

const PENDING: &str = ".layercove-restore-pending";
const MARKER: &str = "restore_id";

fn unavailable() -> ApiError {
    ApiError::unavailable("Storage restore in progress or recovery required")
}

fn gate(base: &Path) -> ApiResult<File> {
    Ok(File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(base.join(".layercove-storage.lock"))?)
}

fn directory(path: &Path) -> ApiResult<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
        _ => Err(unavailable()),
    }
}

pub(crate) fn storage_guard(app: &App) -> ApiResult<File> {
    let file = gate(&app.data_dir)?;
    file.try_lock_shared().map_err(|_| unavailable())?;
    if directory(&app.data_dir.join(PENDING))? {
        return Err(unavailable());
    }
    Ok(file)
}

pub(super) fn exclusive(base: &Path) -> ApiResult<File> {
    let file = gate(base)?;
    file.try_lock()
        .map_err(|_| ApiError::conflict("Storage in use. Retry restore when idle."))?;
    if directory(&base.join(PENDING))? {
        return Err(unavailable());
    }
    Ok(file)
}

// A NORMAL SQLite WAL commit can vanish on power loss after we discard
// the old files. Use FULL for this transaction without retuning the app pool.
pub(super) async fn begin(app: &App) -> ApiResult<Tx> {
    if let crate::Db::Sqlite(pool) = &app.db {
        use sqlx::sqlite::{SqlitePoolOptions, SqliteSynchronous};
        let options = pool
            .connect_options()
            .as_ref()
            .clone()
            .synchronous(SqliteSynchronous::Full);
        let durable = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        return crate::Db::Sqlite(durable).begin().await;
    }
    let mut tx = app.db.begin().await?;
    if let Tx::Postgres(c) = &mut tx {
        sqlx::query("SET LOCAL synchronous_commit = on")
            .execute(&mut **c)
            .await?;
    }
    Ok(tx)
}

#[derive(Deserialize, serde::Serialize)]
struct Journal {
    id: Uuid,
    // Only directories in the ZIP participate. Remember absent destinations.
    dirs: BTreeMap<String, bool>,
}

fn sync(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

fn move_dir(from: &Path, to: &Path) -> ApiResult<()> {
    fs::rename(from, to)?;
    sync(to.parent().ok_or_else(unavailable)?)?;
    sync(from.parent().ok_or_else(unavailable)?)?;
    Ok(())
}

fn install(base: &Path, stage: TempDir, id: Uuid) -> ApiResult<()> {
    let root = stage.path();
    let mut dirs = BTreeMap::new();
    for &name in DIRS {
        let path = root.join(name);
        if path.try_exists()? {
            if !path.is_dir() {
                return Err(ApiError::bad(format!(
                    "Invalid backup: {name} must be a directory"
                )));
            }
            dirs.insert(name.to_owned(), directory(&base.join(name))?);
        }
    }
    // Never retain an imported key or source database for crash recovery.
    fs::remove_file(root.join(DATABASE))?;
    if root.join(KEY).try_exists()? {
        fs::remove_file(root.join(KEY))?;
    }
    let journal = Journal { id, dirs };
    let mut file = File::create_new(root.join("journal.json"))?;
    file.write_all(&serde_json::to_vec(&journal)?)?;
    file.sync_all()?;
    sync(root)?;
    let pending = base.join(PENDING);
    fs::rename(root, &pending)?;
    let _ = stage.keep();
    sync(base)?;
    for (name, existed) in &journal.dirs {
        let live = base.join(name);
        if *existed {
            move_dir(&live, &pending.join(format!("old-{name}")))?;
        }
        move_dir(&pending.join(name), &live)?;
    }
    Ok(())
}

// Rename out of the replay namespace before recursive deletion. A second
// crash during cleanup must never turn partial deletion into another rollback.
fn retire(base: &Path) -> ApiResult<()> {
    let done = base.join(format!("{TEMP}done-{}", Uuid::new_v4()));
    fs::rename(base.join(PENDING), &done)?;
    sync(base)?;
    if fs::remove_dir_all(done).is_err() {
        tracing::warn!("Unable to remove retired restore files");
    }
    Ok(())
}

async fn replay(app: &App) -> ApiResult<()> {
    let base = &app.data_dir;
    let pending = base.join(PENDING);
    if !directory(&pending)? {
        return Ok(());
    }
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(pending.join("journal.json"))?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > 4096 {
        return Err(unavailable());
    }
    let journal: Journal = serde_json::from_reader(file).map_err(|_| unavailable())?;
    // Serialize behind any unresolved commit on a lost DB connection.
    let mut tx = app.db.begin().await?;
    let marker = tx.one("app_metadata", json!({"key":MARKER})).await?;
    tx.commit().await?;
    let committed = marker.is_some_and(|row| row["value"] == journal.id.to_string());
    for (name, existed) in journal.dirs {
        if !DIRS.contains(&name.as_str()) {
            return Err(unavailable());
        }
        let live = base.join(&name);
        let old = pending.join(format!("old-{name}"));
        let new = pending.join(name);
        let installed = directory(&live)?;
        let staged = directory(&new)?;
        let saved = directory(&old)?;
        if committed {
            if !installed || staged {
                return Err(unavailable());
            }
            continue;
        }
        // Each rename is its own replay checkpoint. If the original is
        // already live, both the incoming tree and live tree must be present.
        if !staged {
            if !installed || saved != existed {
                return Err(unavailable());
            }
            move_dir(&live, &new)?;
        } else if installed && (!existed || saved) {
            return Err(unavailable());
        }
        if saved {
            if !existed {
                return Err(unavailable());
            }
            move_dir(&old, &live)?;
        } else if existed && !installed {
            return Err(unavailable());
        }
    }
    sync(&pending)?;
    sync(base)?;
    retire(base)
}

pub(crate) async fn recover_restore(app: &App) -> ApiResult<()> {
    if !directory(&app.data_dir.join(PENDING))? {
        return Ok(());
    }
    let app = app.clone();
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        // Wait for the installer or another startup, never for a long-lived
        // worker that may have started after the first pending check.
        let backup = backup_lock_file(&app.data_dir)?;
        backup.lock()?;
        if !directory(&app.data_dir.join(PENDING))? {
            return Ok(());
        }
        let gate = gate(&app.data_dir)?;
        gate.try_lock().map_err(|_| unavailable())?;
        runtime.block_on(replay(&app))
    })
    .await
    .map_err(|_| unavailable())?
}

pub(super) async fn commit(app: &App, stage: TempDir, mut tx: Tx) -> ApiResult<()> {
    let id = Uuid::new_v4();
    tx.upsert("app_metadata", json!({"key":MARKER}), json!({"value":id}))
        .await?;
    let result = match install(&app.data_dir, stage, id) {
        Ok(()) => tx.commit().await,
        Err(error) => {
            tx.rollback().await?;
            Err(error)
        }
    };
    match result {
        Ok(()) => retire(&app.data_dir),
        Err(error) => {
            replay(app).await?;
            Err(error)
        }
    }
}
