//! Das laufende Spiel und seine Quelle in OBS.
//!
//! Der Streamer ordnet jedem Spiel eine oder mehrere Quellen zu. Startet das Spiel, blendet der
//! Server sie ein und die Quellen der anderen zugeordneten Spiele aus. Mehr ändert er an OBS nicht.
//!
//! Spiele, die es bei Steam nicht gibt, trägt der Streamer mit ihrem Programm ein. Ist so ein
//! Fenster offen, gilt das Spiel als gestartet, mit denselben Ereignissen. Die offenen Fenster
//! kommen aus der Liste, die OBS bei Aufnahmequellen anbietet (`window`, nur unter Windows).

use crate::p;
use crate::steam::Steam;
use anyhow::{Result, bail};
use parking_lot::Mutex;
use sb_core::CoreRef;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

const KEY: &str = "spieleFenster";
const TAKT: Duration = Duration::from_secs(5);
/// Quellen mit Fensterliste. Die ersten beiden kennen auch minimierte Fenster.
const ARTEN: &[&str] = &[
    "game_capture",
    "wasapi_process_output_capture",
    "window_capture",
];
/// Ein Spiel und was dazugehört. Dasselbe Spiel darf mehrmals vorkommen, etwa mit Bild und Ton.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Eintrag {
    spiel: String,
    /// Quelle in OBS; leer = keine
    quelle: String,
    /// nur für Spiele ohne Steam: daran wird es erkannt
    exe: String,
    /// muss im Fenstertitel stehen; leer = egal
    titel: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Einstellung {
    an: bool,
    spiele: Vec<Eintrag>,
}

#[derive(Debug, Clone, PartialEq)]
struct Fenster {
    titel: String,
    exe: String,
}

/// Eine Quelle an einer Stelle in OBS
struct Stelle {
    /// Szene oder Gruppe, in der sie liegt
    ort: String,
    id: Value,
    quelle: String,
    sichtbar: bool,
}

pub struct Spiele {
    core: CoreRef,
    steam: Arc<Steam>,
    /// Für dieses Spiel sind die Quellen schon umgeschaltet. Ab da gehören sie dem Streamer.
    erledigt: Mutex<String>,
    letzte: Mutex<Option<Value>>,
    /// So oft hintereinander war kein eingetragenes Spiel offen
    weg: Mutex<u32>,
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
        titel: titel.clone(),
        exe: exe.clone(),
    })
}

/// Derselbe Name, egal wie er geschrieben ist
pub(crate) fn gleich(a: &str, b: &str) -> bool {
    woerter(a) == woerter(b)
}

fn woerter(s: &str) -> Vec<String> {
    s.to_lowercase()
        .replace(['\'', '’', '™', '®', '©'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

impl Eintrag {
    fn trifft(&self, f: &Fenster) -> bool {
        !self.exe.is_empty()
            && self.exe.eq_ignore_ascii_case(&f.exe)
            && f.titel.to_lowercase().contains(&self.titel.to_lowercase())
    }
}

/// Quellen, die zum Spiel gehören, und die der anderen Spiele
fn aufteilen<'a>(e: &'a Einstellung, spiel: &str) -> (Vec<&'a str>, Vec<&'a str>) {
    let name = woerter(spiel);
    let mut zeigen = vec![];
    let mut andere = vec![];
    for x in e.spiele.iter().filter(|x| !x.quelle.is_empty()) {
        let l = if woerter(&x.spiel) == name {
            &mut zeigen
        } else {
            &mut andere
        };
        l.push(x.quelle.as_str());
    }
    andere.retain(|q| !zeigen.contains(q));
    (zeigen, andere)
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
        if e.spiele.iter().all(|s| s.exe.is_empty()) {
            return self.steam.eigenes_setzen(None);
        }
        let fenster = async { self.alle_fenster(&self.quellen().await?).await }.await;
        let mut offen = e
            .spiele
            .iter()
            .filter(|s| fenster.iter().flatten().any(|f| s.trifft(f)))
            .map(|s| s.spiel.clone());
        // Sind zwei offen, bleibt es beim laufenden
        let laeuft = self.steam.laufend();
        let erstes = offen.next();
        let offen = match laeuft {
            Some(l) if erstes.as_ref() != Some(&l) && offen.any(|n| n == l) => Some(l),
            _ => erstes,
        };
        // Ein kurzer Aussetzer soll nicht zu Steam und zurück schalten
        let weg = {
            let mut n = self.weg.lock();
            *n = if offen.is_some() { 0 } else { *n + 1 };
            *n
        };
        if offen.is_some() || weg >= if fenster.is_ok() { 2 } else { 6 } {
            self.steam.eigenes_setzen(offen);
        }
    }

    /// Alle Quellen in allen Szenen, auch die in Gruppen: (Szene, Stelle)
    async fn stellen(&self) -> Result<Vec<(String, Stelle)>> {
        let szenen = self.obs("GetSceneList", json!({})).await?;
        let mut offen: Vec<(String, String, bool)> = szenen["scenes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| (p(s, "sceneName"), p(s, "sceneName"), false))
            .collect();
        let mut out = vec![];
        while let Some((szene, ort, gruppe)) = offen.pop() {
            let typ = if gruppe {
                "GetGroupSceneItemList"
            } else {
                "GetSceneItemList"
            };
            let v = self.obs(typ, json!({ "sceneName": ort })).await?;
            for i in v["sceneItems"].as_array().into_iter().flatten() {
                let quelle = p(i, "sourceName");
                if i["isGroup"] == json!(true) {
                    offen.push((szene.clone(), quelle.clone(), true));
                }
                out.push((
                    szene.clone(),
                    Stelle {
                        ort: ort.clone(),
                        id: i["sceneItemId"].clone(),
                        quelle,
                        sichtbar: i["sceneItemEnabled"] == json!(true),
                    },
                ));
            }
        }
        Ok(out)
    }

    async fn quelle_umschalten(&self, e: &Einstellung) {
        let spiel = self.steam.laufend().unwrap_or_default();
        {
            let mut erledigt = self.erledigt.lock();
            if spiel.is_empty() {
                erledigt.clear();
            }
            if spiel.is_empty() || *erledigt == spiel || !e.an {
                return;
            }
        }
        let (zeigen, andere) = aufteilen(e, &spiel);
        if zeigen.is_empty() {
            // Ohne eigene Quelle bleibt OBS, wie es ist
            *self.erledigt.lock() = spiel;
            return;
        }
        // Ist OBS nicht da, geht es weiter, sobald es verbunden ist
        let Ok(stellen) = self.stellen().await else {
            return;
        };
        let mut stand: BTreeMap<&str, String> = zeigen
            .iter()
            .map(|q| (*q, "gibt es in OBS nicht".to_string()))
            .collect();
        // erst einblenden, dann ausblenden, sonst ist kurz nichts zu sehen
        for (liste, an) in [(&zeigen, true), (&andere, false)] {
            for (_, s) in &stellen {
                if !liste.contains(&s.quelle.as_str()) {
                    continue;
                }
                let r = if s.sichtbar == an {
                    Ok(Value::Null)
                } else {
                    self.obs(
                        "SetSceneItemEnabled",
                        json!({ "sceneName": s.ort, "sceneItemId": s.id, "sceneItemEnabled": an }),
                    )
                    .await
                };
                if let Some(x) = stand.get_mut(s.quelle.as_str()) {
                    *x = r.map_or_else(|f| f.to_string(), |_| "ok".into());
                }
            }
        }
        tracing::info!("OBS-Quellen für „{spiel}“: {stand:?}");
        let quellen: Vec<Value> = stand
            .iter()
            .map(|(q, s)| json!({ "quelle": q, "stand": s }))
            .collect();
        *self.letzte.lock() = Some(json!({ "spiel": spiel, "quellen": quellen }));
        *self.erledigt.lock() = spiel;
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
            "spiele": e.spiele,
            "laeuft": self.steam.laufend(),
            "letzte": self.letzte.lock().clone(),
        })
    }

    async fn speichern(&self, v: &Value) -> Result<()> {
        let mut e = self.einstellung();
        if let Some(an) = v["an"].as_bool() {
            e.an = an;
        }
        if v["spiele"].is_array() {
            let mut l: Vec<Eintrag> = serde_json::from_value(v["spiele"].clone())?;
            for s in &mut l {
                for t in [&mut s.spiel, &mut s.exe, &mut s.titel] {
                    *t = t.trim().to_string();
                }
                if woerter(&s.spiel).is_empty() || (s.exe.is_empty() && s.quelle.is_empty()) {
                    bail!("Jedes Spiel braucht einen Namen und dazu eine Quelle oder ein Programm");
                }
            }
            e.spiele = l;
        }
        self.core.store.set_setting(KEY, &e)?;
        self.erledigt.lock().clear(); // gilt sofort, auch für ein laufendes Spiel
        *self.letzte.lock() = None;
        Ok(())
    }
}

fn neu(core: &CoreRef, steam: Arc<Steam>) -> Arc<Spiele> {
    Arc::new(Spiele {
        core: core.clone(),
        steam,
        erledigt: Mutex::default(),
        letzte: Mutex::default(),
        weg: Mutex::default(),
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
        "Quellen in OBS je nach laufendem Spiel ein- und ausblenden, dazu eigene Spiele ohne Steam. {an?, spiele? (Liste aus {spiel, quelle, exe, titel})}",
        move |_, v| {
            let m = m.clone();
            async move {
                if ["an", "spiele"].iter().any(|k| !v[*k].is_null()) {
                    m.speichern(&v).await?;
                    m.durchlauf().await;
                }
                Ok(m.json())
            }
        },
    );
    core.register_op(
        "spiele.auswahl",
        "Was man einem Spiel zuordnen kann: Quellen in den Szenen von OBS, offene Fenster und die Spiele der Steam-Bibliothek.",
        move |_, _| {
            let m = me.clone();
            async move {
                let steam = m.steam.bibliothek().await;
                let mut quellen: BTreeMap<String, Vec<String>> = BTreeMap::new();
                let mut fenster = None;
                let mut fehler = None;
                match m.stellen().await {
                    Ok(l) => {
                        for (szene, s) in l {
                            let szenen = quellen.entry(s.quelle).or_default();
                            if !szenen.contains(&szene) {
                                szenen.push(szene);
                            }
                        }
                        let q = m.quellen().await?;
                        // ohne Aufnahmequelle gibt OBS keine Fenster heraus
                        if !q.is_empty() {
                            fenster = Some(m.alle_fenster(&q).await?);
                        }
                    }
                    Err(f) => fehler = Some(f.to_string()),
                }
                Ok(json!({
                    "fehler": fehler,
                    "steam": steam,
                    "quellen": quellen.iter().map(|(n, s)| json!({ "name": n, "szenen": s })).collect::<Vec<_>>(),
                    "fenster": fenster.map(|l| l.iter().map(|f| json!({ "titel": f.titel, "exe": f.exe })).collect::<Vec<_>>()),
                }))
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Config, Core, Store};

    #[test]
    fn fenster_aus_obs() {
        let w = fenster_lesen("The Witcher 3#3A Wild Hunt #221:W2ViewportClass:witcher3.exe");
        let w = w.unwrap();
        assert_eq!(w.titel, "The Witcher 3: Wild Hunt #1");
        assert_eq!(w.exe, "witcher3.exe");
        assert_eq!(fenster_lesen(""), None);
        assert_eq!(fenster_lesen("auto"), None);
    }

    /// OBS als Nachbau: offene Fenster, sichtbare Quellen, erreichbar
    #[derive(Default)]
    struct Obs {
        fenster: Vec<&'static str>,
        sichtbar: BTreeMap<(String, i64), bool>,
        gesetzt: usize,
        weg: bool,
    }

    /// (Ort, Nummer, Quelle); „Rahmen“ ist eine Gruppe
    const ORTE: &[(&str, i64, &str)] = &[
        ("Gaming", 1, "Portal-Bild"),
        ("Gaming", 2, "Hades-Bild"),
        ("Gaming", 3, "Kamera"),
        ("Gaming", 4, "Rahmen"),
        ("Rahmen", 1, "Portal-Ton"),
        ("Pause", 1, "Portal-Bild"),
    ];

    fn nachbau() -> (CoreRef, Arc<Steam>, Arc<Spiele>, Arc<Mutex<Obs>>) {
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        let obs = Arc::new(Mutex::new(Obs::default()));
        for (ort, id, q) in ORTE {
            let an = ["Kamera", "Rahmen", "Hades-Bild"].contains(q);
            obs.lock().sichtbar.insert((ort.to_string(), *id), an);
        }
        let o = obs.clone();
        core.register_op("obs.request", "", move |_, v| {
            let mut o = o.lock();
            let d = &v["requestData"];
            let r = if o.weg {
                Err(anyhow::anyhow!("OBS ist nicht verbunden"))
            } else {
                Ok(match v["requestType"].as_str().unwrap() {
                    "GetSceneList" => {
                        json!({ "scenes": [{ "sceneName": "Gaming" }, { "sceneName": "Pause" }] })
                    }
                    "GetSceneItemList" | "GetGroupSceneItemList" => {
                        let l: Vec<Value> = ORTE
                            .iter()
                            .filter(|(ort, ..)| d["sceneName"] == json!(ort))
                            .map(|(ort, id, q)| {
                                json!({ "sceneItemId": id, "sourceName": q, "isGroup": *q == "Rahmen",
                                    "sceneItemEnabled": o.sichtbar[&(ort.to_string(), *id)] })
                            })
                            .collect();
                        json!({ "sceneItems": l })
                    }
                    "SetSceneItemEnabled" => {
                        let k = (p(d, "sceneName"), d["sceneItemId"].as_i64().unwrap());
                        let an = d["sceneItemEnabled"].as_bool().unwrap();
                        assert!(o.sichtbar.insert(k, an).is_some());
                        o.gesetzt += 1;
                        Value::Null
                    }
                    "GetInputList" => json!({ "inputs": [
                        { "inputName": "Portal-Bild", "inputKind": "game_capture" },
                        { "inputName": "Kamera", "inputKind": "dshow_input" },
                    ] }),
                    "GetInputPropertiesListPropertyItems" => {
                        let mut l = vec![
                            json!({ "itemEnabled": true, "itemValue": "" }),
                            // eingestellt, aber nicht offen
                            json!({ "itemEnabled": false, "itemValue": "x:K:FortniteClient-Win64-Shipping.exe" }),
                        ];
                        l.extend(
                            o.fenster
                                .iter()
                                .map(|w| json!({ "itemEnabled": true, "itemValue": w })),
                        );
                        json!({ "propertyItems": l })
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

    fn sichtbar(obs: &Mutex<Obs>) -> Vec<String> {
        let o = obs.lock();
        ORTE.iter()
            .filter(|(ort, id, _)| o.sichtbar[&(ort.to_string(), *id)])
            .map(|(ort, _, q)| format!("{ort}/{q}"))
            .collect()
    }

    #[tokio::test]
    async fn quelle_folgt_dem_spiel() {
        let (_core, steam, s, obs) = nachbau();
        s.speichern(&json!({ "an": true, "spiele": [
            { "spiel": "portal 2", "quelle": "Portal-Bild" },
            { "spiel": "Portal 2", "quelle": "Portal-Ton" },
            { "spiel": "Portal 2", "quelle": "Fehlt" },
            { "spiel": "Hades", "quelle": "Hades-Bild" } ] }))
            .await
            .unwrap();
        // OBS kommt erst später
        steam.test_spiel(Some("Portal 2™"));
        obs.lock().weg = true;
        s.durchlauf().await;
        obs.lock().weg = false;
        s.durchlauf().await;
        // in jeder Szene und in der Gruppe, alles andere bleibt
        assert_eq!(
            sichtbar(&obs),
            [
                "Gaming/Portal-Bild",
                "Gaming/Kamera",
                "Gaming/Rahmen",
                "Rahmen/Portal-Ton",
                "Pause/Portal-Bild"
            ]
        );
        assert_eq!(
            s.json()["letzte"]["quellen"],
            json!([
                { "quelle": "Fehlt", "stand": "gibt es in OBS nicht" },
                { "quelle": "Portal-Bild", "stand": "ok" },
                { "quelle": "Portal-Ton", "stand": "ok" },
            ])
        );

        // danach von Hand geändert: bleibt so
        obs.lock().sichtbar.insert(("Gaming".into(), 1), false);
        let gesetzt = obs.lock().gesetzt;
        s.durchlauf().await;
        assert_eq!(obs.lock().gesetzt, gesetzt);

        // Spiel ohne Quelle und Spielende ändern nichts
        steam.test_spiel(Some("Rust"));
        s.durchlauf().await;
        steam.test_spiel(None);
        s.durchlauf().await;
        assert_eq!(obs.lock().gesetzt, gesetzt);

        steam.test_spiel(Some("Hades"));
        s.durchlauf().await;
        assert_eq!(
            sichtbar(&obs),
            ["Gaming/Hades-Bild", "Gaming/Kamera", "Gaming/Rahmen"]
        );

        // ausgeschaltet
        s.speichern(&json!({ "an": false })).await.unwrap();
        steam.test_spiel(Some("Portal 2"));
        let gesetzt = obs.lock().gesetzt;
        s.durchlauf().await;
        assert_eq!(obs.lock().gesetzt, gesetzt);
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
        s.speichern(&json!({ "an": true, "spiele": [
            { "spiel": "Minecraft", "exe": "javaw.exe", "titel": "minecraft", "quelle": "Portal-Bild" },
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
        assert!(sichtbar(&obs).contains(&"Gaming/Portal-Bild".to_string()));

        // Wechsel
        obs.lock().fenster = vec!["Fortnite  :U:fortniteclient-win64-shipping.exe"];
        runde().await;
        assert_eq!(
            ereignisse(),
            ["GameStopped Minecraft", "GameStarted Fortnite"]
        );

        // OBS kurz weg, danach zu: erst nach mehreren Malen beendet
        obs.lock().weg = true;
        runde().await;
        obs.lock().weg = false;
        runde().await;
        obs.lock().fenster.clear();
        runde().await;
        runde().await;
        assert!(ereignisse().is_empty());
        runde().await;
        assert_eq!(ereignisse(), ["GameStopped Fortnite"]);
        assert!(steam.laufend().is_none());
    }
}
