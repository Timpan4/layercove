//! A drying cycle may outlive its worker. Persist the request before delivery
//! and require an observed cycle end or a low humidity reading before rearming.
use super::*;
use scheduler::Commands;

const META: &str = "app_metadata";

fn key(pid: i64, unit: &Value) -> Value {
    json!({"key":format!("queue_drying:{pid}:{}",unit["id"])})
}
fn running(unit: &Value) -> bool {
    unit["dry_time"].as_i64().is_some_and(|n| n > 0)
}

fn preset(kind: &str, module: &str, custom: &Value) -> Option<(i64, i64)> {
    if custom.as_object().is_some_and(|m| !m.is_empty()) {
        let p = &custom[kind];
        let temp = p[module].as_i64().filter(|n| (45..=85).contains(n))?;
        let hours = p[format!("{module}_hours")]
            .as_i64()
            .unwrap_or(12)
            .clamp(1, 24);
        return Some((temp, hours));
    }
    match (kind, module) {
        ("PLA", _) => Some((45, 12)),
        ("PETG", _) | ("TPU" | "ABS" | "ASA" | "PC" | "PA" | "PVA", "n3f") => Some((65, 12)),
        ("TPU", "n3s") => Some((75, 18)),
        ("ABS" | "ASA" | "PC", "n3s") => Some((80, 8)),
        ("PA", "n3s") => Some((85, 12)),
        ("PVA", "n3s") => Some((85, 18)),
        _ => None,
    }
}

struct Config {
    thresholds: Value,
    default: i64,
    presets: Value,
    queue: bool,
    ambient: bool,
    print: bool,
    block: bool,
    plate: bool,
}
impl Config {
    async fn load(app: &App) -> ApiResult<Self> {
        let thresholds: Value = app
            .db
            .setting("ams_humidity_thresholds")
            .await?
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        let fallback = app
            .db
            .setting("ams_humidity_fair")
            .await?
            .and_then(|s| s.parse().ok())
            .unwrap_or(60);
        let default = thresholds["default"].as_i64().unwrap_or(fallback);
        let presets = app
            .db
            .setting("drying_presets")
            .await?
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        Ok(Self {
            thresholds,
            default,
            presets,
            queue: material::enabled(app, "queue_drying_enabled").await?,
            ambient: material::enabled(app, "ambient_drying_enabled").await?,
            print: material::enabled(app, "print_drying_enabled").await?,
            block: material::enabled(app, "queue_drying_block").await?,
            plate: material::enabled(app, "require_plate_clear").await?,
        })
    }
    fn plan(&self, unit: &Value, printing: bool) -> Option<(bool, Value)> {
        let module = text(&unit["module_type"]);
        if !matches!(module, "n3f" | "n3s")
            || !matches!(unit["id"].as_i64(), Some(0..=3 | 128..=135))
        {
            return None;
        }
        let humidity = unit["humidity_raw"]
            .as_i64()
            .or_else(|| unit["humidity"].as_i64())
            .filter(|h| (0..=100).contains(h))?;
        let mut threshold = 100;
        let mut temp = 85;
        let mut hours = 1;
        let mut filament = None;
        for tray in array(&unit["tray"]) {
            let Some(name) = text(&tray["tray_type"]).split_whitespace().next() else {
                continue;
            };
            let kind = name.to_ascii_uppercase();
            threshold = threshold.min(self.thresholds[&kind].as_i64().unwrap_or(self.default));
            let (target, duration) = preset(&kind, module, &self.presets)?;
            temp = temp.min(target);
            hours = hours.max(duration);
            filament.get_or_insert(kind);
        }
        if printing {
            temp -= 5;
        }
        // Do not increase the temperature to get past a provider's minimum.
        if temp < 45 {
            return None;
        }
        Some((
            humidity > threshold,
            json!({"ams_id":unit["id"],"temp":temp,"duration":hours,"filament":filament?,"rotate_tray":false}),
        ))
    }
}

pub(super) async fn check(app: &App, commands: &mut Commands) -> ApiResult<()> {
    let config = Config::load(app).await?;
    if !config.queue
        && !config.ambient
        && !app
            .db
            .list(META)
            .await?
            .iter()
            .any(|r| text(&r["key"]).starts_with("queue_drying:"))
    {
        return Ok(());
    }
    let pending = app.db.find(QUEUE, json!({"status":"pending"})).await?;
    for p in app
        .db
        .find("printers", json!({"is_active":true,"provider":"bambu"}))
        .await?
    {
        if app.shutdown.is_cancelled() {
            break;
        }
        let pid = id(&p)?;
        let status = app.status(pid).await?;
        if !material::fresh(&status) || status["supports_drying"] != true {
            continue;
        }
        let printing = matches!(text(&status["state"]), "RUNNING" | "PAUSE");
        let jobs = || pending.iter().filter(|r| r["printer_id"] == pid);
        let scheduled = jobs().any(|r| {
            r["manual_start"] == false
                && timestamp(text(&r["scheduled_time"])).is_some_and(|time| time > Utc::now())
        });
        let wanted = if printing {
            (config.queue || config.ambient)
                && config.print
                && status["supports_drying_while_printing"] == true
        } else {
            scheduler::ready(&p, &status)
                && (!config.plate || p["awaiting_plate_clear"] != true)
                && (config.ambient || (config.queue && scheduled))
        };
        for unit in array(&status["ams"]) {
            let key = key(pid, unit);
            if running(unit) {
                app.db
                    .update_where(
                        META,
                        json!({"key":key["key"],"value":"requested"}),
                        json!({"value":"active"}),
                    )
                    .await?;
                if !wanted && !printing {
                    stop(app, pid, unit, commands).await?;
                }
                continue;
            }
            let Some((high, payload)) = config.plan(unit, printing) else {
                continue;
            };
            if !high {
                app.db.delete_where(META, key).await?;
                continue;
            }
            if !wanted
                || !array(&unit["dry_sf_reason"]).is_empty()
                || (!printing && config.block && jobs().next().is_some())
            {
                continue;
            }
            let mut tx = app.db.begin().await?;
            if !printing
                && tx
                    .one(QUEUE, json!({"printer_id":pid,"status":"printing"}))
                    .await?
                    .is_some()
            {
                continue;
            }
            if let Some(record) = tx.one(META, key.clone()).await? {
                if record["value"] == "active" {
                    tx.update(META, id(&record)?, json!({"value":"finished"}))
                        .await?;
                    tx.commit().await?;
                }
                continue;
            }
            tx.upsert(META, key, json!({"value":"requested"})).await?;
            tx.commit().await?;
            let app = app.clone();
            commands.spawn(async move {
                app.command(pid, "drying/start", payload).await?;
                Ok(())
            });
        }
    }
    Ok(())
}

pub(super) async fn stop(
    app: &App,
    pid: i64,
    unit: &Value,
    commands: &mut Commands,
) -> ApiResult<()> {
    if !running(unit) {
        return Ok(());
    }
    let mut tx = app.db.begin().await?;
    let Some(row) = tx.one(META, key(pid, unit)).await? else {
        return Ok(());
    };
    if !matches!(text(&row["value"]), "requested" | "active") {
        return Ok(());
    }
    tx.update(META, id(&row)?, json!({"value":"stopping"}))
        .await?;
    tx.commit().await?;
    let app = app.clone();
    let payload = json!({"ams_id":unit["id"]});
    commands.spawn(async move {
        app.command(pid, "drying/stop", payload).await?;
        Ok(())
    });
    Ok(())
}
