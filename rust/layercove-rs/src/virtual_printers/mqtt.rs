//! Slicer-side MQTT 3.1.1 endpoint. Commands only affect virtual upload
//! state and options for matching queue jobs. Never forward a device command.
use super::{
    service::{Instance, Socket},
    *,
};
use bytes::BytesMut;
use rumqttc::mqttbytes::{
    Error, QoS,
    v4::{ConnAck, ConnectReturnCode, Packet, PubAck, Publish, SubAck, SubscribeReasonCode},
};
use std::{net::IpAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::{Instant, MissedTickBehavior, interval, timeout},
};

const MAX_PACKET: usize = 256 * 1024;

async fn read(io: &mut Socket, buf: &mut BytesMut) -> ApiResult<Packet> {
    loop {
        match Packet::read(buf, MAX_PACKET) {
            Ok(p) => return Ok(p),
            Err(Error::InsufficientBytes(_)) if buf.len() <= MAX_PACKET => {
                if io.read_buf(buf).await? == 0 {
                    return Err(ApiError::bad("MQTT closed"));
                }
            }
            Err(_) => return Err(ApiError::bad("Invalid MQTT packet")),
        }
    }
}

async fn send(io: &mut Socket, packet: Packet) -> ApiResult<()> {
    let mut bytes = BytesMut::new();
    packet
        .write(&mut bytes, MAX_PACKET)
        .map_err(|_| ApiError::bad("Invalid MQTT packet"))?;
    timeout(Duration::from_secs(10), io.write_all(&bytes))
        .await
        .map_err(|_| ApiError::bad("MQTT write timed out"))??;
    Ok(())
}

async fn report(io: &mut Socket, serial: &str, body: Value) -> ApiResult<()> {
    let data = Publish::new(
        format!("device/{serial}/report"),
        QoS::AtMostOnce,
        serde_json::to_vec(&body)?,
    );
    send(io, Packet::Publish(data)).await
}

fn status(vp: &Instance, seq: u64) -> Value {
    let mut state = vp.progress.borrow().clone();
    let idle = json!({"command":"push_status","sequence_id":seq.to_string(),"msg":0,"mc_print_stage":"",
        "mc_percent":0,"mc_remaining_time":0,"print_error":0,"print_type":"","wifi_signal":"-44dBm",
        "bed_temper":25.0,"bed_target_temper":0.0,"nozzle_temper":25.0,"nozzle_target_temper":0.0,
        "chamber_temper":25.0,"spd_lvl":1,"spd_mag":100,"stg":[],"stg_cur":0,"layer_num":0,
        "total_layer_num":0,"home_flag":256,"hw_switch_state":0,"online":{"ahb":false,"rfid":false,"version":7},
        "ams_status":0,"sdcard":true,"storage":{"free":1000000000,"total":32000000000u64},
        "upgrade_state":{"status":"","dis_state":0,"new_version_state":2,"new_ver_list":[]},
        "nozzle_diameter":"0.4","nozzle_type":"hardened_steel"});
    if let (Some(state), Value::Object(fields)) = (state.as_object_mut(), idle) {
        state.extend(fields);
    }
    json!({"print":state})
}

fn topic<'a>(path: &'a str, suffix: &str) -> Option<&'a str> {
    path.strip_prefix("device/")?
        .strip_suffix(suffix)
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

fn version(vp: &Instance, serial: &str, seq: &Value) -> Value {
    let product = match model_code(&vp.row) {
        "BL-P001" => "X1 Carbon",
        "N1" => "A1 mini",
        other => model_name(other),
    };
    let modules=[("ota","OTA","01.07.00.00"),("esp32","AP05","01.07.22.25"),("rv1126","AP05","00.00.27.38"),
        ("th","TH07","00.00.04.00"),("mc","MC07","00.00.10.00")].map(|(name,hw,sw)|json!({
            "name":name,"product_name":product,"hw_ver":hw,"sw_ver":sw,"sw_new_ver":"","sn":serial,"flag":0
        }));
    json!({"info":{"command":"get_version","sequence_id":seq,"module":modules}})
}

async fn publish(
    vp: &Instance,
    io: &mut Socket,
    peer: IpAddr,
    serial: &str,
    body: &Value,
    seq: u64,
) -> ApiResult<()> {
    if matches!(text(&body["pushing"]["command"]), "pushall" | "start") {
        report(io, serial, status(vp, seq)).await?;
    }
    if body["info"]["command"] == "get_version" {
        report(
            io,
            serial,
            version(vp, serial, &body["info"]["sequence_id"]),
        )
        .await?;
    }
    let print = &body["print"];
    if matches!(text(&print["command"]), "project_file" | "gcode_file") {
        let fallback;
        let raw = if let Some(file) = print["file"].as_str().filter(|s| !s.is_empty()) {
            file
        } else {
            let subtask = text(&print["subtask_name"]);
            if subtask.is_empty() || subtask.len() > 255 {
                return Ok(());
            }
            fallback = if ftp::filename(subtask).is_some() {
                subtask.to_owned()
            } else {
                format!("{subtask}.3mf")
            };
            &fallback
        };
        let Some(name) = ftp::filename(raw) else {
            return Ok(());
        };
        upload::command(vp, peer, name, print).await?;
        let preparing = json!({"print":{"command":"project_file","sequence_id":print["sequence_id"],"param":"Metadata/plate_1.gcode",
            "subtask_name":name.trim_end_matches(".3mf"),"gcode_state":"PREPARE","gcode_file":name,
            "gcode_file_prepare_percent":"0","result":"SUCCESS","msg":0}});
        report(io, serial, preparing).await?;
        // FTP-first clients still need the terminal FINISH after their
        // project_file acknowledgement to release the "Downloading" dialog.
        if vp.progress.borrow()["gcode_file"] == name
            && vp.progress.borrow()["gcode_state"] == "FINISH"
        {
            report(io, serial, status(vp, seq)).await?;
        }
    }
    Ok(())
}

pub(super) async fn serve(vp: &Instance, mut io: Socket, peer: IpAddr) -> ApiResult<()> {
    let mut buf = BytesMut::with_capacity(4096);
    let Packet::Connect(connect) = timeout(Duration::from_secs(10), read(&mut io, &mut buf))
        .await
        .map_err(|_| ApiError::bad("MQTT timeout"))??
    else {
        return Ok(());
    };
    let auth = if let Some(login) = connect.login {
        vp.authenticate(peer, &login.username, &login.password)
            .await
    } else {
        false
    };
    let code = if auth {
        ConnectReturnCode::Success
    } else {
        ConnectReturnCode::NotAuthorized
    };
    send(&mut io, Packet::ConnAck(ConnAck::new(code, false))).await?;
    if !auth {
        return Ok(());
    }
    let mut serial = vp.serial.clone();
    let mut push = interval(Duration::from_secs(1));
    push.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut progress = vp.progress.subscribe();
    let mut seq = 0_u64;
    let keepalive = Duration::from_millis(u64::from(connect.keep_alive) * 1500);
    let mut last_packet = Instant::now();
    loop {
        seq = seq.wrapping_add(1);
        let packet = tokio::select! {
            _=tokio::time::sleep_until(last_packet+keepalive),if !keepalive.is_zero()=>return Ok(()),
            _=progress.changed()=>{report(&mut io,&serial,status(vp,seq)).await?;continue;}
            _=push.tick()=>{report(&mut io,&serial,status(vp,seq)).await?;continue;}
            result=read(&mut io,&mut buf)=>result?,
        };
        last_packet = Instant::now();
        match packet {
            Packet::Disconnect => return Ok(()),
            Packet::PingReq => send(&mut io, Packet::PingResp).await?,
            Packet::Subscribe(sub) => {
                if let Some(s) = sub.filters.iter().find_map(|f| topic(&f.path, "/report")) {
                    serial = s.to_owned();
                }
                let codes = sub
                    .filters
                    .iter()
                    .map(|f| {
                        SubscribeReasonCode::Success(if f.qos == QoS::AtMostOnce {
                            f.qos
                        } else {
                            QoS::AtLeastOnce
                        })
                    })
                    .collect();
                send(&mut io, Packet::SubAck(SubAck::new(sub.pkid, codes))).await?;
                report(&mut io, &serial, status(vp, seq)).await?;
            }
            Packet::Publish(p) => {
                if p.qos == QoS::ExactlyOnce {
                    return Ok(());
                }
                if p.qos == QoS::AtLeastOnce {
                    send(&mut io, Packet::PubAck(PubAck::new(p.pkid))).await?;
                }
                let Some(s) = topic(&p.topic, "/request") else {
                    continue;
                };
                serial = s.to_owned();
                let Ok(raw) = std::str::from_utf8(&p.payload) else {
                    continue;
                };
                if let Ok(body) = serde_json::from_str::<Value>(
                    raw.trim_end_matches(['\0', ' ', '\r', '\n', '\t']),
                ) {
                    publish(vp, &mut io, peer, &serial, &body, seq).await?;
                }
            }
            _ => return Ok(()),
        }
    }
}
