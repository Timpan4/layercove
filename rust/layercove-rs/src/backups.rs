//! Manual and scheduled snapshots. The same operations run on the elected
//! worker and any HTTP replica sharing the data directory.
use crate::{Actor, ApiError, ApiResult, App};
use std::{
    fs::{File, TryLockError},
    time::Duration,
};

mod collect;
mod git;
mod local;
mod provider;
mod schedule;

pub fn routes(r: &mut laravel::routing::Router) {
    local::routes(r);
    git::routes(r);
}

fn require(actor: &Actor, permission: &str) -> ApiResult<()> {
    actor.require(permission)?;
    if actor.printer_ids.is_some() {
        return Err(ApiError::forbidden(
            "A printer-scoped key cannot manage system backups",
        ));
    }
    Ok(())
}

// The kernel releases this nonblocking lease on cancellation, crash or normal
// completion. Never remove the lock file: every replica must open the same inode.
async fn lease(app: &App, name: &str) -> ApiResult<Option<File>> {
    let file = tokio::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(app.data_dir.join(name))
        .await?
        .into_std()
        .await;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

pub async fn worker(app: App) -> ApiResult<()> {
    let poll = async |git_backup: bool| {
        let mut clock = tokio::time::interval(Duration::from_secs(60));
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                _=app.shutdown.cancelled()=>break,
                _=clock.tick()=>{}
            }
            // Let in-flight snapshots finish publication before releasing the lease.
            let result = if git_backup {
                git::tick(&app).await
            } else {
                local::tick(&app).await
            };
            if result.is_err() {
                tracing::warn!(git_backup, "Could not check the backup schedule");
            }
        }
    };
    tokio::join!(poll(false), poll(true));
    Ok(())
}
