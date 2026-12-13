use super::*;
use axum::http::StatusCode;
use chrono::Duration;
use std::collections::BTreeSet;

const TABLE: &str = "sponsor_toast_state";
const PRINTS: &[u32] = &[5000, 2500, 1000, 500, 100, 25, 10];
const ARCHIVES: &[u32] = &[1000, 250, 50, 10, 5];
const COST: &[u32] = &[1000, 500, 100, 50, 25];

fn hidden() -> Json<Value> {
    Json(json!({"show":false,"milestone":null,"family":null,"threshold":null,"payload":{}}))
}

fn trigger(family: &str, threshold: Option<u32>, payload: Value) -> Json<Value> {
    let key = match threshold {
        Some(n) => format!("{family}-{n}"),
        None if family == "anniversary" => "anniversary-1".to_owned(),
        None => family.to_owned(),
    };
    Json(
        json!({"show":true,"milestone":key,"family":family,"threshold":threshold,"payload":payload}),
    )
}

fn seen(row: &Value) -> BTreeSet<String> {
    row["milestones_seen"]
        .as_str()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

async fn state(tx: &mut Tx, user: Option<i64>) -> ApiResult<Value> {
    if let Some(row) = tx.one(TABLE, json!({"user_id":user})).await? {
        return Ok(row);
    }
    tx.insert(TABLE, json!({"user_id":user,"milestones_seen":"[]"}))
        .await
}

pub(super) async fn check(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("settings:read")?;
    let user = actor.user_id.filter(|id| *id > 0);
    let mut tx = app.db.begin().await?;
    let row = state(&mut tx, user).await?;
    tx.commit().await?;
    if row["last_shown_at"]
        .as_str()
        .and_then(timestamp)
        .is_some_and(|last| last >= Utc::now() - Duration::days(14))
    {
        return Ok(hidden());
    }
    let seen = seen(&row);
    if !seen.contains("anniversary-1") {
        let users = app
            .db
            .find(
                "users",
                user.map_or_else(|| json!({}), |id| json!({"id":id})),
            )
            .await?;
        if users
            .iter()
            .filter_map(|u| u["created_at"].as_str().and_then(timestamp))
            .min()
            .is_some_and(|at| at <= Utc::now() - Duration::days(365))
        {
            return Ok(trigger("anniversary", None, json!({})));
        }
    }
    for (family, table, thresholds) in [
        ("prints", "print_log_entries", PRINTS),
        ("archives", "print_archives", ARCHIVES),
    ] {
        let mut filter = json!({"created_by_id":user});
        if family == "prints" {
            filter["status"] = json!("completed");
        }
        let count = app.db.count(table, filter).await?;
        if let Some(&n) = thresholds
            .iter()
            .find(|&&n| count >= i64::from(n) && !seen.contains(&format!("{family}-{n}")))
        {
            return Ok(trigger(family, Some(n), json!({"count":count})));
        }
    }
    let runs = app
        .db
        .find("print_log_entries", json!({"created_by_id":user}))
        .await?;
    let cost: f64 = runs
        .iter()
        .map(|r| {
            r["cost"].as_f64().unwrap_or_default() + r["energy_cost"].as_f64().unwrap_or_default()
        })
        .sum();
    if let Some(&n) = COST
        .iter()
        .find(|&&n| cost >= f64::from(n) && !seen.contains(&format!("cost-{n}")))
    {
        return Ok(trigger(
            "cost",
            Some(n),
            json!({"total":(cost*100.).round()/100.}),
        ));
    }
    if let Some(previous) = row["last_seen_version"].as_str() {
        if previous != crate::VERSION {
            return Ok(trigger(
                "version-update",
                None,
                json!({"from":previous,"to":crate::VERSION}),
            ));
        }
    } else {
        app.db
            .update_where(
                TABLE,
                json!({"id":id(&row)?,"last_seen_version":null}),
                json!({"last_seen_version":crate::VERSION}),
            )
            .await?;
    }
    Ok(hidden())
}

pub(super) async fn dismiss(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Value>,
) -> ApiResult<StatusCode> {
    actor.require("settings:read")?;
    let milestone = crate::required(&body, "milestone")?;
    if milestone.len() > 100 {
        return Err(ApiError::invalid("Invalid milestone"));
    }
    let mut tx = app.db.begin().await?;
    let row = state(&mut tx, actor.user_id.filter(|id| *id > 0)).await?;
    let mut changes = json!({"last_shown_at":crate::now()});
    if milestone == "version-update" {
        changes["last_seen_version"] = json!(crate::VERSION)
    } else {
        let mut seen = seen(&row);
        seen.insert(milestone.to_owned());
        changes["milestones_seen"] = Value::String(serde_json::to_string(&seen)?);
    }
    tx.update(TABLE, id(&row)?, changes).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
