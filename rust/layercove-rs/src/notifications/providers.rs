use super::*;
use std::collections::HashMap;

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/notifications", list);
    r.post("/notifications", create);
    r.post("/notifications/test-config", test_config);
    r.post("/notifications/test-all", test_all);
    r.get("/notifications/logs", logs);
    r.get("/notifications/logs/stats", stats);
    r.delete("/notifications/logs", clear);
    r.get("/notifications/{provider_id}", show);
    r.patch("/notifications/{provider_id}", update);
    r.delete("/notifications/{provider_id}", delete);
    r.post("/notifications/{provider_id}/test", test);
}

const KINDS: &[&str] = &[
    "callmebot",
    "ntfy",
    "pushover",
    "telegram",
    "email",
    "discord",
    "webhook",
    "homeassistant",
];
pub(super) const EVENTS: &[&str] = &[
    "print_start",
    "print_complete",
    "print_failed",
    "print_stopped",
    "print_progress",
    "print_missing_spool_assignment",
    "printer_offline",
    "printer_error",
    "ai_failure_detection",
    "filament_low",
    "maintenance_due",
    "ams_humidity_high",
    "ams_temperature_high",
    "ams_ht_humidity_high",
    "ams_ht_temperature_high",
    "plate_not_empty",
    "bed_cooled",
    "first_layer_complete",
    "queue_job_added",
    "queue_job_assigned",
    "queue_job_started",
    "queue_job_waiting",
    "queue_job_skipped",
    "queue_job_failed",
    "queue_completed",
    "stock_reorder_alert",
    "stock_break_alert",
];
const CONFIG_FIELDS: &[&str] = &[
    "phone",
    "apikey",
    "server",
    "topic",
    "auth_token",
    "event_priorities",
    "user_key",
    "app_token",
    "priority",
    "bot_token",
    "chat_id",
    "smtp_server",
    "smtp_port",
    "username",
    "password",
    "from_email",
    "to_email",
    "use_tls",
    "auth_enabled",
    "security",
    "webhook_url",
    "auth_header",
    "payload_format",
    "field_title",
    "field_message",
    "service",
];
const SECRETS: &[&str] = &[
    "apikey",
    "auth_token",
    "user_key",
    "app_token",
    "bot_token",
    "password",
    "webhook_url",
    "auth_header",
];

fn config(row: &Value) -> ApiResult<Value> {
    let data = match &row["config"] {
        Value::String(s) => serde_json::from_str::<Value>(s)
            .map_err(|_| ApiError::bad("Invalid provider configuration"))?,
        other => other.clone(),
    };
    if !data.is_object() {
        return Err(ApiError::invalid("config must be an object"));
    }
    Ok(data)
}

pub(super) fn decrypted(app: &App, row: &Value) -> ApiResult<Value> {
    let mut cfg = config(row)?;
    for &key in SECRETS {
        if let Some(s) = cfg[key].as_str()
            && s.starts_with("fernet:")
        {
            cfg[key] = json!(app.decrypt(s)?);
        }
    }
    Ok(cfg)
}

fn encode(app: &App, raw: &Value, old: &Value) -> ApiResult<String> {
    if !raw.is_object() {
        return Err(ApiError::invalid("config must be an object"));
    }
    let mut cfg = fields(raw, CONFIG_FIELDS);
    // A masked credential belongs to its original endpoint. Changing the
    // destination must never forward an existing secret to another server.
    for (secret, endpoint) in [
        ("auth_token", "server"),
        ("auth_header", "webhook_url"),
        ("password", "smtp_server"),
    ] {
        if cfg[secret] == MASK && cfg[endpoint] != MASK && cfg[endpoint] != old[endpoint] {
            return Err(ApiError::invalid(
                "Re-enter credentials for the new destination",
            ));
        }
    }
    if let Some(server) = cfg["server"].as_str().filter(|s| !s.is_empty()) {
        let server = devices::url(server)?;
        if server.query().is_some() || server.fragment().is_some() {
            return Err(ApiError::invalid("Invalid notification server"));
        }
    }
    for &key in SECRETS {
        if cfg[key] == MASK {
            if old[key].is_null() {
                return Err(ApiError::invalid("Missing saved secret"));
            }
            cfg[key] = if let Some(value) = old[key].as_str().filter(|v| !v.starts_with("fernet:"))
            {
                json!(app.encrypt(value)?)
            } else {
                old[key].clone()
            };
        } else if let Some(s) = cfg[key].as_str()
            && !s.is_empty()
        {
            cfg[key] = json!(app.encrypt(s)?);
        } else if !cfg[key].is_null() && !cfg[key].is_string() {
            return Err(ApiError::invalid("Invalid provider credentials"));
        }
    }
    Ok(cfg.to_string())
}

fn public(mut row: Value) -> ApiResult<Value> {
    let mut cfg = fields(&config(&row)?, CONFIG_FIELDS);
    for &key in SECRETS {
        if !cfg[key].is_null() && cfg[key] != "" {
            cfg[key] = json!(MASK)
        }
    }
    row["config"] = cfg;
    if let Some(raw) = row["config"]["server"].as_str()
        && let Ok(url) = url::Url::parse(raw)
        && (!url.username().is_empty() || url.password().is_some() || url.query().is_some())
    {
        row["config"]["server"] = json!(MASK);
    }
    if let Some(m) = row.as_object_mut() {
        m.remove("on_stock_reorder_alert");
        m.remove("on_stock_break_alert");
    }
    scrub_error(&mut row, "last_error");
    Ok(row)
}

fn scrub_error(row: &mut Value, key: &str) {
    // Older versions saved HTTP exceptions verbatim, sometimes including URL credentials.
    let msg = string(row, key).to_ascii_lowercase();
    if [
        "://",
        "authorization",
        "token=",
        "apikey=",
        "password=",
        "bearer ",
    ]
    .iter()
    .any(|k| msg.contains(k))
    {
        row[key] = json!("Notification delivery failed");
    }
}

fn changes(app: &App, input: &Value, old: Option<&Value>) -> ApiResult<Value> {
    if !input.is_object() {
        return Err(ApiError::invalid("Provider must be an object"));
    }
    let mut v = fields(
        input,
        &[
            "name",
            "provider_type",
            "enabled",
            "printer_id",
            "quiet_hours_enabled",
            "quiet_hours_start",
            "quiet_hours_end",
            "daily_digest_enabled",
            "daily_digest_time",
        ],
    );
    if old.is_none() || input.get("name").is_some() {
        text_field(input, "name", 100)?;
    }
    if (old.is_none() || input.get("provider_type").is_some())
        && !KINDS.contains(&string(input, "provider_type"))
    {
        return Err(ApiError::invalid("Invalid provider_type"));
    }
    if old.is_none() || input.get("config").is_some() {
        let previous = old
            .filter(|r| {
                input.get("provider_type").is_none() || r["provider_type"] == input["provider_type"]
            })
            .map(config)
            .transpose()?
            .unwrap_or_default();
        v["config"] = json!(encode(app, &input["config"], &previous)?);
    } else if old.is_some_and(|o| {
        v.get("provider_type").is_some() && o["provider_type"] != v["provider_type"]
    }) {
        return Err(ApiError::invalid("A new provider type requires config"));
    }
    for &kind in EVENTS {
        let field = format!("on_{kind}");
        if let Some(flag) = input.get(&field) {
            if !flag.is_boolean() {
                return Err(ApiError::invalid(format!("Invalid {field}")));
            }
            v[field] = flag.clone();
        }
    }
    for k in ["quiet_hours_enabled", "daily_digest_enabled", "enabled"] {
        if v.get(k).is_some_and(|v| !v.is_boolean()) {
            return Err(ApiError::invalid(format!("Invalid {k}")));
        }
    }
    for k in ["quiet_hours_start", "quiet_hours_end", "daily_digest_time"] {
        time_field(&mut v, k, false)?;
    }
    Ok(v)
}

async fn get(app: &App, actor: &Actor, pid: i64) -> ApiResult<Value> {
    let row = app
        .db
        .one(PROVIDERS, json!({"id":pid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Notification provider not found"))?;
    printer_scope(actor, &row)?;
    Ok(row)
}

async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("notifications:read")?;
    let mut rows = app.db.list(PROVIDERS).await?;
    rows.sort_by(|a, b| {
        string(b, "created_at")
            .cmp(string(a, "created_at"))
            .then(b["id"].as_i64().cmp(&a["id"].as_i64()))
    });
    Ok(Json(Value::Array(
        rows.into_iter()
            .filter(|r| printer_scope(&actor, r).is_ok())
            .map(public)
            .collect::<ApiResult<_>>()?,
    )))
}

async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("notifications:create")?;
    let v = changes(&app, &input, None)?;
    let mut tx = app.db.begin().await?;
    validate_printer(&mut tx, &actor, &v).await?;
    let row = tx.insert(PROVIDERS, v).await?;
    tx.commit().await?;
    Ok(Json(public(row)?))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("notifications:read")?;
    Ok(Json(public(get(&app, &actor, pid).await?)?))
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("notifications:update")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(PROVIDERS, pid).await?;
    printer_scope(&actor, &row)?;
    let change = changes(&app, &input, Some(&row))?;
    if change.get("printer_id").is_some() {
        validate_printer(&mut tx, &actor, &change).await?;
    }
    let updated = if change == json!({}) {
        row
    } else {
        tx.update(PROVIDERS, pid, change).await?
    };
    tx.commit().await?;
    Ok(Json(public(updated)?))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("notifications:delete")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(PROVIDERS, pid).await?;
    printer_scope(&actor, &row)?;
    tx.delete(PROVIDERS, pid).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"message":format!("Notification provider '{}' deleted",string(&row,"name"))}),
    ))
}

async fn test_config(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("notifications:create")?;
    if !KINDS.contains(&string(&input, "provider_type")) || !input["config"].is_object() {
        return Err(ApiError::invalid("Invalid provider configuration"));
    }
    let row = json!({"provider_type":input["provider_type"],"config":encode(&app,&input["config"],&Value::Null)?});
    Ok(Json(delivery::test(&app, &row).await?))
}

async fn test(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("notifications:update")?;
    Ok(Json(
        delivery::test(&app, &get(&app, &actor, pid).await?).await?,
    ))
}

async fn test_all(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("notifications:update")?;
    let mut results = vec![];
    for row in app.db.find(PROVIDERS, json!({"enabled":true})).await? {
        if printer_scope(&actor, &row).is_err() {
            continue;
        }
        let mut result = delivery::test(&app, &row).await?;
        merge(
            &mut result,
            json!({"provider_id":row["id"],"provider_name":row["name"],"provider_type":row["provider_type"]}),
        );
        results.push(result);
    }
    let success = results.iter().filter(|r| r["success"] == true).count();
    Ok(Json(
        json!({"tested":results.len(),"success":success,"failed":results.len()-success,"results":results}),
    ))
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Filters {
    days: Option<i64>,
    limit: Option<usize>,
    offset: usize,
    provider_id: Option<i64>,
    event_type: Option<String>,
    success: Option<bool>,
}
async fn history(
    app: &App,
    actor: &Actor,
    filters: Filters,
    paginate: bool,
) -> ApiResult<Vec<Value>> {
    actor.require("notifications:read")?;
    let days = filters.days.unwrap_or(7);
    let limit = filters.limit.unwrap_or(100);
    if !(1..=90).contains(&days) || !(1..=500).contains(&limit) {
        return Err(ApiError::invalid("Invalid days or limit"));
    }
    let mut conditions = json!({});
    if let Some(pid) = filters.provider_id {
        conditions["provider_id"] = json!(pid)
    }
    if let Some(success) = filters.success {
        conditions["success"] = json!(success)
    }
    if let Some(kind) = filters.event_type {
        conditions["event_type"] = json!(kind)
    }
    let mut logs = app.db.find(LOGS, conditions).await?;
    let cutoff = Utc::now() - chrono::Duration::days(days);
    logs.retain(|row| {
        printer_scope(actor, row).is_ok()
            && parse_time(&row["created_at"]).is_some_and(|t| t >= cutoff)
    });
    if paginate {
        logs.sort_by(|a, b| {
            string(b, "created_at")
                .cmp(string(a, "created_at"))
                .then(b["id"].as_i64().cmp(&a["id"].as_i64()))
        });
        logs = logs.into_iter().skip(filters.offset).take(limit).collect();
    }
    let providers: HashMap<_, _> = app
        .db
        .list(PROVIDERS)
        .await?
        .into_iter()
        .map(|row| (row["id"].as_i64(), row))
        .collect();
    for row in &mut logs {
        let provider = providers
            .get(&row["provider_id"].as_i64())
            .unwrap_or(&Value::Null);
        row["provider_name"] = provider["name"].clone();
        row["provider_type"] = provider["provider_type"].clone();
        scrub_error(row, "error_message");
    }
    Ok(logs)
}

async fn logs(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filters): Query<Filters>,
) -> Response {
    Ok(Json(Value::Array(
        history(&app, &actor, filters, true).await?,
    )))
}

#[derive(Deserialize)]
struct Days {
    days: Option<i64>,
    older_than_days: Option<i64>,
}

async fn stats(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(days): Query<Days>,
) -> Response {
    let logs = history(
        &app,
        &actor,
        Filters {
            days: days.days,
            ..Default::default()
        },
        false,
    )
    .await?;
    let mut types = HashMap::<&str, usize>::new();
    let mut providers = HashMap::<&str, usize>::new();
    let mut success = 0;
    for row in &logs {
        if row["success"] == true {
            success += 1;
        }
        *types.entry(string(row, "event_type")).or_default() += 1;
        if let Some(name) = row["provider_name"].as_str() {
            *providers.entry(name).or_default() += 1;
        }
    }
    Ok(Json(
        json!({"total":logs.len(),"success_count":success,"failure_count":logs.len()-success,"by_event_type":types,"by_provider":providers}),
    ))
}

async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(days): Query<Days>,
) -> Response {
    actor.require("notifications:delete")?;
    let days = days.older_than_days.unwrap_or(30);
    let cutoff = chrono::Duration::try_days(days)
        .filter(|_| days > 0)
        .and_then(|d| Utc::now().checked_sub_signed(d))
        .ok_or_else(|| ApiError::invalid("Invalid older_than_days"))?;
    let mut tx = app.db.begin().await?;
    let mut count = 0;
    for row in tx.list(LOGS).await? {
        if printer_scope(&actor, &row).is_ok()
            && parse_time(&row["created_at"]).is_some_and(|t| t < cutoff)
        {
            tx.delete(LOGS, id(&row)?).await?;
            count += 1;
        }
    }
    tx.commit().await?;
    Ok(Json(
        json!({"deleted":count,"message":format!("Deleted {count} logs older than {days} days")}),
    ))
}
