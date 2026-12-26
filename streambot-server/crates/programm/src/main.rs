//! Simulat-Streamer als Programm für Windows, Mac und Linux: derselbe Server, dazu ein Symbol neben
//! der Uhr, Autostart und Updates. Bedient wird alles im Browser.
//!
//! Aufbau in `%LOCALAPPDATA%\Simulat-Streamer`, `~/Library/Application Support/Simulat-Streamer` oder
//! `~/.local/share/Simulat-Streamer` (oder `STREAMBOT_ORDNER`):
//! - `data/` – Datenbanken und Sicherungen
//! - `schluessel/` – Schlüssel für die gespeicherten Zugänge
//! - `dateien/` – Overlays, Sounds und eigene Dateien
//! - `protokoll/` – Meldungen des Programms
//! - `einstellungen.env` – wie die `.env` für Docker
#![cfg_attr(windows, windows_subsystem = "windows")]

mod protokoll;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod system;
mod tailscale;
#[cfg(unix)]
mod unix;
mod update;
#[cfg(windows)]
mod windows;

use anyhow::{Context, Result};
use sb_core::{Config, einstellungen};
use sb_host::Host;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use update::Updater;

const VORLAGE: &str = "\
# Einstellungen des Simulat-Streamers. Nach einer Änderung das Programm beenden und neu starten.\r
# Zeilen mit # am Anfang gelten nicht.\r
\r
# Eigene Twitch-Anwendung statt der eingebauten (danach neu bei Twitch anmelden)\r
#TWITCH_CLIENT_ID=\r
\r
# Ports. 8080 benutzt auch Streamer.bot: Sollen beide zugleich laufen, hier einen anderen eintragen.\r
#STREAMBOT_WS_PORT=8080\r
#STREAMBOT_HTTP_PORT=8091\r
#STREAMBOT_WEBHOOK_PORT=8092\r
\r
# 1 = nur auf diesem Computer erreichbar, 0 = im ganzen Heimnetz (Schalter am Symbol neben der Uhr)\r
STREAMBOT_NUR_LOKAL=1\r
\r
# Sprache des Programms: de oder en, sonst wie das System. Die Weboberfläche richtet sich nach dem Browser.\r
#STREAMBOT_SPRACHE=\r
";
const VORLAGE_EN: &str = "\
# Settings of the Simulat-Streamer. After a change, quit the program and start it again.\r
# Lines starting with # have no effect.\r
\r
# Your own Twitch application instead of the built-in one (then log in to Twitch again)\r
#TWITCH_CLIENT_ID=\r
\r
# Ports. Streamer.bot also uses 8080: if both are to run at the same time, enter another one here.\r
#STREAMBOT_WS_PORT=8080\r
#STREAMBOT_HTTP_PORT=8091\r
#STREAMBOT_WEBHOOK_PORT=8092\r
\r
# 1 = only reachable on this computer, 0 = in the whole home network (switch in the icon next to the clock)\r
STREAMBOT_NUR_LOKAL=1\r
\r
# Language of the program: de or en, otherwise the same as the system. The web interface follows the browser.\r
#STREAMBOT_SPRACHE=\r
";

/// Zertifikate des Systems: Debian/Ubuntu/Arch, Fedora, openSUSE, Mac und Alpine
const ZERTIFIKATE: &[&str] = &[
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/etc/ssl/cert.pem",
];

/// Was das Programm nach dem Ende tun soll.
pub enum Ende {
    Neustart,
    Installieren(PathBuf),
}

/// Umgebungsvariablen setzen, aus denen der Server seine Einstellungen liest.
///
/// # Safety
/// Nur ganz am Anfang aufrufen, solange es keinen zweiten Thread gibt.
unsafe fn vorbereiten(base: &Path, englisch: bool) -> Result<()> {
    let sprache = if englisch { "en" } else { "de" };
    // gilt schon für Fehler auf den nächsten Zeilen
    unsafe { std::env::set_var("STREAMBOT_SPRACHE", sprache) };
    std::fs::create_dir_all(base).with_context(|| format!("Ordner {base:?}"))?;
    let datei = base.join("einstellungen.env");
    if !datei.exists() {
        let text = if englisch { VORLAGE_EN } else { VORLAGE };
        let text = text.replace("\r\n", einstellungen::ZEILENENDE);
        std::fs::write(&datei, text)?;
    }
    let text = std::fs::read(&datei).with_context(|| format!("{datei:?} nicht lesbar"))?;
    let app = std::env::current_exe()?
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut werte: Vec<(String, String)> = vec![
        ("STREAMBOT_NUR_LOKAL".into(), "1".into()),
        (
            "TWITCH_CLIENT_ID".into(),
            option_env!("SIMULAT_TWITCH_CLIENT_ID")
                .unwrap_or_default()
                .into(),
        ),
    ];
    werte.extend(einstellungen::lesen(&String::from_utf8_lossy(&text)));
    let pfad = |p: PathBuf| p.to_string_lossy().into_owned();
    for (k, v) in [
        ("STREAMBOT_PROGRAMM", "1".to_string()),
        ("STREAMBOT_DATA_DIR", pfad(base.join("data"))),
        ("STREAMBOT_SCHLUESSEL_DIR", pfad(base.join("schluessel"))),
        ("STREAMBOT_FILES_DIR", pfad(base.join("dateien"))),
    ] {
        werte.push((k.into(), v));
    }
    // auf dem Mac gehört alles, was kein Programm ist, nach `Contents/Resources`
    let overlays = [app.join("overlays"), app.join("../Resources/overlays")];
    if let Some(o) = overlays.into_iter().find(|o| o.is_dir()) {
        werte.push(("STREAMBOT_BUNDLED_DIR".into(), pfad(o)));
    }
    let ffmpeg = app.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
    if ffmpeg.is_file() {
        werte.push(("STREAMBOT_FFMPEG".into(), pfad(ffmpeg)));
        // Unser FFmpeg für Mac und Linux kennt den Ort der Zertifikate nicht, den jedes System
        // anders wählt. Ohne sie käme keine Verbindung per RTMPS zustande.
        if cfg!(unix)
            && std::env::var_os("SSL_CERT_FILE").is_none()
            && let Some(z) = ZERTIFIKATE.iter().find(|z| Path::new(z).is_file())
        {
            werte.push(("STREAMBOT_FFMPEG_ZERTIFIKATE".into(), z.to_string()));
        }
    }
    for (k, v) in werte {
        unsafe { std::env::set_var(k, v) };
    }
    Ok(())
}

fn konfiguration() -> Config {
    let mut c = Config::from_env();
    // Ohne Passwort könnte jede Webseite im Browser den WebSocket-Server ansprechen. Gilt nur für
    // den Benutzer, der beim ersten Start angelegt wird.
    if c.ws_password.is_empty() && !c.data_dir.join("users.db").exists() {
        c.ws_password = sb_core::util::random_b64(48)
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(32)
            .collect();
    }
    c
}

/// Server starten. `ende` wird aufgerufen, wenn sich das Programm neu starten oder für ein Update
/// beenden soll.
async fn starten(
    ende: impl Fn(Ende) -> Result<()> + Send + Sync + 'static,
) -> Result<(Arc<Host>, Arc<Updater>)> {
    let config = konfiguration();
    tracing::info!("Simulat-Streamer startet, Daten in {:?}", config.data_dir);
    let data = config.data_dir.clone();
    let webhook = config.webhook_port;
    let host = Host::open(config)?;
    sb_api::start(host.clone()).await?;

    let updater = Arc::new(Updater::neu(&data)?);
    if let Err(e) = updater.abschliessen() {
        tracing::warn!("Update-Stand: {e:#}");
    }
    let ende = Arc::new(ende);
    let (u, e) = (updater.clone(), ende.clone());
    tokio::spawn(async move { u.laufen(|p| e(Ende::Installieren(p.into()))).await });
    if webhook != 0 {
        tokio::spawn(tailscale::Tailscale::neu(&data, webhook).laufen());
    }
    // legt die Weboberfläche nach einer Änderung an der Einstellungsdatei ab
    let neustart = data.join("neustart");
    let _ = std::fs::remove_file(&neustart);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if neustart.exists()
                && std::fs::remove_file(&neustart).is_ok()
                && let Err(e) = ende(Ende::Neustart)
            {
                tracing::error!("Neustart: {e:#}");
            }
        }
    });
    Ok((host, updater))
}

#[cfg(windows)]
fn main() {
    windows::main();
}

#[cfg(unix)]
fn main() -> Result<()> {
    unix::main()
}
