use axum::{Json, Router, routing::get};
use layercove_rs::{ApiError, ApiResult, App, auth, events, router, settings, workers};
use serde_json::json;
use std::{net::SocketAddr, path::PathBuf, process::ExitCode, time::Duration};
use tokio::{net::TcpListener, task::JoinSet};
use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args_os().len() > 1 {
        return match cli().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{}", error.detail);
                ExitCode::FAILURE
            }
        };
    }
    tracing_subscriber::registry()
        .with(settings::log_layer())
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(false)
                .with_filter(
                    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
                ),
        )
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error,"LayerCove stopped");
            ExitCode::FAILURE
        }
    }
}

async fn cli() -> ApiResult<()> {
    const USAGE: &str = "Usage: layercove-rs [kiosk-bootstrap [--name NAME] [--force] | kiosk-bind --device-id NAME --key-id NUMBER]";
    let mut args = std::env::args_os().skip(1);
    match args.next().as_deref().and_then(|v| v.to_str()) {
        Some("--version") => println!("layercove-rs {}", layercove_rs::VERSION),
        Some("-h" | "--help") => println!("{USAGE}"),
        Some("kiosk-bind") => {
            let mut device = None;
            let mut key = None;
            while let Some(flag) = args.next() {
                let value = args
                    .next()
                    .and_then(|v| v.into_string().ok())
                    .filter(|s| !s.trim().is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| ApiError::bad(USAGE))?;
                match flag.to_str() {
                    Some("--device-id") if device.is_none() => device = Some(value),
                    Some("--key-id") if key.is_none() => {
                        key = Some(
                            value
                                .parse::<i64>()
                                .ok()
                                .filter(|n| *n > 0)
                                .ok_or_else(|| ApiError::bad(USAGE))?,
                        );
                    }
                    _ => return Err(ApiError::bad(USAGE)),
                }
            }
            let device = device.ok_or_else(|| ApiError::bad(USAGE))?;
            let key = key.ok_or_else(|| ApiError::bad(USAGE))?;
            layercove_rs::spools::bind_station(&open_app().await?, &device, key).await?;
        }
        Some("kiosk-bootstrap") => {
            let mut name = "spoolbuddy-kiosk".to_owned();
            let mut force = false;
            while let Some(arg) = args.next() {
                match arg.to_str() {
                    Some("--force") => force = true,
                    Some("--name") => {
                        name = args
                            .next()
                            .and_then(|v| v.into_string().ok())
                            .filter(|value| !value.starts_with("--"))
                            .ok_or_else(|| ApiError::bad(USAGE))?;
                    }
                    _ => return Err(ApiError::bad(USAGE)),
                }
            }
            let app = open_app().await?;
            println!("{}", auth::bootstrap_kiosk(&app, &name, force).await?);
        }
        _ => return Err(ApiError::bad(USAGE)),
    }
    Ok(())
}

async fn shutdown() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate())?;
        tokio::select! {
            _=term.recv()=>Ok(()),
            result=tokio::signal::ctrl_c()=>result,
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}

async fn open_app() -> ApiResult<App> {
    let directory = std::env::var_os("DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data"));
    let url = match std::env::var("DATABASE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
    {
        Some(value) => value,
        None => {
            for name in ["bambuddy.db", "bambutrack.db"] {
                if directory.join(name).try_exists()? {
                    return Err(ApiError::bad(
                        "Legacy database found. Set DATABASE_URL explicitly.",
                    ));
                }
            }
            format!("sqlite://{}", directory.join("layercove.db").display())
        }
    };
    App::open(&directory, &url).await
}

async fn run() -> ApiResult<()> {
    let role = std::env::var("LAYERCOVE_ROLE").unwrap_or_else(|_| "all".to_owned());
    if !matches!(role.as_str(), "all" | "web" | "worker" | "migrate") {
        return Err(ApiError::bad(
            "LAYERCOVE_ROLE must be all, web, worker or migrate",
        ));
    }
    if role == "migrate" {
        open_app().await?;
        tracing::info!("LayerCove database is up to date");
        return Ok(());
    }
    let port = std::env::var("PORT")
        .or_else(|_| std::env::var("LAYERCOVE_RS_PORT"))
        .unwrap_or_else(|_| "8000".into())
        .parse::<u16>()
        .map_err(|_| ApiError::bad("Invalid PORT"))?;
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let listener = TcpListener::bind((host.as_str(), port)).await?;
    let address = listener.local_addr()?;
    let mut tasks = JoinSet::new();
    let app = open_app().await?;
    let service = if role == "worker" {
        let local = app.clone();
        Router::new()
            .route(
                "/health",
                get(|| async { Json(json!({"status":"healthy"})) }),
            )
            .route(
                "/ready",
                get(move || async move {
                    local.db.ping().await?;
                    Ok::<_, ApiError>(Json(json!({"status":"ready"})))
                }),
            )
    } else {
        let service = router(app.clone()).await?;
        tasks.spawn(events::pump(app.clone()));
        service
    };
    tasks.spawn(settings::worker(app.clone()));
    if role != "web" {
        tasks.spawn(workers::run(app.clone()));
    }
    let shutdown_token = app.shutdown;
    let stop = shutdown_token.clone();
    tasks.spawn(async move {
        axum::serve(
            layercove_rs::immediate(listener),
            service.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(stop.cancelled_owned())
        .await?;
        Ok(())
    });
    tracing::info!(%role,%address,version=layercove_rs::VERSION,"LayerCove listening");
    let result = tokio::select! {
        signal=shutdown()=>signal.map_err(ApiError::from),
        done=tasks.join_next()=>match done {
            Some(Ok(Err(e)))=>Err(e),
            _=>Err(ApiError::internal("A service exited unexpectedly")),
        }
    };
    shutdown_token.cancel();
    let drained = tokio::time::timeout(Duration::from_secs(25), async {
        while let Some(done) = tasks.join_next().await {
            done.map_err(|_| ApiError::internal("Background service panicked"))??;
        }
        Ok::<(), ApiError>(())
    })
    .await;
    result?;
    drained.map_err(|_| ApiError::unavailable("Shutdown drain timed out"))?
}
