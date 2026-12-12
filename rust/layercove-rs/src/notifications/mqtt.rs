//! MQTT plug subscriptions use the configured broker even when event publishing
//! is off. Only decoded readings are persisted, never arbitrary broker payloads.
use super::*;
use bytes::BytesMut;
use rumqttc::{
    Connect, ConnectReturnCode, Packet, Publish, QoS, Subscribe, SubscribeFilter,
    SubscribeReasonCode, TlsConfiguration,
};
use std::collections::BTreeSet;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const MAX_PACKET: usize = 1024 * 1024;
const TYPES: [&str; 3] = ["power", "energy", "state"];

#[derive(PartialEq)]
struct Broker {
    host: String,
    port: u16,
    username: String,
    password: String,
    tls: bool,
}

impl Broker {
    async fn load(app: &App) -> ApiResult<Self> {
        Ok(Self {
            host: setting(app, "mqtt_broker").await?,
            port: setting(app, "mqtt_port").await?.parse().unwrap_or(1883),
            username: setting(app, "mqtt_username").await?,
            password: setting(app, "mqtt_password").await?,
            tls: setting(app, "mqtt_use_tls")
                .await?
                .eq_ignore_ascii_case("true"),
        })
    }
}

fn unavailable() -> ApiError {
    ApiError::unavailable("MQTT broker unavailable")
}

trait Socket: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Socket for T {}

struct Connection {
    socket: Box<dyn Socket>,
    buf: BytesMut,
}

impl Connection {
    async fn open(broker: &Broker) -> ApiResult<Self> {
        // Use the vetted IP for TCP, and the original broker name for TLS.
        let peers = crate::network::peers(&broker.host, broker.port).await?;
        let tcp = TcpStream::connect(&peers[..]).await?;
        let socket: Box<dyn Socket> = if broker.tls {
            let TlsConfiguration::Rustls(config) = TlsConfiguration::default() else {
                return Err(unavailable());
            };
            let name = tokio_rustls::rustls::pki_types::ServerName::try_from(broker.host.clone())
                .map_err(|_| unavailable())?;
            Box::new(
                tokio_rustls::TlsConnector::from(config)
                    .connect(name, tcp)
                    .await?,
            )
        } else {
            Box::new(tcp)
        };
        let mut connection = Self {
            socket,
            buf: BytesMut::with_capacity(4096),
        };
        let mut connect = Connect::new(format!("lc_{}", uuid::Uuid::new_v4().simple()));
        connect.keep_alive = 30;
        if !broker.username.is_empty() {
            connect.set_login(&broker.username, &broker.password);
        }
        connection.write(Packet::Connect(connect)).await?;
        if !matches!(connection.read().await?,Packet::ConnAck(ack) if ack.code==ConnectReturnCode::Success)
        {
            return Err(unavailable());
        }
        Ok(connection)
    }

    async fn write(&mut self, packet: Packet) -> ApiResult<()> {
        let mut bytes = BytesMut::new();
        packet
            .write(&mut bytes, MAX_PACKET)
            .map_err(|_| unavailable())?;
        timeout(Duration::from_secs(5), self.socket.write_all(&bytes))
            .await
            .map_err(|_| unavailable())??;
        Ok(())
    }

    async fn read(&mut self) -> ApiResult<Packet> {
        loop {
            match Packet::read(&mut self.buf, MAX_PACKET) {
                Ok(packet) => return Ok(packet),
                Err(rumqttc::mqttbytes::Error::InsufficientBytes(_)) => {
                    if self.socket.read_buf(&mut self.buf).await? == 0 {
                        return Err(unavailable());
                    }
                }
                Err(_) => return Err(unavailable()),
            }
        }
    }
}

pub(super) async fn publish_state(app: &App, event: &Value) -> ApiResult<()> {
    if setting(app, "mqtt_enabled").await? != "true" {
        return Ok(());
    }
    let broker = Broker::load(app).await?;
    if broker.host.is_empty() {
        return Ok(());
    }
    let mut prefix = setting(app, "mqtt_topic_prefix").await?;
    if prefix.is_empty() {
        prefix = "bambuddy".into();
    }
    let topic = format!("{prefix}/smart_plugs/{}", string(event, "state"));
    let mut data = fields(
        event,
        &[
            "plug_id",
            "plug_name",
            "state",
            "printer_id",
            "printer_name",
        ],
    );
    data["timestamp"] = json!(now());
    if let Some(pid) = data["printer_id"].as_i64()
        && let Some(printer) = app.db.one("printers", json!({"id":pid})).await?
    {
        data["printer_name"] = printer["name"].clone();
    }
    let mut conn = timeout(Duration::from_secs(10), Connection::open(&broker))
        .await
        .map_err(|_| unavailable())??;
    conn.write(Packet::Publish(Publish::new(
        topic,
        QoS::AtMostOnce,
        serde_json::to_vec(&data)?,
    )))
    .await?;
    conn.write(Packet::Disconnect).await
}

fn topic<'a>(p: &'a Value, kind: &str) -> &'a str {
    p[format!("mqtt_{kind}_topic")]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| string(p, "mqtt_topic"))
}

async fn subscriptions(app: &App) -> ApiResult<Vec<Value>> {
    let mut rows = app
        .db
        .find(PLUGS, json!({"plug_type":"mqtt","enabled":true}))
        .await?;
    for row in &mut rows {
        if let Some(obj) = row.as_object_mut() {
            obj.retain(|key, _| key == "id" || key.starts_with("mqtt_"));
        }
    }
    rows.sort_by_key(|r| r["id"].as_i64());
    Ok(rows)
}

async fn ingest(app: &App, plugs: &[Value], msg: Publish) -> ApiResult<()> {
    let Ok(payload) = std::str::from_utf8(&msg.payload) else {
        return Ok(());
    };
    let json = serde_json::from_str::<Value>(payload).ok();
    let raw = json!(payload.trim());
    for plug in plugs {
        let mut changes = serde_json::Map::new();
        for kind in TYPES {
            if topic(plug, kind) != msg.topic {
                continue;
            }
            let path = &plug[format!("mqtt_{kind}_path")];
            let value = json
                .as_ref()
                .map(|v| devices::extract(v, path.as_str().unwrap_or_default()))
                .unwrap_or(&raw);
            if value.is_null() || value.is_object() || value.is_array() {
                continue;
            }
            if kind == "state" {
                let state = devices::state_from(value, string(plug, "mqtt_state_on_value"));
                if !state.is_null() {
                    changes.insert("state".into(), state);
                }
            } else if let Some(num) = devices::number(value) {
                let mult = plug[format!("mqtt_{kind}_multiplier")]
                    .as_f64()
                    .or_else(|| plug["mqtt_multiplier"].as_f64())
                    .unwrap_or(1.);
                changes.insert(kind.into(), json!(num * mult));
            }
        }
        if changes.is_empty() {
            continue;
        }
        let pid = id(plug)?;
        let key = json!({"key":format!("mqtt:{pid}")});
        let mut tx = app.db.begin().await?;
        let Some(current) = tx
            .one(PLUGS, json!({"id":pid,"plug_type":"mqtt","enabled":true}))
            .await?
        else {
            continue;
        };
        if plug
            .as_object()
            .is_some_and(|obj| obj.iter().any(|(k, v)| current[k] != *v))
        {
            continue;
        }
        let mut reading = tx
            .one(STATE, key.clone())
            .await?
            .map(|mut row| row["value"].take())
            .unwrap_or_else(|| json!({}));
        let power = changes.get("power").and_then(Value::as_f64);
        merge(&mut reading, Value::Object(changes));
        reading["seen"] = json!(now());
        tx.upsert(STATE, key, json!({"value":reading,"updated_at":now()}))
            .await?;
        tx.commit().await?;
        if let Some(watts) = power {
            plugs::check_alerts(app, &current, watts).await?;
        }
    }
    Ok(())
}

pub(super) async fn status(app: &App, pid: i64) -> ApiResult<Value> {
    let data = state(app, &format!("mqtt:{pid}")).await?;
    let reachable =
        parse_time(&data["seen"]).is_some_and(|t| t > Utc::now() - chrono::Duration::minutes(5));
    Ok(devices::reading(
        data["state"].clone(),
        reachable,
        Value::Null,
        json!({"power":data["power"],"today":data["energy"]}),
    ))
}

async fn listen(app: &App) -> ApiResult<()> {
    let plugs = subscriptions(app).await?;
    if plugs.is_empty() {
        return Ok(());
    }
    let topics: BTreeSet<_> = plugs
        .iter()
        .flat_map(|p| TYPES.map(|k| topic(p, k)))
        .filter(|t| !t.is_empty())
        .collect();
    if topics.is_empty() {
        return Ok(());
    }
    let broker = Broker::load(app).await?;
    if broker.host.is_empty() {
        return Ok(());
    }
    let mut conn = timeout(Duration::from_secs(10), Connection::open(&broker))
        .await
        .map_err(|_| unavailable())??;
    let mut subscribe = Subscribe::new_many(
        topics
            .into_iter()
            .map(|name| SubscribeFilter::new(name.to_owned(), QoS::AtMostOnce)),
    );
    subscribe.pkid = 1;
    conn.write(Packet::Subscribe(subscribe)).await?;
    let mut next = tokio::time::interval(Duration::from_secs(5));
    let mut last_ping = tokio::time::Instant::now();
    let mut ping_pending = false;
    loop {
        tokio::select! {
            packet=conn.read()=>match packet?{
                Packet::Publish(msg)=>ingest(app,&plugs,msg).await?,
                Packet::SubAck(ack) if ack.return_codes.contains(&SubscribeReasonCode::Failure)=>return Err(unavailable()),
                Packet::Disconnect=>return Err(unavailable()),
                Packet::PingResp=>ping_pending=false,
                _=>{}
            },
            _=next.tick()=>{
                if subscriptions(app).await?!=plugs||Broker::load(app).await?!=broker{return Ok(())}
                if last_ping.elapsed()>=Duration::from_secs(15){
                    if ping_pending{return Err(unavailable())}
                    conn.write(Packet::PingReq).await?;
                    last_ping=tokio::time::Instant::now();
                    ping_pending=true;
                }
            }
        }
    }
}

pub(super) async fn run(app: &App) {
    loop {
        if listen(app).await.is_err() {
            tracing::warn!("MQTT smart plug subscription unavailable");
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}
