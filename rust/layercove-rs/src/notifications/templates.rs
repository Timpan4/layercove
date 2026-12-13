use super::*;
use std::sync::LazyLock;

const TEMPLATES: &str = "notification_templates";
const PREFS: &str = "user_email_preferences";
const PREFERENCE_KEYS: &[&str] = &[
    "notify_print_start",
    "notify_print_complete",
    "notify_print_failed",
    "notify_print_stopped",
];

// Copies of the legacy defaults and preview data are part of the API, including its order.
static DEFAULTS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("templates.json")).expect("built-in templates")
});
static SAMPLES: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("samples.json")).expect("template samples"));

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/notification-templates", list);
    r.get("/notification-templates/variables", variables);
    r.get("/notification-templates/{template_id}", show);
    r.put("/notification-templates/{template_id}", update);
    r.post("/notification-templates/{template_id}/reset", reset);
    r.post("/notification-templates/preview", preview);
    r.get("/user-notifications/preferences", preferences);
    r.put("/user-notifications/preferences", update_preferences);
}

pub(super) async fn seed(app: &App) -> ApiResult<()> {
    let rows = app.db.list(TEMPLATES).await?;
    if DEFAULTS
        .iter()
        .all(|d| rows.iter().any(|r| r["event_type"] == d["event_type"]))
    {
        return Ok(());
    }
    let mut tx = app.db.begin().await?;
    let rows = tx.list(TEMPLATES).await?;
    for default in DEFAULTS.iter() {
        if !rows
            .iter()
            .any(|row| row["event_type"] == default["event_type"])
        {
            tx.insert(TEMPLATES, default.clone()).await?;
        }
    }
    tx.commit().await
}

async fn list(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Response {
    actor.require("notification_templates:read")?;
    seed(&app).await?;
    let mut rows = app.db.list(TEMPLATES).await?;
    rows.sort_by_key(|r| r["id"].as_i64());
    Ok(Json(Value::Array(rows)))
}

async fn variables(Extension(actor): Extension<Actor>) -> Response {
    actor.require("notification_templates:read")?;
    Ok(Json(serde_json::from_str(include_str!("variables.json"))?))
}

async fn get(app: &App, tid: i64) -> ApiResult<Value> {
    seed(app).await?;
    app.db
        .one(TEMPLATES, json!({"id":tid}))
        .await?
        .ok_or_else(|| ApiError::not_found("Template not found"))
}

async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
) -> Response {
    actor.require("notification_templates:read")?;
    Ok(Json(get(&app, tid).await?))
}

async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("notification_templates:update")?;
    let row = get(&app, tid).await?;
    let mut changes = json!({});
    for (field, max) in [("title_template", 200), ("body_template", 2000)] {
        if !input[field].is_null() {
            text_field(&input, field, max)?;
            changes[field] = input[field].clone();
        }
    }
    if changes == json!({}) {
        return Ok(Json(row));
    }
    Ok(Json(app.db.update(TEMPLATES, tid, changes).await?))
}

async fn reset(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(tid): Path<i64>,
) -> Response {
    actor.require("notification_templates:update")?;
    let row = get(&app, tid).await?;
    let default = DEFAULTS
        .iter()
        .find(|d| d["event_type"] == row["event_type"])
        .ok_or_else(|| ApiError::internal("Default template not found"))?;
    Ok(Json(
        app.db
            .update(
                TEMPLATES,
                tid,
                fields(default, &["title_template", "body_template"]),
            )
            .await?,
    ))
}

fn render(template: &str, data: &Value) -> String {
    static PLACEHOLDER: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\{([a-z_]+)\}").expect("placeholder syntax"));
    PLACEHOLDER
        .replace_all(template, |caps: &regex::Captures<'_>| {
            match &data[&caps[1]] {
                Value::String(s) => s.clone(),
                v if v.is_boolean() || v.is_number() => v.to_string(),
                _ => String::new(),
            }
        })
        .into_owned()
}

async fn preview(Extension(actor): Extension<Actor>, Json(input): Json<Value>) -> Response {
    actor.require("notification_templates:read")?;
    let data = &SAMPLES[required(&input, "event_type")?];
    let title = input["title_template"]
        .as_str()
        .ok_or_else(|| ApiError::invalid("Missing title_template"))?;
    let body = input["body_template"]
        .as_str()
        .ok_or_else(|| ApiError::invalid("Missing body_template"))?;
    Ok(Json(
        json!({"title":render(title,data),"body":render(body,data)}),
    ))
}

pub(super) async fn message(app: &App, kind: &str, data: &Value) -> ApiResult<(String, String)> {
    let key = match kind {
        "ams_ht_humidity_high" => "ams_humidity_high",
        "ams_ht_temperature_high" => "ams_temperature_high",
        _ => kind,
    };
    let custom = app.db.one(TEMPLATES, json!({"event_type":key})).await?;
    let template = custom
        .as_ref()
        .or_else(|| DEFAULTS.iter().find(|d| d["event_type"] == key))
        .ok_or_else(|| ApiError::internal("Unknown notification template"))?;
    Ok((
        render(string(template, "title_template"), data),
        render(string(template, "body_template"), data),
    ))
}

async fn preferences(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Response {
    actor.require("notifications:user_email")?;
    if let Some(uid) = actor.user_id
        && let Some(row) = app.db.one(PREFS, json!({"user_id":uid})).await?
    {
        return Ok(Json(fields(&row, PREFERENCE_KEYS)));
    }
    Ok(Json(
        json!({"notify_print_start":true,"notify_print_complete":true,"notify_print_failed":true,"notify_print_stopped":true}),
    ))
}

async fn update_preferences(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    actor.require("notifications:user_email")?;
    let uid = actor.user_id.ok_or_else(|| {
        ApiError::bad("Authentication must be enabled to save user notification preferences")
    })?;
    let user = app.db.get("users", uid).await?;
    if string(&user, "email").is_empty() {
        return Err(ApiError::bad(
            "User must have an email address to receive notifications",
        ));
    }
    if PREFERENCE_KEYS.iter().any(|k| !input[*k].is_boolean()) {
        return Err(ApiError::invalid("Four boolean preferences are required"));
    }
    let row = app
        .db
        .upsert(
            PREFS,
            json!({"user_id":uid}),
            fields(&input, PREFERENCE_KEYS),
        )
        .await?;
    Ok(Json(fields(&row, PREFERENCE_KEYS)))
}

pub(super) async fn user_email(app: &App, kind: &str, uid: i64, vars: &Value) -> ApiResult<()> {
    let key = format!("notify_{kind}");
    if !PREFERENCE_KEYS.contains(&key.as_str())
        || !setting(app, "advanced_auth_enabled")
            .await?
            .eq_ignore_ascii_case("true")
        || setting(app, "user_notifications_enabled")
            .await?
            .eq_ignore_ascii_case("false")
    {
        return Ok(());
    }
    if let Some(pref) = app.db.one(PREFS, json!({"user_id":uid})).await?
        && pref[&key] != true
    {
        return Ok(());
    }
    let Some(user) = app.db.one("users", json!({"id":uid})).await? else {
        return Ok(());
    };
    let address = string(&user, "email");
    if address.is_empty() {
        return Ok(());
    }
    let mut data = vars.clone();
    data["username"] = user["username"].clone();
    let (title, body) = message(app, &format!("user_{kind}"), &data).await?;
    crate::auth::send_email(app, address, &title, &body).await
}
