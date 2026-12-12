//! Run visibility and live queue state must be applied before pagination.
//! All interpolated SQL is compiled here or produced by Statement::bind.
use super::{Statement, Tx, schema::Kind};
use crate::ApiResult;
use serde_json::{Value, json};

// Mirror hydrate's rules for copies still following their queue entry.
// Terminal runs need no lookups, including when old queue items have expired.
const LIVE_STATUS: &str = "
CASE WHEN pipeline_runs.status IN ('completed','cancelled','failed','partial_failure')
 THEN pipeline_runs.status ELSE (
 SELECT CASE
  WHEN count(*)=0 THEN pipeline_runs.status
  WHEN count(*) FILTER (WHERE state NOT IN ('completed','cancelled','failed','partial_failure'))>0 THEN
    CASE WHEN pipeline_runs.status='dispatching' AND
        count(*) FILTER (WHERE state IN ('printing','completed','cancelled','failed','partial_failure'))>0
      THEN 'in_progress' ELSE pipeline_runs.status END
  WHEN count(*) FILTER (WHERE state='completed')=count(*) THEN 'completed'
  WHEN count(*) FILTER (WHERE state='cancelled')=count(*) THEN 'cancelled'
  WHEN count(*) FILTER (WHERE state='completed')>0 THEN 'partial_failure'
  ELSE 'failed' END
 FROM (
  SELECT CASE
    WHEN j.status IN ('completed','cancelled','failed','partial_failure') THEN j.status
    WHEN q.id IS NULL AND (j.dispatched_at IS NOT NULL OR j.queue_entry_id IS NOT NULL) THEN 'cancelled'
    WHEN q.id IS NULL THEN j.status
    WHEN q.status IN ('completed','printing') THEN q.status
    WHEN q.status IN ('aborted','failed') THEN 'failed'
    WHEN q.status IN ('cancelled','skipped') THEN 'cancelled'
    ELSE 'queued' END AS state
  FROM pipeline_jobs j LEFT JOIN print_queue q ON q.id=j.queue_entry_id
  WHERE j.pipeline_run_id=pipeline_runs.id
 ) copies
) END";

fn ids(q: &mut Statement, values: &[i64]) -> ApiResult<String> {
    let arg = q.bind(Kind::Json, &json!(values))?;
    Ok(if q.pg {
        format!("SELECT value::bigint FROM json_array_elements_text({arg})")
    } else {
        format!("SELECT value FROM json_each({arg})")
    })
}

fn scope(q: &mut Statement, printers: Option<&[i64]>) -> ApiResult<()> {
    let Some(printers) = printers else {
        return Ok(());
    };
    let targets = ids(q, printers)?;
    let copies = ids(q, printers)?;
    q.and_condition(&format!(
        "(target_printer_id IS NULL OR target_printer_id IN ({targets}))
       AND EXISTS (SELECT 1 FROM pipeline_jobs j WHERE j.pipeline_run_id=pipeline_runs.id)
       AND NOT EXISTS (
         SELECT 1 FROM pipeline_jobs j LEFT JOIN print_queue q ON q.id=j.queue_entry_id
         WHERE j.pipeline_run_id=pipeline_runs.id AND NOT COALESCE(
           (CASE WHEN j.status IN ('completed','cancelled','failed','partial_failure')
              THEN j.assigned_printer_id ELSE COALESCE(q.printer_id,j.assigned_printer_id) END)
           IN ({copies}), FALSE))"
    ));
    Ok(())
}

impl super::Db {
    // Count, page and batched lookups must see the same queue assignments.
    pub(crate) async fn pipeline_snapshot(&self) -> ApiResult<Tx> {
        let mut tx = self.read().await?;
        if let Tx::Postgres(conn) = &mut tx {
            sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .execute(&mut **conn)
                .await?;
        }
        Ok(tx)
    }
}

impl Tx {
    pub(crate) async fn latest_pipeline_runs(
        &mut self,
        pipelines: &[i64],
        printers: Option<&[i64]>,
    ) -> ApiResult<Vec<Value>> {
        let mut q = Statement::new(self, "pipeline_runs")?;
        q.sql = format!(
            "SELECT {} FROM pipeline_runs WHERE id IN (
          SELECT (SELECT id FROM pipeline_runs",
            q.projection()
        );
        q.and_condition("pipeline_id=slicer_pipelines.id");
        scope(&mut q, printers)?;
        let selected = ids(&mut q, pipelines)?;
        q.sql.push_str(&format!(
            " ORDER BY id DESC LIMIT 1) FROM slicer_pipelines WHERE id IN ({selected}))"
        ));
        q.rows(self).await
    }

    pub(crate) async fn pipeline_page(
        &mut self,
        filters: &Value,
        printers: Option<&[i64]>,
        status: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> ApiResult<(i64, Vec<Value>)> {
        let query = |tx: &Self, count: bool| -> ApiResult<Statement> {
            let mut q = Statement::new(tx, "pipeline_runs")?;
            let projection = if count {
                "count(*)".to_owned()
            } else {
                q.projection()
            };
            q.sql = format!("SELECT {projection} FROM pipeline_runs");
            q.filter(filters)?;
            scope(&mut q, printers)?;
            if let Some(status) = status {
                let param = q.bind(Kind::Text, &json!(status))?;
                q.and_condition(&format!("({LIVE_STATUS})={param}"));
            }
            Ok(q)
        };
        let total = query(self, true)?.count(self).await?;
        let mut page = query(self, false)?;
        page.order("id", true)?;
        page.page(limit, offset);
        Ok((total, page.rows(self).await?))
    }
}
