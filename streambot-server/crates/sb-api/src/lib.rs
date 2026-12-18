//! Server nach außen: Streamer.bot-kompatibler WebSocket-Server sowie
//! Weboberfläche und HTTP-API.

pub mod http;
pub mod ws;

use sb_core::CoreRef;

/// Startet beide Server und kehrt zurück, sobald sie lauschen.
pub async fn start(core: CoreRef) -> anyhow::Result<()> {
    ws::start(core.clone()).await?;
    http::start(core).await?;
    Ok(())
}
