use super::{Statement, Tx, schema::Kind};
use crate::{ApiError, ApiResult};
use serde_json::{Value, json};

// SQLite lower() only folds ASCII. Expand at most two short-term
// characters into literal alternatives, with no wildcard interpretation.
fn short_forms(word: &str) -> Vec<String> {
    let mut forms = vec![String::new()];
    for c in word.chars() {
        if !c.is_ascii()
            && let Some(upper) = c.to_uppercase().next()
            && upper != c
            && upper.to_lowercase().eq([c])
        {
            for i in 0..forms.len() {
                forms.push(format!("{}{upper}", forms[i]));
                forms[i].push(c);
            }
        } else {
            for form in &mut forms {
                form.push(c);
            }
        }
    }
    forms
}

impl Statement {
    pub(crate) fn archive_terms(&mut self, terms: &str) -> ApiResult<()> {
        if terms.contains('\0') {
            return Err(ApiError::invalid("Invalid search text"));
        }
        let mut phrases = Vec::new();
        let mut fallback = Vec::new();
        for word in terms.split_whitespace() {
            if !self.pg && word.chars().nth(2).is_some() {
                phrases.push(format!("\"{}\"", word.replace('"', "\"\"")));
            } else {
                fallback.push(word);
            }
        }
        if !phrases.is_empty() {
            let query = self.bind(Kind::Text, &json!(phrases.join(" AND ")))?;
            self.and_condition(&format!(
                "id IN (SELECT rowid FROM archive_fts WHERE archive_fts MATCH {query})"
            ));
        }
        if !fallback.is_empty() {
            // One JSON argument also keeps large multi-word queries below
            // SQLite's expression-depth and placeholder limits.
            let words = if self.pg {
                json!(fallback)
            } else {
                json!(fallback.into_iter().map(short_forms).collect::<Vec<_>>())
            };
            let words = self.bind(Kind::Json, &words)?;
            let content = "lower(coalesce(print_name,'') || ' ' || coalesce(filename,'') || ' ' || coalesce(tags,'') || ' ' || coalesce(notes,'') || ' ' || coalesce(designer,'') || ' ' || coalesce(filament_type,''))";
            let missing = if self.pg {
                format!(
                    "json_array_elements_text({words}) AS terms(word) WHERE strpos({content},word)=0"
                )
            } else {
                format!(
                    "json_each({words}) AS terms WHERE NOT EXISTS (SELECT 1 FROM json_each(terms.value) AS forms WHERE instr({content},forms.value)>0)"
                )
            };
            self.and_condition(&format!("NOT EXISTS (SELECT 1 FROM {missing})"));
        }
        Ok(())
    }

    pub(crate) fn archive_through(&mut self, time: &str) -> ApiResult<()> {
        let (_, kind) = self.table.column("created_at")?;
        let bound = self.bind(kind, &json!(time))?;
        self.and_condition(&if self.pg {
            format!("created_at <= {bound}")
        } else {
            format!("julianday(created_at) <= julianday({bound})")
        });
        Ok(())
    }
}

impl Tx {
    // Rank only hashes on the page, but include visible siblings outside
    // the requested date, status, project and search filters.
    pub(crate) async fn archive_duplicates(
        &mut self,
        visibility: &Value,
        printers: Option<&[i64]>,
        page: &[Value],
    ) -> ApiResult<Vec<Value>> {
        let hashes: Vec<_> = page
            .iter()
            .filter_map(|a| a["content_hash"].as_str().filter(|s| !s.is_empty()))
            .collect();
        if hashes.is_empty() {
            return Ok(vec![]);
        }
        let mut q = Statement::new(self, "print_archives")?;
        let date = if q.pg {
            "created_at"
        } else {
            "julianday(created_at)"
        };
        q.sql = String::from("SELECT id, count(*) OVER (PARTITION BY content_hash)-1 AS duplicate_count,
            row_number() OVER ranked-1 AS duplicate_sequence, first_value(id) OVER ranked AS original_archive_id
            FROM print_archives");
        q.filter(visibility)?;
        if let Some(ids) = printers {
            q.in_ids("printer_id", ids)?;
        }
        let hashes = q.bind(Kind::Json, &json!(hashes))?;
        let source = if q.pg {
            format!("json_array_elements_text({hashes})")
        } else {
            format!("json_each({hashes})")
        };
        q.and_condition(&format!("content_hash IN (SELECT value FROM {source})"));
        let projection = if q.pg {
            "row_to_json(d)::text"
        } else {
            "json_object('id',id,'duplicate_count',duplicate_count,'duplicate_sequence',duplicate_sequence,'original_archive_id',original_archive_id)"
        };
        q.sql = format!(
            "SELECT {projection} FROM ({} WINDOW ranked AS (PARTITION BY content_hash ORDER BY {date},id)) d WHERE duplicate_count>0",
            q.sql
        );
        let ids = page
            .iter()
            .filter_map(|r| r["id"].as_i64())
            .collect::<Vec<_>>();
        q.in_ids("id", &ids)?;
        q.rows(self).await
    }

    pub(crate) async fn archive_artifact_paths(
        &mut self,
        directory_name: &str,
    ) -> ApiResult<Vec<String>> {
        // Imported paths may be relative, absolute or rooted at /app/data.
        // Narrow by component here and check normalized paths in the caller.
        let sources = "SELECT file_path AS path FROM print_archives WHERE deleted_at IS NULL
            UNION ALL SELECT thumbnail_path FROM print_archives WHERE deleted_at IS NULL
            UNION ALL SELECT timelapse_path FROM print_archives WHERE deleted_at IS NULL
            UNION ALL SELECT source_3mf_path FROM print_archives WHERE deleted_at IS NULL
            UNION ALL SELECT f3d_path FROM print_archives WHERE deleted_at IS NULL
            UNION ALL SELECT 'archive/no_source/' || id FROM print_archives WHERE deleted_at IS NULL AND file_path=''
            UNION ALL SELECT thumbnail_path FROM print_log_entries
            UNION ALL SELECT file_path FROM library_files
            UNION ALL SELECT thumbnail_path FROM library_files
            UNION ALL SELECT file_path FROM pending_uploads";
        Ok(match self {
            Tx::Sqlite(c) => {
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                    "SELECT path FROM ({sources}) p WHERE instr(path,?)>0"
                )))
                .bind(directory_name)
                .fetch_all(&mut **c)
                .await?
            }
            Tx::Postgres(c) => {
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                    "SELECT path FROM ({sources}) p WHERE strpos(path,$1)>0"
                )))
                .bind(directory_name)
                .fetch_all(&mut **c)
                .await?
            }
        })
    }
}
