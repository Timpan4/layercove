//! Exercise the provider over loopback, including MQTT PUBACK loss, broker
//! restarts, partial push_status, passive address pinning and failed transfers.
//! No port or TLS overrides are accepted from the printer row or API payload.

use super::*;
use crate::testing::Server;
use bytes::BytesMut;
use rumqttc::{Packet, Publish, QoS};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer},
    server::TlsStream,
};

type Socket = TlsStream<tokio::net::TcpStream>;

pub(super) fn test_ca() -> &'static rcgen::CertifiedIssuer<'static, rcgen::KeyPair> {
    static CA: std::sync::OnceLock<rcgen::CertifiedIssuer<'static, rcgen::KeyPair>> =
        std::sync::OnceLock::new();
    CA.get_or_init(|| {
        let mut params = rcgen::CertificateParams::default();
        params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "Fixture only");
        rcgen::CertifiedIssuer::self_signed(params, rcgen::KeyPair::generate().unwrap()).unwrap()
    })
}

struct Fake {
    listener: TcpListener,
    tls: TlsAcceptor,
}

impl Fake {
    async fn new() -> Self {
        Self::with_identity("TEST01", true).await
    }

    async fn with_identity(serial: &str, trusted: bool) -> Self {
        let mut params = rcgen::CertificateParams::default();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, serial);
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = if trusted {
            params.signed_by(&key, test_ca()).unwrap()
        } else {
            params.self_signed(&key).unwrap()
        };
        let config = ServerConfig::builder_with_provider(
            tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().into(),
        )
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .unwrap();
        Self {
            listener: TcpListener::bind("127.0.0.1:0").await.unwrap(),
            tls: TlsAcceptor::from(Arc::new(config)),
        }
    }

    fn port(&self) -> u16 {
        self.listener.local_addr().unwrap().port()
    }

    async fn socket(&self) -> Socket {
        self.tls
            .accept(self.listener.accept().await.unwrap().0)
            .await
            .unwrap()
    }

    async fn broker(&self) -> Broker {
        let mut b = Broker {
            socket: self.socket().await,
            input: BytesMut::new(),
        };
        let Packet::Connect(c) = b.read().await else {
            panic!()
        };
        let login = c.login.unwrap();
        assert_eq!(login.username, "bblp");
        assert_eq!(login.password, "dummy-code");
        assert!(c.clean_session);
        b.socket.write_all(&[0x20, 2, 0, 0]).await.unwrap();
        b
    }

    async fn ftp(&self, transfer: &str, data: Option<&[u8]>, complete: bool) -> Vec<u8> {
        let mut control = self.login().await;
        self.transfer(&mut control, transfer, data, complete).await
    }

    async fn login(&self) -> BufReader<Socket> {
        let mut control = BufReader::new(self.socket().await);
        control
            .write_all(b"220-fake\r\n220 ready\r\n")
            .await
            .unwrap();
        for (command, response) in [
            ("USER bblp", "331 password"),
            ("PASS dummy-code", "230 ok"),
            ("PBSZ 0", "200 ok"),
            ("PROT P", "200 private"),
            ("TYPE I", "200 image"),
        ] {
            dialog(&mut control, command, response).await;
        }
        control
    }

    async fn transfer(
        &self,
        control: &mut BufReader<Socket>,
        transfer: &str,
        data: Option<&[u8]>,
        complete: bool,
    ) -> Vec<u8> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        // An untrusted PASV host must never move the transfer off the control peer.
        dialog(
            control,
            "PASV",
            &format!("227 Passive (127,0,0,2,{},{})", port / 256, port % 256),
        )
        .await;
        let conn = listener.accept().await.unwrap().0;
        dialog(control, transfer, "150 opening").await;
        let mut stream = self.tls.accept(conn).await.unwrap();
        let mut received = vec![];
        if let Some(data) = data {
            stream.write_all(data).await.unwrap();
            stream.shutdown().await.unwrap();
        } else {
            stream.read_to_end(&mut received).await.unwrap();
        }
        drop(stream);
        control
            .write_all(if complete {
                b"226 complete\r\n"
            } else {
                b"426 aborted\r\n"
            })
            .await
            .unwrap();
        received
    }
}

async fn dialog(socket: &mut BufReader<Socket>, expected: &str, answer: &str) {
    let mut line = String::new();
    socket.read_line(&mut line).await.unwrap();
    assert_eq!(line.trim_end(), expected);
    socket
        .write_all(format!("{answer}\r\n").as_bytes())
        .await
        .unwrap();
}

struct Broker {
    socket: Socket,
    input: BytesMut,
}

impl Broker {
    // Keep an acknowledged session open until the client is done. A broker
    // closing immediately after a PUBACK is a transport loss to rumqttc.
    async fn finish(&mut self) {
        let mut extra = vec![];
        let _ = self.socket.read_to_end(&mut extra).await;
        assert!(extra.is_empty() && self.input.is_empty());
    }

    async fn read(&mut self) -> Packet {
        loop {
            match Packet::read(&mut self.input, 1024 * 1024) {
                Ok(packet) => return packet,
                Err(rumqttc::Error::InsufficientBytes(_)) => {
                    assert_ne!(self.socket.read_buf(&mut self.input).await.unwrap(), 0)
                }
                other => panic!("invalid MQTT frame {other:?}"),
            }
        }
    }

    async fn subscribe(&mut self) {
        let Packet::Subscribe(s) = self.read().await else {
            panic!()
        };
        assert_eq!(s.filters[0].path, "device/TEST01/report");
        let [a, b] = s.pkid.to_be_bytes();
        self.socket.write_all(&[0x90, 3, a, b, 0]).await.unwrap();
    }

    async fn command(&mut self, ack: bool) -> Value {
        let Packet::Publish(p) = self.read().await else {
            panic!()
        };
        assert_eq!(p.topic, "device/TEST01/request");
        assert_eq!(p.qos, QoS::AtLeastOnce);
        if ack {
            let [a, b] = p.pkid.to_be_bytes();
            self.socket.write_all(&[0x40, 2, a, b]).await.unwrap();
        }
        serde_json::from_slice(&p.payload).unwrap()
    }

    async fn report(&mut self, data: Value) {
        let p = Publish::new("device/TEST01/report", QoS::AtMostOnce, data.to_string());
        let mut buf = BytesMut::new();
        p.write(&mut buf).unwrap();
        self.socket.write_all(&buf).await.unwrap();
    }
}

async fn printer(app: &App) -> Value {
    app.db.insert("printers",json!({"name":"Local fake","provider":"bambu","model":"H2D","serial_number":"TEST01",
        "ip_address":"127.0.0.1","access_code":app.encrypt("dummy-code").unwrap(),"is_active":true})).await.unwrap()
}

async fn wait_status(app: &App, id: i64, check: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(row) = app
                .db
                .one("printer_snapshots", json!({"printer_id":id}))
                .await
                .unwrap()
                && check(&row["status"])
            {
                return row["status"].clone();
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn mqtt_rejects_an_untrusted_device_or_another_printer_before_login() {
    let server = Server::start().await;
    let app = &server.app;
    let device = Device::from_row(app, &printer(app).await).unwrap();
    let mut disclosed = Vec::new();
    for (serial, trusted) in [("TEST01", false), ("OTHER01", true)] {
        let fake = Fake::with_identity(serial, trusted).await;
        let peer = async {
            let stream = fake.listener.accept().await.unwrap().0;
            let Ok(mut tls) = fake.tls.accept(stream).await else {
                return false;
            };
            let mut first = [0_u8; 1];
            matches!(tls.read(&mut first).await, Ok(1))
        };
        let attempt = crate::network::test_scope(mqtt::Session::connect(&device, fake.port()));
        let (sent, result) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(peer, attempt)
        })
        .await
        .unwrap();
        assert!(result.is_err());
        if sent {
            disclosed.push(serial);
        }
    }
    assert!(
        disclosed.is_empty(),
        "MQTT sent application bytes to {disclosed:?}"
    );
}

#[tokio::test]
async fn subscriptions_reconnect_merge_deltas_and_recover_running_jobs() {
    let server = Server::start().await;
    let app = &server.app;
    let row = printer(app).await;
    let id = crate::id(&row).unwrap();
    let fake = Fake::new().await;
    let ports = Ports {
        mqtt: fake.port(),
        ..PORTS
    };
    let monitor = async {
        for pass in 0..2 {
            let mut broker = fake.broker().await;
            broker.subscribe().await;
            assert_eq!(broker.command(true).await["pushing"]["command"], "pushall");
            assert_eq!(broker.command(true).await["info"]["command"], "get_version");
            assert_eq!(
                broker.command(true).await["print"]["command"],
                "extrusion_cali_get"
            );
            broker.report(json!({"info":{"command":"get_version","module":[{"name":"ota","sw_ver":"01.03.00.00"}]}})).await;
            broker.report(json!({"print":{"command":"push_status","gcode_state":"RUNNING","subtask_id":"332","subtask_name":"test",
                "gcode_file":"Metadata/plate_2.gcode","bed_temper":57,"mc_percent":10,"mc_remaining_time":21,"cfg":"40000",
                "ams":{"tray_exist_bits":"1","tray_now":"0","ams":[{"id":"0","humidity_raw":"29","tray":[{"id":"0","tray_type":"PLA","access_code":"dummy-code"},{"id":"1","tray_type":"PETG"}]}]},
                "access_code":"dummy-code"}})).await;
            broker
                .report(
                    json!({"print":{"command":"push_status","mc_percent":41+pass,"layer_num":16}}),
                )
                .await;
            let status = wait_status(app, id, |s| {
                s["progress"].as_f64() == Some(f64::from(41 + pass))
            })
            .await;
            assert_eq!(status["state"], "RUNNING");
            assert_eq!(status["provider_job_id"], "332");
            assert_eq!(status["current_plate_id"], 2);
            assert_eq!(status["firmware_version"], "01.03.00.00");
            assert_eq!(status["remaining_time"], 21);
            assert_eq!(status["temperatures"]["bed"].as_f64(), Some(57.0));
            assert_eq!(status["ams"][0]["humidity"], 29);
            assert_eq!(status["ams"][0]["tray"][0]["tray_type"], "PLA");
            assert!(status["ams"][0]["tray"][1]["tray_type"].is_null());
            assert_eq!(status["ams_filament_backup"], true);
            assert!(!status.to_string().contains("dummy-code"));
            if pass == 0 {
                let result = perform(app, &row, "logging/enable", &json!({}), ports)
                    .await
                    .unwrap();
                assert_eq!(result["logging_enabled"], true);
                drop(broker);
                wait_status(app, id, |s| s["connected"] == false).await;
            } else {
                let result = perform(app, &row, "logging", &json!({}), ports)
                    .await
                    .unwrap();
                assert!(list(&result["logs"]).len() >= 3);
                assert!(!result.to_string().contains("dummy-code"));
                assert!(!result.to_string().contains("access_code"));
                broker
                    .report(json!({"print":{"gcode_state":"FINISH","mc_percent":100}}))
                    .await;
                let done = wait_status(app, id, |s| s["state"] == "FINISH").await;
                assert_eq!(done["provider_job_id"], "332");
                app.shutdown.cancel();
            }
        }
    };
    let (result, ()) = tokio::time::timeout(
        Duration::from_secs(20),
        crate::network::test_scope(async { tokio::join!(run(app.clone(), ports), monitor) }),
    )
    .await
    .unwrap();
    result.unwrap();
}

#[tokio::test]
async fn dispatch_requires_completed_upload_and_tracks_ambiguous_start() {
    let server = Server::start().await;
    let app = &server.app;
    let row = printer(app).await;
    let fake = Fake::new().await;
    let ports = Ports {
        mqtt: fake.port(),
        ftp: fake.port(),
    };
    let file = b"local fake 3mf";
    let id = crate::id(&row).unwrap();
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":id}),
            json!({"status":{"id":id,"connected":true,"state":"IDLE"},"updated_at":crate::now()}),
        )
        .await
        .unwrap();
    tokio::fs::write(app.data_dir.join("input.3mf"), file)
        .await
        .unwrap();
    let correlation = uuid::Uuid::new_v4().to_string();
    let payload = json!({"filename":"test.3mf","file_path":"input.3mf","start":true,"options":{"provider_correlation_id":correlation,"plate_id":2,
        "ams_mapping":"[6,128,254,-1]","flow_cali":true,"nozzle_mapping":"[0,1]"}});
    app.db
        .update("printers", id, json!({"awaiting_plate_clear":true}))
        .await
        .unwrap();
    app.db
        .set_setting("require_plate_clear", "true")
        .await
        .unwrap();
    let blocked = crate::network::test_scope(perform(app, &row, "dispatch", &payload, ports))
        .await
        .unwrap_err();
    assert_eq!(blocked.status.as_u16(), 409);
    app.db
        .set_setting("require_plate_clear", "false")
        .await
        .unwrap();
    for (complete, ack) in [(false, false), (true, false), (true, true)] {
        let remote = format!("lc-{correlation}.3mf");
        let device = async {
            assert_eq!(
                fake.ftp(&format!("STOR /{remote}"), None, complete).await,
                file
            );
            if complete {
                let mut b = fake.broker().await;
                let command = b.command(ack).await;
                let print = &command["print"];
                assert_eq!(print["command"], "project_file");
                assert_eq!(print["param"], "Metadata/plate_2.gcode");
                assert_eq!(print["url"], format!("ftp://{remote}"));
                assert_eq!(print["file"], remote);
                assert_eq!(print["subtask_name"], "test");
                assert_eq!(print["flow_cali"], true);
                assert_eq!(print["ams_mapping"], json!([6, 128, -1, -1]));
                assert_eq!(
                    print["ams_mapping2"],
                    json!([{"ams_id":1,"slot_id":2},{"ams_id":128,"slot_id":0},{"ams_id":254,"slot_id":0},{"ams_id":255,"slot_id":255}])
                );
                assert_eq!(print["nozzle_mapping"], json!([0, 1]));
                assert!(print["task_id"].as_str().unwrap().parse::<i32>().unwrap() > 0);
                if ack {
                    b.finish().await;
                }
            }
        };
        let (r, ()) = tokio::time::timeout(
            Duration::from_secs(5),
            crate::network::test_scope(async {
                tokio::join!(perform(app, &row, "dispatch", &payload, ports), device)
            }),
        )
        .await
        .unwrap();
        if complete {
            let result = r.unwrap();
            assert_eq!(result["uncertain"], !ack);
            assert_eq!(result["started"], ack);
            assert_eq!(result["provider_correlation_id"], correlation);
        } else {
            assert!(r.is_err());
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(50), fake.listener.accept())
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn file_download_and_ams_control_use_tls_and_validated_fields() {
    let server = Server::start().await;
    let app = &server.app;
    let row = printer(app).await;
    let fake = Fake::new().await;
    let ports = Ports {
        mqtt: fake.port(),
        ftp: fake.port(),
    };
    let id = crate::id(&row).unwrap();
    app.db.upsert("printer_snapshots",json!({"printer_id":id}),json!({"status":{"id":id,"connected":true,"state":"IDLE","tray_now":255},"updated_at":crate::now()})).await.unwrap();
    let peer = async {
        fake.ftp("RETR /cache/a.3mf", Some(b"file bytes"), true)
            .await;
        let mut b = fake.broker().await;
        let c = b.command(true).await;
        assert_eq!(c["print"]["command"], "ams_change_filament");
        assert_eq!(c["print"]["ams_id"], 1);
        assert_eq!(c["print"]["slot_id"], 3);
        assert!(c["print"]["gcode"].is_null());
        b.finish().await;
        let mut b = fake.broker().await;
        let c = b.command(true).await;
        assert_eq!(c["print"]["command"], "extrusion_cali_sel");
        assert_eq!(c["print"]["tray_id"], 6);
        assert_eq!(c["print"]["cali_idx"], 3);
        assert_eq!(b.command(true).await["pushing"]["command"], "pushall");
        b.finish().await;
        let mut b = fake.broker().await;
        b.subscribe().await;
        assert_eq!(
            b.command(true).await["print"]["command"],
            "extrusion_cali_get"
        );
        b.report(json!({"print":{"command":"extrusion_cali_get","nozzle_diameter":"0.6","filaments":[]}})).await;
        b.report(json!({"print":{"command":"extrusion_cali_get","nozzle_diameter":"0.4","filaments":[{"cali_idx":3,"k_value":"0.025000","name":"PLA"}]}})).await;
        b.finish().await;
    };
    let caller = async {
        let r = perform(
            app,
            &row,
            "files/download",
            &json!({"path":"/cache/a.3mf"}),
            ports,
        )
        .await
        .unwrap();
        assert_eq!(r["filename"], "a.3mf");
        assert_eq!(
            tokio::fs::read(app.file(r["file_path"].as_str().unwrap()).unwrap())
                .await
                .unwrap(),
            b"file bytes"
        );
        let r = perform(
            app,
            &row,
            "ams/load",
            &json!({"tray_id":"7","gcode":"invalid"}),
            ports,
        )
        .await
        .unwrap();
        assert_eq!(r["success"], true);
        perform(
            app,
            &row,
            "slots/1/2/configure",
            &json!({"rfid_slot":true,"cali_idx":3,"kprofile_filament_id":"GFL99"}),
            ports,
        )
        .await
        .unwrap();
        let profiles = perform(
            app,
            &row,
            "kprofiles/get",
            &json!({"nozzle_diameter":"0.4"}),
            ports,
        )
        .await
        .unwrap();
        assert_eq!(profiles["profiles"][0]["slot_id"], 3);
        assert_eq!(profiles["profiles"][0]["k_value"], "0.025000");
    };
    tokio::time::timeout(
        Duration::from_secs(5),
        crate::network::test_scope(async { tokio::join!(peer, caller) }),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn hms_requires_printer_report_beyond_broker_ack() {
    let server = Server::start().await;
    let app = &server.app;
    let row = printer(app).await;
    let id = crate::id(&row).unwrap();
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":id}),
            json!({"status":{"id":id,"connected":true,"state":"PAUSE"},"updated_at":crate::now()}),
        )
        .await
        .unwrap();
    let fake = Fake::new().await;
    let ports = Ports {
        mqtt: fake.port(),
        ..PORTS
    };
    for report in [Some("RUNNING"), Some("PAUSE"), None] {
        let peer = async {
            let mut broker = fake.broker().await;
            broker.subscribe().await;
            let c = broker.command(true).await;
            assert_eq!(c["print"]["err"], "18446744073709551615");
            assert_eq!(c["print"]["job_id"], "774");
            assert_eq!(broker.command(true).await["pushing"]["command"], "pushall");
            if let Some(state) = report {
                broker
                    .report(json!({"print":{"command":"push_status","gcode_state":state,"subtask_id":"774"}}))
                    .await;
            }
            broker.finish().await;
        };
        let body =
            json!({"action":"IGNORE_RESUME","job_id":"774","print_error":"FFFFFFFFFFFFFFFF"});
        let ((), result) = tokio::time::timeout(
            Duration::from_secs(5),
            crate::network::test_scope(async {
                tokio::join!(peer, perform(app, &row, "hms/execute-action", &body, ports))
            }),
        )
        .await
        .unwrap();
        if report == Some("RUNNING") {
            assert_eq!(result.unwrap()["confirmed"], true);
        } else {
            assert_eq!(result.unwrap_err().status.as_u16(), 502);
        }
    }
}

#[test]
fn controls_reject_unbounded_or_unsupported_inputs() {
    let status = json!({"tray_now":3,"state":"RUNNING"});
    for (op, payload) in [
        ("temperature/bed", json!({"target":141})),
        ("temperature/nozzle", json!({"target":"200\nG28"})),
        ("temperature/chamber", json!({"target":45})),
        ("ams/load", json!({"tray_id":16})),
        ("ams/0/slot/1/refresh", json!({})),
        ("gcode", json!({"gcode":"test"})),
        ("emergency-stop", json!({})),
        ("xy-jog", json!({"x":"NaN"})),
        ("print-speed", json!({"mode":0})),
        ("fan-speed", json!({"fan":"part","speed":101})),
    ] {
        assert!(
            commands::build(op, &payload, "P1S", &status).is_err(),
            "{op}"
        );
    }
    for path in ["/../file", "/tmp\r\nDELE /a", "/a\\b", "/a/../b"] {
        assert!(ftp::path(path).is_err());
    }
}

#[tokio::test]
async fn reconciliation_failure_does_not_retire_worker() {
    let server = Server::start().await;
    let app = &server.app;
    async fn rename(db: &crate::Db, sql: &'static str) {
        match db {
            crate::Db::Sqlite(pool) => {
                sqlx::query(sql).execute(pool).await.unwrap();
            }
            crate::Db::Postgres(pool) => {
                sqlx::query(sql).execute(pool).await.unwrap();
            }
        }
    }
    rename(
        &app.db,
        "ALTER TABLE printers RENAME TO unavailable_printers",
    )
    .await;
    let monitor = async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        rename(
            &app.db,
            "ALTER TABLE unavailable_printers RENAME TO printers",
        )
        .await;
        printer(app).await;
    };
    let fake = Fake::new().await;
    let ports = Ports {
        mqtt: fake.port(),
        ..PORTS
    };
    crate::network::test_scope(async {
        tokio::select! {
            result=run(app.clone(),ports)=>panic!("worker retired: {result:?}"),
            _=async {monitor.await; fake.broker().await;}=>{},
            _=tokio::time::sleep(Duration::from_secs(8))=>panic!("no retry"),
        }
    })
    .await;
}

#[test]
fn external_slot_deltas_preserve_other_spool_and_omitted_fields() {
    let mut s = json!({"nozzles":[{},{}],"vt_tray":[]});
    for d in [
        json!({"vir_slot":[{"id":254,"tray_type":"PLA"},{"id":255,"tray_type":"PETG"}]}),
        json!({"vir_slot":[{"id":"255","remain":42}]}),
        json!({"vt_tray":{"id":254,"remain":30}}),
    ] {
        ams::apply(&mut s, &d, &Value::Null, &HashMap::new(), "H2D");
    }
    assert_eq!(
        s["vt_tray"],
        json!([{"id":254,"tray_type":"PLA","remain":30},{"id":255,"tray_type":"PETG","remain":42}])
    );
}

#[test]
fn camera_halt_matches_requested_behavior() {
    for (sensitivity, halt) in [("low", false), ("never_halt", true)] {
        let (wire,response)=commands::build("print-options",&json!({"module_name":"spaghetti_detector","enabled":true,"print_halt":halt,"sensitivity":sensitivity}),"H2D",&Value::Null).unwrap();
        assert_eq!(wire[0]["xcam"]["print_halt"], false);
        assert_eq!(response["print_halt"], false);
    }
}

#[tokio::test]
async fn live_dual_nozzles_do_not_invalidate_persisted_configuration() {
    let server = Server::start().await;
    let app = &server.app;
    let row = printer(app).await;
    let id = crate::id(&row).unwrap();
    app.db
        .update("printers", id, json!({"model":"Unknown","nozzle_count":1}))
        .await
        .unwrap();
    let row = app.db.get("printers", id).await.unwrap();
    app.db.upsert("printer_snapshots",json!({"printer_id":id}),json!({"status":{"id":id,"connected":true,"state":"IDLE","nozzles":[{},{}]},"updated_at":crate::now()})).await.unwrap();
    let fake = Fake::new().await;
    let ports = Ports {
        mqtt: fake.port(),
        ftp: fake.port(),
    };
    tokio::fs::write(app.data_dir.join("input.3mf"), b"test")
        .await
        .unwrap();
    let payload = json!({"filename":"test.3mf","file_path":"input.3mf","start":true,"options":{"provider_correlation_id":"11000000-0000-4000-8000-000000000001","nozzle_mapping":[0,1]}});
    let peer = async {
        fake.ftp(
            "STOR /lc-11000000-0000-4000-8000-000000000001.3mf",
            None,
            true,
        )
        .await;
        let mut b = fake.broker().await;
        assert_eq!(
            b.command(true).await["print"]["nozzle_mapping"],
            json!([0, 1])
        );
        b.finish().await;
    };
    tokio::time::timeout(
        Duration::from_secs(5),
        crate::network::test_scope(async {
            tokio::join!(
                async {
                    perform(app, &row, "dispatch", &payload, ports)
                        .await
                        .unwrap();
                },
                peer
            );
        }),
    )
    .await
    .unwrap();
}

fn plate_archive(xml: &str) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "Metadata/slice_info.config",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

#[tokio::test]
async fn unknown_plate_never_authorizes_first_plate_objects() {
    let server = Server::start().await;
    let app = &server.app;
    let d = Device::from_row(app, &printer(app).await).unwrap();
    let fake = Fake::new().await;
    let s = json!({"state":"RUNNING","subtask_name":"test"});
    let out = tokio::time::timeout(
        Duration::from_secs(1),
        crate::network::test_scope(objects::load(app, &d, &s, fake.port())),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(out["objects"], json!([]));
}

#[tokio::test]
async fn objects_recheck_plate() {
    check_objects(true).await;
}
#[tokio::test]
async fn objects_search_past_unusable_archives() {
    check_objects(false).await;
}
async fn check_objects(changed: bool) {
    let server = Server::start().await;
    let app = &server.app;
    let d = Device::from_row(app, &printer(app).await).unwrap();
    let fake = Fake::new().await;
    let s = json!({"id":d.id,"connected":true,"state":"RUNNING","subtask_name":"test","current_plate_id":2,"provider_correlation_id":"bambu:1"});
    let stale =
        plate_archive(r#"<plate plate_idx="1"><object identify_id="3" name="old"/></plate>"#);
    let valid =
        plate_archive(r#"<plate plate_idx="2"><object identify_id="4" name="current"/></plate>"#);
    {
        let mut current = s.clone();
        if changed {
            current["current_plate_id"] = json!(3);
        }
        app.db
            .upsert(
                "printer_snapshots",
                json!({"printer_id":d.id}),
                json!({"status":current,"updated_at":crate::now()}),
            )
            .await
            .unwrap();
        let peer = async {
            let mut c = fake.login().await;
            if !changed {
                fake.transfer(&mut c, "RETR /test.gcode.3mf", Some(&stale), true)
                    .await;
            }
            fake.transfer(
                &mut c,
                if changed {
                    "RETR /test.gcode.3mf"
                } else {
                    "RETR /cache/test.gcode.3mf"
                },
                Some(&valid),
                true,
            )
            .await;
        };
        let (out, ()) = tokio::time::timeout(
            Duration::from_secs(4),
            crate::network::test_scope(async {
                tokio::join!(objects::load(app, &d, &s, fake.port()), peer)
            }),
        )
        .await
        .unwrap();
        if changed {
            assert_eq!(out.unwrap_err().status.as_u16(), 409);
        } else {
            assert_eq!(out.unwrap()["objects"][0]["id"], 4);
        }
    }
}

#[tokio::test]
async fn queued_objects_use_the_dispatched_file_even_with_a_shared_display_name() {
    let server = Server::start().await;
    let app = &server.app;
    let d = Device::from_row(app, &printer(app).await).unwrap();
    let fake = Fake::new().await;
    let correlation = uuid::Uuid::new_v4().to_string();
    let s = json!({"id":d.id,"connected":true,"state":"RUNNING","subtask_name":"test","current_plate_id":2,"provider_correlation_id":correlation,"provider_job_id":dispatch::job_id(&correlation)});
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":d.id}),
            json!({"status":s,"updated_at":crate::now()}),
        )
        .await
        .unwrap();
    let empty = plate_archive(r#"<plate plate_idx="2"/>"#);
    let name = format!("RETR /lc-{correlation}.3mf");
    let (result, _) = tokio::time::timeout(
        Duration::from_secs(4),
        crate::network::test_scope(async {
            tokio::join!(
                objects::load(app, &d, &s, fake.port()),
                fake.ftp(&name, Some(&empty), true)
            )
        }),
    )
    .await
    .unwrap();
    assert_eq!(result.unwrap()["total"], 0);
}

#[tokio::test]
async fn unknown_models_preserve_explicit_external_ids() {
    let server = Server::start().await;
    let app = &server.app;
    let mut row = printer(app).await;
    for (model, expected) in [("Unknown", 255), ("P1S", 254), ("H2D", 255)] {
        row["model"] = json!(model);
        let d = Device::from_row(app, &row).unwrap();
        let mut state = status::State::new(app, &d).await.unwrap();
        state.apply(
            &json!({"print":{"gcode_state":"IDLE","vir_slot":[{"id":255,"tray_type":"PLA"}]}}),
            &d,
        );
        state.save(app, &d).await.unwrap();
        assert_eq!(
            app.status(d.id).await.unwrap()["vt_tray"][0]["id"],
            expected
        );
    }
}

#[tokio::test]
async fn legacy_printer_tls12_checks_issuer_and_serial_before_application_data() {
    use openssl::{
        asn1::{Asn1Integer, Asn1Time},
        bn::BigNum,
        hash::MessageDigest,
        pkey::PKey,
        rsa::Rsa,
        ssl::{SslAcceptor, SslMethod, SslVersion},
        x509::{X509, X509NameBuilder},
    };
    use std::io::Read;
    use tokio_rustls::{TlsConnector, rustls::pki_types::ServerName};

    let ca = X509::from_der(test_ca().der()).unwrap();
    let signer = PKey::private_key_from_der(&test_ca().key().serialize_der()).unwrap();
    let key = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
    for (serial, trusted, scheme) in [
        ("OTHER01", true, "RSA+SHA512"),
        ("TEST01", false, "RSA+SHA512"),
        ("TEST01", true, "RSA+SHA256"),
        ("TEST01", true, "RSA+SHA512"),
        ("TEST01", true, "RSA+SHA384"),
    ] {
        let mut subject = X509NameBuilder::new().unwrap();
        subject.append_entry_by_text("CN", serial).unwrap();
        let subject = subject.build();
        let mut leaf = X509::builder().unwrap();
        leaf.set_version(0).unwrap();
        leaf.set_serial_number(&Asn1Integer::from_bn(&BigNum::from_u32(43).unwrap()).unwrap())
            .unwrap();
        leaf.set_subject_name(&subject).unwrap();
        leaf.set_issuer_name(if trusted { ca.subject_name() } else { &subject })
            .unwrap();
        leaf.set_pubkey(&key).unwrap();
        leaf.set_not_before(&Asn1Time::days_from_now(0).unwrap())
            .unwrap();
        leaf.set_not_after(&Asn1Time::days_from_now(1).unwrap())
            .unwrap();
        leaf.sign(
            if trusted { &signer } else { &key },
            MessageDigest::sha256(),
        )
        .unwrap();
        let mut server = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls_server()).unwrap();
        server
            .set_max_proto_version(Some(SslVersion::TLS1_2))
            .unwrap();
        server.set_sigalgs_list(scheme).unwrap();
        server.set_certificate(&leaf.build()).unwrap();
        server.set_private_key(&key).unwrap();
        let server = server.build();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let received = tokio::task::spawn_blocking(move || {
            let (socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let Ok(mut tls) = server.accept(socket) else {
                return false;
            };
            let mut first = [0u8; 1];
            tls.read_exact(&mut first).is_ok() && first == [42]
        });
        let config = tls::config("TEST01", false).unwrap();
        let connection = tokio::time::timeout(Duration::from_secs(5), async {
            let socket = tokio::net::TcpStream::connect(address).await.unwrap();
            TlsConnector::from(config)
                .connect(ServerName::from(address.ip()), socket)
                .await
        })
        .await
        .unwrap();
        let expected = trusted && serial == "TEST01";
        if expected {
            let mut socket = connection
                .expect("a verified X.509 v1 printer must complete the signed TLS 1.2 handshake");
            socket.write_all(&[42]).await.unwrap();
            socket.flush().await.unwrap();
        } else {
            assert!(connection.is_err());
        }
        assert_eq!(received.await.unwrap(), expected);
    }
}
