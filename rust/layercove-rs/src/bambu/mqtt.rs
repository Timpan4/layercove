use super::*;
use rumqttc::{
    AsyncClient, Event, EventLoop, Incoming, MqttOptions, Outgoing, QoS, SubscribeReasonCode,
    Transport,
};
use tokio::time::{Instant, timeout, timeout_at};

const ACK_TIMEOUT: Duration = Duration::from_secs(8);
const STALE: Duration = Duration::from_secs(60);

fn unavailable() -> ApiError {
    ApiError::unavailable("Printer MQTT connection failed")
}

/// A clean MQTT session. Never poll an event loop after an error. rumqttc
/// would otherwise reconnect and potentially replay an unacknowledged effect.
pub(super) struct Session {
    client: AsyncClient,
    events: EventLoop,
    request: String,
    report: String,
    resume_job: Option<String>,
    resumed: bool,
}

impl Session {
    pub async fn connect(device: &Device, port: u16) -> ApiResult<Self> {
        let config = tls::config(&device.serial, false)?;
        let peers = crate::network::peers(&device.host, port).await?;
        for addr in peers {
            // Only a vetted numeric address reaches the MQTT library.
            let mut opts = MqttOptions::new(
                format!("lc_{}", uuid::Uuid::new_v4().simple()),
                addr.ip().to_string(),
                addr.port(),
            );
            opts.set_transport(Transport::tls_with_config(
                rumqttc::TlsConfiguration::Rustls(config.clone()),
            ))
            .set_credentials("bblp", &device.code)
            .set_keep_alive(Duration::from_secs(30))
            .set_max_packet_size(1024 * 1024, 1024 * 1024)
            .set_clean_session(true);
            let (client, mut events) = AsyncClient::new(opts, 8);
            if matches!(
                timeout(ACK_TIMEOUT, events.poll()).await,
                Ok(Ok(Event::Incoming(Incoming::ConnAck(_))))
            ) {
                return Ok(Self {
                    client,
                    events,
                    request: format!("device/{}/request", device.serial),
                    report: format!("device/{}/report", device.serial),
                    resume_job: None,
                    resumed: false,
                });
            }
        }
        Err(unavailable())
    }

    async fn poll(&mut self) -> ApiResult<Event> {
        self.events.poll().await.map_err(|_| unavailable())
    }

    pub async fn subscribe(&mut self) -> ApiResult<()> {
        self.client
            .try_subscribe(&self.report, QoS::AtMostOnce)
            .map_err(|_| unavailable())?;
        timeout(ACK_TIMEOUT, async {
            loop {
                if let Event::Incoming(Incoming::SubAck(ack)) = self.poll().await? {
                    return match ack.return_codes.as_slice() {
                        [SubscribeReasonCode::Success(_)] => Ok(()),
                        _ => Err(ApiError::unavailable(
                            "Printer rejected status subscription",
                        )),
                    };
                }
            }
        })
        .await
        .map_err(|_| unavailable())?
    }

    fn enqueue(&self, body: &Value) -> ApiResult<()> {
        let payload = serde_json::to_vec(body)?;
        if payload.len() > 1024 * 1024 - 256 {
            return Err(ApiError::bad("Printer command too large"));
        }
        self.client
            .try_publish(&self.request, QoS::AtLeastOnce, false, payload)
            .map_err(|_| unavailable())
    }

    /// The broker PUBACK confirms receipt, not completion by the printer.
    pub async fn send(&mut self, body: &Value) -> ApiResult<()> {
        self.enqueue(body)?;
        timeout(ACK_TIMEOUT, async {
            let mut sent = None;
            loop {
                match self.poll().await? {
                    Event::Outgoing(Outgoing::Publish(pkid)) => sent = Some(pkid),
                    Event::Incoming(Incoming::Publish(p))
                        if sent.is_some()
                            && self.resume_job.is_some()
                            && p.topic == self.report
                            && !p.retain
                            && let Ok(report) = serde_json::from_slice::<Value>(&p.payload) =>
                    {
                        self.resumed |= self.matches_resume(&report);
                    }
                    Event::Incoming(Incoming::PubAck(ack)) if sent == Some(ack.pkid) => {
                        return Ok(());
                    }
                    _ => {}
                }
            }
        })
        .await
        .map_err(|_| ApiError::unavailable("Printer did not acknowledge command"))?
    }

    pub async fn expect_resume(&mut self, job: &str) -> ApiResult<()> {
        self.resume_job = Some(job.to_owned());
        self.subscribe().await
    }

    fn matches_resume(&self, report: &Value) -> bool {
        let print = &report["print"];
        print["gcode_state"] == "RUNNING"
            && self.resume_job.as_deref().is_some_and(|id| {
                print["subtask_id"] == id
                    || print["subtask_id"]
                        .as_u64()
                        .is_some_and(|n| n.to_string() == id)
            })
    }

    pub async fn require_resume(&mut self) -> ApiResult<()> {
        let deadline = Instant::now() + Duration::from_millis(2500);
        while !self.resumed {
            let Ok(Ok(report)) = timeout_at(deadline, self.next_report()).await else {
                return Err(ApiError::new(
                    502,
                    "Printer did not confirm job resume within 2.5s",
                ));
            };
            self.resumed = self.matches_resume(&report);
        }
        Ok(())
    }

    async fn next_report(&mut self) -> ApiResult<Value> {
        loop {
            if let Event::Incoming(Incoming::Publish(publish)) = self.poll().await?
                && publish.topic == self.report
                && !publish.retain
                && let Ok(value) = serde_json::from_slice::<Value>(&publish.payload)
                && value.is_object()
            {
                return Ok(value);
            }
        }
    }

    pub async fn profiles(&mut self, diameter: &str) -> ApiResult<Value> {
        self.subscribe().await?;
        // Some firmwares ignore the first read. Retrying is limited to this query.
        for _ in 0..3 {
            self.enqueue(&json!({"print":{"command":"extrusion_cali_get","filament_id":"","nozzle_diameter":diameter,"sequence_id":sequence()}}))?;
            let deadline = Instant::now() + Duration::from_secs(5);
            while let Ok(response) = timeout_at(deadline, self.next_report()).await {
                let response = response?;
                let data = &response["print"];
                if data["command"] == "extrusion_cali_get"
                    && data["nozzle_diameter"] == diameter
                    && data["filaments"].is_array()
                {
                    return Ok(commands::profiles(data, diameter));
                }
            }
        }
        Err(ApiError::unavailable("No matching K-profile response"))
    }
}

pub(super) async fn observe(
    app: &App,
    device: &Device,
    port: u16,
    backoff: &mut u64,
) -> ApiResult<()> {
    let mut session = Session::connect(device, port).await?;
    session.subscribe().await?;
    session.enqueue(&json!({"pushing":{"command":"pushall"}}))?;
    session.enqueue(&json!({"info":{"command":"get_version","sequence_id":sequence()}}))?;
    // Prime the read-only profile query for firmware that ignores its first request.
    session.enqueue(&json!({"print":{"command":"extrusion_cali_get","filament_id":"","nozzle_diameter":"0.4","sequence_id":sequence()}}))?;
    let mut state = status::State::new(app, device).await?;
    let mut stale = Instant::now() + STALE;
    let mut refresh = Instant::now() + Duration::from_secs(10);
    loop {
        // Keep the poll future alive across heartbeat writes to avoid cancelling
        // a partial frame or keepalive flush.
        let report = session.next_report();
        tokio::pin!(report);
        let value = loop {
            tokio::select! {
                biased;
                _=tokio::time::sleep_until(stale)=>return Err(ApiError::unavailable("Printer telemetry stalled")),
                _=tokio::time::sleep_until(refresh)=>{
                    if state.connected() {state.save(app,device).await?;}
                    refresh=Instant::now()+Duration::from_secs(10);
                }
                report=&mut report=>break report?,
            }
        };
        logging::record(app, device, &value, true);
        if state.apply(&value, device) {
            stale = Instant::now() + STALE;
            *backoff = 1;
        }
        if state.connected() && state.changed() {
            state.save(app, device).await?;
            refresh = Instant::now() + Duration::from_secs(10);
        }
    }
}
