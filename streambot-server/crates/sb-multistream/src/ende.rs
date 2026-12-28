//! Stream-Ende mit dem Abspann: beim Wechsel in die Abspann-Szene ein Raid-Fenster im
//! OBS-Plugin öffnen und den Stream nach dem Raid oder nach dem Abspann beenden.
//! Einstellungen stehen im Abspann-Overlay (abspann-overlay/einstellungen.json):
//! `szene`, `raidFenster` (bool), `beenden` ("nie" | "raid" | "abspann"), `nachlauf` (Sekunden),
//! `mikroStumm` (bool), `mikro` (Name der Audioquelle, leer = alle Mikrofone).

use super::Multistream;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const EINSTELLUNGEN: &str = "abspann-overlay/einstellungen.json";
const SEITE: &str = "abspann-overlay/abspann.html";
/// So lange zählt Twitch nach dem Raid-Start herunter (Sekunden)
const RAID_COUNTDOWN: u64 = 90;
const BEKANNTE: &str = "shoutout-overlay/bekannte.json";
/// Gemerkt, welche Mikrofone der Abspann stummgeschaltet hat. Bleibt über einen Neustart
/// erhalten, sonst wäre das Mikrofon im nächsten Stream unbemerkt stumm.
const STUMM: &str = "ende.mikroStumm";
/// Quellenarten in OBS, die ein Mikrofon aufnehmen (Windows, macOS, Linux)
const MIKRO_ARTEN: [&str; 5] = [
    "wasapi_input_capture",
    "coreaudio_input_capture",
    "pulse_input_capture",
    "alsa_input_capture",
    "asio_input_capture",
];

#[derive(Default, Clone)]
pub(crate) struct EndeZustand {
    /// keiner | abspann | raid (Raid läuft, Countdown bei Twitch) | beendet
    pub phase: String,
    pub raid_ziel: String,
    pub meldung: String,
    /// eigener Twitch-Kanal: damit öffnet das Plugin den Chat mit „Jetzt raiden“
    pub kanal: String,
    /// seit wann der Raid läuft (für den Countdown im Dock und im Raid-Fenster)
    raid_seit: Option<std::time::Instant>,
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
        // Twitch startet einen per API begonnenen Raid nach höchstens 90 s von selbst
        let rest = z
            .raid_seit
            .filter(|_| z.phase == "raid")
            .map(|t| RAID_COUNTDOWN.saturating_sub(t.elapsed().as_secs()));
        json!({ "phase": z.phase, "raidZiel": z.raid_ziel, "meldung": z.meldung,
                "kanal": z.kanal, "raidRest": rest })
    }
}

struct Cfg {
    szene: String,
    raid_fenster: bool,
    beenden: String,
    nachlauf: u64,
    mikro_stumm: bool,
    mikro: String,
}

impl Multistream {
    async fn ende_cfg(&self) -> Cfg {
        // Abspann-Overlay entfernt, Einstellungen behalten: dann auch den Stream nicht mehr beenden
        let da = matches!(self.core.path_exists(SEITE).await, Ok((true, _)));
        let v: Value = self
            .core
            .read_text(EINSTELLUNGEN)
            .await
            .ok()
            .flatten()
            .filter(|_| da)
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
            mikro_stumm: v["mikroStumm"].as_bool().unwrap_or(false),
            mikro: v["mikro"].as_str().unwrap_or("").to_string(),
        }
    }

    fn ende_setzen(&self, phase: &str, ziel: Option<&str>, meldung: &str) -> u64 {
        let mut z = self.ende.zustand.lock();
        if phase == "raid" && z.phase != "raid" {
            z.raid_seit = Some(std::time::Instant::now());
        } else if phase != "raid" {
            z.raid_seit = None;
        }
        z.phase = phase.into();
        if let Some(t) = ziel {
            z.raid_ziel = t.into();
        }
        z.meldung = meldung.into();
        z.lauf += 1;
        z.lauf
    }

    /// Namen aller Mikrofone in OBS: die festen aus Einstellungen → Audio und eigene Quellen.
    pub(crate) async fn mikrofone(&self) -> anyhow::Result<Vec<String>> {
        let fest = self.obs("GetSpecialInputs", json!({})).await?;
        let mut namen: Vec<String> = ["mic1", "mic2", "mic3", "mic4"]
            .iter()
            .filter_map(|k| fest[*k].as_str())
            .map(String::from)
            .collect();
        let quellen = self.obs("GetInputList", json!({})).await?;
        for q in quellen["inputs"].as_array().into_iter().flatten() {
            let art = q["unversionedInputKind"].as_str().unwrap_or("");
            if let Some(n) = q["inputName"].as_str()
                && MIKRO_ARTEN.contains(&art)
                && !namen.iter().any(|x| x == n)
            {
                namen.push(n.to_string());
            }
        }
        Ok(namen)
    }

    /// Mikrofon stummschalten. Gemerkt wird nur, was vorher an war.
    async fn mikro_stummschalten(&self, mikro: &str) -> anyhow::Result<()> {
        let namen = if mikro.is_empty() {
            self.mikrofone().await?
        } else {
            vec![mikro.to_string()]
        };
        if namen.is_empty() {
            tracing::warn!("Abspann: kein Mikrofon in OBS gefunden");
        }
        let mut gemerkt: Vec<String> = self.core.store.setting(STUMM).unwrap_or_default();
        for n in namen {
            let ergebnis = async {
                let v = self.obs("GetInputMute", json!({ "inputName": n })).await?;
                if v["inputMuted"].as_bool() == Some(true) {
                    return Ok(());
                }
                // erst merken, dann stummschalten
                if !gemerkt.contains(&n) {
                    gemerkt.push(n.clone());
                    self.core.store.set_setting(STUMM, &gemerkt)?;
                }
                self.obs(
                    "SetInputMute",
                    json!({ "inputName": n, "inputMuted": true }),
                )
                .await?;
                tracing::info!("Abspann: „{n}“ stummgeschaltet");
                anyhow::Ok(())
            }
            .await;
            if let Err(e) = ergebnis {
                tracing::warn!("Abspann: „{n}“ stummschalten: {e}");
            }
        }
        Ok(())
    }

    /// Abspann-Szene verlassen: Mikrofone, die der Abspann stummgeschaltet hat, wieder an.
    async fn mikro_zurueck(&self) {
        let gemerkt: Vec<String> = self.core.store.setting(STUMM).unwrap_or_default();
        if gemerkt.is_empty() {
            return;
        }
        // Ist OBS gar nicht erreichbar, bleibt alles gemerkt bis zur nächsten Verbindung
        if self.obs("GetVersion", json!({})).await.is_err() {
            return;
        }
        for n in &gemerkt {
            match self
                .obs(
                    "SetInputMute",
                    json!({ "inputName": n, "inputMuted": false }),
                )
                .await
            {
                Ok(_) => tracing::info!("Abspann vorbei: „{n}“ wieder an"),
                Err(e) => tracing::warn!("Abspann vorbei: „{n}“ wieder anschalten: {e}"),
            }
        }
        if let Err(e) = self.core.store.delete_setting(STUMM) {
            tracing::warn!("Abspann: {e}");
        }
    }

    /// Eigenen Twitch-Kanal für „Sofort raiden“ nachsehen (leer, wenn Twitch nicht verbunden ist).
    async fn kanal_merken(&self) -> String {
        let kanal = match self.core.call_op("twitch.status", json!({})).await {
            Ok(st) => st["broadcaster"]["login"]
                .as_str()
                .unwrap_or("")
                .to_lowercase(),
            Err(_) => String::new(),
        };
        self.ende.zustand.lock().kanal = kanal.clone();
        kanal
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
        let kanal = self.kanal_merken().await;
        self.plugin(
            "raidFenster",
            json!({ "vorschlaege": vorschlaege, "hinweis": hinweis, "kanal": kanal, "test": true }),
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
        // Vorschläge höchstens 5 s abwarten, damit das Fenster nicht auf Twitch wartet
        let vorschlaege = tokio::time::timeout(Duration::from_secs(5), self.raid_vorschlaege())
            .await
            .unwrap_or_else(|_| {
                tracing::warn!("Raid-Vorschläge: Twitch antwortet nicht, Fenster ohne Vorschläge");
                json!([])
            });
        let n = vorschlaege.as_array().map_or(0, |l| l.len());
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
        let kanal = self.kanal_merken().await;
        match self
            .plugin(
                "raidFenster",
                json!({ "vorschlaege": vorschlaege, "hinweis": hinweis, "kanal": kanal }),
            )
            .await
        {
            Ok(_) => tracing::info!(
                "Raid-Fenster in OBS geöffnet ({n} Vorschläge, Kanal für „Sofort raiden“: {})",
                if kanal.is_empty() {
                    "–"
                } else {
                    kanal.as_str()
                }
            ),
            Err(e) => tracing::warn!("Raid-Fenster in OBS: {e}"),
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
        let vom_plugin = {
            let s = self.zustand.lock();
            matches!(s.eingang.as_str(), "live" | "test") && s.quelle != "rtmp"
        };
        if vom_plugin && let Err(e) = self.plugin("stop", json!({})).await {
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
                    if !c.szene.is_empty() && szene.trim().to_lowercase() == c.szene {
                        if c.mikro_stumm
                            && let Err(e) = self.mikro_stummschalten(&c.mikro).await
                        {
                            tracing::warn!("Abspann: Mikrofon stummschalten: {e}");
                        }
                    } else {
                        self.mikro_zurueck().await;
                    }
                    if c.szene.is_empty() || (!c.raid_fenster && c.beenden == "nie") {
                        continue;
                    }
                    if szene.trim().to_lowercase() == c.szene {
                        // eigene Aufgabe: Twitch- und OBS-Anfragen halten die Ereignisse nicht auf
                        let me = self.clone();
                        self.core
                            .spawn_task(async move { me.abspann_beginnt(&c).await });
                    } else if c.raid_fenster
                        && self.ende.zustand.lock().phase == "keiner"
                        && szene.to_lowercase().contains("abspann")
                    {
                        // häufiger Grund, warum kein Fenster kommt: Name weicht ab
                        tracing::info!(
                            "Szene „{szene}“ ist nicht die eingestellte Abspann-Szene „{}“",
                            c.szene
                        );
                    } else if self.ende.zustand.lock().phase != "keiner" {
                        // Abspann-Szene verlassen: geplantes Beenden verfällt, Raid läuft aber weiter
                        let raid = self.ende.zustand.lock().phase == "raid";
                        if !raid {
                            self.ende_setzen("keiner", None, "");
                        }
                    }
                }
                // OBS oder Server neu gestartet und nicht mehr im Abspann: Mikrofon wieder an
                ("Obs", "Connected") => {
                    let c = self.ende_cfg().await;
                    if let Ok(r) = self.obs("GetCurrentProgramScene", json!({})).await
                        && let Some(s) = r["currentProgramSceneName"].as_str()
                        && s.trim().to_lowercase() != c.szene
                    {
                        self.mikro_zurueck().await;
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

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Config, Core, CoreRef, Event, Store, args};
    use std::collections::BTreeMap;

    type Quellen = Arc<Mutex<BTreeMap<String, bool>>>;
    type Anfragen = Arc<Mutex<Vec<Value>>>;

    /// OBS und Twitch als Nachbau: Mikrofone mit Stummschaltung, Anfragen an das Plugin
    async fn nachbau(einst: Value) -> (CoreRef, Quellen, Anfragen, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("ende-{}", uuid::Uuid::new_v4()));
        let mut conf = Config::from_env();
        conf.files_dir = dir.clone();
        let core = Core::new(conf, Store::in_memory().unwrap());
        core.write_bytes(EINSTELLUNGEN, einst.to_string().as_bytes(), false)
            .await
            .unwrap();
        core.write_bytes(SEITE, b"", false).await.unwrap();
        let quellen: Quellen = Arc::new(Mutex::new(BTreeMap::from([
            ("Mikrofon/AUX".into(), false),
            ("Headset".into(), false),
            ("Gast".into(), true),
            ("Spielton".into(), false),
        ])));
        let anfragen: Anfragen = Default::default();
        let (q, a) = (quellen.clone(), anfragen.clone());
        core.register_op("obs.request", "", move |_, v| {
            let d = v["requestData"].clone();
            let name = d["inputName"].as_str().unwrap_or("").to_string();
            let antwort = match v["requestType"].as_str().unwrap_or("") {
                "GetSpecialInputs" => json!({ "mic1": "Mikrofon/AUX", "mic2": null }),
                "GetInputList" => json!({ "inputs": [
                    { "inputName": "Mikrofon/AUX", "unversionedInputKind": "wasapi_input_capture" },
                    { "inputName": "Headset", "unversionedInputKind": "wasapi_input_capture" },
                    { "inputName": "Gast", "unversionedInputKind": "wasapi_input_capture" },
                    { "inputName": "Spielton", "unversionedInputKind": "wasapi_output_capture" },
                ] }),
                "GetInputMute" => json!({ "inputMuted": q.lock()[&name] }),
                "SetInputMute" => {
                    q.lock().insert(name, d["inputMuted"].as_bool().unwrap());
                    json!({})
                }
                "GetCurrentProgramScene" => json!({ "currentProgramSceneName": "Start" }),
                "CallVendorRequest" => {
                    if d["requestType"] == "raidFenster" {
                        a.lock().push(d["requestData"].clone());
                    }
                    json!({ "responseData": {} })
                }
                _ => json!({}),
            };
            async move { Ok(antwort) }
        });
        core.register_op("twitch.status", "", |_, _| async {
            Ok(json!({ "broadcaster": { "login": "Areadox" } }))
        });
        core.register_op("twitch.liveStreams", "", |_, _| async { Ok(json!([])) });
        crate::start(&core);
        tokio::time::sleep(Duration::from_millis(50)).await;
        (core, quellen, anfragen, dir)
    }

    async fn ereignis(core: &CoreRef, art: &str, szene: &str) {
        core.bus
            .publish(Event::new("Obs", art, args! { "sceneName" => szene }));
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    fn stumm(q: &Quellen) -> Vec<String> {
        q.lock()
            .iter()
            .filter(|(_, s)| **s)
            .map(|(n, _)| n.clone())
            .collect()
    }

    #[tokio::test]
    async fn mikrofone_im_abspann_stumm() {
        let (core, q, fenster, dir) =
            nachbau(json!({ "szene": "Abspann", "mikroStumm": true })).await;
        ereignis(&core, "SceneChanged", "Abspann").await;
        assert_eq!(stumm(&q), ["Gast", "Headset", "Mikrofon/AUX"]);
        // zweimal dieselbe Szene ändert nichts am Gemerkten
        ereignis(&core, "SceneChanged", "Abspann").await;
        ereignis(&core, "SceneChanged", "Spiel").await;
        assert_eq!(stumm(&q), ["Gast"], "war vorher schon stumm");
        assert!(fenster.lock().is_empty());

        // OBS neu gestartet, inzwischen andere Szene
        ereignis(&core, "SceneChanged", "Abspann").await;
        ereignis(&core, "Connected", "").await;
        assert_eq!(stumm(&q), ["Gast"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn nur_das_gewaehlte_mikrofon_und_raid_fenster_mit_kanal() {
        let (core, q, fenster, dir) = nachbau(
            json!({ "szene": "Abspann", "mikroStumm": true, "mikro": "Headset", "raidFenster": true }),
        )
        .await;
        ereignis(&core, "SceneChanged", "Abspann").await;
        assert_eq!(stumm(&q), ["Gast", "Headset"]);
        assert_eq!(fenster.lock().len(), 1);
        assert_eq!(fenster.lock()[0]["kanal"], "areadox");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn ohne_haken_bleibt_das_mikrofon_an() {
        let (core, q, _, dir) = nachbau(json!({ "szene": "Abspann" })).await;
        ereignis(&core, "SceneChanged", "Abspann").await;
        assert_eq!(stumm(&q), ["Gast"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
