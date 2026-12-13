//! Identifiers and column conversions come only from the compiled application schema.
//! The table order also defines the parent-before-child order for portable restores.
use crate::{ApiError, ApiResult};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Copy, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Text,
    Integer,
    Bigint,
    Numeric,
    Float,
    Boolean,
    Timestamp,
    Instant,
    Json,
    Bytes,
}

#[derive(Deserialize)]
pub(super) struct Table {
    pub name: &'static str,
    pub columns: BTreeMap<&'static str, Kind>,
    pub defaults: Map<String, Value>,
    pub timestamps: Vec<&'static str>,
    pub sequence: Option<&'static str>,
}

pub(super) static SCHEMA: LazyLock<Vec<Table>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../migrations/schema.json"))
        .expect("compiled table descriptions")
});

impl Table {
    pub fn lookup(name: &str) -> ApiResult<&'static Table> {
        SCHEMA
            .iter()
            .find(|table| table.name == name)
            .ok_or_else(|| {
                tracing::error!(%name,"Unknown storage table");
                ApiError::internal("Unknown storage table")
            })
    }

    pub fn column(&self, name: &str) -> ApiResult<(&'static str, Kind)> {
        self.columns
            .get_key_value(name)
            .map(|(&key, &kind)| (key, kind))
            .ok_or_else(|| {
                tracing::warn!(table = self.name, column = name, "Unrecognized field");
                ApiError::invalid("Unrecognized field")
            })
    }

    pub fn apply_defaults(&self, fields: &mut Map<String, Value>) {
        for (k, v) in &self.defaults {
            fields.entry(k).or_insert_with(|| v.clone());
        }
        let time = crate::now();
        for k in &self.timestamps {
            fields
                .entry(*k)
                .or_insert_with(|| Value::String(time.clone()));
        }
    }
}
