use super::{
    Tx,
    schema::{Kind, Table},
};
use crate::{ApiError, ApiResult};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Map, Value};
use sqlx::AssertSqlSafe;

enum Bind {
    Text(Option<String>),
    Bytes(Option<Vec<u8>>),
}

/// SQL text is built solely from compiled schema names and fixed templates.
/// Data, including JSON, is always a separate prepared statement argument.
pub(crate) struct Statement {
    pub sql: String,
    pub(super) table: &'static Table,
    /// Columns this statement reads and returns, all of them by default.
    columns: Vec<(&'static str, Kind)>,
    pub(super) pg: bool,
    params: Vec<Bind>,
    filtered: bool,
}

macro_rules! bind {
    ($query:expr,$params:expr) => {{
        let mut query = $query;
        for param in $params {
            query = match param {
                Bind::Text(value) => query.bind(value),
                Bind::Bytes(value) => query.bind(value),
            };
        }
        query
    }};
}

impl Statement {
    pub fn new(tx: &Tx, table: &str) -> ApiResult<Self> {
        let table = Table::lookup(table)?;
        Ok(Self {
            sql: String::new(),
            table,
            columns: table.columns.iter().map(|(&n, &k)| (n, k)).collect(),
            pg: matches!(tx, Tx::Postgres(_)),
            params: vec![],
            filtered: false,
        })
    }
    /// Read only these columns. Other fields are absent from the rows.
    pub(super) fn only(&mut self, names: &[&str]) -> ApiResult<()> {
        self.columns = names
            .iter()
            .map(|name| self.table.column(name))
            .collect::<ApiResult<_>>()?;
        self.columns.sort_by_key(|(name, _)| *name);
        self.columns.dedup_by_key(|(name, _)| *name);
        Ok(())
    }
    pub fn projection(&self) -> String {
        // Explicit projection avoids exposing extra fields from newer replicas.
        let mut columns = Vec::with_capacity(self.columns.len());
        for (name, kind) in &self.columns {
            let expr = if *kind == Kind::Bytes {
                if self.pg {
                    format!("encode(\"{name}\",'hex')")
                } else {
                    format!("CASE WHEN \"{name}\" IS NOT NULL THEN hex(\"{name}\") END")
                }
            } else {
                format!("\"{name}\"")
            };
            columns.push(if self.pg {
                format!("{expr} AS \"{name}\"")
            } else {
                format!("'{name}',{expr}")
            });
        }
        let columns = columns.join(",");
        if self.pg {
            format!("(SELECT row_to_json(r)::text FROM (SELECT {columns}) r)")
        } else {
            format!("json_object({columns})")
        }
    }
    pub(super) fn bind(&mut self, kind: Kind, value: &Value) -> ApiResult<String> {
        let index = self.params.len() + 1;
        let placeholder = if self.pg {
            format!("${index}")
        } else {
            "?".to_owned()
        };
        let invalid = || ApiError::invalid("Invalid field type");
        if kind == Kind::Bytes {
            let bytes = if value.is_null() {
                None
            } else {
                Some(
                    STANDARD
                        .decode(value.as_str().ok_or_else(invalid)?)
                        .map_err(|_| invalid())?,
                )
            };
            self.params.push(Bind::Bytes(bytes));
            return Ok(placeholder);
        }
        let encoded = if value.is_null() {
            None
        } else {
            Some(match kind {
                Kind::Json => serde_json::to_string(value)?,
                Kind::Boolean => match (value.as_bool(), value.as_i64(), value.as_str()) {
                    (Some(true), _, _) | (_, Some(1), _) | (_, _, Some("true" | "1")) => "1".into(),
                    (Some(false), _, _) | (_, Some(0), _) | (_, _, Some("false" | "0")) => {
                        "0".into()
                    }
                    _ => return Err(invalid()),
                },
                Kind::Integer | Kind::Bigint => value
                    .as_i64()
                    .or_else(|| value.as_str()?.parse().ok())
                    .ok_or_else(invalid)?
                    .to_string(),
                Kind::Numeric | Kind::Float => value
                    .as_f64()
                    .or_else(|| value.as_str()?.parse().ok())
                    .filter(|n| n.is_finite())
                    .ok_or_else(invalid)?
                    .to_string(),
                Kind::Text | Kind::Timestamp | Kind::Instant => {
                    value.as_str().ok_or_else(invalid)?.to_owned()
                }
                Kind::Bytes => unreachable!(),
            })
        };
        self.params.push(Bind::Text(encoded));
        if !self.pg {
            return Ok(placeholder);
        }
        let cast = match kind {
            Kind::Integer => "integer",
            Kind::Bigint => "bigint",
            Kind::Numeric => "numeric",
            Kind::Float => "double precision",
            Kind::Boolean => "boolean",
            Kind::Timestamp => "timestamp",
            Kind::Instant => "timestamptz",
            Kind::Json => "json",
            Kind::Text => "text",
            Kind::Bytes => unreachable!(),
        };
        Ok(format!("{placeholder}::text::{cast}"))
    }
    pub fn filter(&mut self, filters: &Value) -> ApiResult<()> {
        let map = filters
            .as_object()
            .ok_or_else(|| ApiError::invalid("Expected filter object"))?;
        let mut conditions = Vec::with_capacity(map.len());
        for (key, value) in map {
            let (name, kind) = self.table.column(key)?;
            if value.is_null() {
                conditions.push(format!("\"{name}\" IS NULL"));
            } else {
                let param = self.bind(kind, value)?;
                if self.pg && kind == Kind::Json {
                    conditions.push(format!("\"{name}\"::jsonb={param}::jsonb"));
                } else {
                    conditions.push(format!("\"{name}\"={param}"));
                }
            }
        }
        if !conditions.is_empty() {
            self.and_condition(&conditions.join(" AND "));
        }
        Ok(())
    }
    // Only these helpers construct predicates. Values stay in the bind list
    // and callers can select identifiers only from the compiled schema.
    pub(super) fn and_condition(&mut self, sql: &str) {
        self.sql
            .push_str(if self.filtered { " AND " } else { " WHERE " });
        self.sql.push_str(sql);
        self.filtered = true;
    }

    pub(crate) fn in_ids(&mut self, field: &str, ids: &[i64]) -> ApiResult<()> {
        let (name, kind) = self.table.column(field)?;
        if !matches!(kind, Kind::Integer | Kind::Bigint) {
            return Err(ApiError::internal("Expected an integer ID"));
        }
        if ids.is_empty() {
            self.and_condition("1=0");
            return Ok(());
        }
        let param = self.bind(Kind::Json, &serde_json::json!(ids))?;
        let source = if self.pg {
            format!("SELECT value::bigint FROM json_array_elements_text({param})")
        } else {
            format!("SELECT value FROM json_each({param})")
        };
        self.and_condition(&format!("\"{name}\" IN ({source})"));
        Ok(())
    }

    fn timestamp(&self, name: &str) -> String {
        // SQLite contains both legacy SQL datetimes and RFC3339 timestamps.
        if self.pg {
            format!("\"{name}\"")
        } else {
            format!("julianday(\"{name}\")")
        }
    }

    fn compare_time(&mut self, field: &str, op: &str, time: &str) -> ApiResult<()> {
        let (name, kind) = self.table.column(field)?;
        if !matches!(kind, Kind::Timestamp | Kind::Instant) {
            return Err(ApiError::internal("Expected a time column"));
        }
        let param = self.bind(kind, &Value::String(time.to_owned()))?;
        let bound = if self.pg {
            param
        } else {
            format!("julianday({param})")
        };
        self.and_condition(&format!("{} {op} {bound}", self.timestamp(name)));
        Ok(())
    }

    pub(crate) fn at_or_after(&mut self, field: &str, time: &str) -> ApiResult<()> {
        self.compare_time(field, ">=", time)
    }

    pub(crate) fn before(&mut self, field: &str, time: &str) -> ApiResult<()> {
        self.compare_time(field, "<", time)
    }

    pub(crate) fn order(&mut self, field: &str, descending: bool) -> ApiResult<()> {
        let (name, kind) = self.table.column(field)?;
        let expression = if matches!(kind, Kind::Timestamp | Kind::Instant) {
            self.timestamp(name)
        } else {
            format!("\"{name}\"")
        };
        let direction = if descending { "DESC" } else { "ASC" };
        self.sql
            .push_str(&format!(" ORDER BY {expression} {direction}"));
        if name != "id" && self.table.columns.contains_key("id") {
            self.sql.push_str(&format!(", \"id\" {direction}"));
        }
        Ok(())
    }

    pub(crate) fn page(&mut self, limit: usize, offset: usize) {
        self.sql.push_str(&format!(
            " LIMIT {} OFFSET {}",
            limit.min(i64::MAX as usize),
            offset.min(i64::MAX as usize)
        ));
    }

    pub fn insert(&mut self, values: &mut Map<String, Value>) -> ApiResult<()> {
        self.table.apply_defaults(values);
        let mut names = vec![];
        let mut placeholders = vec![];
        for (key, value) in values.iter() {
            let (name, kind) = self.table.column(key)?;
            names.push(format!("\"{name}\""));
            placeholders.push(self.bind(kind, value)?);
        }
        self.sql = format!("INSERT INTO \"{}\" ", self.table.name);
        if names.is_empty() {
            self.sql.push_str("DEFAULT VALUES");
        } else {
            self.sql.push_str(&format!(
                "({}) VALUES ({})",
                names.join(","),
                placeholders.join(",")
            ));
        }
        self.sql.push_str(" RETURNING ");
        self.sql.push_str(&self.projection());
        Ok(())
    }
    pub fn update(&mut self, filters: &Value, changes: &mut Map<String, Value>) -> ApiResult<()> {
        if self.table.columns.contains_key("updated_at") {
            changes
                .entry("updated_at")
                .or_insert_with(|| Value::String(crate::now()));
        }
        if changes.is_empty() {
            return Err(ApiError::invalid("No changes supplied"));
        }
        let mut assignments = Vec::with_capacity(changes.len());
        for (key, val) in changes.iter() {
            let (name, kind) = self.table.column(key)?;
            assignments.push(format!("\"{name}\"={}", self.bind(kind, val)?));
        }
        self.sql = format!(
            "UPDATE \"{}\" SET {}",
            self.table.name,
            assignments.join(",")
        );
        self.filter(filters)
    }
    pub async fn execute(self, tx: &mut Tx) -> ApiResult<u64> {
        let sql = AssertSqlSafe(self.sql);
        Ok(match tx {
            Tx::Sqlite(conn) => bind!(sqlx::query(sql), self.params)
                .execute(&mut **conn)
                .await?
                .rows_affected(),
            Tx::Postgres(conn) => bind!(sqlx::query(sql), self.params)
                .execute(&mut **conn)
                .await?
                .rows_affected(),
        })
    }
    pub async fn count(self, tx: &mut Tx) -> ApiResult<i64> {
        let sql = AssertSqlSafe(self.sql);
        Ok(match tx {
            Tx::Sqlite(conn) => {
                bind!(sqlx::query_scalar(sql), self.params)
                    .fetch_one(&mut **conn)
                    .await?
            }
            Tx::Postgres(conn) => {
                bind!(sqlx::query_scalar(sql), self.params)
                    .fetch_one(&mut **conn)
                    .await?
            }
        })
    }
    pub async fn rows(self, tx: &mut Tx) -> ApiResult<Vec<Value>> {
        let sql = AssertSqlSafe(self.sql);
        let rows: Vec<String> = match tx {
            Tx::Sqlite(conn) => {
                bind!(sqlx::query_scalar(sql), self.params)
                    .fetch_all(&mut **conn)
                    .await?
            }
            Tx::Postgres(conn) => {
                bind!(sqlx::query_scalar(sql), self.params)
                    .fetch_all(&mut **conn)
                    .await?
            }
        };
        rows.into_iter()
            .map(|line| {
                let mut row: Value = serde_json::from_str(&line)
                    .map_err(|_| ApiError::internal("Malformed database row"))?;
                for &(name, kind) in &self.columns {
                    let val = &mut row[name];
                    if val.is_null() {
                        continue;
                    }
                    match kind {
                        Kind::Boolean if !self.pg => {
                            *val = Value::Bool(
                                matches!(val.as_i64(), Some(1)) || val.as_str() == Some("true"),
                            )
                        }
                        Kind::Json if !self.pg && val.is_string() => {
                            *val = serde_json::from_str(val.as_str().unwrap_or_default())
                                .map_err(|_| ApiError::internal("Invalid stored JSON"))?
                        }
                        Kind::Timestamp | Kind::Instant => {
                            if let Some(text) = val.as_str() {
                                let mut iso = text.replacen(' ', "T", 1);
                                if !iso.ends_with('Z')
                                    && !iso.get(10..).unwrap_or_default().contains(['+', '-'])
                                {
                                    iso.push('Z');
                                }
                                *val = Value::String(iso);
                            }
                        }
                        Kind::Bytes => {
                            *val = Value::String(
                                STANDARD.encode(
                                    hex::decode(val.as_str().unwrap_or_default())
                                        .map_err(|_| ApiError::internal("Invalid binary data"))?,
                                ),
                            )
                        }
                        _ => {}
                    }
                }
                Ok(row)
            })
            .collect()
    }
}
