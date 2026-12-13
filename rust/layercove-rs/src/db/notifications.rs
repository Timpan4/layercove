use super::{Statement, Tx};
use crate::ApiResult;
use serde_json::Value;

impl Tx {
    pub(crate) async fn notification_counts(
        &mut self,
        printers: Option<&[i64]>,
        cutoff: &str,
    ) -> ApiResult<Vec<Value>> {
        let mut query = Statement::new(self, "notification_logs")?;
        let projection = if query.pg {
            "json_build_object('provider_id',provider_id,'event_type',event_type,'total',count(*),'delivered',count(*) FILTER (WHERE success))::text"
        } else {
            "json_object('provider_id',provider_id,'event_type',event_type,'total',count(*),'delivered',count(*) FILTER (WHERE success))"
        };
        query.sql = format!("SELECT {projection} FROM notification_logs");
        query.at_or_after("created_at", cutoff)?;
        if let Some(ids) = printers {
            query.in_ids("printer_id", ids)?;
        }
        query.sql.push_str(" GROUP BY provider_id,event_type");
        query.rows(self).await
    }
}
