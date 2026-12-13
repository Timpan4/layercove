-- Original installations stored some boolean defaults as strings.
UPDATE virtual_printers
SET auto_dispatch = CASE WHEN auto_dispatch IN ('true',1) THEN 1 ELSE 0 END,
    queue_force_color_match = CASE WHEN queue_force_color_match IN ('true',1) THEN 1 ELSE 0 END,
    gcode_injection = CASE WHEN gcode_injection IN ('true',1) THEN 1 ELSE 0 END,
    tailscale_disabled = CASE WHEN tailscale_disabled IN ('true',1) THEN 1 ELSE 0 END
WHERE typeof(auto_dispatch) = 'text' OR typeof(queue_force_color_match) = 'text'
   OR typeof(gcode_injection) = 'text' OR typeof(tailscale_disabled) = 'text';

-- These are derived indexes. Their source rows remain in print_archives.
DROP TRIGGER IF EXISTS archive_fts_insert;
DROP TRIGGER IF EXISTS archive_fts_update;
DROP TRIGGER IF EXISTS archive_fts_delete;
DROP TABLE IF EXISTS archive_fts;
CREATE VIRTUAL TABLE archive_fts USING fts5(print_name, filename, tags, notes, designer, filament_type, content='print_archives', content_rowid='id', tokenize='trigram');
CREATE TRIGGER IF NOT EXISTS archive_fts_insert AFTER INSERT ON print_archives BEGIN INSERT INTO archive_fts(rowid, print_name, filename, tags, notes, designer, filament_type) VALUES (new.id, new.print_name, new.filename, new.tags, new.notes, new.designer, new.filament_type); END;
CREATE TRIGGER IF NOT EXISTS archive_fts_delete AFTER DELETE ON print_archives BEGIN INSERT INTO archive_fts(archive_fts, rowid, print_name, filename, tags, notes, designer, filament_type) VALUES ('delete', old.id, old.print_name, old.filename, old.tags, old.notes, old.designer, old.filament_type); END;
CREATE TRIGGER IF NOT EXISTS archive_fts_update AFTER UPDATE ON print_archives BEGIN INSERT INTO archive_fts(archive_fts, rowid, print_name, filename, tags, notes, designer, filament_type) VALUES ('delete', old.id, old.print_name, old.filename, old.tags, old.notes, old.designer, old.filament_type); INSERT INTO archive_fts(rowid, print_name, filename, tags, notes, designer, filament_type) VALUES (new.id, new.print_name, new.filename, new.tags, new.notes, new.designer, new.filament_type); END;
INSERT INTO archive_fts(archive_fts) VALUES('rebuild');

CREATE INDEX IF NOT EXISTS ix_slice_jobs_expiry_time ON slice_jobs(julianday(expires_at));
CREATE INDEX IF NOT EXISTS ix_heater_time ON printer_sensor_history(printer_id, julianday(recorded_at));
CREATE INDEX IF NOT EXISTS ix_ams_time ON ams_sensor_history(printer_id, julianday(recorded_at));
CREATE INDEX IF NOT EXISTS ix_archives_page ON print_archives(deleted_at, julianday(created_at), id);
CREATE INDEX IF NOT EXISTS ix_logs_time ON notification_logs(julianday(created_at), id);
CREATE INDEX IF NOT EXISTS ix_spool_time ON spool_usage_history(spool_id, julianday(created_at), id);
CREATE INDEX IF NOT EXISTS ix_spool_time_all ON spool_usage_history(julianday(created_at), id);
