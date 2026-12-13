use chrono::{Duration, Utc};
use layercove_rs::{ApiError, ApiResult, Tx};
use serde_json::json;

pub(super) async fn archives(tx: &mut Tx) -> ApiResult<()> {
    tx.insert(
        "printers",
        json!({
            "id":168, "name":"Fixture Voron", "provider":"moonraker", "model":"Voron 2.4",
            "serial_number":"fictional-duration", "ip_address":null, "access_code":null, "is_active":true
        }),
    ).await?;
    for (id, name, seconds) in [
        (1681, "Fixture minute", 1440),
        (1682, "Fixture hours", 7380),
        (1683, "Fixture seconds", 45),
        (1684, "Fixture zero", 0),
        (1685, "Fixture reference", 1800),
    ] {
        tx.insert(
            "print_archives",
            json!({
                "id":id, "printer_id":168, "filename":format!("fictional-{id}.gcode.3mf"),
                "print_name":name, "file_path":"", "file_size":0, "status":"completed",
                "print_time_seconds":seconds, "layer_height":0.2, "nozzle_diameter":0.4,
                "bed_temperature":60, "nozzle_temperature":210, "filament_type":"PLA",
                "filament_used_grams":12.5
            }),
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn maintenance(tx: &mut Tx) -> ApiResult<()> {
    for (id, name, provider, model) in [
        (901, "Fixture Voron", "moonraker", "Voron 2.4"),
        (902, "Fixture Bambu X1C", "bambu", "X1C"),
        (903, "Fixture Bambu P2S", "bambu", "P2S"),
        (904, "Fixture Bambu A1 Mini", "bambu", "A1 Mini"),
        (905, "Fixture Bambu H2D", "bambu", "H2D"),
        (906, "Fixture Unknown Bambu", "bambu", "UNKNOWN"),
        (907, "Fixture Moonraker X1C", "moonraker", "X1C"),
    ] {
        tx.insert(
            "printers",
            json!({
                "id":id, "name":name, "provider":provider, "model":model, "is_active":true,
                "runtime_seconds":7200, "print_hours_offset":121.5,
                "serial_number":format!("fictional-{id}"), "ip_address":null, "access_code":null
            }),
        )
        .await?;
    }
    let carbon = tx
        .one(
            "maintenance_types",
            json!({"name":"Clean Carbon Rods","is_system":true}),
        )
        .await?
        .ok_or_else(|| ApiError::internal("Missing system carbon rod task"))?;
    let custom = tx.insert(
        "maintenance_types",
        json!({
            "name":"Replace HEPA Filter", "is_system":false, "default_interval_hours":37,
            "interval_type":"days", "icon":"Filter", "wiki_url":"https://example.invalid/operator-guide"
        }),
    ).await?;
    let inherited = tx
        .insert(
            "printer_maintenance",
            json!({
                "printer_id":901, "maintenance_type_id":carbon["id"], "enabled":false,
                "custom_interval_hours":71, "custom_interval_type":"days",
                "last_performed_hours":17.5, "last_performed_at":"2026-01-02T00:00:00"
            }),
        )
        .await?;
    tx.insert(
        "maintenance_history",
        json!({
            "printer_maintenance_id":inherited["id"], "hours_at_maintenance":17.5,
            "performed_at":"2026-01-02T00:00:00", "notes":"Fictional saved operator history"
        }),
    )
    .await?;
    for printer_id in [901, 902] {
        tx.insert(
            "printer_maintenance",
            json!({
                "printer_id":printer_id, "maintenance_type_id":custom["id"], "enabled":false,
                "custom_interval_hours":37, "custom_interval_type":"days",
                "last_performed_hours":21.5, "last_performed_at":"2026-02-03T00:00:00"
            }),
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn notifications(tx: &mut Tx, empty: bool) -> ApiResult<()> {
    tx.insert(
        "notification_providers",
        json!({"id":268, "name":"Fixture notifications", "provider_type":"ntfy", "config":"{}", "enabled":false}),
    ).await?;
    if empty {
        return Ok(());
    }
    let now = Utc::now();
    for (id, name, age, success) in [
        (1, "Recent", Duration::hours(1), true),
        (2, "Six-day failed", Duration::days(6), false),
        (3, "Twenty-day", Duration::days(20), true),
        (4, "Forty-day failed", Duration::days(40), false),
        (5, "Eighty-day", Duration::days(80), true),
    ] {
        tx.insert(
            "notification_logs",
            json!({
                "id":id, "provider_id":268, "event_type":"test", "title":name,
                "message":"Fictional notification, never sent", "success":success, "printer_name":name,
                "created_at":now - age, "error_message":(!success).then_some("Fictional delivery failure")
            }),
        ).await?;
    }
    Ok(())
}

pub(super) async fn stats(tx: &mut Tx) -> ApiResult<()> {
    for (id, username) in [
        (901, "Fixture Alice"),
        (902, "Fixture Bob"),
        (903, "Fixture Empty"),
    ] {
        tx.insert("users", json!({"id":id, "username":username}))
            .await?;
    }
    let now = Utc::now();
    for (created_at, status, user) in [
        ("2020-01-05T00:00:00Z".to_owned(), "completed", Some(901)),
        ("2020-01-12T23:59:59Z".to_owned(), "failed", Some(901)),
        ("2020-01-07T00:00:00Z".to_owned(), "failed", None),
        (
            (now - Duration::days(10)).to_rfc3339(),
            "completed",
            Some(901),
        ),
        ((now - Duration::days(60)).to_rfc3339(), "failed", Some(902)),
    ] {
        tx.insert(
            "print_log_entries",
            json!({
                "created_at":created_at, "status":status, "created_by_id":user,
                "print_name":"Fictional export run", "filament_type":"PLA",
                "failure_reason":(status == "failed").then_some("Fixture failure")
            }),
        )
        .await?;
    }
    Ok(())
}
