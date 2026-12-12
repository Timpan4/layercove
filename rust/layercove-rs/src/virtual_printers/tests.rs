//! End-to-end slicer fixtures. Bind the real worker's service ports to
//! ephemeral loopback sockets, never a production IP or a physical printer.
use super::*;
use crate::testing::Server;
use std::{
    io::{Cursor, Write},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpStream, UdpSocket},
    time::timeout,
};
use tokio_rustls::{
    TlsConnector,
    client::TlsStream,
    rustls::{
        ClientConfig, RootCertStore,
        pki_types::{CertificateDer, ServerName},
    },
};
use zip::{ZipWriter, write::SimpleFileOptions};

const IP: Ipv4Addr = Ipv4Addr::LOCALHOST;
type Client = TlsStream<TcpStream>;

fn sliced_job() -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("3D/3dmodel.model", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(br#"<model><metadata name="Title">Knob &amp; base</metadata></model>"#)
        .unwrap();
    zip.start_file("Metadata/slice_info.config", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(
        br##"<config>
       <plate><metadata key="index" value="1"/><metadata key="prediction" value="42"/>
         <filament id="2" type="PLA" color="#FF0000" used_g="2.1"/></plate>
       <plate><metadata key="index" value="3"/>
         <filament id="4" type="ABS" color="#000000" used_g="3.3"/></plate>
    </config>"##,
    )
    .unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn title_plates_and_incomplete_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Job.gcode.3mf");
    let bytes = sliced_job();
    std::fs::write(&path, &bytes).unwrap();
    let job = metadata::inspect(&path).unwrap();
    assert_eq!(job.title.as_deref(), Some("Knob & base"));
    assert_eq!(job.plates.len(), 2);
    assert_eq!(job.plates[0].seconds, Some(42));
    assert_eq!(job.plates[1].number, 3);
    assert_eq!(job.plates[1].overrides[0]["slot_id"], 4);
    std::fs::write(&path, &bytes[..bytes.len() - 18]).unwrap();
    assert!(metadata::inspect(&path).is_err());
}

fn connector(der: Vec<u8>) -> TlsConnector {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(der)).unwrap();
    let provider = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider();
    let config = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

async fn tls(connector: &TlsConnector, port: u16) -> Client {
    let name = ServerName::IpAddress(IP.into());
    connector
        .connect(name, TcpStream::connect((IP, port)).await.unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn separate_virtual_printers_share_the_trusted_ca() {
    let dir = tempfile::tempdir().unwrap();
    let mut cert = None;
    for serial in ["00M00A391800001", "01P00A391800002"] {
        let acceptor = certificate::acceptor(dir.path(), serial, IP, IP).unwrap();
        let pem = std::fs::read(dir.path().join("virtual_printer/certs/bbl_ca.crt")).unwrap();
        let ca = cert.get_or_insert_with(|| openssl::x509::X509::from_pem(&pem).unwrap());
        let client = connector(ca.to_der().unwrap());
        let socket = tokio::net::TcpListener::bind((IP, 0)).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        timeout(Duration::from_secs(8), async {
            let (_, mut conn) = tokio::join!(
                async {
                    let (stream, _) = socket.accept().await.unwrap();
                    let mut s = acceptor.accept(stream).await.unwrap();
                    s.write_all(b"ready").await.unwrap();
                    s.shutdown().await.unwrap();
                },
                tls(&client, port)
            );
            let mut bytes = Vec::new();
            conn.read_to_end(&mut bytes).await.unwrap();
            assert_eq!(bytes, b"ready");
        })
        .await
        .expect("virtual printer TLS exchange timed out");
    }
}

async fn ftp(control: &mut BufReader<Client>, cmd: &str, expected: &str) -> String {
    if !cmd.is_empty() {
        control
            .write_all(format!("{cmd}\r\n").as_bytes())
            .await
            .unwrap();
    }
    let mut line = String::new();
    control.read_line(&mut line).await.unwrap();
    assert!(
        line.starts_with(expected),
        "expected {expected}, received {line}"
    );
    line
}

async fn login(connector: &TlsConnector, port: u16) -> BufReader<Client> {
    let mut control = BufReader::new(tls(connector, port).await);
    ftp(&mut control, "", "220").await;
    ftp(&mut control, "EPSV", "530").await;
    ftp(&mut control, "USER bblp", "331").await;
    ftp(&mut control, "PASS bad-code", "530").await;
    ftp(&mut control, "STOR test.3mf", "530").await;
    ftp(&mut control, "PASS demo1234", "230").await;
    ftp(&mut control, "PROT P", "200").await;
    control
}

async fn store(
    connector: &TlsConnector,
    ctl: &mut BufReader<Client>,
    data: &[u8],
    early: bool,
    result: &str,
) {
    let port = if early {
        let line = ftp(ctl, "PASV", "227").await;
        let numbers: Vec<u16> = line
            .split_once('(')
            .unwrap()
            .1
            .split_once(')')
            .unwrap()
            .0
            .split(',')
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(&numbers[..4], &[127, 0, 0, 1]);
        numbers[4] * 256 + numbers[5]
    } else {
        let line = ftp(ctl, "EPSV", "229").await;
        line.split('|').nth(3).unwrap().parse::<u16>().unwrap()
    };
    let mut sock = if early {
        Some(tls(connector, port).await)
    } else {
        None
    };
    ftp(ctl, "STOR /cache/Job.gcode.3mf", "150").await;
    let mut sock = match sock.take() {
        Some(stream) => stream,
        None => tls(connector, port).await,
    };
    sock.write_all(data).await.unwrap();
    sock.shutdown().await.unwrap();
    ftp(ctl, "", result).await;
}

async fn discover(ports: &[u16]) {
    let listener = UdpSocket::bind((IP, 0)).await.unwrap();
    listener
        .send_to(
            b"M-SEARCH * HTTP/1.1\r\nST: ssdp:all\r\n\r\n",
            (IP, ports[4]),
        )
        .await
        .unwrap();
    let mut data = [0; 1024];
    let len = listener.recv(&mut data).await.unwrap();
    let reply = std::str::from_utf8(&data[..len]).unwrap();
    assert!(reply.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(reply.contains("Location: 127.0.0.1\r\n"));
    assert!(reply.contains("USN: 00M00A391800001\r\n"));
    assert!(!reply.contains("demo1234"));
    let mut control = TcpStream::connect((IP, ports[2])).await.unwrap();
    let body = br#"{"login":{"command":"detect","sequence_id":"20000"}}"#;
    control.write_u16_le(0xa5a5).await.unwrap();
    control
        .write_u16_le(u16::try_from(body.len() + 6).unwrap())
        .await
        .unwrap();
    control.write_all(body).await.unwrap();
    control.write_u16_le(0xa7a7).await.unwrap();
    assert_eq!(control.read_u16_le().await.unwrap(), 0xa5a5);
    let len = control.read_u16_le().await.unwrap();
    assert!((7..=4096).contains(&len));
    let mut result = vec![0; usize::from(len) - 6];
    control.read_exact(&mut result).await.unwrap();
    assert_eq!(control.read_u16_le().await.unwrap(), 0xa7a7);
    #[derive(serde::Deserialize)]
    struct Detection {
        login: Login,
    }
    #[derive(serde::Deserialize)]
    struct Login {
        sequence_id: u32,
        id: String,
        command: String,
    }
    let info: Detection = serde_json::from_str(std::str::from_utf8(&result).unwrap()).unwrap();
    assert_eq!(info.login.command, "detect");
    assert_eq!(info.login.sequence_id, 3021);
    assert_eq!(info.login.id, "00M00A391800001");
}

async fn ports(app: &App, vp_id: i64) -> Vec<u16> {
    timeout(Duration::from_secs(12), async {
        loop {
            if let Some(row) = app
                .db
                .one(RUNTIME, json!({"virtual_printer_id":vp_id}))
                .await
                .unwrap()
            {
                let status = &row["status"];
                assert_eq!(status["running"], true, "{status}");
                return serde_json::from_value(status["ports"].clone()).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("worker did not publish listener readiness")
}

async fn update(s: &Server, endpoint: &str, body: Value) -> Value {
    let request = if endpoint.ends_with("virtual-printers") {
        s.client.post(endpoint)
    } else {
        s.client.put(endpoint)
    };
    request
        .json(&body)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap()
}

async fn options(client: &TlsConnector, port: u16) {
    use bytes::BytesMut;
    use rumqttc::mqttbytes::{
        Error, QoS,
        v4::{Connect, Packet, Publish},
    };
    let mut conn = tls(client, port).await;
    let mut packet = Connect::new("loopback-test");
    packet.set_login("bblp", "demo1234");
    let mut bytes = BytesMut::new();
    Packet::Connect(packet).write(&mut bytes, 4096).unwrap();
    conn.write_all(&bytes).await.unwrap();
    let mut ack = [0; 4];
    conn.read_exact(&mut ack).await.unwrap();
    assert_eq!(ack, [0x20, 2, 0, 0]);
    let data = json!({"print":{"command":"project_file","sequence_id":"20003","file":"Job.gcode.3mf","subtask_name":"Job","bed_leveling":0,"nozzle_mapping":[2,1]}});
    let publish = Publish::new(
        "device/CACHED/request",
        QoS::AtMostOnce,
        format!("{data}\0"),
    );
    bytes.clear();
    Packet::Publish(publish).write(&mut bytes, 4096).unwrap();
    conn.write_all(&bytes).await.unwrap();
    bytes.clear();
    loop {
        match Packet::read(&mut bytes, 8192) {
            Ok(Packet::Publish(p)) => {
                let reply: Value = serde_json::from_slice(&p.payload).unwrap();
                if reply["print"]["command"] == "project_file" {
                    assert_eq!(p.topic, "device/CACHED/report");
                    assert_eq!(reply["print"]["sequence_id"], "20003");
                    return;
                }
            }
            Err(Error::InsufficientBytes(_)) => {
                assert_ne!(conn.read_buf(&mut bytes).await.unwrap(), 0)
            }
            _ => panic!("Unexpected MQTT packet"),
        }
    }
}

#[tokio::test]
async fn proxy_preserves_printer_tls_and_stops_when_the_printer_is_disabled() {
    timeout(Duration::from_secs(15), async {
        let s = Server::start().await;
        let mut app = s.app.clone();
        app.shutdown = app.shutdown.child_token();
        let printer = app.db.insert("printers",json!({
            "name":"Lan target","provider":"bambu","model":"X1C","serial_number":"00M00A391800001",
            "ip_address":IP,"access_code":app.encrypt("fixture1").unwrap(),"is_active":true
        })).await.unwrap();
        let pid = id(&printer).unwrap();
        app.db
            .insert(
                "printer_snapshots",
                json!({"printer_id":pid,
                    "status":{"id":pid,"connected":true,"state":"IDLE"},"updated_at":crate::now()
                }),
            )
            .await
            .unwrap();
        let row = update(
            &s,
            &s.url("/api/v1/virtual-printers"),
            json!({
                "mode":"proxy","target_printer_id":pid,"bind_ip":IP,"enabled":true
            }),
        )
        .await;
        let fixture = tempfile::tempdir().unwrap();
        let acceptor = certificate::acceptor(fixture.path(), "00M00A391800001", IP, IP).unwrap();
        let pem = std::fs::read(fixture.path().join("virtual_printer/certs/bbl_ca.crt")).unwrap();
        let cert = openssl::x509::X509::from_pem(&pem).unwrap();
        let client = connector(cert.to_der().unwrap());
        let listener = tokio::net::TcpListener::bind((IP, 0)).await.unwrap();
        let remote = target::Ports {
            ftps: listener.local_addr().unwrap().port(),
            mqtt: listener.local_addr().unwrap().port(),
            auxiliary: vec![],
        };
        let worker = tokio::spawn(crate::network::test_scope(service::run_with_ports(
            app.clone(),
            [0; 5],
            remote,
        )));
        let local = ports(&app, id(&row).unwrap()).await;
        discover(&local).await;
        let target = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut session = acceptor.accept(socket).await.unwrap();
            session.write_all(b"220 Printer online\r\n").await.unwrap();
            let mut line = [0; 6];
            session.read_exact(&mut line).await.unwrap();
            assert_eq!(&line, b"NOOP\r\n");
            session.write_all(b"200 OK\r\n").await.unwrap();
            let mut byte = [0u8; 1];
            match session.read(&mut byte).await {
                Ok(0) => {}
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {}
                other => panic!("expected a closed forwarding tunnel, got {other:?}"),
            }
        });
        let mut control = BufReader::new(tls(&client, local[0]).await);
        let mut greeting = String::new();
        control.read_line(&mut greeting).await.unwrap();
        assert_eq!(greeting, "220 Printer online\r\n");
        ftp(&mut control, "NOOP", "200").await;
        app.db
            .update("printers", pid, json!({"is_active":false}))
            .await
            .unwrap();
        target.await.unwrap();
        timeout(Duration::from_secs(3), async {
            loop {
                match TcpStream::connect((IP, local[0])).await {
                    Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => break,
                    Err(e) => panic!("unexpected listener error {e}"),
                    Ok(stream) => drop(stream),
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("forwarding listener still accepts connections");
        assert!(app.db.list("device_commands").await.unwrap().is_empty());
        assert!(app.db.list("print_queue").await.unwrap().is_empty());
        app.shutdown.cancel();
        worker.await.unwrap().unwrap();
    })
    .await
    .expect("local printer forwarding timed out");
}

#[tokio::test]
async fn authenticated_slicer_uploads_and_live_reconfiguration() {
    crate::network::test_scope(timeout(Duration::from_secs(40), async {
        let s = Server::start().await;
        let api = s.url("/api/v1/virtual-printers");
        let row = update(
            &s,
            &api,
            json!({"mode":"review","enabled":true,"bind_ip":IP,"access_code":"demo1234"}),
        )
        .await;
        let vp_id = id(&row).unwrap();
        let endpoint = format!("{api}/{vp_id}");
        let mut app = s.app.clone();
        app.shutdown = app.shutdown.child_token();
        let worker = tokio::spawn(service::run(app.clone(), [0; 5]));
        let first = ports(&app, vp_id).await;
        let ca = s
            .client
            .get(format!("{api}/ca-certificate"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let cert = openssl::x509::X509::from_pem(text(&ca["pem"]).as_bytes()).unwrap();
        let client = connector(cert.to_der().unwrap());
        discover(&first).await;
        let diagnostic = s
            .client
            .get(format!("{endpoint}/diagnostic"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(diagnostic["overall"], "ok");
        let bytes = sliced_job();
        let mut ctl = login(&client, first[0]).await;
        store(&client, &mut ctl, &bytes[..bytes.len() - 10], false, "426").await;
        assert!(app.db.list("pending_uploads").await.unwrap().is_empty());
        store(&client, &mut ctl, &bytes, true, "226").await;
        store(&client, &mut ctl, &bytes, false, "226").await;
        let inbox = s
            .client
            .get(s.url("/api/v1/pending-uploads"))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(inbox.as_array().unwrap().len(), 2);
        assert_eq!(inbox[0]["display_name"], "Knob & base");
        assert_eq!(inbox[0]["source_ip"], "127.0.0.1");
        let pending = app.db.list("pending_uploads").await.unwrap();
        assert_ne!(pending[0]["file_path"], pending[1]["file_path"]);
        for job in pending {
            assert_eq!(
                std::fs::read(app.file(text(&job["file_path"])).unwrap()).unwrap(),
                bytes
            );
        }
        update(
            &s,
            &endpoint,
            json!({"mode":"queue","auto_dispatch":false,"queue_force_color_match":true}),
        )
        .await;
        let second = ports(&app, vp_id).await;
        let mut ctl = login(&client, second[0]).await;
        store(&client, &mut ctl, &bytes, false, "226").await;
        options(&client, second[1]).await;
        let mut queue = app.db.list("print_queue").await.unwrap();
        queue.sort_by_key(|row| row["position"].as_i64());
        assert_eq!(queue.len(), 2);
        assert_eq!(queue[0]["plate_id"], 1);
        assert_eq!(queue[1]["plate_id"], 3);
        assert_eq!(queue[1]["target_model"], "X1C");
        assert_eq!(queue[1]["required_filament_types"], r#"["ABS"]"#);
        assert_eq!(queue[0]["archive_id"], queue[1]["archive_id"]);
        assert_eq!(queue[0]["manual_start"], true);
        assert_eq!(queue[0]["bed_levelling"], false);
        assert_eq!(queue[1]["nozzle_mapping"], "[2,1]");
        assert_eq!(
            serde_json::from_str::<Value>(text(&queue[1]["filament_overrides"])).unwrap()[0],
            json!({"slot_id":4,"type":"ABS","color":"#000000","force_color_match":true})
        );
        assert_eq!(app.db.list("print_archives").await.unwrap().len(), 1);
        app.db
            .set_setting("virtual_printer_archive_name_source", "filename")
            .await
            .unwrap();
        update(&s, &endpoint, json!({"mode":"immediate"})).await;
        let third = ports(&app, vp_id).await;
        let mut ctl = login(&client, third[0]).await;
        store(&client, &mut ctl, &bytes, false, "226").await;
        let archives = app.db.list("print_archives").await.unwrap();
        assert_eq!(archives.len(), 2);
        assert!(archives.iter().any(|a| a["print_name"] == "Job"));
        assert_eq!(app.db.list("print_queue").await.unwrap().len(), 2);
        // Leave an upload in progress. Shutdown must drop the partial file
        // without committing it, even with both control and data TLS open.
        let line = ftp(&mut ctl, "EPSV", "229").await;
        let port = line.split('|').nth(3).unwrap().parse::<u16>().unwrap();
        ftp(&mut ctl, "STOR /cache/unfinished.3mf", "150").await;
        let mut partial = tls(&client, port).await;
        partial.write_all(&bytes[..100]).await.unwrap();
        partial.flush().await.unwrap();
        let partial_path = timeout(Duration::from_secs(3), async {
            loop {
                for entry in std::fs::read_dir(app.data_dir.join("archive/unassigned"))
                    .unwrap()
                    .flatten()
                {
                    let path = entry.path().join("unfinished.3mf");
                    if entry.file_name().to_string_lossy().starts_with("vp-")
                        && path.metadata().is_ok_and(|m| m.len() == 100)
                    {
                        return path;
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("worker never staged the partial upload");
        app.shutdown.cancel();
        worker.await.unwrap().unwrap();
        assert!(!partial_path.exists() && !partial_path.parent().unwrap().exists());
        assert!(app.db.list(RUNTIME).await.unwrap().is_empty());
        assert_eq!(app.db.list("print_archives").await.unwrap().len(), 2);
        assert_eq!(
            std::fs::read_dir(app.data_dir.join("archive/unassigned"))
                .unwrap()
                .count(),
            2
        );
    }))
    .await
    .expect("slicer fixture timed out");
}
