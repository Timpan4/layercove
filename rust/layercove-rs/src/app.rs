use crate::{ApiError, ApiResult, Db, auth, events, inventory};
use fernet::Fernet;
use std::{
    io::Write,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio_util::sync::CancellationToken;

type PrinterLocks = Arc<Mutex<std::collections::HashMap<i64, std::sync::Weak<Mutex<()>>>>>;

/// Clones contain handles to shared resources. Durable state belongs in the
/// database and the configured storage directory, never in an HTTP process.
#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub data_dir: PathBuf,
    pub http: reqwest::Client,
    pub jwt_secret: Arc<str>,
    pub encryption_key: Arc<str>,
    pub shutdown: CancellationToken,
    pub events: events::Bus,
    pub notification_delivery: crate::notifications::DeliveryQueue,
    printer_locks: PrinterLocks,
}

impl App {
    /// The elected worker owns all automatic power and dispatch paths.
    /// Always acquire this guard before a DB transaction, never while holding one.
    pub async fn printer_interlock(&self, pid: i64) -> OwnedMutexGuard<()> {
        let lock = {
            let mut active = self.printer_locks.lock().await;
            active.retain(|_, lock| lock.strong_count() > 0);
            let slot = active.entry(pid).or_default();
            slot.upgrade().unwrap_or_else(|| {
                let lock = Arc::new(Mutex::new(()));
                *slot = Arc::downgrade(&lock);
                lock
            })
        };
        lock.lock_owned().await
    }
    pub async fn open(directory: &Path, url: &str) -> ApiResult<Self> {
        let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();
        tokio::fs::create_dir_all(directory).await?;
        let data_dir = tokio::fs::canonicalize(directory).await?;
        let db = Db::connect(url).await?;
        let jwt_secret = secret(
            &data_dir,
            ".jwt_secret",
            std::env::var("JWT_SECRET_KEY").ok(),
            || hex::encode(rand::random::<[u8; 32]>()),
        )?;
        let preferred = std::env::var("LAYERCOVE_SECRET_ENCRYPTION_KEY").ok();
        let fallback = std::env::var("MFA_ENCRYPTION_KEY").ok();
        if let (Some(a), Some(b)) = (&preferred, &fallback)
            && a != b
        {
            return Err(ApiError::bad("Conflicting encryption key settings"));
        }
        let encryption_key = secret(
            &data_dir,
            ".mfa_encryption_key",
            preferred.or(fallback),
            Fernet::generate_key,
        )?;
        if Fernet::new(&encryption_key).is_none() {
            return Err(ApiError::bad(
                "Invalid encryption key. Restore the original key before starting.",
            ));
        }
        let app = Self {
            data_dir,
            db,
            jwt_secret,
            encryption_key,
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(60))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            shutdown: CancellationToken::new(),
            events: events::Bus::new(),
            notification_delivery: Default::default(),
            printer_locks: Default::default(),
        };
        crate::settings::recover_restore(&app).await?;
        auth::seed(&app).await?;
        let mut tx = app.db.begin().await?;
        if tx
            .one(
                "app_metadata",
                serde_json::json!({"key":"catalogs_initialized"}),
            )
            .await?
            .is_none()
        {
            inventory::seed(&mut tx).await?;
            tx.insert(
                "app_metadata",
                serde_json::json!({"key":"catalogs_initialized","value":"1"}),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(app)
    }
    pub fn encrypt(&self, plaintext: &str) -> ApiResult<String> {
        let cipher = Fernet::new(&self.encryption_key)
            .ok_or_else(|| ApiError::internal("Encryption key unavailable"))?;
        Ok(format!("fernet:{}", cipher.encrypt(plaintext.as_bytes())))
    }
    pub fn decrypt(&self, value: &str) -> ApiResult<String> {
        let Some(token) = value.strip_prefix("fernet:") else {
            return Ok(value.to_owned());
        };
        let error = || ApiError::internal("Unable to decrypt application credential");
        let bytes = Fernet::new(&self.encryption_key)
            .ok_or_else(error)?
            .decrypt(token)
            .map_err(|_| error())?;
        String::from_utf8(bytes).map_err(|_| error())
    }
    /// Accept legacy absolute database paths inside the volume and relative
    /// paths for new files. Do not follow symbolic links to other storage.
    pub fn file(&self, name: &str) -> ApiResult<PathBuf> {
        let invalid = || ApiError::bad("Invalid storage path");
        let path = Path::new(name);
        let relative = if path.is_absolute() {
            path.strip_prefix(&self.data_dir)
                .or_else(|_| path.strip_prefix("/app/data"))
                .map_err(|_| invalid())?
        } else {
            path
        };
        if relative.as_os_str().is_empty() || name.contains('\0') {
            return Err(invalid());
        }
        let mut resolved = self.data_dir.clone();
        for part in relative.components() {
            let Component::Normal(segment) = part else {
                return Err(invalid());
            };
            resolved.push(segment);
            match resolved.symlink_metadata() {
                Ok(meta) if meta.is_symlink() => return Err(invalid()),
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                _ => {}
            }
        }
        Ok(resolved)
    }
}

/// Publish a complete key atomically. A replica losing a first-boot race reads
/// the winner's file. Existing empty or damaged files are never overwritten.
fn secret(
    dir: &Path,
    file: &str,
    env: Option<String>,
    generate: impl FnOnce() -> String,
) -> ApiResult<Arc<str>> {
    let invalid = || ApiError::bad(format!("Invalid or empty application secret for {file}"));
    let path = dir.join(file);
    let value = if let Some(value) = env {
        value
    } else {
        if !path.try_exists()? {
            let mut temp = tempfile::NamedTempFile::new_in(dir)?;
            temp.write_all(generate().as_bytes())?;
            temp.as_file().sync_all()?;
            if let Err(err) = temp.persist_noclobber(&path)
                && err.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(err.error.into());
            }
        }
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() > 4096 {
            return Err(invalid());
        }
        std::fs::read_to_string(path)?
    };
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid());
    }
    Ok(value.into())
}
