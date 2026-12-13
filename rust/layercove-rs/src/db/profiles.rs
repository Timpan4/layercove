use super::{ApiResult, Statement, schema::Kind};
use serde_json::json;

impl Statement {
    pub(crate) fn latest_profile_revisions(&mut self, profiles: &[i64]) -> ApiResult<()> {
        let ids = self.bind(Kind::Json, &json!(profiles))?;
        let source = if self.pg {
            format!("SELECT value::bigint FROM json_array_elements_text({ids})")
        } else {
            format!("SELECT value FROM json_each({ids})")
        };
        self.and_condition(&format!("id IN (SELECT MAX(id) FROM slicer_profile_revisions WHERE profile_id IN ({source}) GROUP BY profile_id)"));
        Ok(())
    }
}

impl super::Db {
    /// PostgreSQL serializes only refreshes for this owner during the exchange.
    /// SQLite's BEGIN IMMEDIATE is the cross-process writer reservation.
    pub(crate) async fn orca_refresh(&self, owner: Option<i64>) -> ApiResult<super::Tx> {
        let Self::Postgres(pool) = self else {
            return self.begin().await;
        };
        let mut tx = pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('layercove:orca:' || $1::text,0))",
        )
        .bind(owner.unwrap_or_default().to_string())
        .execute(&mut *tx)
        .await?;
        Ok(super::Tx::Postgres(tx))
    }
}
impl super::Tx {
    pub(crate) async fn lock_refresh_write(&mut self) -> ApiResult<()> {
        // Join the ordinary writer protocol before comparing against logout or re-login.
        if let Self::Postgres(tx) = self {
            sqlx::query("SELECT pg_advisory_xact_lock(1281573718,1)")
                .execute(&mut **tx)
                .await?;
        }
        Ok(())
    }
}
