//! Playwright's loopback-only API. No worker, scheduler or device is started.
#[path = "browser-fixture/seed.rs"]
mod seed;

use axum::{
    Json,
    body::Body,
    extract::{ConnectInfo, Request, State},
    http::Method,
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use layercove_rs::{ApiError, ApiResult, App, Db, id, router};
use serde_json::{Value, json};
use std::{
    io::Write,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
};
use tokio::{io, net::TcpListener};
use tower::ServiceExt;

#[derive(Clone, Copy)]
enum Scenario {
    Archives,
    Maintenance,
    Notifications { empty: bool },
    Stats,
}

impl Scenario {
    fn allows_read(self, path: &str) -> bool {
        match self {
            Self::Archives => matches!(
                path,
                "/api/v1/archives" | "/api/v1/archives/" | "/api/v1/archives/compare"
            ),
            Self::Maintenance => {
                let Some(route) = path.strip_prefix("/api/v1/maintenance/") else {
                    return false;
                };
                matches!(route, "types" | "overview" | "summary")
                    || route
                        .strip_prefix("printers/")
                        .is_some_and(|id| id.parse::<i64>().is_ok())
                    || route
                        .strip_prefix("items/")
                        .and_then(|route| route.strip_suffix("/history"))
                        .is_some_and(|id| id.parse::<i64>().is_ok())
            }
            Self::Notifications { .. } => matches!(
                path,
                "/api/v1/notifications/logs" | "/api/v1/notifications/logs/stats"
            ),
            Self::Stats => matches!(
                path,
                "/api/v1/archives/stats"
                    | "/api/v1/archives/stats/export"
                    | "/api/v1/archives/analysis/failures"
            ),
        }
    }
}

struct Fixture {
    scenario: Scenario,
    bind_host: IpAddr,
    db: Db,
    writes: Mutex<Vec<Value>>,
}

impl Fixture {
    async fn health(&self) -> ApiResult<Json<Value>> {
        let name = match self.scenario {
            Scenario::Archives => "read-only archive comparison",
            Scenario::Maintenance => "read-only provider maintenance",
            Scenario::Notifications { .. } => "isolated fictional notification logs",
            Scenario::Stats => "read-only statistics exports",
        };
        let mut state = json!({"fixture":name,"bind_host":self.bind_host});
        if matches!(self.scenario, Scenario::Notifications { .. }) {
            let rows = self.db.list("notification_logs").await?;
            let mut ids = rows.iter().map(id).collect::<ApiResult<Vec<_>>>()?;
            ids.sort_unstable();
            state["record_ids"] = json!(ids);
        }
        state["writes"] = json!(*self.writes.lock().unwrap());
        Ok(Json(state))
    }

    fn record_write(&self, req: &Request) -> ApiResult<()> {
        let method = req.method();
        let path = req.uri().path();
        let mut writes = self.writes.lock().unwrap();
        let detail = match self.scenario {
            Scenario::Archives => "Read-only archive fixture",
            Scenario::Maintenance => "Read-only maintenance fixture",
            Scenario::Stats => "Read-only export fixture",
            Scenario::Notifications { .. } => {
                let allowed = method == Method::DELETE && path == "/api/v1/notifications/logs";
                writes.push(json!({
                    "method":method.as_str(), "path":path,
                    "query":req.uri().query().unwrap_or_default(), "allowed":allowed
                }));
                return if allowed {
                    Ok(())
                } else {
                    Err(ApiError::new(405, "Fictional cleanup only"))
                };
            }
        };
        writes.push(json!(format!("{method} {path}")));
        Err(ApiError::new(405, detail))
    }
}

async fn restrict(
    State(fixture): State<Arc<Fixture>>,
    req: Request,
    next: Next,
) -> ApiResult<Response> {
    if req.method() != Method::GET {
        fixture.record_write(&req)?;
    } else if req.uri().path() == "/health" {
        return Ok(fixture.health().await?.into_response());
    } else if !fixture.scenario.allows_read(req.uri().path()) {
        return Err(ApiError::not_found("Route not in fixture"));
    }
    Ok(next.run(req).await)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let scenario = match std::env::args().nth(1).as_deref() {
        Some("archives") => Scenario::Archives,
        Some("maintenance") => Scenario::Maintenance,
        Some("notifications") => Scenario::Notifications { empty: false },
        Some("notifications-empty") => Scenario::Notifications { empty: true },
        Some("stats") => Scenario::Stats,
        _ => {
            return Err(
                "Expected archives, maintenance, notifications, notifications-empty or stats"
                    .into(),
            );
        }
    };
    let directory = tempfile::tempdir()?;
    let url = format!("sqlite://{}", directory.path().join("fixture.db").display());
    let app = App::open(directory.path(), &url).await?;
    let api = router(app.clone()).await?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let address = listener.local_addr()?;

    // Let the real catalog assign its system IDs before seeding operator history.
    if matches!(scenario, Scenario::Maintenance) {
        let request = Request::get("/api/v1/maintenance/types")
            .header("host", address.to_string())
            .extension(ConnectInfo(address))
            .body(Body::empty())?;
        let response = api.clone().oneshot(request).await?;
        if !response.status().is_success() {
            return Err(format!("Maintenance catalog returned {}", response.status()).into());
        }
    }
    let mut tx = app.db.begin().await?;
    match scenario {
        Scenario::Archives => seed::archives(&mut tx).await?,
        Scenario::Maintenance => seed::maintenance(&mut tx).await?,
        Scenario::Notifications { empty } => seed::notifications(&mut tx, empty).await?,
        Scenario::Stats => seed::stats(&mut tx).await?,
    }
    tx.commit().await?;

    let fixture = Arc::new(Fixture {
        scenario,
        bind_host: address.ip(),
        db: app.db,
        writes: Mutex::default(),
    });
    let api = api.layer(middleware::from_fn_with_state(fixture, restrict));
    println!("{}", address.port());
    std::io::stdout().flush()?;
    axum::serve(
        listener,
        api.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        // Playwright closes the pipe on teardown or worker exit.
        io::copy(&mut io::stdin(), &mut io::sink())
            .await
            .expect("read fixture stdin");
    })
    .await?;
    Ok(())
}
