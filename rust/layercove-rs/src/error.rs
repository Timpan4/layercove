//! One public error envelope across the API, including extraction and storage failures.
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(Debug, thiserror::Error)]
#[error("{status}: {detail}")]
pub struct ApiError {
    pub status: StatusCode,
    pub detail: String,
    body: Option<Value>,
}

impl ApiError {
    pub fn new(status: u16, detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            detail: detail.into(),
            body: None,
        }
    }

    pub fn structured(status: u16, detail: Value) -> Self {
        let message = detail["message"]
            .as_str()
            .or(detail.as_str())
            .unwrap_or("Request failed")
            .to_owned();
        Self {
            body: Some(detail),
            ..Self::new(status, message)
        }
    }

    pub fn coded(status: u16, code: &str, message: &str) -> Self {
        Self::structured(status, json!({"code":code,"message":message}))
    }

    pub fn bad(detail: impl Into<String>) -> Self {
        Self::new(400, detail)
    }
    pub fn unauthorized(detail: impl Into<String>) -> Self {
        Self::new(401, detail)
    }
    pub fn forbidden(detail: impl Into<String>) -> Self {
        Self::new(403, detail)
    }
    pub fn not_found(detail: impl Into<String>) -> Self {
        Self::new(404, detail)
    }
    pub fn conflict(detail: impl Into<String>) -> Self {
        Self::new(409, detail)
    }
    pub fn invalid(detail: impl Into<String>) -> Self {
        Self::new(422, detail)
    }
    pub fn internal(detail: impl Into<String>) -> Self {
        Self::new(500, detail)
    }
    pub fn unavailable(detail: impl Into<String>) -> Self {
        Self::new(503, detail)
    }
    pub fn into_detail(self) -> Value {
        self.body.unwrap_or(Value::String(self.detail))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"detail":self.into_detail()}))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        use sqlx::{Error, error::ErrorKind};
        match error {
            Error::RowNotFound => Self::not_found("Record not found"),
            Error::PoolTimedOut | Error::PoolClosed | Error::Io(_) => {
                Self::unavailable("Database unavailable")
            }
            Error::Database(e) => match e.kind() {
                ErrorKind::UniqueViolation => Self::conflict("Record already exists"),
                ErrorKind::ForeignKeyViolation => {
                    Self::conflict("Related record missing or still in use")
                }
                ErrorKind::CheckViolation | ErrorKind::NotNullViolation => {
                    Self::invalid("Invalid or missing field")
                }
                _ => {
                    tracing::error!(code=?e.code(),table=e.table(),constraint=e.constraint(),"Database operation failed");
                    Self::internal("Database operation failed")
                }
            },
            _ => {
                tracing::error!(kind=?std::mem::discriminant(&error), "Database access failed");
                Self::internal("Database access failed")
            }
        }
    }
}

impl From<std::io::Error> for ApiError {
    fn from(error: std::io::Error) -> Self {
        tracing::debug!(kind=?error.kind(), "I/O failed");
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::not_found("File not found"),
            std::io::ErrorKind::AlreadyExists => Self::conflict("File already exists"),
            _ => Self::internal("I/O operation failed"),
        }
    }
}
impl From<serde_json::Error> for ApiError {
    fn from(_: serde_json::Error) -> Self {
        Self::invalid("Invalid JSON")
    }
}
impl From<reqwest::Error> for ApiError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::new(504, "Upstream timed out")
        } else {
            Self::new(502, "Upstream request failed")
        }
    }
}
impl From<axum::extract::multipart::MultipartError> for ApiError {
    fn from(error: axum::extract::multipart::MultipartError) -> Self {
        Self::new(
            error.status().as_u16(),
            "Invalid multipart data or upload too large",
        )
    }
}
impl laravel::http::IntoResponse for ApiError {
    fn into_response(self) -> laravel::http::Response {
        laravel::http::Response::from_http(axum::response::IntoResponse::into_response(self))
    }
}
