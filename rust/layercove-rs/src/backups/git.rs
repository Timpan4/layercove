use super::{
    collect, lease,
    provider::{Commit, Target, valid_branch},
    require,
    schedule::git_run,
};
use crate::{Actor, ApiError, ApiResult, App, fields, id, now};
use axum::{
    Extension, Json,
    extract::{Query, rejection::JsonRejection},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs::File;

const CONFIG: &str = "github_backup_config";
const LOGS: &str = "github_backup_logs";
const LOCK: &str = ".git-backup.lock";
const PERMISSION: &str = "github:backup";

pub(super) fn routes(r: &mut laravel::routing::Router) {
    r.get("/github-backup/config", get);
    r.post("/github-backup/config", save);
    r.patch("/github-backup/config", patch);
    r.delete("/github-backup/config", delete);
    r.post("/github-backup/test", test);
    r.post("/github-backup/test-stored", test_stored);
    r.post("/github-backup/run", run);
    r.get("/github-backup/status", status);
    r.get("/github-backup/logs", logs);
    r.delete("/github-backup/logs", clear);
}

type Input = Result<Json<Value>, JsonRejection>;

fn invalid(key: &str) -> ApiError {
    ApiError::structured(
        422,
        json!([{"loc":["body",key],"msg":"Missing or invalid field","type":"value_error"}]),
    )
}

fn body(input: Input) -> ApiResult<Value> {
    let Json(value) = input.map_err(|_| invalid("body"))?;
    if !value.is_object() {
        return Err(invalid("body"));
    }
    Ok(value)
}

fn string<'a>(input: &'a Value, key: &str) -> ApiResult<&'a str> {
    input[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
        .ok_or_else(|| invalid(key))
}

fn target(config: &Value) -> ApiResult<Target> {
    Target::parse(
        string(config, "repository_url")?,
        string(config, "provider")?,
        config["allow_insecure_http"] == true,
    )
}

fn token(app: &App, config: &Value) -> ApiResult<String> {
    let encrypted = config["access_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::bad("No access token configured"))?;
    app.decrypt(encrypted)
        .map_err(|_| ApiError::bad("Cannot decrypt stored access token"))
}

fn response(config: &Value) -> Value {
    let mut result = fields(
        config,
        &[
            "id",
            "repository_url",
            "branch",
            "provider",
            "schedule_enabled",
            "schedule_type",
            "backup_kprofiles",
            "backup_cloud_profiles",
            "backup_settings",
            "backup_spools",
            "backup_archives",
            "allow_insecure_http",
            "enabled",
            "last_backup_at",
            "last_backup_status",
            "last_backup_message",
            "last_backup_commit_sha",
            "next_scheduled_run",
            "created_at",
            "updated_at",
        ],
    );
    result["has_token"] = json!(
        config["access_token"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    result
}

fn missing() -> ApiError {
    ApiError::not_found("No configuration found")
}

async fn config(app: &App) -> ApiResult<Option<Value>> {
    app.db.one(CONFIG, json!({})).await
}

async fn get(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    Ok(Json(
        config(&app)
            .await?
            .as_ref()
            .map(response)
            .unwrap_or(Value::Null),
    ))
}

async fn lock(app: &App) -> ApiResult<File> {
    lease(app, LOCK)
        .await?
        .ok_or_else(|| ApiError::conflict("A backup operation is already running"))
}

async fn save(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    input: Input,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    store(&app, body(input)?, false).await.map(Json)
}

async fn patch(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    input: Input,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    store(&app, body(input)?, true).await.map(Json)
}

async fn store(app: &App, input: Value, partial: bool) -> ApiResult<Value> {
    let _guard = lock(app).await?;
    let old = config(app).await?;
    let mut changes = json!({});
    let defaults = json!({
        "repository_url":"","access_token":"","branch":"main","provider":"github",
        "allow_insecure_http":false,"schedule_enabled":false,"schedule_type":"daily",
        "backup_kprofiles":true,"backup_cloud_profiles":true,"backup_settings":false,
        "backup_spools":false,"backup_archives":false,"enabled":true
    });
    let base = if partial {
        old.as_ref().ok_or_else(missing)?
    } else {
        &defaults
    };
    let mut merged = base.clone();
    for (field, default) in defaults.as_object().expect("static config object") {
        if partial && input.get(field).is_none() {
            continue;
        }
        let value = input.get(field).unwrap_or(default);
        if default.is_boolean() && !value.is_boolean() {
            return Err(invalid(field));
        }
        if default.is_string() {
            let s = value.as_str().ok_or_else(|| invalid(field))?;
            if s.trim().is_empty() || s.chars().any(char::is_control) {
                return Err(invalid(field));
            }
        }
        let value = if field == "repository_url" {
            json!(
                value
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .trim_end_matches('/')
            )
        } else {
            value.clone()
        };
        changes[field] = value.clone();
        merged[field] = value;
    }
    if !valid_branch(string(&merged, "branch")?) {
        return Err(invalid("branch"));
    }
    let schedule = string(&merged, "schedule_type")?;
    if !matches!(schedule, "hourly" | "daily" | "weekly") {
        return Err(invalid("schedule_type"));
    }
    if changes.get("schedule_type").is_some() || changes.get("schedule_enabled").is_some() {
        changes["next_scheduled_run"] =
            json!((merged["schedule_enabled"] == true).then(|| git_run(schedule)));
    }
    let changed_target = ["repository_url", "access_token", "provider"]
        .iter()
        .any(|key| changes.get(key).is_some());
    if changed_target || changes.get("allow_insecure_http").is_some() {
        let proposed = target(&merged)?;
        if changed_target {
            let credential = if let Some(token) = changes["access_token"].as_str() {
                token.to_owned()
            } else {
                let stored = old.as_ref().ok_or_else(missing)?;
                if !proposed.same_origin(&target(stored)?) {
                    return Err(ApiError::bad(
                        "Provide a new access token when changing Git hosts",
                    ));
                }
                token(app, stored)?
            };
            let problem =
                |message: String| ApiError::bad(format!("Cannot verify repository: {message}"));
            let session = proposed.connect(&credential).await.map_err(problem)?;
            let probe = session.probe().await.map_err(problem)?;
            probe.require_private().map_err(ApiError::bad)?;
            changes["access_token"] = json!(app.encrypt(&credential)?);
        }
    }
    changes["updated_at"] = json!(now());
    let mut tx = app.db.begin().await?;
    if tx.one(CONFIG, json!({})).await? != old {
        return Err(ApiError::conflict("Backup configuration changed"));
    }
    let saved = match old {
        Some(value) => tx.update(CONFIG, id(&value)?, changes).await?,
        None => tx.insert(CONFIG, changes).await?,
    };
    tx.commit().await?;
    Ok(response(&saved))
}

async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    let _guard = lock(&app).await?;
    let mut tx = app.db.begin().await?;
    let cfg = tx.one(CONFIG, json!({})).await?.ok_or_else(missing)?;
    tx.delete_where(LOGS, json!({"config_id":id(&cfg)?}))
        .await?;
    tx.delete(CONFIG, id(&cfg)?).await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"Configuration deleted"})))
}

async fn probe(target: Target, token: &str) -> Json<Value> {
    let result = async { target.connect(token).await?.probe().await }.await;
    Json(match result {
        Ok(probe) => probe.response,
        Err(message) => {
            json!({"success":false,"message":message,"repo_name":null,"permissions":null,"is_private":null})
        }
    })
}

async fn test(Extension(actor): Extension<Actor>, input: Input) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    let input = body(input)?;
    let url = string(&input, "repo_url")?;
    let token = string(&input, "token")?;
    let provider = match input.get("provider") {
        None => "github",
        Some(_) => string(&input, "provider")?,
    };
    Ok(probe(Target::parse(url, provider, true)?, token).await)
}

async fn test_stored(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    let cfg = config(&app).await?.ok_or_else(missing)?;
    Ok(probe(target(&cfg)?, &token(&app, &cfg)?).await)
}

async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    let cfg = config(&app).await?.unwrap_or(Value::Null);
    let running = !cfg.is_null()
        && lease(&app, LOCK).await?.is_none()
        && app
            .db
            .one(LOGS, json!({"config_id":id(&cfg)?,"status":"running"}))
            .await?
            .is_some();
    Ok(Json(
        json!({"configured":!cfg.is_null(),"enabled":cfg["enabled"]==true,
        "is_running":running,"progress":running.then_some("Backing up profiles..."),
        "last_backup_at":cfg["last_backup_at"],"last_backup_status":cfg["last_backup_status"],
        "next_scheduled_run":cfg["next_scheduled_run"]}),
    ))
}

#[derive(Deserialize)]
struct Page {
    limit: Option<usize>,
    offset: Option<usize>,
    keep_last: Option<usize>,
}

fn ordered(logs: &mut [Value]) {
    logs.sort_unstable_by(|a, b| {
        b["started_at"]
            .as_str()
            .cmp(&a["started_at"].as_str())
            .then_with(|| b["id"].as_i64().cmp(&a["id"].as_i64()))
    });
}

async fn logs(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    page: Result<Query<Page>, axum::extract::rejection::QueryRejection>,
) -> ApiResult<Json<Vec<Value>>> {
    require(&actor, PERMISSION)?;
    let Query(page) = page.map_err(|_| ApiError::invalid("Invalid pagination"))?;
    let limit = page.limit.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(ApiError::invalid("Invalid log limit"));
    }
    let Some(cfg) = config(&app).await? else {
        return Ok(Json(vec![]));
    };
    let mut items = app.db.find(LOGS, json!({"config_id":id(&cfg)?})).await?;
    ordered(&mut items);
    Ok(Json(
        items
            .into_iter()
            .skip(page.offset.unwrap_or_default())
            .take(limit)
            .map(|row| {
                fields(
                    &row,
                    &[
                        "id",
                        "config_id",
                        "started_at",
                        "completed_at",
                        "status",
                        "trigger",
                        "commit_sha",
                        "files_changed",
                        "error_message",
                    ],
                )
            })
            .collect(),
    ))
}

async fn clear(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    page: Result<Query<Page>, axum::extract::rejection::QueryRejection>,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    let Query(page) = page.map_err(|_| ApiError::invalid("Invalid log retention"))?;
    let keep = page.keep_last.unwrap_or(10);
    if keep > 100 {
        return Err(ApiError::invalid("Invalid log retention"));
    }
    let _guard = lock(&app).await?;
    let mut tx = app.db.begin().await?;
    let Some(cfg) = tx.one(CONFIG, json!({})).await? else {
        return Ok(Json(
            json!({"deleted":0,"message":"No configuration found"}),
        ));
    };
    let mut items = tx.find(LOGS, json!({"config_id":id(&cfg)?})).await?;
    ordered(&mut items);
    let deleted = items.len().saturating_sub(keep);
    for row in items.into_iter().skip(keep) {
        tx.delete(LOGS, id(&row)?).await?;
    }
    tx.commit().await?;
    Ok(Json(
        json!({"deleted":deleted,"message":format!("Deleted {deleted} logs")}),
    ))
}

fn due(cfg: &Value) -> bool {
    cfg["enabled"] == true
        && cfg["schedule_enabled"] == true
        && cfg["next_scheduled_run"].as_str().is_some_and(|raw| {
            let time = raw.replace(' ', "T");
            DateTime::parse_from_rfc3339(&time)
                .map(|d| d.with_timezone(&Utc))
                .or_else(|_| time.parse::<NaiveDateTime>().map(|v| v.and_utc()))
                .is_ok_and(|v| v <= Utc::now())
        })
}

pub(super) async fn tick(app: &App) -> ApiResult<()> {
    if let Some(cfg) = config(app).await?
        && due(&cfg)
    {
        execute(app, true).await?;
    }
    Ok(())
}

async fn run(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Value>> {
    require(&actor, PERMISSION)?;
    execute(&app, false).await.map(Json)
}

async fn execute(app: &App, scheduled: bool) -> ApiResult<Value> {
    let Some(_guard) = lease(app, LOCK).await? else {
        return Ok(
            json!({"success":false,"message":"A backup is already running","log_id":null,"commit_sha":null,"files_changed":0}),
        );
    };
    let mut tx = app.db.begin().await?;
    let cfg = tx.one(CONFIG, json!({})).await?.ok_or_else(missing)?;
    if scheduled && !due(&cfg) {
        return Ok(Value::Null);
    }
    if cfg["enabled"] != true {
        return Err(ApiError::bad("Backup is disabled"));
    }
    let config_id = id(&cfg)?;
    // Only the lease holder can start an operation. A previous "running"
    // entry is therefore orphaned. Never replay an uncertain remote write.
    tx.update_where(LOGS,json!({"config_id":config_id,"status":"running"}),
        json!({"status":"failed","completed_at":now(),"error_message":"Backup interrupted. Remote outcome unknown."})).await?;
    let log = tx
        .insert(
            LOGS,
            json!({"config_id":config_id,"started_at":now(),"status":"running",
        "files_changed":0,"trigger":if scheduled{"scheduled"}else{"manual"}}),
        )
        .await?;
    let schedule = cfg["schedule_type"].as_str().unwrap_or("daily");
    if cfg["schedule_enabled"] == true {
        tx.update(
            CONFIG,
            config_id,
            json!({"next_scheduled_run":git_run(schedule)}),
        )
        .await?;
    }
    tx.commit().await?;
    let result = tokio::select! {
        biased;
        _=app.shutdown.cancelled()=>Err("Backup interrupted. Remote outcome unknown.".into()),
        result=backup(app,&cfg)=>result,
    };
    let (state, message, sha, changed) = match result {
        Err(message) => ("failed", message, None, 0),
        Ok(Commit { changed: 0, .. }) => ("skipped", "No changes to commit".into(), None, 0),
        Ok(Commit { sha, changed }) => {
            let warning = if sha.is_none() {
                " (commit SHA not reported by server)"
            } else {
                ""
            };
            (
                "success",
                format!("Backup successful - {changed} files updated{warning}"),
                sha,
                changed,
            )
        }
    };
    let finished = now();
    let mut tx = app.db.begin().await?;
    if tx
        .update_where(
            LOGS,
            json!({"id":id(&log)?,"config_id":config_id,"status":"running"}),
            json!({"completed_at":finished,"status":state,"commit_sha":sha,"files_changed":changed,
            "error_message":(state=="failed").then_some(&message)}),
        )
        .await?
        != 1
    {
        return Err(ApiError::conflict(
            "Backup state changed during the operation",
        ));
    }
    let mut updates = json!({"last_backup_at":finished,"last_backup_status":state,"last_backup_message":message,
        "updated_at":finished});
    if state != "failed" {
        updates["last_backup_commit_sha"] = json!(sha)
    }
    if cfg["schedule_enabled"] == true {
        updates["next_scheduled_run"] = json!(git_run(schedule))
    }
    tx.update(CONFIG, config_id, updates).await?;
    tx.commit().await?;
    Ok(
        json!({"success":state!="failed","message":message,"log_id":id(&log)?,"commit_sha":sha,"files_changed":changed}),
    )
}

async fn backup(app: &App, cfg: &Value) -> Result<Commit, String> {
    let target = target(cfg).map_err(|_| "Invalid backup repository configuration")?;
    let token = token(app, cfg).map_err(|_| "Cannot read the access token")?;
    let session = target.connect(&token).await?;
    session.probe().await?.require_private()?;
    let files = collect::files(app, cfg)
        .await
        .map_err(|_| "Failed to collect backup data")?;
    // Printer reads can take minutes. Verify that neither a database restore
    // nor a change in provider visibility invalidated the original approval.
    let active = config(app)
        .await
        .map_err(|_| "Could not verify the backup configuration")?
        .ok_or("Backup configuration was removed")?;
    if active["enabled"] != true
        || ["id", "provider", "repository_url", "access_token", "branch"]
            .iter()
            .any(|key| active[*key] != cfg[*key])
    {
        return Err("Backup configuration changed during the operation".into());
    }
    let probe = session.probe().await?;
    session
        .push(cfg["branch"].as_str().unwrap_or("main"), &probe, files)
        .await
}
