use super::{service::Instance, *};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::UdpSocket,
    time::{Duration, interval},
};

const TARGET: &str = "urn:bambulab-com:device:3dprinter:1";

fn packet(vp: &Instance, announce: bool) -> String {
    let (start, header) = if announce {
        ("NOTIFY * HTTP/1.1\r\nHost: 239.255.255.250:1990", "NT")
    } else {
        ("HTTP/1.1 200 OK", "ST")
    };
    let alive = if announce { "NTS: ssdp:alive\r\n" } else { "" };
    format!(
        "{start}\r\nServer: UPnP/1.0\r\nLocation: {}\r\n{header}: {TARGET}\r\n{alive}USN: {}\r\nCache-Control: max-age=1800\r\nDevModel.bambu.com: {}\r\nDevName.bambu.com: {}\r\nDevSignal.bambu.com: -44\r\nDevConnect.bambu.com: lan\r\nDevBind.bambu.com: free\r\nDevseclink.bambu.com: secure\r\nDevInf.bambu.com: eth0\r\nDevVersion.bambu.com: 01.07.00.00\r\nDevCap.bambu.com: 1\r\n\r\n",
        vp.advertised,
        vp.serial,
        model_code(&vp.row),
        text(&vp.row["name"])
    )
}

pub(super) async fn announce(vp: &Instance, socket: UdpSocket) -> ApiResult<()> {
    let local = vp.ip.is_loopback();
    if !local {
        socket.set_broadcast(true)?;
        if socket
            .join_multicast_v4(Ipv4Addr::new(239, 255, 255, 250), vp.ip)
            .is_err()
        {
            tracing::warn!(vp = vp.id, "Multicast discovery unavailable");
        }
    }
    let mut timer = interval(Duration::from_secs(30));
    let notify = packet(vp, true);
    let response = packet(vp, false);
    let mut buffer = [0; 4096];
    loop {
        tokio::select! {
            _=timer.tick(),if !local=>{
                if socket.send_to(notify.as_bytes(),(Ipv4Addr::BROADCAST,2021)).await.is_err(){
                    tracing::debug!(vp=vp.id,"Could not announce virtual printer");
                }
            }
            result=socket.recv_from(&mut buffer)=>{
                let (size,peer)=result?;
                let Ok(message)=std::str::from_utf8(&buffer[..size]) else{continue};
                let mut lines=message.lines();
                if lines.next()==Some("M-SEARCH * HTTP/1.1")&&lines.any(|line|{
                    line.split_once(':').is_some_and(|(key,value)|key.eq_ignore_ascii_case("ST")&&
                        (value.trim().eq_ignore_ascii_case(TARGET)||value.trim().eq_ignore_ascii_case("ssdp:all")))
                }){
                    let _=socket.send_to(response.as_bytes(),peer).await;
                }
            }
        }
    }
}

pub(super) async fn detect(
    vp: &Instance,
    mut io: impl AsyncRead + AsyncWrite + Unpin,
) -> ApiResult<()> {
    if io.read_u16_le().await? != 0xa5a5 {
        return Ok(());
    }
    let size = io.read_u16_le().await?;
    if !(6..=4096).contains(&size) {
        return Ok(());
    }
    let mut body = vec![0; usize::from(size) - 6];
    io.read_exact(&mut body).await?;
    if io.read_u16_le().await? != 0xa7a7
        || serde_json::from_slice::<Value>(&body)?["login"]["command"] != "detect"
    {
        return Ok(());
    }
    let response = serde_json::to_vec(
        &json!({"login":{"bind":"free","command":"detect","connect":"lan","dev_cap":1,
        "id":vp.serial,"model":model_code(&vp.row),"name":vp.row["name"],"sequence_id":3021,"version":"01.00.00.00"}}),
    )?;
    let size = u16::try_from(response.len() + 6)
        .map_err(|_| ApiError::bad("Invalid bind frame length"))?;
    io.write_u16_le(0xa5a5).await?;
    io.write_u16_le(size).await?;
    io.write_all(&response).await?;
    io.write_u16_le(0xa7a7).await?;
    io.shutdown().await?;
    Ok(())
}
