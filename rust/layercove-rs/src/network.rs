//! Resolve a configured device once, reject the entire answer set if any
//! address is unsuitable, and give the HTTP connector only those addresses.
use crate::{ApiError, ApiResult};
use std::{
    future::Future,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};
use url::Url;

tokio::task_local! { static LOCAL_FIXTURE: (); }

/// Only scoped by the isolated HTTP harness or explicit loopback fixtures.
#[doc(hidden)]
pub async fn test_scope<F: Future>(f: F) -> F::Output {
    LOCAL_FIXTURE.scope((), f).await
}

pub async fn peers(host: &str, port: u16) -> ApiResult<Vec<SocketAddr>> {
    let host = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    let unavailable = || ApiError::coded(503, "unavailable", "Printer host could not be resolved.");
    let blocked = || {
        ApiError::coded(
            400,
            "unsafe_target",
            "Printer host resolved to a blocked address.",
        )
    };
    if port == 0 || host.is_empty() || host.contains('%') {
        return Err(blocked());
    }
    let addresses = tokio::time::timeout(
        Duration::from_secs(8),
        tokio::net::lookup_host((host, port)),
    )
    .await
    .map_err(|_| unavailable())?
    .map_err(|_| unavailable())?;
    let mut result = Vec::new();
    for addr in addresses {
        let ip = addr.ip().to_canonical();
        if ip.is_unspecified()
            || ip.is_multicast()
            || (ip.is_loopback() && LOCAL_FIXTURE.try_with(|_| ()).is_err())
            || match ip {
                IpAddr::V4(v) => {
                    v.is_link_local() || v.is_broadcast() || v == Ipv4Addr::new(100, 100, 100, 200)
                }
                IpAddr::V6(v) => {
                    v.is_unicast_link_local()
                        || v == Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254)
                }
            }
        {
            return Err(blocked());
        }
        let endpoint = SocketAddr::new(ip, port);
        if !result.contains(&endpoint) {
            result.push(endpoint);
        }
    }
    if result.is_empty() {
        return Err(unavailable());
    }
    Ok(result)
}

pub async fn client(url: &Url) -> ApiResult<reqwest::Client> {
    Ok(builder(url).await?.build()?)
}

pub(crate) async fn builder(url: &Url) -> ApiResult<reqwest::ClientBuilder> {
    let invalid = || {
        ApiError::coded(
            400,
            "unsafe_target",
            "A valid HTTP device address is required.",
        )
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    let host = url.host_str().ok_or_else(invalid)?;
    let addresses = peers(host, url.port_or_known_default().ok_or_else(invalid)?).await?;
    Ok(reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .resolve_to_addrs(host, &addresses))
}
