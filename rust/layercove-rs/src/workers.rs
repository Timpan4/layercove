//! One lease covers subscriptions, dispatch and all recurring domain work.
//! Request handlers on any replica communicate with the owner through the DB.
mod commands;
mod lease;
mod status;

pub use lease::RestoreGuard;
pub(crate) use status::check_stop;

use std::time::Duration;

use futures_util::{FutureExt, StreamExt, stream::FuturesUnordered};
use tokio::time::{sleep, timeout};

use crate::{ApiError, ApiResult, App};

/// Compete for ownership until process shutdown. A failed heartbeat or domain
/// loop retires the entire group before this replica can re-enter the election.
pub async fn run(app: App) -> ApiResult<()> {
    loop {
        let attempt = tokio::select! {
            biased;
            _ = app.shutdown.cancelled() => return Ok(()),
            result = lease::acquire(&app) => result,
        };
        match attempt {
            Ok(Some(lease)) => {
                if let Err(error) = lease.lead(&app).await {
                    tracing::warn!(status = ?error.status, "Worker group lost leadership");
                }
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(status = ?error.status, "Worker election unavailable"),
        }
        tokio::select! {
            _ = app.shutdown.cancelled() => return Ok(()),
            _ = sleep(Duration::from_secs(1)) => {}
        }
    }
}

async fn group(mut app: App) -> ApiResult<()> {
    app.shutdown = app.shutdown.child_token();
    let _cancel_on_loss = app.shutdown.clone().drop_guard();
    tokio::select! {
        biased;
        _ = app.shutdown.cancelled() => return Ok(()),
        result = commands::recover(&app) => result?,
    }

    // Keep ownership of every future here. On loss of the database session,
    // dropping the group synchronously drops even an in-flight provider call.
    let mut workers = FuturesUnordered::from_iter([
        commands::worker(&app).boxed(),
        crate::events::deliver(app.clone()).boxed(),
        crate::bambu::worker(app.clone()).boxed(),
        crate::klipper::worker(app.clone()).boxed(),
        crate::discovery::worker(app.clone()).boxed(),
        crate::queue::worker(app.clone()).boxed(),
        crate::spools::worker(app.clone()).boxed(),
        crate::library::worker(app.clone()).boxed(),
        crate::archives::worker(app.clone()).boxed(),
        crate::backups::worker(app.clone()).boxed(),
        crate::notifications::worker(app.clone()).boxed(),
        crate::inventory::worker(app.clone()).boxed(),
        crate::slicer::worker(app.clone()).boxed(),
        crate::camera::worker(app.clone()).boxed(),
        crate::virtual_printers::worker(app.clone()).boxed(),
    ]);
    let result = tokio::select! {
        biased;
        _ = app.shutdown.cancelled() => Ok(()),
        result = workers.next() => match result {
            Some(Err(error)) => Err(error),
            _ if app.shutdown.is_cancelled() => Ok(()),
            _ => Err(ApiError::internal("A domain worker exited unexpectedly")),
        }
    };
    app.shutdown.cancel();
    // During normal shutdown retain the lock while child loops close sockets,
    // join their own tasks and record any interrupted attempts.
    timeout(Duration::from_secs(5), async {
        while let Some(stopped) = workers.next().await {
            if let Err(error) = stopped {
                tracing::warn!(status = ?error.status, "Domain worker stopped with an error");
            }
        }
        commands::recover(&app).await
    })
    .await
    .map_err(|_| ApiError::unavailable("Worker drain timed out"))??;
    result
}
