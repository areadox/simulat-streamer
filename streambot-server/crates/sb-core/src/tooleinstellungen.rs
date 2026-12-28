//! Einstellungen der eigenen Programme auf dem Server bearbeiten (Dienste → Reiter des Programms).
//!
//! Ein Programm beschreibt mit `ToolEinstellungen` über den WebSocket selbst, was man ändern kann:
//! `{"request": "ToolEinstellungen", "aenderbar", "gruppen": [{"titel", "hilfe"?, "felder": [Feld]}]}`,
//! siehe [`Feld`]. Hier steht nur eine Kopie im Speicher, solange es verbunden ist. Eine Änderung geht
//! als `Tools.EinstellungenAendern` `{"nr", "werte": {id: wert}}` nur an diese eine Verbindung, nicht an
//! Overlays. Das Programm prüft und speichert sie und meldet seinen neuen Stand mit `"antwort": nr`,
//! bei einem Fehler dazu `"fehler"`.
//!
//! Passwörter und Tokens gehen nie über diesen Weg. Ein Feld der Art `geheim` sagt nur, ob etwas
//! eingetragen ist; ändern lässt es sich nur im Programm.

use crate::{Args, Core, CoreRef, Event};
use anyhow::{Result, anyhow, bail};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::oneshot;

const MAX_FELDER: usize = 1000;
const MAX_TEXT: usize = 20_000;
const ANTWORT_ZEIT: Duration = Duration::from_secs(8);

/// Schickt dem Programm eine Nachricht; `false`, wenn die Verbindung weg ist
pub type Senden = Box<dyn Fn(String) -> bool + Send + Sync>;

/// Beschriftung aus dem Programm, in einer oder beiden Sprachen
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum Text {
    Beide { de: String, en: String },
    Eine(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Art {
    Text,
    Mehrzeilig,
    Zahl,
    Schalter,
    Auswahl,
    Farbe,
    /// Tabelle aus Schaltern: `zeilen` × `spalten`, Wert `{zeile: {spalte: bool}}`
    Matrix,
    /// nur ansehen
    Info,
    /// nur, ob etwas eingetragen ist (`gesetzt`)
    Geheim,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Eintrag {
    id: String,
    name: Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Feld {
    id: String,
    name: Text,
    art: Art,
    #[serde(default)]
    wert: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hilfe: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    schritt: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    einheit: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gesetzt: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    optionen: Vec<Eintrag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    zeilen: Vec<Eintrag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spalten: Vec<Eintrag>,
}

impl Feld {
    /// Neuen Wert prüfen, bevor er zum Programm geht
    fn pruefen(&self, v: &Value) -> Result<Value> {
        let falsch = || anyhow!("Ungültiger Wert für „{}“", self.id);
        Ok(match self.art {
            Art::Schalter => json!(v.as_bool().ok_or_else(falsch)?),
            Art::Zahl => {
                let n = v.as_f64().ok_or_else(falsch)?;
                if self.min.is_some_and(|m| n < m) || self.max.is_some_and(|m| n > m) {
                    return Err(falsch());
                }
                v.clone()
            }
            Art::Auswahl => {
                let s = v.as_str().ok_or_else(falsch)?;
                if !self.optionen.iter().any(|o| o.id == s) {
                    return Err(falsch());
                }
                json!(s)
            }
            Art::Farbe => {
                let s = v.as_str().ok_or_else(falsch)?;
                let hex = s.strip_prefix('#').ok_or_else(falsch)?;
                if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(falsch());
                }
                json!(s)
            }
            Art::Text | Art::Mehrzeilig => {
                let s = v.as_str().ok_or_else(falsch)?;
                if s.chars().count() > MAX_TEXT || self.art == Art::Text && s.contains(['\n', '\r'])
                {
                    return Err(falsch());
                }
                json!(s)
            }
            Art::Matrix => {
                let kennt = |l: &[Eintrag], id: &str| l.iter().any(|e| e.id == id);
                for (zeile, spalten) in v.as_object().ok_or_else(falsch)? {
                    let spalten = spalten.as_object().ok_or_else(falsch)?;
                    let gut = |(s, w): (&String, &Value)| kennt(&self.spalten, s) && w.is_boolean();
                    if !kennt(&self.zeilen, zeile) || !spalten.iter().all(gut) {
                        return Err(falsch());
                    }
                }
                v.clone()
            }
            Art::Info | Art::Geheim => bail!("„{}“ lässt sich nur im Programm ändern", self.id),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Gruppe {
    titel: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hilfe: Option<Text>,
    felder: Vec<Feld>,
}

#[derive(Deserialize)]
struct Meldung {
    #[serde(default)]
    aenderbar: bool,
    /// fehlt bei einem Fehler, dann gilt der bisherige Stand
    gruppen: Option<Vec<Gruppe>>,
    antwort: Option<u64>,
    fehler: Option<Text>,
}

struct Tool {
    verbindung: u64,
    aenderbar: bool,
    gruppen: Vec<Gruppe>,
    senden: Senden,
    /// Änderungen, auf deren Bestätigung jemand wartet
    offen: HashMap<u64, oneshot::Sender<Option<Text>>>,
}

#[derive(Default)]
struct Innen {
    tools: HashMap<String, Tool>,
    nr: u64,
}

#[derive(Default)]
pub struct ToolEinstellungen(Mutex<Innen>);

impl Core {
    /// `ToolEinstellungen` vom Programm `tool` (Kennung aus `ToolAnmelden`)
    pub fn tool_einstellungen_empfangen(
        &self,
        tool: &str,
        verbindung: u64,
        v: &Value,
        senden: Senden,
    ) -> Result<()> {
        let mut m = Meldung::deserialize(v)?;
        for f in m.gruppen.iter_mut().flatten().flat_map(|g| &mut g.felder) {
            if f.art == Art::Geheim {
                // falls ein Programm es doch mitschickt: nicht behalten
                f.wert = Value::Null;
            }
        }
        let anzahl: usize = m.gruppen.iter().flatten().map(|g| g.felder.len()).sum();
        if anzahl > MAX_FELDER {
            bail!("Zu viele Einstellungen");
        }
        {
            let mut i = self.tool_einstellungen.0.lock();
            let alt = i.tools.remove(tool).filter(|t| t.verbindung == verbindung);
            let (alte, mut offen) = alt.map(|t| (t.gruppen, t.offen)).unwrap_or_default();
            if let Some(warter) = m.antwort.and_then(|nr| offen.remove(&nr)) {
                let _ = warter.send(m.fehler);
            }
            let neu = Tool {
                verbindung,
                aenderbar: m.aenderbar,
                gruppen: m.gruppen.unwrap_or(alte),
                senden,
                offen,
            };
            i.tools.insert(tool.into(), neu);
        }
        self.tool_einstellungen_zeichen(tool);
        Ok(())
    }

    /// Verbindung beendet: Kopie nicht behalten
    pub fn tool_einstellungen_vergessen(&self, verbindung: u64) {
        let mut weg = Vec::new();
        self.tool_einstellungen.0.lock().tools.retain(|id, t| {
            if t.verbindung == verbindung {
                weg.push(id.clone());
            }
            t.verbindung != verbindung
        });
        for id in weg {
            self.tool_einstellungen_zeichen(&id);
        }
    }

    fn tool_einstellungen_zeichen(&self, tool: &str) {
        let a: Args = crate::args! { "tool" => tool };
        self.bus
            .publish(Event::new("Tools", "Einstellungen", a).internal());
    }

    fn tool_einstellungen_stand(&self, tool: &str) -> Value {
        if self.tool_seit(tool).is_none() {
            return json!({ "verbunden": false });
        }
        match self.tool_einstellungen.0.lock().tools.get(tool) {
            // Ältere Versionen melden nichts
            None => json!({ "verbunden": true, "bekannt": false }),
            Some(t) => {
                json!({ "verbunden": true, "bekannt": true, "aenderbar": t.aenderbar, "gruppen": t.gruppen })
            }
        }
    }

    async fn tool_einstellungen_aendern(&self, tool: &str, werte: &Value) -> Result<Value> {
        let werte = werte
            .as_object()
            .filter(|w| !w.is_empty())
            .ok_or_else(|| anyhow!("Es gibt nichts zu ändern"))?;
        let (tx, rx) = oneshot::channel();
        let nr = {
            let mut i = self.tool_einstellungen.0.lock();
            i.nr += 1;
            let nr = i.nr;
            let t = i
                .tools
                .get_mut(tool)
                .ok_or_else(|| anyhow!("Das Programm ist nicht verbunden oder zu alt"))?;
            if !t.aenderbar {
                bail!("Im Programm sind Änderungen über den Server ausgeschaltet");
            }
            let mut geprueft = Map::new();
            for (id, v) in werte {
                let f = t
                    .gruppen
                    .iter()
                    .flat_map(|g| &g.felder)
                    .find(|f| f.id == *id)
                    .ok_or_else(|| anyhow!("Einstellung „{id}“ gibt es nicht"))?;
                geprueft.insert(id.clone(), f.pruefen(v)?);
            }
            let ev = json!({
                "event": { "source": "Tools", "type": "EinstellungenAendern" },
                "data": { "nr": nr, "werte": geprueft },
            });
            if !(t.senden)(ev.to_string()) {
                bail!("Das Programm ist nicht verbunden oder zu alt");
            }
            t.offen.insert(nr, tx);
            nr
        };
        match tokio::time::timeout(ANTWORT_ZEIT, rx).await {
            Ok(Ok(None)) => Ok(self.tool_einstellungen_stand(tool)),
            // als Antwort, damit die Oberfläche die passende Sprache wählen kann
            Ok(Ok(Some(f))) => Ok(json!({ "fehler": f })),
            // Verbindung weg
            Ok(Err(_)) => bail!("Das Programm hat die Verbindung getrennt"),
            Err(_) => {
                if let Some(t) = self.tool_einstellungen.0.lock().tools.get_mut(tool) {
                    t.offen.remove(&nr);
                }
                bail!("Das Programm hat die Änderung nicht bestätigt")
            }
        }
    }
}

pub fn register(core: &CoreRef) {
    core.register_op(
        "tools.einstellungen",
        "Einstellungen eines verbundenen Programms. {tool} → {verbunden, bekannt, aenderbar, gruppen}",
        |c, v| async move { Ok(c.tool_einstellungen_stand(v["tool"].as_str().unwrap_or(""))) },
    );
    core.register_op(
        "tools.einstellungenAendern",
        "Einstellungen in einem verbundenen Programm ändern. {tool, werte: {id: wert}} → neuer Stand oder {fehler}",
        |c, v| async move {
            c.tool_einstellungen_aendern(v["tool"].as_str().unwrap_or(""), &v["werte"])
                .await
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn gruppen(wort: &str) -> Value {
        json!([{ "titel": { "de": "Allgemein", "en": "General" }, "felder": [
            { "id": "wort", "name": "Wort", "art": "text", "wert": wort },
            { "id": "zahl", "name": "Zahl", "art": "zahl", "wert": 5, "min": 1, "max": 10 },
            { "id": "farbe", "name": "Farbe", "art": "farbe", "wert": "#ffffff" },
            { "id": "wahl", "name": "Wahl", "art": "auswahl", "wert": "a", "optionen": [{ "id": "a", "name": "A" }] },
            { "id": "kanaele", "name": "Kanäle", "art": "matrix", "wert": { "anna": { "an": true } },
              "zeilen": [{ "id": "anna", "name": "Anna" }], "spalten": [{ "id": "an", "name": "an" }] },
            { "id": "token", "name": "Token", "art": "geheim", "gesetzt": true, "wert": "geheim!" },
        ] }])
    }

    #[tokio::test]
    async fn aendern_und_bestaetigen() {
        let c = crate::engine::tests::test_core();
        c.set_status("tools", json!({ "x": { "seit": "1" } }));
        assert_eq!(c.tool_einstellungen_stand("x")["bekannt"], false);
        let post: Arc<Mutex<Vec<Value>>> = Default::default();
        let senden = |p: &Arc<Mutex<Vec<Value>>>| -> Senden {
            let p = p.clone();
            Box::new(move |t| {
                p.lock().push(serde_json::from_str(&t).unwrap());
                true
            })
        };
        let melden = |v: Value| {
            c.tool_einstellungen_empfangen("x", 7, &v, senden(&post))
                .unwrap()
        };
        melden(json!({ "aenderbar": true, "gruppen": gruppen("alt") }));
        let s = c.tool_einstellungen_stand("x");
        assert!(
            !s.to_string().contains("geheim!"),
            "nichts Geheimes behalten"
        );

        for falsch in [
            json!({ "zahl": 11 }),
            json!({ "wahl": "b" }),
            json!({ "farbe": "rot" }),
            json!({ "token": "x" }),
            json!({ "wort": "a\nb" }),
            json!({ "kanaele": { "berta": { "an": true } } }),
            json!({ "gibtsnicht": 1 }),
            json!({}),
        ] {
            assert!(c.tool_einstellungen_aendern("x", &falsch).await.is_err());
        }
        assert!(post.lock().is_empty(), "Falsches geht nicht zum Programm");

        // Programm bestätigt mit neuem Stand, danach mit einem Fehler
        for (wort, fehler) in [("neu", None), ("schlecht", Some("geht nicht"))] {
            let v = json!({ "wort": wort, "kanaele": { "anna": { "an": false } } });
            let c2 = c.clone();
            let warten = tokio::spawn(async move { c2.tool_einstellungen_aendern("x", &v).await });
            while post.lock().is_empty() {
                tokio::task::yield_now().await;
            }
            let ev = post.lock().remove(0);
            assert_eq!(ev["data"]["werte"]["wort"], wort);
            let nr = ev["data"]["nr"].clone();
            // eine andere Meldung dazwischen beendet das Warten nicht
            melden(json!({ "aenderbar": true, "gruppen": gruppen("alt") }));
            match fehler {
                None => {
                    melden(json!({ "aenderbar": true, "gruppen": gruppen(wort), "antwort": nr }));
                    let s = warten.await.unwrap().unwrap();
                    assert_eq!(s["gruppen"][0]["felder"][0]["wert"], "neu");
                }
                Some(f) => {
                    melden(json!({ "aenderbar": true, "antwort": nr, "fehler": f }));
                    assert_eq!(warten.await.unwrap().unwrap()["fehler"], f);
                    assert_eq!(c.tool_einstellungen_stand("x")["bekannt"], true);
                }
            }
        }
        // ausgeschaltet, dann getrennt
        melden(json!({ "aenderbar": false, "gruppen": gruppen("alt") }));
        assert!(
            c.tool_einstellungen_aendern("x", &json!({ "zahl": 3 }))
                .await
                .is_err()
        );
        c.tool_einstellungen_vergessen(7);
        assert_eq!(c.tool_einstellungen_stand("x")["bekannt"], false);
    }
}
