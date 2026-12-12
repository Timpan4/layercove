//! Stable file names and JSON shapes used by the existing profile backups.
use super::provider::bounded_json;
use crate::{ApiError, ApiResult, App, fields, id};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

pub(super) type Files = BTreeMap<String, Value>;

pub(super) async fn files(app: &App, cfg: &Value) -> ApiResult<Files> {
    let mut files = Files::new();
    files.insert("backup_metadata.json".into(),json!({
        "version":"1.0","backup_type":"bambuddy_profiles",
        "contents":{"kprofiles":cfg["backup_kprofiles"],"cloud_profiles":cfg["backup_cloud_profiles"],
            "settings":cfg["backup_settings"],"spools":cfg["backup_spools"],"archives":cfg["backup_archives"]}
    }));
    if cfg["backup_kprofiles"] == true {
        kprofiles(app, &mut files).await?
    }
    if cfg["backup_cloud_profiles"] == true && cloud(app, &mut files).await.is_err() {
        tracing::warn!("Could not collect cloud profiles for backup");
    }
    if cfg["backup_settings"] == true {
        // Only user-facing settings may leave the installation. Settings also
        // contains private application state, credentials and provider tokens.
        let defaults: Value = serde_json::from_str(include_str!("../settings/defaults.json"))?;
        let mut settings = json!({});
        for row in app.db.list("settings").await? {
            let Some(key) = row["key"].as_str() else {
                continue;
            };
            if defaults.get(key).is_none()
                || sensitive(key)
                || key.starts_with("ldap_")
                || matches!(key, "mqtt_username" | "mqtt_broker" | "local_backup_path")
                || key.ends_with("_url")
                || row["value"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("fernet:"))
            {
                continue;
            }
            settings[key] = row["value"].clone();
        }
        files.insert(
            "settings/app_settings.json".into(),
            json!({"version":"1.0","settings":settings}),
        );
    }
    if cfg["backup_spools"] == true {
        rows(
            app,
            &mut files,
            "spool",
            "spools/inventory.json",
            "spools",
            &[
                "id",
                "material",
                "subtype",
                "color_name",
                "rgba",
                "brand",
                "label_weight",
                "core_weight",
                "weight_used",
                "weight_locked",
                "slicer_filament",
                "slicer_filament_name",
                "nozzle_temp_min",
                "nozzle_temp_max",
                "note",
                "cost_per_kg",
                "tag_uid",
                "tray_uuid",
                "data_origin",
                "tag_type",
                "archived_at",
                "created_at",
            ],
        )
        .await?;
        rows(
            app,
            &mut files,
            "spool_usage_history",
            "spools/usage_history.json",
            "usage_history",
            &[
                "id",
                "spool_id",
                "printer_id",
                "print_name",
                "archive_id",
                "weight_used",
                "percent_used",
                "status",
                "cost",
                "created_at",
            ],
        )
        .await?;
    }
    if cfg["backup_archives"] == true {
        rows(
            app,
            &mut files,
            "print_archives",
            "archives/print_history.json",
            "archives",
            &[
                "id",
                "printer_id",
                "project_id",
                "filename",
                "file_size",
                "content_hash",
                "print_name",
                "print_time_seconds",
                "filament_used_grams",
                "filament_type",
                "filament_color",
                "layer_height",
                "total_layers",
                "nozzle_diameter",
                "bed_temperature",
                "nozzle_temperature",
                "sliced_for_model",
                "status",
                "started_at",
                "completed_at",
                "makerworld_url",
                "designer",
                "external_url",
                "is_favorite",
                "tags",
                "notes",
                "cost",
                "failure_reason",
                "quantity",
                "energy_kwh",
                "energy_cost",
                "created_at",
            ],
        )
        .await?;
    }
    Ok(files)
}

async fn rows(
    app: &App,
    files: &mut Files,
    table: &str,
    path: &str,
    key: &str,
    columns: &[&str],
) -> ApiResult<()> {
    let mut rows = app.db.list(table).await?;
    if rows.is_empty() {
        return Ok(());
    }
    rows.sort_unstable_by_key(|row| row["id"].as_i64());
    for row in &mut rows {
        if let Some(obj) = row.as_object_mut() {
            obj.retain(|name, _| columns.contains(&name.as_str()));
        }
    }
    let mut data = json!({"version":"1.0"});
    data[key] = Value::Array(rows);
    files.insert(path.into(), data);
    Ok(())
}

async fn kprofiles(app: &App, files: &mut Files) -> ApiResult<()> {
    for printer in app
        .db
        .find("printers", json!({"is_active":true,"provider":"bambu"}))
        .await?
    {
        let printer_id = id(&printer)?;
        let Some(serial) = printer["serial_number"].as_str().filter(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        }) else {
            continue;
        };
        if app.status(printer_id).await?["connected"] != true {
            continue;
        }
        for nozzle in ["0.2", "0.4", "0.6", "0.8"] {
            let Ok(result) = app
                .command(
                    printer_id,
                    "kprofiles/get",
                    json!({"nozzle_diameter":nozzle}),
                )
                .await
            else {
                tracing::warn!("Could not collect printer K-profiles for backup");
                continue;
            };
            let Some(profiles) = result["profiles"].as_array().filter(|p| !p.is_empty()) else {
                continue;
            };
            let profiles: Vec<_> = profiles
                .iter()
                .map(|row| {
                    fields(
                        row,
                        &[
                            "slot_id",
                            "name",
                            "k_value",
                            "filament_id",
                            "nozzle_id",
                            "extruder_id",
                            "setting_id",
                            "n_coef",
                        ],
                    )
                })
                .collect();
            files.insert(
                format!("kprofiles/{serial}/{nozzle}.json"),
                json!({
                    "version":"1.0","printer_name":printer["name"],"printer_serial":serial,
                    "nozzle_diameter":nozzle,"profiles":profiles
                }),
            );
        }
    }
    Ok(())
}

fn sensitive(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "password",
        "passwd",
        "token",
        "secret",
        "access_code",
        "accesscode",
        "api_key",
        "apikey",
        "credential",
        "authorization",
        "cookie",
    ]
    .iter()
    .any(|k| key.contains(k))
}

fn scrub(value: &mut Value) {
    match value {
        Value::Array(values) => values.iter_mut().for_each(scrub),
        Value::Object(obj) => {
            obj.retain(|k, _| !sensitive(k));
            obj.values_mut().for_each(scrub);
        }
        _ => {}
    }
}

async fn cloud(app: &App, files: &mut Files) -> ApiResult<()> {
    // Scheduled backups do not have a user identity. Never borrow a user's
    // personal cloud credentials when no installation token is configured.
    let Some(token) = app
        .db
        .setting("bambu_cloud_token")
        .await?
        .filter(|t| !t.is_empty())
    else {
        return Ok(());
    };
    let token = app.decrypt(&token)?;
    let region = app.db.setting("bambu_cloud_region").await?;
    let domain = if region.as_deref() == Some("china") {
        "api.bambulab.cn"
    } else {
        "api.bambulab.com"
    };
    let response = app
        .http
        .get(format!(
            "https://{domain}/v1/iot-service/api/slicer/setting?version=1.0.0.0"
        ))
        .bearer_auth(token)
        .header(
            "User-Agent",
            "Bambuddy/1.0 (+https://github.com/maziggy/bambuddy)",
        )
        .timeout(Duration::from_secs(30))
        .send()
        .await?;
    if response.status() != 200 {
        return Err(ApiError::unavailable("Cloud profile lookup failed"));
    }
    let mut data = bounded_json(response)
        .await
        .map_err(ApiError::unavailable)?;
    let Some(settings) = data["setting"].as_array_mut() else {
        return Ok(());
    };
    for kind in ["filament", "printer", "process"] {
        let profiles: Vec<Value> = settings
            .iter_mut()
            .filter(|item| item["type"] == kind)
            .map(|row| {
                scrub(row);
                row.take()
            })
            .collect();
        if !profiles.is_empty() {
            let mut value = json!({"version":"1.0"});
            value["profiles"] = Value::Array(profiles);
            files.insert(format!("cloud_profiles/{kind}.json"), value);
        }
    }
    Ok(())
}
