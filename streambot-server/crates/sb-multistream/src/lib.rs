//! Multistream: OBS schickt einen Stream (SRT, MPEG-TS) mit mehreren Tonspuren an den Server
//! (eigenes OBS-Plugin „Simulat-Streamer Multistream“ im Repo-Ordner obs-plugin/),
//! der ihn ohne neu zu kodieren an Twitch, YouTube, Kick usw. weiterleitet. Pro Ziel wird
//! eine Tonspur gewählt (z. B. YouTube ohne Musik).
//!
//! Aufbau mit FFmpeg:
//! - Eingang: `ffmpeg -i srt://0.0.0.0:<port>?mode=listener` verteilt den Stream unverändert
//!   per UDP (MPEG-TS) an lokale Ports, einen pro Ziel.
//!   Statt per SRT kann OBS auch per RTMP mit Streamschlüssel senden, siehe `eingang.rs`.
//! - Pro Ziel ein eigenes `ffmpeg`, das Bild + gewählte Tonspur per RTMP(S) weiterschickt.
//!   Fällt ein Ziel aus, laufen die anderen weiter; es wird nach ein paar Sekunden neu verbunden.
//! - Stoppt der Benutzer den Multistream, wird der Stream bei den Plattformen abgemeldet. Reißt nur
//!   die Verbindung zu OBS ab, nicht: Dann überbrückt Twitch die Lücke, bis OBS wieder da ist.

pub mod chat;
mod dockchat;
pub mod eingang;
mod emotes;
mod ende;
mod ffmpeg;
mod mikrofon;
mod rtmp;
mod schluessel;
mod startcheck;
mod steamkategorie;
mod streaminfo;
mod vod;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
#[cfg(unix)]
pub use ffmpeg::PROZESSGRUPPE;
use ffmpeg::{Beendet, einspeisen, ffmpeg, starten};
use parking_lot::Mutex;
use sb_core::CoreRef;
use sb_core::event::{Args, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

const SETTINGS_KEY: &str = "multistream.config";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ziel {
    #[serde(default = "neue_id")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// twitch | youtube | kick | eigen
    #[serde(default)]
    pub plattform: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub key: String,
    /// Tonspur ab 1, wie in OBS gezählt
    #[serde(default = "eins")]
    pub tonspur: u32,
    /// Nur Twitch: zusätzliche VOD-Tonspur (0 = keine), wie „Twitch-VOD-Spur“ in OBS
    #[serde(default)]
    pub vodspur: u32,
    #[serde(default = "ja")]
    pub an: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Einstellungen {
    #[serde(default)]
    pub an: bool,
    #[serde(default = "standard_port")]
    pub port: u16,
    /// SRT-Passwort (10–79 Zeichen) oder leer
    #[serde(default)]
    pub passphrase: String,
    /// Fehlt das SRT-Passwort, erzeugt der Server eins, sobald das OBS-Plugin erreichbar ist
    #[serde(default = "ja")]
    pub verschluesseln: bool,
    /// Das Passwort ging schon einmal unverschlüsselt an ein Plugin (vor 1.16.0)
    #[serde(default = "ja")]
    pub passphrase_offen: bool,
    /// SRT-Latenz in Millisekunden
    #[serde(default = "standard_latenz")]
    pub latenz: u32,
    #[serde(default)]
    pub ziele: Vec<Ziel>,
    /// Rechnername/IP des Servers aus Sicht von OBS (merkt sich der Tab beim Speichern)
    #[serde(default)]
    pub obs_host: String,
    /// Plugin startet und stoppt zusammen mit „Stream starten“ in OBS
    #[serde(default)]
    pub mit_stream: bool,
    /// Mit welchen Werten OBS an den Server sendet (gilt für alle Ziele, der Server kopiert nur)
    #[serde(default)]
    pub video: VideoWerte,
    /// Streamschlüssel, mit dem OBS per RTMP an diesen Server sendet
    #[serde(default)]
    pub rtmp_key: String,
}

impl Einstellungen {
    /// Geht der Stream zu dieser Plattform? Ohne passendes Ziel in der Liste zählt sie nur,
    /// solange der Multistream aus ist (dann sendet OBS womöglich direkt dorthin).
    pub(crate) fn sendet_an(&self, plattform: &str) -> bool {
        let mut passend = self
            .ziele
            .iter()
            .filter(|z| z.gehoert_zu(plattform))
            .peekable();
        if passend.peek().is_none() {
            return !self.an;
        }
        passend.any(|z| z.an && !z.url.trim().is_empty())
    }
}

impl Ziel {
    /// Auch eigene Ziele, die an der Adresse zu erkennen sind
    fn gehoert_zu(&self, plattform: &str) -> bool {
        self.plattform == plattform
            || self.plattform == "eigen"
                && match plattform {
                    "youtube" => self.url.contains("youtube.com"),
                    "kick" => self.url.contains("live-video.net") && !self.url.contains("twitch"),
                    _ => false,
                }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoWerte {
    /// obs = wie „Stream“ in OBS | eigen = Werte unten | auto = nach den Plattformen der Ziele
    #[serde(default = "modus_obs")]
    pub modus: String,
    /// "" = wie die OBS-Ausgabeauflösung, sonst z. B. "1920x1080"
    #[serde(default)]
    pub aufloesung: String,
    /// 0 = wie OBS
    #[serde(default)]
    pub fps: u32,
    /// Videobitrate in kbit/s
    #[serde(default = "standard_vbitrate")]
    pub bitrate: u32,
    /// auto (Hardware, wenn vorhanden) | hardware | x264
    #[serde(default = "encoder_auto")]
    pub encoder: String,
    /// Audiobitrate pro Spur in kbit/s
    #[serde(default = "standard_abitrate")]
    pub abitrate: u32,
}

fn modus_obs() -> String {
    "obs".into()
}
fn encoder_auto() -> String {
    "auto".into()
}
fn standard_vbitrate() -> u32 {
    6000
}
fn standard_abitrate() -> u32 {
    160
}

impl Default for VideoWerte {
    fn default() -> Self {
        VideoWerte {
            modus: modus_obs(),
            aufloesung: String::new(),
            fps: 0,
            bitrate: standard_vbitrate(),
            encoder: encoder_auto(),
            abitrate: standard_abitrate(),
        }
    }
}

/// Höchste empfohlene Videobitrate (kbit/s) einer Plattform für H.264.
/// Twitch: 6000 (Creator Camp), Kick: 8000, YouTube 1080p60: 12000 (YouTube-Hilfe „Live-Encoder-Einstellungen“).
fn plattform_max_bitrate(plattform: &str) -> Option<u32> {
    match plattform {
        "twitch" => Some(6000),
        "kick" => Some(8000),
        "youtube" => Some(12000),
        _ => None,
    }
}

/// Die Werte, die das Plugin wirklich bekommt (bei „auto“ aus den eingeschalteten Zielen berechnet).
pub fn video_wirksam(c: &Einstellungen) -> VideoWerte {
    let mut v = c.video.clone();
    if v.modus == "auto" {
        let max = c
            .ziele
            .iter()
            .filter(|z| z.an)
            .filter_map(|z| plattform_max_bitrate(&z.plattform))
            .min()
            .unwrap_or(6000);
        v.bitrate = max;
        v.aufloesung = if max >= 4500 { "1920x1080" } else { "1280x720" }.into();
        v.fps = 60;
        v.encoder = "auto".into();
    }
    v.bitrate = v.bitrate.clamp(500, 50000);
    v.abitrate = v.abitrate.clamp(64, 320);
    v
}

/// Auflösung als „Breite x Höhe“ prüfen und einheitlich schreiben. Leer = wie OBS.
fn aufloesung_pruefen(a: &str) -> anyhow::Result<String> {
    let a = a.trim();
    if a.is_empty() {
        return Ok(String::new());
    }
    let zahlen = a
        .split_once(['x', 'X', '×'])
        .and_then(|(b, h)| Some((b.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?)));
    let Some((b, h)) = zahlen else {
        bail!("Auflösung bitte als Breite x Höhe, z. B. 1920x1080");
    };
    if !(320..=7680).contains(&b) || !(240..=4320).contains(&h) {
        bail!("Die Breite muss zwischen 320 und 7680 liegen, die Höhe zwischen 240 und 4320.");
    }
    // H.264 mit 4:2:0 kann keine ungeraden Größen
    if b % 2 != 0 || h % 2 != 0 {
        bail!("Breite und Höhe müssen gerade Zahlen sein.");
    }
    Ok(format!("{b}x{h}"))
}

fn neue_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn eins() -> u32 {
    1
}
fn ja() -> bool {
    true
}
fn standard_port() -> u16 {
    std::env::var("STREAMBOT_MULTISTREAM_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(9000)
}
fn standard_latenz() -> u32 {
    500
}

impl Default for Einstellungen {
    fn default() -> Self {
        Einstellungen {
            an: false,
            port: standard_port(),
            passphrase: String::new(),
            verschluesseln: true,
            passphrase_offen: true,
            latenz: standard_latenz(),
            ziele: Vec::new(),
            obs_host: String::new(),
            mit_stream: false,
            video: VideoWerte::default(),
            rtmp_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct ZielStatus {
    id: String,
    /// aus | wartet | verbindet | live | fehler
    zustand: String,
    fehler: String,
    seit: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Zustand {
    ffmpeg: bool,
    /// aus | wartet | live | fehler
    eingang: String,
    /// Woher der laufende Stream kommt: srt (Plugin) | rtmp (Streamschlüssel)
    quelle: String,
    /// Kommt der laufende Stream verschlüsselt an?
    verschluesselt: bool,
    /// OBS sendet selbst („Stream starten“) statt das Plugin
    ohne_plugin: bool,
    seit: Option<DateTime<Utc>>,
    tonspuren: u32,
    video: String,
    fps: f64,
    /// Gemessen am Eingang, Bild und Ton zusammen, in kbit/s
    bitrate: u32,
    fehler: String,
    /// Testmodus: momentane Lautheit (LUFS) pro Tonspur
    pegel: Vec<Option<f64>>,
    ziele: Vec<ZielStatus>,
}

/// Wodurch ein Durchgang endet.
enum Ende {
    Fertig(Result<()>),
    Geaendert,
    Rtmp(eingang::Verbindung),
}

pub struct Multistream {
    core: CoreRef,
    info: Arc<streaminfo::StreamInfo>,
    zustand: Mutex<Zustand>,
    neu: watch::Sender<u64>,
    /// Datei mit dem letzten Standbild vom Eingang
    vorschau: Mutex<Option<std::path::PathBuf>>,
    /// Hierher gibt der RTMP-Eingang eine geprüfte Verbindung ab
    rtmp_tx: mpsc::Sender<eingang::Verbindung>,
    ende: ende::Ende,
    /// nur einer schaltet das Mikrofon
    mikro_sperre: tokio::sync::Mutex<()>,
    dockchat: dockchat::DockChat,
    startcheck: startcheck::Startcheck,
    /// Damit nicht zwei Aufgaben dem Plugin verschiedene SRT-Passwörter schicken
    einstellen: tokio::sync::Mutex<()>,
    /// OBS läuft nicht auf Deutsch (meldet das Plugin): Meldungen für das Dock auf Englisch schicken
    dock_englisch: std::sync::atomic::AtomicBool,
}

/// Eine Meldung für das Dock ins Englische übersetzen.
fn dock_text(v: &mut Value) {
    if let Some(t) = v.as_str() {
        *v = json!(sb_sprache::uebersetzen(t));
    }
}

/// Stream-Key aus Fehlermeldungen entfernen.
fn schwaerzen(text: &str, ziele: &[Ziel]) -> String {
    let mut t = text.to_string();
    for z in ziele {
        if z.key.len() >= 4 {
            t = t.replace(&z.key, "•••");
        }
    }
    t
}

/// Ziel-Adresse: Server-URL + Stream-Key.
fn ziel_url(z: &Ziel) -> String {
    let url = z.url.trim();
    let key = z.key.trim();
    if key.is_empty() {
        url.to_string()
    } else if url.ends_with('/') {
        format!("{url}{key}")
    } else {
        format!("{url}/{key}")
    }
}

fn srt_passwort() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Hat der Server dieses Passwort erzeugt? Ein selbst gewähltes ersetzt er nicht.
fn vom_server(passwort: &str) -> bool {
    passwort.len() == 32
        && passwort
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Hat der Eingang gerade jemanden wegen des Passworts abgewiesen? (Zeile von libsrt)
fn abgewiesen(zeile: &str) -> Option<&'static str> {
    if !zeile.contains("connection rejected due to") {
        None
    } else if zeile.contains("UNSECURE") {
        Some(
            "Ein Stream ohne Passwort wurde abgewiesen, dieser Server nimmt nur verschlüsselte an. Mit dem OBS-Plugin: neu starten, während OBS mit dem Server verbunden ist. Ohne Plugin: die Adresse unter „OBS einrichten“ neu kopieren.",
        )
    } else if zeile.contains("BADSECRET") {
        Some(
            "Ein Stream mit falschem SRT-Passwort wurde abgewiesen. Mit dem OBS-Plugin: neu starten, während OBS mit dem Server verbunden ist. Ohne Plugin: die Adresse unter „OBS einrichten“ neu kopieren.",
        )
    } else {
        None
    }
}

fn freier_udp_port() -> Result<u16> {
    let s = std::net::UdpSocket::bind("127.0.0.1:0")?;
    Ok(s.local_addr()?.port())
}

impl Multistream {
    pub fn einstellungen(&self) -> Einstellungen {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    /// Im Internet könnte sonst jeder auf den offenen Port senden und so auf allen Kanälen live
    /// gehen. Das OBS-Plugin bekommt das Passwort vom Server mit der Adresse.
    fn srt_passwort_sicherstellen(&self) {
        let mut e = self.einstellungen();
        if e.passphrase.is_empty() {
            e.passphrase = srt_passwort();
            if let Err(e) = self.core.store.set_setting(SETTINGS_KEY, &e) {
                tracing::error!("SRT-Passwort nicht gespeichert: {e:#}");
            }
        }
    }

    /// Der eigene Streamschlüssel; fehlt er oder ist `neu` gesetzt, entsteht ein neuer.
    fn rtmp_schluessel(&self, neu: bool) -> Result<String> {
        let mut e = self.einstellungen();
        if neu || e.rtmp_key.is_empty() {
            e.rtmp_key = format!("live_{}", uuid::Uuid::new_v4().simple());
            self.core.store.set_setting(SETTINGS_KEY, &e)?;
        }
        Ok(e.rtmp_key)
    }

    fn status_json(&self) -> Value {
        json!(*self.zustand.lock())
    }

    fn veroeffentlichen(&self) {
        self.core.set_status("multistream", self.status_json());
    }

    fn setze<F: FnOnce(&mut Zustand)>(&self, f: F) {
        f(&mut self.zustand.lock());
        self.veroeffentlichen();
    }

    fn setze_ziel(&self, id: &str, zustand: &str, fehler: &str) {
        self.setze(|s| {
            if let Some(z) = s.ziele.iter_mut().find(|z| z.id == id) {
                if z.zustand != zustand {
                    z.seit = Some(Utc::now());
                }
                z.zustand = zustand.into();
                z.fehler = fehler.into();
            }
        });
    }

    fn ereignis(&self, kind: &str, mut args: Args) {
        args.insert("multistream".into(), json!(true));
        self.core.bus.publish(Event::new("Multistream", kind, args));
    }

    /// Kann gerade ein neuer Stream anfangen?
    fn frei(&self) -> bool {
        matches!(self.zustand.lock().eingang.as_str(), "wartet" | "fehler")
    }

    /// Hauptschleife: wartet auf OBS, startet die Ziele, beginnt nach dem Ende von vorn.
    async fn laufen(self: Arc<Self>, mut rtmp_rx: mpsc::Receiver<eingang::Verbindung>) {
        let ok = ffmpeg()
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false);
        self.setze(|s| s.ffmpeg = ok);
        if !ok {
            tracing::warn!("Multistream: ffmpeg nicht gefunden");
        }
        let mut rx = self.neu.subscribe();
        // Verbindung mit Streamschlüssel, die der nächste Durchgang benutzt
        let mut rtmp: Option<eingang::Verbindung> = None;
        loop {
            let cfg = self.einstellungen();
            let aktive: Vec<Ziel> = cfg
                .ziele
                .iter()
                .filter(|z| z.an && !z.url.trim().is_empty())
                .cloned()
                .collect();
            self.setze(|s| {
                s.eingang = if cfg.an && s.ffmpeg {
                    "wartet".into()
                } else {
                    "aus".into()
                };
                s.quelle.clear();
                s.verschluesselt = false;
                s.ohne_plugin = false;
                s.seit = None;
                s.tonspuren = 0;
                s.video.clear();
                s.fps = 0.0;
                s.bitrate = 0;
                s.pegel.clear();
                s.fehler.clear();
                s.ziele = cfg
                    .ziele
                    .iter()
                    .map(|z| ZielStatus {
                        id: z.id.clone(),
                        zustand: if z.an { "wartet" } else { "aus" }.into(),
                        ..Default::default()
                    })
                    .collect();
            });
            if !cfg.an || !ok {
                rtmp = None;
                // auf neue Einstellungen warten
                if rx.changed().await.is_err() {
                    return;
                }
                continue;
            }
            // Werden die Ziele verworfen, brechen sie ab, ohne sich abzumelden
            let mut ziel_aufgaben = JoinSet::new();
            let beendet = watch::Sender::new(Vec::new());
            let quelle = rtmp.take();
            let per_rtmp = quelle.is_some();
            let ende = {
                let lauf =
                    self.clone()
                        .durchgang(&cfg, &aktive, quelle, &mut ziel_aufgaben, &beendet);
                tokio::pin!(lauf);
                loop {
                    tokio::select! {
                        r = &mut lauf => break Ende::Fertig(r),
                        _ = rx.changed() => break Ende::Geaendert,
                        Some(v) = rtmp_rx.recv() => {
                            // Kam gerade etwas anderes zuvor, soll dessen Stream nicht abreißen
                            if !per_rtmp && self.frei() {
                                break Ende::Rtmp(v);
                            }
                        }
                    }
                }
            };
            match ende {
                Ende::Fertig(Ok(())) => {}
                Ende::Fertig(Err(e)) => {
                    let mut msg = schwaerzen(&e.to_string(), &cfg.ziele);
                    // FFmpeg nennt in Fehlern die ganze Adresse, auch mit dem SRT-Passwort
                    if !cfg.passphrase.is_empty() {
                        msg = msg.replace(&cfg.passphrase, "•••");
                    }
                    tracing::warn!("Multistream: {msg}");
                    self.setze(|s| {
                        s.eingang = "fehler".into();
                        s.fehler = msg;
                    });
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                Ende::Geaendert => {
                    tracing::info!("Multistream: Einstellungen geändert, starte neu");
                    if self.zustand.lock().eingang == "live" {
                        let weg = weggefallen(&aktive, &self.einstellungen());
                        ziele_beenden(&mut ziel_aufgaben, &beendet, weg).await;
                    }
                }
                // Der wartende SRT-Eingang ist damit zu, OBS schickt schon per RTMP
                Ende::Rtmp(v) => {
                    rtmp = Some(v);
                    continue;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Ein Durchgang: Eingang öffnen, bei Verbindung die Ziele starten, bis OBS aufhört.
    async fn durchgang(
        self: Arc<Self>,
        cfg: &Einstellungen,
        ziele: &[Ziel],
        rtmp: Option<eingang::Verbindung>,
        ziel_aufgaben: &mut JoinSet<String>,
        beendet: &watch::Sender<Vec<String>>,
    ) -> Result<()> {
        let ports: Vec<u16> = ziele
            .iter()
            .map(|_| freier_udp_port())
            .collect::<Result<_>>()?;
        let mut srt = format!(
            "srt://{}:{}?mode=listener&latency={}",
            if self.core.config.nur_lokal {
                "127.0.0.1"
            } else {
                "0.0.0.0"
            },
            cfg.port,
            cfg.latenz.clamp(20, 8000) * 1000
        );
        if !cfg.passphrase.is_empty() {
            srt.push_str(&format!("&passphrase={}", cfg.passphrase));
        }
        // ein Port mehr zum Mitlesen: Vorschau und Bitrate, im Testmodus auch die Pegel
        let mon_port = freier_udp_port()?;
        let tee = ports
            .iter()
            .chain(std::iter::once(&mon_port))
            .map(|p| format!("[f=mpegts:onfail=ignore]udp://127.0.0.1:{p}?pkt_size=1316"))
            .collect::<Vec<_>>()
            .join("|");
        let mut cmd = ffmpeg();
        cmd.args(["-hide_banner", "-nostats", "-loglevel", "info"]);
        if rtmp.is_some() {
            cmd.args(["-f", "flv", "-i", "pipe:0"])
                .stdin(Stdio::piped());
        } else {
            tracing::info!("Multistream: warte auf OBS (SRT, UDP-Port {})", cfg.port);
            cmd.arg("-i").arg(&srt).stdin(Stdio::null());
        }
        let mut kind = starten(
            cmd.args(["-map", "0", "-c", "copy", "-f", "tee"])
                .arg(&tee)
                .stdout(Stdio::null())
                .stderr(Stdio::piped()),
        )?;
        let quelle = if rtmp.is_some() { "rtmp" } else { "srt" };
        // Nur beim Weg mit Streamschlüssel: hat OBS den Stream selbst abgemeldet?
        let mut abgemeldet = None;
        if let Some(mut v) = rtmp {
            abgemeldet = Some(v.abgemeldet.clone());
            let mut eingabe = kind.stdin.take().expect("stdin");
            tokio::spawn(async move {
                while let Some(d) = v.daten.recv().await {
                    if eingabe.write_all(&d).await.is_err() {
                        break;
                    }
                }
            });
        }
        let mut zeilen = BufReader::new(kind.stderr.take().expect("stderr")).lines();
        let mut gestartet = false;
        let mut im_eingang = false;
        let mut letzter_fehler = String::new();
        let mut test = false;
        let mut ohne_plugin = false;
        while let Some(zeile) = zeilen.next_line().await? {
            let z = zeile.trim();
            if z.starts_with("Input #0") {
                im_eingang = true;
            } else if im_eingang && z.starts_with("Stream #0:") {
                if z.contains("Audio:") {
                    self.setze(|s| s.tonspuren += 1);
                } else if z.contains("Video:") {
                    let info = z.split("Video:").nth(1).unwrap_or("").trim();
                    let codec = info.split([' ', ',']).next().unwrap_or("").to_string();
                    let aufl = info
                        .split([',', ' '])
                        .find(|t| t.contains('x') && t.split('x').all(|n| n.parse::<u32>().is_ok()))
                        .unwrap_or("")
                        .to_string();
                    let fps = info
                        .split(", ")
                        .find_map(|t| t.trim().strip_suffix(" fps")?.parse().ok())
                        .unwrap_or(0.0);
                    self.setze(|s| {
                        s.video = format!("{aufl} {codec}").trim().to_string();
                        s.fps = fps;
                    });
                }
            } else if !gestartet && (z.starts_with("Output #0") || z.starts_with("Press [q]")) {
                im_eingang = false;
                gestartet = true;
                let tonspuren = {
                    let mut s = self.zustand.lock();
                    s.quelle = quelle.into();
                    // Mit Passwort weist SRT alles Unverschlüsselte ab
                    s.verschluesselt = quelle == "srt" && !cfg.passphrase.is_empty();
                    s.fehler.clear();
                    s.tonspuren
                };
                let vom_plugin = if quelle == "srt" {
                    self.plugin("status", json!({})).await.unwrap_or_default()
                } else {
                    Value::Null
                };
                ohne_plugin = vom_plugin["aktiv"].as_bool() != Some(true);
                self.setze(|s| s.ohne_plugin = ohne_plugin);
                // Testmodus des Plugins: nur bis zum Server, nichts an die Plattformen
                test = vom_plugin["test"].as_bool() == Some(true);
                if test {
                    self.setze(|s| {
                        s.eingang = "test".into();
                        s.seit = Some(Utc::now());
                        s.pegel = vec![None; tonspuren as usize];
                        for z in &mut s.ziele {
                            if z.zustand != "aus" {
                                z.zustand = "test".into();
                            }
                        }
                    });
                    tracing::info!("Multistream: Test von OBS ({tonspuren} Tonspuren)");
                    let me = self.clone();
                    ziel_aufgaben.spawn(async move {
                        me.pegel_messen(mon_port, tonspuren).await;
                        String::new()
                    });
                    continue;
                }
                self.setze(|s| {
                    s.eingang = "live".into();
                    s.seit = Some(Utc::now());
                });
                self.core.spawn_task(self.info.clone().nach_start());
                tracing::info!("Multistream: OBS verbunden ({tonspuren} Tonspuren)");
                let mut a = Args::new();
                a.insert("tonspuren".into(), json!(tonspuren));
                self.ereignis("Started", a);
                let me = self.clone();
                ziel_aufgaben.spawn(async move {
                    me.mitlesen(mon_port).await;
                    String::new()
                });
                for (ziel, port) in ziele.iter().zip(&ports) {
                    let me = self.clone();
                    let ziel = ziel.clone();
                    let alle = cfg.ziele.clone();
                    let port = *port;
                    let beendet = beendet.subscribe();
                    ziel_aufgaben.spawn(async move {
                        let id = ziel.id.clone();
                        me.ziel_laufen(ziel, port, alle, beendet).await;
                        id
                    });
                }
            } else if !gestartet && let Some(text) = abgewiesen(z) {
                if self.zustand.lock().fehler != text {
                    tracing::warn!("Multistream: {text}");
                    self.setze(|s| s.fehler = text.into());
                }
            } else if z.contains("rror") || z.contains("failed") {
                letzter_fehler = z.to_string();
            }
        }
        let _ = kind.wait().await;
        if gestartet {
            tracing::info!("Multistream: OBS getrennt");
            if !test {
                self.ereignis("Stopped", Args::new());
                let absicht = match &abgemeldet {
                    Some(a) => a.load(std::sync::atomic::Ordering::Acquire),
                    None if ohne_plugin => self.obs_absichtlich_gestoppt().await,
                    None => self.absichtlich_gestoppt().await,
                };
                if absicht {
                    let alle = ziele.iter().map(|z| z.id.clone()).collect();
                    ziele_beenden(ziel_aufgaben, beendet, alle).await;
                } else {
                    tracing::warn!(
                        "Multistream: Verbindung zu OBS abgerissen, Stream bleibt bei den Plattformen offen"
                    );
                }
            }
            Ok(())
        } else if letzter_fehler.is_empty() {
            Ok(())
        } else {
            bail!("Eingang: {letzter_fehler}")
        }
    }

    /// Hat der Benutzer den Multistream gestoppt, oder ist nur die Verbindung zu OBS abgerissen?
    async fn absichtlich_gestoppt(&self) -> bool {
        let fragen = async {
            loop {
                let Ok(v) = self.plugin("status", json!({})).await else {
                    return false;
                };
                if v["verbindet"].as_bool() == Some(true) {
                    return false;
                }
                if v["aktiv"].as_bool() == Some(false) {
                    return true;
                }
                // Das Plugin meldet sich erst kurz nach dem Trennen als gestoppt
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(3), fragen)
            .await
            .unwrap_or(false)
    }

    /// Dasselbe, wenn OBS ohne Plugin sendet. Ohne Verbindung zu OBS bleibt es offen, dann nein.
    async fn obs_absichtlich_gestoppt(&self) -> bool {
        let fragen = async {
            loop {
                let Ok(v) = self.obs("GetStreamStatus", json!({})).await else {
                    return false;
                };
                if v["outputReconnecting"].as_bool() == Some(true) {
                    return false;
                }
                if v["outputActive"].as_bool() == Some(false) {
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(3), fragen)
            .await
            .unwrap_or(false)
    }

    /// Testmodus: Lautheit (LUFS, momentan) jeder Tonspur messen, damit man sieht, wo Ton ankommt.
    async fn pegel_messen(self: Arc<Self>, port: u16, spuren: u32) {
        if spuren == 0 {
            return;
        }
        let mut filter = String::new();
        let mut cmd = ffmpeg();
        // die Messwerte von ebur128 (framelog=verbose) erscheinen nur mit -loglevel verbose
        cmd.args(["-hide_banner", "-nostats", "-loglevel", "verbose", "-i"])
            .arg(format!(
                "udp://127.0.0.1:{port}?fifo_size=200000&overrun_nonfatal=1&timeout=10000000"
            ));
        for i in 0..spuren {
            if i > 0 {
                filter.push(';');
            }
            filter.push_str(&format!("[0:a:{i}]ebur128=framelog=verbose[p{i}]"));
        }
        cmd.arg("-filter_complex").arg(&filter);
        for i in 0..spuren {
            cmd.args(["-map", &format!("[p{i}]"), "-f", "null", "-"]);
        }
        // Vorschau: jede Sekunde ein kleines Standbild
        let bild = std::env::temp_dir().join(format!("streambot-vorschau-{port}.jpg"));
        cmd.args([
            "-map",
            "0:v:0",
            "-vf",
            "fps=1,scale=640:-2",
            "-q:v",
            "5",
            "-update",
            "1",
            "-y",
        ])
        .arg(&bild);
        let _vorschau = Vorschau::neu(&self, &bild);
        let kind = starten(
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped()),
        );
        let Ok(mut kind) = kind else { return };
        let mut zeilen = BufReader::new(kind.stderr.take().expect("stderr")).lines();
        while let Ok(Some(zeile)) = zeilen.next_line().await {
            if let Some((spur, lufs)) = pegel_zeile(&zeile) {
                self.setze(|s| {
                    if let Some(p) = s.pegel.get_mut(spur) {
                        *p = Some(lufs);
                    }
                });
            }
        }
        let _ = kind.wait().await;
    }

    /// Während des Streams: Bitrate messen und ein Standbild für die Vorschau schreiben. Dekodiert
    /// werden nur Schlüsselbilder (OBS schickt etwa alle 2 s eins), das kostet kaum Rechenzeit.
    async fn mitlesen(self: Arc<Self>, port: u16) {
        const TAKT: Duration = Duration::from_secs(2);
        let bild = std::env::temp_dir().join(format!("streambot-vorschau-{port}.jpg"));
        let _vorschau = Vorschau::neu(&self, &bild);
        let kind = starten(
            ffmpeg()
                .args(["-hide_banner", "-nostats", "-loglevel", "error"])
                .args(["-skip_frame", "nokey", "-i"])
                .arg(format!(
                    "udp://127.0.0.1:{port}?fifo_size=200000&overrun_nonfatal=1&timeout=10000000"
                ))
                .args(["-map", "0", "-c", "copy", "-f", "mpegts", "pipe:1"])
                .args(["-map", "0:v:0", "-vf", "scale=640:-2", "-fps_mode", "vfr"])
                .args(["-q:v", "5", "-update", "1", "-y"])
                .arg(&bild)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        );
        let Ok(mut kind) = kind else { return };
        let mut aus = kind.stdout.take().expect("stdout");
        let mut puffer = vec![0u8; 64 * 1024];
        let mut bytes = 0usize;
        let mut seit = tokio::time::Instant::now();
        let mut erste = true;
        while let Ok(n) = aus.read(&mut puffer).await {
            if n == 0 {
                break;
            }
            bytes += n;
            let dauer = seit.elapsed();
            if dauer >= TAKT {
                // Am Anfang kommt aufgestautes auf einmal, das wäre zu viel
                if !erste {
                    let kbit = (bytes as f64 * 8.0 / 1000.0 / dauer.as_secs_f64()).round() as u32;
                    self.setze(|s| s.bitrate = kbit);
                }
                erste = false;
                bytes = 0;
                seit = tokio::time::Instant::now();
            }
        }
        let _ = kind.wait().await;
    }

    /// Letztes Standbild vom Eingang als data:-URL.
    async fn vorschau_bild(&self) -> Value {
        let pfad = self.vorschau.lock().clone();
        let Some(pfad) = pfad else {
            return json!({ "bild": null });
        };
        match tokio::fs::read(&pfad).await {
            Ok(b) if !b.is_empty() => {
                use base64::Engine as _;
                json!({ "bild": format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)) })
            }
            _ => json!({ "bild": null }),
        }
    }

    /// Ein Ziel: Bild + gewählte Tonspur per RTMP(S) weiterschicken, bei Fehlern neu verbinden.
    async fn ziel_laufen(
        self: Arc<Self>,
        ziel: Ziel,
        port: u16,
        alle: Vec<Ziel>,
        mut beendet: Beendet,
    ) {
        let spur = ziel.tonspur.max(1) - 1;
        loop {
            self.setze_ziel(&ziel.id, "verbindet", "");
            let url = ziel_url(&ziel);
            if let Err(e) = self.core.ziel_erlaubt(&url).await {
                let text = schwaerzen(&format!("{e:#}"), &alle);
                if self.ziel_pause(&ziel, &text, &mut beendet).await {
                    return;
                }
                continue;
            }
            // Ohne Plugin schickt OBS nur eine Tonspur. Ein Ziel soll nicht ausfallen, nur
            // weil die zusätzliche VOD-Spur fehlt.
            let (ohne_plugin, spuren) = {
                let s = self.zustand.lock();
                (s.ohne_plugin, s.tonspuren)
            };
            let vod = ziel.vodspur > 0 && !(ohne_plugin && ziel.vodspur > spuren);
            if vod && ziel.plattform == "twitch" && url.starts_with("rtmp") {
                let text = match self.vod_durchgang(&ziel, port, &alle, &beendet).await {
                    Ok(()) => "Stream abgemeldet".to_string(),
                    Err(e) => schwaerzen(&e.to_string(), &alle),
                };
                if self.ziel_pause(&ziel, &text, &mut beendet).await {
                    return;
                }
                continue;
            }
            let format = if url.starts_with("srt://") {
                "mpegts"
            } else {
                "flv"
            };
            let kind = starten(
                ffmpeg()
                    .args(["-hide_banner", "-nostats", "-loglevel", "info"])
                    .args(["-i", "pipe:0"])
                    .args(["-map", "0:v:0", "-map"])
                    .arg(format!("0:a:{spur}"))
                    .args(["-c", "copy", "-f", format])
                    .arg(&url)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped()),
            );
            let mut kind = match kind {
                Ok(k) => k,
                Err(e) => {
                    self.setze_ziel(&ziel.id, "fehler", &e.to_string());
                    return;
                }
            };
            let mut zeilen = BufReader::new(kind.stderr.take().expect("stderr")).lines();
            let eingabe = kind.stdin.take().expect("stdin");
            let mut fehler = String::new();
            let mut spur_fehlt = false;
            let mut live = false;
            let laufen = async {
                while let Ok(Some(zeile)) = zeilen.next_line().await {
                    let z = zeile.trim();
                    if !live && (z.starts_with("Output #0") || z.starts_with("Press [q]")) {
                        live = true;
                        self.setze_ziel(&ziel.id, "live", "");
                    } else if spur_fehlt {
                        // was FFmpeg danach noch meldet, sind nur Folgen davon
                    } else if z.contains("matches no streams") {
                        spur_fehlt = true;
                        fehler = if ohne_plugin {
                            format!(
                                "Ohne Plugin schickt OBS nur Tonspur 1, eingestellt ist Spur {}",
                                ziel.tonspur
                            )
                        } else {
                            format!("OBS schickt keine Tonspur {}", ziel.tonspur)
                        };
                    } else if z.contains("rror") || z.contains("failed") || z.contains("refused") {
                        fehler = schwaerzen(z, &alle);
                    }
                }
                let _ = kind.wait().await;
            };
            let haengt = tokio::select! {
                _ = laufen => false,
                _ = einspeisen(port, eingabe, beendet.clone(), &ziel.id) => true,
            };
            let text = if !fehler.is_empty() {
                fehler
            } else if haengt {
                "FFmpeg reagiert nicht".to_string()
            } else if beendet.borrow().contains(&ziel.id) {
                "Stream abgemeldet".to_string()
            } else {
                "Verbindung beendet".to_string()
            };
            // ein hängendes FFmpeg soll nicht neben dem nächsten Versuch weiterlaufen
            drop(kind);
            if self.ziel_pause(&ziel, &text, &mut beendet).await {
                return;
            }
        }
    }

    /// Nach dem Ende einer Übertragung: `true`, wenn das Ziel absichtlich beendet ist. Sonst den
    /// Fehler zeigen und bis zum nächsten Versuch warten.
    async fn ziel_pause(&self, ziel: &Ziel, text: &str, beendet: &mut Beendet) -> bool {
        if beendet.borrow().contains(&ziel.id) {
            tracing::info!("Multistream {}: {text}", ziel.name);
            self.setze_ziel(&ziel.id, "wartet", "");
            return true;
        }
        tracing::warn!("Multistream {}: {text}", ziel.name);
        self.setze_ziel(&ziel.id, "fehler", text);
        let ende = beendet.wait_for(|b| b.contains(&ziel.id));
        tokio::time::timeout(Duration::from_secs(5), ende)
            .await
            .is_ok()
    }
}

/// Standbild vom Eingang; verschwindet mit der Aufgabe, die es schreibt.
struct Vorschau {
    ms: Arc<Multistream>,
    datei: std::path::PathBuf,
}

impl Vorschau {
    fn neu(ms: &Arc<Multistream>, datei: &std::path::Path) -> Self {
        *ms.vorschau.lock() = Some(datei.to_path_buf());
        Vorschau {
            ms: ms.clone(),
            datei: datei.to_path_buf(),
        }
    }
}

impl Drop for Vorschau {
    fn drop(&mut self) {
        *self.ms.vorschau.lock() = None;
        let _ = std::fs::remove_file(&self.datei);
    }
}

/// Welche der laufenden Ziele es mit den neuen Einstellungen nicht mehr gibt (IDs).
fn weggefallen(laufend: &[Ziel], neu: &Einstellungen) -> Vec<String> {
    let bleibt = |a: &Ziel| {
        neu.an
            && neu
                .ziele
                .iter()
                .any(|z| z.an && z.id == a.id && ziel_url(z) == ziel_url(a))
    };
    laufend
        .iter()
        .filter(|a| !bleibt(a))
        .map(|a| a.id.clone())
        .collect()
}

/// Diese Ziele abmelden und warten, bis sie fertig sind.
async fn ziele_beenden(
    aufgaben: &mut JoinSet<String>,
    beendet: &watch::Sender<Vec<String>>,
    mut ids: Vec<String>,
) {
    if aufgaben.is_empty() || ids.is_empty() {
        return;
    }
    beendet.send_replace(ids.clone());
    let warten = async {
        while !ids.is_empty() {
            match aufgaben.join_next().await {
                Some(Ok(fertig)) => ids.retain(|id| *id != fertig),
                Some(Err(_)) => {}
                None => break,
            }
        }
    };
    if tokio::time::timeout(Duration::from_secs(10), warten)
        .await
        .is_err()
    {
        tracing::warn!("Multistream: Abmelden bei den Plattformen dauert zu lange, breche ab");
    }
}

/// SRT-Adresse, die OBS anwählt.
pub fn srt_adresse(c: &Einstellungen, host: &str) -> String {
    let mut u = format!(
        "srt://{host}:{}?mode=caller&latency={}",
        c.port,
        c.latenz as u64 * 1000
    );
    if !c.passphrase.is_empty() {
        u.push_str("&passphrase=");
        u.push_str(&c.passphrase);
    }
    u
}

/// „[Parsed_ebur128_1 @ 0x…] t: 1.2 TARGET:-23 LUFS M: -31.4 S: …“ → (Spur 1, -31.4)
fn pegel_zeile(z: &str) -> Option<(usize, f64)> {
    let i = z.find("Parsed_ebur128_")? + "Parsed_ebur128_".len();
    let spur: usize = z[i..]
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    let m = z.find(" M:")? + 3;
    let wert: f64 = z[m..].split_whitespace().next()?.parse().ok()?;
    Some((spur, wert))
}

/// So viele Tonspuren muss OBS schicken: die höchste, die ein aktives Ziel braucht.
fn benoetigte_spuren(c: &Einstellungen) -> u32 {
    c.ziele
        .iter()
        .filter(|z| z.an)
        .map(|z| z.tonspur.max(z.vodspur))
        .max()
        .unwrap_or(1)
        .clamp(1, 6)
}

/// Einstellungen für die Oberfläche: Stream-Keys werden nicht zurückgegeben.
fn ohne_keys(c: &Einstellungen) -> Value {
    let mut v = json!(c);
    if let Some(z) = v["ziele"].as_array_mut() {
        for (x, orig) in z.iter_mut().zip(&c.ziele) {
            x["keyGesetzt"] = json!(!orig.key.is_empty());
            x["key"] = json!("");
        }
    }
    v["passphraseGesetzt"] = json!(!c.passphrase.is_empty());
    v["passphrase"] = json!("");
    v["verschluesseln"] = json!(c.verschluesseln || !c.passphrase.is_empty());
    if let Some(o) = v.as_object_mut() {
        o.remove("rtmpKey");
        o.remove("passphraseOffen");
    }
    v["videoWirksam"] = json!(video_wirksam(c));
    v
}

pub fn start(core: &CoreRef) -> Arc<Multistream> {
    let (tx, _) = watch::channel(0u64);
    let (rtmp_tx, rtmp_rx) = mpsc::channel(1);
    let info = streaminfo::start(core);
    chat::start(core, info.clone());
    let m = Arc::new(Multistream {
        core: core.clone(),
        info,
        zustand: Mutex::new(Zustand::default()),
        neu: tx,
        vorschau: Mutex::new(None),
        rtmp_tx,
        ende: ende::Ende::neu(),
        mikro_sperre: Default::default(),
        dockchat: Default::default(),
        startcheck: Default::default(),
        einstellen: Default::default(),
        dock_englisch: Default::default(),
    });
    if core.config.internet {
        m.srt_passwort_sicherstellen();
    }
    m.veroeffentlichen();
    if let Err(e) = m.rtmp_schluessel(false) {
        tracing::error!("Streamschlüssel nicht gespeichert: {e:#}");
    }
    eingang::anmelden(&m);
    core.spawn_task(m.clone().laufen(rtmp_rx));
    core.spawn_task(m.clone().melden());
    core.spawn_task(m.clone().plugin_nachziehen());
    core.spawn_task(m.clone().ende_laufen());
    core.spawn_task(m.clone().dockchat_sammeln());
    core.spawn_task(m.clone().dockchat_melden());
    startcheck::start(&m);
    mikrofon::start(&m);
    let me = m.clone();
    core.register_op(
        "streamende.raidFensterTest",
        "Raid-Fenster in OBS zum Ausprobieren öffnen (ohne echten Raid).",
        move |_, _| {
            let me = me.clone();
            async move { me.raid_fenster_test().await }
        },
    );

    let me = m.clone();
    core.register_op(
        "chat.verlauf",
        "Die letzten Chatnachrichten aller Plattformen. {ab? (nur neuere als diese Nummer)}",
        move |_, v| {
            let me = me.clone();
            async move { Ok(me.dockchat_web(v["ab"].as_u64().unwrap_or(0)).await) }
        },
    );

    let me = m.clone();
    core.register_op(
        "streamende.abspannFertig",
        "Abspann-Overlay meldet: Rolltext ist durch (für „Stream nach dem Abspann beenden“).",
        move |_, _| {
            let me = me.clone();
            async move {
                me.abspann_fertig().await;
                Ok(json!({}))
            }
        },
    );

    let me = m.clone();
    core.register_op(
        "multistream.config",
        "Multistream-Einstellungen (ohne Stream-Keys).",
        move |_, _| {
            let me = me.clone();
            async move { Ok(ohne_keys(&me.einstellungen())) }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.setConfig",
        "Multistream-Einstellungen speichern. {an, port, verschluesseln? (false = SRT-Passwort entfernen), passphrase?, latenz, ziele: [{id, name, plattform, url, key? (leer = behalten), tonspur, vodspur (nur Twitch, 0 = keine), an}]}",
        move |_, v| {
            let me = me.clone();
            async move {
                let alt = me.einstellungen();
                let mut neu: Einstellungen = serde_json::from_value(v.clone())?;
                neu.rtmp_key = alt.rtmp_key.clone();
                neu.passphrase_offen = alt.passphrase_offen;
                if v.get("verschluesseln").is_none() {
                    neu.verschluesseln = alt.verschluesseln;
                }
                if !neu.verschluesseln {
                    neu.passphrase.clear();
                } else if neu.passphrase.is_empty() {
                    neu.passphrase = alt.passphrase.clone();
                }
                if neu.passphrase.is_empty() && me.core.config.internet {
                    bail!("Steht der Server im Internet, braucht der Multistream ein SRT-Passwort");
                }
                let pl = neu.passphrase.chars().count();
                if pl > 0 && !(10..=79).contains(&pl) {
                    bail!("Das SRT-Passwort muss 10 bis 79 Zeichen lang sein");
                }
                if neu.passphrase.contains(['&', '?', '#', ' ']) {
                    bail!("Das SRT-Passwort darf kein &, ?, # oder Leerzeichen enthalten");
                }
                if neu.port < 1024 {
                    bail!("Bitte einen Port ab 1024 wählen");
                }
                let erster = standard_port();
                let bereich = erster..=erster.saturating_add(9);
                if me.core.begrenzt() && !bereich.contains(&neu.port) {
                    bail!("Bitte einen Port von {} bis {} wählen", bereich.start(), bereich.end());
                }
                let belegt = eingang::fremde_ports(&me.core);
                if neu.an && belegt.contains(&neu.port) {
                    match bereich.into_iter().find(|p| !belegt.contains(p)) {
                        Some(p) => bail!("Port {} benutzt schon ein anderer Benutzer, frei ist {p}", neu.port),
                        None => bail!("Port {} benutzt schon ein anderer Benutzer", neu.port),
                    }
                }
                for z in &mut neu.ziele {
                    if z.key.is_empty()
                        && let Some(a) = alt.ziele.iter().find(|a| a.id == z.id)
                    {
                        z.key = a.key.clone();
                    }
                    let u = z.url.trim();
                    if !u.is_empty()
                        && !(u.starts_with("rtmp://")
                            || u.starts_with("rtmps://")
                            || u.starts_with("srt://"))
                    {
                        bail!("Die Server-Adresse von „{}“ muss mit rtmp://, rtmps:// oder srt:// beginnen", z.name);
                    }
                    z.tonspur = z.tonspur.clamp(1, 6);
                    z.vodspur = if z.plattform == "twitch" { z.vodspur.min(6) } else { 0 };
                    if z.vodspur == z.tonspur {
                        z.vodspur = 0;
                    }
                }
                let host = neu.obs_host.trim().to_string();
                if host.contains(['/', '?', '#', ' ', '&', '\n']) {
                    bail!("Ungültiger Rechnername");
                }
                neu.obs_host = host;
                if v.get("video").is_none() {
                    neu.video = alt.video.clone();
                }
                neu.video.aufloesung = aufloesung_pruefen(&neu.video.aufloesung)?;
                if !["obs", "eigen", "auto"].contains(&neu.video.modus.as_str()) {
                    neu.video.modus = "obs".into();
                }
                me.core.store.set_setting(SETTINGS_KEY, &neu)?;
                me.neu.send_modify(|n| *n += 1);
                // Plugin gleich mit einstellen, falls OBS verbunden ist
                let plugin = match me.plugin_einstellen().await {
                    Ok(()) => "eingestellt".to_string(),
                    Err(e) => e.to_string(),
                };
                // neu gelesen, weil dabei das SRT-Passwort entstanden sein kann
                let mut v = ohne_keys(&me.einstellungen());
                v["plugin"] = json!(plugin);
                Ok(v)
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.vorschau",
        "Letztes Standbild vom Eingang.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.vorschau_bild().await) }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.rtmp",
        "Adresse und Streamschlüssel, mit denen OBS ohne Plugin an den Server sendet. {neu?: true = neuen Schlüssel erzeugen}",
        move |_, v| {
            let me = me.clone();
            async move {
                let key = me.rtmp_schluessel(v["neu"].as_bool() == Some(true))?;
                Ok(eingang::auskunft(&me.core.config, &key))
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.srt",
        "SRT-Passwort des Eingangs, um die Adresse ohne Plugin in OBS einzutragen (leer = unverschlüsselt). Fehlt es noch, entsteht es dabei.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(json!({ "passphrase": me.srt_passwort_holen().await? })) }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.status",
        "Zustand von Eingang und Zielen.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.status_json()) }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.restart",
        "Multistream neu starten (trennt alle Ziele kurz).",
        move |_, _| {
            let me = me.clone();
            async move {
                me.neu.send_modify(|n| *n += 1);
                Ok(Value::Null)
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.dock",
        "Alles für das OBS-Dock: Zustand, Plugin und Ziele (ohne Adressen und Keys).",
        move |_, _| {
            let me = me.clone();
            async move {
                let c = me.einstellungen();
                let ziele: Vec<Value> = c
                    .ziele
                    .iter()
                    .map(|z| json!({ "id": z.id, "name": z.name, "plattform": z.plattform, "tonspur": z.tonspur, "vodspur": z.vodspur, "an": z.an }))
                    .collect();
                Ok(json!({
                    "an": c.an,
                    "zustand": me.status_json(),
                    "plugin": me.plugin_status().await,
                    "ziele": ziele,
                    "startcheck": me.check_fuer_dock().await,
                }))
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.plugin",
        "Zustand des OBS-Plugins „Simulat-Streamer Multistream“.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.plugin_status().await) }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.start",
        "Multistream starten: das OBS-Plugin „Simulat-Streamer Multistream“ verbindet sich mit dem Server. {test?: true = nur bis zum Server}",
        move |_, v| {
            let me = me.clone();
            async move { me.obs_start(v["test"].as_bool() == Some(true)).await }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.stop",
        "Multistream beenden: OBS hört auf, an den Server zu senden.",
        move |_, _| {
            let me = me.clone();
            async move { me.obs_stop().await }
        },
    );
    m
}

impl Multistream {
    async fn obs(&self, typ: &str, daten: Value) -> Result<Value> {
        self.core
            .call_op(
                "obs.request",
                json!({ "requestType": typ, "requestData": daten }),
            )
            .await
            .map_err(|e| {
                let t = e.to_string();
                if t.to_lowercase().contains("nicht verbunden") || t.contains("not connected") {
                    anyhow::anyhow!("OBS ist nicht mit dem Server verbunden (Übersicht → OBS)")
                } else {
                    anyhow::anyhow!("OBS: {t}")
                }
            })
    }

    /// Anfrage an das eigene OBS-Plugin (obs-websocket CallVendorRequest, Vendor „streambot“).
    async fn plugin(&self, typ: &str, daten: Value) -> Result<Value> {
        match self
            .obs(
                "CallVendorRequest",
                json!({ "vendorName": "streambot", "requestType": typ, "requestData": daten }),
            )
            .await
        {
            Ok(v) => {
                let r = v["responseData"].clone();
                if let Some(version) = r["version"].as_str() {
                    self.core.merke_tool_version("obs-plugin", version);
                }
                Ok(r)
            }
            Err(e) => {
                let t = e.to_string();
                if t.to_lowercase().contains("vendor") {
                    bail!(
                        "Das OBS-Plugin „Simulat-Streamer Multistream“ ist nicht installiert (Anleitung im Tab Multistream)"
                    )
                }
                Err(e)
            }
        }
    }

    /// Bei jeder Verbindung mit OBS die gespeicherten Werte schicken. Sonst behielte das Plugin alte,
    /// wenn beim Speichern OBS aus war, und benutzte sie bei einem Start aus dem Dock.
    async fn plugin_nachziehen(self: Arc<Self>) {
        use tokio::sync::broadcast::error::RecvError;
        let mut rx = self.core.bus.subscribe();
        loop {
            match rx.recv().await {
                Ok(ev) if ev.source == "Obs" && ev.kind == "Connected" => {}
                Ok(_) | Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            }
            // merkt sich dabei die Version für den Hinweis auf Updates
            let _ = self.plugin("status", json!({})).await;
            let c = self.einstellungen();
            if !c.an || c.obs_host.is_empty() {
                continue;
            }
            if let Err(e) = self.plugin_einstellen().await {
                tracing::debug!("Multistream: Plugin nicht eingestellt: {e}");
            }
        }
    }

    /// Läuft gerade ein Stream oder Test? Ein neues Passwort würde ihn abreißen lassen.
    fn beschaeftigt(&self) -> bool {
        matches!(self.zustand.lock().eingang.as_str(), "live" | "test")
    }

    /// Für den Weg ohne Plugin: das SRT-Passwort, notfalls ein neues.
    async fn srt_passwort_holen(&self) -> Result<String> {
        let mut e = {
            let _nacheinander = self.einstellen.lock().await;
            let mut e = self.einstellungen();
            if !e.verschluesseln || !e.passphrase.is_empty() {
                return Ok(e.passphrase);
            }
            if self.beschaeftigt() {
                bail!("Das Passwort entsteht erst, wenn kein Stream läuft");
            }
            e.passphrase = srt_passwort();
            self.core.store.set_setting(SETTINGS_KEY, &e)?;
            self.neu.send_modify(|n| *n += 1);
            e
        };
        // Ist doch ein Plugin da, braucht es das Passwort auch
        if self.plugin_einstellen().await.is_ok() {
            e = self.einstellungen();
        }
        Ok(e.passphrase)
    }

    /// Schickt dem Plugin Adresse und Werte. Fehlt noch das SRT-Passwort, bekommt es dabei eins.
    /// Gespeichert wird es erst, wenn das Plugin es hat: sonst wiese der Eingang OBS ab.
    async fn plugin_einstellen(&self) -> Result<()> {
        let _nacheinander = self.einstellen.lock().await;
        let mut c = self.einstellungen();
        if c.obs_host.is_empty() {
            bail!("Bitte den Tab Multistream einmal speichern");
        }
        let status = self.plugin("status", json!({})).await?;
        let schluessel = status["schluessel"].as_str();
        let vorher = c.passphrase.clone();
        // Ein laufender Stream kennt nur die alte Adresse und käme nach einem Abriss nicht wieder.
        // Kann das Plugin das Passwort geheim empfangen, löst ein neues das ab, das offen unterwegs war.
        let neues_passwort = c.verschluesseln
            && !self.beschaeftigt()
            && status["aktiv"].as_bool() == Some(false)
            && (vorher.is_empty()
                || schluessel.is_some() && c.passphrase_offen && vom_server(&vorher));
        if neues_passwort {
            c.passphrase = srt_passwort();
        }
        let mut daten = json!({
            "spuren": benoetigte_spuren(&c),
            "mitStream": c.mit_stream,
            "video": video_wirksam(&c),
            "abitrate": video_wirksam(&c).abitrate,
        });
        let url = srt_adresse(&c, &c.obs_host);
        match schluessel {
            Some(k) if !c.passphrase.is_empty() => {
                daten["geheim"] = schluessel::verschliessen(k, &url)?;
            }
            _ => daten["url"] = json!(url),
        }
        let r = self.plugin("einstellen", daten).await?;
        if r["ok"].as_bool() == Some(false) {
            bail!(
                "Das OBS-Plugin konnte die Adresse nicht entschlüsseln, bitte noch einmal speichern"
            );
        }
        let offen = schluessel.is_none();
        let mut e = self.einstellungen();
        // Inzwischen im Tab geändert? Dann schickt das Speichern gleich die neuen Werte.
        if c.passphrase.is_empty() || !e.verschluesseln || e.passphrase != vorher {
            return Ok(());
        }
        if neues_passwort {
            e.passphrase = c.passphrase;
            e.passphrase_offen = offen;
            self.core.store.set_setting(SETTINGS_KEY, &e)?;
            self.neu.send_modify(|n| *n += 1);
            tracing::info!("Multistream: Das OBS-Plugin hat ein neues SRT-Passwort");
            // bis der Eingang mit dem Passwort wieder offen ist
            tokio::time::sleep(Duration::from_millis(1500)).await;
        } else if offen && !e.passphrase_offen {
            e.passphrase_offen = true;
            self.core.store.set_setting(SETTINGS_KEY, &e)?;
        }
        Ok(())
    }

    /// Meldet dem OBS-Plugin alle 2 s den Zustand der Ziele (für sein Dock in OBS).
    async fn melden(self: Arc<Self>) {
        // Ohne Plugin sieht die Checkliste niemand, dann auch nichts dafür prüfen
        let mut dock_da = false;
        loop {
            // im Test öfter, damit die Pegel im OBS-Dock flüssig laufen
            let takt = if self.zustand.lock().eingang == "test" {
                500
            } else {
                2000
            };
            tokio::time::sleep(Duration::from_millis(takt)).await;
            let c = self.einstellungen();
            if !c.an {
                continue;
            }
            let st = self.zustand.lock().clone();
            let info = self.info.daten();
            // für obs_data im Plugin: Objekte statt bloßer Zahlen
            let pegel: Vec<Value> = st
                .pegel
                .iter()
                .map(|p| {
                    p.map(|v| json!({ "value": v }))
                        .unwrap_or_else(|| json!({}))
                })
                .collect();
            let ziele: Vec<Value> = c
                .ziele
                .iter()
                .filter(|z| z.an)
                .map(|z| {
                    let s = st.ziele.iter().find(|x| x.id == z.id);
                    json!({
                        "name": if z.name.is_empty() { &z.plattform } else { &z.name },
                        "tonspur": z.tonspur,
                        "vodspur": z.vodspur,
                        "zustand": s.map(|x| x.zustand.as_str()).unwrap_or("wartet"),
                        "fehler": s.map(|x| x.fehler.as_str()).unwrap_or(""),
                    })
                })
                .collect();
            let mut daten = json!({ "eingang": st.eingang, "tonspuren": st.tonspuren, "video": st.video, "pegel": pegel, "ziele": ziele, "titel": info.titel, "spiel": info.spiel, "tags": info.tags.join(", "), "infoErgebnis": self.info.dock_ergebnis.lock().clone(), "ende": self.ende.json() });
            if dock_da && st.eingang != "live" {
                daten["startcheck"] = self.check_fuer_dock().await;
            }
            if self.dock_englisch() {
                // „zustand“ und „phase“ sind Kennungen und bleiben, nur die Meldungen wechseln
                for z in daten["ziele"].as_array_mut().into_iter().flatten() {
                    dock_text(&mut z["fehler"]);
                }
                dock_text(&mut daten["ende"]["meldung"]);
                sb_sprache::json_uebersetzen(&mut daten["infoErgebnis"]);
                if let Some(c) = daten.get_mut("startcheck") {
                    sb_sprache::json_uebersetzen(c);
                }
            }
            let antwort = self.plugin("melden", daten).await;
            dock_da = antwort.is_ok();
            if let Ok(r) = antwort {
                self.dock_englisch.store(
                    r["sprache"].as_str() == Some("en"),
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
        }
    }

    fn dock_englisch(&self) -> bool {
        self.dock_englisch
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    async fn plugin_status(&self) -> Value {
        match self.plugin("status", json!({})).await {
            Ok(mut v) => {
                v["installiert"] = json!(true);
                v["spurenNoetig"] = json!(benoetigte_spuren(&self.einstellungen()));
                v
            }
            Err(e) => json!({ "installiert": false, "fehler": e.to_string() }),
        }
    }

    async fn obs_start(self: &Arc<Self>, test: bool) -> Result<Value> {
        if !self.einstellungen().an {
            bail!("Multistream ist im Tab ausgeschaltet");
        }
        self.plugin_einstellen().await?;
        let r = self.plugin("start", json!({ "test": test })).await?;
        if r["ok"].as_bool() != Some(true) {
            bail!(
                "OBS-Plugin: {}",
                r["fehler"].as_str().unwrap_or("Start fehlgeschlagen")
            );
        }
        self.setze(|s| s.fehler.clear());
        // Kommt nach dem Start nichts an, sagen woran es liegen kann
        let me = self.clone();
        self.core.spawn_task(async move {
            tokio::time::sleep(Duration::from_secs(15)).await;
            if me.zustand.lock().eingang != "wartet" {
                return;
            }
            let c = me.einstellungen();
            let pl = me.plugin_status().await;
            // inzwischen wieder gestoppt
            if pl["aktiv"].as_bool() == Some(false) && pl["fehler"] == "" {
                return;
            }
            let mut text = format!(
                "Das OBS-Plugin sendet an {}:{}, aber am Server kommt nichts an. {}",
                c.obs_host,
                c.port,
                if me.core.config.programm {
                    "Läuft OBS auf diesem PC, muss die Server-Adresse für OBS 127.0.0.1 sein. Läuft es auf einem anderen, im Symbol neben der Uhr „Im Heimnetz erreichbar“ einschalten."
                } else {
                    "Prüfe die Server-Adresse für OBS, den Port (mit Docker nur 9000–9009) und eine Firewall auf der VM (ufw/Proxmox)."
                }
            );
            if let Some(f) = pl["fehler"].as_str().filter(|f| !f.is_empty()) {
                text.push_str(&format!(" Plugin meldet: {f}"));
            }
            tracing::warn!("Multistream: {text}");
            me.setze(|s| s.fehler = text);
        });
        Ok(json!({ "ok": true }))
    }

    async fn obs_stop(&self) -> Result<Value> {
        if self.zustand.lock().ohne_plugin {
            self.obs("StopStream", json!({})).await?;
            return Ok(json!({ "ok": true }));
        }
        self.plugin("stop", json!({})).await?;
        Ok(json!({ "ok": true }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pegel_lesen() {
        assert_eq!(
            pegel_zeile(
                "[Parsed_ebur128_1 @ 0x55d] t: 1.2      TARGET:-23 LUFS    M: -31.4 S:-120.7     I: -31.5 LUFS"
            ),
            Some((1, -31.4))
        );
        assert_eq!(
            pegel_zeile("[Parsed_ebur128_0 @ 0x1] t: 0.1 TARGET:-23 LUFS M:-120.7 S:-120.7"),
            Some((0, -120.7))
        );
        assert_eq!(pegel_zeile("irgendwas"), None);
    }

    #[test]
    fn verschluesselung() {
        // Einstellungen von vor dem Update: noch ohne Passwort, aber mit dem Wunsch danach
        let mut c: Einstellungen = serde_json::from_value(json!({ "an": true })).unwrap();
        assert!(c.verschluesseln && c.passphrase.is_empty());
        assert!(!srt_adresse(&c, "h").contains("passphrase"));
        c.passphrase = srt_passwort();
        assert!((10..=79).contains(&c.passphrase.len()));
        assert!(vom_server(&c.passphrase) && !vom_server("mein eigenes Passwort"));
        assert!(srt_adresse(&c, "h").ends_with(&format!("&passphrase={}", c.passphrase)));
        let v = ohne_keys(&c);
        assert_eq!(v["passphrase"], "");
        assert_eq!(v["passphraseGesetzt"], true);

        let zeile = "12:00:00.1/SRT:RcvQ:w1!W:SRT.cn: @1:newConnection: connection rejected due to: INTERNAL REJECTION - ERROR:";
        assert!(
            abgewiesen(&format!("{zeile}UNSECURE"))
                .unwrap()
                .contains("ohne")
        );
        assert!(
            abgewiesen(&format!("{zeile}BADSECRET"))
                .unwrap()
                .contains("falschem")
        );
        assert_eq!(abgewiesen("Input #0, mpegts, from 'srt://'"), None);
    }

    #[test]
    fn aufloesung() {
        assert_eq!(aufloesung_pruefen("").unwrap(), "");
        assert_eq!(aufloesung_pruefen("1664x936").unwrap(), "1664x936");
        assert_eq!(aufloesung_pruefen(" 1664 × 936 ").unwrap(), "1664x936");
        for falsch in ["1664", "0x0", "1665x936", "1664x937", "9000x936", "axb"] {
            assert!(aufloesung_pruefen(falsch).is_err(), "{falsch}");
        }
    }

    #[test]
    fn spuren_zaehlen() {
        let mut c: Einstellungen = serde_json::from_value(json!({})).unwrap();
        assert_eq!(benoetigte_spuren(&c), 1);
        c.ziele = serde_json::from_value(json!([
            { "tonspur": 2, "an": true },
            { "tonspur": 1, "vodspur": 3, "an": true },
            { "tonspur": 5, "an": false }
        ]))
        .unwrap();
        assert_eq!(benoetigte_spuren(&c), 3);
    }

    #[test]
    fn weggefallene_ziele() {
        let cfg = |an: bool, ziele: Value| -> Einstellungen {
            serde_json::from_value(json!({ "an": an, "ziele": ziele })).unwrap()
        };
        let alt = json!([
            { "id": "a", "url": "rtmp://a/app", "key": "1" },
            { "id": "b", "url": "rtmp://b/app", "key": "1" }
        ]);
        let laufend = cfg(true, alt.clone()).ziele;
        assert!(weggefallen(&laufend, &cfg(true, alt.clone())).is_empty());
        assert_eq!(weggefallen(&laufend, &cfg(false, alt)), ["a", "b"]);
        let neu = json!([
            { "id": "a", "url": "rtmp://a/app", "key": "1", "tonspur": 2 },
            { "id": "b", "url": "rtmp://b/app", "key": "1", "an": false }
        ]);
        assert_eq!(weggefallen(&laufend, &cfg(true, neu)), ["b"]);
    }

    #[test]
    fn url_und_schwaerzen() {
        let z = Ziel {
            id: "1".into(),
            name: "Twitch".into(),
            plattform: "twitch".into(),
            url: "rtmp://live.twitch.tv/app".into(),
            key: "live_123456".into(),
            tonspur: 2,
            vodspur: 0,
            an: true,
        };
        assert_eq!(ziel_url(&z), "rtmp://live.twitch.tv/app/live_123456");
        let mut z2 = z.clone();
        z2.url = "rtmps://x.example/app/".into();
        assert_eq!(ziel_url(&z2), "rtmps://x.example/app/live_123456");
        assert_eq!(
            schwaerzen("error rtmp://live.twitch.tv/app/live_123456", &[z]),
            "error rtmp://live.twitch.tv/app/•••"
        );
    }

    #[tokio::test]
    async fn merkt_sich_plugin_version() {
        let core = sb_core::Core::new(
            sb_core::Config::from_env(),
            sb_core::Store::in_memory().unwrap(),
        );
        core.register_op("obs.request", "", |_, _| async {
            Ok(json!({ "responseData": { "version": "1.14.0" } }))
        });
        let m = start(&core);
        assert_eq!(m.plugin_status().await["installiert"], true);
        let gemerkt: Value = core.store.setting("toolVersionen").unwrap();
        assert_eq!(gemerkt, json!({ "obs-plugin": "1.14.0" }));
    }
}
