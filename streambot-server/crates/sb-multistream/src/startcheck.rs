//! Checkliste vor dem Livegehen: eigene Punkte zum Abhaken und Prüfungen, die der Server selbst
//! macht (OBS, Ziele, Titel, Twitch, Mikrofon). Weboberfläche und beide Docks zeigen sie, wenn man
//! den Multistream startet. Sie hält niemanden auf: „Trotzdem starten“ geht immer, und ein Start
//! per Hotkey, Stream Deck, Action oder „Stream starten“ in OBS fragt nicht nach.
//!
//! Die Haken gelten für einen Stream: Sie verschwinden, sobald er läuft, sonst nach 12 Stunden.

use crate::Multistream;
use anyhow::{Result, bail};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const KEY: &str = "startcheck";
const HAKEN_GELTEN: i64 = 12 * 3600;
const MAX_PUNKTE: usize = 40;
const MAX_ZEICHEN: usize = 120;
/// Für das OBS-Dock wird alle 2 s gemeldet, so oft muss nicht geprüft werden
const PRUEFEN_ALLE: Duration = Duration::from_secs(6);

/// Damit die Liste beim ersten Mal nicht leer ist
const VORGABE: [(&str, &str); 5] = [
    ("ton", "Ton getestet (Mikrofon, Spiel, Musik)"),
    ("kamera", "Kamera an und Bild scharf"),
    ("programme", "Spiel und alle Programme gestartet"),
    ("stumm", "Handy und Benachrichtigungen stumm"),
    ("getraenk", "Getränk steht bereit"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Punkt {
    id: String,
    text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Daten {
    #[serde(default = "crate::ja")]
    an: bool,
    #[serde(default = "vorgabe")]
    punkte: Vec<Punkt>,
    /// Punkt → wann abgehakt (Unix-Zeit)
    #[serde(default)]
    haken: HashMap<String, i64>,
}

fn vorgabe() -> Vec<Punkt> {
    VORGABE
        .iter()
        .map(|(id, text)| Punkt {
            id: (*id).into(),
            text: (*text).into(),
        })
        .collect()
}

impl Default for Daten {
    fn default() -> Self {
        Daten {
            an: true,
            punkte: vorgabe(),
            haken: HashMap::new(),
        }
    }
}

impl Daten {
    fn abgehakt(&self, id: &str, jetzt: i64) -> bool {
        self.haken.get(id).is_some_and(|t| jetzt - t < HAKEN_GELTEN)
    }

    /// `anzeige` und `hinweis` übersetzt die Oberfläche (siehe sb-sprache)
    fn json(&self, automatisch: Vec<Value>, jetzt: i64) -> Value {
        let punkte: Vec<Value> = self
            .punkte
            .iter()
            .map(|p| json!({ "id": p.id, "anzeige": p.text, "ok": self.abgehakt(&p.id, jetzt) }))
            .collect();
        let offen = punkte
            .iter()
            .chain(&automatisch)
            .filter(|p| p["ok"] != json!(true))
            .count();
        json!({ "an": self.an, "punkte": punkte, "automatisch": automatisch, "offen": offen })
    }
}

/// Eingaben prüfen: leere Zeilen fallen weg, neue Punkte bekommen eine Kennung.
fn punkte_lesen(v: &Value) -> Result<Vec<Punkt>> {
    let mut aus: Vec<Punkt> = Vec::new();
    for x in v.as_array().into_iter().flatten() {
        let text = x["anzeige"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() {
            continue;
        }
        if text.chars().count() > MAX_ZEICHEN {
            bail!("Ein Punkt der Checkliste darf höchstens 120 Zeichen lang sein");
        }
        let id = x["id"]
            .as_str()
            .filter(|i| !i.is_empty() && i.len() <= 40 && !aus.iter().any(|p| p.id == *i))
            .map_or_else(crate::neue_id, String::from);
        aus.push(Punkt { id, text });
    }
    if aus.len() > MAX_PUNKTE {
        bail!("Die Checkliste darf höchstens 40 Punkte haben");
    }
    Ok(aus)
}

#[derive(Default)]
pub(crate) struct Startcheck {
    /// Lesen und Schreiben der Daten gehört zusammen
    sperre: Mutex<()>,
    geprueft: Mutex<Option<(Instant, Vec<Value>)>>,
}

fn pruefung(id: &str, name: &str, ok: bool, hinweis: impl Into<String>) -> Value {
    json!({ "id": id, "anzeige": name, "ok": ok, "hinweis": hinweis.into() })
}

impl Multistream {
    fn check_daten(&self) -> Daten {
        self.core.store.setting(KEY).unwrap_or_default()
    }

    fn check_aendern(&self, f: impl FnOnce(&mut Daten)) -> Result<()> {
        let _g = self.startcheck.sperre.lock();
        let mut d = self.check_daten();
        f(&mut d);
        let jetzt = crate::streaminfo::jetzt();
        let da: Vec<String> = d.punkte.iter().map(|p| p.id.clone()).collect();
        d.haken
            .retain(|id, t| da.contains(id) && jetzt - *t < HAKEN_GELTEN);
        self.core.store.set_setting(KEY, &d)
    }

    fn check_haken(&self, id: &str, ok: bool) -> Result<()> {
        self.check_aendern(|d| {
            if ok {
                d.haken.insert(id.into(), crate::streaminfo::jetzt());
            } else {
                d.haken.remove(id);
            }
        })
    }

    pub(crate) async fn check_json(&self) -> Value {
        let auto = self.check_pruefen().await;
        self.check_daten().json(auto, crate::streaminfo::jetzt())
    }

    /// Fürs OBS-Dock: dieselbe Liste, aber nur alle paar Sekunden neu geprüft.
    pub(crate) async fn check_fuer_dock(&self) -> Value {
        let d = self.check_daten();
        if !d.an {
            return json!({ "an": false });
        }
        let alt = self
            .startcheck
            .geprueft
            .lock()
            .as_ref()
            .filter(|(wann, _)| wann.elapsed() < PRUEFEN_ALLE)
            .map(|(_, l)| l.clone());
        let auto = match alt {
            Some(l) => l,
            None => self.check_pruefen().await,
        };
        d.json(auto, crate::streaminfo::jetzt())
    }

    /// Was der Server selbst nachsehen kann.
    async fn check_pruefen(&self) -> Vec<Value> {
        let (obs, titel, mikro) =
            tokio::join!(self.check_obs(), self.check_titel(), self.check_mikro());
        let mut l = vec![obs, self.check_ziele(), titel];
        l.extend(self.check_twitch());
        l.extend(mikro);
        *self.startcheck.geprueft.lock() = Some((Instant::now(), l.clone()));
        l
    }

    async fn check_obs(&self) -> Value {
        const NAME: &str = "OBS und Plugin verbunden";
        let pl = self.plugin_status().await;
        if pl["installiert"] != json!(true) {
            return pruefung("obs", NAME, false, pl["fehler"].as_str().unwrap_or(""));
        }
        let szene = self
            .obs("GetCurrentProgramScene", json!({}))
            .await
            .ok()
            .and_then(|r| r["currentProgramSceneName"].as_str().map(String::from));
        let hinweis = szene.map(|s| format!("Szene: {s}")).unwrap_or_default();
        pruefung("obs", NAME, true, hinweis)
    }

    fn check_ziele(&self) -> Value {
        const NAME: &str = "Ziele bereit";
        let c = self.einstellungen();
        let aktive: Vec<_> = c.ziele.iter().filter(|z| z.an).collect();
        if !c.an {
            return pruefung("ziele", NAME, false, "Multistream ist im Tab ausgeschaltet");
        }
        if aktive.is_empty() {
            return pruefung("ziele", NAME, false, "Kein Ziel ist eingeschaltet");
        }
        let name = |z: &crate::Ziel| {
            if z.name.is_empty() {
                z.plattform.clone()
            } else {
                z.name.clone()
            }
        };
        let unfertig: Vec<String> = aktive
            .iter()
            .filter(|z| {
                z.url.trim().is_empty() || z.key.trim().is_empty() && !z.url.starts_with("srt://")
            })
            .map(|z| name(z))
            .collect();
        if !unfertig.is_empty() {
            let h = format!("Adresse oder Stream-Key fehlt: {}", unfertig.join(", "));
            return pruefung("ziele", NAME, false, h);
        }
        let alle: Vec<String> = aktive.iter().map(|z| name(z)).collect();
        pruefung("ziele", NAME, true, alle.join(", "))
    }

    async fn check_titel(&self) -> Value {
        const NAME: &str = "Titel und Spiel eingetragen";
        let d = self.info.daten();
        let (mut titel, mut spiel) = (d.titel, d.spiel);
        // direkt bei Twitch eingetragen zählt auch
        if titel.is_empty() || spiel.is_empty() {
            let frage = self.core.call_op("twitch.getChannel", json!({}));
            if let Ok(Ok(t)) = tokio::time::timeout(Duration::from_secs(3), frage).await {
                for (feld, k) in [(&mut titel, "title"), (&mut spiel, "game")] {
                    if feld.is_empty() {
                        *feld = t[k].as_str().unwrap_or("").into();
                    }
                }
            }
        }
        match (titel.is_empty(), spiel.is_empty()) {
            (false, false) => pruefung("titel", NAME, true, format!("{titel} · {spiel}")),
            (true, true) => pruefung("titel", NAME, false, "Titel und Spiel fehlen"),
            (true, false) => pruefung("titel", NAME, false, "Der Titel fehlt"),
            (false, true) => pruefung("titel", NAME, false, "Das Spiel fehlt"),
        }
    }

    /// Nur, wenn Twitch überhaupt ein Ziel ist
    fn check_twitch(&self) -> Option<Value> {
        let c = self.einstellungen();
        if !c.ziele.iter().any(|z| z.an && z.plattform == "twitch") {
            return None;
        }
        let st = self.core.status();
        let login = st
            .get("twitch")
            .and_then(|t| t["broadcaster"]["login"].as_str())
            .unwrap_or("");
        let hinweis = if login.is_empty() {
            "Nicht angemeldet: Bot, Alerts und Titel gehen dann nicht"
        } else {
            login
        };
        Some(pruefung(
            "twitch",
            "Twitch angemeldet",
            !login.is_empty(),
            hinweis,
        ))
    }

    /// Ohne Mikrofon in OBS gibt es nichts zu prüfen
    async fn check_mikro(&self) -> Option<Value> {
        let namen = self.mikrofone().await.ok()?;
        let (mut an, mut stumm) = (Vec::new(), Vec::new());
        for n in namen {
            let Ok(v) = self.obs("GetInputMute", json!({ "inputName": n })).await else {
                continue;
            };
            if v["inputMuted"] == json!(true) {
                stumm.push(n);
            } else {
                an.push(n);
            }
        }
        if an.is_empty() && stumm.is_empty() {
            return None;
        }
        // In der Startszene ist das Mikrofon oft mit Absicht stumm
        if an.is_empty()
            && let Ok(szene) = self.aktuelle_szene().await
            && self.mikro_regel(&szene) == Some(crate::mikrofon::Regel::Stumm)
        {
            let hinweis = format!("In der Szene „{szene}“ stumm, so eingestellt");
            return Some(pruefung("mikro", "Mikrofon", true, hinweis));
        }
        let hinweis = if an.is_empty() {
            format!("Stumm: {}", stumm.join(", "))
        } else {
            an.join(", ")
        };
        Some(pruefung("mikro", "Mikrofon an", !an.is_empty(), hinweis))
    }

    /// Haken aus dem OBS-Dock annehmen und nach dem Start alles für den nächsten Stream leeren.
    async fn check_laufen(self: Arc<Self>) {
        use tokio::sync::broadcast::error::RecvError;
        let mut rx = self.core.bus.subscribe();
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            };
            let r = match (ev.source.as_str(), ev.kind.as_str()) {
                ("Multistream", "Started") => self.check_aendern(|d| d.haken.clear()),
                ("Obs", "Event")
                    if ev.args.get("vendorName").and_then(Value::as_str) == Some("streambot") =>
                {
                    let d = ev.args.get("eventData").cloned().unwrap_or_default();
                    match (d["art"].as_str(), d["id"].as_str()) {
                        (Some("startcheck"), Some(id)) => {
                            self.check_haken(id, d["ok"].as_bool() == Some(true))
                        }
                        _ => Ok(()),
                    }
                }
                _ => Ok(()),
            };
            if let Err(e) = r {
                tracing::warn!("Checkliste nicht gespeichert: {e:#}");
            }
        }
    }
}

pub(crate) fn start(m: &Arc<Multistream>) {
    let core = m.core.clone();
    core.spawn_task(m.clone().check_laufen());
    let me = m.clone();
    core.register_op(
        "startcheck.get",
        "Checkliste vor dem Livegehen: eigene Punkte, Prüfungen des Servers und wie viel noch offen ist.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.check_json().await) }
        },
    );
    let me = m.clone();
    core.register_op(
        "startcheck.speichern",
        "Checkliste ändern. {an? (vor dem Start zeigen), punkte?: [{id? (leer = neu), anzeige}]}",
        move |_, v| {
            let me = me.clone();
            async move {
                let punkte = v.get("punkte").map(punkte_lesen).transpose()?;
                me.check_aendern(|d| {
                    d.an = v["an"].as_bool().unwrap_or(d.an);
                    if let Some(p) = punkte {
                        d.punkte = p;
                    }
                })?;
                Ok(me.check_json().await)
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "startcheck.haken",
        "Punkt der Checkliste abhaken. {id, ok: bool} oder {leeren: true} für alle Haken weg",
        move |_, v| {
            let me = me.clone();
            async move {
                if v["leeren"].as_bool() == Some(true) {
                    me.check_aendern(|d| d.haken.clear())?;
                } else {
                    let id = v["id"].as_str().unwrap_or("");
                    if !me.check_daten().punkte.iter().any(|p| p.id == id) {
                        bail!("Diesen Punkt gibt es in der Checkliste nicht mehr");
                    }
                    me.check_haken(id, v["ok"].as_bool() == Some(true))?;
                }
                Ok(Value::Null)
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haken_verfallen_und_offene_zaehlen() {
        let mut d = Daten::default();
        d.haken.insert("ton".into(), 1000);
        d.haken.insert("kamera".into(), 1000 - HAKEN_GELTEN);
        let v = d.json(vec![pruefung("obs", "OBS", false, "")], 1001);
        assert_eq!(v["punkte"][0]["ok"], json!(true));
        assert_eq!(v["punkte"][1]["ok"], json!(false));
        // 5 Punkte, einer gilt noch, dazu eine Prüfung
        assert_eq!(v["offen"], json!(5));
    }

    #[test]
    fn eingaben_lesen() {
        let p = punkte_lesen(&json!([
            { "id": "a", "anzeige": " Licht an " },
            { "id": "a", "anzeige": "doppelte Kennung" },
            { "anzeige": "   " },
            { "anzeige": "neu" }
        ]))
        .unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].id.as_str(), p[0].text.as_str()), ("a", "Licht an"));
        assert!(p[1].id != "a" && !p[2].id.is_empty());
        assert!(punkte_lesen(&json!([{ "anzeige": "x".repeat(121) }])).is_err());
        assert!(punkte_lesen(&json!(vec![json!({ "anzeige": "x" }); 41])).is_err());
        // gar keine eigenen Punkte ist erlaubt
        assert!(punkte_lesen(&json!([])).unwrap().is_empty());
    }
}
