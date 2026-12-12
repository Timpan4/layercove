//! One database stream per web process. The elected worker consumes the
//! notification outbox independently, so a slow provider cannot stall sockets.
mod socket;

use crate::{ApiResult, App, Db, notifications};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{OnceCell, broadcast},
    time::{Instant, sleep},
};

const POLL: Duration = Duration::from_millis(200);
const BATCH: u16 = 64;
const REVALIDATE: Duration = Duration::from_secs(30);

type Batch = Arc<[socket::Event]>;

#[derive(Clone, Debug)]
pub struct Bus {
    sender: broadcast::Sender<Batch>,
    start: Arc<OnceCell<i64>>,
}

impl Bus {
    pub fn new() -> Self {
        Self {
            sender: broadcast::channel(16).0,
            start: Arc::default(),
        }
    }

    async fn subscribe(&self, db: &Db) -> ApiResult<(broadcast::Receiver<Batch>, i64)> {
        // No socket may advertise a boundary earlier than the pump's cursor.
        // Register for live batches before taking this socket's own boundary.
        self.start.get_or_try_init(|| latest(db)).await?;
        let receiver = self.sender.subscribe();
        let after = latest(db).await?;
        Ok((receiver, after))
    }
}

impl Default for Bus {
    fn default() -> Self {
        Self::new()
    }
}

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/ws", socket::upgrade);
}

impl App {
    /// Append in the same serialized write order as transactional publishers.
    /// In particular, PostgreSQL sequence allocation alone is not commit order.
    pub async fn publish(&self, event: Value) -> ApiResult<()> {
        let mut row = json!({});
        row["event"] = event;
        self.db.insert("app_events", row).await?;
        Ok(())
    }
}

impl crate::Tx {
    /// The outbox id is the revision for this printer. Persist both sides of
    /// the change in one transaction so a snapshot cannot race publication.
    pub(crate) async fn store_status(
        &mut self,
        pid: i64,
        status: &Value,
        changed: bool,
    ) -> ApiResult<()> {
        let filter = json!({"printer_id":pid});
        let mut saved = status.clone();
        let mut revision = None;
        if !changed && let Some(previous) = self.one("printer_snapshots", filter.clone()).await? {
            revision = previous["status"]["_event_id"].as_i64();
        }
        if changed {
            let row = self
                .insert(
                    "app_events",
                    json!({"event":{"type":"printer_status","printer_id":pid,"data":status}}),
                )
                .await?;
            revision = Some(crate::id(&row)?);
        }
        if let Some(revision) = revision {
            saved["_event_id"] = json!(revision);
        }
        self.upsert(
            "printer_snapshots",
            filter,
            json!({"status":saved,"updated_at":crate::now()}),
        )
        .await?;
        Ok(())
    }
}

async fn latest(db: &Db) -> ApiResult<i64> {
    const SQL: &str = "SELECT CAST(COALESCE(MAX(id), 0) AS BIGINT) FROM app_events";
    Ok(match db {
        Db::Postgres(pool) => sqlx::query_scalar(SQL).fetch_one(pool).await?,
        Db::Sqlite(pool) => sqlx::query_scalar(SQL).fetch_one(pool).await?,
    })
}

async fn page(db: &Db, after: i64) -> ApiResult<Vec<(i64, Value)>> {
    const SQL: &str = "SELECT CAST(id AS BIGINT), event FROM app_events
                       WHERE id > $1 ORDER BY id LIMIT $2";
    Ok(match db {
        Db::Postgres(pool) => {
            sqlx::query_as(SQL)
                .bind(after)
                .bind(i64::from(BATCH))
                .fetch_all(pool)
                .await?
        }
        Db::Sqlite(pool) => {
            sqlx::query_as(SQL)
                .bind(after)
                .bind(i64::from(BATCH))
                .fetch_all(pool)
                .await?
        }
    })
}

/// Run once in each web process. A lagged socket reconnects for a fresh
/// snapshot instead of silently resuming after a hole in the stream.
pub async fn pump(app: App) -> ApiResult<()> {
    tokio::select! {
        biased;
        _ = app.shutdown.cancelled() => Ok(()),
        result = fanout(&app) => result,
    }
}

async fn fanout(app: &App) -> ApiResult<()> {
    let bus = &app.events;
    let mut cursor = *bus.start.get_or_try_init(|| latest(&app.db)).await?;
    let mut check = Instant::now() + REVALIDATE;
    loop {
        let rows = page(&app.db, cursor).await?;
        let full = rows.len() == usize::from(BATCH);
        if let Some((last, _)) = rows.last() {
            cursor = *last;
        }
        // An empty batch prompts the same authorization check on quiet
        // streams. No socket needs a polling loop or an outbox cursor.
        if bus.sender.receiver_count() > 0 && (!rows.is_empty() || Instant::now() >= check) {
            let batch = rows
                .into_iter()
                .filter_map(|(id, event)| socket::Event::new(id, event))
                .collect();
            // Dropping the last receiver during serialization is normal.
            let _ = bus.sender.send(batch);
            check = Instant::now() + REVALIDATE;
        }
        if !full {
            sleep(POLL).await;
        }
    }
}

// Keep the predicates identical to the partial outbox indexes on each engine.
async fn pending(db: &Db) -> ApiResult<Vec<(i64, Value)>> {
    Ok(match db {
        Db::Postgres(pool) => sqlx::query_as(
            "SELECT CAST(id AS BIGINT), event FROM app_events WHERE NOT notified ORDER BY id LIMIT $1"
        ).bind(i64::from(BATCH)).fetch_all(pool).await?,
        Db::Sqlite(pool) => sqlx::query_as(
            "SELECT id, event FROM app_events WHERE notified = 0 ORDER BY id LIMIT $1"
        ).bind(i64::from(BATCH)).fetch_all(pool).await?,
    })
}

// Allow other replicas time to read consumed events. Bound the number of
// rows locked per delete, and never age out unclaimed work.
async fn prune(db: &Db) -> ApiResult<u64> {
    Ok(match db {
        Db::Postgres(pool) => sqlx::query(
            "DELETE FROM app_events WHERE id IN (SELECT id FROM app_events
             WHERE notified AND created_at < now() - interval '1 hour' ORDER BY id LIMIT 512)"
        ).execute(pool).await?.rows_affected(),
        Db::Sqlite(pool) => sqlx::query(
            "DELETE FROM app_events WHERE id IN (SELECT id FROM app_events
             WHERE notified = 1 AND datetime(created_at) < datetime('now','-1 hour') ORDER BY id LIMIT 512)"
        ).execute(pool).await?.rows_affected(),
    })
}

/// Run under the exclusive worker lock. Claim each row before invoking the
/// handler, which may have irreversible effects (including smart plug control).
/// A crash after the claim loses that attempt rather than replaying it.
pub async fn deliver(app: App) -> ApiResult<()> {
    let mut cleanup = Instant::now();
    loop {
        let rows = tokio::select! {
            biased;
            _ = app.shutdown.cancelled() => return Ok(()),
            rows = pending(&app.db) => rows?,
        };
        if Instant::now() >= cleanup && prune(&app.db).await? < 512 {
            cleanup = Instant::now() + Duration::from_secs(60);
        }
        if rows.is_empty() {
            tokio::select! {
                _ = app.shutdown.cancelled() => return Ok(()),
                _ = sleep(POLL) => continue,
            }
        }
        for (id, event) in rows {
            if app.shutdown.is_cancelled() {
                return Ok(());
            }
            let claimed = app
                .db
                .update_where(
                    "app_events",
                    json!({"id":id,"notified":false}),
                    json!({"notified":true}),
                )
                .await?;
            if claimed == 1
                && let Err(error) = notifications::on_event(&app, &event).await
            {
                tracing::warn!(id, status=?error.status, "Event notification failed");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn first_subscriber_cannot_observe_a_boundary_behind_the_pump() {
        let app = crate::testing::Server::start().await;
        let bus = Bus::new();
        let release = tokio::sync::Notify::new();
        let setup = bus.start.get_or_init(|| async {
            release.notified().await;
            latest(&app.app.db).await.unwrap()
        });
        tokio::pin!(setup);
        assert!(futures_util::poll!(&mut setup).is_pending());
        let subscribe = bus.subscribe(&app.app.db);
        tokio::pin!(subscribe);
        assert!(
            tokio::time::timeout(Duration::from_millis(150), &mut subscribe)
                .await
                .is_err()
        );
        app.app
            .publish(json!({"type":"inventory_changed"}))
            .await
            .unwrap();
        release.notify_one();
        let cursor = *setup.await;
        let (_, boundary) = subscribe.await.unwrap();
        assert!(
            boundary >= cursor,
            "a commit between startup reads could be skipped"
        );
    }
}
