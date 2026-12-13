use super::*;
use regex::Regex;
use std::time::Duration;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Server;
    use axum::{Router, routing::get};
    #[test]
    fn prereleases_sort_by_stage_then_sequence() {
        let tags = ["1.2.3alpha10", "1.2.3b9", "1.2.3rc1", "1.2.3rc2", "1.2.3"];
        for pair in tags.windows(2) {
            assert!(parse(pair[0]) < parse(pair[1]), "{pair:?}");
        }
        assert_eq!(parse("1.2.3b1"), parse("1.2.3-beta.1"));
    }
    #[tokio::test]
    async fn local_feed_handles_release_channels_and_persists_backoff() {
        let s = Server::start().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let routes = Router::new()
            .route(
                "/releases",
                get(|| async {
                    Json(json!([
                        {"tag_name":"v997.1.1","name":"Maintenance"},
                        {"tag_name":"v1001.0.0","draft":true},
                        {"tag_name":"unparseable"},
                        {"tag_name":"v999.0.0b1","name":"Beta"},
                        {"tag_name":"v998.1.0","name":"Stable"}
                    ]))
                }),
            )
            .route(
                "/limit",
                get(|| async {
                    (
                        axum::http::StatusCode::FORBIDDEN,
                        [("X-RateLimit-Remaining", "0")],
                        "rate limit",
                    )
                }),
            );
        let verify = async {
            let releases = format!("{base}/releases");
            let stable = fetch(&s.app, &releases).await.unwrap();
            assert_eq!(stable["update_available"], true);
            assert_eq!(stable["release_name"], "Stable");
            s.app
                .db
                .set_setting("include_beta_updates", "true")
                .await
                .unwrap();
            assert_eq!(
                fetch(&s.app, &releases).await.unwrap()["latest_version"],
                "999.0.0b1"
            );
            assert!(parse("v0.1.5") > parse("0.1.5b7"));
            assert!(parse("v0.2.0rc11") > parse("0.2.0rc9"));
            assert_eq!(parse("0.1.5-daily.99"), parse("0.1.5"));
            let limit = fetch(&s.app, &format!("{base}/limit")).await.unwrap();
            assert!(limit["retry_after_seconds"].as_i64().unwrap() > 0);
            let retry = fetch(&s.app, &releases).await.unwrap();
            assert_eq!(retry["error"], "GitHub rate limit reached; retry later");
        };
        tokio::select! {_ = verify=>{},_ = axum::serve(listener,routes)=>panic!("mock feed stopped")}
    }
}

const REPO: &str = "Timpan4/layercove";
const BACKOFF: &str = "_settings:github_rate_limit_until";

pub(super) async fn version() -> Json<Value> {
    Json(json!({"version":crate::VERSION,"repo":REPO}))
}

// LayerCove also publishes four-component, beta and daily version strings.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Stage {
    Alpha,
    Beta,
    Rc,
    Stable,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Release([u64; 4], Stage, u64);

fn parse(tag: &str) -> Option<Release> {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^v?(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?(?:-?(alpha|beta|b|rc)[.]?(\d+)?)?(?:-daily\.\d+)?$").unwrap()
    });
    let m = PATTERN.captures(tag)?;
    let number = |i| m.get(i).map_or(Some(0), |s| s.as_str().parse::<u64>().ok());
    Some(Release(
        [number(1)?, number(2)?, number(3)?, number(4)?],
        match m.get(5).map(|s| s.as_str()) {
            Some("alpha") => Stage::Alpha,
            Some("beta" | "b") => Stage::Beta,
            Some("rc") => Stage::Rc,
            None => Stage::Stable,
            _ => return None,
        },
        number(6)?,
    ))
}

fn empty() -> Value {
    json!({"update_available":false,"current_version":crate::VERSION,"latest_version":null})
}
fn limited(seconds: i64) -> Value {
    let mut result = empty();
    result["error"] = json!("GitHub rate limit reached; retry later");
    result["retry_after_seconds"] = json!(seconds);
    result
}

pub(super) async fn bounded_body(
    mut response: reqwest::Response,
    max: usize,
) -> ApiResult<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > max - bytes.len() {
            return Err(ApiError::unavailable("Response too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn fetch(app: &App, url: &str) -> ApiResult<Value> {
    let mut result = empty();
    if app
        .db
        .setting("check_updates")
        .await?
        .as_deref()
        .and_then(boolean)
        == Some(false)
    {
        result["message"] = json!("Update checks are disabled");
        return Ok(result);
    }
    let now = Utc::now().timestamp();
    if let Some(until) = app
        .db
        .setting(BACKOFF)
        .await?
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|t| *t > now)
    {
        return Ok(limited(until - now));
    }
    let beta = app
        .db
        .setting("include_beta_updates")
        .await?
        .as_deref()
        .and_then(boolean)
        == Some(true);
    let response = app
        .http
        .get(url)
        .header("Accept", "application/vnd.github.v3+json")
        .header("User-Agent", format!("LayerCove/{}", crate::VERSION))
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
    let status = response.status();
    let reset = response
        .headers()
        .get("x-ratelimit-reset")
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok());
    let exhausted = response
        .headers()
        .get("x-ratelimit-remaining")
        .is_some_and(|h| h == "0");
    let bytes = bounded_body(response, 4 * 1024 * 1024).await?;
    if matches!(status.as_u16(), 403 | 429)
        && (exhausted
            || String::from_utf8_lossy(&bytes)
                .to_lowercase()
                .contains("rate limit"))
    {
        let mut tx = app.db.begin().await?;
        let previous = tx
            .setting(BACKOFF)
            .await?
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or_default();
        let until = previous.max(reset.unwrap_or(now + 3600)).max(now + 60);
        tx.set_setting(BACKOFF, &until.to_string()).await?;
        tx.commit().await?;
        return Ok(limited(until - now));
    }
    if status.as_u16() != 404 {
        if !status.is_success() {
            return Err(ApiError::unavailable("Release feed unavailable"));
        }
        let releases = serde_json::from_slice::<Vec<Value>>(&bytes)?;
        let latest = releases
            .iter()
            .filter_map(|release| {
                let tag = release["tag_name"].as_str()?;
                let version = parse(tag)?;
                if release["draft"] == true
                    || (!beta && (version.1 != Stage::Stable || release["prerelease"] == true))
                {
                    return None;
                }
                Some((version, tag, release))
            })
            .max_by(|a, b| a.0.cmp(&b.0));
        if let Some((latest, tag, release)) = latest {
            let version = tag.trim_start_matches('v');
            let addon = configured("SUPERVISOR_TOKEN").is_some();
            return Ok(json!({
                "current_version":crate::VERSION,"latest_version":version,
                "update_available":parse(crate::VERSION).is_some_and(|current|latest>current),
                "release_name":release["name"].as_str().unwrap_or(version),
                "release_notes":release["body"].as_str().unwrap_or_default(),
                "release_url":release["html_url"].as_str().unwrap_or_default(),
                "published_at":release["published_at"].as_str().unwrap_or_default(),
                "is_docker":!addon,"is_ha_addon":addon,"update_method":if addon{"ha_addon"}else{"docker"}
            }));
        }
    }
    result["message"] = json!("No releases found");
    Ok(result)
}

pub(super) async fn check(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("system:read")?;
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    Ok(Json(fetch(&app, &url).await.unwrap_or_else(|_| {
        let mut result = empty();
        result["error"] = json!("Failed to check for updates");
        result
    })))
}
