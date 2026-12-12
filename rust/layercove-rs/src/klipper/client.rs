//! Credentials, origin validation and bounded requests shared by HTTP and WebSocket.
use std::time::Duration;

use reqwest::{
    Method, RequestBuilder, Response, StatusCode,
    header::{HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use url::Url;

use crate::{ApiError, ApiResult, App, network};

pub(super) const TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const TRANSFER_TIMEOUT: Duration = Duration::from_secs(4 * 60 * 60);
const JSON_LIMIT: usize = 64 * 1024;

pub(super) struct Client {
    origin: Url,
    websocket: Url,
    headers: HeaderMap,
    verify_tls: bool,
}

fn invalid_config() -> ApiError {
    ApiError::coded(
        400,
        "invalid_configuration",
        "Moonraker configuration is invalid.",
    )
}

pub(super) fn invalid_response() -> ApiError {
    ApiError::coded(
        502,
        "invalid_response",
        "Moonraker returned an invalid response.",
    )
}

pub(super) fn timed_out() -> ApiError {
    ApiError::coded(502, "timeout", "Moonraker did not respond before timeout.")
}

pub(super) fn unavailable() -> ApiError {
    ApiError::coded(502, "unavailable", "Could not connect to Moonraker.")
}

pub(super) fn transport(error: reqwest::Error) -> ApiError {
    if error.is_timeout() {
        timed_out()
    } else {
        unavailable()
    }
}

pub(super) async fn config(app: &App, id: i64) -> ApiResult<Value> {
    app.db
        .one("moonraker_printer_configs", json!({"printer_id":id}))
        .await?
        .ok_or_else(invalid_config)
}

fn parse_url(input: &Value) -> ApiResult<Url> {
    let raw = input.as_str().ok_or_else(invalid_config)?;
    let url = Url::parse(raw).map_err(|_| invalid_config())?;
    if raw.contains('\\')
        || raw.chars().any(char::is_control)
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
    {
        return Err(invalid_config());
    }
    Ok(url)
}

impl Client {
    pub(super) fn new(app: &App, config: &Value) -> ApiResult<Self> {
        let origin = parse_url(&config["base_url"])?;
        if !matches!(origin.scheme(), "http" | "https") || origin.path() != "/" {
            return Err(invalid_config());
        }
        let mut websocket = origin.clone();
        if !config["websocket_url_override"].is_null() {
            websocket = parse_url(&config["websocket_url_override"])?;
            if !matches!(websocket.scheme(), "ws" | "wss")
                || websocket.host() != origin.host()
                || websocket.port_or_known_default() != origin.port_or_known_default()
                || (origin.scheme() == "https" && websocket.scheme() != "wss")
            {
                return Err(invalid_config());
            }
            // Upgrade a pinned HTTP connection so WebSocket and HTTP share TLS policy.
            let scheme = if websocket.scheme() == "wss" {
                "https"
            } else {
                "http"
            };
            websocket.set_scheme(scheme).map_err(|_| invalid_config())?;
        }
        if websocket.path() == "/" {
            websocket.set_path("/websocket");
        }
        let mut headers = HeaderMap::new();
        for (field, header) in [("api_key", "x-api-key"), ("authorization", "authorization")] {
            let ciphertext = &config[format!("{field}_ciphertext")];
            let credential = if !ciphertext.is_null() {
                app.decrypt(ciphertext.as_str().ok_or_else(invalid_config)?)
                    .map_err(|_| invalid_config())?
            } else if let Some(value) = config[field].as_str() {
                value.to_owned()
            } else {
                continue;
            };
            if !headers.is_empty() || credential.is_empty() {
                return Err(invalid_config());
            }
            let mut value = HeaderValue::from_str(&credential).map_err(|_| invalid_config())?;
            value.set_sensitive(true);
            headers.insert(header, value);
        }
        Ok(Self {
            origin,
            websocket,
            headers,
            verify_tls: config["tls_verify"] != false,
        })
    }

    async fn pinned(&self, method: Method, url: Url) -> ApiResult<RequestBuilder> {
        let client = tokio::time::timeout(TIMEOUT, network::client(&url, self.verify_tls))
            .await
            .map_err(|_| timed_out())??;
        Ok(client
            .request(method, url)
            .headers(self.headers.clone())
            .timeout(TIMEOUT))
    }

    pub(super) async fn upgrade(&self) -> ApiResult<RequestBuilder> {
        self.pinned(Method::GET, self.websocket.clone()).await
    }

    pub(super) async fn request(
        &self,
        method: Method,
        path: &'static str,
    ) -> ApiResult<RequestBuilder> {
        let mut url = self.origin.clone();
        url.set_path(path);
        self.pinned(method, url).await
    }

    pub(super) async fn file_request(
        &self,
        method: Method,
        relative: &str,
    ) -> ApiResult<RequestBuilder> {
        let mut url = self.origin.clone();
        url.path_segments_mut()
            .map_err(|_| invalid_config())?
            .extend(["server", "files", "gcodes"])
            .extend(relative.split('/'));
        self.pinned(method, url).await
    }
}

pub(super) fn checked(response: Response) -> ApiResult<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let error = match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ApiError::coded(
            502,
            "authentication_failed",
            "Moonraker rejected configured credentials.",
        ),
        _ if status.is_redirection() => ApiError::coded(
            502,
            "redirect_blocked",
            "Moonraker redirects are blocked. Configure the final printer origin.",
        ),
        _ => ApiError::coded(
            if matches!(status.as_u16(), 404 | 409) {
                status.as_u16()
            } else {
                502
            },
            "http_status",
            &format!("Moonraker returned HTTP {}.", status.as_u16()),
        ),
    };
    Err(error)
}

pub(super) async fn json_response(response: Response) -> ApiResult<Value> {
    let mut response = checked(response)?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if chunk.len() > JSON_LIMIT - body.len() {
            return Err(ApiError::coded(
                502,
                "response_too_large",
                "Moonraker response exceeded size limit.",
            ));
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| invalid_response())
}

pub(super) async fn send(request: RequestBuilder) -> ApiResult<Value> {
    json_response(request.send().await.map_err(transport)?).await
}
