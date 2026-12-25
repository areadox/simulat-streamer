//! Stream-Ende mit dem Abspann: beim Wechsel in die Abspann-Szene ein Raid-Fenster im
//! OBS-Plugin öffnen und den Stream nach dem Raid oder nach dem Abspann beenden.
//! Einstellungen stehen im Abspann-Overlay (abspann-overlay/einstellungen.json):
//! `szene`, `raidFenster` (bool), `beenden` ("nie" | "raid" | "abspann"), `nachlauf` (Sekunden).

use super::Multistream;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const EINSTELLUNGEN: &str = "abspann-overlay/einstellungen.json";
const BEKANNTE: &str = "shoutout-overlay/bekannte.json";

#[derive(Default, Clone)]
pub(crate) struct EndeZustand {
    /// keiner | abspann | raid (Raid läuft, Countdown bei Twitch) | beendet
    pub phase: String,
    pub raid_ziel: String,
    pub meldung: String,
    /// zählt hoch, damit ein geplantes Beenden nach Szenenwechsel verfällt
    lauf: u64,
}

pub(crate) struct Ende {
    pub zustand: Mutex<EndeZustand>,
}

impl Ende {
    pub fn neu() -> Self {
        Ende {
            zustand: Mutex::new(EndeZustand::default()),
        }
    }

    /// Für die Meldung an das Plugin-Dock
    pub fn json(&self) -> Value {
        let z = self.zustand.lock();
        json!({ "phase": z.phase, "raidZiel": z.raid_ziel, "meldung": z.meldung })
    }
}

struct Cfg {
    szene: String,
    raid_fenster: bool,
    beenden: String,
    nachlauf: u64,
}

impl Multistream {
    async fn ende_cfg(&self) -> Cfg {
        let v: Value = self
            .core
            .read_text(EINSTELLUNGEN)
            .await
            .ok()
            .flatten()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Cfg {
            szene: v["szene"]
                .as_str()
                .unwrap_or("Abspann")
                .trim()
                .to_lowercase(),
            raid_fenster: v["raidFenster"].as_bool().unwrap_or(false),
            beenden: v["beenden"].as_str().unwrap_or("nie").to_string(),
            nachlauf: v["nachlauf"].as_u64().unwrap_or(10).min(600),
        }
    }

    fn ende_setzen(&self, phase: &str, ziel: Option<&str>, meldung: &str) -> u64 {
        let mut z = self.ende.zustand.lock();
        z.phase = phase.into();
        if let Some(t) = ziel {
            z.raid_ziel = t.into();
        }
        z.meldung = meldung.into();
        z.lauf += 1;
        z.lauf
    }

    /// Vorschläge fürs Raid-Fenster: bekannte Streamer (Shoutout-Liste), die gerade live sind.
    async fn raid_vorschlaege(&self) -> Value {
        let logins: Vec<String> = self
            .core
            .read_text(BEKANNTE)
            .await
            .ok()
            .flatten()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect()))
            .unwrap_or_default();
        let live = match self
            .core
            .call_op("twitch.liveStreams", json!({ "logins": logins }))
            .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::debug!("Raid-Vorschläge: {e}");
                return json!([]);
            }
        };
        let mut liste: Vec<Value> = live
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|s| {
                json!({ "login": s["user_login"], "name": s["user_name"], "spiel": s["game_name"],
                        "zuschauer": s["viewer_count"], "titel": s["title"] })
            })
            .collect();
        liste.sort_by_key(|s| std::cmp::Reverse(s["zuschauer"].as_i64().unwrap_or(0)));
        json!(liste)
    }

    /// Raid-Fenster zum Ausprobieren öffnen (Knopf in der Weboberfläche). Eine Auswahl im
    /// Fenster startet keinen Raid. Fehler gehen an die Weboberfläche zurück.
    pub async fn raid_fenster_test(self: &Arc<Self>) -> anyhow::Result<Value> {
        let vorschlaege = self.raid_vorschlaege().await;
        let n = vorschlaege.as_array().map_or(0, |l| l.len());
        let mut hinweis = json!("Nur ein Test: Es wird nicht geraidet.");
        if self.dock_englisch() {
            crate::dock_text(&mut hinweis);
        }
        self.plugin(
            "raidFenster",
            json!({ "vorschlaege": vorschlaege, "hinweis": hinweis }),
        )
        .await?;
        self.ende_setzen("test", Some(""), "");
        Ok(json!({ "vorschlaege": n }))
    }

    async fn abspann_beginnt(self: &Arc<Self>, c: &Cfg) {
        tracing::info!(
            "Abspann-Szene aktiv{}",
            if c.raid_fenster {
                ", öffne Raid-Fenster in OBS"
            } else {
                ""
            }
        );
        self.ende_setzen("abspann", Some(""), "");
        if !c.raid_fenster {
            return;
        }
        let vorschlaege = self.raid_vorschlaege().await;
        let wann = if c.beenden == "raid" {
            "Der Stream endet, sobald der Raid losgeht."
        } else if c.beenden == "abspann" {
            "Der Stream endet nach dem Abspann."
        } else {
            ""
        };
        let mut hinweis = json!(wann);
        if self.dock_englisch() {
            crate::dock_text(&mut hinweis);
        }
        if let Err(e) = self
            .plugin(
                "raidFenster",
                json!({ "vorschlaege": vorschlaege, "hinweis": hinweis }),
            )
            .await
        {
            tracing::warn!("Raid-Fenster in OBS: {e}");
        }
    }

    /// Stream nach `nachlauf` Sekunden beenden, wenn die Phase bis dahin gleich bleibt.
    fn beenden_planen(self: &Arc<Self>, warum: &str, nachlauf: u64) {
        let lauf = self.ende_setzen(
            "beendet",
            None,
            &format!("{warum} – Stream endet in {nachlauf} s"),
        );
        tracing::info!("Stream-Ende: {warum}, beende in {nachlauf} s");
        let me = self.clone();
        self.core.spawn_task(async move {
            tokio::time::sleep(Duration::from_secs(nachlauf)).await;
            if me.ende.zustand.lock().lauf != lauf {
                return;
            }
            me.stream_beenden().await;
        });
    }

    async fn stream_beenden(&self) {
        if matches!(self.zustand.lock().eingang.as_str(), "live" | "test")
            && let Err(e) = self.plugin("stop", json!({})).await
        {
            tracing::warn!("Stream-Ende: Multistream stoppen: {e}");
        }
        if let Ok(s) = self.obs("GetStreamStatus", json!({})).await
            && s["outputActive"].as_bool() == Some(true)
            && let Err(e) = self.obs("StopStream", json!({})).await
        {
            tracing::warn!("Stream-Ende: OBS-Stream stoppen: {e}");
        }
        tracing::info!("Stream-Ende: Stream beendet");
        self.ende_setzen("keiner", Some(""), "Stream beendet");
    }

    /// Vom Abspann-Overlay: Rolltext ist durch (WebSocket „CreditsFertig“)
    pub async fn abspann_fertig(self: &Arc<Self>) {
        let c = self.ende_cfg().await;
        let phase = self.ende.zustand.lock().phase.clone();
        // „nach dem Raid“ ohne Raid (oder Raid abgelehnt): dann eben nach dem Abspann
        let ohne_raid = c.beenden == "raid" && phase == "abspann";
        if phase == "abspann" && (c.beenden == "abspann" || ohne_raid) {
            self.beenden_planen("Abspann ist durch", c.nachlauf);
        }
    }

    pub(crate) async fn ende_laufen(self: Arc<Self>) {
        let mut rx = self.core.bus.subscribe();
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            match (ev.source.as_str(), ev.kind.as_str()) {
                ("Obs", "SceneChanged") => {
                    let szene = ev
                        .args
                        .get("sceneName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let c = self.ende_cfg().await;
                    if c.szene.is_empty() || (!c.raid_fenster && c.beenden == "nie") {
                        continue;
                    }
                    if szene.trim().to_lowercase() == c.szene {
                        self.abspann_beginnt(&c).await;
                    } else if self.ende.zustand.lock().phase != "keiner" {
                        // Abspann-Szene verlassen: geplantes Beenden verfällt, Raid läuft aber weiter
                        let raid = self.ende.zustand.lock().phase == "raid";
                        if !raid {
                            self.ende_setzen("keiner", None, "");
                        }
                    }
                }
                ("Obs", "Event") => {
                    if ev.args.get("vendorName").and_then(|v| v.as_str()) != Some("streambot") {
                        continue;
                    }
                    let d = ev.args.get("eventData").cloned().unwrap_or_default();
                    match d["art"].as_str().unwrap_or("") {
                        "raid" => {
                            let ziel = d["ziel"]
                                .as_str()
                                .unwrap_or("")
                                .trim()
                                .trim_start_matches('@')
                                .to_lowercase();
                            if ziel.is_empty() {
                                continue;
                            }
                            if self.ende.zustand.lock().phase == "test" {
                                tracing::info!("Raid-Fenster-Test: {ziel} gewählt, kein Raid");
                                self.ende_setzen("keiner", Some(""), "");
                                continue;
                            }
                            match self
                                .core
                                .call_op("twitch.raid", json!({ "user": ziel }))
                                .await
                            {
                                Ok(_) => {
                                    tracing::info!("Raid zu {ziel} gestartet");
                                    self.ende_setzen("raid", Some(&ziel), "Raid-Countdown läuft bei Twitch (bis 90 s). Mit „Jetzt raiden“ auf Twitch geht es sofort.");
                                }
                                Err(e) => {
                                    tracing::warn!("Raid zu {ziel}: {e}");
                                    self.ende_setzen(
                                        "abspann",
                                        Some(&ziel),
                                        &format!("Raid fehlgeschlagen: {e}"),
                                    );
                                }
                            }
                        }
                        "keinRaid" | "raidAbbrechen"
                            if self.ende.zustand.lock().phase == "test" =>
                        {
                            self.ende_setzen("keiner", Some(""), "");
                        }
                        "keinRaid" => {
                            self.ende_setzen("abspann", Some(""), "Kein Raid");
                        }
                        "raidAbbrechen" => {
                            let _ = self.core.call_op("twitch.cancelRaid", json!({})).await;
                            self.ende_setzen("abspann", Some(""), "Raid abgebrochen");
                        }
                        _ => {}
                    }
                }
                ("Twitch", "RaidSent") => {
                    let c = self.ende_cfg().await;
                    let ziel = ev
                        .args
                        .get("toUserName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if c.beenden == "raid" {
                        self.beenden_planen(&format!("Raid zu {ziel} ist raus"), c.nachlauf);
                    } else {
                        self.ende_setzen(
                            "keiner",
                            Some(&ziel),
                            &format!("Raid zu {ziel} ist raus"),
                        );
                    }
                }
                _ => {}
            }
        }
    }
}
