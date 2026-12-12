use super::*;
use std::time::Duration;
use tokio::{process::Command, time::timeout};

pub(super) async fn tailscale(Extension(actor): Extension<Actor>) -> Reply {
    actor.require("settings:read")?;
    let unavailable = |message: &str| {
        Ok(Json(
            json!({"available":false,"fqdn":"","hostname":"","tailnet_name":"","tailscale_ips":[],"error":message}),
        ))
    };
    // Read only this machine's status. Do not query peers or request a cert.
    let mut command = Command::new("tailscale");
    command
        .args(["status", "--json", "--peers=false"])
        .kill_on_drop(true)
        .env_clear();
    for key in ["PATH", "HOME", "USER", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let output = match timeout(Duration::from_secs(5), command.output()).await {
        Ok(Ok(out)) if out.status.success() => out,
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return unavailable("tailscale binary not found");
        }
        Err(_) => return unavailable("tailscale status timed out"),
        _ => return unavailable("Tailscale status unavailable"),
    };
    let Ok(result) = serde_json::from_slice::<Value>(&output.stdout) else {
        return unavailable("Invalid Tailscale status");
    };
    let identity = &result["Self"];
    let fqdn = text(&identity["DNSName"]).trim_end_matches('.');
    if fqdn.is_empty() {
        return unavailable("Tailscale not connected (no DNSName)");
    }
    let (hostname, tailnet) = fqdn.split_once('.').unwrap_or((fqdn, ""));
    let ips: Vec<_> = identity["TailscaleIPs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| text(v).parse::<std::net::IpAddr>().ok())
        .collect();
    Ok(Json(
        json!({"available":true,"fqdn":fqdn,"hostname":hostname,"tailnet_name":tailnet,"tailscale_ips":ips,"error":null}),
    ))
}

pub(super) async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(vp_id): Path<i64>,
) -> Reply {
    actor.require("settings:read")?;
    let vp = get(&app, &actor, vp_id).await?;
    let state = runtime(&app, &vp).await?;
    let enabled = vp["enabled"] == true;
    let proxy = vp["mode"] == "proxy";
    let running = state["running"] == true;
    let checked = |applicable: bool, passed: bool| {
        if !applicable {
            "skip"
        } else if passed {
            "pass"
        } else {
            "fail"
        }
    };
    let target = match (proxy, vp["target_printer_id"].as_i64()) {
        (false, _) => "skip",
        (true, None) => "fail",
        (true, Some(target)) => {
            if app.status(target).await?["connected"] == true {
                "pass"
            } else {
                "warn"
            }
        }
    };
    // These are the elected worker's actual bind results. A connection to
    // this HTTP replica (or to an unrelated service on that port) proves nothing.
    let bind = if text(&vp["bind_ip"]).is_empty() {
        "fail"
    } else {
        checked(state["bound"].is_boolean(), state["bound"] == true)
    };
    let checks = json!([
        {"id":"enabled","status":checked(true,enabled),"params":{}},
        {"id":"running","status":checked(enabled,running),"params":{}},
        {"id":"bind_interface","status":bind,"params":{"bind_ip":vp["bind_ip"]}},
        {"id":"access_code","status":checked(!proxy,!text(&vp["access_code"]).is_empty()),"params":{}},
        {"id":"target_printer","status":target,"params":{}},
        {"id":"port_ftps","status":checked(running,state["ftps"]==true),"params":{"port":990}},
        {"id":"port_mqtt","status":checked(running,state["mqtt"]==true),"params":{"port":8883}},
        {"id":"port_bind","status":checked(running&&!proxy,state["bind"]==true),"params":{"port":3002,"port_plain":3000}},
        {"id":"certificate","status":checked(running,state["certificate"]==true),"params":{}}
    ]);
    let has = |value: &str| {
        checks
            .as_array()
            .is_some_and(|cs| cs.iter().any(|c| c["status"] == value))
    };
    let overall = if has("fail") {
        "problems"
    } else if has("warn") {
        "warnings"
    } else {
        "ok"
    };
    Ok(Json(
        json!({"vp_id":vp_id,"vp_name":vp["name"],"mode":mode(text(&vp["mode"]))?,"overall":overall,"checks":checks}),
    ))
}
