-- Match the maximum sizes accepted by the file endpoints and SQLite.
ALTER TABLE library_files ALTER COLUMN file_size TYPE BIGINT;
ALTER TABLE print_archives ALTER COLUMN file_size TYPE BIGINT;
ALTER TABLE pending_uploads ALTER COLUMN file_size TYPE BIGINT;

CREATE INDEX IF NOT EXISTS ix_heater_time ON printer_sensor_history(printer_id, recorded_at);
CREATE INDEX IF NOT EXISTS ix_logs_time ON notification_logs(created_at, id);
CREATE INDEX IF NOT EXISTS ix_archives_page ON print_archives(deleted_at, created_at, id);
CREATE INDEX IF NOT EXISTS ix_spool_time ON spool_usage_history(spool_id, created_at, id);
CREATE INDEX IF NOT EXISTS ix_spool_time_all ON spool_usage_history(created_at, id);
