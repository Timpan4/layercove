//! LayerCove. Laravel HTTP controllers and single-owner printer workers share
//! a relational database, file storage and application keys.
mod actor;
mod app;
mod db;
mod error;
mod http;
mod package;

pub mod archives;
pub mod auth;
pub mod backups;
pub mod bambu;
pub mod camera;
pub mod discovery;
pub mod events;
pub mod inventory;
pub mod klipper;
pub mod library;
pub mod mfa;
pub mod moonraker;
pub mod network;
pub mod notifications;
pub mod printers;
pub mod profiles;
pub mod projects;
pub mod queue;
pub mod settings;
pub mod slicer;
pub mod spools;
pub mod testing;
pub mod virtual_printers;
pub mod workers;

pub use actor::Actor;
pub use app::App;
pub use db::{Db, Tx};
pub use error::{ApiError, ApiResult};
pub use http::{application, immediate, router};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

use serde_json::Value;

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
}
pub fn fields(input: &Value, allowed: &[&str]) -> Value {
    Value::Object(
        allowed
            .iter()
            .filter_map(|&key| input.get(key).map(|v| (key.to_owned(), v.clone())))
            .collect(),
    )
}
pub fn required<'a>(input: &'a Value, key: &str) -> ApiResult<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::invalid(format!("{key} is required")))
}
pub fn id(row: &Value) -> ApiResult<i64> {
    row.get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| ApiError::internal("Missing record ID"))
}
