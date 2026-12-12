-- Store exactly what each pipeline selected at submission time. For runs
-- predating this release the pipeline is the only durable fallback.
ALTER TABLE pipeline_runs ADD COLUMN target_kind TEXT;
ALTER TABLE pipeline_runs ADD COLUMN target_printer_id INTEGER;
ALTER TABLE pipeline_runs ADD COLUMN target_model_class TEXT;
ALTER TABLE pipeline_runs ADD COLUMN fanout_strategy TEXT;
UPDATE pipeline_runs AS r SET
    target_kind = p.target_kind,
    target_printer_id = p.target_printer_id,
    target_model_class = p.target_model_class,
    fanout_strategy = p.fanout_strategy
FROM slicer_pipelines AS p WHERE p.id = r.pipeline_id;

CREATE INDEX IF NOT EXISTS ix_slice_jobs_claim ON slice_jobs(status, id);
CREATE INDEX IF NOT EXISTS ix_pipeline_runs_latest ON pipeline_runs(pipeline_id, id);
CREATE INDEX IF NOT EXISTS ix_pipeline_jobs_copies ON pipeline_jobs(pipeline_run_id, copy_index);
CREATE INDEX IF NOT EXISTS ix_archive_duplicates ON print_archives(content_hash, created_at, id);

-- Filament, process and printer profiles may legitimately share a name.
DROP INDEX IF EXISTS ix_orca_base_profiles_name;
CREATE UNIQUE INDEX IF NOT EXISTS ix_orca_base_profiles_kind_name ON orca_base_profiles(profile_type, name);
