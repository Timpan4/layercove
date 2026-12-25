//! Typed column conversion over the original LayerCove relational schema.
//! PostgreSQL and SQLite expose identical values to controllers. Multi-row writes
//! lock before reading so a second replica cannot act on a stale decision.
mod archives;
mod notifications;
mod pipelines;
mod profiles;
mod schema;
mod statement;
use crate::{ApiError, ApiResult};
use schema::SCHEMA;
use serde_json::{Map, Value, json};
use sqlx::{
    AssertSqlSafe, ConnectOptions, PgPool, Postgres, Sqlite, SqlitePool, Transaction,
    postgres::{PgConnectOptions, PgPoolOptions},
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use statement::Statement;
use std::{str::FromStr, time::Duration};

#[derive(Clone)]
pub enum Db {
    Sqlite(SqlitePool),
    Postgres(PgPool),
}

pub enum Tx {
    Sqlite(Transaction<'static, Sqlite>),
    Postgres(Transaction<'static, Postgres>),
}

fn object(value: Value) -> ApiResult<Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(ApiError::invalid("Expected an object")),
    }
}

impl Db {
    pub async fn connect(url: &str) -> ApiResult<Self> {
        let url = url
            .replacen("postgresql+asyncpg://", "postgresql://", 1)
            .replacen("sqlite+aiosqlite:///", "sqlite://", 1);
        let db = if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            let options = PgConnectOptions::from_str(&url)?.disable_statement_logging();
            let limit = std::env::var("DB_POOL_SIZE")
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(10);
            if limit == 0 {
                return Err(ApiError::bad("DB_POOL_SIZE must be positive"));
            }
            let pool = PgPoolOptions::new()
                .max_connections(limit)
                .acquire_timeout(Duration::from_secs(10))
                .after_connect(|c, _| {
                    Box::pin(async move {
                        sqlx::query("SET TIME ZONE 'UTC'").execute(c).await?;
                        Ok(())
                    })
                })
                .connect_with(options)
                .await?;
            Self::Postgres(pool)
        } else if url.starts_with("sqlite:") {
            let options = SqliteConnectOptions::from_str(&url)?
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal)
                .foreign_keys(true)
                .synchronous(SqliteSynchronous::Normal)
                .busy_timeout(Duration::from_secs(15))
                .disable_statement_logging();
            // SQLite can return SQLITE_BUSY without waiting for busy_timeout
            // when two new connections both try to switch the journal to WAL.
            // No migration or application writes have started at this point.
            let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
            let mut backoff = Duration::from_millis(10);
            let pool = loop {
                let result = SqlitePoolOptions::new()
                    .max_connections(if url.contains(":memory:") { 1 } else { 8 })
                    .connect_with(options.clone())
                    .await;
                match result {
                    Ok(pool) => break pool,
                    Err(sqlx::Error::Database(err))
                        if err
                            .code()
                            .as_deref()
                            .is_some_and(|s| s.parse::<u32>().is_ok_and(|n| n & 255 == 5))
                            && tokio::time::Instant::now() < deadline =>
                    {
                        tokio::time::sleep(backoff).await;
                        backoff = (backoff * 2).min(Duration::from_millis(500));
                    }
                    Err(err) => return Err(err.into()),
                }
            };
            Self::Sqlite(pool)
        } else {
            return Err(ApiError::bad(
                "Expected a PostgreSQL or SQLite DATABASE_URL",
            ));
        };
        db.migrate().await?;
        Ok(db)
    }

    async fn migrate(&self) -> ApiResult<()> {
        let mut tx = self.begin().await?;
        match &mut tx {
            Tx::Sqlite(c) => {
                sqlx::query(
                    "CREATE TABLE IF NOT EXISTS layercove_migrations (version INTEGER PRIMARY KEY)",
                )
                .execute(&mut **c)
                .await?;
                let version: Option<i64> =
                    sqlx::query_scalar("SELECT MAX(version) FROM layercove_migrations")
                        .fetch_one(&mut **c)
                        .await?;
                if version.is_none() {
                    sqlx::raw_sql(include_str!("../migrations/sqlite.sql"))
                        .execute(&mut **c)
                        .await?;
                    sqlx::query("INSERT INTO layercove_migrations VALUES(1)")
                        .execute(&mut **c)
                        .await?;
                }
                if version.unwrap_or(0) < 2 {
                    sqlx::raw_sql(include_str!("../migrations/002-sqlite.sql"))
                        .execute(&mut **c)
                        .await?;
                    sqlx::raw_sql(include_str!("../migrations/002-common.sql"))
                        .execute(&mut **c)
                        .await?;
                    sqlx::query("INSERT INTO layercove_migrations VALUES(2)")
                        .execute(&mut **c)
                        .await?;
                }
            }
            Tx::Postgres(c) => {
                sqlx::query(
                    "CREATE TABLE IF NOT EXISTS layercove_migrations (version INTEGER PRIMARY KEY)",
                )
                .execute(&mut **c)
                .await?;
                let version: Option<i32> =
                    sqlx::query_scalar("SELECT MAX(version) FROM layercove_migrations")
                        .fetch_one(&mut **c)
                        .await?;
                if version.is_none() {
                    sqlx::raw_sql(include_str!("../migrations/postgresql.sql"))
                        .execute(&mut **c)
                        .await?;
                    sqlx::query("INSERT INTO layercove_migrations VALUES(1)")
                        .execute(&mut **c)
                        .await?;
                }
                if version.unwrap_or(0) < 2 {
                    sqlx::raw_sql(include_str!("../migrations/002-postgresql.sql"))
                        .execute(&mut **c)
                        .await?;
                    sqlx::raw_sql(include_str!("../migrations/002-common.sql"))
                        .execute(&mut **c)
                        .await?;
                    sqlx::query("INSERT INTO layercove_migrations VALUES(2)")
                        .execute(&mut **c)
                        .await?;
                }
            }
        }
        tx.commit().await
    }
    pub fn tables(&self) -> Vec<&'static str> {
        SCHEMA.iter().map(|t| t.name).collect()
    }
    pub async fn ping(&self) -> ApiResult<()> {
        match self {
            Self::Postgres(pool) => {
                sqlx::query("SELECT 1").execute(pool).await?;
            }
            Self::Sqlite(pool) => {
                sqlx::query("SELECT 1").execute(pool).await?;
            }
        }
        Ok(())
    }
    pub async fn engine_info(&self) -> ApiResult<(String, String, u64)> {
        let (engine, version, size): (&str, String, i64) = match self {
            Self::Postgres(pool) => {
                let (version, size) =
                    sqlx::query_as("SELECT version(), pg_database_size(current_database())")
                        .fetch_one(pool)
                        .await?;
                ("postgresql", version, size)
            }
            Self::Sqlite(pool) => {
                let (version,size)=sqlx::query_as("SELECT 'SQLite ' || sqlite_version(), page_count*page_size FROM pragma_page_count,pragma_page_size").fetch_one(pool).await?;
                ("sqlite", version, size)
            }
        };
        Ok((
            engine.into(),
            version,
            size.try_into()
                .map_err(|_| ApiError::internal("Invalid database size"))?,
        ))
    }
    pub async fn rebuild_archive_index(&self) -> ApiResult<i64> {
        let mut tx = self.begin().await?;
        match &mut tx {
            Tx::Sqlite(c) => {
                sqlx::query("INSERT INTO archive_fts(archive_fts) VALUES('rebuild')")
                    .execute(&mut **c)
                    .await?;
            }
            Tx::Postgres(c) => {
                sqlx::query("REINDEX TABLE print_archives")
                    .execute(&mut **c)
                    .await?;
            }
        }
        let count = tx.count("print_archives", json!({})).await?;
        tx.commit().await?;
        Ok(count)
    }

    pub(crate) async fn read(&self) -> ApiResult<Tx> {
        Ok(match self {
            Self::Sqlite(p) => Tx::Sqlite(p.begin().await?),
            Self::Postgres(p) => Tx::Postgres(p.begin().await?),
        })
    }

    pub async fn begin(&self) -> ApiResult<Tx> {
        Ok(match self {
            Self::Sqlite(p) => Tx::Sqlite(p.begin_with("BEGIN IMMEDIATE").await?),
            Self::Postgres(p) => {
                let mut tx = p.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(1281573718,1)")
                    .execute(&mut *tx)
                    .await?;
                Tx::Postgres(tx)
            }
        })
    }

    pub async fn get(&self, table: &str, id: i64) -> ApiResult<Value> {
        self.read().await?.get(table, id).await
    }
    pub async fn list(&self, table: &str) -> ApiResult<Vec<Value>> {
        self.find(table, json!({})).await
    }
    pub async fn find(&self, table: &str, filters: Value) -> ApiResult<Vec<Value>> {
        self.read().await?.find(table, filters).await
    }
    /// Like `find`, but reads only the named columns. Use it for scans over
    /// whole tables, where decoding unused fields dominates the request.
    pub(crate) async fn pick(
        &self,
        table: &str,
        columns: &[&str],
        filters: Value,
    ) -> ApiResult<Vec<Value>> {
        let mut tx = self.read().await?;
        let q = tx.select_only(table, columns, &filters)?;
        q.rows(&mut tx).await
    }
    pub async fn one(&self, table: &str, filters: Value) -> ApiResult<Option<Value>> {
        self.read().await?.one(table, filters).await
    }
    pub async fn count(&self, table: &str, filters: Value) -> ApiResult<i64> {
        self.read().await?.count(table, filters).await
    }
    pub async fn setting(&self, key: &str) -> ApiResult<Option<String>> {
        self.read().await?.setting(key).await
    }
    pub async fn set_setting(&self, key: &str, value: &str) -> ApiResult<()> {
        let mut tx = self.begin().await?;
        tx.set_setting(key, value).await?;
        tx.commit().await
    }
    pub async fn insert(&self, table: &str, fields: Value) -> ApiResult<Value> {
        let mut tx = self.begin().await?;
        let row = tx.insert(table, fields).await?;
        tx.commit().await?;
        Ok(row)
    }
    pub async fn update(&self, table: &str, id: i64, changes: Value) -> ApiResult<Value> {
        let mut tx = self.begin().await?;
        let row = tx.update(table, id, changes).await?;
        tx.commit().await?;
        Ok(row)
    }
    pub async fn delete(&self, table: &str, id: i64) -> ApiResult<()> {
        let mut tx = self.begin().await?;
        tx.delete(table, id).await?;
        tx.commit().await
    }
    pub async fn update_where(
        &self,
        table: &str,
        filters: Value,
        changes: Value,
    ) -> ApiResult<u64> {
        let mut tx = self.begin().await?;
        let affected = tx.update_where(table, filters, changes).await?;
        tx.commit().await?;
        Ok(affected)
    }
    pub async fn delete_where(&self, table: &str, filters: Value) -> ApiResult<u64> {
        let mut tx = self.begin().await?;
        let affected = tx.delete_where(table, filters).await?;
        tx.commit().await?;
        Ok(affected)
    }
    pub async fn upsert(&self, table: &str, keys: Value, changes: Value) -> ApiResult<Value> {
        let mut tx = self.begin().await?;
        let row = tx.upsert(table, keys, changes).await?;
        tx.commit().await?;
        Ok(row)
    }
}
impl Tx {
    pub async fn commit(self) -> ApiResult<()> {
        match self {
            Self::Postgres(c) => c.commit().await?,
            Self::Sqlite(c) => c.commit().await?,
        }
        Ok(())
    }
    pub async fn rollback(self) -> ApiResult<()> {
        match self {
            Self::Postgres(c) => c.rollback().await?,
            Self::Sqlite(c) => c.rollback().await?,
        }
        Ok(())
    }
    pub async fn prepare_restore(&mut self) -> ApiResult<()> {
        match self {
            Self::Postgres(c) => {
                sqlx::query("SET CONSTRAINTS ALL DEFERRED")
                    .execute(&mut **c)
                    .await?;
            }
            Self::Sqlite(c) => {
                sqlx::query("PRAGMA defer_foreign_keys=ON")
                    .execute(&mut **c)
                    .await?;
            }
        }
        Ok(())
    }
    pub async fn finish_restore(&mut self) -> ApiResult<()> {
        match self {
            Self::Postgres(c) => {
                sqlx::query("SET CONSTRAINTS ALL IMMEDIATE")
                    .execute(&mut **c)
                    .await?;
                for table in SCHEMA.iter() {
                    let Some(seq) = table.sequence else { continue };
                    // setval() survives an aborted transaction. RESTART rolls
                    // back with the rows if installing the files later fails.
                    // Only compiled table and column names enter this block.
                    let sql = AssertSqlSafe(format!(
                        r#"DO $reset$
                        DECLARE
                            owner_seq regclass := pg_get_serial_sequence('"{name}"','{seq}');
                            next_id bigint;
                        BEGIN
                            IF owner_seq IS NOT NULL THEN
                                SELECT GREATEST(MAX("{seq}")::bigint,0)+1 INTO next_id FROM "{name}";
                                EXECUTE format('ALTER SEQUENCE %s RESTART WITH %s', owner_seq, next_id);
                            END IF;
                        END $reset$"#,
                        name = table.name
                    ));
                    sqlx::query(sql).execute(&mut **c).await?;
                }
            }
            Self::Sqlite(c) => {
                if sqlx::query("PRAGMA foreign_key_check")
                    .fetch_optional(&mut **c)
                    .await?
                    .is_some()
                {
                    return Err(ApiError::invalid("Restore contains broken references"));
                }
            }
        }
        Ok(())
    }
    pub async fn get(&mut self, table: &str, id: i64) -> ApiResult<Value> {
        self.one(table, json!({"id":id}))
            .await?
            .ok_or_else(|| ApiError::not_found("Record not found"))
    }
    pub async fn list(&mut self, table: &str) -> ApiResult<Vec<Value>> {
        self.find(table, json!({})).await
    }
    pub async fn find(&mut self, table: &str, filters: Value) -> ApiResult<Vec<Value>> {
        let q = self.select(table, &filters)?;
        q.rows(self).await
    }
    pub(crate) fn select(&self, table: &str, filters: &Value) -> ApiResult<Statement> {
        self.start(Statement::new(self, table)?, filters)
    }
    pub(crate) fn select_only(
        &self,
        table: &str,
        columns: &[&str],
        filters: &Value,
    ) -> ApiResult<Statement> {
        let mut q = Statement::new(self, table)?;
        q.only(columns)?;
        self.start(q, filters)
    }
    fn start(&self, mut q: Statement, filters: &Value) -> ApiResult<Statement> {
        q.sql = format!("SELECT {} FROM \"{}\"", q.projection(), q.table.name);
        q.filter(filters)?;
        Ok(q)
    }
    pub async fn one(&mut self, table: &str, filters: Value) -> ApiResult<Option<Value>> {
        let mut q = self.select(table, &filters)?;
        q.sql.push_str(" LIMIT 1");
        Ok(q.rows(self).await?.pop())
    }
    pub async fn count(&mut self, table: &str, filters: Value) -> ApiResult<i64> {
        let mut q = Statement::new(self, table)?;
        q.sql = format!("SELECT count(*) FROM \"{}\"", q.table.name);
        q.filter(&filters)?;
        q.count(self).await
    }
    pub async fn setting(&mut self, key: &str) -> ApiResult<Option<String>> {
        self.one("settings", json!({"key":key}))
            .await?
            .map(|row| {
                row["value"]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| ApiError::internal("Invalid stored setting"))
            })
            .transpose()
    }
    pub async fn set_setting(&mut self, key: &str, value: &str) -> ApiResult<()> {
        self.upsert("settings", json!({"key":key}), json!({"value":value}))
            .await?;
        Ok(())
    }
    pub async fn insert(&mut self, table: &str, fields: Value) -> ApiResult<Value> {
        let mut q = Statement::new(self, table)?;
        q.insert(&mut object(fields)?)?;
        q.rows(self)
            .await?
            .pop()
            .ok_or_else(|| ApiError::internal("Insert returned no row"))
    }
    pub async fn update(&mut self, table: &str, id: i64, changes: Value) -> ApiResult<Value> {
        self.update_one(table, &json!({"id":id}), changes).await
    }
    async fn update_one(
        &mut self,
        table: &str,
        filters: &Value,
        changes: Value,
    ) -> ApiResult<Value> {
        let mut q = Statement::new(self, table)?;
        let mut map = object(changes)?;
        if map.is_empty() {
            return self
                .one(table, filters.clone())
                .await?
                .ok_or_else(|| ApiError::not_found("Record not found"));
        }
        q.update(filters, &mut map)?;
        q.sql.push_str(" RETURNING ");
        q.sql.push_str(&q.projection());
        let mut rows = q.rows(self).await?;
        if rows.len() > 1 {
            return Err(ApiError::conflict("Ambiguous update"));
        }
        rows.pop()
            .ok_or_else(|| ApiError::not_found("Record not found"))
    }
    pub async fn update_where(
        &mut self,
        table: &str,
        filters: Value,
        changes: Value,
    ) -> ApiResult<u64> {
        let mut q = Statement::new(self, table)?;
        q.update(&filters, &mut object(changes)?)?;
        q.execute(self).await
    }
    pub async fn delete(&mut self, table: &str, id: i64) -> ApiResult<()> {
        if self.delete_where(table, json!({"id":id})).await? == 0 {
            return Err(ApiError::not_found("Record not found"));
        }
        Ok(())
    }
    pub(crate) async fn delete_before(
        &mut self,
        table: &str,
        filters: &Value,
        field: &str,
        time: &str,
    ) -> ApiResult<u64> {
        let mut q = Statement::new(self, table)?;
        q.sql = format!("DELETE FROM \"{}\"", q.table.name);
        q.filter(filters)?;
        q.before(field, time)?;
        q.execute(self).await
    }
    pub async fn delete_where(&mut self, table: &str, filters: Value) -> ApiResult<u64> {
        let mut q = Statement::new(self, table)?;
        q.sql = format!("DELETE FROM \"{}\"", q.table.name);
        q.filter(&filters)?;
        q.execute(self).await
    }
    pub async fn upsert(&mut self, table: &str, keys: Value, changes: Value) -> ApiResult<Value> {
        if keys.as_object().is_none_or(Map::is_empty) {
            return Err(ApiError::invalid("Missing upsert key"));
        }
        if self.one(table, keys.clone()).await?.is_some() {
            return self.update_one(table, &keys, changes).await;
        }
        let mut values = object(changes)?;
        values.extend(object(keys)?);
        self.insert(table, Value::Object(values)).await
    }
}
