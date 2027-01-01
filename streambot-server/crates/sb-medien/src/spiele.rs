//! Das laufende Spiel und sein Fenster in OBS.
//!
//! Läuft ein Spiel, stellt der Server die ausgewählten Aufnahmequellen in OBS auf dessen Fenster
//! um. Steam nennt nur den Namen; das Fenster dazu sucht der Server in der Liste, die OBS selbst
//! zur Auswahl anbietet. Spiele, die es bei Steam nicht gibt, trägt der Streamer mit ihrem Programm
//! ein. Ist so ein Fenster offen, gilt das Spiel als gestartet, mit denselben Ereignissen.
//!
//! Die Fensterliste (`window`) gibt es nur in OBS unter Windows.

use crate::p;
use crate::steam::Steam;
use anyhow::{Result, bail};
use parking_lot::Mutex;
use sb_core::CoreRef;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

const KEY: &str = "spieleFenster";
const TAKT: Duration = Duration::from_secs(5);
/// So oft wird nach dem Fenster gesucht (5 Minuten), manche Spiele starten langsam
const VERSUCHE: u32 = 60;
/// Quellen mit Fensterliste. Die ersten beiden kennen auch minimierte Fenster.
const ARTEN: &[&str] = &[
    "game_capture",
    "wasapi_process_output_capture",
    "window_capture",
];
/// In deren Fenstertitel steht oft der Name eines Spiels, das Spiel sind sie nie
const NIE: &[&str] = &[
    "steam",
    "steamwebhelper",
    "explorer",
    "chrome",
    "firefox",
    "msedge",
    "opera",
    "brave",
    "vivaldi",
    "discord",
    "obs64",
    "obs32",
    "spotify",
    "vlc",
    "notepad",
    "code",
    "epicgameslauncher",
];

/// Ein Spiel, dessen Programm der Streamer selbst angegeben hat
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Eintrag {
    spiel: String,
    exe: String,
    /// muss im Fenstertitel stehen; leer = egal
    titel: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Einstellung {
    an: bool,
    quellen: Vec<String>,
    spiele: Vec<Eintrag>,
}

#[derive(Debug, Clone, PartialEq)]
struct Fenster {
    /// so, wie OBS es in den Einstellungen der Quelle speichert
    wert: String,
    titel: String,
    exe: String,
}

#[derive(Default)]
struct Suche {
    spiel: String,
    versuche: u32,
    /// Diese Quellen sind umgestellt. Ab da gehören sie wieder dem Streamer.
    fertig: HashSet<String>,
    zu_ende: bool,
}

pub struct Spiele {
    core: CoreRef,
    steam: Arc<Steam>,
    suche: Mutex<Suche>,
    letzte: Mutex<Option<Value>>,
    /// nur ein Durchlauf gleichzeitig
    laeuft: tokio::sync::Mutex<()>,
}

/// „Titel:Klasse:Programm“, Doppelpunkte und Rauten darin sind ersetzt
fn fenster_lesen(wert: &str) -> Option<Fenster> {
    let teile: Vec<String> = wert
        .split(':')
        .map(|t| t.replace("#3A", ":").replace("#22", "#"))
        .collect();
    let [titel, _, exe] = teile.as_slice() else {
        return None;
    };
    (!exe.is_empty()).then(|| Fenster {
        wert: wert.into(),
        titel: titel.clone(),
        exe: exe.clone(),
    })
}

fn woerter(s: &str) -> Vec<String> {
    s.to_lowercase()
        .replace(['\'', '’', '™', '®', '©'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// `lang` fängt mit `kurz` an und ist kein anderer Teil der Reihe („Portal“ und „Portal 2“)
fn faengt_an(lang: &[String], kurz: &[String]) -> bool {
    !kurz.is_empty()
        && lang.starts_with(kurz)
        && lang.get(kurz.len()).is_none_or(|w| {
            !w.chars().all(|c| c.is_ascii_digit())
                && !["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"].contains(&w.as_str())
        })
}

/// Programmname ohne die Anhängsel der Spiele-Engines („Hades-Win64-Shipping.exe“)
fn programm(exe: &str) -> String {
    let exe = exe.to_lowercase();
    let mut w = woerter(exe.strip_suffix(".exe").unwrap_or(&exe));
    while w.len() > 1
        && w.last().is_some_and(|l| {
            [
                "win64", "win32", "wingdk", "shipping", "x64", "x86", "dx11", "dx12", "vulkan",
            ]
            .contains(&l.as_str())
        })
    {
        w.pop();
    }
    w.concat()
}

/// Wie gut das Fenster zum Spiel passt, 0 = gar nicht
fn passt(spiel: &str, f: &Fenster) -> u8 {
    let exe = programm(&f.exe);
    if NIE.contains(&exe.as_str()) || exe.contains("launcher") {
        return 0;
    }
    let s = woerter(spiel);
    let mut t = woerter(&f.titel);
    if s != t {
        // „(165 FPS)“ und Ähnliches
        t = woerter(f.titel.split(['(', '[']).next().unwrap_or(""));
    }
    if s.is_empty() {
        0
    } else if s == t {
        4
    } else if exe == s.concat() {
        3
    } else if faengt_an(&t, &s) {
        2
    } else if t.len() > 1 && faengt_an(&s, &t) {
        1
    } else {
        0
    }
}

impl Eintrag {
    fn trifft(&self, f: &Fenster) -> bool {
        self.exe.eq_ignore_ascii_case(&f.exe)
            && f.titel.to_lowercase().contains(&self.titel.to_lowercase())
    }
}

/// Fenster des Spiels. Hat der Streamer das Programm selbst angegeben, zählt nur das.
fn finden<'a>(e: &Einstellung, spiel: &str, fenster: &'a [Fenster]) -> Option<&'a Fenster> {
    let name = woerter(spiel);
    let eigene: Vec<&Eintrag> = e
        .spiele
        .iter()
        .filter(|x| woerter(&x.spiel) == name)
        .collect();
    if !eigene.is_empty() {
        return fenster.iter().find(|f| eigene.iter().any(|x| x.trifft(f)));
    }
    // bei Gleichstand das erste, OBS listet das vorderste Fenster zuerst
    fenster
        .iter()
        .rev()
        .max_by_key(|f| passt(spiel, f))
        .filter(|f| passt(spiel, f) > 0)
}

impl Spiele {
    fn einstellung(&self) -> Einstellung {
        self.core.store.setting(KEY).unwrap_or_default()
    }

    async fn obs(&self, typ: &str, daten: Value) -> Result<Value> {
        self.core
            .call_op(
                "obs.request",
                json!({ "requestType": typ, "requestData": daten }),
            )
            .await
    }

    /// Aufnahmequellen mit Fensterliste: (Name, Art)
    async fn quellen(&self) -> Result<Vec<(String, String)>> {
        let v = self.obs("GetInputList", json!({})).await?;
        Ok(v["inputs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| {
                let art = match i["unversionedInputKind"].as_str() {
                    Some(a) => a.to_string(),
                    None => p(i, "inputKind"),
                };
                (p(i, "inputName"), art)
            })
            .filter(|(_, art)| ARTEN.contains(&art.as_str()))
            .collect())
    }

    /// Offene Fenster, wie OBS sie für diese Quelle anbietet
    async fn fenster(&self, quelle: &str) -> Result<Vec<Fenster>> {
        let v = self
            .obs(
                "GetInputPropertiesListPropertyItems",
                json!({ "inputName": quelle, "propertyName": "window" }),
            )
            .await?;
        Ok(v["propertyItems"]
            .as_array()
            .into_iter()
            .flatten()
            // abgeschaltet = eingestellt, aber gerade nicht offen
            .filter(|i| i["itemEnabled"] != json!(false))
            .filter_map(|i| fenster_lesen(i["itemValue"].as_str()?))
            .collect())
    }

    async fn alle_fenster(&self, quellen: &[(String, String)]) -> Result<Vec<Fenster>> {
        for art in ARTEN {
            if let Some((name, _)) = quellen.iter().find(|(_, a)| a == art) {
                return self.fenster(name).await;
            }
        }
        Ok(vec![])
    }

    /// Ist eines der selbst eingetragenen Spiele offen?
    async fn eigene_spiele(&self, e: &Einstellung) {
        let steam_spielt = self.steam.laufend().is_some_and(|(_, eigen)| !eigen);
        let mut offen = None;
        if !e.spiele.is_empty() && !steam_spielt {
            let fenster = match self.quellen().await {
                Ok(q) => self.alle_fenster(&q).await.unwrap_or_default(),
                Err(_) => vec![],
            };
            let laeuft = self.steam.laufend().map(|(n, _)| n);
            let mut da = e
                .spiele
                .iter()
                .filter(|s| fenster.iter().any(|f| s.trifft(f)))
                .map(|s| s.spiel.clone());
            // Sind zwei offen, bleibt es beim laufenden
            let erstes = da.next();
            offen = match laeuft {
                Some(l) if erstes.as_ref() != Some(&l) && da.any(|n| n == l) => Some(l),
                _ => erstes,
            };
        }
        self.steam.eigenes_setzen(offen);
    }

    async fn umstellen(&self, quelle: &str, art: &str, f: &Fenster) -> Result<()> {
        let v = self
            .obs("GetInputSettings", json!({ "inputName": quelle }))
            .await?;
        let jetzt = &v["inputSettings"];
        let spielaufnahme = art == "game_capture";
        if jetzt["window"] == json!(f.wert)
            && (!spielaufnahme || jetzt["capture_mode"] == json!("window"))
        {
            return Ok(()); // sonst setzt OBS die Aufnahme kurz aus
        }
        let mut neu = json!({ "window": f.wert });
        if spielaufnahme {
            neu["capture_mode"] = json!("window");
        }
        self.obs(
            "SetInputSettings",
            json!({ "inputName": quelle, "inputSettings": neu }),
        )
        .await?;
        tracing::info!("OBS-Quelle „{quelle}“ zeigt jetzt {}", f.exe);
        Ok(())
    }

    async fn quelle_umschalten(&self, e: &Einstellung) {
        let spiel = self.steam.laufend().map(|(n, _)| n).unwrap_or_default();
        {
            let mut s = self.suche.lock();
            if s.spiel != spiel {
                *s = Suche {
                    spiel: spiel.clone(),
                    ..Default::default()
                };
            }
            if spiel.is_empty() || s.zu_ende || !e.an || e.quellen.is_empty() {
                return;
            }
        }
        // Ohne OBS zählt es nicht als Versuch, es geht weiter, sobald OBS da ist
        let Ok(vorhanden) = self.quellen().await else {
            return;
        };
        let mut offen = false;
        let mut stand = vec![];
        for name in &e.quellen {
            let fertig = self.suche.lock().fertig.contains(name);
            let zustand = if fertig {
                "ok".to_string()
            } else if let Some((_, art)) = vorhanden.iter().find(|(n, _)| n == name) {
                let r = match self.fenster(name).await {
                    Ok(l) => match finden(e, &spiel, &l) {
                        Some(f) => self.umstellen(name, art, f).await.map(|_| true),
                        None => Ok(false),
                    },
                    Err(x) => Err(x),
                };
                match r {
                    Ok(true) => {
                        self.suche.lock().fertig.insert(name.clone());
                        "ok".into()
                    }
                    Ok(false) => {
                        offen = true;
                        String::new()
                    }
                    Err(x) => {
                        offen = true;
                        x.to_string()
                    }
                }
            } else {
                "gibt es in OBS nicht".into()
            };
            stand.push(json!({ "quelle": name, "stand": zustand }));
        }
        let sucht = {
            let mut s = self.suche.lock();
            s.versuche += 1;
            s.zu_ende = !offen || s.versuche >= VERSUCHE;
            !s.zu_ende
        };
        *self.letzte.lock() = Some(json!({ "spiel": spiel, "sucht": sucht, "quellen": stand }));
    }

    async fn durchlauf(&self) {
        let _nur_einer = self.laeuft.lock().await;
        let e = self.einstellung();
        self.eigene_spiele(&e).await;
        self.quelle_umschalten(&e).await;
    }

    fn json(&self) -> Value {
        let e = self.einstellung();
        json!({
            "an": e.an,
            "quellen": e.quellen,
            "spiele": e.spiele,
            "laeuft": self.steam.laufend().map(|(n, _)| n),
            "letzte": self.letzte.lock().clone(),
        })
    }

    async fn speichern(&self, v: &Value) -> Result<()> {
        let mut e = self.einstellung();
        if let Some(an) = v["an"].as_bool() {
            e.an = an;
        }
        if let Some(l) = v["quellen"].as_array() {
            e.quellen = l
                .iter()
                .filter_map(|s| s.as_str().map(String::from))
                .collect();
        }
        if v["spiele"].is_array() {
            let mut l: Vec<Eintrag> = serde_json::from_value(v["spiele"].clone())?;
            for s in &mut l {
                for t in [&mut s.spiel, &mut s.exe, &mut s.titel] {
                    *t = t.trim().to_string();
                }
                if woerter(&s.spiel).is_empty() || s.exe.is_empty() {
                    bail!("Jedes Spiel braucht einen Namen und ein Programm");
                }
            }
            e.spiele = l;
        }
        self.core.store.set_setting(KEY, &e)?;
        *self.suche.lock() = Suche::default(); // gilt sofort, auch für ein laufendes Spiel
        *self.letzte.lock() = None;
        Ok(())
    }
}

fn neu(core: &CoreRef, steam: Arc<Steam>) -> Arc<Spiele> {
    Arc::new(Spiele {
        core: core.clone(),
        steam,
        suche: Mutex::default(),
        letzte: Mutex::default(),
        laeuft: tokio::sync::Mutex::new(()),
    })
}

pub fn start(core: &CoreRef, steam: Arc<Steam>) {
    let me = neu(core, steam);
    let m = me.clone();
    core.spawn_task(async move {
        loop {
            tokio::time::sleep(TAKT).await;
            m.durchlauf().await;
        }
    });
    let m = me.clone();
    core.register_op(
        "spiele.einstellung",
        "Spiele-Quelle in OBS nach dem laufenden Spiel umschalten, dazu eigene Spiele ohne Steam. {an?, quellen? (Namen der OBS-Quellen), spiele? (Liste aus {spiel, exe, titel})}",
        move |_, v| {
            let m = m.clone();
            async move {
                if ["an", "quellen", "spiele"].iter().any(|k| !v[*k].is_null()) {
                    m.speichern(&v).await?;
                    m.durchlauf().await;
                }
                Ok(m.json())
            }
        },
    );
    core.register_op(
        "spiele.fenster",
        "Aufnahmequellen in OBS und die gerade offenen Fenster.",
        move |_, _| {
            let m = me.clone();
            async move {
                let q = m.quellen().await?;
                let f = m.alle_fenster(&q).await?;
                Ok(json!({
                    "quellen": q.iter().map(|(n, a)| json!({ "name": n, "art": a })).collect::<Vec<_>>(),
                    "fenster": f.iter().map(|f| json!({ "titel": f.titel, "exe": f.exe })).collect::<Vec<_>>(),
                }))
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Config, Core, Store};

    fn f(titel: &str, exe: &str) -> Fenster {
        fenster_lesen(&format!("{}:Klasse:{exe}", titel.replace(':', "#3A"))).unwrap()
    }

    #[test]
    fn fenster_aus_obs() {
        let w = fenster_lesen("The Witcher 3#3A Wild Hunt #221:W2ViewportClass:witcher3.exe");
        let w = w.unwrap();
        assert_eq!(w.titel, "The Witcher 3: Wild Hunt #1");
        assert_eq!(w.exe, "witcher3.exe");
        assert_eq!(fenster_lesen(""), None);
        assert_eq!(fenster_lesen("auto"), None);
    }

    #[test]
    fn fenster_zum_spiel() {
        let e = Einstellung::default();
        for (spiel, titel, exe, ja) in [
            ("ELDEN RING", "ELDEN RING™", "eldenring.exe", true),
            (
                "Baldur's Gate 3",
                "Baldur’s Gate 3 (165 FPS) (Vulkan)",
                "bg3.exe",
                true,
            ),
            (
                "The Witcher 3: Wild Hunt",
                "The Witcher 3",
                "witcher3.exe",
                true,
            ),
            ("Hades", "", "Hades-Win64-Shipping.exe", true),
            ("Portal", "Portal 2 - Direct3D 9", "portal2.exe", false),
            ("Portal 2", "Portal", "hl2.exe", false),
            (
                "ELDEN RING",
                "ELDEN RING Guide - YouTube",
                "chrome.exe",
                false,
            ),
            ("Portal 2", "Portal 2", "explorer.exe", false),
            ("Rust", "Rust Launcher", "RustLauncher.exe", false),
        ] {
            let l = [f("Editor", "foo.exe"), f(titel, exe)];
            assert_eq!(finden(&e, spiel, &l).is_some(), ja, "{spiel} / {titel}");
        }
        // das genaueste gewinnt, bei Gleichstand das erste
        let l = [
            f("Rust - Server", "a.exe"),
            f("Rust", "b.exe"),
            f("Rust", "c.exe"),
        ];
        assert_eq!(finden(&e, "Rust", &l).unwrap().exe, "b.exe");
    }

    /// OBS als Nachbau: offene Fenster, gesetzte Einstellungen, erreichbar
    #[derive(Default)]
    struct Obs {
        fenster: Vec<&'static str>,
        gesetzt: Vec<Value>,
        weg: bool,
    }

    fn nachbau() -> (CoreRef, Arc<Steam>, Arc<Spiele>, Arc<Mutex<Obs>>) {
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        let obs = Arc::new(Mutex::new(Obs::default()));
        let o = obs.clone();
        core.register_op("obs.request", "", move |_, v| {
            let mut o = o.lock();
            let d = &v["requestData"];
            let r = if o.weg {
                Err(anyhow::anyhow!("OBS ist nicht verbunden"))
            } else {
                Ok(match v["requestType"].as_str().unwrap() {
                    "GetInputList" => json!({ "inputs": [
                        { "inputName": "Spiel", "inputKind": "game_capture", "unversionedInputKind": "game_capture" },
                        { "inputName": "Ton", "inputKind": "wasapi_process_output_capture" },
                        { "inputName": "Kamera", "inputKind": "dshow_input" },
                    ] }),
                    "GetInputPropertiesListPropertyItems" => {
                        let mut l = vec![
                            json!({ "itemName": "", "itemEnabled": true, "itemValue": "" }),
                            json!({ "itemName": "alt", "itemEnabled": false, "itemValue": "Portal 2:K:portal2.exe" }),
                        ];
                        l.extend(
                            o.fenster
                                .iter()
                                .map(|w| json!({ "itemEnabled": true, "itemValue": w })),
                        );
                        json!({ "propertyItems": l })
                    }
                    "GetInputSettings" => json!({ "inputSettings": o
                        .gesetzt
                        .iter()
                        .rev()
                        .find(|s| s["inputName"] == d["inputName"])
                        .map(|s| s["inputSettings"].clone())
                        .unwrap_or(json!({})) }),
                    "SetInputSettings" => {
                        o.gesetzt.push(d.clone());
                        Value::Null
                    }
                    x => panic!("{x}"),
                })
            };
            async move { r }
        });
        let steam = crate::steam::neu(&core);
        let s = neu(&core, steam.clone());
        (core, steam, s, obs)
    }

    #[tokio::test]
    async fn quelle_folgt_dem_spiel() {
        let (_core, steam, s, obs) = nachbau();
        s.speichern(&json!({ "an": true, "quellen": ["Spiel", "Ton", "Fehlt"] }))
            .await
            .unwrap();
        steam.test_spiel(Some("Portal 2"));

        // Das alte Fenster steht noch in der Liste, offen ist es nicht
        s.durchlauf().await;
        assert!(obs.lock().gesetzt.is_empty());
        assert_eq!(s.json()["letzte"]["sucht"], true);

        // OBS ist kurz weg, das Fenster kommt später
        obs.lock().weg = true;
        s.durchlauf().await;
        obs.lock().weg = false;
        obs.lock().fenster = vec!["Editor:K:foo.exe", "PORTAL 2:K:portal2.exe"];
        s.durchlauf().await;
        assert_eq!(
            obs.lock().gesetzt,
            [
                json!({ "inputName": "Spiel", "inputSettings": { "window": "PORTAL 2:K:portal2.exe", "capture_mode": "window" } }),
                json!({ "inputName": "Ton", "inputSettings": { "window": "PORTAL 2:K:portal2.exe" } }),
            ]
        );
        let l = s.json()["letzte"].clone();
        assert_eq!(l["sucht"], false);
        assert_eq!(l["quellen"][2]["stand"], "gibt es in OBS nicht");

        // danach von Hand geändert: bleibt so
        obs.lock()
            .gesetzt
            .push(json!({ "inputName": "Spiel", "inputSettings": { "window": "x" } }));
        s.durchlauf().await;
        assert_eq!(obs.lock().gesetzt.len(), 3);

        // nächstes Spiel
        obs.lock().fenster = vec!["Hades:K:Hades.exe"];
        steam.test_spiel(Some("Hades"));
        s.durchlauf().await;
        assert_eq!(obs.lock().gesetzt.len(), 5);

        // ausgeschaltet
        s.speichern(&json!({ "an": false })).await.unwrap();
        steam.test_spiel(Some("Portal 2"));
        s.durchlauf().await;
        assert_eq!(obs.lock().gesetzt.len(), 5);
    }

    #[tokio::test]
    async fn spiel_ohne_steam() {
        let (core, steam, s, obs) = nachbau();
        let mut rx = core.bus.subscribe();
        let mut ereignisse = || {
            let mut l = vec![];
            while let Ok(e) = rx.try_recv() {
                if e.source == "Steam" {
                    l.push(format!("{} {}", e.kind, e.args["game"].as_str().unwrap()));
                }
            }
            l
        };
        assert!(
            s.speichern(&json!({ "spiele": [{ "spiel": "Fortnite" }] }))
                .await
                .is_err()
        );
        s.speichern(&json!({ "an": true, "quellen": ["Spiel"], "spiele": [
            { "spiel": "Minecraft", "exe": "javaw.exe", "titel": "minecraft" },
            { "spiel": "Fortnite", "exe": "FortniteClient-Win64-Shipping.exe" } ] }))
            .await
            .unwrap();
        let runde = async || {
            s.durchlauf().await;
            steam.abfragen().await;
            s.durchlauf().await;
        };
        obs.lock().fenster = vec!["Werkzeug:K:javaw.exe"];
        runde().await;
        assert!(ereignisse().is_empty());

        obs.lock().fenster.push("Minecraft 1.21:K:javaw.exe");
        runde().await;
        assert_eq!(ereignisse(), ["GameStarted Minecraft"]);
        assert_eq!(
            obs.lock().gesetzt.last().unwrap()["inputSettings"]["window"],
            "Minecraft 1.21:K:javaw.exe"
        );

        // Wechsel
        obs.lock().fenster = vec!["Fortnite  :U:fortniteclient-win64-shipping.exe"];
        runde().await;
        assert_eq!(
            ereignisse(),
            ["GameStopped Minecraft", "GameStarted Fortnite"]
        );

        // zu: erst beim zweiten Mal beendet
        obs.lock().fenster.clear();
        runde().await;
        assert!(ereignisse().is_empty());
        runde().await;
        assert_eq!(ereignisse(), ["GameStopped Fortnite"]);
        assert!(steam.laufend().is_none());
    }
}
