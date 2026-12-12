//! Proxy mode connects a slicer to one registered LAN printer. The printer
//! terminates its own TLS sessions and authenticates the slicer. LayerCove
//! only answers the local device discovery and bind requests.
use super::*;
use std::{net::SocketAddr, task::Poll, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Target {
    printer: i64,
    host: String,
    pub serial: String,
    ip: Ipv4Addr,
}

impl Target {
    pub async fn from_printer(row: &Value, bind: &Value) -> ApiResult<Self> {
        let invalid = || ApiError::bad("Select an active LAN Bambu printer for Proxy mode");
        let serial = text(&row["serial_number"]);
        let host = text(&row["ip_address"]);
        if row["provider"] != "bambu"
            || row["is_active"] != true
            || host.is_empty()
            || serial.is_empty()
            || text(&row["access_code"]).is_empty()
        {
            return Err(invalid());
        }
        let local = address(text(bind))?;
        let ip = crate::network::peers(host, 8883)
            .await?
            .into_iter()
            .find_map(|s| match s {
                SocketAddr::V4(a)
                    if (a.ip().is_private() && *a.ip() != local)
                        || (a.ip().is_loopback() && local.is_loopback()) =>
                {
                    Some(*a.ip())
                }
                _ => None,
            })
            .ok_or_else(invalid)?;
        Ok(Self {
            printer: id(row)?,
            host: host.to_owned(),
            serial: serial.to_owned(),
            ip,
        })
    }

    pub async fn transfer(
        &self,
        vp: &service::Instance,
        mut stream: TcpStream,
        port: u16,
    ) -> ApiResult<()> {
        // A target edit or worker handoff invalidates existing listeners.
        // Never dial a destination supplied in a client message.
        let current = vp.app.db.get("printers", self.printer).await?;
        if current["is_active"] != true
            || current["provider"] != "bambu"
            || current["serial_number"] != self.serial
            || current["ip_address"] != self.host
            || vp.app.db.get(TABLE, vp.id).await? != vp.row
            || vp.app.status(self.printer).await?["connected"] != true
            || vp.stop.is_cancelled()
        {
            return Err(ApiError::conflict("Proxy target is no longer available"));
        }
        let mut printer = timeout(Duration::from_secs(8), TcpStream::connect((self.ip, port)))
            .await
            .map_err(|_| ApiError::unavailable("Printer did not respond"))??;
        tokio::io::copy_bidirectional(&mut stream, &mut printer).await?;
        Ok(())
    }
}

// Only ports used by the Bambu firmware. The control channels use the
// ordinary virtual-printer listeners, and the passive channels keep their
// original port numbers so the slicer can negotiate them end to end.
pub(super) struct Ports {
    pub ftps: u16,
    pub mqtt: u16,
    pub auxiliary: Vec<u16>,
}

impl Default for Ports {
    fn default() -> Self {
        Self {
            ftps: 990,
            mqtt: 8883,
            auxiliary: [322, 6000, 2024, 2025, 2026]
                .into_iter()
                .chain(50000..=50100)
                .collect(),
        }
    }
}

pub(super) async fn accept(
    listeners: &[TcpListener],
) -> std::io::Result<(u16, TcpStream, SocketAddr)> {
    std::future::poll_fn(|cx| {
        for socket in listeners {
            if let Poll::Ready(result) = socket.poll_accept(cx) {
                let (stream, peer) = result?;
                return Poll::Ready(Ok((socket.local_addr()?.port(), stream, peer)));
            }
        }
        Poll::Pending
    })
    .await
}
