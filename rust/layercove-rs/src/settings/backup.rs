//! Portable SQLite exports. Restore imports rows into the live schema in a
//! single transaction, with reversible file moves before the commit.
use super::*;
use axum::{
    body::Body,
    extract::Multipart,
    response::{IntoResponse, Response},
};
use fernet::Fernet;
use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const DATABASE: &str = "layercove.db";
const KEY: &str = ".mfa_encryption_key";
const DIRS: &[&str] = &[
    "archive",
    "virtual_printer",
    "plate_calibration",
    "icons",
    "projects",
];
const TEMP: &str = ".layercove-restore-";

fn limit(name: &str, default: u64) -> u64 {
    configured(name)
        .and_then(|v| v.parse().ok())
        .filter(|&v| v > 0)
        .unwrap_or(default)
}

fn byte_limit() -> u64 {
    limit(
        "BACKUP_RESTORE_MAX_UNCOMPRESSED_BYTES",
        4 * 1024 * 1024 * 1024,
    )
}
fn entry_limit() -> u64 {
    limit("BACKUP_RESTORE_MAX_ENTRIES", 65535)
}
fn too_large() -> ApiError {
    ApiError::new(
        413,
        "Backup exceeds BACKUP_RESTORE_MAX_ENTRIES or BACKUP_RESTORE_MAX_UNCOMPRESSED_BYTES",
    )
}
fn invalid() -> ApiError {
    ApiError::bad("Invalid backup file: not a valid ZIP")
}
fn bad_db() -> ApiError {
    ApiError::bad("Invalid backup: layercove.db is not a readable LayerCove database")
}
fn backup_error() -> ApiError {
    ApiError::internal("Backup failed. Check server logs for details.")
}

fn lock(base: &Path) -> ApiResult<File> {
    let file = File::options()
        .create(true)
        .append(true)
        .open(base.join(".layercove-backup.lock"))?;
    file.try_lock()
        .map_err(|_| ApiError::conflict("A backup or restore is already in progress"))?;
    Ok(file)
}

pub(super) async fn download(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Response> {
    actor.require("settings:backup")?;
    let dir = tempfile::tempdir()?;
    let name = format!(
        "layercove-backup-{}.zip",
        Utc::now().format("%Y%m%d-%H%M%S")
    );
    let path = dir.path().join(&name);
    create_backup_zip(&app, &path).await?;
    let file = tokio::fs::File::open(&path).await?;
    let length = file.metadata().await?.len();
    // Open file descriptors survive unlink on supported Linux/macOS hosts.
    let stream = ReaderStream::new(file);
    Ok((
        [
            ("content-type", "application/zip".to_owned()),
            ("content-length", length.to_string()),
            (
                "content-disposition",
                format!("attachment; filename=\"{name}\""),
            ),
            ("cache-control", "private, no-store".to_owned()),
        ],
        Body::from_stream(stream),
    )
        .into_response())
}

pub(super) async fn restore(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    mut multipart: Multipart,
) -> Reply {
    actor.require("settings:restore")?;
    while let Some(mut field) = multipart.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }
        if !field.file_name().is_some_and(|s| s.ends_with(".zip")) {
            return Err(ApiError::bad("Invalid backup file: must be a .zip file"));
        }
        let mut file = tokio::fs::File::from_std(tempfile::tempfile()?);
        let mut remaining = byte_limit().saturating_add(64 * 1024 * 1024);
        while let Some(chunk) = field.chunk().await? {
            remaining = remaining
                .checked_sub(chunk.len() as u64)
                .ok_or_else(too_large)?;
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        return Ok(Json(restore_backup_zip(&app, file.into_std().await).await?));
    }
    Err(ApiError::invalid("Missing file"))
}

fn sqlite_url(path: &Path) -> ApiResult<String> {
    Ok(format!(
        "sqlite://{}?mode=rwc",
        path.to_str().ok_or_else(backup_error)?
    ))
}

fn copyable(table: &str) -> bool {
    // Commands, streams, leases and cached observations must never be replayed.
    !matches!(
        table,
        "app_events"
            | "app_metadata"
            | "device_commands"
            | "printer_snapshots"
            | "virtual_printer_status"
            | "auth_ephemeral_tokens"
            | "auth_rate_limit_events"
            | "user_otp_codes"
            | "notification_state"
    )
}

async fn empty_target(tx: &mut Tx, tables: &[&'static str]) -> ApiResult<()> {
    tx.prepare_restore().await?;
    for &table in tables.iter().rev() {
        if table != "app_metadata" {
            tx.delete_where(table, json!({})).await?;
        }
    }
    Ok(())
}

async fn snapshot(app: &App, dir: &Path) -> ApiResult<()> {
    // SQLite snapshots include committed WAL pages without blocking writers
    // while reconstructing every row. PostgreSQL uses the same SQLite schema.
    if let crate::Db::Sqlite(pool) = &app.db {
        sqlx::query("VACUUM INTO ?")
            .bind(dir.join(DATABASE).to_str().ok_or_else(backup_error)?)
            .execute(pool)
            .await
            .map_err(|_| backup_error())?;
        return Ok(());
    }
    let staging = dir.join("staging.db");
    let export = crate::Db::connect(&sqlite_url(&staging)?).await?;
    let tables = app.db.tables();
    let mut source = app.db.begin().await?;
    let mut target = export.begin().await?;
    empty_target(&mut target, &tables).await?;
    for table in tables.into_iter().filter(|t| copyable(t)) {
        for row in source.list(table).await? {
            target.insert(table, row).await?;
        }
    }
    source.commit().await?;
    target.finish_restore().await?;
    target.commit().await?;
    // The pool may still own WAL handles, so produce a single-file snapshot.
    let mut conn = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(staging))
        .await
        .map_err(|_| backup_error())?;
    sqlx::query("VACUUM INTO ?")
        .bind(dir.join(DATABASE).to_str().ok_or_else(backup_error)?)
        .execute(&mut conn)
        .await
        .map_err(|_| backup_error())?;
    Ok(())
}

fn write_zip(base: &Path, db: &Path, destination: &Path) -> ApiResult<()> {
    let parent = destination.parent().ok_or_else(backup_error)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    let mut paths = vec![(db.to_owned(), PathBuf::from(DATABASE))];
    for name in DIRS.iter().copied().chain([KEY]) {
        let path = base.join(name);
        if path.try_exists()? {
            paths.push((path, PathBuf::from(name)));
        }
    }
    let mut remaining = byte_limit();
    let mut entries = entry_limit();
    while let Some((path, relative)) = paths.pop() {
        let meta = path.symlink_metadata()?;
        if meta.is_symlink() {
            continue;
        }
        if meta.is_dir() {
            for entry in path.read_dir()? {
                let entry = entry?;
                let name = entry.file_name();
                if name.to_string_lossy().starts_with(TEMP) {
                    continue;
                }
                if paths.len() as u64 >= entry_limit() {
                    return Err(too_large());
                }
                paths.push((entry.path(), relative.join(name)));
            }
        } else if meta.is_file() {
            entries = entries.checked_sub(1).ok_or_else(too_large)?;
            if meta.len() > remaining {
                return Err(too_large());
            }
            let mut opts = File::options();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.custom_flags(libc::O_NOFOLLOW);
            }
            let mut reader = opts
                .read(true)
                .open(&path)?
                .take(remaining.saturating_add(1));
            let options = SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .large_file(meta.len() >= u64::from(u32::MAX))
                .unix_permissions(0o600);
            zip.start_file(relative.to_str().ok_or_else(backup_error)?, options)
                .map_err(|_| backup_error())?;
            let actual = io::copy(&mut reader, &mut zip)?;
            remaining = remaining.checked_sub(actual).ok_or_else(too_large)?;
            if actual != meta.len() {
                return Err(ApiError::conflict("A file changed during backup"));
            }
        }
    }
    zip.finish().map_err(|_| backup_error())?.sync_all()?;
    temp.persist(destination).map_err(|_| backup_error())?;
    Ok(())
}

pub async fn create_backup_zip(app: &App, destination: &Path) -> ApiResult<()> {
    let guard = lock(&app.data_dir)?;
    let temp = tempfile::tempdir()?;
    snapshot(app, temp.path()).await?;
    let base = app.data_dir.clone();
    let destination = destination.to_owned();
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        write_zip(&base, &temp.path().join(DATABASE), &destination)
    })
    .await
    .map_err(|_| backup_error())?
}

// Bound directory allocation before the ZIP parser builds its file index.
// The ZIP64 locator and EOCD are at fixed offsets immediately before EOCD.
fn check_directory(file: &mut File) -> ApiResult<u64> {
    let length = file.metadata()?.len();
    let start = length.saturating_sub(65535 + 22);
    file.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    file.take(65535 + 22).read_to_end(&mut tail)?;
    let eocd = tail
        .windows(22)
        .enumerate()
        .rev()
        .find(|(i, part)| {
            part.starts_with(b"PK\x05\x06")
                && i + 22 + usize::from(u16::from_le_bytes([part[20], part[21]])) == tail.len()
        })
        .map(|(i, _)| i)
        .ok_or_else(invalid)?;
    let end = &tail[eocd..];
    let mut entries = u64::from(u16::from_le_bytes([end[10], end[11]]));
    let mut size = u64::from(u32::from_le_bytes(
        end[12..16].try_into().map_err(|_| invalid())?,
    ));
    if let Some(position) = (start + eocd as u64).checked_sub(20) {
        let mut locator = [0; 20];
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(&mut locator).map_err(|_| invalid())?;
        if locator.starts_with(b"PK\x06\x07") {
            let offset = u64::from_le_bytes(locator[8..16].try_into().map_err(|_| invalid())?);
            let mut record = [0; 56];
            file.seek(SeekFrom::Start(offset)).map_err(|_| invalid())?;
            file.read_exact(&mut record).map_err(|_| invalid())?;
            if !record.starts_with(b"PK\x06\x06") {
                return Err(invalid());
            }
            entries = u64::from_le_bytes(record[32..40].try_into().map_err(|_| invalid())?);
            size = u64::from_le_bytes(record[40..48].try_into().map_err(|_| invalid())?);
        }
    }
    if entries > entry_limit() || size > 64 * 1024 * 1024 {
        return Err(too_large());
    }
    if size > length || entries > size / 46 {
        return Err(invalid());
    }
    file.rewind()?;
    Ok(entries)
}

fn extract(mut file: File, root: &Path) -> ApiResult<TempDir> {
    let expected = check_directory(&mut file)?;
    let mut zip = ZipArchive::new(file).map_err(|_| invalid())?;
    if zip.len() as u64 != expected || zip.has_duplicate_names() {
        return Err(ApiError::bad("Invalid backup: conflicting ZIP paths"));
    }
    if zip
        .file_names()
        .any(|name| matches!(name.as_deref(), Ok("bambuddy.db" | "bambutrack.db")))
    {
        return Err(ApiError::bad(
            "Unsupported legacy backup database. Export legacy data and create a new LayerCove backup.",
        ));
    }
    if !zip
        .file_names()
        .any(|name| name.is_ok_and(|s| s == DATABASE))
    {
        return Err(ApiError::bad("Invalid backup: missing layercove.db"));
    }
    let temp = tempfile::Builder::new().prefix(TEMP).tempdir_in(root)?;
    let mut seen = HashSet::new();
    let mut remaining = byte_limit();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|_| invalid())?;
        let name = entry.name().map_err(|_| invalid())?.into_owned();
        let path = Path::new(&name);
        if entry.is_symlink()
            || entry.encrypted()
            || name.len() > 4095
            || name.contains(['\\', '\0'])
            || path.components().any(|part| {
                !matches!(part, Component::Normal(_))
                    || part.as_os_str().to_string_lossy().starts_with(TEMP)
            })
            || !(matches!(name.as_str(), DATABASE | KEY)
                || DIRS.iter().any(|dir| path.starts_with(dir)))
            || !seen.insert(path.to_owned())
        {
            return Err(ApiError::bad("Invalid backup: unsafe path in ZIP"));
        }
        let target = temp.path().join(path);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|_| invalid())?;
            continue;
        }
        if entry.size() > remaining || name == KEY && entry.size() > 1024 {
            return Err(too_large());
        }
        fs::create_dir_all(target.parent().ok_or_else(invalid)?).map_err(|_| invalid())?;
        let mut output = File::create_new(target).map_err(|_| invalid())?;
        let declared = entry.size();
        let actual = io::copy(
            &mut entry.by_ref().take(declared.saturating_add(1)),
            &mut output,
        )
        .map_err(|_| invalid())?;
        if actual != declared {
            return Err(invalid());
        }
        remaining -= actual;
    }
    Ok(temp)
}

#[derive(Deserialize)]
struct Table {
    name: &'static str,
    columns: BTreeMap<&'static str, &'static str>,
}

static TABLES: LazyLock<Vec<Table>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../migrations/schema.json")).expect("compiled schema")
});

async fn checked_source(path: &Path) -> ApiResult<(SqliteConnection, HashSet<String>)> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .immutable(true)
        .pragma("trusted_schema", "OFF");
    let mut source = SqliteConnection::connect_with(&options)
        .await
        .map_err(|_| bad_db())?;
    // Only read physical columns of known tables. Never run migrations,
    // copy SQL, or execute triggers from the supplied database.
    let objects = sqlx::query(
        "SELECT name,type,sql FROM sqlite_schema WHERE type IN ('trigger','view','table')",
    )
    .fetch_all(&mut source)
    .await
    .map_err(|_| bad_db())?;
    let mut present = HashSet::new();
    for row in objects {
        let name: String = row.try_get(0).map_err(|_| bad_db())?;
        let kind: &str = row.try_get(1).map_err(|_| bad_db())?;
        let ddl: &str = row.try_get(2).map_err(|_| bad_db())?;
        // Python exports may contain its archive FTS5 table and triggers.
        // Ignore these objects completely. The live schema owns its indexes.
        if kind != "table" || ddl.to_ascii_uppercase().starts_with("CREATE VIRTUAL") {
            if name.starts_with("archive_fts")
                && include_str!("../../migrations/sqlite.sql")
                    .lines()
                    .filter(|line| {
                        line.starts_with("CREATE TRIGGER")
                            || line.starts_with("CREATE VIRTUAL TABLE")
                    })
                    .any(|line| line.trim_end_matches(';').replace(" IF NOT EXISTS", "") == ddl)
            {
                continue;
            }
            return Err(ApiError::bad(
                "Invalid backup: unexpected SQLite schema object",
            ));
        }
        present.insert(name);
    }
    let check: String = sqlx::query_scalar("PRAGMA quick_check(1)")
        .fetch_one(&mut source)
        .await
        .map_err(|_| bad_db())?;
    if check != "ok" {
        return Err(bad_db());
    }
    for table in TABLES.iter().filter(|t| copyable(t.name)) {
        if !present.contains(table.name) {
            if matches!(
                table.name,
                "settings" | "printers" | "users" | "print_archives"
            ) {
                return Err(ApiError::bad(format!(
                    "Invalid backup: missing {} table",
                    table.name
                )));
            }
            continue;
        }
        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_xinfo(?) WHERE hidden=0")
                .bind(table.name)
                .fetch_all(&mut source)
                .await
                .map_err(|_| bad_db())?;
        for &name in table.columns.keys() {
            if !columns.iter().any(|column| column == name) {
                return Err(ApiError::bad(format!(
                    "Invalid backup: {} is missing {name}",
                    table.name
                )));
            }
        }
    }
    Ok((source, present))
}

fn decode(row: sqlx::sqlite::SqliteRow, table: &Table) -> ApiResult<Value> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sqlx::ValueRef;
    let mut out = Map::new();
    for (i, (&name, &kind)) in table.columns.iter().enumerate() {
        let value = if row.try_get_raw(i).map_err(|_| bad_db())?.is_null() {
            Value::Null
        } else {
            match kind {
                "integer" | "bigint" => {
                    Value::from(row.try_get_unchecked::<i64, _>(i).map_err(|_| bad_db())?)
                }
                "boolean" => {
                    Value::from(row.try_get_unchecked::<bool, _>(i).map_err(|_| bad_db())?)
                }
                "float" | "numeric" => {
                    Value::from(row.try_get_unchecked::<f64, _>(i).map_err(|_| bad_db())?)
                }
                "bytes" => Value::String(
                    STANDARD.encode(row.try_get_unchecked::<&[u8], _>(i).map_err(|_| bad_db())?),
                ),
                "json" => {
                    serde_json::from_str(row.try_get_unchecked::<&str, _>(i).map_err(|_| bad_db())?)
                        .map_err(|_| bad_db())?
                }
                _ => Value::String(
                    row.try_get_unchecked::<String, _>(i)
                        .map_err(|_| bad_db())?,
                ),
            }
        };
        out.insert(name.to_owned(), value);
    }
    Ok(Value::Object(out))
}

fn wrong_key() -> ApiError {
    ApiError::bad("Invalid backup: encrypted settings cannot be opened with the restore key")
}

fn key_for(app: &App, temp: &Path) -> ApiResult<Option<Fernet>> {
    let key = temp.join(KEY);
    if key.try_exists()? {
        if !key.is_file() {
            return Err(wrong_key());
        }
        let input = fs::read_to_string(key).map_err(|_| wrong_key())?;
        return Fernet::new(input.trim()).ok_or_else(wrong_key).map(Some);
    }
    Ok(Fernet::new(&app.encryption_key))
}

fn rewrap(app: &App, key: Option<&Fernet>, value: &mut Value) -> ApiResult<()> {
    match value {
        Value::String(v) if v.starts_with("fernet:") => {
            let clear = key
                .ok_or_else(wrong_key)?
                .decrypt(&v["fernet:".len()..])
                .map_err(|_| wrong_key())?;
            *v = app.encrypt(std::str::from_utf8(&clear).map_err(|_| wrong_key())?)?;
        }
        Value::Object(o) => {
            for child in o.values_mut() {
                rewrap(app, key, child)?
            }
        }
        Value::Array(a) => {
            for child in a {
                rewrap(app, key, child)?
            }
        }
        _ => {}
    }
    Ok(())
}

fn prepare_row(app: &App, key: Option<&Fernet>, table: &str, row: &mut Value) -> ApiResult<bool> {
    if table == "settings"
        && row["key"]
            .as_str()
            .is_some_and(|k| k.starts_with("_settings:") || k.starts_with("_spools:online:"))
    {
        return Ok(false);
    }
    if table == "print_queue" && row["status"] == "pending" {
        row["manual_start"] = json!(true);
    }
    if table == "spoolbuddy_devices" {
        for field in ["pending_command", "pending_system_payload"] {
            if row.get(field).is_some() {
                row[field] = Value::Null;
            }
        }
    }
    for (column, value) in row.as_object_mut().ok_or_else(bad_db)? {
        if table == "users"
            && matches!(
                column.as_str(),
                "cloud_token"
                    | "orca_cloud_token"
                    | "orca_cloud_refresh_token"
                    | "orca_cloud_pending_verifier"
                    | "orca_cloud_pending_state"
            )
        {
            rewrap(app, key, value)?;
            continue;
        }
        if table == "moonraker_printer_configs"
            && column.ends_with("_ciphertext")
            && !value.is_null()
            && !value.as_str().is_some_and(|s| s.starts_with("fernet:"))
        {
            return Err(wrong_key());
        }
        // Keep the destination key stable for concurrent processes and any
        // existing local secrets. Re-encrypt values imported from another host.
        if matches!(
            (table, column.as_str()),
            ("oidc_providers", "client_secret") | ("user_totp", "secret")
        ) && let Some(clear) = value
            .as_str()
            .filter(|s| !s.is_empty() && !s.starts_with("fernet:"))
        {
            *value = json!(app.encrypt(clear)?);
        } else if matches!(
            table,
            "settings" | "notification_providers" | "printer_cameras" | "slicer_profile_accounts"
        ) && let Some(s) = value
            .as_str()
            .filter(|s| s.contains("fernet:") && !s.starts_with("fernet:"))
            && let Ok(mut parsed) = serde_json::from_str::<Value>(s)
        {
            rewrap(app, key, &mut parsed)?;
            *value = Value::String(parsed.to_string());
        } else if matches!(
            table,
            "settings"
                | "notification_providers"
                | "printer_cameras"
                | "slicer_profile_accounts"
                | "api_keys"
                | "printers"
                | "virtual_printers"
                | "smart_plugs"
                | "github_backup_config"
                | "user_totp"
                | "oidc_providers"
                | "moonraker_printer_configs"
                | "spoolbuddy_devices"
        ) {
            rewrap(app, key, value)?;
        }
    }
    Ok(true)
}

async fn import(
    app: &App,
    tx: &mut Tx,
    source: &mut SqliteConnection,
    present: &HashSet<String>,
    key: Option<&Fernet>,
) -> ApiResult<()> {
    use futures_util::TryStreamExt;
    empty_target(tx, &app.db.tables()).await?;
    for table in TABLES
        .iter()
        .filter(|t| copyable(t.name) && present.contains(t.name))
    {
        // Identifiers come exclusively from the compiled application schema.
        let columns = table
            .columns
            .keys()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(",");
        let select = sqlx::AssertSqlSafe(format!("SELECT {columns} FROM \"{}\"", table.name));
        let mut rows = sqlx::query(select).fetch(&mut *source);
        let mut parents = Vec::new();
        while let Some(record) = rows.try_next().await.map_err(|_| bad_db())? {
            let mut row = decode(record, table)?;
            if !prepare_row(app, key, table.name, &mut row)? {
                continue;
            }
            // Older PostgreSQL schemas have non-deferrable self references.
            // Preserve the original modification time when reconnecting them.
            let link = if table.name == "pipeline_runs" {
                "parent_run_id"
            } else {
                "parent_id"
            };
            if matches!(tx, Tx::Postgres(_)) && row[link].is_i64() {
                parents.push((id(&row)?, fields(&row, &[link, "updated_at"])));
                row[link] = Value::Null;
            }
            tx.insert(table.name, row).await?;
        }
        for (child, links) in parents {
            tx.update(table.name, child, links).await?;
        }
    }
    tx.finish_restore().await
}

struct Installation {
    staging: Option<TempDir>,
    moves: Vec<(PathBuf, PathBuf)>,
}

impl Installation {
    fn move_path(&mut self, old: PathBuf, new: PathBuf) -> io::Result<()> {
        fs::rename(&old, &new)?;
        self.moves.push((old, new));
        Ok(())
    }

    fn install(base: &Path, staged: TempDir) -> ApiResult<Self> {
        let root = staged.path().to_owned();
        let mut work = Self {
            staging: Some(staged),
            moves: Vec::new(),
        };
        for &name in DIRS {
            let new = root.join(name);
            if !new.try_exists()? {
                continue;
            }
            if !new.is_dir() {
                return Err(ApiError::bad(format!(
                    "Invalid backup: {name} must be a directory"
                )));
            }
            let old = base.join(name);
            if let Ok(meta) = old.symlink_metadata() {
                if !meta.is_dir() {
                    return Err(ApiError::conflict("Unsafe restore destination"));
                }
                work.move_path(old.clone(), root.join(format!("old-{name}")))?;
            }
            work.move_path(new, old)?;
        }
        Ok(work)
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        let mut failed = false;
        for (from, to) in self.moves.iter().rev() {
            if fs::rename(to, from).is_err() {
                failed = true;
            }
        }
        if failed && let Some(dir) = self.staging.take() {
            let _retained = dir.keep();
            tracing::error!("Restore rollback incomplete. Recovery files have been retained");
        }
    }
}

pub async fn restore_backup_zip(app: &App, file: File) -> ApiResult<Value> {
    let root = app.data_dir.clone();
    let (guard, stage) = tokio::task::spawn_blocking(move || {
        let guard = lock(&root)?;
        extract(file, &root).map(|stage| (guard, stage))
    })
    .await
    .map_err(|_| invalid())??;
    let key = key_for(app, stage.path())?;
    let (mut source, present) = checked_source(&stage.path().join(DATABASE)).await?;
    let _admission = app.restore_guard().await?;
    let mut tx = app.db.begin().await?;
    import(app, &mut tx, &mut source, &present, key.as_ref()).await?;
    source.close().await.map_err(|_| bad_db())?;
    // Once files start moving the operation must finish even if the HTTP
    // client disconnects. Keep both locks and the rollback guard with the
    // blocking filesystem job until the database confirms its commit.
    let root = app.data_dir.clone();
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || -> ApiResult<()> {
        let _locks = (guard, _admission);
        let mut files = Installation::install(&root, stage)?;
        runtime.block_on(tx.commit())?;
        files.moves.clear();
        Ok(())
    })
    .await
    .map_err(|_| {
        ApiError::internal("Restore operation was interrupted. Check recovery files.")
    })??;
    Ok(
        json!({"success":true,"message":"Backup restored successfully. Start restored pending prints manually from the queue."}),
    )
}
