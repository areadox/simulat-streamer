//! Server nach außen: Streamer.bot-kompatibler WebSocket-Server sowie
//! Weboberfläche und HTTP-API.

mod autoupdate;
mod befehlsliste;
pub mod http;
mod internet;
mod overlay_weg;
mod overlays;
mod spendenseite;
pub mod webhook;
pub mod ws;
mod zweitfaktor;

use sb_host::Host;
use std::sync::Arc;

/// Port öffnen, mit einer Meldung, die auch ohne Vorwissen hilft.
async fn lauschen(addr: std::net::SocketAddr) -> anyhow::Result<tokio::net::TcpListener> {
    tokio::net::TcpListener::bind(addr).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            anyhow::anyhow!(
                "Port {} ist schon von einem anderen Programm belegt",
                addr.port()
            )
        } else {
            anyhow::anyhow!("Port {} lässt sich nicht öffnen: {e}", addr.port())
        }
    })
}

/// Startet beide Server und kehrt zurück, sobald sie lauschen.
pub async fn start(host: Arc<Host>) -> anyhow::Result<()> {
    overlays::refresh_installed(&host);
    ws::start(host.clone()).await?;
    http::start(host.clone()).await?;
    webhook::start(host.clone()).await?;
    // Im Internet bliebe der Streamschlüssel auf dem Weg lesbar (RTMP ist unverschlüsselt)
    if !host.config.internet {
        sb_multistream::eingang::start(host.lausch_adresse(host.config.rtmp_port)).await;
    }
    autoupdate::start(host);
    Ok(())
}
