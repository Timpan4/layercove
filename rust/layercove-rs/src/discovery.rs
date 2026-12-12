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
    fn running(&self) -> bool {
        self.until > Utc::now().timestamp_millis()
    }
    fn progress(&self) -> Value {
        json!({"running":self.running(),"scanned":self.printers.len(),"total":self.printers.len(),"method":"ssdp"})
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
        json!({"is_docker":container,"ssdp_running":state.running()&&state.filter.is_none(),"scan_running":state.running()&&state.filter.is_some(),"subnets":subnets,"method":"ssdp"}),
    ))
}

async fn status(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("discovery:scan")?;
    Ok(Json(Search::load(&app).await?.progress()))
}
async fn printers(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("discovery:scan")?;
    let state = Search::load(&app).await?;
    if let Some(err) = state.error {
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
    let time = chrono::Duration::from_std(Duration::from_secs_f64(duration))
        .map_err(|_| ApiError::invalid("Invalid discovery duration"))?;
    Search {
        until: (Utc::now() + time).timestamp_millis(),
        ..Default::default()
    }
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
    Search {
        until: Utc::now().timestamp_millis() + 10000,
        filter,
        ..Default::default()
    }
    .replace(&app)
    .await
}

async fn stop(Extension(app): Extension<App>, Extension(actor): Extension<Actor>) -> Reply {
    actor.require("discovery:scan")?;
    let mut tx = app.db.begin().await?;
    let mut search = match tx.one(TABLE, json!({"key":KEY})).await? {
        Some(row) => serde_json::from_str::<Search>(crate::required(&row, "value")?)?,
        None => Search::default(),
    };
    search.until = 0;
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

async fn listen(app: &App, search: &mut Search) -> ApiResult<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 2021)).await?;
    let group = Ipv4Addr::new(239, 255, 255, 250);
    socket.join_multicast_v4(group, Ipv4Addr::UNSPECIFIED)?;
    let mut buffer = [0; 4096];
    let mut watch = tokio::time::interval(Duration::from_millis(500));
    let mut initial = search.encoded()?;
    while search.running() {
        tokio::select! {
            biased;
            _=app.shutdown.cancelled()=>break,
            _=watch.tick()=>{
                if Search::load(app).await?.until!=search.until{break;}
            }
            packet=socket.recv_from(&mut buffer)=>{
                let (n,sender)=packet?;
                let std::net::IpAddr::V4(ip)=sender.ip() else {continue};
                if search.filter.is_some_and(|(net,mask)|ip.to_bits()&mask!=net) {continue}
                if let Some((serial,row))=announcement(&buffer[..n],ip)
                    && search.printers.len()<256 && !search.printers.contains_key(&serial){
                    search.printers.insert(serial,row);
                    let updated=search.encoded()?;
                    if app.db.update_where(TABLE,json!({"key":KEY,"value":initial}),json!({"value":updated})).await?==0{break;}
                    initial=updated;
                }
            }
        }
    }
    Ok(())
}

pub async fn worker(app: App) -> ApiResult<()> {
    loop {
        tokio::select! {
            _=app.shutdown.cancelled()=>return Ok(()),
            _=sleep(Duration::from_millis(500))=>{}
        }
        let mut state = Search::load(&app).await?;
        if state.running() && listen(&app, &mut state).await.is_err() {
            let previous = state.encoded()?;
            state.error = Some(
                "Could not listen for printer announcements. Add the printer by address.".into(),
            );
            state.until = 0;
            app.db
                .update_where(
                    TABLE,
                    json!({"key":KEY,"value":previous}),
                    json!({"value":state.encoded()?}),
                )
                .await?;
        }
    }
}
