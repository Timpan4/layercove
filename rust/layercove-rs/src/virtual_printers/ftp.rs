//! Implicit FTPS, upload only. Both connections stay on the selected interface.
use super::{
    service::{Instance, Socket},
    *,
};
use futures_util::future::BoxFuture;
use std::{io, net::IpAddr, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

enum Data {
    Opening(BoxFuture<'static, io::Result<Socket>>),
    Ready(Box<Socket>),
}

async fn passive(vp: &Instance, peer: IpAddr) -> io::Result<(u16, Data)> {
    let slot = u16::try_from((vp.id.max(1) - 1) % 100).unwrap_or(0);
    let first = 50000 + 10 * slot;
    let start = rand::random_range(0..10);
    for offset in 0..10 {
        let port = first + (start + offset) % 10;
        let listener = match TcpListener::bind((vp.ip, port)).await {
            Ok(listener) => listener,
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => continue,
            Err(e) => return Err(e),
        };
        let tls = vp.tls.clone();
        let data = async move {
            timeout(Duration::from_secs(30), async {
                loop {
                    let (stream, source) = listener.accept().await?;
                    if source.ip() == peer {
                        return tls.accept(stream).await;
                    }
                }
            })
            .await?
        };
        return Ok((port, Data::Opening(Box::pin(data))));
    }
    Err(io::ErrorKind::AddrInUse.into())
}

// Slicers can finish the data TLS handshake on either side of STOR.
// Poll the same handshake while reading control commands, without detaching it.
async fn line(
    control: &mut BufReader<Socket>,
    data: &mut Option<Data>,
) -> io::Result<Option<String>> {
    let mut buffer = Vec::new();
    let mut input = control.take(4097);
    let mut command = std::pin::pin!(input.read_until(b'\n', &mut buffer));
    if let Some(Data::Opening(open)) = data {
        tokio::select! {
            result=&mut command=>{result?;}
            connected=open=>{
                *data=connected.ok().map(Box::new).map(Data::Ready);
                command.await?;
            }
        }
    } else {
        command.await?;
    }
    if buffer.len() > 4096 || !buffer.ends_with(b"\n") {
        return Ok(None);
    }
    String::from_utf8(buffer)
        .map(Some)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}

async fn reply(control: &mut BufReader<Socket>, message: &str) -> io::Result<()> {
    timeout(Duration::from_secs(10), async {
        control.write_all(message.as_bytes()).await?;
        control.write_all(b"\r\n").await?;
        control.flush().await
    })
    .await?
}

pub(super) async fn serve(vp: &Instance, stream: Socket, peer: IpAddr) -> ApiResult<()> {
    let mut control = BufReader::new(stream);
    let mut user = String::new();
    let mut authorized = false;
    let mut data = None;
    reply(&mut control, "220 Virtual printer ready").await?;
    loop {
        let command = tokio::select! {
            _=vp.stop.cancelled()=>return Ok(()),
            result=timeout(Duration::from_secs(120),line(&mut control,&mut data))=>match result{
                Ok(Ok(Some(command)))=>command,
                _=>return Ok(()),
            }
        };
        let command = command.trim_end_matches(['\r', '\n']);
        let (verb, arg) = command.split_once(' ').unwrap_or((command, ""));
        let verb = verb.to_ascii_uppercase();
        let message = match verb.as_str() {
            "QUIT" => {
                reply(&mut control, "221 Goodbye").await?;
                return Ok(());
            }
            "USER" => {
                authorized = false;
                data = None;
                user = arg.to_owned();
                if arg.eq_ignore_ascii_case("bblp") {
                    "331 Password required"
                } else {
                    "530 Invalid user"
                }
            }
            "PASS" => {
                data = None;
                authorized = vp.authenticate(peer, &user, arg).await;
                if authorized {
                    "230 Login successful"
                } else {
                    "530 Login incorrect"
                }
            }
            "FEAT" => "211-Features:\r\n PASV\r\n EPSV\r\n UTF8\r\n SIZE\r\n211 End",
            "NOOP" => "200 OK",
            "SYST" => "215 UNIX Type: L8",
            "PBSZ" => "200 PBSZ=0",
            "PROT" if arg.eq_ignore_ascii_case("P") => "200 Private data channel",
            "PROT" => "536 Only private data channels are supported",
            "OPTS" if arg.to_ascii_uppercase().starts_with("UTF8") => "200 UTF8 enabled",
            _ if !authorized => "530 Not logged in",
            "PWD" => "257 \"/\" is current directory",
            "CWD" => "250 Directory changed",
            "MKD" => "257 Directory available",
            "TYPE" if matches!(arg.to_ascii_uppercase().as_str(), "A" | "I") => {
                "200 Transfer type set"
            }
            "SIZE" => "550 File not found",
            "LIST" => {
                data = None;
                "150 Opening data connection\r\n226 Transfer complete"
            }
            "PASV" | "EPSV" => {
                data = None;
                let Ok((port, connection)) = passive(vp, peer).await else {
                    reply(&mut control, "425 Cannot open data connection").await?;
                    continue;
                };
                data = Some(connection);
                let message = if verb == "EPSV" {
                    format!("229 Entering Extended Passive Mode (|||{port}|)")
                } else {
                    let [a, b, c, d] = vp.ip.octets();
                    format!(
                        "227 Entering Passive Mode ({a},{b},{c},{d},{},{})",
                        port / 256,
                        port % 256
                    )
                };
                reply(&mut control, &message).await?;
                continue;
            }
            "STOR" => {
                let Some(connection) = data.take() else {
                    reply(&mut control, "425 Use PASV first").await?;
                    continue;
                };
                let Some(name) = filename(arg) else {
                    reply(&mut control, "553 Invalid upload name").await?;
                    continue;
                };
                let Ok(_transfer) = vp.uploads.try_acquire() else {
                    reply(&mut control, "425 All transfer slots in use").await?;
                    continue;
                };
                reply(&mut control, "150 Opening data connection").await?;
                let socket = match connection {
                    Data::Ready(s) => *s,
                    Data::Opening(open) => tokio::select! {
                        _=vp.stop.cancelled()=>return Ok(()),
                        result=open=>match result{Ok(s)=>s,Err(_)=>{reply(&mut control,"425 Data connection failed").await?;continue;}},
                    },
                };
                vp.progress("PREPARE", name);
                let result = upload::receive(vp, socket, peer, name).await;
                if result.is_ok() {
                    vp.progress("FINISH", name);
                    "226 Transfer complete"
                } else {
                    vp.progress("FAILED", name);
                    "426 Transfer failed"
                }
            }
            _ => "502 Command not implemented",
        };
        reply(&mut control, message).await?;
    }
}

pub(super) fn filename(arg: &str) -> Option<&str> {
    let name = arg.rsplit(['/', '\\']).next()?;
    (name.len() <= 255
        && name.len() > 4
        && !name.chars().any(char::is_control)
        && name.to_ascii_lowercase().ends_with(".3mf"))
    .then_some(name)
}
