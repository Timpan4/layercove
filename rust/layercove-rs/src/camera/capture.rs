//! Device connections live only for the lifetime of a stream or one-shot capture.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{Stream, StreamExt, TryStreamExt};
use image::{DynamicImage, ImageReader, codecs::jpeg::JpegEncoder};
use std::{io::Cursor, process::Stdio};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    process::Command,
    sync::Semaphore,
};
use tokio_rustls::{TlsConnector, client::TlsStream, rustls::pki_types::ServerName};
use tokio_util::io::StreamReader;

const LIMIT: usize = 5 * 1024 * 1024;
const CHAMBER_LIMIT: usize = 10_000_000;
pub(super) const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy)]
pub(super) enum Profile {
    Chamber,
    Rtsp,
    P2s,
}
impl Profile {
    pub fn new(printer: &Value) -> Self {
        let model = printer["model"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_ascii_uppercase();
        match model.as_str() {
            "N7" | "P2S" => Self::P2s,
            "BL-P001" | "C13" | "N6" | "O1D" | "O1C" | "O1C2" | "O1S" | "O1E" | "O2D" => Self::Rtsp,
            model
                if ["X1", "X2", "H2", "P2"]
                    .iter()
                    .any(|prefix| model.starts_with(prefix)) =>
            {
                Self::Rtsp
            }
            _ => Self::Chamber,
        }
    }
    pub fn port(self) -> u16 {
        if matches!(self, Self::Chamber) {
            6000
        } else {
            322
        }
    }
    pub fn label(self) -> &'static str {
        if matches!(self, Self::P2s) {
            "P2S"
        } else {
            "default"
        }
    }
}

enum Input {
    Builtin {
        host: String,
        serial: String,
        code: String,
        profile: Profile,
    },
    Mjpeg(Endpoint),
    Snapshot(Endpoint),
    Rtsp(Endpoint),
    Usb(String),
}

pub(super) struct Source {
    pub pid: i64,
    pub key: String,
    input: Input,
    still: Option<Endpoint>,
}

struct Endpoint {
    url: Url,
    basic: Option<String>,
}

fn endpoint(raw: &str) -> ApiResult<Endpoint> {
    let mut url = catalog::validated(raw)?;
    let mut basic = None;
    if !url.username().is_empty() || url.password().is_some() {
        // URL userinfo uses percent escapes, but '+' is a literal byte.
        let encoded = format!("{}:{}", url.username(), url.password().unwrap_or_default());
        let mut bytes = encoded.as_bytes();
        let mut decoded = Vec::with_capacity(bytes.len());
        while let Some((&byte, rest)) = bytes.split_first() {
            if byte == b'%' {
                let (pair, tail) = rest.split_at_checked(2).ok_or_else(no_frame)?;
                let mut octet = [0];
                hex::decode_to_slice(pair, &mut octet).map_err(|_| no_frame())?;
                decoded.push(octet[0]);
                bytes = tail;
            } else {
                decoded.push(byte);
                bytes = rest;
            }
        }
        basic = Some(STANDARD.encode(decoded));
        url.set_password(None).map_err(|_| no_frame())?;
        url.set_username("").map_err(|_| no_frame())?;
    }
    Ok(Endpoint { url, basic })
}

fn http(raw: &str) -> ApiResult<Endpoint> {
    let url = endpoint(raw)?;
    if !matches!(url.url.scheme(), "http" | "https") {
        return Err(no_frame());
    }
    Ok(url)
}

impl Source {
    pub async fn select(app: &App, pid: i64, cid: Option<i64>) -> ApiResult<Self> {
        let p = app.db.get("printers", pid).await?;
        if cid.is_some() || p["provider"] == "moonraker" {
            let row = catalog::select(app, pid, cid).await?;
            let kind = catalog::capture_type(&row);
            let still = row["snapshot_url"].as_str();
            let url = if kind == "snapshot" {
                still
            } else {
                row["stream_url"].as_str().or(still)
            };
            Self::external(pid, kind, url.ok_or_else(no_frame)?, still)
        } else if p["external_camera_enabled"] == true
            && let Some(url) = p["external_camera_url"].as_str().filter(|s| !s.is_empty())
        {
            Self::external(
                pid,
                p["external_camera_type"].as_str().unwrap_or("mjpeg"),
                url,
                p["external_camera_snapshot_url"].as_str(),
            )
        } else {
            Self::builtin(app, &p)
        }
    }
    pub fn builtin(app: &App, p: &Value) -> ApiResult<Self> {
        let host = p["ip_address"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(no_frame)?
            .to_owned();
        let code = app.decrypt(p["access_code"].as_str().ok_or_else(no_frame)?)?;
        if code.is_empty() || code.len() > 32 {
            return Err(no_frame());
        }
        Ok(Self {
            pid: id(p)?,
            key: "builtin".into(),
            input: Input::Builtin {
                host,
                serial: crate::required(p, "serial_number")?.to_owned(),
                code,
                profile: Profile::new(p),
            },
            still: None,
        })
    }
    pub fn external(pid: i64, kind: &str, url: &str, still: Option<&str>) -> ApiResult<Self> {
        use sha2::{Digest, Sha256};
        let input = match kind {
            "mjpeg" => Input::Mjpeg(http(url)?),
            "snapshot" => Input::Snapshot(http(url)?),
            "usb"
                if url.strip_prefix("/dev/video").is_some_and(|s| {
                    !s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit())
                }) =>
            {
                Input::Usb(url.to_owned())
            }
            "rtsp" => {
                let url = endpoint(url)?;
                if url.url.scheme() != "rtsp" {
                    return Err(no_frame());
                }
                Input::Rtsp(url)
            }
            _ => return Err(no_frame()),
        };
        let key = hex::encode(
            Sha256::new()
                .chain_update(kind)
                .chain_update([0])
                .chain_update(url)
                .finalize(),
        );
        Ok(Self {
            pid,
            key,
            input,
            still: still.filter(|s| !s.is_empty()).map(http).transpose()?,
        })
    }
    pub fn max_fps(&self) -> i32 {
        match self.input {
            Input::Builtin {
                profile: Profile::Chamber,
                ..
            } => 5,
            Input::Builtin { .. } => 30,
            _ => 15,
        }
    }
    pub fn has_still(&self) -> bool {
        self.still.is_some()
    }
    pub fn is_builtin(&self) -> bool {
        matches!(self.input, Input::Builtin { .. })
    }
}

// Keep decoding and comparisons off Tokio's I/O threads. Hold admission until
// the blocking job has actually stopped, even if its caller disconnects.
pub(super) async fn images<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    static POOL: Semaphore = Semaphore::const_new(2);
    let permit = POOL.acquire().await.map_err(|_| no_frame())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .map_err(|_| ApiError::internal("Camera image processing failed"))?
}
pub(super) fn decode(bytes: &[u8]) -> ApiResult<DynamicImage> {
    let mut image = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| no_frame())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    image.limits(limits);
    image.decode().map_err(|_| no_frame())
}
pub(super) fn encode(image: &DynamicImage, quality: u8) -> ApiResult<Vec<u8>> {
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, quality)
        .encode_image(&image.to_rgb8())
        .map_err(|_| no_frame())?;
    Ok(buf)
}

async fn get(endpoint: &Endpoint) -> ApiResult<reqwest::Response> {
    let mut request = network::client(&endpoint.url)
        .await?
        .get(endpoint.url.clone())?;
    if let Some(basic) = &endpoint.basic {
        let mut value =
            header::HeaderValue::try_from(format!("Basic {basic}")).map_err(|_| no_frame())?;
        value.set_sensitive(true);
        request = request.header(header::AUTHORIZATION, value);
    }
    let resp = request.send().await.map_err(|_| no_frame())?;
    if resp.status() != StatusCode::OK {
        return Err(no_frame());
    }
    Ok(resp)
}

async fn still(url: &Endpoint) -> ApiResult<Vec<u8>> {
    let buf = body(get(url).await?, LIMIT).await?;
    if buf.starts_with(b"\xff\xd8") && buf.ends_with(b"\xff\xd9") {
        return Ok(buf);
    }
    images(move || encode(&decode(&buf)?, 85)).await
}

pub(super) async fn first(source: &Source) -> ApiResult<Vec<u8>> {
    if let Some(url) = &source.still {
        return still(url).await;
    }
    let mut frames = Box::pin(frames(source, 1));
    frames.next().await.ok_or_else(no_frame)?
}

async fn tls(host: &str, port: u16, serial: &str) -> ApiResult<TlsStream<TcpStream>> {
    let peers = network::peers(host, port).await?;
    let socket = TcpStream::connect(&peers[..])
        .await
        .map_err(|_| no_frame())?;
    let name = ServerName::try_from(host.to_owned()).map_err(|_| no_frame())?;
    TlsConnector::from(crate::bambu::tls::config(serial, false)?)
        .connect(name, socket)
        .await
        .map_err(|_| no_frame())
}

fn frames_inner(source: &Source, fps: i32) -> impl Stream<Item = ApiResult<Vec<u8>>> + Send + '_ {
    async_stream::try_stream! {
        match &source.input {
            Input::Snapshot(url)=>loop{
                yield still(url).await?;
                tokio::time::sleep(Duration::from_secs_f64(1.0/f64::from(fps))).await;
            },
            Input::Builtin{host,code,serial,profile:Profile::Chamber}=>{
                let mut socket=tls(host,6000,serial).await?;
                let mut auth=[0u8;80];
                auth[..4].copy_from_slice(&0x40u32.to_le_bytes());
                auth[4..8].copy_from_slice(&0x3000u32.to_le_bytes());
                auth[16..20].copy_from_slice(b"bblp");
                auth[48..48+code.len()].copy_from_slice(code.as_bytes());
                socket.write_all(&auth).await?;
                loop{
                    let len=usize::try_from(socket.read_u32_le().await?).map_err(|_|no_frame())?;
                    if !(4..=CHAMBER_LIMIT).contains(&len){Err(no_frame())?}
                    socket.read_exact(&mut [0u8;12]).await?;
                    let mut buf=vec![0;len];
                    socket.read_exact(&mut buf).await?;
                    if !buf.starts_with(b"\xff\xd8")||!buf.ends_with(b"\xff\xd9"){Err(no_frame())?}
                    yield buf;
                }
            },
            Input::Mjpeg(url)=>{
                let data=get(url).await?.bytes_stream().map_err(std::io::Error::other);
                let mut decoder=Jpegs::new(StreamReader::new(data));
                loop{yield decoder.next().await?;}
            },
            _=>{
                let mut cmd=Command::new("ffmpeg");
                cmd.kill_on_drop(true).stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped())
                    .args(["-nostdin","-loglevel","error"]);
                let mut proxy:std::pin::Pin<Box<dyn std::future::Future<Output=ApiResult<()>>+Send+'_>>=Box::pin(std::future::pending());
                if let Input::Usb(path)=&source.input{
                    cmd.args(["-f","video4linux2","-i",path]);
                }else{
                    // FFmpeg talks only to a one-connection loopback proxy. It
                    // never receives a printer password or a DNS name to resolve.
                    let listener=TcpListener::bind("127.0.0.1:0").await?;
                    let address=listener.local_addr()?;
                    let local=format!("rtsp://{address}");
                    let endpoint=match &source.input{
                        Input::Builtin{host,code,serial,profile}=>{
                            if matches!(profile,Profile::P2s){
                                cmd.args(["-probesize","1000000","-analyzeduration","500000","-use_wallclock_as_timestamps","1"]);
                            }else{
                                cmd.args(["-probesize","32","-analyzeduration","0"]);
                            }
                            let upstream=tls(host,322,serial).await?;
                            let auth=STANDARD.encode(format!("bblp:{code}"));
                            let host=if host.contains(':'){format!("[{host}]")}else{host.to_owned()};
                            proxy=Box::pin(relay(listener,upstream,local.clone(),format!("rtsps://{host}:322"),Some(auth)));
                            format!("{local}/streaming/live/1")
                        },
                        Input::Rtsp(Endpoint{url,basic})=>{
                            let host=url.host_str().ok_or_else(no_frame)?.trim_matches(['[',']']);
                            let peers=network::peers(host,url.port().unwrap_or(554)).await?;
                            let upstream=TcpStream::connect(&peers[..]).await?;
                            let endpoint=format!("{local}/camera");
                            proxy=Box::pin(relay(listener,upstream,endpoint.clone(),url.to_string(),basic.clone()));
                            endpoint
                        }
                        _=>Err(no_frame())?,
                    };
                    cmd.args(["-rtsp_transport","tcp","-allowed_media_types","video","-f","rtsp","-i",&endpoint]);
                }
                cmd.args(["-an","-threads","1","-q:v","5","-r",&fps.to_string(),"-f","mjpeg","pipe:1"]);
                let mut child=cmd.spawn().map_err(|_|ApiError::unavailable("Could not start FFmpeg"))?;
                let mut decoder=Jpegs::new(child.stdout.take().ok_or_else(no_frame)?);
                loop{
                    let next=tokio::select!{
                        frame=decoder.next()=>frame,
                        _=&mut proxy=>Err(no_frame()),
                    };
                    if next.is_err(){let _=child.kill().await;}
                    yield next?;
                }
            }
        }
    }
}

pub(super) fn frames(
    source: &Source,
    fps: i32,
) -> impl Stream<Item = ApiResult<Vec<u8>>> + Send + '_ {
    frames_inner(source, fps).map(|result| result.map_err(|_| no_frame()))
}

// The camera may split either JPEG marker across arbitrary HTTP chunks. Scan
// each byte once, retaining only an incomplete frame and a small read buffer.
struct Jpegs<R> {
    reader: R,
    buf: Vec<u8>,
    cursor: usize,
}
impl<R: AsyncRead + Unpin> Jpegs<R> {
    fn new(reader: R) -> Self {
        Self {
            reader,
            buf: Vec::new(),
            cursor: 0,
        }
    }
    async fn next(&mut self) -> ApiResult<Vec<u8>> {
        let mut frame = Vec::new();
        let mut prev = 0;
        let mut scanned = 0;
        loop {
            if self.cursor == self.buf.len() {
                self.buf.resize(16 * 1024, 0);
                let n = self
                    .reader
                    .read(&mut self.buf)
                    .await
                    .map_err(|_| no_frame())?;
                if n == 0 {
                    return Err(no_frame());
                }
                self.buf.truncate(n);
                self.cursor = 0;
            }
            for &b in &self.buf[self.cursor..] {
                self.cursor += 1;
                scanned += 1;
                if scanned > LIMIT + 64 * 1024 || frame.len() == LIMIT {
                    return Err(no_frame());
                }
                if frame.is_empty() {
                    if prev == 0xff && b == 0xd8 {
                        frame.extend_from_slice(b"\xff\xd8");
                    }
                } else {
                    frame.push(b);
                    if prev == 0xff && b == 0xd9 {
                        return Ok(frame);
                    }
                }
                prev = b;
            }
        }
    }
}

async fn relay<S: AsyncRead + AsyncWrite + Unpin>(
    listener: TcpListener,
    upstream: S,
    local: String,
    origin: String,
    auth: Option<String>,
) -> ApiResult<()> {
    let (client, _) = listener.accept().await?;
    drop(listener);
    let (mut client_read, mut client_write) = client.into_split();
    let (read, mut write) = tokio::io::split(upstream);
    let requests = async {
        let mut pending = Vec::new();
        let mut part = [0u8; 4096];
        loop {
            let n = client_read.read(&mut part).await?;
            if n == 0 {
                return Ok(());
            }
            pending.extend_from_slice(&part[..n]);
            while !pending.is_empty() {
                if pending[0] == b'$' {
                    // Interleaved RTCP data is binary, never rewrite it.
                    if pending.len() < 4 {
                        break;
                    }
                    let n = 4 + usize::from(u16::from_be_bytes([pending[2], pending[3]]));
                    if pending.len() < n {
                        break;
                    }
                    write.write_all(&pending[..n]).await?;
                    pending.drain(..n);
                } else if let Some(end) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = std::str::from_utf8(&pending[..end]).map_err(|_| no_frame())?;
                    let (line, headers) = head.split_once("\r\n").ok_or_else(no_frame)?;
                    let mut request = format!("{}\r\n{headers}\r\n", line.replace(&local, &origin));
                    if let Some(value) = &auth {
                        request.push_str(&format!("Authorization: Basic {value}\r\n"));
                    }
                    request.push_str("\r\n");
                    write.write_all(request.as_bytes()).await?;
                    pending.drain(..end + 4);
                } else {
                    break;
                }
            }
            if pending.len() > 65540 {
                return Err(no_frame());
            }
        }
    };
    let responses = async {
        let mut read = tokio::io::BufReader::new(read);
        let mut packet = Vec::new();
        loop {
            packet.clear();
            let first = read.read_u8().await?;
            packet.push(first);
            if first == b'$' {
                packet.push(read.read_u8().await?);
                let len = read.read_u16().await?;
                packet.extend_from_slice(&len.to_be_bytes());
                packet.resize(4 + usize::from(len), 0);
                read.read_exact(&mut packet[4..]).await?;
            } else {
                // A redirect would make FFmpeg establish another connection,
                // losing the network policy and the pinned address.
                while !packet.ends_with(b"\r\n\r\n") {
                    if packet.len() >= 65536 {
                        return Err(no_frame());
                    }
                    packet.push(read.read_u8().await?);
                }
                let head = std::str::from_utf8(&packet).map_err(|_| no_frame())?;
                if !head.starts_with("RTSP/1.0 2") {
                    return Err(no_frame());
                }
                let length = head
                    .lines()
                    .filter_map(|line| line.split_once(':'))
                    .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                    .map(|(_, value)| value.trim().parse::<usize>())
                    .transpose()
                    .map_err(|_| no_frame())?
                    .unwrap_or_default();
                if length > 1024 * 1024 {
                    return Err(no_frame());
                }
                let offset = packet.len();
                packet.resize(offset + length, 0);
                read.read_exact(&mut packet[offset..]).await?;
            }
            client_write.write_all(&packet).await?;
        }
    };
    tokio::select! {result=requests=>result,result=responses=>result}
}
