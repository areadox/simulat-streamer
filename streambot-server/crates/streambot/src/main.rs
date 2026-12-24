//! Simulat-Streamer: Streamer.bot-Nachbau als Serverdienst.
//!
//! Einstellungen kommen aus Umgebungsvariablen (siehe `.env.example`).

use anyhow::bail;
use sb_core::Config;
use std::path::Path;

#[tokio::main]
async fn main() {
    if let Err(e) = laufen().await {
        eprintln!("{}", sb_sprache::lokal(&format!("Fehler: {e:#}")));
        std::process::exit(1);
    }
}

async fn laufen() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("STREAMBOT_LOG")
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let config = Config::from_env();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {}
        Some("schluessel-wiederherstellen") => {
            return sb_host::schluessel_wiederherstellen(&config, args.get(1).map(Path::new));
        }
        Some(a) => bail!("Unbekannter Befehl „{a}“ (möglich: schluessel-wiederherstellen [Datei])"),
    }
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
