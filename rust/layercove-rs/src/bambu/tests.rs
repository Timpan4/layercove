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

struct Fake {
    listener: TcpListener,
    tls: TlsAcceptor,
}

impl Fake {
    async fn new() -> Self {
        let cert = rcgen::generate_simple_self_signed(vec!["printer.invalid".into()]).unwrap();
        let config = ServerConfig::builder_with_provider(
            tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().into(),
        )
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.cert.der().clone()],
            PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()).into(),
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
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        // An untrusted PASV host must never move the transfer off the control peer.
        dialog(
            &mut control,
            "PASV",
            &format!("227 Passive (127,0,0,2,{},{})", port / 256, port % 256),
        )
        .await;
        let conn = listener.accept().await.unwrap().0;
        dialog(&mut control, transfer, "150 opening").await;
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
        let device = async {
            assert_eq!(fake.ftp("STOR /test.3mf", None, complete).await, file);
            if complete {
                let mut b = fake.broker().await;
                let command = b.command(ack).await;
                let print = &command["print"];
                assert_eq!(print["command"], "project_file");
                assert_eq!(print["param"], "Metadata/plate_2.gcode");
                assert_eq!(print["url"], "ftp://test.3mf");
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
    for report in [true, false] {
        let peer = async {
            let mut broker = fake.broker().await;
            broker.subscribe().await;
            let c = broker.command(true).await;
            assert_eq!(c["print"]["err"], "18446744073709551615");
            assert_eq!(c["print"]["job_id"], "774");
            assert_eq!(broker.command(true).await["pushing"]["command"], "pushall");
            if report {
                broker
                    .report(json!({"print":{"command":"push_status","gcode_state":"RUNNING"}}))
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
        if report {
            assert_eq!(result.unwrap()["success"], true);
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
