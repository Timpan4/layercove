use super::*;
use std::{
    collections::BTreeMap,
    fs,
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
    sync::Arc,
};
use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};
use tokio::sync::Semaphore;

pub(super) fn format_bytes(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if value < 1024. {
            return format!("{value:.1} {unit}");
        }
        value /= 1024.;
    }
    format!("{value:.1} PB")
}

fn uptime(seconds: u64) -> String {
    let parts = [
        (seconds / 86400, "d"),
        (seconds / 3600 % 24, "h"),
        (seconds / 60 % 60, "m"),
    ];
    let value = parts
        .into_iter()
        .filter(|(n, _)| *n != 0)
        .map(|(n, unit)| format!("{n}{unit}"))
        .collect::<Vec<_>>()
        .join(" ");
    if value.is_empty() {
        "< 1m".into()
    } else {
        value
    }
}

fn percent(part: u64, total: u64) -> f64 {
    if total == 0 {
        0.
    } else {
        (part as f64 * 10000. / total as f64).round() / 100.
    }
}

pub(super) async fn ffmpeg(Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    let path = tokio::task::spawn_blocking(|| {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .map(|dir| dir.join("ffmpeg"))
            .chain(
                [
                    "/usr/bin/ffmpeg",
                    "/usr/local/bin/ffmpeg",
                    "/opt/homebrew/bin/ffmpeg",
                    "/snap/bin/ffmpeg",
                ]
                .map(PathBuf::from),
            )
            .find(|path| {
                let Ok(meta) = fs::metadata(path) else {
                    return false;
                };
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if meta.permissions().mode() & 0o111 == 0 {
                        return false;
                    }
                }
                meta.is_file()
            })
    })
    .await
    .map_err(|_| ApiError::internal("Cannot inspect ffmpeg installation"))?;
    Ok(Json(json!({"installed":path.is_some(),"path":path})))
}

pub(super) async fn appliance() -> Json<Value> {
    // Only the top-level locale is public. Read this fixed first-boot file
    // without invoking a shell or the host's configuration tools.
    static LOCALE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"^\s*locale\s*=\s*(?:"([a-zA-Z0-9._@-]+)"|'([a-zA-Z0-9._@-]+)')\s*(?:#.*)?$"#,
        )
        .unwrap()
    });
    let text = tokio::fs::read_to_string("/etc/bambuddy/local.toml")
        .await
        .unwrap_or_default();
    let locale = text
        .lines()
        .take_while(|line| !line.trim_start().starts_with('['))
        .find_map(|line| {
            let capture = LOCALE.captures(line)?;
            capture
                .get(1)
                .or_else(|| capture.get(2))
                .map(|m| m.as_str())
        });
    Json(json!({"locale":locale}))
}

pub(crate) fn network() -> Vec<Value> {
    let mut entries = Vec::new();
    for (name, data) in Networks::new_with_refreshed_list().iter() {
        if ["lo", "docker", "br-", "veth", "virbr"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            continue;
        }
        let mut alias = name.contains(':');
        for addr in data.ip_networks() {
            let IpAddr::V4(ip) = addr.addr else { continue };
            if addr.prefix > 32 || ip.is_loopback() || ip.is_link_local() {
                continue;
            }
            let mask = u32::MAX
                .checked_shl(32 - u32::from(addr.prefix))
                .unwrap_or_default();
            entries.push(json!({"name":name,"label":name,"ip":ip,"netmask":Ipv4Addr::from(mask),
                "subnet":format!("{}/{}",Ipv4Addr::from(ip.to_bits()&mask),addr.prefix),"is_alias":alias}));
            alias = true;
        }
    }
    entries.sort_by_cached_key(|v| {
        (
            v["name"].to_string(),
            v["is_alias"] == true,
            v["ip"].to_string(),
        )
    });
    entries
}

pub(super) async fn interfaces(Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    let interfaces = tokio::task::spawn_blocking(network)
        .await
        .map_err(|_| ApiError::internal("Cannot enumerate interfaces"))?;
    Ok(Json(json!({"interfaces":interfaces})))
}

fn category(path: &Path) -> (&'static str, &'static str) {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if path.starts_with("archive/library/thumbnails") {
        ("library_thumbnails", "Library Thumbnails")
    } else if path.starts_with("archive/library/files") {
        ("library_files", "Library Files")
    } else if path.starts_with("archive/library") {
        ("library_other", "Library Other")
    } else if path.starts_with("archive") {
        if name.contains("timelapse") {
            ("archive_timelapses", "Timelapses")
        } else if name.starts_with("thumbnail") {
            ("archive_thumbnails", "Thumbnails")
        } else {
            ("archive_files", "Archives")
        }
    } else if path.starts_with("virtual_printer/uploads/cache") {
        (
            "virtual_printer_upload_cache",
            "Virtual Printer Upload Cache",
        )
    } else if path.starts_with("virtual_printer/uploads") {
        ("virtual_printer_uploads", "Virtual Printer Uploads")
    } else if path.starts_with("virtual_printer/certs") {
        ("virtual_printer_certs", "Virtual Printer Certs")
    } else if path.starts_with("virtual_printer") {
        ("virtual_printer_other", "Virtual Printer Other")
    } else if path.starts_with("firmware") {
        ("downloads", "Downloads")
    } else if path.starts_with("plate_calibration") {
        ("plate_calibration", "Plate Calibration")
    } else {
        ("logs", "Logs")
    }
}

fn walk(root: &Path, mut visit: impl FnMut(&Path, u64)) -> u64 {
    let mut errors = 0;
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        let meta = match fs::symlink_metadata(&dir) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        if !meta.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            errors += 1;
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                errors += 1;
                continue;
            };
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(".layercove-restore-")
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                errors += 1;
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path())
            } else if meta.is_file() {
                visit(&entry.path(), meta.len())
            }
        }
    }
    errors
}

fn scan(base: &Path, db_bytes: u64) -> Value {
    let roots = [
        "archive",
        "logs",
        "plate_calibration",
        "virtual_printer",
        "firmware",
    ]
    .map(|p| base.join(p));
    let mut sizes = BTreeMap::new();
    let mut errors = 0;
    if db_bytes > 0 {
        sizes.insert(("database", "Database"), db_bytes);
    }
    for root in &roots {
        errors += walk(root, |path, bytes| {
            if let Ok(relative) = path.strip_prefix(base) {
                let value = sizes.entry(category(relative)).or_insert(0_u64);
                *value = value.saturating_add(bytes);
            }
        });
    }
    let total = sizes.values().copied().fold(0_u64, u64::saturating_add);
    let mut categories=sizes.into_iter().map(|((key,label),bytes)|json!({
        "key":key,"label":label,"bytes":bytes,"formatted":format_bytes(bytes),"percent_of_total":percent(bytes,total)
    })).collect::<Vec<_>>();
    categories.sort_by_key(|r| std::cmp::Reverse(r["bytes"].as_u64()));
    json!({"roots":roots,"total_bytes":total,"total_formatted":format_bytes(total),"categories":categories,
        "other_breakdown":[],"scan_errors":errors,"generated_at":crate::now()})
}

#[derive(Deserialize)]
pub(super) struct StorageQuery {
    #[serde(default)]
    refresh: bool,
    max_age_seconds: Option<i64>,
}

static SCANS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(1)));
const CACHE: &str = "_settings:storage_usage";

pub(super) async fn storage(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<StorageQuery>,
) -> Reply {
    actor.require("system:read")?;
    let max_age = q.max_age_seconds.unwrap_or(300).clamp(0, 3600);
    let permit = SCANS
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| ApiError::unavailable("Storage scan unavailable"))?;
    if !q.refresh
        && max_age > 0
        && let Some(raw) = app.db.setting(CACHE).await?
        && let Ok(mut snapshot) = serde_json::from_str::<Value>(&raw)
        && let Some(at) = snapshot["generated_at"].as_str().and_then(timestamp)
    {
        let ms = (Utc::now() - at).num_milliseconds();
        if (0..max_age * 1000).contains(&ms) {
            snapshot["cache"] = json!({"hit":true,"age_seconds":(ms as f64/10.).round()/100.,"max_age_seconds":max_age});
            return Ok(Json(snapshot));
        }
    }
    let (_, _, size) = app.db.engine_info().await?;
    let root = app.data_dir.clone();
    let (mut snapshot, _guard) = tokio::task::spawn_blocking(move || (scan(&root, size), permit))
        .await
        .map_err(|_| ApiError::internal("Storage scan failed"))?;
    app.db.set_setting(CACHE, &snapshot.to_string()).await?;
    snapshot["cache"] = json!({"hit":false,"age_seconds":0,"max_age_seconds":max_age});
    Ok(Json(snapshot))
}

pub(super) fn platform() -> Value {
    json!({"platform":System::name(),"platform_release":System::kernel_version(),
        "platform_version":System::long_os_version(),"architecture":std::env::consts::ARCH,
        "python_version":null,"runtime":"Rust"})
}

fn host(base: PathBuf, database: u64) -> ApiResult<Value> {
    let mut sys = System::new();
    sys.refresh_cpu_usage();
    let started = std::time::Instant::now();
    sys.refresh_memory();
    let init = Pid::from_u32(1);
    sys.refresh_processes(ProcessesToUpdate::Some(&[init]), true);
    let boot = sys
        .process(init)
        .map(|p| p.start_time())
        .filter(|&t| t != 0)
        .unwrap_or_else(System::boot_time);
    let boot_time = i64::try_from(boot)
        .ok()
        .and_then(|v| DateTime::from_timestamp(v, 0));
    let seconds = boot_time
        .map(|t| (Utc::now() - t).num_seconds().max(0).unsigned_abs())
        .unwrap_or_else(System::uptime);
    let mut system = platform();
    system["hostname"] = json!(System::host_name());
    system["uptime_seconds"] = json!(seconds);
    system["uptime_formatted"] = json!(uptime(seconds));
    system["boot_time"] = json!(boot_time);
    let (total, available, used) = (
        sys.total_memory(),
        sys.available_memory(),
        sys.used_memory(),
    );
    let mut archive = 0_u64;
    walk(&base.join("archive"), |_, size| {
        archive = archive.saturating_add(size)
    });
    let resolved = base.canonicalize()?;
    let disks = Disks::new_with_refreshed_list();
    let disk = disks
        .iter()
        .filter(|d| resolved.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count())
        .ok_or_else(|| ApiError::unavailable("Cannot determine data volume capacity"))?;
    let capacity = disk.total_space();
    let free = disk.available_space();
    let occupied = capacity.saturating_sub(free);
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.saturating_sub(started.elapsed()));
    sys.refresh_cpu_usage();
    Ok(json!({
        "app":{"version":crate::VERSION,"base_dir":base,"archive_dir":base.join("archive")},
        "system":system,
        "memory":{"total_bytes":total,"total_formatted":format_bytes(total),"available_bytes":available,"available_formatted":format_bytes(available),
            "used_bytes":used,"used_formatted":format_bytes(used),"percent_used":percent(used,total)},
        "cpu":{"count":sys.cpus().len(),"count_logical":sys.cpus().len(),"percent":sys.global_cpu_usage()},
        "storage":{"archive_size_bytes":archive,"archive_size_formatted":format_bytes(archive),
            "database_size_bytes":database,"database_size_formatted":format_bytes(database),
            "disk_total_bytes":capacity,"disk_total_formatted":format_bytes(capacity),"disk_used_bytes":occupied,
            "disk_used_formatted":format_bytes(occupied),"disk_free_bytes":free,"disk_free_formatted":format_bytes(free),
            "disk_percent_used":percent(occupied,capacity)}
    }))
}

pub(super) async fn counts(app: &App) -> ApiResult<Value> {
    let mut data = json!({});
    for (key, table) in [
        ("archives", "print_archives"),
        ("filaments", "filaments"),
        ("projects", "projects"),
        ("smart_plugs", "smart_plugs"),
    ] {
        data[key] = json!(app.db.count(table, json!({})).await?);
    }
    for status in ["completed", "failed", "printing"] {
        data[format!("archives_{status}")] = json!(
            app.db
                .count("print_archives", json!({"status":status}))
                .await?
        );
    }
    Ok(data)
}

pub(super) async fn info(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("system:read")?;
    let (engine, version, size) = app.db.engine_info().await?;
    let base = app.data_dir.clone();
    let mut result = tokio::task::spawn_blocking(move || host(base, size))
        .await
        .map_err(|_| ApiError::internal("System metrics unavailable"))??;
    let mut database = counts(&app).await?;
    let mut seconds = 0_u64;
    let mut grams = 0.;
    let columns = ["printer_id", "duration_seconds", "filament_used_grams"];
    for run in app
        .db
        .pick("print_log_entries", &columns, json!({}))
        .await?
    {
        if actor.printer_ids.is_some()
            && !run["printer_id"]
                .as_i64()
                .is_some_and(|id| actor.printer(id).is_ok())
        {
            continue;
        }
        seconds = seconds.saturating_add(run["duration_seconds"].as_u64().unwrap_or_default());
        grams += run["filament_used_grams"].as_f64().unwrap_or_default();
    }
    let mut connected = Vec::new();
    let mut total = 0;
    for printer in app.db.list("printers").await? {
        let pid = id(&printer)?;
        if actor.printer(pid).is_err() {
            continue;
        }
        total += 1;
        let status = app.status(pid).await?;
        if status["connected"] == true {
            connected.push(json!({"id":pid,"name":printer["name"],"state":status["state"],"model":printer["model"]}));
        }
    }
    database["engine"] = json!(match engine.as_str() {
        "sqlite" => "SQLite",
        "postgresql" => "PostgreSQL",
        other => other,
    });
    database["version"] = json!(version);
    database["printers"] = json!(total);
    database["total_print_time_seconds"] = json!(seconds);
    database["total_print_time_formatted"] = json!(uptime(seconds));
    database["total_filament_grams"] = json!((grams * 10.).round() / 10.);
    database["total_filament_kg"] = json!((grams / 10.).round() / 100.);
    result["database"] = database;
    result["printers"] =
        json!({"total":total,"connected":connected.len(),"connected_list":connected});
    Ok(Json(result))
}
