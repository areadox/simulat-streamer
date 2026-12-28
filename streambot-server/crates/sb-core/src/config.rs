//! Einstellungen aus Umgebungsvariablen (passt zu Docker und `.env`).

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    /// Ordner für Datenbank und Logs.
    pub data_dir: PathBuf,
    /// Ordner für den Schlüssel, mit dem Zugänge verschlüsselt sind. Gehört nicht in den Datenordner;
    /// ohne Angabe liegt er trotzdem dort (`schluessel/`), z. B. beim Entwickeln.
    pub schluessel_dir: Option<PathBuf>,
    /// Hierhin schreibt `update.sh` sein Ergebnis; ohne Angabe `<data>/update` (Programm).
    pub stand_dir: Option<PathBuf>,
    /// Ordner, auf den Skripte und Datei-Sub-Actions zugreifen dürfen.
    pub files_dir: PathBuf,
    /// Port des Streamer.bot-kompatiblen WebSocket-Servers.
    pub ws_port: u16,
    /// Port der Weboberfläche und HTTP-API.
    pub http_port: u16,
    /// Port der Overlays, wenn er ein anderer ist als der der Weboberfläche. Damit laufen sie im Browser
    /// getrennt von ihr und kommen nicht an deren Anmeldung. Ohne Angabe ist es der WebSocket-Port, den
    /// jedes Overlay ohnehin erreicht; `0` schaltet die Trennung aus.
    pub overlay_port: Option<u16>,
    /// Port nur für eingehende Webhooks (Ko-fi). Darf ins Internet freigegeben werden.
    pub webhook_port: u16,
    /// Port, auf dem OBS mit einem Streamschlüssel senden kann (RTMP).
    pub rtmp_port: u16,
    /// Passwort für den WebSocket-Server (leer = ohne Anmeldung).
    pub ws_password: String,
    /// Passwort für die Weboberfläche (Benutzer `admin`, leer = ohne Login).
    pub admin_password: String,
    /// Client-ID der eigenen Twitch-Anwendung.
    pub twitch_client_id: String,
    /// Optional: Client-Secret (nur bei „vertraulichen“ Twitch-Anwendungen).
    pub twitch_client_secret: String,
    /// Name, den der Server im WebSocket-„Hello“ meldet.
    pub instance_name: String,
    /// Ordner mit mitgelieferten Overlays (Unterordner `*-overlay`).
    pub bundled_dir: PathBuf,
    /// Server steht im Internet (z. B. bei einem Hoster) statt im Heimnetz: strengere Regeln
    /// für Passwörter und Adressen, erreichbar nur über HTTPS (Caddy).
    pub internet: bool,
    /// Eigene Domain im Internetbetrieb, z. B. `bot.example.de`.
    pub domain: String,
    /// SOCKS5-Proxy des Tailscale-Containers (`tailscale:1055`), damit der Server ein OBS zu Hause erreicht.
    pub tailscale_proxy: String,
    /// Läuft als Programm auf dem PC (`crates/programm`) statt als Dienst: Weboberfläche und Texte
    /// richten sich danach, Update und Tailscale übernimmt das Programm.
    pub programm: bool,
    /// Nur auf diesem Rechner erreichbar (127.0.0.1), nicht im Heimnetz.
    pub nur_lokal: bool,
}

fn an(name: &str) -> bool {
    matches!(env(name, "").trim(), "1" | "ja" | "true")
}

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

impl Config {
    /// Port der Overlays, wie ihn Browser und OBS erreichen: Im Internet nimmt ihn Caddy auf 8443 an.
    pub fn overlay_port_aussen(&self) -> Option<u16> {
        self.overlay_port
            .map(|p| if self.internet { 8443 } else { p })
    }

    /// Ordner mit dem Schlüssel für die gespeicherten Zugänge.
    pub fn schluessel_ordner(&self) -> PathBuf {
        self.schluessel_dir
            .clone()
            .unwrap_or_else(|| self.data_dir.join("schluessel"))
    }

    /// Einstellungsdatei des Programms, liegt neben dem Datenordner.
    pub fn einstellungen_datei(&self) -> PathBuf {
        self.data_dir.with_file_name("einstellungen.env")
    }

    pub fn from_env() -> Self {
        let data_dir = PathBuf::from(env("STREAMBOT_DATA_DIR", "./data"));
        let files_dir = std::env::var("STREAMBOT_FILES_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| data_dir.join("files"));
        let ws_port = env("STREAMBOT_WS_PORT", "8080").parse().unwrap_or(8080);
        let internet = env("STREAMBOT_STANDORT", "heimnetz")
            .trim()
            .eq_ignore_ascii_case("internet");
        Config {
            data_dir,
            schluessel_dir: std::env::var("STREAMBOT_SCHLUESSEL_DIR")
                .ok()
                .filter(|d| !d.trim().is_empty())
                .map(PathBuf::from),
            stand_dir: std::env::var_os("STREAMBOT_STAND_DIR").map(PathBuf::from),
            files_dir,
            ws_port,
            http_port: env("STREAMBOT_HTTP_PORT", "8091").parse().unwrap_or(8091),
            overlay_port: match env("STREAMBOT_OVERLAY_PORT", "").trim().parse() {
                Ok(0) => None,
                Ok(p) => Some(p),
                // Im Internet nimmt Caddy nur 443 an, ein weiterer Port muss dort erst eingerichtet sein
                Err(_) => (!internet).then_some(ws_port),
            },
            webhook_port: env("STREAMBOT_WEBHOOK_PORT", "8092")
                .parse()
                .unwrap_or(8092),
            rtmp_port: env("STREAMBOT_RTMP_PORT", "1935").parse().unwrap_or(1935),
            ws_password: env("STREAMBOT_WS_PASSWORD", ""),
            admin_password: env("STREAMBOT_ADMIN_PASSWORD", ""),
            twitch_client_id: env("TWITCH_CLIENT_ID", ""),
            twitch_client_secret: env("TWITCH_CLIENT_SECRET", ""),
            instance_name: env("STREAMBOT_NAME", "Simulat-Streamer"),
            bundled_dir: PathBuf::from(env("STREAMBOT_BUNDLED_DIR", "..")),
            internet,
            domain: env("STREAMBOT_DOMAIN", "").trim().to_lowercase(),
            tailscale_proxy: env("STREAMBOT_TAILSCALE_PROXY", ""),
            programm: an("STREAMBOT_PROGRAMM"),
            nur_lokal: an("STREAMBOT_NUR_LOKAL"),
        }
    }
}
