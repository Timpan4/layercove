//! Short, user-requested Bambu SSDP discovery windows. A subnet selection
//! filters advertisements by their sender. Only the worker opens a socket.
use crate::{Actor, ApiError, ApiResult, App, now};
use axum::{Extension, Json, extract::Query};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, net::Ipv4Addr, time::Duration};
use tokio::{net::UdpSocket, time::sleep};

const TABLE: &str = "app_metadata";
const KEY: &str = "printer_discovery";
const TARGET: &str = "urn:bambulab-com:device:3dprinter:1";
type Reply = ApiResult<Json<Value>>;

pub fn routes(r: &mut laravel::routing::Router) {
    r.get("/discovery/info", info);
    r.get("/discovery/status", status);
    r.get("/discovery/printers", printers);
    r.post("/discovery/start", start);
    r.post("/discovery/stop", stop);
    r.post("/discovery/scan", subnet);
    r.get("/discovery/scan/status", status);
    r.post("/discovery/scan/stop", stop);
}

#[derive(Default, Serialize, Deserialize)]
struct Search {
    until: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    request_id: Option<uuid::Uuid>,
    filter: Option<(u32, u32)>,
    printers: BTreeMap<String, Value>,
    error: Option<String>,
}

impl Search {
    async fn load(app: &App) -> ApiResult<Self> {
        match app.db.one(TABLE, json!({"key":KEY})).await? {
            Some(row) => Ok(serde_json::from_str(crate::required(&row, "value")?)?),
            None => Ok(Self::default()),
        }
    }
    fn queued(duration_ms: i64, filter: Option<(u32, u32)>) -> Self {
        Self {
            until: Utc::now().timestamp_millis() + 30_000,
            duration_ms: Some(duration_ms),
            request_id: Some(uuid::Uuid::new_v4()),
            filter,
            ..Self::default()
        }
    }
    fn error(&self) -> Option<&str> {
        self.error.as_deref().or_else(|| {
            (self.duration_ms.is_some() && !self.running())
                .then_some("The discovery worker did not start in time.")
        })
    }
    fn running(&self) -> bool {
        self.until > Utc::now().timestamp_millis()
    }
    fn progress(&self) -> Value {
        json!({"running":self.running(),"error":self.error(),"pending":self.duration_ms.is_some()&&self.running(),"scanned":self.printers.len(),"total":self.printers.len(),"method":"ssdp"})
    }
    fn encoded(&self) -> ApiResult<String> {
        Ok(serde_json::to_string(self)?)
    }
    async fn replace(&self, app: &App) -> Reply {
        app.db
            .upsert(TABLE, json!({"key":KEY}), json!({"value":self.encoded()?}))
            .await?;
        Ok(Json(self.progress()))
    }
}

async fn info(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("discovery:scan")?;
    let state = Search::load(&app).await?;
    let subnets = tokio::task::spawn_blocking(crate::settings::network_interfaces)
        .await
        .map_err(|_| ApiError::internal("Cannot read interfaces"))?
        .into_iter()
        .map(|mut row| row["subnet"].take())
        .collect::<Vec<_>>();
    let container = std::path::Path::new("/.dockerenv").is_file()
        || std::path::Path::new("/run/.containerenv").is_file()
        || std::env::var_os("KUBERNETES_SERVICE_HOST").is_some();
    Ok(Json(
        json!({"is_docker":container,"supports_routed_subnets":false,"ssdp_running":state.running()&&state.filter.is_none(),"scan_running":state.running()&&state.filter.is_some(),"subnets":subnets,"method":"ssdp"}),
    ))
}

async fn status(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("discovery:scan")?;
    Ok(Json(Search::load(&app).await?.progress()))
}
async fn printers(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("discovery:scan")?;
    let state = Search::load(&app).await?;
    if let Some(err) = state.error() {
        return Err(ApiError::unavailable(err));
    }
    Ok(Json(Value::Array(state.printers.into_values().collect())))
}

#[derive(Deserialize)]
struct Window {
    duration: Option<f64>,
}
async fn start(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(window): Query<Window>,
) -> Reply {
    actor.require("discovery:scan")?;
    let duration = window.duration.unwrap_or(10.0);
    if !duration.is_finite() || duration <= 0.0 || duration > 300.0 {
        return Err(ApiError::invalid("Invalid discovery duration"));
    }
    Search::queued((duration * 1000.0).ceil() as i64, None)
        .replace(&app)
        .await
}

async fn subnet(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Reply {
    actor.require("discovery:scan")?;
    let invalid = || ApiError::invalid("A valid IPv4 subnet is required");
    let (address, prefix) = crate::required(&input, "subnet")?
        .split_once('/')
        .ok_or_else(invalid)?;
    let address = address.parse::<Ipv4Addr>().map_err(|_| invalid())?;
    let prefix = prefix
        .parse::<u32>()
        .ok()
        .filter(|n| *n <= 32)
        .ok_or_else(invalid)?;
    let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or_default();
    let filter = Some((address.to_bits() & mask, mask));
    Search::queued(10_000, filter).replace(&app).await
}

async fn stop(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("discovery:scan")?;
    let mut tx = app.db.begin().await?;
    let mut search = match tx.one(TABLE, json!({"key":KEY})).await? {
        Some(row) => serde_json::from_str::<Search>(crate::required(&row, "value")?)?,
        None => Search::default(),
    };
    search.until = 0;
    search.duration_ms = None;
    tx.upsert(
        TABLE,
        json!({"key":KEY}),
        json!({"value":search.encoded()?}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(search.progress()))
}

fn announcement(packet: &[u8], ip: Ipv4Addr) -> Option<(String, Value)> {
    let message = std::str::from_utf8(packet).ok()?;
    let header = |name: &str| {
        message.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            let value = value.trim();
            (key.eq_ignore_ascii_case(name) && !value.is_empty() && value.len() <= 256)
                .then_some(value)
        })
    };
    let target = header("NT").or_else(|| header("ST"))?;
    if !target.eq_ignore_ascii_case(TARGET) {
        return None;
    }
    let usn = header("USN")?;
    let serial = usn
        .strip_prefix("uuid:")
        .unwrap_or(usn)
        .split("::")
        .next()?;
    if serial.is_empty()
        || serial.len() > 50
        || serial.ends_with("391800001")
        || !serial.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    Some((
        serial.to_owned(),
        json!({"serial":serial,"name":header("DevName.bambu.com").unwrap_or(serial),
        "ip_address":ip,"model":header("DevModel.bambu.com"),"discovered_at":now()}),
    ))
}

#[derive(Debug, thiserror::Error)]
enum DiscoveryError {
    #[error("Announcement socket: {0}")]
    Socket(#[from] std::io::Error),
    #[error("No local interface for the selected subnet")]
    Routed,
    #[error("Cannot query local interfaces")]
    Interfaces,
    #[error("Discovery storage: {0}")]
    Storage(#[from] ApiError),
}

impl DiscoveryError {
    fn message(&self) -> &'static str {
        match self {
            Self::Socket(_) => {
                "Could not listen for printer announcements. Add the printer by address."
            }
            Self::Routed => {
                "This subnet is not directly connected to the worker. Add the printer by address."
            }
            Self::Interfaces => "The worker could not read its network interfaces.",
            Self::Storage(_) => "Discovery storage is unavailable. Retry the search.",
        }
    }
}

fn local_interface(
    (net, mask): (u32, u32),
    interfaces: &[Value],
) -> Result<Ipv4Addr, DiscoveryError> {
    interfaces
        .iter()
        .filter_map(|row| {
            let ip = row["ip"].as_str()?.parse::<Ipv4Addr>().ok()?;
            let local = row["netmask"].as_str()?.parse::<Ipv4Addr>().ok()?.to_bits();
            (mask >= local && (net & local) == (ip.to_bits() & local)).then_some((local, ip))
        })
        .max_by_key(|(local, _)| *local)
        .map(|(_, ip)| ip)
        .ok_or(DiscoveryError::Routed)
}

async fn bind(filter: Option<(u32, u32)>) -> Result<UdpSocket, DiscoveryError> {
    let interface = match filter {
        Some(subnet) => {
            let interfaces = tokio::task::spawn_blocking(crate::settings::network_interfaces)
                .await
                .map_err(|_| DiscoveryError::Interfaces)?;
            local_interface(subnet, &interfaces)?
        }
        None => Ipv4Addr::UNSPECIFIED,
    };
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 2021)).await?;
    let group = Ipv4Addr::new(239, 255, 255, 250);
    socket.join_multicast_v4(group, interface)?;
    Ok(socket)
}

// The last persisted value is also our compare-and-swap token. Stops and
// replacement searches take precedence even when a write fails mid-window.
async fn persist(app: &App, search: &Search, previous: &mut String) -> ApiResult<bool> {
    let updated = search.encoded()?;
    let saved = app
        .db
        .update_where(
            TABLE,
            json!({"key":KEY,"value":previous}),
            json!({"value":updated}),
        )
        .await?
        != 0;
    if saved {
        *previous = updated;
    }
    Ok(saved)
}

async fn listen(
    app: &App,
    search: &mut Search,
    previous: &mut String,
    socket: UdpSocket,
) -> Result<(), DiscoveryError> {
    let mut buffer = [0; 4096];
    let mut watch = tokio::time::interval(Duration::from_millis(500));
    if let Some(duration) = search.duration_ms.take() {
        search.until = Utc::now().timestamp_millis() + duration;
        if !persist(app, search, previous).await? {
            return Ok(());
        }
    }
    let remaining = (search.until - Utc::now().timestamp_millis()).max(0) as u64;
    let end = sleep(Duration::from_millis(remaining));
    tokio::pin!(end);
    while search.running() {
        tokio::select! {
            biased;
            _=app.shutdown.cancelled()=>break,
            _=&mut end=>break,
            _=watch.tick()=>{
                if Search::load(app).await?.encoded()?!=*previous{break;}
            }
            packet=socket.recv_from(&mut buffer)=>{
                let (n,sender)=packet?;
                let std::net::IpAddr::V4(ip)=sender.ip() else {continue};
                if search.filter.is_some_and(|(net,mask)|ip.to_bits()&mask!=net) {continue}
                if let Some((serial,row))=announcement(&buffer[..n],ip)
                    && search.printers.len()<256 && !search.printers.contains_key(&serial){
                    search.printers.insert(serial,row);
                    if !persist(app,search,previous).await? {break;}
                }
            }
        }
    }
    Ok(())
}

async fn run_window(
    app: &App,
    mut state: Search,
    socket: Result<UdpSocket, DiscoveryError>,
) -> ApiResult<()> {
    if !state.running() {
        return Ok(());
    }
    let mut previous = state.encoded()?;
    let result = match socket {
        Ok(socket) => listen(app, &mut state, &mut previous, socket).await,
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        tracing::warn!(%error, "Printer discovery failed");
        let mut saved: Search = serde_json::from_str(&previous)?;
        saved.error = Some(error.message().to_string());
        saved.until = 0;
        saved.duration_ms = None;
        persist(app, &saved, &mut previous).await?;
    }
    Ok(())
}

pub async fn worker(app: App) -> ApiResult<()> {
    loop {
        tokio::select! {
            _=app.shutdown.cancelled()=>return Ok(()),
            _=sleep(Duration::from_millis(500))=>{}
        }
        let state = Search::load(&app).await?;
        if state.running() {
            let socket = bind(state.filter).await;
            run_window(&app, state, socket).await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Server;
    #[tokio::test]
    async fn a_short_window_survives_the_worker_poll_interval() {
        let s = Server::start().await;
        let response = s
            .client
            .post(s.url("/api/v1/discovery/start?duration=0.1"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        sleep(Duration::from_millis(550)).await;
        let state = Search::load(&s.app).await.unwrap();
        assert!(
            state.running(),
            "the polling delay consumed the entire listening window"
        );
        let (receiver, sender) = sockets().await;
        let (result, ()) =
            tokio::join!(run_window(&s.app, state, Ok(receiver)), send_sample(sender));
        result.unwrap();
        let printers = s
            .client
            .get(s.url("/api/v1/discovery/printers"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(printers[0]["serial"], "FAKE0123456");
    }

    async fn sockets() -> (UdpSocket, UdpSocket) {
        let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        sender
            .connect(receiver.local_addr().unwrap())
            .await
            .unwrap();
        (receiver, sender)
    }
    async fn send_sample(sender: UdpSocket) {
        sleep(Duration::from_millis(20)).await;
        sender
            .send(format!("NT: {TARGET}\r\nUSN: uuid:FAKE0123456\r\n").as_bytes())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn failed_result_write_is_reported_as_storage_failure() {
        let s = Server::start().await;
        let crate::Db::Sqlite(pool) = &s.app.db else {
            return;
        };
        sqlx::query("CREATE TRIGGER reject_sample BEFORE UPDATE ON app_metadata WHEN NEW.value LIKE '%FAKE0123456%' BEGIN SELECT RAISE(FAIL,'simulate storage issue'); END").execute(pool).await.unwrap();
        let response = s
            .client
            .post(s.url("/api/v1/discovery/start?duration=1"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let state = Search::load(&s.app).await.unwrap();
        let (receiver, sender) = sockets().await;
        let (result, ()) =
            tokio::join!(run_window(&s.app, state, Ok(receiver)), send_sample(sender));
        result.unwrap();
        let response = s
            .client
            .get(s.url("/api/v1/discovery/printers"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 503);
        let error = response.json::<Value>().await.unwrap();
        assert!(
            error["detail"].as_str().unwrap().contains("storage"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn a_stop_between_pickup_and_binding_wins() {
        let s = Server::start().await;
        s.client
            .post(s.url("/api/v1/discovery/start"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let state = Search::load(&s.app).await.unwrap();
        s.client
            .post(s.url("/api/v1/discovery/stop"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let (receiver, _) = sockets().await;
        tokio::time::timeout(
            Duration::from_secs(2),
            run_window(&s.app, state, Ok(receiver)),
        )
        .await
        .unwrap()
        .unwrap();
        let saved = Search::load(&s.app).await.unwrap();
        assert!(!saved.running());
        assert_eq!(saved.error(), None);
    }

    #[tokio::test]
    async fn subnet_selects_the_closest_interface_and_reports_inaccessible_routes() {
        let interfaces = [
            json!({"ip":"192.0.2.1","netmask":"255.255.255.0"}),
            json!({"ip":"192.0.2.129","netmask":"255.255.255.128"}),
        ];
        let subnet = Ipv4Addr::new(192, 0, 2, 128).to_bits();
        assert_eq!(
            local_interface((subnet, 0xffffff80), &interfaces).unwrap(),
            Ipv4Addr::new(192, 0, 2, 129)
        );
        let s = Server::start().await;
        s.client
            .post(s.url("/api/v1/discovery/scan"))
            .json(&json!({"subnet":"198.51.100.0/24"}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let state = Search::load(&s.app).await.unwrap();
        let error = local_interface(state.filter.unwrap(), &interfaces).unwrap_err();
        run_window(&s.app, state, Err(error)).await.unwrap();
        let result = s
            .client
            .get(s.url("/api/v1/discovery/scan/status"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(result["running"], false);
        assert!(
            result["error"]
                .as_str()
                .unwrap()
                .contains("not directly connected")
        );
    }

    #[tokio::test]
    async fn subnet_discovery_advertises_passive_only_support() {
        let s = Server::start().await;
        let response = s
            .client
            .get(s.url("/api/v1/discovery/info"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(response["supports_routed_subnets"], false);
        assert_eq!(response["method"], "ssdp");
    }
}
