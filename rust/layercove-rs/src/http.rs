//! Laravel owns routing, middleware and request extraction for the v1 API.
//! The outer service serves static files and keeps health probes independent
//! of the application routes during a rolling update.
mod assets;
use crate::{ApiError, ApiResult, App, auth};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, Version, header},
    response::{IntoResponse, Response},
    routing::get,
    serve::{ListenerExt, TapIo},
};
use laravel::{Application, http::middleware::LimitUploads};
use serde_json::json;
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::net::{TcpListener, TcpStream};
use tower::ServiceExt;
use tower_http::{
    CompressionLevel,
    compression::{
        CompressionLayer,
        predicate::{Predicate, SizeAbove},
    },
    services::{ServeDir, ServeFile},
};

fn api(r: &mut laravel::routing::Router) {
    auth::routes(r);
    crate::mfa::routes(r);
    crate::settings::routes(r);
    crate::printers::routes(r);
    crate::camera::routes(r);
    crate::discovery::routes(r);
    crate::archives::routes(r);
    crate::library::routes(r);
    crate::inventory::routes(r);
    crate::spools::routes(r);
    crate::projects::routes(r);
    crate::profiles::routes(r);
    crate::slicer::routes(r);
    crate::queue::routes(r);
    crate::notifications::routes(r);
    crate::backups::routes(r);
    crate::virtual_printers::routes(r);
    crate::events::routes(r);
}

#[derive(Clone)]
struct Web {
    app: App,
    api: Router,
    assets: Arc<PathBuf>,
    shared_assets: Option<Arc<PathBuf>>,
    viewer: Arc<PathBuf>,
    ancestors: Arc<str>,
}

fn frame_origins() -> String {
    std::env::var("TRUSTED_FRAME_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| {
            !s.contains(['*', '@']) && !s.chars().any(|c| c.is_whitespace() || c.is_control())
        })
        .filter_map(|s| url::Url::parse(s).ok())
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
                && url.host_str().is_some_and(|s| {
                    s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || ".-[]:".contains(c))
                })
        })
        .map(|url| url.origin().ascii_serialization())
        .collect::<Vec<_>>()
        .join(" ")
}

fn trusted_hosts() -> Vec<String> {
    let mut hosts = vec![
        String::from("localhost"),
        "127.0.0.1".into(),
        "[::1]".into(),
    ];
    if let Ok(name) = std::env::var("HOSTNAME") {
        hosts.push(name);
    }
    if let Ok(url) = std::env::var("APP_URL")
        && let Ok(url) = url::Url::parse(&url)
        && let Some(host) = url.host_str()
    {
        hosts.push(host.into());
    }
    if let Ok(configured) = std::env::var("LAYERCOVE_TRUSTED_HOSTS") {
        hosts.extend(
            configured
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
        );
    }
    for (_, interface) in &sysinfo::Networks::new_with_refreshed_list() {
        for addr in interface.ip_networks() {
            hosts.push(match addr.addr {
                std::net::IpAddr::V4(ip) => ip.to_string(),
                std::net::IpAddr::V6(ip) => format!("[{ip}]"),
            });
        }
    }
    hosts
}

/// Host validation is global Laravel middleware. Attach identity only after
/// that check so requests rejected for their Host never consume credentials.
struct ResolveActor;

impl laravel::http::Middleware for ResolveActor {
    async fn handle(
        &self,
        mut request: laravel::http::Request,
        next: laravel::http::Next,
    ) -> laravel::Result<laravel::http::Response> {
        let Some(app) = request.extension::<App>().cloned() else {
            return Ok(laravel::http::Response::new(ApiError::internal(
                "Missing application state",
            )));
        };
        let (headers, uri, method) = (
            request.headers().clone(),
            request.uri().clone(),
            request.method().clone(),
        );
        // Restore handlers acquire exclusive storage access themselves. Other
        // requests share the worker's read lock, including during authentication.
        let restore = method == Method::POST
            && (uri.path() == "/api/v1/settings/restore"
                || uri
                    .path()
                    .strip_prefix("/api/v1/local-backup/backups/")
                    .and_then(|path| path.strip_suffix("/restore"))
                    .is_some_and(|name| !name.is_empty() && !name.contains('/')));
        let _storage = if restore {
            None
        } else {
            match crate::settings::storage_guard(&app) {
                Ok(guard) => Some(guard),
                Err(error) => return Ok(laravel::http::Response::new(error)),
            }
        };
        let actor = match auth::authenticate(&app, &headers, &uri, &method).await {
            Ok(actor) => actor,
            Err(error) => return Ok(laravel::http::Response::new(error)),
        };
        request.extensions_mut().insert(actor);
        Ok(next.run(request).await)
    }
}

/// Send each response as soon as it is written. Headers and body leave in
/// separate writes, so Nagle's algorithm would hold a small body until the
/// client's delayed ACK, about 40 ms on every reused connection.
pub fn immediate(listener: TcpListener) -> TapIo<TcpListener, fn(&mut TcpStream)> {
    listener.tap_io(|stream| {
        if let Err(error) = stream.set_nodelay(true) {
            tracing::debug!(%error, "Could not disable Nagle's algorithm");
        }
    })
}

pub fn application() -> ApiResult<Application> {
    let hosts = trusted_hosts();
    let application = Application::configure()
        .with_env("APP_NAME", "LayerCove")
        .with_env("APP_DEBUG", "false")
        .with_env("SESSION_DRIVER", "memory")
        .with_env("CACHE_STORE", "memory")
        .with_env("QUEUE_CONNECTION", "sync")
        .with_middleware(move |mw, _| {
            mw.trust_hosts(hosts);
            mw.append(LimitUploads::megabytes(1025));
            mw.append(ResolveActor);
        })
        .with_routing(|routes, _| {
            routes.api_prefix("/api/v1").api(api);
        })
        .try_create()
        .map_err(|e| ApiError::internal(format!("Laravel startup failed: {e}")))?;
    Ok(application)
}

pub async fn router(app: App) -> ApiResult<Router> {
    let application = application()?;
    application
        .boot()
        .await
        .map_err(|e| ApiError::internal(format!("Laravel boot failed: {e}")))?;
    let dir = |key: &str, default: &str| {
        Arc::new(
            std::env::var_os(key)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(default)),
        )
    };
    let assets = dir("STATIC_DIR", "static");
    let shared_assets = assets::publish(&app, &assets).await?;
    let web = Web {
        app,
        api: application.into_router(),
        assets,
        shared_assets,
        viewer: dir("GCODE_VIEWER_DIR", "gcode_viewer"),
        ancestors: frame_origins().into(),
    };
    Ok(Router::new()
        .route(
            "/health",
            get(|| async { Json(json!({"status":"healthy"})) }),
        )
        .route(
            "/openapi.json",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/json")],
                    include_bytes!("../openapi.json").as_slice(),
                )
            }),
        )
        .route("/ready", get(ready))
        .fallback(dispatch)
        .layer(
            CompressionLayer::new()
                .quality(CompressionLevel::Fastest)
                .compress_when(SizeAbove::new(1024).and(compressible)),
        )
        .with_state(web))
}

/// Compress only complete text documents. Live streams must not be buffered,
/// downloads keep the length their progress bars rely on, and responses that
/// set a session cookie never mix a secret with compressible content.
fn compressible(
    _: StatusCode,
    _: Version,
    headers: &HeaderMap,
    _: &axum::http::Extensions,
) -> bool {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default();
    matches!(
        kind.trim(),
        "application/json"
            | "application/manifest+json"
            | "application/javascript"
            | "text/javascript"
            | "text/css"
            | "text/html"
            | "image/svg+xml"
    ) && !headers.contains_key(header::CONTENT_DISPOSITION)
        && !headers.contains_key(header::SET_COOKIE)
}

async fn ready(State(web): State<Web>) -> ApiResult<Json<serde_json::Value>> {
    let available = !web.app.shutdown.is_cancelled()
        && matches!(
            tokio::time::timeout(Duration::from_secs(2), web.app.db.ping()).await,
            Ok(Ok(()))
        );
    if !available {
        return Err(ApiError::unavailable("Not ready"));
    }
    Ok(Json(json!({"status":"ready"})))
}

fn set_path(req: &mut Request, path: &str) -> ApiResult<()> {
    let path = match req.uri().query() {
        Some(q) => format!("{path}?{q}"),
        None => path.to_owned(),
    };
    *req.uri_mut() = path.parse().map_err(|_| ApiError::bad("Invalid path"))?;
    Ok(())
}

async fn dispatch(
    State(web): State<Web>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut req: Request,
) -> Response {
    let path = req.uri().path().to_owned();
    let viewer = path.starts_with("/gcode-viewer/");
    let api = path == "/api" || path.starts_with("/api/");
    let mut response = if api {
        if let Ok(value) = peer.ip().to_string().parse() {
            req.headers_mut().insert("x-layercove-peer-ip", value);
        }
        run_api(&web, req)
            .await
            .unwrap_or_else(IntoResponse::into_response)
    } else if matches!(*req.method(), Method::GET | Method::HEAD) {
        static_file(&web, req, &path, viewer)
            .await
            .unwrap_or_else(IntoResponse::into_response)
    } else {
        StatusCode::NOT_FOUND.into_response()
    };
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    if web.ancestors.is_empty() {
        headers.insert(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("SAMEORIGIN"),
        );
    }
    if api {
        headers
            .entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
    }
    if headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"text/html"))
    {
        let scripts = if viewer {
            "'unsafe-eval'".to_owned()
        } else {
            format!("'nonce-{}'", hex::encode(rand::random::<[u8; 16]>()))
        };
        let ancestors = if !web.ancestors.is_empty() {
            format!("'self' {}", web.ancestors)
        } else if viewer {
            "'self'".into()
        } else {
            "'none'".into()
        };
        let policy = format!(
            "default-src 'self'; script-src 'self' {scripts}; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self' ws: wss:; font-src 'self' data:; object-src 'none'; base-uri 'self'; worker-src 'self' blob:; frame-src 'self' http: https:; frame-ancestors {ancestors};"
        );
        if let Ok(value) = policy.parse() {
            headers.insert(header::CONTENT_SECURITY_POLICY, value);
        }
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache, must-revalidate"),
        );
    }
    if path == "/sw.js" {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache, no-store, must-revalidate"),
        );
    }
    if path == "/manifest.json" {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/manifest+json"),
        );
    }
    response
}

async fn run_api(web: &Web, mut request: Request) -> ApiResult<Response> {
    let Web { app, api, .. } = web;
    if !request.uri().path().starts_with("/api/v1/") {
        return Err(ApiError::not_found("Route not found"));
    }
    if request.uri().path().ends_with('/') {
        let path = request.uri().path().trim_end_matches('/').to_owned();
        set_path(&mut request, &path)?;
    }
    request.extensions_mut().insert(app.clone());
    // Re-enter Laravel with the normalized URI. The generated WebSocket upgrade
    // and streaming response bodies remain intact.
    Ok(api
        .clone()
        .oneshot(request)
        .await
        .unwrap_or_else(|e| match e {}))
}

async fn static_file(
    web: &Web,
    mut request: Request,
    path: &str,
    viewer: bool,
) -> ApiResult<Response> {
    let reply = if viewer {
        set_path(&mut request, &path["/gcode-viewer".len()..])?;
        ServeDir::new(web.viewer.as_ref())
            .oneshot(request)
            .await
            .unwrap_or_else(|e| match e {})
            .into_response()
    } else if let Some(dir) = &web.shared_assets
        && let Some(file) = path
            .strip_prefix("/assets/")
            .filter(|name| assets::is_chunk(name))
    {
        // Prefer the local image. Only another build's hashed chunks need
        // shared storage, and a missing chunk must never return the SPA.
        let local = web.assets.join("assets").join(file);
        let source = if tokio::fs::try_exists(&local).await? {
            local
        } else {
            let shared = dir.join(file);
            if !tokio::fs::symlink_metadata(&shared)
                .await
                .is_ok_and(|m| m.is_file())
            {
                return Ok(StatusCode::NOT_FOUND.into_response());
            }
            shared
        };
        ServeFile::new(source)
            .oneshot(request)
            .await
            .unwrap_or_else(|e| match e {})
            .into_response()
    } else if path.starts_with("/assets/")
        || path.starts_with("/img/")
        || path.starts_with("/fonts/")
        || path.starts_with("/icons/")
        || path.rsplit('/').next().is_some_and(|p| p.contains('.'))
    {
        ServeDir::new(web.assets.as_ref())
            .oneshot(request)
            .await
            .unwrap_or_else(|e| match e {})
            .into_response()
    } else {
        let entry = if matches!(path, "/docs" | "/docs/") {
            "docs.html"
        } else {
            "index.html"
        };
        ServeFile::new(web.assets.join(entry))
            .oneshot(request)
            .await
            .unwrap_or_else(|e| match e {})
            .into_response()
    };
    Ok(reply)
}
