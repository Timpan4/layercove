//! Implicit FTPS, using one TLS session cache per control/data pair. Never
//! follow the host from PASV or switch to unprotected transfers.
use super::*;
use chrono::{Datelike, NaiveDateTime, Utc};
use std::net::SocketAddr;
use tokio::{
    fs::File,
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::{TlsConnector, client::TlsStream, rustls::pki_types::ServerName};

type Stream = TlsStream<TcpStream>;
const TIMEOUT: Duration = Duration::from_secs(30);
const LIST_LIMIT: u64 = 8 * 1024 * 1024;
const FILE_LIMIT: u64 = 8 * 1024 * 1024 * 1024;

fn failed() -> ApiError {
    ApiError::unavailable("Printer FTPS transfer failed")
}

async fn timed<T>(f: impl Future<Output = std::io::Result<T>>) -> ApiResult<T> {
    timeout(TIMEOUT, f)
        .await
        .map_err(|_| failed())?
        .map_err(|_| failed())
}

pub(super) fn path(value: &str) -> ApiResult<String> {
    if value.is_empty()
        || value.len() > 1024
        || value.contains(['\\', ':'])
        || value.chars().any(char::is_control)
        || value
            .split('/')
            .any(|part| matches!(part.trim(), "." | ".."))
    {
        return Err(ApiError::bad("Invalid printer file path"));
    }
    Ok(format!("/{}", value.trim_start_matches('/')))
}

pub(super) fn filename(value: &str) -> ApiResult<&str> {
    path(value)?;
    if value.contains('/') || value.trim() != value || value.contains(['?', '#', '%']) {
        return Err(ApiError::bad("Invalid printer filename"));
    }
    Ok(value)
}

fn pasv(reply: &str) -> ApiResult<u16> {
    let (_, start) = reply.split_once('(').ok_or_else(failed)?;
    let (tuple, _) = start.split_once(')').ok_or_else(failed)?;
    let parts = tuple
        .split(',')
        .map(|s| s.trim().parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| failed())?;
    if let [_, _, _, _, high, low] = parts.as_slice() {
        let port = u16::from_be_bytes([*high, *low]);
        if port >= 1024 {
            return Ok(port);
        }
    }
    Err(failed())
}

pub(super) struct Ftp {
    socket: BufReader<Stream>,
    peer: SocketAddr,
    connector: TlsConnector,
}

impl Ftp {
    pub async fn connect(device: &Device, port: u16) -> ApiResult<Self> {
        let peers = crate::network::peers(&device.host, port).await?;
        let tcp = timed(TcpStream::connect(&peers[..])).await?;
        let peer = tcp.peer_addr()?;
        // These firmware variants require synchronous TLS 1.2 session reuse.
        let tls12 = matches!(device.model.as_str(), "P2S" | "N7" | "X2D" | "N6");
        let connector = TlsConnector::from(tls::config(&device.serial, tls12)?);
        let socket = timed(connector.connect(ServerName::from(peer.ip()), tcp)).await?;
        let mut ftp = Self {
            socket: BufReader::new(socket),
            peer,
            connector,
        };
        ftp.expect(&[220]).await?;
        ftp.command("USER bblp", &[331]).await?;
        ftp.command(&format!("PASS {}", device.code), &[230])
            .await?;
        for command in ["PBSZ 0", "PROT P", "TYPE I"] {
            ftp.command(command, &[200]).await?;
        }
        Ok(ftp)
    }

    async fn expect(&mut self, expected: &[u16]) -> ApiResult<String> {
        // Bound the entire reply including multiline greetings.
        let mut limited = (&mut self.socket).take(16 * 1024);
        let mut first = None;
        loop {
            let mut line = String::new();
            if timed(limited.read_line(&mut line)).await? == 0 || !line.ends_with('\n') {
                return Err(failed());
            }
            let code = line.get(..3).and_then(|s| s.parse::<u16>().ok());
            if first.is_none() {
                first = Some(code.ok_or_else(failed)?);
                if line.as_bytes().get(3) == Some(&b'-') {
                    continue;
                }
            }
            if code != first || line.as_bytes().get(3) != Some(&b' ') {
                continue;
            }
            let code = code.ok_or_else(failed)?;
            return if expected.contains(&code) {
                Ok(line)
            } else if code == 550 {
                Err(ApiError::not_found("Printer file unavailable"))
            } else {
                Err(failed())
            };
        }
    }

    async fn command(&mut self, command: &str, expected: &[u16]) -> ApiResult<String> {
        if command.contains(['\n', '\r', '\0']) {
            return Err(ApiError::bad("Invalid FTPS command"));
        }
        timed(self.socket.write_all(format!("{command}\r\n").as_bytes())).await?;
        self.expect(expected).await
    }

    async fn transfer(&mut self, command: &str) -> ApiResult<Stream> {
        let port = pasv(&self.command("PASV", &[227]).await?)?;
        let tcp = timed(TcpStream::connect(SocketAddr::new(self.peer.ip(), port))).await?;
        self.command(command, &[125, 150]).await?;
        timed(
            self.connector
                .connect(ServerName::from(self.peer.ip()), tcp),
        )
        .await
    }

    pub async fn upload(
        &mut self,
        mut file: File,
        filename: &str,
        progress: Option<&super::firmware::Progress<'_>>,
    ) -> ApiResult<()> {
        let size = file.metadata().await?.len();
        if size == 0 {
            return Err(ApiError::bad("Empty printer file"));
        }
        let mut data = self
            .transfer(&format!("STOR /{}", self::filename(filename)?))
            .await?;
        let mut bytes = vec![0; 64 * 1024];
        let mut sent = 0;
        let mut last = 0;
        loop {
            let n = file.read(&mut bytes).await?;
            if n == 0 {
                break;
            }
            timed(data.write_all(&bytes[..n])).await?;
            sent += n as u64;
            if let Some(progress) = progress {
                let pct = sent.saturating_mul(100) / size;
                if pct > last && pct < 100 {
                    progress.update("uploading", pct).await?;
                    last = pct;
                }
            }
        }
        timed(data.shutdown()).await?;
        drop(data);
        if sent != size {
            return Err(failed());
        }
        self.expect(&[226, 250]).await?;
        Ok(())
    }

    pub async fn download(&mut self, remote: &str, mut file: File) -> ApiResult<()> {
        let mut data = self.transfer(&format!("RETR {}", path(remote)?)).await?;
        let mut bytes = vec![0; 64 * 1024];
        let mut remaining = FILE_LIMIT;
        loop {
            let n = timed(data.read(&mut bytes)).await?;
            if n == 0 {
                break;
            }
            remaining = remaining
                .checked_sub(n as u64)
                .ok_or_else(|| ApiError::bad("Printer file too large"))?;
            file.write_all(&bytes[..n]).await?;
        }
        file.flush().await?;
        drop(data);
        self.expect(&[226, 250]).await?;
        Ok(())
    }

    async fn list(&mut self, remote: &str) -> ApiResult<Vec<Value>> {
        let directory = path(remote)?;
        self.command(&format!("CWD {directory}"), &[250]).await?;
        let mut data = self.transfer("LIST").await?.take(LIST_LIMIT + 1);
        let mut text = String::new();
        if timed(data.read_to_string(&mut text)).await? as u64 > LIST_LIMIT {
            return Err(failed());
        }
        drop(data);
        self.expect(&[226, 250]).await?;
        Ok(text
            .lines()
            .filter_map(|line| entry(&directory, line))
            .collect())
    }

    pub async fn available(&mut self) -> ApiResult<Option<u64>> {
        let result = self
            .command("AVBL", &[213, 500, 501, 502, 504, 550])
            .await?;
        Ok(result
            .strip_prefix("213 ")
            .and_then(|s| s.trim().parse().ok()))
    }

    async fn storage(&mut self) -> ApiResult<Value> {
        let free = self.available().await?;
        let mut used = 0_u64;
        for directory in [
            "/cache",
            "/timelapse",
            "/model",
            "/data",
            "/data/Metadata",
            "/",
        ] {
            match self.list(directory).await {
                Ok(files) => {
                    for f in files {
                        used = used
                            .checked_add(f["size"].as_u64().unwrap_or_default())
                            .ok_or_else(failed)?;
                    }
                }
                Err(e) if e.status.as_u16() == 404 && directory != "/" => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(json!({"used_bytes":used,"free_bytes":free}))
    }
}

fn entry(directory: &str, line: &str) -> Option<Value> {
    let mut rest = line;
    let mut fields = [""; 8];
    for field in &mut fields {
        let (value, next) = rest.split_once(char::is_whitespace)?;
        *field = value;
        rest = next.trim_start();
    }
    if rest.is_empty() || rest.contains('/') || path(rest).is_err() {
        return None;
    }
    let directory_entry = fields[0].starts_with('d');
    let size = if directory_entry {
        0
    } else {
        fields[4].parse::<u64>().ok()?
    };
    let mut item = json!({"name":rest,"is_directory":directory_entry,"size":size,
        "path":format!("{}/{rest}",directory.trim_end_matches('/'))});
    let now = Utc::now().naive_utc();
    let date = |year: &str, time: &str| {
        NaiveDateTime::parse_from_str(
            &format!("{} {} {year} {time}", fields[5], fields[6]),
            "%b %d %Y %H:%M",
        )
        .ok()
    };
    let mtime = if fields[7].contains(':') {
        date(&now.year().to_string(), fields[7]).and_then(|t| {
            if t > now {
                t.with_year(now.year() - 1)
            } else {
                Some(t)
            }
        })
    } else {
        date(fields[7], "00:00")
    };
    if let Some(time) = mtime {
        item["mtime"] = json!(time);
    }
    Some(item)
}

fn content_type(filename: &str) -> &'static str {
    match filename
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "3mf" => "application/vnd.ms-package.3dmanufacturing-3dmodel+xml",
        "gcode" | "txt" => "text/plain",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "mp4" => "video/mp4",
        "avi" => "video/x-msvideo",
        _ => "application/octet-stream",
    }
}

pub(super) async fn files(
    app: &App,
    device: &Device,
    port: u16,
    op: &str,
    payload: &Value,
) -> ApiResult<Value> {
    let raw = if op == "files" && payload.get("path").is_none() || op == "storage" {
        "/"
    } else {
        text(&payload["path"])
    };
    let remote = path(raw)?;
    if matches!(op, "files/delete" | "files/download") && remote.ends_with('/') {
        return Err(ApiError::bad("File path required"));
    }
    let mut ftp = Ftp::connect(device, port).await?;
    match op {
        "files" => Ok(json!({"path":raw,"files":ftp.list(&remote).await?})),
        "files/delete" => {
            ftp.command(&format!("DELE {remote}"), &[250]).await?;
            Ok(json!({"status":"deleted","path":raw}))
        }
        "files/download" => {
            let filename = remote.rsplit('/').next().ok_or_else(failed)?;
            let temp = tempfile::Builder::new()
                .prefix("printer-download-")
                .tempfile_in(&app.data_dir)?;
            let (file, guard) = temp.into_parts();
            ftp.download(&remote, File::from_std(file)).await?;
            let relative = guard
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(failed)?
                .to_owned();
            guard
                .keep()
                .map_err(|_| ApiError::internal("Cannot stage printer download"))?;
            Ok(
                json!({"file_path":relative,"filename":filename,"media_type":content_type(filename)}),
            )
        }
        "storage" => ftp.storage().await,
        _ => Err(ApiError::bad("Unsupported file operation")),
    }
}
