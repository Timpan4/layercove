use super::*;
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::{
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{Mutex, Semaphore, watch},
    task::JoinSet,
    time::{MissedTickBehavior, interval, timeout},
};
use tokio_rustls::{TlsAcceptor, server::TlsStream};
use tokio_util::sync::CancellationToken;

pub(super) type Socket = TlsStream<TcpStream>;
// Each VP reserves ten passive ports. Keep the same limit through the
// entire transfer, including ZIP inspection after its data socket closes.
const TRANSFERS: usize = 10;

pub(super) struct Instance {
    pub app: App,
    pub row: Value,
    pub id: i64,
    pub ip: Ipv4Addr,
    pub advertised: Ipv4Addr,
    pub serial: String,
    pub tls: TlsAcceptor,
    pub stop: CancellationToken,
    pub progress: watch::Sender<Value>,
    pub uploads: Semaphore,
    pub options: Mutex<upload::Options>,
    code: String,
    failures: Mutex<HashMap<IpAddr, (Instant, u8)>>,
}

impl Instance {
    pub async fn authenticate(&self, peer: IpAddr, user: &str, password: &str) -> bool {
        let mut failures = self.failures.lock().await;
        failures.retain(|_, (first, _)| first.elapsed() < Duration::from_secs(60));
        if failures.get(&peer).is_some_and(|(_, count)| *count >= 5) {
            return false;
        }
        if user.eq_ignore_ascii_case("bblp")
            && bool::from(self.code.as_bytes().ct_eq(password.as_bytes()))
        {
            failures.remove(&peer);
            return true;
        }
        if failures.len() < 4096 || failures.contains_key(&peer) {
            failures.entry(peer).or_insert((Instant::now(), 0)).1 += 1;
        }
        false
    }

    pub fn progress(&self, state: &str, file: &str) {
        self.progress
            .send_replace(json!({"gcode_state":state,"gcode_file":file,
            "gcode_file_prepare_percent":if state=="FINISH"{"100"}else{"0"},
            "subtask_name":file.trim_end_matches(".3mf")}));
    }

    pub async fn current(&self, tx: &mut crate::Tx) -> ApiResult<()> {
        if self.stop.is_cancelled() || tx.get(TABLE, self.id).await? != self.row {
            return Err(ApiError::conflict("Virtual printer configuration changed"));
        }
        if let Some(pid) = self.row["target_printer_id"].as_i64() {
            let printer = tx.get("printers", pid).await?;
            if self.app.decrypt(text(&printer["access_code"]))? != self.code {
                return Err(ApiError::conflict("Target configuration changed"));
            }
        }
        Ok(())
    }
}

struct Running {
    row: Value,
    endpoint: Endpoint,
    cancel: CancellationToken,
    tasks: JoinSet<ApiResult<()>>,
}

#[derive(Clone, PartialEq, Eq)]
enum Endpoint {
    Upload(String),
    Printer(target::Target),
}

impl Running {
    async fn stop(mut self) {
        self.cancel.cancel();
        while let Some(result) = self.tasks.join_next().await {
            if !matches!(result, Ok(Ok(()))) {
                tracing::warn!("Virtual printer listener exited with an error");
            }
        }
    }
}

pub async fn worker(app: App) -> ApiResult<()> {
    run(app, [990, 8883, 3000, 3002, 2021]).await
}

pub(super) async fn run(app: App, ports: [u16; 5]) -> ApiResult<()> {
    run_with_ports(app, ports, target::Ports::default()).await
}

pub(super) async fn run_with_ports(
    app: App,
    ports: [u16; 5],
    remote: target::Ports,
) -> ApiResult<()> {
    let remote = Arc::new(remote);
    let mut running = HashMap::<i64, Running>::new();
    let mut refresh = interval(Duration::from_secs(2));
    refresh.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _=app.shutdown.cancelled()=>break,
            _=refresh.tick()=>{}
        }
        let rows = match app.db.find(TABLE, json!({"enabled":true})).await {
            Ok(rows) => rows,
            Err(_) => {
                tracing::warn!("Virtual printer configuration unavailable");
                continue;
            }
        };
        let mut desired = HashMap::new();
        for row in rows {
            let vp = id(&row)?;
            let endpoint = if let Some(pid) = row["target_printer_id"].as_i64() {
                let Ok(p) = app.db.get("printers", pid).await else {
                    continue;
                };
                if row["mode"] == "proxy" {
                    match target::Target::from_printer(&p, &row["bind_ip"]).await {
                        Ok(device) => Endpoint::Printer(device),
                        Err(_) => {
                            if runtime(&app, &row).await?.get("error").is_none() {
                                record(&app,&row,json!({"running":false, "pending_files":0,"error":"An active LAN Bambu printer is required for Proxy mode"})).await?;
                            }
                            continue;
                        }
                    }
                } else {
                    Endpoint::Upload(text(&p["access_code"]).to_owned())
                }
            } else if row["mode"] == "proxy" {
                continue;
            } else {
                Endpoint::Upload(text(&row["access_code"]).to_owned())
            };
            desired.insert(vp, (row, endpoint));
        }
        let mut obsolete = Vec::new();
        for (&vp, active) in &mut running {
            if !desired
                .get(&vp)
                .is_some_and(|(row, endpoint)| row == &active.row && *endpoint == active.endpoint)
                || active.tasks.try_join_next().is_some()
            {
                active.cancel.cancel();
                obsolete.push(vp);
            } else {
                desired.remove(&vp);
            }
        }
        for vp in obsolete {
            if let Some(active) = running.remove(&vp) {
                active.stop().await;
            }
        }
        for (vp, (row, endpoint)) in desired {
            let cancel = app.shutdown.child_token();
            let mut tasks = JoinSet::new();
            tasks.spawn(listen(
                app.clone(),
                row.clone(),
                endpoint.clone(),
                cancel.clone(),
                ports,
                remote.clone(),
            ));
            running.insert(
                vp,
                Running {
                    row,
                    endpoint,
                    cancel,
                    tasks,
                },
            );
        }
    }
    for (vp, active) in running {
        active.stop().await;
        if app
            .db
            .delete_where(RUNTIME, json!({"virtual_printer_id":vp}))
            .await
            .is_err()
        {
            tracing::warn!(vp, "Could not clear virtual printer heartbeat");
        }
    }
    Ok(())
}

async fn record(app: &App, row: &Value, mut state: Value) -> ApiResult<()> {
    let vp = id(row)?;
    state["at"] = json!(chrono::Utc::now().timestamp());
    state["revision"] = row["updated_at"].clone();
    let mut tx = app.db.begin().await?;
    if tx.get(TABLE, vp).await? != *row {
        return Err(ApiError::conflict("Virtual printer configuration changed"));
    }
    tx.upsert(
        RUNTIME,
        json!({"virtual_printer_id":vp}),
        json!({"status":state,"updated_at":crate::now()}),
    )
    .await?;
    tx.commit().await
}

async fn listen(
    app: App,
    row: Value,
    endpoint: Endpoint,
    stop: CancellationToken,
    ports: [u16; 5],
    remote: Arc<target::Ports>,
) -> ApiResult<()> {
    let vp = id(&row)?;
    let result = serve(&app, &row, endpoint, &stop.child_token(), ports, &remote).await;
    if result.is_err() && !stop.is_cancelled() {
        let message = if row["mode"] == "proxy" {
            "Unable to start the virtual printer's LAN listeners"
        } else {
            "Unable to start virtual printer listeners"
        };
        tracing::warn!(vp, message);
        record(
            &app,
            &row,
            json!({"running":false,"pending_files":0,"error":message}),
        )
        .await?;
        tokio::select! {_=stop.cancelled()=>{},_=tokio::time::sleep(Duration::from_secs(10))=>{}}
    }
    result
}

async fn serve(
    app: &App,
    row: &Value,
    endpoint: Endpoint,
    stop: &CancellationToken,
    ports: [u16; 5],
    remote: &target::Ports,
) -> ApiResult<()> {
    let vp = id(row)?;
    let ip = address(text(&row["bind_ip"]))?;
    let advertised = match text(&row["remote_interface_ip"]) {
        "" => ip,
        v => address(v)?,
    };
    let (serial, code, target) = match endpoint {
        Endpoint::Upload(secret) => (serial(row), app.decrypt(&secret)?, None),
        Endpoint::Printer(printer) => (
            printer.serial.clone(),
            String::new(),
            Some(Arc::new(printer)),
        ),
    };
    if (target.is_none() && code.chars().count() != 8)
        || text(&row["name"]).chars().any(char::is_control)
        || !serial.bytes().all(|b| b.is_ascii_alphanumeric())
        || !MODELS.iter().any(|m| m.0 == model_code(row))
    {
        return Err(ApiError::bad("Unsupported virtual printer configuration"));
    }
    let dir = app.data_dir.clone();
    let subject = serial.clone();
    let tls =
        tokio::task::spawn_blocking(move || certificate::acceptor(&dir, &subject, ip, advertised))
            .await
            .map_err(|_| ApiError::internal("Certificate generation failed"))??;
    let initial = json!({"gcode_state":"IDLE","gcode_file":"","gcode_file_prepare_percent":"0","subtask_name":""});
    let instance = Arc::new(Instance {
        app: app.clone(),
        row: row.clone(),
        id: vp,
        ip,
        advertised,
        serial,
        code,
        tls,
        stop: stop.clone(),
        progress: watch::channel(initial).0,
        uploads: Semaphore::new(TRANSFERS),
        options: Mutex::default(),
        failures: Mutex::default(),
    });
    // Bind before publishing readiness. UDP is restricted to this VP's IP,
    // including loopback fixtures which must never announce on the LAN.
    let [ftp_port, mqtt_port, plain_port, secure_port, ssdp_port] = ports;
    let ftp = TcpListener::bind((ip, ftp_port)).await?;
    let mqtt = TcpListener::bind((ip, mqtt_port)).await?;
    let mut additional = Vec::new();
    if target.is_some() {
        for &port in &remote.auxiliary {
            additional.push(TcpListener::bind((ip, port)).await?);
        }
    }
    // Older and newer slicers use different detect ports. If only one
    // can bind, keep the working one and flag the partial bind in diagnostics.
    let plain = TcpListener::bind((ip, plain_port)).await.ok();
    let secure = TcpListener::bind((ip, secure_port)).await.ok();
    if plain.is_none() && secure.is_none() {
        return Err(ApiError::unavailable("Both bind ports are unavailable"));
    }
    let ssdp = UdpSocket::bind((ip, ssdp_port)).await?;
    let port = |listener: &Option<TcpListener>| {
        listener
            .as_ref()
            .and_then(|s| s.local_addr().ok())
            .map_or(0, |addr| addr.port())
    };
    let mut state = json!({"running":true,"bound":true,"ftps":true,"mqtt":true,"bind":plain.is_some() && secure.is_some(),"certificate":true,
        "ports":[ftp.local_addr()?.port(),mqtt.local_addr()?.port(),port(&plain),port(&secure),ssdp.local_addr()?.port()]});
    let mut heartbeat = interval(Duration::from_secs(5));
    if target.is_some() {
        state["proxy"] = json!({"running":true, "ftp_port":ftp.local_addr()?.port(),
            "mqtt_port":mqtt.local_addr()?.port(), "bind_ports":[port(&plain),port(&secure)]});
    }
    let mut sessions = JoinSet::new();
    let mut advertise = std::pin::pin!(discovery::announce(&instance, ssdp));
    let result = loop {
        // Cap handshakes as well as established sessions. The fixed, ten-port
        // passive slice independently bounds simultaneous uploads.
        let accept = sessions.len() < 64;
        let (kind, stream) = tokio::select! {
            _=stop.cancelled()=>break Ok(()),
            result=&mut advertise=>break result,
            _=heartbeat.tick()=>{
                state["pending_files"]=json!(TRANSFERS-instance.uploads.available_permits());
                if let Err(e)=record(app,row,state.clone()).await{break Err(e);}
                continue;
            }
            result=sessions.join_next(),if !sessions.is_empty()=>{
                if let Some(Err(_))=result{tracing::warn!(vp,"Virtual printer session interrupted");}
                continue;
            }
            s=ftp.accept(),if accept=>(Protocol::Ftps,s),
            s=mqtt.accept(),if accept=>(Protocol::Mqtt,s),
            s=target::accept(&additional),if accept && !additional.is_empty()=>{
                let (port,stream,peer)=s?;
                (Protocol::Auxiliary(port),Ok((stream,peer)))
            }
            s=accept_detect(&plain),if accept=>(Protocol::Detect,s),
            s=accept_detect(&secure),if accept=>(Protocol::DetectTls,s),
        };
        let (stream, peer) = match stream {
            Ok(pair) => pair,
            Err(e) => break Err(e.into()),
        };
        let destination = match kind {
            Protocol::Ftps => Some(remote.ftps),
            Protocol::Mqtt => Some(remote.mqtt),
            Protocol::Auxiliary(port) => Some(port),
            _ => None,
        };
        if let (Some(target), Some(port)) = (&target, destination) {
            let target = target.clone();
            let instance = instance.clone();
            sessions.spawn(async move {
                tokio::select! {
                    biased;
                    _=instance.stop.cancelled()=>Ok(()),
                    result=target.transfer(&instance,stream,port)=>result,
                }
            });
        } else {
            sessions.spawn(session(instance.clone(), kind, stream, peer.ip()));
        }
    };
    stop.cancel();
    while sessions.join_next().await.is_some() {}
    result
}

async fn accept_detect(
    listener: &Option<TcpListener>,
) -> std::io::Result<(TcpStream, std::net::SocketAddr)> {
    match listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    }
}

enum Protocol {
    Ftps,
    Mqtt,
    Auxiliary(u16),
    Detect,
    DetectTls,
}

async fn session(
    vp: Arc<Instance>,
    kind: Protocol,
    stream: TcpStream,
    peer: IpAddr,
) -> ApiResult<()> {
    let handshake = Duration::from_secs(10);
    if matches!(kind, Protocol::Detect) {
        tokio::select! {_=vp.stop.cancelled()=>{},_=timeout(handshake,discovery::detect(&vp,stream))=>{}}
        return Ok(());
    }
    let tls = tokio::select! {
        _=vp.stop.cancelled()=>return Ok(()),
        result=timeout(handshake,vp.tls.accept(stream))=>result.map_err(|_|ApiError::bad("TLS handshake timed out"))??,
    };
    match kind {
        Protocol::Ftps => ftp::serve(&vp, tls, peer).await,
        Protocol::Mqtt => {
            tokio::select! {_=vp.stop.cancelled()=>Ok(()),r=mqtt::serve(&vp,tls,peer)=>r}
        }
        Protocol::DetectTls => {
            tokio::select! {_=vp.stop.cancelled()=>{},_=timeout(handshake,discovery::detect(&vp,tls))=>{}}
            Ok(())
        }
        Protocol::Detect | Protocol::Auxiliary(_) => Ok(()),
    }
}
