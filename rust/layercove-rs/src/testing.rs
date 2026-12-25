//! HTTP integration harness with a disposable volume, real middleware and
//! no background devices, scheduled jobs or externally configured data store.
use crate::{App, events, network, router};
use axum::{
    body::Body,
    extract::Request,
    middleware::{self, Next},
};
use futures_util::StreamExt;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use std::net::SocketAddr;
use tokio::{net::TcpListener, task::JoinSet};

pub struct Server {
    pub app: App,
    pub client: reqwest::Client,
    address: SocketAddr,
    tasks: JoinSet<()>,
    _directory: Option<tempfile::TempDir>,
}

impl Server {
    /// Each test owns a volume and a fresh database namespace. Opting in to
    /// PostgreSQL requires a disposable database, discarded after the suite.
    /// Never pick up the running application's DATABASE_URL here.
    pub async fn start() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let url = match std::env::var("LAYERCOVE_TEST_PG_SCHEMAS") {
            Ok(base) => {
                let mut url = url::Url::parse(&base).expect("Invalid test database URL");
                assert!(matches!(url.scheme(), "postgres" | "postgresql"));
                let schema = format!("lc_test_{}", uuid::Uuid::new_v4().simple());
                let mut db = PgConnection::connect(&base).await.unwrap();
                sqlx::query(AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
                    .execute(&mut db)
                    .await
                    .unwrap();
                url.query_pairs_mut()
                    .append_pair("options[search_path]", &schema);
                url.into()
            }
            Err(_) => format!(
                "sqlite://{}",
                directory.path().join("layercove.db").display()
            ),
        };
        let app = App::open(directory.path(), &url).await.unwrap();
        let mut server = Self::with_app(app).await;
        server._directory = Some(directory);
        server
    }
    pub async fn with_app(mut app: App) -> Self {
        app.shutdown = app.shutdown.child_token();
        app.events = events::Bus::new();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = router(app.clone())
            .await
            .unwrap()
            .layer(middleware::from_fn(|req: Request, next: Next| async move {
                let response = network::test_scope(next.run(req)).await;
                // Hyper polls streaming response bodies after the handler has
                // returned. Keep the loopback fixture scope only for those polls.
                if response
                    .headers()
                    .get("content-type")
                    .is_some_and(|v| v.as_bytes().starts_with(b"multipart/x-mixed-replace"))
                {
                    response.map(|body| {
                        let mut frames = body.into_data_stream();
                        Body::from_stream(async_stream::stream! {
                            while let Some(frame)=network::test_scope(frames.next()).await {
                                yield frame;
                            }
                        })
                    })
                } else {
                    response
                }
            }));
        let mut tasks = JoinSet::new();
        let stop = app.shutdown.clone();
        let events_app = app.clone();
        tasks.spawn(async move { events::pump(events_app).await.unwrap() });
        tasks.spawn(async move {
            axum::serve(
                crate::immediate(listener),
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(stop.cancelled_owned())
            .await
            .unwrap()
        });
        Self {
            app,
            address,
            client: reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
            tasks,
            _directory: None,
        }
    }
    /// Drain the actual HTTP service and pump before dropping their database.
    pub async fn shutdown(mut self) {
        self.app.shutdown.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            while let Some(task) = self.tasks.join_next().await {
                task.expect("test server background task failed");
            }
        })
        .await
        .expect("test server did not stop");
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.app.shutdown.cancel();
        if !std::thread::panicking() {
            while let Some(task) = self.tasks.try_join_next() {
                task.expect("test server background task failed");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn a_failed_event_pump_cannot_be_silently_discarded() {
        let server = Server::start().await;
        let db = server.app.db.clone();
        let simulated = tokio::spawn(async move {
            match &db {
                crate::Db::Postgres(pool) => pool.close().await,
                crate::Db::Sqlite(pool) => pool.close().await,
            }
            // Let the real event pump attempt another read.
            tokio::time::sleep(std::time::Duration::from_millis(650)).await;
            drop(server);
        });
        assert!(
            simulated.await.is_err_and(|e| e.is_panic()),
            "background failure did not reach the test"
        );
    }
}
