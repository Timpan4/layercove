-- Baseline for clean installs and upgrades from LayerCove 0.2.5.

CREATE TABLE IF NOT EXISTS ams_labels (
    id SERIAL NOT NULL,
    ams_serial_number VARCHAR(50) NOT NULL,
    ams_id INTEGER,
    label VARCHAR(100) NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_ams_label_serial UNIQUE (ams_serial_number)
);

CREATE TABLE IF NOT EXISTS app_events (
    id SERIAL NOT NULL,
    event JSON NOT NULL,
    notified BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS app_metadata (
    id SERIAL NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (key)
);

CREATE TABLE IF NOT EXISTS auth_ephemeral_tokens (
    id SERIAL NOT NULL,
    token VARCHAR(128) NOT NULL,
    token_type VARCHAR(20) NOT NULL,
    username VARCHAR(150),
    provider_id INTEGER,
    nonce VARCHAR(128),
    code_verifier VARCHAR(128),
    challenge_id VARCHAR(128),
    expires_at TIMESTAMP WITH TIME ZONE NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS auth_rate_limit_events (
    id SERIAL NOT NULL,
    username VARCHAR(150) NOT NULL,
    event_type VARCHAR(20) NOT NULL,
    occurred_at TIMESTAMP WITH TIME ZONE NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS bug_reports (
    id SERIAL NOT NULL,
    description TEXT NOT NULL,
    reporter_email VARCHAR(255),
    github_issue_number INTEGER,
    github_issue_url VARCHAR(500),
    status VARCHAR(20) NOT NULL,
    error_message TEXT,
    email_sent BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS color_catalog (
    id SERIAL NOT NULL,
    manufacturer VARCHAR(200) NOT NULL,
    color_name VARCHAR(200) NOT NULL,
    hex_color VARCHAR(9) NOT NULL,
    material VARCHAR(100),
    is_default BOOLEAN NOT NULL,
    extra_colors VARCHAR(255),
    effect_type VARCHAR(20),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS external_links (
    id SERIAL NOT NULL,
    name VARCHAR(50) NOT NULL,
    url VARCHAR(500) NOT NULL,
    icon VARCHAR(50) NOT NULL,
    custom_icon VARCHAR(255),
    open_in_new_tab BOOLEAN NOT NULL,
    sort_order INTEGER NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS filament_shopping_list (
    id SERIAL NOT NULL,
    material VARCHAR(50) NOT NULL,
    subtype VARCHAR(50),
    brand VARCHAR(100),
    color_name VARCHAR(100),
    quantity_spools INTEGER NOT NULL,
    note VARCHAR(500),
    status VARCHAR(20) NOT NULL,
    purchased_at TIMESTAMP WITHOUT TIME ZONE,
    added_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS filament_sku_settings (
    id SERIAL NOT NULL,
    material VARCHAR(50) NOT NULL,
    subtype VARCHAR(50),
    brand VARCHAR(100),
    color_name VARCHAR(100),
    lead_time_days INTEGER NOT NULL,
    safety_margin_value INTEGER NOT NULL,
    safety_margin_unit VARCHAR(10) NOT NULL,
    alerts_snoozed BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_filament_sku UNIQUE (material, subtype, brand, color_name)
);

CREATE TABLE IF NOT EXISTS filaments (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    type VARCHAR(50) NOT NULL,
    brand VARCHAR(100),
    color VARCHAR(50),
    color_hex VARCHAR(7),
    cost_per_kg FLOAT NOT NULL,
    spool_weight_g FLOAT NOT NULL,
    currency VARCHAR(3) NOT NULL,
    density FLOAT,
    print_temp_min INTEGER,
    print_temp_max INTEGER,
    bed_temp_min INTEGER,
    bed_temp_max INTEGER,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS github_backup_config (
    id SERIAL NOT NULL,
    repository_url VARCHAR(500) NOT NULL,
    access_token TEXT NOT NULL,
    branch VARCHAR(100) NOT NULL,
    provider VARCHAR(30) NOT NULL,
    allow_insecure_http BOOLEAN NOT NULL,
    schedule_enabled BOOLEAN NOT NULL,
    schedule_type VARCHAR(20) NOT NULL,
    schedule_cron VARCHAR(100),
    backup_kprofiles BOOLEAN NOT NULL,
    backup_cloud_profiles BOOLEAN NOT NULL,
    backup_settings BOOLEAN NOT NULL,
    backup_spools BOOLEAN NOT NULL,
    backup_archives BOOLEAN NOT NULL,
    enabled BOOLEAN NOT NULL,
    last_backup_at TIMESTAMP WITHOUT TIME ZONE,
    last_backup_status VARCHAR(20),
    last_backup_message TEXT,
    last_backup_commit_sha VARCHAR(40),
    next_scheduled_run TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS groups (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    description VARCHAR(500),
    permissions JSON NOT NULL,
    is_system BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS library_tags (
    id SERIAL NOT NULL,
    name VARCHAR(64) NOT NULL,
    name_key VARCHAR(64) NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS local_presets (
    id SERIAL NOT NULL,
    name VARCHAR(300) NOT NULL,
    preset_type VARCHAR(20) NOT NULL,
    source VARCHAR(50) NOT NULL,
    filament_type VARCHAR(50),
    filament_vendor VARCHAR(200),
    nozzle_temp_min INTEGER,
    nozzle_temp_max INTEGER,
    pressure_advance VARCHAR(50),
    default_filament_colour VARCHAR(50),
    filament_cost VARCHAR(50),
    filament_density VARCHAR(50),
    compatible_printers TEXT,
    setting TEXT NOT NULL,
    inherits VARCHAR(300),
    version VARCHAR(50),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS locations (
    id SERIAL NOT NULL,
    name VARCHAR(255) NOT NULL,
    name_key VARCHAR(255) NOT NULL,
    identifier VARCHAR(100),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (name)
);

CREATE TABLE IF NOT EXISTS maintenance_types (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    description TEXT,
    default_interval_hours FLOAT NOT NULL,
    interval_type VARCHAR(20) NOT NULL,
    icon VARCHAR(50),
    wiki_url VARCHAR(500),
    is_system BOOLEAN NOT NULL,
    is_deleted BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS network_sites (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    site_number INTEGER NOT NULL,
    ipv4_cidr VARCHAR(18) NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT ck_network_sites_site_number CHECK (site_number BETWEEN 1 AND 65535),
    UNIQUE (site_number)
);

CREATE TABLE IF NOT EXISTS notification_state (
    id SERIAL NOT NULL,
    key TEXT NOT NULL,
    value JSON NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (key)
);

CREATE TABLE IF NOT EXISTS notification_templates (
    id SERIAL NOT NULL,
    event_type VARCHAR(50) NOT NULL,
    name VARCHAR(100) NOT NULL,
    title_template TEXT NOT NULL,
    body_template TEXT NOT NULL,
    is_default BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (event_type)
);

CREATE TABLE IF NOT EXISTS orca_base_profiles (
    id SERIAL NOT NULL,
    name VARCHAR(300) NOT NULL,
    profile_type VARCHAR(20) NOT NULL,
    setting TEXT NOT NULL,
    fetched_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS projects (
    id SERIAL NOT NULL,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    color VARCHAR(20),
    status VARCHAR(20) NOT NULL,
    url VARCHAR(2048),
    cover_image_filename VARCHAR(255),
    target_count INTEGER,
    target_parts_count INTEGER,
    notes TEXT,
    attachments JSON,
    tags TEXT,
    due_date TIMESTAMP WITHOUT TIME ZONE,
    priority VARCHAR(20) NOT NULL,
    budget FLOAT,
    is_template BOOLEAN NOT NULL,
    template_source_id INTEGER,
    parent_id INTEGER,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(parent_id) REFERENCES projects (id)
);

CREATE TABLE IF NOT EXISTS settings (
    id SERIAL NOT NULL,
    key VARCHAR(100) NOT NULL,
    value TEXT NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS spool_catalog (
    id SERIAL NOT NULL,
    name VARCHAR(200) NOT NULL,
    weight INTEGER NOT NULL,
    is_default BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS spoolbuddy_devices (
    id SERIAL NOT NULL,
    device_id VARCHAR(50) NOT NULL,
    hostname VARCHAR(100) NOT NULL,
    ip_address VARCHAR(45) NOT NULL,
    firmware_version VARCHAR(20),
    has_nfc BOOLEAN NOT NULL,
    has_scale BOOLEAN NOT NULL,
    tare_offset INTEGER NOT NULL,
    calibration_factor FLOAT NOT NULL,
    nfc_reader_type VARCHAR(20),
    nfc_connection VARCHAR(20),
    backend_url VARCHAR(255),
    display_brightness INTEGER NOT NULL,
    display_blank_timeout INTEGER NOT NULL,
    has_backlight BOOLEAN NOT NULL,
    last_calibrated_at TIMESTAMP WITHOUT TIME ZONE,
    last_seen TIMESTAMP WITHOUT TIME ZONE,
    pending_command VARCHAR(50),
    pending_write_payload TEXT,
    update_status VARCHAR(20),
    update_message VARCHAR(255),
    pending_system_payload TEXT,
    nfc_ok BOOLEAN NOT NULL,
    scale_ok BOOLEAN NOT NULL,
    uptime_s INTEGER NOT NULL,
    system_stats TEXT,
    ssh_host_key TEXT,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS users (
    id SERIAL NOT NULL,
    username VARCHAR(100) NOT NULL,
    email VARCHAR(255),
    password_hash VARCHAR(255),
    role VARCHAR(20) NOT NULL,
    auth_source VARCHAR(20) NOT NULL,
    is_active BOOLEAN NOT NULL,
    ldap_applied_group_ids JSON,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    password_changed_at TIMESTAMP WITH TIME ZONE,
    cloud_token VARCHAR(500),
    cloud_email VARCHAR(255),
    cloud_region VARCHAR(10),
    orca_cloud_token VARCHAR(2000),
    orca_cloud_refresh_token VARCHAR(128),
    orca_cloud_expires_at TIMESTAMP WITHOUT TIME ZONE,
    orca_cloud_email VARCHAR(255),
    orca_cloud_user_id VARCHAR(64),
    orca_cloud_pending_verifier VARCHAR(64),
    orca_cloud_pending_state VARCHAR(32),
    orca_cloud_pending_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id)
);

CREATE TABLE IF NOT EXISTS api_keys (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    key_hash VARCHAR(255) NOT NULL,
    key_prefix VARCHAR(20) NOT NULL,
    user_id INTEGER,
    can_queue BOOLEAN NOT NULL,
    can_control_printer BOOLEAN NOT NULL,
    can_read_status BOOLEAN NOT NULL,
    can_manage_library BOOLEAN NOT NULL,
    can_manage_inventory BOOLEAN NOT NULL,
    can_manage_maintenance BOOLEAN NOT NULL,
    can_manage_archives BOOLEAN NOT NULL,
    can_manage_projects BOOLEAN NOT NULL,
    can_access_cloud BOOLEAN NOT NULL,
    can_update_energy_cost BOOLEAN NOT NULL,
    printer_ids JSON,
    enabled BOOLEAN NOT NULL,
    last_used TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    expires_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS github_backup_logs (
    id SERIAL NOT NULL,
    config_id INTEGER NOT NULL,
    started_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    completed_at TIMESTAMP WITHOUT TIME ZONE,
    status VARCHAR(20) NOT NULL,
    trigger VARCHAR(20) NOT NULL,
    commit_sha VARCHAR(40),
    files_changed INTEGER NOT NULL,
    error_message TEXT,
    PRIMARY KEY (id),
    FOREIGN KEY(config_id) REFERENCES github_backup_config (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS long_lived_tokens (
    id SERIAL NOT NULL,
    user_id INTEGER NOT NULL,
    name VARCHAR(100) NOT NULL,
    lookup_prefix VARCHAR(8) NOT NULL,
    secret_hash VARCHAR(255) NOT NULL,
    scope VARCHAR(32) NOT NULL,
    expires_at TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    last_used_at TIMESTAMP WITHOUT TIME ZONE,
    revoked_at TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS oidc_providers (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    issuer_url VARCHAR(500) NOT NULL,
    client_id VARCHAR(255) NOT NULL,
    client_secret VARCHAR(512) NOT NULL,
    scopes VARCHAR(500) NOT NULL,
    is_enabled BOOLEAN NOT NULL,
    auto_create_users BOOLEAN NOT NULL,
    auto_link_existing_accounts BOOLEAN NOT NULL,
    email_claim VARCHAR(64) NOT NULL,
    require_email_verified BOOLEAN NOT NULL,
    default_group_id INTEGER,
    icon_url TEXT,
    icon_data BYTEA,
    icon_content_type VARCHAR(20),
    icon_etag VARCHAR(64),
    is_autologin BOOLEAN DEFAULT '0' NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT ck_auto_link_requires_verified_email_claim CHECK (auto_link_existing_accounts = FALSE OR email_claim != 'email' OR require_email_verified = TRUE),
    CONSTRAINT ck_oidc_icon_triplet_co_null CHECK ((icon_data IS NULL) = (icon_content_type IS NULL) AND (icon_content_type IS NULL) = (icon_etag IS NULL)),
    UNIQUE (name),
    FOREIGN KEY(default_group_id) REFERENCES groups (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS printers (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    provider VARCHAR(20) DEFAULT 'bambu' NOT NULL,
    serial_number VARCHAR(50),
    ip_address VARCHAR(253),
    access_code TEXT,
    model VARCHAR(50),
    location VARCHAR(100),
    network_site_id INTEGER,
    network_site_lan_ip VARCHAR(15),
    nozzle_count INTEGER NOT NULL,
    is_active BOOLEAN NOT NULL,
    auto_archive BOOLEAN NOT NULL,
    print_hours_offset FLOAT NOT NULL,
    runtime_seconds INTEGER NOT NULL,
    last_runtime_update TIMESTAMP WITHOUT TIME ZONE,
    external_camera_url VARCHAR(500),
    external_camera_type VARCHAR(20),
    external_camera_enabled BOOLEAN NOT NULL,
    external_camera_snapshot_url VARCHAR(500),
    camera_rotation INTEGER NOT NULL,
    plate_detection_enabled BOOLEAN NOT NULL,
    plate_detection_roi_x FLOAT,
    plate_detection_roi_y FLOAT,
    plate_detection_roi_w FLOAT,
    plate_detection_roi_h FLOAT,
    awaiting_plate_clear BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT ck_printers_provider CHECK (provider IN ('bambu', 'moonraker')),
    UNIQUE (serial_number),
    FOREIGN KEY(network_site_id) REFERENCES network_sites (id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS slice_jobs (
    id SERIAL NOT NULL,
    owner_id INTEGER,
    source_kind VARCHAR(20) NOT NULL,
    source_id INTEGER NOT NULL,
    source_name TEXT NOT NULL,
    request_snapshot JSON,
    request_fingerprint VARCHAR(64),
    schema_hash VARCHAR(64),
    status VARCHAR(24) NOT NULL,
    progress JSON,
    sidecar_request_id VARCHAR(128),
    result JSON,
    result_artifact_kind VARCHAR(20),
    result_artifact_id INTEGER,
    error_status INTEGER,
    error_code VARCHAR(64),
    error_detail TEXT,
    created_at TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    started_at TIMESTAMP WITHOUT TIME ZONE,
    completed_at TIMESTAMP WITHOUT TIME ZONE,
    expires_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(owner_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_profile_accounts (
    id SERIAL NOT NULL,
    user_id INTEGER,
    source VARCHAR(32) NOT NULL,
    remote_account_id VARCHAR(255) NOT NULL,
    display_name VARCHAR(255),
    sharing_state VARCHAR(16) DEFAULT 'private' NOT NULL,
    consent_at TIMESTAMP WITHOUT TIME ZONE,
    sync_cursor TEXT,
    last_sync_at TIMESTAMP WITHOUT TIME ZONE,
    last_successful_sync_at TIMESTAMP WITHOUT TIME ZONE,
    last_sync_error TEXT,
    sync_frozen BOOLEAN DEFAULT false NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slicer_profile_accounts_source_remote UNIQUE (source, remote_account_id),
    CONSTRAINT ck_slicer_profile_accounts_source CHECK (source IN ('local', 'orca_cloud', 'cloud', 'standard')),
    CONSTRAINT ck_slicer_profile_accounts_sharing_state CHECK (sharing_state IN ('private', 'pending', 'shared')),
    CONSTRAINT ck_slicer_profile_accounts_shared_consent CHECK (sharing_state != 'shared' OR consent_at IS NOT NULL),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS sponsor_toast_state (
    id SERIAL NOT NULL,
    user_id INTEGER,
    last_shown_at TIMESTAMP WITHOUT TIME ZONE,
    milestones_seen TEXT NOT NULL,
    last_seen_version VARCHAR(50),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_sponsor_toast_state_user_id UNIQUE (user_id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS spool (
    id SERIAL NOT NULL,
    material VARCHAR(50) NOT NULL,
    subtype VARCHAR(50),
    color_name VARCHAR(100),
    rgba VARCHAR(8),
    extra_colors VARCHAR(255),
    effect_type VARCHAR(20),
    brand VARCHAR(100),
    label_weight INTEGER NOT NULL,
    core_weight INTEGER NOT NULL,
    core_weight_catalog_id INTEGER,
    weight_used FLOAT NOT NULL,
    weight_used_baseline FLOAT NOT NULL,
    weight_locked BOOLEAN NOT NULL,
    last_scale_weight INTEGER,
    last_weighed_at TIMESTAMP WITHOUT TIME ZONE,
    slicer_filament VARCHAR(50),
    slicer_filament_name VARCHAR(100),
    nozzle_temp_min INTEGER,
    nozzle_temp_max INTEGER,
    note VARCHAR(500),
    added_full BOOLEAN,
    category VARCHAR(50),
    low_stock_threshold_pct INTEGER,
    cost_per_kg FLOAT,
    storage_location VARCHAR(255),
    location_id INTEGER,
    last_used TIMESTAMP WITHOUT TIME ZONE,
    encode_time TIMESTAMP WITHOUT TIME ZONE,
    tag_uid VARCHAR(32),
    tray_uuid VARCHAR(32),
    data_origin VARCHAR(20),
    tag_type VARCHAR(20),
    archived_at TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(location_id) REFERENCES locations (id)
);

CREATE TABLE IF NOT EXISTS user_email_preferences (
    id SERIAL NOT NULL,
    user_id INTEGER NOT NULL,
    notify_print_start BOOLEAN NOT NULL,
    notify_print_complete BOOLEAN NOT NULL,
    notify_print_failed BOOLEAN NOT NULL,
    notify_print_stopped BOOLEAN NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS user_groups (
    user_id INTEGER NOT NULL,
    group_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, group_id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE,
    FOREIGN KEY(group_id) REFERENCES groups (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS user_otp_codes (
    id SERIAL NOT NULL,
    user_id INTEGER NOT NULL,
    code_hash VARCHAR(255) NOT NULL,
    attempts INTEGER NOT NULL,
    used BOOLEAN NOT NULL,
    expires_at TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS user_totp (
    id SERIAL NOT NULL,
    user_id INTEGER NOT NULL,
    secret VARCHAR(512) NOT NULL,
    is_enabled BOOLEAN NOT NULL,
    backup_codes_json TEXT,
    last_totp_counter BIGINT,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ams_sensor_history (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    ams_id INTEGER NOT NULL,
    humidity FLOAT,
    humidity_raw FLOAT,
    temperature FLOAT,
    recorded_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS device_commands (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    operation TEXT NOT NULL,
    payload JSON NOT NULL,
    status TEXT DEFAULT 'pending' NOT NULL,
    result JSON,
    error TEXT,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS kprofile_notes (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    setting_id VARCHAR(100) NOT NULL,
    note TEXT NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS moonraker_printer_configs (
    printer_id INTEGER NOT NULL,
    base_url VARCHAR(500) NOT NULL,
    websocket_url_override VARCHAR(500),
    api_key_ciphertext VARCHAR(1000),
    authorization_ciphertext VARCHAR(1000),
    tls_verify BOOLEAN DEFAULT true NOT NULL,
    spoolman_accounting_owner VARCHAR(20) DEFAULT 'moonraker' NOT NULL,
    spoolman_spool_id INTEGER,
    PRIMARY KEY (printer_id),
    CONSTRAINT ck_moonraker_single_auth_method CHECK (api_key_ciphertext IS NULL OR authorization_ciphertext IS NULL),
    CONSTRAINT ck_moonraker_spoolman_accounting_owner CHECK (spoolman_accounting_owner IN ('layercove', 'moonraker')),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS notification_providers (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    provider_type VARCHAR(50) NOT NULL,
    enabled BOOLEAN,
    config TEXT NOT NULL,
    on_print_start BOOLEAN,
    on_print_complete BOOLEAN,
    on_print_failed BOOLEAN,
    on_print_stopped BOOLEAN,
    on_print_progress BOOLEAN,
    on_print_missing_spool_assignment BOOLEAN,
    on_printer_offline BOOLEAN,
    on_printer_error BOOLEAN,
    on_ai_failure_detection BOOLEAN,
    on_filament_low BOOLEAN,
    on_maintenance_due BOOLEAN,
    on_ams_humidity_high BOOLEAN,
    on_ams_temperature_high BOOLEAN,
    on_ams_ht_humidity_high BOOLEAN,
    on_ams_ht_temperature_high BOOLEAN,
    on_plate_not_empty BOOLEAN,
    on_bed_cooled BOOLEAN,
    on_first_layer_complete BOOLEAN,
    on_stock_reorder_alert BOOLEAN,
    on_stock_break_alert BOOLEAN,
    on_queue_job_added BOOLEAN,
    on_queue_job_assigned BOOLEAN,
    on_queue_job_started BOOLEAN,
    on_queue_job_waiting BOOLEAN,
    on_queue_job_skipped BOOLEAN,
    on_queue_job_failed BOOLEAN,
    on_queue_completed BOOLEAN,
    quiet_hours_enabled BOOLEAN,
    quiet_hours_start VARCHAR(5),
    quiet_hours_end VARCHAR(5),
    daily_digest_enabled BOOLEAN,
    daily_digest_time VARCHAR(5),
    printer_id INTEGER,
    last_success TIMESTAMP WITHOUT TIME ZONE,
    last_error TEXT,
    last_error_at TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE,
    updated_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS print_archives (
    id SERIAL NOT NULL,
    printer_id INTEGER,
    project_id INTEGER,
    filename VARCHAR(255) NOT NULL,
    file_path VARCHAR(500) NOT NULL,
    file_size INTEGER NOT NULL,
    content_hash VARCHAR(64),
    thumbnail_path VARCHAR(500),
    timelapse_path VARCHAR(500),
    bambuddy_forced_timelapse BOOLEAN DEFAULT '0' NOT NULL,
    source_3mf_path VARCHAR(500),
    f3d_path VARCHAR(500),
    print_name VARCHAR(255),
    print_time_seconds INTEGER,
    filament_used_grams FLOAT,
    filament_type VARCHAR(50),
    filament_color VARCHAR(200),
    layer_height FLOAT,
    total_layers INTEGER,
    nozzle_diameter FLOAT,
    bed_temperature INTEGER,
    bed_type VARCHAR(64),
    nozzle_temperature INTEGER,
    sliced_for_model VARCHAR(50),
    status VARCHAR(20) NOT NULL,
    started_at TIMESTAMP WITHOUT TIME ZONE,
    completed_at TIMESTAMP WITHOUT TIME ZONE,
    subtask_id VARCHAR(64),
    extra_data JSON,
    makerworld_url VARCHAR(500),
    designer VARCHAR(255),
    external_url VARCHAR(500),
    is_favorite BOOLEAN NOT NULL,
    tags TEXT,
    notes TEXT,
    cost FLOAT,
    photos JSON,
    failure_reason VARCHAR(100),
    quantity INTEGER NOT NULL,
    energy_kwh FLOAT,
    energy_cost FLOAT,
    energy_start_kwh FLOAT,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    deleted_at TIMESTAMP WITHOUT TIME ZONE,
    created_by_id INTEGER,
    reprinted_by_id INTEGER,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id),
    FOREIGN KEY(project_id) REFERENCES projects (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by_id) REFERENCES users (id) ON DELETE SET NULL,
    FOREIGN KEY(reprinted_by_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS printer_cameras (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    source VARCHAR(20) NOT NULL,
    source_uid VARCHAR(100) NOT NULL,
    name VARCHAR(100) NOT NULL,
    location VARCHAR(100),
    service VARCHAR(50),
    stream_url VARCHAR(1000),
    snapshot_url VARCHAR(1000),
    camera_type VARCHAR(20) NOT NULL,
    source_enabled BOOLEAN NOT NULL,
    enabled BOOLEAN NOT NULL,
    is_primary BOOLEAN NOT NULL,
    rotation INTEGER NOT NULL,
    sort_order INTEGER NOT NULL,
    first_seen_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    last_seen_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    missing_since TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    CONSTRAINT uq_printer_camera_source_uid UNIQUE (printer_id, source, source_uid),
    CONSTRAINT ck_printer_camera_source CHECK (source IN ('moonraker', 'manual')),
    CONSTRAINT ck_printer_camera_type CHECK (camera_type IN ('mjpeg', 'rtsp', 'snapshot', 'unsupported')),
    CONSTRAINT ck_printer_camera_rotation CHECK (rotation IN (0, 90, 180, 270)),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS printer_maintenance (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    maintenance_type_id INTEGER NOT NULL,
    custom_interval_hours FLOAT,
    custom_interval_type VARCHAR(20),
    enabled BOOLEAN NOT NULL,
    last_performed_at TIMESTAMP WITHOUT TIME ZONE,
    last_performed_hours FLOAT NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE,
    FOREIGN KEY(maintenance_type_id) REFERENCES maintenance_types (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS printer_owners (
    printer_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    PRIMARY KEY (printer_id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE,
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS printer_sensor_history (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    sensor_kind VARCHAR(32) NOT NULL,
    value FLOAT,
    target FLOAT,
    recorded_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS printer_snapshots (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    status JSON NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (printer_id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS slicer_pipelines (
    id SERIAL NOT NULL,
    name VARCHAR(200) NOT NULL,
    description VARCHAR(1000),
    printer_preset_source VARCHAR(20) NOT NULL,
    printer_preset_id VARCHAR(200) NOT NULL,
    process_preset_source VARCHAR(20) NOT NULL,
    process_preset_id VARCHAR(200) NOT NULL,
    filament_presets_json TEXT NOT NULL,
    bed_type VARCHAR(64),
    target_kind VARCHAR(20) NOT NULL,
    target_printer_id INTEGER,
    target_model_class VARCHAR(20),
    fanout_strategy VARCHAR(20) NOT NULL,
    created_by INTEGER,
    is_deleted BOOLEAN DEFAULT '0' NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(target_printer_id) REFERENCES printers (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_profile_review_batches (
    id SERIAL NOT NULL,
    account_id INTEGER NOT NULL,
    status VARCHAR(16) DEFAULT 'pending' NOT NULL,
    sync_cursor_before TEXT,
    sync_cursor_after TEXT,
    summary JSON,
    reviewed_by_user_id INTEGER,
    reviewed_at TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT ck_slicer_profile_review_batches_status CHECK (status IN ('pending', 'approved', 'rejected', 'superseded')),
    FOREIGN KEY(account_id) REFERENCES slicer_profile_accounts (id) ON DELETE CASCADE,
    FOREIGN KEY(reviewed_by_user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_profiles (
    id SERIAL NOT NULL,
    account_id INTEGER NOT NULL,
    remote_profile_id VARCHAR(512) NOT NULL,
    profile_type VARCHAR(16) NOT NULL,
    display_name VARCHAR(512) NOT NULL,
    tombstoned_at TIMESTAMP WITHOUT TIME ZONE,
    stale_at TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slicer_profiles_stable_identity UNIQUE (account_id, remote_profile_id, profile_type),
    CONSTRAINT ck_slicer_profiles_profile_type CHECK (profile_type IN ('printer', 'process', 'filament')),
    FOREIGN KEY(account_id) REFERENCES slicer_profile_accounts (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS slot_preset_mappings (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    ams_id INTEGER NOT NULL,
    tray_id INTEGER NOT NULL,
    preset_id VARCHAR(100) NOT NULL,
    preset_name VARCHAR(200) NOT NULL,
    preset_source VARCHAR(20) NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slot_preset UNIQUE (printer_id, ams_id, tray_id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS smart_plugs (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    ip_address VARCHAR(45),
    plug_type VARCHAR(20) NOT NULL,
    ha_entity_id VARCHAR(100),
    ha_power_entity VARCHAR(100),
    ha_energy_today_entity VARCHAR(100),
    ha_energy_total_entity VARCHAR(100),
    mqtt_topic VARCHAR(200),
    mqtt_power_topic VARCHAR(200),
    mqtt_power_path VARCHAR(100),
    mqtt_power_multiplier FLOAT NOT NULL,
    mqtt_energy_topic VARCHAR(200),
    mqtt_energy_path VARCHAR(100),
    mqtt_energy_multiplier FLOAT NOT NULL,
    mqtt_state_topic VARCHAR(200),
    mqtt_state_path VARCHAR(100),
    mqtt_state_on_value VARCHAR(50),
    mqtt_multiplier FLOAT NOT NULL,
    rest_on_url VARCHAR(500),
    rest_on_body TEXT,
    rest_off_url VARCHAR(500),
    rest_off_body TEXT,
    rest_method VARCHAR(10),
    rest_headers TEXT,
    rest_status_url VARCHAR(500),
    rest_status_path VARCHAR(200),
    rest_status_on_value VARCHAR(50),
    rest_power_url VARCHAR(500),
    rest_power_path VARCHAR(200),
    rest_power_multiplier FLOAT DEFAULT '1.0' NOT NULL,
    rest_energy_url VARCHAR(500),
    rest_energy_path VARCHAR(200),
    rest_energy_multiplier FLOAT DEFAULT '1.0' NOT NULL,
    printer_id INTEGER,
    enabled BOOLEAN NOT NULL,
    auto_on BOOLEAN NOT NULL,
    auto_off BOOLEAN NOT NULL,
    auto_off_persistent BOOLEAN NOT NULL,
    off_delay_mode VARCHAR(20) NOT NULL,
    off_delay_minutes INTEGER NOT NULL,
    off_temp_threshold INTEGER NOT NULL,
    auto_off_after_drying BOOLEAN DEFAULT '0' NOT NULL,
    off_delay_after_drying_minutes INTEGER DEFAULT '10' NOT NULL,
    username VARCHAR(50),
    password VARCHAR(100),
    power_alert_enabled BOOLEAN NOT NULL,
    power_alert_high FLOAT,
    power_alert_low FLOAT,
    power_alert_last_triggered TIMESTAMP WITHOUT TIME ZONE,
    schedule_enabled BOOLEAN NOT NULL,
    schedule_on_time VARCHAR(5),
    schedule_off_time VARCHAR(5),
    show_in_switchbar BOOLEAN NOT NULL,
    show_on_printer_card BOOLEAN NOT NULL,
    last_state VARCHAR(10),
    last_checked TIMESTAMP WITHOUT TIME ZONE,
    auto_off_executed BOOLEAN NOT NULL,
    auto_off_pending BOOLEAN NOT NULL,
    auto_off_pending_since TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS spool_assignment (
    id SERIAL NOT NULL,
    spool_id INTEGER NOT NULL,
    printer_id INTEGER NOT NULL,
    ams_id INTEGER NOT NULL,
    tray_id INTEGER NOT NULL,
    fingerprint_color VARCHAR(8),
    fingerprint_type VARCHAR(50),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (printer_id, ams_id, tray_id),
    FOREIGN KEY(spool_id) REFERENCES spool (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS spool_k_profile (
    id SERIAL NOT NULL,
    spool_id INTEGER NOT NULL,
    printer_id INTEGER NOT NULL,
    extruder INTEGER NOT NULL,
    nozzle_diameter VARCHAR(10) NOT NULL,
    nozzle_type VARCHAR(50),
    k_value FLOAT NOT NULL,
    name VARCHAR(100),
    cali_idx INTEGER,
    setting_id VARCHAR(50),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(spool_id) REFERENCES spool (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS spoolman_k_profile (
    id SERIAL NOT NULL,
    spoolman_spool_id INTEGER NOT NULL,
    printer_id INTEGER NOT NULL,
    extruder INTEGER NOT NULL,
    nozzle_diameter VARCHAR(10) NOT NULL,
    nozzle_type VARCHAR(50),
    k_value FLOAT NOT NULL,
    name VARCHAR(100),
    cali_idx INTEGER,
    setting_id VARCHAR(50),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (spoolman_spool_id, printer_id, extruder, nozzle_diameter),
    CONSTRAINT ck_extruder_range CHECK (extruder >= 0 AND extruder <= 1),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS spoolman_slot_assignments (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    ams_id INTEGER NOT NULL,
    tray_id INTEGER NOT NULL,
    spoolman_spool_id INTEGER NOT NULL,
    assigned_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slot_assignment UNIQUE (printer_id, ams_id, tray_id),
    CONSTRAINT ck_ams_id_range CHECK ((ams_id >= 0 AND ams_id <= 7) OR (ams_id >= 128 AND ams_id <= 191) OR ams_id = 255),
    CONSTRAINT ck_tray_id_range CHECK (tray_id >= 0 AND tray_id <= 3),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS user_oidc_links (
    id SERIAL NOT NULL,
    user_id INTEGER NOT NULL,
    provider_id INTEGER NOT NULL,
    provider_user_id VARCHAR(500) NOT NULL,
    provider_email VARCHAR(255),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_oidc_link_provider_sub UNIQUE (provider_id, provider_user_id),
    CONSTRAINT uq_oidc_link_user_provider UNIQUE (user_id, provider_id),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE,
    FOREIGN KEY(provider_id) REFERENCES oidc_providers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS virtual_printers (
    id SERIAL NOT NULL,
    name VARCHAR(100) NOT NULL,
    enabled BOOLEAN NOT NULL,
    mode VARCHAR(20) NOT NULL,
    auto_dispatch BOOLEAN DEFAULT 'true' NOT NULL,
    queue_force_color_match BOOLEAN DEFAULT 'false' NOT NULL,
    gcode_injection BOOLEAN DEFAULT 'false' NOT NULL,
    model VARCHAR(50),
    access_code TEXT,
    target_printer_id INTEGER,
    bind_ip VARCHAR(45),
    remote_interface_ip VARCHAR(45),
    tailscale_disabled BOOLEAN DEFAULT 'true' NOT NULL,
    serial_suffix VARCHAR(9) NOT NULL,
    position INTEGER NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(target_printer_id) REFERENCES printers (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS active_print_spoolman (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    archive_id INTEGER NOT NULL,
    filament_usage JSON,
    ams_trays JSON NOT NULL,
    slot_to_tray JSON,
    layer_usage JSON,
    filament_properties JSON,
    tray_remain_start JSON,
    spoolman_spool_id INTEGER,
    provider VARCHAR NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_printer_archive UNIQUE (printer_id, archive_id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE,
    FOREIGN KEY(archive_id) REFERENCES print_archives (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS library_folders (
    id SERIAL NOT NULL,
    name VARCHAR(255) NOT NULL,
    parent_id INTEGER,
    is_external BOOLEAN NOT NULL,
    external_readonly BOOLEAN NOT NULL,
    external_show_hidden BOOLEAN NOT NULL,
    external_path VARCHAR(500),
    project_id INTEGER,
    archive_id INTEGER,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(parent_id) REFERENCES library_folders (id) ON DELETE CASCADE,
    FOREIGN KEY(project_id) REFERENCES projects (id) ON DELETE SET NULL,
    FOREIGN KEY(archive_id) REFERENCES print_archives (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS maintenance_history (
    id SERIAL NOT NULL,
    printer_maintenance_id INTEGER NOT NULL,
    performed_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    hours_at_maintenance FLOAT NOT NULL,
    notes TEXT,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_maintenance_id) REFERENCES printer_maintenance (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS notification_digest_queue (
    id SERIAL NOT NULL,
    provider_id INTEGER NOT NULL,
    event_type VARCHAR(50) NOT NULL,
    title VARCHAR(255) NOT NULL,
    message TEXT NOT NULL,
    printer_id INTEGER,
    printer_name VARCHAR(100),
    created_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(provider_id) REFERENCES notification_providers (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS notification_logs (
    id SERIAL NOT NULL,
    provider_id INTEGER NOT NULL,
    event_type VARCHAR(50) NOT NULL,
    title VARCHAR(255) NOT NULL,
    message TEXT NOT NULL,
    success BOOLEAN,
    error_message TEXT,
    printer_id INTEGER,
    printer_name VARCHAR(100),
    created_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(provider_id) REFERENCES notification_providers (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS pending_uploads (
    id SERIAL NOT NULL,
    filename VARCHAR(255) NOT NULL,
    file_path VARCHAR(500) NOT NULL,
    file_size INTEGER NOT NULL,
    metadata_print_name VARCHAR(255),
    source_ip VARCHAR(45),
    status VARCHAR(20) NOT NULL,
    tags TEXT,
    notes TEXT,
    project_id INTEGER,
    archived_id INTEGER,
    uploaded_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    archived_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(project_id) REFERENCES projects (id) ON DELETE SET NULL,
    FOREIGN KEY(archived_id) REFERENCES print_archives (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS print_log_entries (
    id SERIAL NOT NULL,
    archive_id INTEGER,
    print_name VARCHAR(255),
    printer_name VARCHAR(255),
    printer_id INTEGER,
    status VARCHAR(20) NOT NULL,
    started_at TIMESTAMP WITHOUT TIME ZONE,
    completed_at TIMESTAMP WITHOUT TIME ZONE,
    duration_seconds INTEGER,
    filament_type VARCHAR(50),
    filament_color VARCHAR(50),
    filament_used_grams FLOAT,
    cost FLOAT,
    energy_kwh FLOAT,
    energy_cost FLOAT,
    failure_reason VARCHAR(100),
    thumbnail_path VARCHAR(500),
    created_by_id INTEGER,
    created_by_username VARCHAR(100),
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(archive_id) REFERENCES print_archives (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS printer_slicer_bindings (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    profile_id INTEGER NOT NULL,
    expected_nozzle_diameter NUMERIC(4, 2) NOT NULL,
    tool_index INTEGER DEFAULT '0' NOT NULL,
    default_process_profile_id INTEGER,
    default_filament_profile_id INTEGER,
    enforcement_state VARCHAR(16) DEFAULT 'shadow' NOT NULL,
    confirmed_by_user_id INTEGER,
    confirmed_at TIMESTAMP WITHOUT TIME ZONE,
    is_active BOOLEAN DEFAULT true NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_printer_slicer_bindings_exact UNIQUE (printer_id, profile_id, expected_nozzle_diameter, tool_index),
    CONSTRAINT ck_printer_slicer_bindings_nozzle CHECK (expected_nozzle_diameter > 0),
    CONSTRAINT ck_printer_slicer_bindings_tool CHECK (tool_index >= 0),
    CONSTRAINT ck_printer_slicer_bindings_enforcement CHECK (enforcement_state IN ('shadow', 'enforced')),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE,
    FOREIGN KEY(profile_id) REFERENCES slicer_profiles (id) ON DELETE RESTRICT,
    FOREIGN KEY(default_process_profile_id) REFERENCES slicer_profiles (id) ON DELETE SET NULL,
    FOREIGN KEY(default_filament_profile_id) REFERENCES slicer_profiles (id) ON DELETE SET NULL,
    FOREIGN KEY(confirmed_by_user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS project_bom_items (
    id SERIAL NOT NULL,
    project_id INTEGER NOT NULL,
    name VARCHAR(255) NOT NULL,
    quantity_needed INTEGER NOT NULL,
    quantity_acquired INTEGER NOT NULL,
    unit_price FLOAT,
    sourcing_url VARCHAR(512),
    archive_id INTEGER,
    stl_filename VARCHAR(255),
    remarks TEXT,
    sort_order INTEGER NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(project_id) REFERENCES projects (id) ON DELETE CASCADE,
    FOREIGN KEY(archive_id) REFERENCES print_archives (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_compatibility_mappings (
    id SERIAL NOT NULL,
    profile_id INTEGER NOT NULL,
    printer_id INTEGER NOT NULL,
    created_by_user_id INTEGER,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slicer_compatibility_mappings_target UNIQUE (profile_id, printer_id),
    FOREIGN KEY(profile_id) REFERENCES slicer_profiles (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE,
    FOREIGN KEY(created_by_user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_profile_revisions (
    id SERIAL NOT NULL,
    profile_id INTEGER NOT NULL,
    review_batch_id INTEGER,
    remote_revision_id VARCHAR(512),
    created_by_user_id INTEGER,
    content_hash VARCHAR(128) NOT NULL,
    content JSON NOT NULL,
    resolved_metadata JSON,
    review_state VARCHAR(16) DEFAULT 'pending' NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slicer_profile_revisions_content UNIQUE (profile_id, content_hash),
    CONSTRAINT ck_slicer_profile_revisions_review_state CHECK (review_state IN ('pending', 'approved', 'rejected')),
    FOREIGN KEY(profile_id) REFERENCES slicer_profiles (id) ON DELETE CASCADE,
    FOREIGN KEY(review_batch_id) REFERENCES slicer_profile_review_batches (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by_user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS smart_plug_auto_off_timers (
    plug_id INTEGER NOT NULL,
    due_at TIMESTAMP WITH TIME ZONE NOT NULL,
    PRIMARY KEY (plug_id),
    FOREIGN KEY(plug_id) REFERENCES smart_plugs (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS smart_plug_energy_snapshots (
    id SERIAL NOT NULL,
    plug_id INTEGER NOT NULL,
    recorded_at TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    lifetime_kwh FLOAT NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(plug_id) REFERENCES smart_plugs (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS spool_usage_history (
    id SERIAL NOT NULL,
    spool_id INTEGER NOT NULL,
    printer_id INTEGER,
    print_name VARCHAR(500),
    archive_id INTEGER,
    weight_used FLOAT NOT NULL,
    percent_used INTEGER NOT NULL,
    status VARCHAR(20) NOT NULL,
    cost FLOAT,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(spool_id) REFERENCES spool (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE SET NULL,
    FOREIGN KEY(archive_id) REFERENCES print_archives (id)
);

CREATE TABLE IF NOT EXISTS virtual_printer_status (
    id SERIAL NOT NULL,
    virtual_printer_id INTEGER NOT NULL,
    status JSON NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    UNIQUE (virtual_printer_id),
    FOREIGN KEY(virtual_printer_id) REFERENCES virtual_printers (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS calibration_sessions (
    id SERIAL NOT NULL,
    owner_id INTEGER,
    printer_id INTEGER NOT NULL,
    filament_profile_id INTEGER NOT NULL,
    filament_revision_id INTEGER NOT NULL,
    nozzle_diameter NUMERIC(4, 2) NOT NULL,
    tool_index INTEGER NOT NULL,
    parameters JSON NOT NULL,
    setting_limits JSON NOT NULL,
    results JSON NOT NULL,
    runs JSON NOT NULL,
    prints JSON NOT NULL,
    saved_profile_id INTEGER,
    version INTEGER NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(owner_id) REFERENCES users (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE,
    FOREIGN KEY(filament_profile_id) REFERENCES slicer_profiles (id) ON DELETE RESTRICT,
    FOREIGN KEY(filament_revision_id) REFERENCES slicer_profile_revisions (id) ON DELETE RESTRICT,
    FOREIGN KEY(saved_profile_id) REFERENCES slicer_profiles (id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS library_files (
    id SERIAL NOT NULL,
    folder_id INTEGER,
    project_id INTEGER,
    is_external BOOLEAN NOT NULL,
    filename VARCHAR(255) NOT NULL,
    file_path VARCHAR(500) NOT NULL,
    file_type VARCHAR(10) NOT NULL,
    file_size INTEGER NOT NULL,
    file_hash VARCHAR(64),
    thumbnail_path VARCHAR(500),
    file_metadata JSON,
    print_count INTEGER NOT NULL,
    last_printed_at TIMESTAMP WITHOUT TIME ZONE,
    notes TEXT,
    source_type VARCHAR(32),
    source_url VARCHAR(512),
    created_by_id INTEGER,
    deleted_at TIMESTAMP WITHOUT TIME ZONE,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(folder_id) REFERENCES library_folders (id) ON DELETE CASCADE,
    FOREIGN KEY(project_id) REFERENCES projects (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_filament_rules (
    id SERIAL NOT NULL,
    scope VARCHAR(32) NOT NULL,
    external_source VARCHAR(64),
    external_identity VARCHAR(255),
    filament_profile_id INTEGER NOT NULL,
    binding_id INTEGER,
    printer_profile_id INTEGER,
    material_type VARCHAR(128),
    vendor VARCHAR(255),
    nozzle_diameter_min NUMERIC(4, 2),
    nozzle_diameter_max NUMERIC(4, 2),
    is_active BOOLEAN DEFAULT true NOT NULL,
    created_by_user_id INTEGER,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT ck_slicer_filament_rules_scope CHECK (scope IN ('exact_external', 'signature')),
    CONSTRAINT ck_slicer_filament_rules_nozzle_range CHECK (nozzle_diameter_min IS NULL OR nozzle_diameter_max IS NULL OR nozzle_diameter_min <= nozzle_diameter_max),
    FOREIGN KEY(filament_profile_id) REFERENCES slicer_profiles (id) ON DELETE CASCADE,
    FOREIGN KEY(binding_id) REFERENCES printer_slicer_bindings (id) ON DELETE CASCADE,
    FOREIGN KEY(printer_profile_id) REFERENCES slicer_profiles (id) ON DELETE CASCADE,
    FOREIGN KEY(created_by_user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_profile_activation_events (
    id SERIAL NOT NULL,
    profile_id INTEGER NOT NULL,
    revision_id INTEGER NOT NULL,
    action VARCHAR(16) NOT NULL,
    activated_by_user_id INTEGER,
    activated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT ck_slicer_profile_activation_events_action CHECK (action IN ('activate', 'rollback')),
    FOREIGN KEY(profile_id) REFERENCES slicer_profiles (id) ON DELETE CASCADE,
    FOREIGN KEY(revision_id) REFERENCES slicer_profile_revisions (id) ON DELETE RESTRICT,
    FOREIGN KEY(activated_by_user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_profile_activations (
    id SERIAL NOT NULL,
    profile_id INTEGER NOT NULL,
    revision_id INTEGER NOT NULL,
    activated_by_user_id INTEGER,
    activated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slicer_profile_activations_profile UNIQUE (profile_id),
    FOREIGN KEY(profile_id) REFERENCES slicer_profiles (id) ON DELETE CASCADE,
    FOREIGN KEY(revision_id) REFERENCES slicer_profile_revisions (id) ON DELETE RESTRICT,
    FOREIGN KEY(activated_by_user_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_profile_source_revisions (
    profile_id INTEGER NOT NULL,
    revision_id INTEGER NOT NULL,
    PRIMARY KEY (profile_id),
    FOREIGN KEY(profile_id) REFERENCES slicer_profiles (id) ON DELETE CASCADE,
    FOREIGN KEY(revision_id) REFERENCES slicer_profile_revisions (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS slicer_selection_evaluations (
    id SERIAL NOT NULL,
    printer_id INTEGER NOT NULL,
    binding_id INTEGER,
    readiness_state VARCHAR(32) NOT NULL,
    selected_revision_ids JSON NOT NULL,
    compatibility_evidence JSON NOT NULL,
    nozzle_evidence JSON NOT NULL,
    acknowledgement JSON,
    evaluated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT ck_slicer_selection_evaluations_readiness CHECK (readiness_state IN ('ready', 'acknowledgement_required', 'blocked')),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE RESTRICT,
    FOREIGN KEY(binding_id) REFERENCES printer_slicer_bindings (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS user_slicer_preferences (
    id SERIAL NOT NULL,
    user_id INTEGER NOT NULL,
    binding_id INTEGER NOT NULL,
    preference_key VARCHAR(64) NOT NULL,
    value JSON NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_user_slicer_preferences_key UNIQUE (user_id, binding_id, preference_key),
    FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE,
    FOREIGN KEY(binding_id) REFERENCES printer_slicer_bindings (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS library_file_tags (
    file_id INTEGER NOT NULL,
    tag_id INTEGER NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (file_id, tag_id),
    FOREIGN KEY(file_id) REFERENCES library_files (id) ON DELETE CASCADE,
    FOREIGN KEY(tag_id) REFERENCES library_tags (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS pipeline_runs (
    id SERIAL NOT NULL,
    pipeline_id INTEGER,
    source_library_file_id INTEGER,
    source_archive_id INTEGER,
    parent_run_id INTEGER,
    copies INTEGER NOT NULL,
    status VARCHAR(20) NOT NULL,
    slice_job_id INTEGER,
    sliced_library_file_id INTEGER,
    eligibility_overridden BOOLEAN DEFAULT '0' NOT NULL,
    error_message TEXT,
    created_by INTEGER,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    started_at TIMESTAMP WITHOUT TIME ZONE,
    completed_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(pipeline_id) REFERENCES slicer_pipelines (id) ON DELETE SET NULL,
    FOREIGN KEY(source_library_file_id) REFERENCES library_files (id) ON DELETE SET NULL,
    FOREIGN KEY(source_archive_id) REFERENCES print_archives (id) ON DELETE SET NULL,
    FOREIGN KEY(parent_run_id) REFERENCES pipeline_runs (id) ON DELETE SET NULL,
    FOREIGN KEY(sliced_library_file_id) REFERENCES library_files (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS print_batches (
    id SERIAL NOT NULL,
    name VARCHAR(255) NOT NULL,
    archive_id INTEGER,
    library_file_id INTEGER,
    quantity INTEGER NOT NULL,
    status VARCHAR(20) NOT NULL,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    created_by_id INTEGER,
    PRIMARY KEY (id),
    FOREIGN KEY(archive_id) REFERENCES print_archives (id) ON DELETE SET NULL,
    FOREIGN KEY(library_file_id) REFERENCES library_files (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS slicer_job_provenance (
    id SERIAL NOT NULL,
    slice_job_id INTEGER NOT NULL,
    provenance_state VARCHAR(32) NOT NULL,
    selection_evaluation_id INTEGER,
    printer_revision_id INTEGER,
    process_revision_id INTEGER,
    filament_revision_ids JSON,
    selection_evidence JSON,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT uq_slicer_job_provenance_job UNIQUE (slice_job_id),
    CONSTRAINT ck_slicer_job_provenance_state CHECK (provenance_state IN ('provenance_unknown', 'resolved')),
    FOREIGN KEY(slice_job_id) REFERENCES slice_jobs (id) ON DELETE CASCADE,
    UNIQUE (selection_evaluation_id),
    FOREIGN KEY(selection_evaluation_id) REFERENCES slicer_selection_evaluations (id) ON DELETE SET NULL,
    FOREIGN KEY(printer_revision_id) REFERENCES slicer_profile_revisions (id) ON DELETE RESTRICT,
    FOREIGN KEY(process_revision_id) REFERENCES slicer_profile_revisions (id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS print_queue (
    id SERIAL NOT NULL,
    printer_id INTEGER,
    target_model VARCHAR(50),
    target_location VARCHAR(100),
    required_filament_types TEXT,
    waiting_reason TEXT,
    archive_id INTEGER,
    library_file_id INTEGER,
    project_id INTEGER,
    batch_id INTEGER,
    position INTEGER NOT NULL,
    scheduled_time TIMESTAMP WITHOUT TIME ZONE,
    manual_start BOOLEAN NOT NULL,
    require_previous_success BOOLEAN NOT NULL,
    auto_off_after BOOLEAN NOT NULL,
    ams_mapping TEXT,
    filament_overrides TEXT,
    plate_id INTEGER,
    print_time_seconds INTEGER,
    been_jumped BOOLEAN NOT NULL,
    gcode_injection BOOLEAN NOT NULL,
    nozzle_mapping TEXT,
    nozzles_info TEXT,
    cleanup_library_after_dispatch BOOLEAN NOT NULL,
    bed_levelling BOOLEAN NOT NULL,
    flow_cali BOOLEAN NOT NULL,
    vibration_cali BOOLEAN NOT NULL,
    layer_inspect BOOLEAN NOT NULL,
    timelapse BOOLEAN NOT NULL,
    use_ams BOOLEAN NOT NULL,
    nozzle_offset_cali BOOLEAN NOT NULL,
    preheat_override VARCHAR(10) NOT NULL,
    preheat_chamber_target_override INTEGER,
    status VARCHAR(20) NOT NULL,
    provider_correlation_id VARCHAR(255),
    provider_job_id VARCHAR(255),
    start_reconcile_after TIMESTAMP WITHOUT TIME ZONE,
    cancel_requested_at TIMESTAMP WITHOUT TIME ZONE,
    cancel_dispatched_at TIMESTAMP WITHOUT TIME ZONE,
    gate_acknowledged BOOLEAN NOT NULL,
    filament_short BOOLEAN NOT NULL,
    skip_filament_check BOOLEAN NOT NULL,
    started_at TIMESTAMP WITHOUT TIME ZONE,
    completed_at TIMESTAMP WITHOUT TIME ZONE,
    error_message TEXT,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    created_by_id INTEGER,
    started_by_id INTEGER,
    PRIMARY KEY (id),
    FOREIGN KEY(printer_id) REFERENCES printers (id) ON DELETE CASCADE,
    FOREIGN KEY(archive_id) REFERENCES print_archives (id) ON DELETE CASCADE,
    FOREIGN KEY(library_file_id) REFERENCES library_files (id) ON DELETE CASCADE,
    FOREIGN KEY(project_id) REFERENCES projects (id) ON DELETE SET NULL,
    FOREIGN KEY(batch_id) REFERENCES print_batches (id) ON DELETE SET NULL,
    FOREIGN KEY(created_by_id) REFERENCES users (id) ON DELETE SET NULL,
    FOREIGN KEY(started_by_id) REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS calibration_evidence (
    id SERIAL NOT NULL,
    session_id INTEGER NOT NULL,
    step VARCHAR(32) NOT NULL,
    source VARCHAR(16) NOT NULL,
    filename VARCHAR(40) NOT NULL,
    run_id INTEGER,
    print_id INTEGER,
    created_at TIMESTAMP WITHOUT TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY(session_id) REFERENCES calibration_sessions (id) ON DELETE CASCADE,
    FOREIGN KEY(run_id) REFERENCES slice_jobs (id) ON DELETE SET NULL,
    FOREIGN KEY(print_id) REFERENCES print_queue (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS pipeline_jobs (
    id SERIAL NOT NULL,
    pipeline_run_id INTEGER NOT NULL,
    copy_index INTEGER NOT NULL,
    assigned_printer_id INTEGER,
    queue_entry_id INTEGER,
    status VARCHAR(20) NOT NULL,
    error_message TEXT,
    dispatched_at TIMESTAMP WITHOUT TIME ZONE,
    completed_at TIMESTAMP WITHOUT TIME ZONE,
    PRIMARY KEY (id),
    FOREIGN KEY(pipeline_run_id) REFERENCES pipeline_runs (id) ON DELETE CASCADE,
    FOREIGN KEY(assigned_printer_id) REFERENCES printers (id) ON DELETE SET NULL,
    FOREIGN KEY(queue_entry_id) REFERENCES print_queue (id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS print_material_confirmations (
    queue_item_id INTEGER NOT NULL,
    confirmation_key VARCHAR(64) NOT NULL,
    PRIMARY KEY (queue_item_id),
    FOREIGN KEY(queue_item_id) REFERENCES print_queue (id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX IF NOT EXISTS ix_auth_ephemeral_tokens_token ON auth_ephemeral_tokens (token);

CREATE INDEX IF NOT EXISTS ix_auth_rate_limit_events_username ON auth_rate_limit_events (username);

CREATE UNIQUE INDEX IF NOT EXISTS ix_groups_name ON groups (name);

CREATE UNIQUE INDEX IF NOT EXISTS ix_library_tags_name_key ON library_tags (name_key);

CREATE UNIQUE INDEX IF NOT EXISTS ix_locations_name_key ON locations (name_key);

CREATE UNIQUE INDEX IF NOT EXISTS uq_network_sites_name_lower ON network_sites (lower(name));

CREATE INDEX IF NOT EXISTS ix_notification_templates_id ON notification_templates (id);

CREATE UNIQUE INDEX IF NOT EXISTS ix_orca_base_profiles_name ON orca_base_profiles (name);

CREATE UNIQUE INDEX IF NOT EXISTS ix_settings_key ON settings (key);

CREATE UNIQUE INDEX IF NOT EXISTS ix_spoolbuddy_devices_device_id ON spoolbuddy_devices (device_id);

CREATE UNIQUE INDEX IF NOT EXISTS ix_users_email ON users (email);

CREATE UNIQUE INDEX IF NOT EXISTS ix_users_username ON users (username);

CREATE INDEX IF NOT EXISTS ix_api_keys_user_id ON api_keys (user_id);

CREATE INDEX IF NOT EXISTS ix_long_lived_tokens_lookup_prefix ON long_lived_tokens (lookup_prefix);

CREATE INDEX IF NOT EXISTS ix_long_lived_tokens_user_id ON long_lived_tokens (user_id);

CREATE INDEX IF NOT EXISTS ix_slice_jobs_expires_at ON slice_jobs (expires_at);

CREATE INDEX IF NOT EXISTS ix_slice_jobs_owner_id ON slice_jobs (owner_id);

CREATE INDEX IF NOT EXISTS ix_slice_jobs_status ON slice_jobs (status);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_accounts_user_id ON slicer_profile_accounts (user_id);

CREATE INDEX IF NOT EXISTS ix_sponsor_toast_state_user_id ON sponsor_toast_state (user_id);

CREATE INDEX IF NOT EXISTS ix_spool_location_id ON spool (location_id);

CREATE INDEX IF NOT EXISTS ix_user_email_preferences_id ON user_email_preferences (id);

CREATE UNIQUE INDEX IF NOT EXISTS ix_user_email_preferences_user_id ON user_email_preferences (user_id);

CREATE INDEX IF NOT EXISTS ix_user_otp_codes_user_id ON user_otp_codes (user_id);

CREATE UNIQUE INDEX IF NOT EXISTS ix_user_totp_user_id ON user_totp (user_id);

CREATE INDEX IF NOT EXISTS ix_ams_history_printer_ams_time ON ams_sensor_history (printer_id, ams_id, recorded_at);

CREATE INDEX IF NOT EXISTS ix_ams_sensor_history_recorded_at ON ams_sensor_history (recorded_at);

CREATE INDEX IF NOT EXISTS ix_device_commands_status ON device_commands (status);

CREATE UNIQUE INDEX IF NOT EXISTS ix_kprofile_notes_printer_setting ON kprofile_notes (printer_id, setting_id);

CREATE INDEX IF NOT EXISTS ix_notification_providers_id ON notification_providers (id);

CREATE INDEX IF NOT EXISTS ix_print_archives_deleted_at ON print_archives (deleted_at);

CREATE INDEX IF NOT EXISTS ix_printer_cameras_printer_id ON printer_cameras (printer_id);

CREATE UNIQUE INDEX IF NOT EXISTS uq_printer_camera_primary ON printer_cameras (printer_id) WHERE is_primary;

CREATE INDEX IF NOT EXISTS ix_printer_owners_user_id ON printer_owners (user_id);

CREATE INDEX IF NOT EXISTS ix_printer_sensor_history_printer_kind_time ON printer_sensor_history (printer_id, sensor_kind, recorded_at);

CREATE INDEX IF NOT EXISTS ix_printer_sensor_history_recorded_at ON printer_sensor_history (recorded_at);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_review_batches_account_id ON slicer_profile_review_batches (account_id);

CREATE INDEX IF NOT EXISTS ix_slicer_profiles_account_id ON slicer_profiles (account_id);

CREATE INDEX IF NOT EXISTS ix_user_oidc_links_provider_id ON user_oidc_links (provider_id);

CREATE INDEX IF NOT EXISTS ix_user_oidc_links_user_id ON user_oidc_links (user_id);

CREATE INDEX IF NOT EXISTS ix_notification_digest_queue_created_at ON notification_digest_queue (created_at);

CREATE INDEX IF NOT EXISTS ix_notification_digest_queue_id ON notification_digest_queue (id);

CREATE INDEX IF NOT EXISTS ix_notification_logs_created_at ON notification_logs (created_at);

CREATE INDEX IF NOT EXISTS ix_notification_logs_id ON notification_logs (id);

CREATE INDEX IF NOT EXISTS ix_print_log_entries_archive_id ON print_log_entries (archive_id);

CREATE INDEX IF NOT EXISTS ix_printer_slicer_bindings_printer_id ON printer_slicer_bindings (printer_id);

CREATE INDEX IF NOT EXISTS ix_printer_slicer_bindings_profile_id ON printer_slicer_bindings (profile_id);

CREATE INDEX IF NOT EXISTS ix_slicer_compatibility_mappings_printer_id ON slicer_compatibility_mappings (printer_id);

CREATE INDEX IF NOT EXISTS ix_slicer_compatibility_mappings_profile_id ON slicer_compatibility_mappings (profile_id);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_revisions_profile_id ON slicer_profile_revisions (profile_id);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_revisions_review_batch_id ON slicer_profile_revisions (review_batch_id);

CREATE INDEX IF NOT EXISTS ix_plug_energy_snapshots_plug_time ON smart_plug_energy_snapshots (plug_id, recorded_at);

CREATE INDEX IF NOT EXISTS ix_calibration_sessions_owner_id ON calibration_sessions (owner_id);

CREATE INDEX IF NOT EXISTS ix_calibration_sessions_printer_id ON calibration_sessions (printer_id);

CREATE INDEX IF NOT EXISTS ix_library_files_deleted_at ON library_files (deleted_at);

CREATE INDEX IF NOT EXISTS ix_library_files_source_url ON library_files (source_url);

CREATE INDEX IF NOT EXISTS ix_slicer_filament_rules_binding_id ON slicer_filament_rules (binding_id);

CREATE INDEX IF NOT EXISTS ix_slicer_filament_rules_filament_profile_id ON slicer_filament_rules (filament_profile_id);

CREATE INDEX IF NOT EXISTS ix_slicer_filament_rules_printer_profile_id ON slicer_filament_rules (printer_profile_id);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_activation_events_profile_id ON slicer_profile_activation_events (profile_id);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_activation_events_revision_id ON slicer_profile_activation_events (revision_id);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_activations_revision_id ON slicer_profile_activations (revision_id);

CREATE INDEX IF NOT EXISTS ix_slicer_profile_source_revisions_revision_id ON slicer_profile_source_revisions (revision_id);

CREATE INDEX IF NOT EXISTS ix_slicer_selection_evaluations_printer_id ON slicer_selection_evaluations (printer_id);

CREATE INDEX IF NOT EXISTS ix_user_slicer_preferences_binding_id ON user_slicer_preferences (binding_id);

CREATE INDEX IF NOT EXISTS ix_user_slicer_preferences_user_id ON user_slicer_preferences (user_id);

CREATE INDEX IF NOT EXISTS ix_slicer_job_provenance_slice_job_id ON slicer_job_provenance (slice_job_id);

CREATE INDEX IF NOT EXISTS ix_print_queue_provider_correlation_id ON print_queue (provider_correlation_id);

CREATE INDEX IF NOT EXISTS ix_calibration_evidence_session_id ON calibration_evidence (session_id);

ALTER TABLE printers ALTER COLUMN access_code TYPE TEXT;

ALTER TABLE virtual_printers ALTER COLUMN access_code TYPE TEXT;

CREATE INDEX IF NOT EXISTS ix_events_outbox ON app_events(id) WHERE NOT notified;

ALTER TABLE oidc_providers ALTER COLUMN client_id TYPE TEXT, ALTER COLUMN client_secret TYPE TEXT;
ALTER TABLE users ALTER COLUMN cloud_token TYPE TEXT, ALTER COLUMN orca_cloud_token TYPE TEXT,
    ALTER COLUMN orca_cloud_pending_verifier TYPE TEXT, ALTER COLUMN orca_cloud_pending_state TYPE TEXT,
    ALTER COLUMN orca_cloud_refresh_token TYPE TEXT;
ALTER TABLE smart_plugs ALTER COLUMN password TYPE TEXT, ALTER COLUMN rest_on_url TYPE TEXT,
    ALTER COLUMN rest_off_url TYPE TEXT, ALTER COLUMN rest_status_url TYPE TEXT,
    ALTER COLUMN rest_power_url TYPE TEXT, ALTER COLUMN rest_energy_url TYPE TEXT;
