//! Multistream: OBS schickt einen Stream (SRT, MPEG-TS) mit mehreren Tonspuren an den Server,
//! der ihn ohne neu zu kodieren an Twitch, YouTube, Kick usw. weiterleitet. Pro Ziel wird
//! eine Tonspur gewählt (z. B. YouTube ohne Musik).
//!
//! Aufbau mit FFmpeg:
//! - Eingang: `ffmpeg -i srt://0.0.0.0:<port>?mode=listener` verteilt den Stream unverändert
//!   per UDP (MPEG-TS) an lokale Ports, einen pro Ziel.
//! - Pro Ziel ein eigenes `ffmpeg`, das Bild + gewählte Tonspur per RTMP(S) weiterschickt.
//!   Fällt ein Ziel aus, laufen die anderen weiter; es wird nach ein paar Sekunden neu verbunden.

mod rtmp;
mod vod;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use sb_core::CoreRef;
use sb_core::event::{Args, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;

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
    /// SRT-Latenz in Millisekunden
    #[serde(default = "standard_latenz")]
    pub latenz: u32,
    #[serde(default)]
    pub ziele: Vec<Ziel>,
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
            latenz: standard_latenz(),
            ziele: Vec::new(),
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
    seit: Option<DateTime<Utc>>,
    tonspuren: u32,
    video: String,
    fehler: String,
    ziele: Vec<ZielStatus>,
}

pub struct Multistream {
    core: CoreRef,
    zustand: Mutex<Zustand>,
    neu: watch::Sender<u64>,
    /// OBS-Profil vor dem Start, um es nach dem Stopp zurückzustellen
    vorher: Mutex<Option<String>>,
}

/// Name des OBS-Profils, das der Tab zum Herunterladen anbietet.
pub const OBS_PROFIL: &str = "Streambot Multistream";

fn ffmpeg_bin() -> String {
    std::env::var("STREAMBOT_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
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

fn freier_udp_port() -> Result<u16> {
    let s = std::net::UdpSocket::bind("127.0.0.1:0")?;
    Ok(s.local_addr()?.port())
}

impl Multistream {
    pub fn einstellungen(&self) -> Einstellungen {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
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

    /// Hauptschleife: wartet auf OBS, startet die Ziele, beginnt nach dem Ende von vorn.
    async fn laufen(self: Arc<Self>) {
        let ok = Command::new(ffmpeg_bin())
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
        loop {
            let cfg = self.einstellungen();
            let aktive: Vec<Ziel> = cfg
                .ziele
                .iter()
                .filter(|z| z.an && !z.url.trim().is_empty())
                .cloned()
                .collect();
            self.setze(|s| {
                s.eingang = if cfg.an && !aktive.is_empty() && s.ffmpeg {
                    "wartet".into()
                } else {
                    "aus".into()
                };
                s.seit = None;
                s.tonspuren = 0;
                s.video.clear();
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
            if !cfg.an || aktive.is_empty() || !ok {
                // auf neue Einstellungen warten
                if rx.changed().await.is_err() {
                    return;
                }
                continue;
            }
            tokio::select! {
                r = self.clone().durchgang(&cfg, &aktive) => {
                    if let Err(e) = r {
                        let msg = schwaerzen(&e.to_string(), &cfg.ziele);
                        tracing::warn!("Multistream: {msg}");
                        self.setze(|s| { s.eingang = "fehler".into(); s.fehler = msg; });
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
                _ = rx.changed() => {
                    tracing::info!("Multistream: Einstellungen geändert, starte neu");
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Ein Durchgang: Eingang öffnen, bei Verbindung die Ziele starten, bis OBS aufhört.
    async fn durchgang(self: Arc<Self>, cfg: &Einstellungen, ziele: &[Ziel]) -> Result<()> {
        let ports: Vec<u16> = ziele
            .iter()
            .map(|_| freier_udp_port())
            .collect::<Result<_>>()?;
        let mut srt = format!(
            "srt://0.0.0.0:{}?mode=listener&latency={}",
            cfg.port,
            cfg.latenz.clamp(20, 8000) * 1000
        );
        if !cfg.passphrase.is_empty() {
            srt.push_str(&format!("&passphrase={}", cfg.passphrase));
        }
        let tee = ports
            .iter()
            .map(|p| format!("[f=mpegts:onfail=ignore]udp://127.0.0.1:{p}?pkt_size=1316"))
            .collect::<Vec<_>>()
            .join("|");
        let mut kind = Command::new(ffmpeg_bin())
            .args(["-hide_banner", "-nostats", "-loglevel", "info", "-i"])
            .arg(&srt)
            .args(["-map", "0", "-c", "copy", "-f", "tee"])
            .arg(&tee)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut zeilen = BufReader::new(kind.stderr.take().expect("stderr")).lines();
        let mut gestartet = false;
        let mut im_eingang = false;
        // JoinSet bricht die Ziele ab, sobald dieser Durchgang endet oder abgebrochen wird
        let mut ziel_aufgaben = tokio::task::JoinSet::new();
        let mut letzter_fehler = String::new();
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
                    self.setze(|s| s.video = format!("{aufl} {codec}").trim().to_string());
                }
            } else if !gestartet && (z.starts_with("Output #0") || z.starts_with("Press [q]")) {
                im_eingang = false;
                gestartet = true;
                let tonspuren = self.zustand.lock().tonspuren;
                self.setze(|s| {
                    s.eingang = "live".into();
                    s.seit = Some(Utc::now());
                });
                tracing::info!("Multistream: OBS verbunden ({tonspuren} Tonspuren)");
                let mut a = Args::new();
                a.insert("tonspuren".into(), json!(tonspuren));
                self.ereignis("Started", a);
                for (ziel, port) in ziele.iter().zip(&ports) {
                    let me = self.clone();
                    let ziel = ziel.clone();
                    let alle = cfg.ziele.clone();
                    let port = *port;
                    ziel_aufgaben.spawn(async move { me.ziel_laufen(ziel, port, alle).await });
                }
            } else if z.contains("rror") || z.contains("failed") {
                letzter_fehler = z.to_string();
            }
        }
        let _ = kind.wait().await;
        ziel_aufgaben.abort_all();
        if gestartet {
            tracing::info!("Multistream: OBS getrennt");
            self.ereignis("Stopped", Args::new());
            Ok(())
        } else if letzter_fehler.is_empty() {
            Ok(())
        } else {
            bail!("Eingang: {letzter_fehler}")
        }
    }

    /// Ein Ziel: Bild + gewählte Tonspur per RTMP(S) weiterschicken, bei Fehlern neu verbinden.
    async fn ziel_laufen(self: Arc<Self>, ziel: Ziel, port: u16, alle: Vec<Ziel>) {
        let spur = ziel.tonspur.max(1) - 1;
        loop {
            self.setze_ziel(&ziel.id, "verbindet", "");
            let url = ziel_url(&ziel);
            if ziel.vodspur > 0 && ziel.plattform == "twitch" && url.starts_with("rtmp") {
                let text = match self.vod_durchgang(&ziel, port, &alle).await {
                    Ok(()) => "Verbindung beendet".to_string(),
                    Err(e) => schwaerzen(&e.to_string(), &alle),
                };
                if self.zustand.lock().eingang != "live" {
                    self.setze_ziel(&ziel.id, "wartet", "");
                    return;
                }
                tracing::warn!("Multistream {}: {text}", ziel.name);
                self.setze_ziel(&ziel.id, "fehler", &text);
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            }
            let format = if url.starts_with("srt://") {
                "mpegts"
            } else {
                "flv"
            };
            let kind = Command::new(ffmpeg_bin())
                .args(["-hide_banner", "-nostats", "-loglevel", "info", "-i"])
                .arg(format!(
                    "udp://127.0.0.1:{port}?fifo_size=200000&overrun_nonfatal=1&timeout=10000000"
                ))
                .args(["-map", "0:v:0", "-map"])
                .arg(format!("0:a:{spur}"))
                .args(["-c", "copy", "-f", format])
                .arg(&url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn();
            let mut kind = match kind {
                Ok(k) => k,
                Err(e) => {
                    self.setze_ziel(&ziel.id, "fehler", &e.to_string());
                    return;
                }
            };
            let mut zeilen = BufReader::new(kind.stderr.take().expect("stderr")).lines();
            let mut fehler = String::new();
            let mut live = false;
            while let Ok(Some(zeile)) = zeilen.next_line().await {
                let z = zeile.trim();
                if !live && (z.starts_with("Output #0") || z.starts_with("Press [q]")) {
                    live = true;
                    self.setze_ziel(&ziel.id, "live", "");
                } else if z.contains("matches no streams") {
                    fehler = format!("OBS schickt keine Tonspur {}", ziel.tonspur);
                } else if z.contains("rror") || z.contains("failed") || z.contains("refused") {
                    fehler = schwaerzen(z, &alle);
                }
            }
            let _ = kind.wait().await;
            if self.zustand.lock().eingang != "live" {
                self.setze_ziel(&ziel.id, "wartet", "");
                return;
            }
            let text = if fehler.is_empty() {
                "Verbindung beendet".to_string()
            } else {
                fehler
            };
            tracing::warn!("Multistream {}: {text}", ziel.name);
            self.setze_ziel(&ziel.id, "fehler", &text);
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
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

/// basic.ini eines OBS-Profils: Ausgabe „Erweitert“, Aufnahme als benutzerdefinierte
/// FFmpeg-Ausgabe an die SRT-Adresse, Tonspuren 1 und 2.
pub fn obs_profil(c: &Einstellungen, host: &str) -> String {
    let url = srt_adresse(c, host);
    format!(
        "[General]\r\nName={OBS_PROFIL}\r\n\r\n\
[Output]\r\nMode=Advanced\r\n\r\n\
[AdvOut]\r\nRecType=FFmpeg\r\nFFOutputToFile=false\r\nFFURL={url}\r\n\
FFFormat=mpegts\r\nFFFormatMimeType=video/MP2T\r\nFFExtension=ts\r\nFFMCustom=\r\n\
FFVBitrate=6000\r\nFFVGOPSize=60\r\nFFRescale=false\r\nFFIgnoreCompat=false\r\n\
FFVEncoder=libx264\r\nFFVEncoderId=27\r\nFFVCustom=preset=veryfast\r\n\
FFABitrate=160\r\nFFAudioMixes=3\r\nFFAEncoder=aac\r\nFFAEncoderId=86018\r\nFFACustom=\r\n\
Track1Name=Live (mit Musik)\r\nTrack2Name=VOD (ohne Musik)\r\n\r\n\
[Video]\r\nBaseCX=1920\r\nBaseCY=1080\r\nOutputCX=1920\r\nOutputCY=1080\r\nFPSType=0\r\nFPSCommon=30\r\n"
    )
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
    v
}

pub fn start(core: &CoreRef) -> Arc<Multistream> {
    let (tx, _) = watch::channel(0u64);
    let m = Arc::new(Multistream {
        core: core.clone(),
        zustand: Mutex::new(Zustand::default()),
        neu: tx,
        vorher: Mutex::new(None),
    });
    m.veroeffentlichen();
    core.spawn_task(m.clone().laufen());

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
        "Multistream-Einstellungen speichern. {an, port, passphrase?, latenz, ziele: [{id, name, plattform, url, key? (leer = behalten), tonspur, vodspur (nur Twitch, 0 = keine), an}]}",
        move |_, v| {
            let me = me.clone();
            async move {
                let alt = me.einstellungen();
                let mut neu: Einstellungen = serde_json::from_value(v.clone())?;
                if neu.passphrase.is_empty() && v["passphraseLoeschen"].as_bool() != Some(true) {
                    neu.passphrase = alt.passphrase.clone();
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
                me.core.store.set_setting(SETTINGS_KEY, &neu)?;
                me.neu.send_modify(|n| *n += 1);
                Ok(ohne_keys(&neu))
            }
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
        "multistream.obsProfil",
        "Fertiges OBS-Profil (basic.ini) für den Multistream. {host}",
        move |_, v| {
            let me = me.clone();
            async move {
                let host = v["host"].as_str().unwrap_or("").trim().to_string();
                if host.is_empty() || host.contains(['/', '?', '#', ' ', '\n']) {
                    bail!("Ungültiger Rechnername");
                }
                Ok(json!({ "ordner": "Streambot_Multistream", "ini": obs_profil(&me.einstellungen(), &host) }))
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.start",
        "Multistream starten: OBS wechselt ins Profil „Streambot Multistream“ (falls vorhanden) und startet dessen Ausgabe.",
        move |_, _| {
            let me = me.clone();
            async move { me.obs_start().await }
        },
    );
    let me = m.clone();
    core.register_op(
        "multistream.stop",
        "Multistream beenden und das vorherige OBS-Profil wieder einstellen.",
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

    async fn aufnahme_aktiv(&self) -> bool {
        self.obs("GetRecordStatus", json!({}))
            .await
            .ok()
            .and_then(|v| v["outputActive"].as_bool())
            .unwrap_or(false)
    }

    async fn obs_start(&self) -> Result<Value> {
        if !self.einstellungen().an {
            bail!("Multistream ist im Tab ausgeschaltet");
        }
        if self.aufnahme_aktiv().await {
            return Ok(json!({ "ok": true, "hinweis": "läuft schon" }));
        }
        let liste = self.obs("GetProfileList", json!({})).await?;
        let aktuell = liste["currentProfileName"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let gibt_es = liste["profiles"]
            .as_array()
            .is_some_and(|p| p.iter().any(|x| x.as_str() == Some(OBS_PROFIL)));
        let mut hinweis = String::new();
        if gibt_es && aktuell != OBS_PROFIL {
            self.obs("SetCurrentProfile", json!({ "profileName": OBS_PROFIL }))
                .await?;
            *self.vorher.lock() = Some(aktuell);
            tokio::time::sleep(Duration::from_millis(800)).await;
        } else if !gibt_es {
            hinweis = format!(
                "OBS-Profil „{OBS_PROFIL}“ nicht gefunden, starte die Aufnahme-Ausgabe im Profil „{aktuell}“"
            );
        }
        self.obs("StartRecord", json!({})).await?;
        Ok(json!({ "ok": true, "hinweis": hinweis }))
    }

    async fn obs_stop(&self) -> Result<Value> {
        if self.aufnahme_aktiv().await {
            self.obs("StopRecord", json!({})).await?;
        }
        let vorher = self.vorher.lock().take();
        if let Some(p) = vorher {
            for _ in 0..20 {
                if !self.aufnahme_aktiv().await {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            self.obs("SetCurrentProfile", json!({ "profileName": p }))
                .await?;
        }
        Ok(json!({ "ok": true }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
