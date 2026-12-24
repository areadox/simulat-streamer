//! Simulat-Streamer: Streamer.bot-Nachbau als Serverdienst.
//!
//! Einstellungen kommen aus Umgebungsvariablen (siehe `.env.example`).

use sb_core::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("STREAMBOT_LOG")
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let config = Config::from_env();
    tracing::info!(
        "Simulat-Streamer {} startet, Daten in {:?}, Dateien in {:?}",
        env!("CARGO_PKG_VERSION"),
        config.data_dir,
        config.files_dir
    );

    let host = sb_host::Host::open(config)?;
    sb_api::start(host.clone()).await?;

    shutdown_signal().await;
    tracing::info!("Beende …");
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
