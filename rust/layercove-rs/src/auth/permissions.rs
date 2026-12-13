//! The API's permission catalog, in display order. Scopes are a positive
//! allowlist, independent of the permissions of an API key's creator.
use super::*;

pub(super) const CATEGORIES: &[(&str, &[&str])] = &[
    (
        "Printers",
        &[
            "printers:read",
            "printers:create",
            "printers:update",
            "printers:delete",
            "printers:control",
            "printers:files",
            "printers:ams_rfid",
            "printers:clear_plate",
        ],
    ),
    (
        "Archives",
        &[
            "archives:read",
            "archives:read_own",
            "archives:read_all",
            "archives:create",
            "archives:update_own",
            "archives:update_all",
            "archives:delete_own",
            "archives:delete_all",
            "archives:reprint_own",
            "archives:reprint_all",
            "archives:purge",
        ],
    ),
    (
        "Queue",
        &[
            "queue:read",
            "queue:read_own",
            "queue:read_all",
            "queue:create",
            "queue:update_own",
            "queue:update_all",
            "queue:delete_own",
            "queue:delete_all",
            "queue:reorder",
        ],
    ),
    (
        "Library",
        &[
            "library:read",
            "library:read_own",
            "library:read_all",
            "library:upload",
            "library:update_own",
            "library:update_all",
            "library:delete_own",
            "library:delete_all",
            "library:purge",
        ],
    ),
    (
        "Projects",
        &[
            "projects:read",
            "projects:create",
            "projects:update",
            "projects:delete",
        ],
    ),
    (
        "Filaments",
        &[
            "filaments:read",
            "filaments:create",
            "filaments:update",
            "filaments:delete",
        ],
    ),
    (
        "Inventory",
        &[
            "inventory:read",
            "inventory:create",
            "inventory:update",
            "inventory:delete",
            "inventory:view_assignments",
            "inventory:forecast_read",
            "inventory:forecast_write",
        ],
    ),
    (
        "Smart Plugs",
        &[
            "smart_plugs:read",
            "smart_plugs:create",
            "smart_plugs:update",
            "smart_plugs:delete",
            "smart_plugs:control",
        ],
    ),
    ("Camera", &["camera:view"]),
    (
        "Maintenance",
        &[
            "maintenance:read",
            "maintenance:create",
            "maintenance:update",
            "maintenance:delete",
        ],
    ),
    (
        "K-Profiles",
        &[
            "kprofiles:read",
            "kprofiles:create",
            "kprofiles:update",
            "kprofiles:delete",
        ],
    ),
    (
        "Notifications",
        &[
            "notifications:read",
            "notifications:create",
            "notifications:update",
            "notifications:delete",
            "notifications:user_email",
            "notification_templates:read",
            "notification_templates:update",
        ],
    ),
    (
        "External Links",
        &[
            "external_links:read",
            "external_links:create",
            "external_links:update",
            "external_links:delete",
        ],
    ),
    ("Discovery", &["discovery:scan"]),
    ("Firmware", &["firmware:read", "firmware:update"]),
    (
        "Stats & History",
        &[
            "ams_history:read",
            "printer_sensor_history:read",
            "stats:read",
            "stats:filter_by_user",
        ],
    ),
    ("System", &["system:read"]),
    (
        "Settings",
        &[
            "settings:read",
            "settings:update",
            "settings:backup",
            "settings:restore",
        ],
    ),
    ("Backup", &["github:backup", "github:restore"]),
    ("Cloud", &["cloud:auth", "orca_cloud:auth"]),
    ("MakerWorld", &["makerworld:view", "makerworld:import"]),
    (
        "API Keys",
        &[
            "api_keys:read",
            "api_keys:create",
            "api_keys:update",
            "api_keys:delete",
        ],
    ),
    (
        "User Management",
        &[
            "users:read",
            "users:create",
            "users:update",
            "users:delete",
            "groups:read",
            "groups:create",
            "groups:update",
            "groups:delete",
        ],
    ),
    (
        "Slicer Pipelines",
        &["pipelines:read", "pipelines:write", "pipelines:run"],
    ),
    ("WebSocket", &["websocket:connect"]),
];
pub(super) const SCOPES: &[(&str, &[&str])] = &[
    (
        "can_read_status",
        &[
            "printers:read",
            "archives:read",
            "archives:read_own",
            "archives:read_all",
            "queue:read",
            "queue:read_own",
            "queue:read_all",
            "library:read",
            "library:read_own",
            "library:read_all",
            "projects:read",
            "filaments:read",
            "inventory:read",
            "inventory:view_assignments",
            "inventory:forecast_read",
            "smart_plugs:read",
            "camera:view",
            "maintenance:read",
            "kprofiles:read",
            "notifications:read",
            "notification_templates:read",
            "external_links:read",
            "firmware:read",
            "ams_history:read",
            "printer_sensor_history:read",
            "stats:read",
            "stats:filter_by_user",
            "system:read",
            "settings:read",
            "makerworld:view",
            "websocket:connect",
        ],
    ),
    (
        "can_queue",
        &[
            "queue:create",
            "queue:update_own",
            "queue:update_all",
            "queue:delete_own",
            "queue:delete_all",
            "queue:reorder",
            "archives:reprint_own",
            "archives:reprint_all",
        ],
    ),
    (
        "can_control_printer",
        &[
            "printers:control",
            "printers:files",
            "printers:ams_rfid",
            "printers:clear_plate",
            "smart_plugs:control",
        ],
    ),
    (
        "can_manage_library",
        &[
            "library:upload",
            "library:update_own",
            "library:delete_own",
            "makerworld:import",
        ],
    ),
    (
        "can_manage_inventory",
        &[
            "inventory:create",
            "inventory:update",
            "inventory:delete",
            "inventory:forecast_write",
        ],
    ),
    (
        "can_manage_maintenance",
        &[
            "maintenance:create",
            "maintenance:update",
            "maintenance:delete",
        ],
    ),
    (
        "can_manage_archives",
        &[
            "archives:create",
            "archives:update_own",
            "archives:update_all",
            "archives:delete_own",
            "archives:delete_all",
        ],
    ),
    (
        "can_manage_projects",
        &["projects:create", "projects:update", "projects:delete"],
    ),
    ("can_access_cloud", &["cloud:auth", "orca_cloud:auth"]),
];

pub(super) fn all() -> impl Iterator<Item = &'static str> {
    CATEGORIES
        .iter()
        .flat_map(|(_, items)| items.iter().copied())
}

const DEFAULTS: &[(&str, &str, &[&str])] = &[
    (
        "Administrators",
        "Full access to all features and settings",
        &[],
    ),
    (
        "Operators",
        "Can control printers, manage queue and archives, view settings",
        &[
            "printers:read",
            "printers:create",
            "printers:update",
            "printers:delete",
            "printers:control",
            "printers:files",
            "printers:ams_rfid",
            "printers:clear_plate",
            "archives:read_own",
            "archives:create",
            "archives:update_own",
            "archives:delete_own",
            "archives:reprint_own",
            "queue:read_own",
            "queue:create",
            "queue:update_own",
            "queue:delete_own",
            "queue:reorder",
            "library:read_own",
            "library:upload",
            "library:update_own",
            "library:delete_own",
            "makerworld:view",
            "makerworld:import",
            "orca_cloud:auth",
            "projects:read",
            "projects:create",
            "projects:update",
            "projects:delete",
            "filaments:read",
            "filaments:create",
            "filaments:update",
            "filaments:delete",
            "inventory:read",
            "inventory:create",
            "inventory:update",
            "inventory:delete",
            "inventory:view_assignments",
            "inventory:forecast_read",
            "inventory:forecast_write",
            "smart_plugs:read",
            "smart_plugs:create",
            "smart_plugs:update",
            "smart_plugs:delete",
            "smart_plugs:control",
            "camera:view",
            "maintenance:read",
            "maintenance:create",
            "maintenance:update",
            "maintenance:delete",
            "kprofiles:read",
            "kprofiles:create",
            "kprofiles:update",
            "kprofiles:delete",
            "notifications:read",
            "notifications:create",
            "notifications:update",
            "notifications:delete",
            "notifications:user_email",
            "notification_templates:read",
            "notification_templates:update",
            "external_links:read",
            "external_links:create",
            "external_links:update",
            "external_links:delete",
            "discovery:scan",
            "firmware:read",
            "ams_history:read",
            "printer_sensor_history:read",
            "stats:read",
            "system:read",
            "settings:read",
            "pipelines:read",
            "pipelines:write",
            "pipelines:run",
            "websocket:connect",
        ],
    ),
    (
        "Viewers",
        "Read-only access to printers, archives, and queue",
        &[
            "printers:read",
            "archives:read_own",
            "queue:read_own",
            "library:read_own",
            "projects:read",
            "filaments:read",
            "inventory:read",
            "inventory:view_assignments",
            "inventory:forecast_read",
            "smart_plugs:read",
            "camera:view",
            "maintenance:read",
            "kprofiles:read",
            "notifications:read",
            "notification_templates:read",
            "external_links:read",
            "firmware:read",
            "ams_history:read",
            "printer_sensor_history:read",
            "stats:read",
            "system:read",
            "settings:read",
            "pipelines:read",
            "websocket:connect",
            "makerworld:view",
        ],
    ),
];

fn migrate(name: &str, mut perms: Vec<String>) -> Vec<String> {
    let admin = name == "Administrators";
    let operator = name == "Operators";
    if admin || operator || name == "Viewers" {
        for resource in ["archives", "library", "queue"] {
            for verb in ["read", "update", "delete", "reprint"] {
                if (verb == "reprint" && resource != "archives") || (admin && verb == "read") {
                    continue;
                }
                let old = format!("{resource}:{verb}");
                if let Some(i) = perms.iter().position(|p| p == &old) {
                    perms.remove(i);
                    let new = format!("{old}_{}", if admin { "all" } else { "own" });
                    if !perms.contains(&new) {
                        perms.push(new);
                    }
                }
            }
        }
        if admin {
            for p in all() {
                grant(&mut perms, p)
            }
        } else {
            for p in ["archives:read_own", "library:read_own", "queue:read_own"] {
                grant(&mut perms, p)
            }
            if operator {
                for p in [
                    "orca_cloud:auth",
                    "pipelines:read",
                    "pipelines:write",
                    "pipelines:run",
                ] {
                    grant(&mut perms, p)
                }
            }
        }
    }
    for (from, to) in [
        ("printers:control", "printers:clear_plate"),
        ("library:upload", "makerworld:view"),
        ("library:upload", "makerworld:import"),
        ("library:read", "makerworld:view"),
        ("inventory:read", "inventory:forecast_read"),
        ("inventory:update", "inventory:forecast_write"),
        ("library:read_own", "pipelines:read"),
        ("settings:read", "pipelines:read"),
    ] {
        if perms.iter().any(|p| p == from) {
            grant(&mut perms, to)
        }
    }
    perms
}

fn grant(perms: &mut Vec<String>, p: &str) {
    if !perms.iter().any(|v| v == p) {
        perms.push(p.into());
    }
}

/// Create missing built-in groups and migrate legacy installations atomically.
pub async fn seed(app: &App) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    credentials::prune(&mut tx).await?;
    let groups = tx.list("groups").await?;
    let mut created = false;
    for &(name, description, permissions) in DEFAULTS {
        if !groups.iter().any(|g| g["name"] == name) {
            let perms = if name == "Administrators" {
                all().collect()
            } else {
                permissions.to_vec()
            };
            tx.insert(
                "groups",
                json!({"name":name,"description":description,"permissions":perms,"is_system":true}),
            )
            .await?;
            created = true;
        }
    }
    for g in groups {
        let name = required(&g, "name")?;
        let original: Vec<String> = serde_json::from_value(g["permissions"].clone())?;
        let next = migrate(name, original);
        if g["permissions"] != json!(next) {
            tx.update("groups", id(&g)?, json!({"permissions":next}))
                .await?;
        }
    }
    if created {
        let groups = tx.list("groups").await?;
        let memberships: HashSet<_> = tx
            .list("user_groups")
            .await?
            .iter()
            .filter_map(|m| m["user_id"].as_i64())
            .collect();
        for user in tx.list("users").await? {
            let uid = id(&user)?;
            if memberships.contains(&uid) {
                continue;
            }
            let name = if user["role"] == "admin" {
                "Administrators"
            } else {
                "Operators"
            };
            let group = groups
                .iter()
                .find(|g| g["name"] == name)
                .ok_or_else(|| ApiError::internal("Missing default group"))?;
            tx.insert("user_groups", json!({"group_id":id(group)?,"user_id":uid}))
                .await?;
        }
    }
    tx.commit().await?;
    retry_calibration_cleanup(app).await;
    Ok(())
}
