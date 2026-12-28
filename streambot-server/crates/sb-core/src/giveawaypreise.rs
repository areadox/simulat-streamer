//! Preisliste und EVE-Assets des Giveaway-Tools auf dem Server bearbeiten (Dienste → EVE Online).
//!
//! Das Programm bleibt der Ort, an dem beides liegt: Es ist bei EVE angemeldet und meldet mit
//! `GiveawayPreise` über den WebSocket, was es hat. Hier steht nur eine Kopie im Speicher, solange es
//! verbunden ist. Änderungen gehen als Steuerbefehl hin, danach wartet der Server auf den neuen Stand.

use crate::fernsteuerung::{GIVEAWAY, MAX_GEWINNER};
use crate::{Args, Core, CoreRef, Event};
use anyhow::{Result, anyhow, bail};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::Notify;

const MAX_PREISE: usize = 100;
const MAX_ASSETS: usize = 50_000;
/// Beschreibung unter den Preisen
const MAX_TEXT: usize = 2000;
/// So viele Treffer bekommt die Weboberfläche auf einmal
const MAX_TREFFER: usize = 200;
const ANTWORT_ZEIT: Duration = Duration::from_secs(6);

/// Feldnamen wie im Giveaway-Tool
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Preis {
    name: String,
    quantity: u64,
    type_id: Option<i64>,
    item_id: Option<i64>,
    location: Option<String>,
}

fn kurz(t: &str, max: usize) -> String {
    t.chars().take(max).collect()
}

impl Preis {
    fn sauber(mut self) -> Self {
        self.name = kurz(self.name.trim(), 200);
        self.location = self.location.map(|o| kurz(&o, 200));
        self.quantity = self.quantity.max(1);
        self
    }

    /// Ohne den Lagerort: Den kennt das Programm, und Steuerbefehle sehen auch die Overlays.
    fn ohne_ort(&self) -> Value {
        json!({ "name": self.name, "quantity": self.quantity, "type_id": self.type_id, "item_id": self.item_id })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Asset {
    item_id: i64,
    type_id: i64,
    name: String,
    quantity: u64,
    location: String,
}

/// Anmeldung bei EVE, wie sie das Programm meldet
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Eve {
    eingerichtet: bool,
    verbunden: bool,
    charakter: String,
    stand: String,
    laedt: bool,
}

#[derive(Deserialize)]
struct Meldung {
    #[serde(default)]
    preise: Vec<Preis>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    gewinner: u64,
    #[serde(default)]
    steuerbar: bool,
    #[serde(default)]
    eve: Eve,
    /// fehlt, wenn sich die Assets nicht geändert haben
    assets: Option<Vec<Asset>>,
}

struct Daten {
    /// Verbindung, die das gemeldet hat (`seit` aus dem Status)
    seit: String,
    preise: Vec<Preis>,
    text: String,
    gewinner: u64,
    steuerbar: bool,
    eve: Eve,
    assets: Vec<Asset>,
}

#[derive(Default)]
struct Innen {
    daten: Option<Daten>,
    /// zählt Änderungen an Preisliste und Beschreibung, damit niemand einen neueren Stand überschreibt
    nr: u64,
    assets_nr: u64,
}

#[derive(Default)]
pub struct Preise {
    innen: Mutex<Innen>,
    gemeldet: Notify,
}

impl Core {
    /// `GiveawayPreise` vom Programm
    pub fn giveaway_preise_empfangen(&self, v: &Value) -> Result<()> {
        let seit = self
            .tool_seit(GIVEAWAY)
            .ok_or_else(|| anyhow!("Erst mit ToolAnmelden vorstellen"))?;
        let mut m = Meldung::deserialize(v)?;
        m.preise.truncate(MAX_PREISE);
        for x in &mut m.preise {
            x.name = kurz(&x.name, 200);
            x.location = x.location.take().map(|o| kurz(&o, 200));
        }
        m.text = kurz(&m.text, MAX_TEXT);
        m.eve.charakter = kurz(&m.eve.charakter, 100);
        m.eve.stand = kurz(&m.eve.stand, 300);
        if let Some(a) = &mut m.assets {
            a.truncate(MAX_ASSETS);
            for x in a {
                x.name = kurz(&x.name, 200);
                x.location = kurz(&x.location, 200);
            }
        }
        {
            let mut i = self.giveaway_preise.innen.lock();
            let alt = i.daten.take().filter(|d| d.seit == seit);
            if alt
                .as_ref()
                .is_none_or(|d| d.preise != m.preise || d.text != m.text)
            {
                i.nr += 1;
            }
            if alt.is_none() || m.assets.is_some() {
                i.assets_nr += 1;
            }
            let assets = m
                .assets
                .or_else(|| alt.map(|d| d.assets))
                .unwrap_or_default();
            i.daten = Some(Daten {
                seit,
                preise: m.preise,
                text: m.text,
                gewinner: m.gewinner,
                steuerbar: m.steuerbar,
                eve: m.eve,
                assets,
            });
        }
        self.giveaway_preise.gemeldet.notify_waiters();
        self.preise_zeichen();
        Ok(())
    }

    /// Das Programm ist weg: seine Daten nicht behalten
    pub fn giveaway_preise_vergessen(&self) {
        if self.giveaway_preise.innen.lock().daten.take().is_some() {
            self.giveaway_preise.gemeldet.notify_waiters();
            self.preise_zeichen();
        }
    }

    fn preise_zeichen(&self) {
        self.bus
            .publish(Event::new("Tools", "Preise", Args::new()).internal());
    }

    fn preise_stand(&self) -> Value {
        let Some(seit) = self.tool_seit(GIVEAWAY) else {
            return json!({ "verbunden": false });
        };
        let i = self.giveaway_preise.innen.lock();
        // Ältere Versionen melden keine Preise
        let Some(d) = i.daten.as_ref().filter(|d| d.seit == seit) else {
            return json!({ "verbunden": true, "bekannt": false });
        };
        json!({
            "verbunden": true, "bekannt": true, "steuerbar": d.steuerbar, "nr": i.nr,
            "preise": d.preise, "text": d.text, "gewinner": d.gewinner,
            "eve": d.eve, "assets": d.assets.len(), "assetsNr": i.assets_nr,
        })
    }

    /// Assets, deren Name oder Ort alle Wörter der Suche enthält
    fn preise_assets(&self, suche: &str) -> Value {
        let worte: Vec<String> = suche
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        let i = self.giveaway_preise.innen.lock();
        let alle = i.daten.as_ref().map(|d| d.assets.as_slice()).unwrap_or(&[]);
        let (mut treffer, mut l) = (0, Vec::new());
        for a in alle {
            let text = format!("{} {}", a.name, a.location).to_lowercase();
            if worte.iter().all(|w| text.contains(w)) {
                treffer += 1;
                if l.len() < MAX_TREFFER {
                    l.push(a);
                }
            }
        }
        json!({ "treffer": treffer, "assets": l })
    }

    /// Befehl schicken und warten, bis das Programm einen Stand meldet, der `fertig` erfüllt
    async fn preise_senden(&self, befehl: Value, fertig: impl Fn(&Daten) -> bool) -> Result<Value> {
        let ende = tokio::time::Instant::now() + ANTWORT_ZEIT;
        // vor dem Senden anmelden, sonst geht eine schnelle Antwort verloren
        let mut wecker = Box::pin(self.giveaway_preise.gemeldet.notified());
        wecker.as_mut().enable();
        self.broadcast_json(&json!({ "giveaway": befehl }).to_string());
        loop {
            if tokio::time::timeout_at(ende, wecker.as_mut())
                .await
                .is_err()
            {
                bail!("Das Giveaway-Tool hat die Änderung nicht bestätigt");
            }
            wecker.set(self.giveaway_preise.gemeldet.notified());
            wecker.as_mut().enable();
            let da = match &self.giveaway_preise.innen.lock().daten {
                Some(d) => fertig(d),
                None => bail!("Das Giveaway-Tool ist nicht verbunden (Dienste → Meine Tools)"),
            };
            if da {
                return Ok(self.preise_stand());
            }
        }
    }

    async fn preise_aendern(&self, v: &Value) -> Result<Value> {
        let s = self.preise_stand();
        if s["verbunden"] != true {
            bail!("Das Giveaway-Tool ist nicht verbunden (Dienste → Meine Tools)");
        }
        if s["bekannt"] != true {
            bail!("Dieses Giveaway-Tool ist zu alt, um Preise auf dem Server zu bearbeiten");
        }
        if s["steuerbar"] != true {
            bail!("Im Giveaway-Tool sind die Steuerbefehle ausgeschaltet");
        }
        match v["aktion"].as_str().unwrap_or("") {
            "preise" => {
                if v["nr"] != s["nr"] {
                    bail!("Die Preisliste hat sich inzwischen geändert, bitte noch einmal");
                }
                let preise: Vec<Preis> = Vec::<Preis>::deserialize(&v["preise"])?
                    .into_iter()
                    .map(Preis::sauber)
                    .filter(|p| !p.name.is_empty())
                    .collect();
                if preise.len() > MAX_PREISE {
                    bail!("Mehr als {MAX_PREISE} Preise gehen nicht");
                }
                let text = v["text"].as_str().unwrap_or("").trim();
                let text: String = text.chars().take(300).collect();
                let soll: Vec<Value> = preise.iter().map(Preis::ohne_ort).collect();
                let befehl = json!({ "cmd": "prizes", "prizes": soll, "text": text });
                self.preise_senden(befehl, |d| {
                    d.text == text
                        && d.preise
                            .iter()
                            .map(Preis::ohne_ort)
                            .eq(soll.iter().cloned())
                })
                .await
            }
            "gewinner" => {
                let n = v["gewinner"].as_u64().unwrap_or(1).clamp(1, MAX_GEWINNER);
                self.preise_senden(json!({ "cmd": "winners", "n": n }), |d| d.gewinner == n)
                    .await
            }
            "assetsLaden" => {
                self.preise_senden(json!({ "cmd": "loadassets" }), |_| true)
                    .await
            }
            a => bail!("Unbekannte Aktion „{a}“ für „giveaway“"),
        }
    }
}

pub fn register(core: &CoreRef) {
    core.register_op(
        "giveaway.preise",
        "Preisliste des Giveaway-Tools {verbunden, bekannt, steuerbar, nr, preise, text, gewinner, eve, assets (Anzahl), assetsNr}.",
        |c, _| async move { Ok(c.preise_stand()) },
    );
    core.register_op(
        "giveaway.assets",
        "EVE-Assets, die das Giveaway-Tool geladen hat. {suche?} → {treffer, assets (höchstens 200)}",
        |c, v| async move { Ok(c.preise_assets(v["suche"].as_str().unwrap_or(""))) },
    );
    core.register_op(
        "giveaway.preiseAendern",
        "Preise im Giveaway-Tool ändern. {aktion: preise|gewinner|assetsLaden, preise?, text?, nr? (aus giveaway.preise), gewinner?}",
        |c, v| async move { c.preise_aendern(&v).await },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verbinde(c: &Core, seit: &str) {
        c.set_status("tools", json!({ GIVEAWAY: { "seit": seit } }));
    }

    fn meldung(preise: Value, assets: Option<Value>) -> Value {
        let mut v = json!({ "preise": preise, "text": "", "gewinner": 1, "steuerbar": true,
            "eve": { "eingerichtet": true, "verbunden": true, "charakter": "Pilot", "stand": "ok" } });
        if let Some(a) = assets {
            v["assets"] = a;
        }
        v
    }

    #[tokio::test]
    async fn stand_und_suche() {
        let c = crate::engine::tests::test_core();
        assert!(
            c.giveaway_preise_empfangen(&meldung(json!([]), None))
                .is_err()
        );
        verbinde(&c, "1");
        assert_eq!(c.preise_stand()["bekannt"], false);
        let assets = json!([
            { "item_id": 1, "type_id": 17715, "name": "Gila", "quantity": 1, "location": "Jita IV › Preis-Box" },
            { "item_id": 2, "type_id": 34, "name": "Tritanium", "quantity": 1000, "location": "Jita IV" },
            { "item_id": 3, "type_id": 34, "name": "Tritanium", "quantity": 5, "location": "Amarr" },
        ]);
        c.giveaway_preise_empfangen(&meldung(json!([]), Some(assets)))
            .unwrap();
        let s = c.preise_stand();
        assert_eq!((&s["assets"], &s["steuerbar"]), (&json!(3), &json!(true)));
        // Ohne neue Assets bleiben die alten
        c.giveaway_preise_empfangen(&meldung(json!([{ "name": "Gila", "quantity": 1 }]), None))
            .unwrap();
        let t = c.preise_stand();
        assert_eq!((&t["assets"], &t["assetsNr"]), (&json!(3), &s["assetsNr"]));
        assert_ne!(t["nr"], s["nr"]);
        assert_eq!(c.preise_assets("jita TRIT")["assets"][0]["item_id"], 2);
        assert_eq!(c.preise_assets("jita")["treffer"], 2);
        assert_eq!(c.preise_assets("")["treffer"], 3);
        // getrennt: nichts behalten
        c.giveaway_preise_vergessen();
        assert_eq!(c.preise_assets("")["treffer"], 0);
        assert_eq!(c.preise_stand()["bekannt"], false);
    }

    #[tokio::test]
    async fn aendern() {
        let c = crate::engine::tests::test_core();
        assert!(c.preise_aendern(&json!({})).await.is_err());
        verbinde(&c, "1");
        c.giveaway_preise_empfangen(&meldung(json!([]), None))
            .unwrap();
        let nr = c.preise_stand()["nr"].clone();
        // das Programm: antwortet erst mit altem, dann mit neuem Stand
        let mut rx = c.bus.subscribe();
        let tool = c.clone();
        let programm = tokio::spawn(async move {
            loop {
                let ev = rx.recv().await.unwrap();
                if ev.kind != "Custom" {
                    continue;
                }
                let g = &ev.data["giveaway"];
                tool.giveaway_preise_empfangen(&meldung(json!([]), None))
                    .unwrap();
                tokio::task::yield_now().await;
                let mut p = g["prizes"].clone();
                assert!(p[0].get("location").is_none(), "Ort geht nicht an alle");
                p[0]["location"] = json!("Jita");
                tool.giveaway_preise_empfangen(&meldung(p, None)).unwrap();
                break;
            }
        });
        let v = json!({ "aktion": "preise", "nr": nr, "text": " ", "preise": [
            { "name": " Gila ", "quantity": 0, "type_id": 17715, "item_id": 1, "location": "Jita" }, { "name": "  " }] });
        let s = c.preise_aendern(&v).await.unwrap();
        programm.await.unwrap();
        assert_eq!(
            s["preise"],
            json!([{ "name": "Gila", "quantity": 1, "type_id": 17715, "item_id": 1, "location": "Jita" }])
        );
        // von einem alten Stand aus
        assert!(c.preise_aendern(&v).await.is_err());
        // Steuerbefehle aus
        let mut m = meldung(json!([]), None);
        m["steuerbar"] = json!(false);
        c.giveaway_preise_empfangen(&m).unwrap();
        let e = c
            .preise_aendern(&json!({ "aktion": "assetsLaden" }))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("Steuerbefehle"));
    }
}
