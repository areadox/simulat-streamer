//! Streambot-Server: Streamer.bot-Nachbau als Serverdienst.
//!
//! Einstellungen kommen aus Umgebungsvariablen (siehe `.env.example`).

use sb_core::{Config, Core, Store};
use std::sync::Arc;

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
    std::fs::create_dir_all(&config.data_dir)?;
    std::fs::create_dir_all(&config.files_dir)?;
    tracing::info!(
        "Streambot-Server {} startet, Daten in {:?}, Dateien in {:?}",
        env!("CARGO_PKG_VERSION"),
        config.data_dir,
        config.files_dir
    );

    let store = Store::open(&config.data_dir.join("streambot.db"))?;
    let core = Core::new(config, store);
    core.set_script_runner(Arc::new(sb_script::JsRunner::default()));

    sb_core::engine::spawn(core.clone());
    sb_core::timers::spawn(core.clone());
    let _twitch = sb_twitch::start(&core);
    let _obs = sb_obs::start(&core);
    sb_api::start(core.clone()).await?;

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
