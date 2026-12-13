use std::{
    fs::{File, TryLockError},
    future::poll_fn,
    task::Poll,
    time::Duration,
};

use sqlx::PgConnection;
use tokio::time::{Instant, sleep, sleep_until, timeout, timeout_at};

use crate::{ApiError, ApiResult, App, Db};

const HEARTBEAT: Duration = Duration::from_secs(1);

pub(super) enum Lease {
    Local { _file: File },
    Postgres(PgConnection),
}

pub(super) async fn acquire(app: &App) -> ApiResult<Option<Lease>> {
    timeout(Duration::from_secs(3), async {
        match &app.db {
            Db::Postgres(pool) => {
                // Detach *before* issuing the request. Even cancellation while
                // awaiting its response must never put a locked session back.
                let mut connection = pool.acquire().await?.detach();
                let won: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(1281573718,2)")
                    .fetch_one(&mut connection)
                    .await?;
                Ok(won.then_some(Lease::Postgres(connection)))
            }
            Db::Sqlite(_) => {
                // Never unlink the file. Contenders must open the same inode.
                let file = tokio::fs::OpenOptions::new()
                    .create(true)
                    .read(true)
                    .write(true)
                    .truncate(false)
                    .mode(0o600)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(app.data_dir.join(".layercove-worker.lock"))
                    .await?
                    .into_std()
                    .await;
                match file.try_lock() {
                    Ok(()) => Ok(Some(Lease::Local { _file: file })),
                    Err(TryLockError::WouldBlock) => Ok(None),
                    Err(TryLockError::Error(error)) => Err(error.into()),
                }
            }
        }
    })
    .await
    .map_err(|_| ApiError::unavailable("Worker lock acquisition timed out"))?
}

impl Lease {
    pub(super) async fn lead(mut self, app: &App) -> ApiResult<()> {
        let _storage = crate::settings::storage_guard(app)?;
        let Self::Postgres(connection) = &mut self else {
            // The kernel retains this lock until the owning file is dropped.
            return super::group(app.clone()).await;
        };
        // A dead backend releases its lock before its former client necessarily
        // notices. Give that owner one interval to stop polling and a second
        // to time out its last probe and cancel downstream tasks.
        tokio::select! {
            _ = app.shutdown.cancelled() => return Ok(()),
            _ = sleep(HEARTBEAT * 2) => {}
        }
        let group = super::group(app.clone());
        tokio::pin!(group);
        loop {
            // Count from *before* the round trip. A delayed reply cannot extend
            // ownership. No group work is polled during the heartbeat itself.
            let expires = Instant::now() + HEARTBEAT;
            let check = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory'
                 AND pid = pg_backend_pid() AND classid = 1281573718 AND objid = 2
                 AND objsubid = 2 AND mode = 'ExclusiveLock' AND granted)",
            )
            .fetch_one(&mut *connection);
            let held = timeout_at(expires, check)
                .await
                .map_err(|_| ApiError::unavailable("Worker heartbeat timed out"))??;
            if !held || Instant::now() >= expires {
                return Err(ApiError::unavailable("Worker session lost its lock"));
            }
            // A suspended executor may be woken by an I/O event before its
            // timer driver runs. Check the clock on that wake as well.
            tokio::select! {
                biased;
                _ = sleep_until(expires) => {}
                result = poll_fn(|cx| {
                    if Instant::now() >= expires {
                        Poll::Ready(None)
                    } else {
                        group.as_mut().poll(cx).map(Some)
                    }
                }) => if let Some(result) = result { return result; },
            }
        }
    }
}

/// Keep this guard alive through both file installation and database commit.
#[must_use]
pub struct RestoreGuard {
    _lease: Lease,
}

impl App {
    /// Restores are offline operations. Stop worker replicas before restoring
    /// and keep them offline through completion. Return a conflict immediately
    /// if a worker or another restore already holds the installation lock.
    pub async fn restore_guard(&self) -> ApiResult<RestoreGuard> {
        acquire(self)
            .await?
            .map(|lease| RestoreGuard { _lease: lease })
            .ok_or_else(|| {
                ApiError::conflict("Stop all worker replicas before restoring a backup.")
            })
    }
}
