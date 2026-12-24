//! Simulat-Streamer: Streamer.bot-Nachbau als Serverdienst.
//!
//! Einstellungen kommen aus Umgebungsvariablen (siehe `.env.example`).

use anyhow::{Context, bail};
use sb_core::Config;
use sb_core::tresor::{KOPIE_DATEI, Tresor};
use std::io::{IsTerminal, Write};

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
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {}
        Some("schluessel-wiederherstellen") => {
            return schluessel_wiederherstellen(&config, args.get(1));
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

/// Heruntergeladene Schlüsseldatei einspielen. Ohne Angabe wird sie im Schlüsselordner gesucht.
fn schluessel_wiederherstellen(config: &Config, datei: Option<&String>) -> anyhow::Result<()> {
    let dir = config.schluessel_ordner();
    let datei = datei.map_or_else(|| dir.join(KOPIE_DATEI), Into::into);
    let text = std::fs::read_to_string(&datei)
        .with_context(|| format!("Schlüsseldatei {datei:?} nicht lesbar"))?;
    // Eingabe im Terminal nicht anzeigen
    let echo = |an: &str| {
        if std::io::stdin().is_terminal() {
            let _ = std::process::Command::new("stty").arg(an).status();
        }
    };
    print!("Passwort der Schlüsseldatei: ");
    std::io::stdout().flush()?;
    let mut pw = String::new();
    echo("-echo");
    let gelesen = std::io::stdin().read_line(&mut pw);
    echo("echo");
    println!();
    gelesen?;
    if Tresor::aus_kopie(&text, pw.trim_end_matches(['\r', '\n']))?.einsetzen(&dir)? {
        println!("Schlüssel wiederhergestellt. Jetzt den Server starten: docker compose up -d");
    } else {
        println!("Dieser Schlüssel ist schon eingerichtet.");
    }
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
