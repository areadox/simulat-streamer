//! Giveaway-Tool und Chat-Collection vom Server aus bedienen (Dashboard, Dienste, Actions, Stream Deck).
//!
//! Beide Programme melden, was passiert, als Code-Trigger (`giveaway_…`, `chatcollection_…`). Daraus
//! entsteht hier der Stand für die Anzeige, eine eigene Abfrage brauchen sie nicht. Befehle gehen als
//! `General.Custom` hinaus. Die Musik hat ihren eigenen Weg (sb-medien/src/musik.rs).

use crate::{Args, Core, CoreRef, Event};
use anyhow::{Result, bail};
use chrono::Utc;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::VecDeque;

pub const GIVEAWAY: &str = "giveaway_tool";
pub const SAMMLUNG: &str = "chat_collection";
const MAX_ZIEHUNGEN: usize = 20;
/// Das Giveaway-Tool lässt höchstens so viele Gewinner zu
pub(crate) const MAX_GEWINNER: u64 = 100;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Phase {
    /// seit das Programm verbunden ist, kam noch keine Meldung
    #[default]
    Unbekannt,
    Bereit,
    Offen,
    Auslosung,
    Gezogen,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Unbekannt => "unbekannt",
            Phase::Bereit => "bereit",
            Phase::Offen => "offen",
            Phase::Auslosung => "auslosung",
            Phase::Gezogen => "gezogen",
        }
    }
}

struct Gewinner {
    login: String,
    name: String,
    preis: String,
    /// `offen` = muss sich noch melden, `ok` = hat sich gemeldet, leer = nicht nötig
    claim: &'static str,
    /// Ende der Frist in ms, 0 = keine
    bis: i64,
}

#[derive(Default)]
struct Giveaway {
    phase: Phase,
    keyword: String,
    preis: String,
    /// Ende der Teilnahme in ms, 0 = von Hand
    ende: i64,
    teilnehmer: u64,
    gewinner: Vec<Gewinner>,
}

fn text(a: &Args, k: &str) -> String {
    let t = a.get(k).and_then(Value::as_str).unwrap_or("").trim();
    t.chars().take(200).collect()
}

fn zahl(a: &Args, k: &str) -> u64 {
    a.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// Zeitpunkt in `sekunden`, 0 bleibt 0
fn frist(jetzt: i64, sekunden: u64) -> i64 {
    if sekunden == 0 {
        0
    } else {
        jetzt + sekunden.min(1_000_000) as i64 * 1000
    }
}

impl Gewinner {
    fn neu(a: &Args, jetzt: i64) -> Self {
        let claim = a.get("claim") == Some(&json!(true));
        Gewinner {
            login: text(a, "userName"),
            name: text(a, "user"),
            preis: text(a, "prize"),
            claim: if claim { "offen" } else { "" },
            bis: if claim {
                frist(jetzt, zahl(a, "claimSeconds"))
            } else {
                0
            },
        }
    }
}

impl Giveaway {
    fn trigger(&mut self, was: &str, a: &Args, jetzt: i64) {
        match was {
            "open" => {
                *self = Giveaway {
                    phase: Phase::Offen,
                    keyword: text(a, "keyword"),
                    preis: text(a, "prize"),
                    ende: frist(jetzt, zahl(a, "duration")),
                    ..Default::default()
                }
            }
            "join" => {
                self.phase = Phase::Offen;
                self.teilnehmer = zahl(a, "participants");
            }
            "cancel" | "reset" => {
                *self = Giveaway {
                    phase: Phase::Bereit,
                    ..Default::default()
                }
            }
            "draw" => {
                self.phase = Phase::Auslosung;
                self.ende = 0;
                self.teilnehmer = zahl(a, "participants");
                self.gewinner.clear();
            }
            "winner" => {
                if zahl(a, "number") <= 1 {
                    self.gewinner.clear();
                }
                self.phase = Phase::Gezogen;
                self.teilnehmer = zahl(a, "participants");
                self.gewinner.push(Gewinner::neu(a, jetzt));
                self.gewinner.truncate(MAX_GEWINNER as usize);
            }
            "claimed" => {
                let login = text(a, "userName");
                if let Some(g) = self.gewinner.iter_mut().find(|g| g.login == login) {
                    (g.claim, g.bis) = ("ok", 0);
                }
            }
            "redraw" | "prize_expired" => {
                let alt = text(a, "oldUserName");
                let Some(i) = self.gewinner.iter().position(|g| g.login == alt) else {
                    return;
                };
                if was == "redraw" {
                    self.gewinner[i] = Gewinner::neu(a, jetzt);
                } else {
                    self.gewinner.remove(i);
                }
            }
            _ => {}
        }
    }

    fn json(&self) -> Value {
        json!({
            "phase": self.phase.name(), "keyword": self.keyword, "preis": self.preis,
            "ende": self.ende, "teilnehmer": self.teilnehmer,
            "gewinner": self.gewinner.iter().map(|g| json!({
                "login": g.login, "name": g.name, "preis": g.preis, "claim": g.claim, "bis": g.bis,
            })).collect::<Vec<_>>(),
        })
    }
}

/// Was die Programme gemeldet haben
#[derive(Default)]
pub struct Stand {
    /// Der Stand gilt nur für die Verbindung, die ihn gemeldet hat (`seit` aus dem Status): Was ein
    /// getrenntes Programm inzwischen tut, erfährt der Server nicht.
    giveaway: Mutex<(String, Giveaway)>,
    ziehungen: Mutex<VecDeque<Value>>,
}

/// Dauer, wie sie das Giveaway-Tool versteht: Minuten oder mm:ss. Es meldet Fehler nur bei sich.
fn dauer_ok(s: &str) -> bool {
    let ziffern = |t: &str| !t.is_empty() && t.len() <= 4 && t.bytes().all(|b| b.is_ascii_digit());
    match s.split_once(':') {
        Some((m, sek)) => ziffern(m) && ziffern(sek) && sek.parse::<u32>().is_ok_and(|x| x < 60),
        None => {
            s.len() <= 8
                && s.replace(',', ".")
                    .parse::<f64>()
                    .is_ok_and(|m| (0.0..10_000.0).contains(&m))
        }
    }
}

impl Core {
    /// `seit` der Verbindung eines eigenen Programms, `None` = nicht verbunden
    pub(crate) fn tool_seit(&self, id: &str) -> Option<String> {
        let s = self.status();
        let t = s.get("tools")?.get(id).filter(|t| !t.is_null())?;
        Some(t["seit"].as_str().unwrap_or("").to_string())
    }

    /// Einen Code-Trigger der beiden Programme auswerten
    pub(crate) fn fernsteuerung_trigger(&self, a: &Args) {
        let name = a.get("triggerName").and_then(Value::as_str).unwrap_or("");
        if let Some(was) = name.strip_prefix("giveaway_") {
            let seit = self.tool_seit(GIVEAWAY).unwrap_or_default();
            let mut g = self.fernsteuerung.giveaway.lock();
            if g.0 != seit {
                *g = (seit, Giveaway::default());
            }
            g.1.trigger(was, a, Utc::now().timestamp_millis());
        } else if name == "chatcollection_draw" {
            let mut l = self.fernsteuerung.ziehungen.lock();
            l.push_front(json!({
                "zeit": Utc::now().timestamp_millis(), "name": text(a, "user"), "item": text(a, "item"),
                "seltenheit": text(a, "rarity"), "shiny": a.get("shiny") == Some(&json!(true)),
                "neu": a.get("isNew") == Some(&json!(true)),
                "verschiedene": zahl(a, "unique"), "alle": zahl(a, "total"),
            }));
            l.truncate(MAX_ZIEHUNGEN);
        } else {
            return;
        }
        // Erst jetzt stimmt der Stand, darum ein eigenes Zeichen an die Weboberfläche
        self.bus
            .publish(Event::new("Tools", "Stand", Args::new()).internal());
    }

    fn giveaway_stand(&self) -> Value {
        let Some(seit) = self.tool_seit(GIVEAWAY) else {
            return json!({ "verbunden": false });
        };
        let g = self.fernsteuerung.giveaway.lock();
        let mut v = if g.0 == seit {
            g.1.json()
        } else {
            Giveaway::default().json()
        };
        v["verbunden"] = json!(true);
        // damit die Restzeit auch stimmt, wenn die Uhr im Browser anders geht
        v["jetzt"] = json!(Utc::now().timestamp_millis());
        v
    }

    /// `v`: `{keyword?, dauer?, gewinner?, login?}`, leere Felder nimmt das Programm aus seinen Einstellungen
    pub fn giveaway_steuern(&self, aktion: &str, v: &Value) -> Result<()> {
        let feld = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
        let mut b = match aktion {
            "umschalten" => json!({ "cmd": "toggle" }),
            "auslosen" => json!({ "cmd": "breach" }),
            "reset" => json!({ "cmd": "reset" }),
            "autoAn" => json!({ "cmd": "auto", "enabled": true }),
            "autoAus" => json!({ "cmd": "auto", "enabled": false }),
            "bestaetigen" | "neuZiehen" => {
                let login = feld("login").trim_start_matches('@').to_lowercase();
                if login.is_empty() {
                    bail!("Zuschauer fehlt");
                }
                json!({ "cmd": if aktion == "neuZiehen" { "reroll" } else { "claim" }, "login": login })
            }
            _ => bail!("Unbekannte Aktion „{aktion}“ für „giveaway“"),
        };
        if aktion == "umschalten" {
            let keyword = feld("keyword");
            if keyword.chars().count() > 60 || keyword.contains(char::is_whitespace) {
                bail!(
                    "Das Stichwort darf kein Leerzeichen haben und höchstens 60 Zeichen lang sein"
                );
            }
            let dauer = feld("dauer");
            if !dauer.is_empty() && !dauer_ok(&dauer) {
                bail!("Dauer „{dauer}“ verstehe ich nicht (Minuten oder mm:ss, z. B. 5 oder 2:30)");
            }
            b["keyword"] = json!(keyword);
            b["duration"] = json!(dauer);
            if let Some(n) = v["gewinner"].as_u64().filter(|n| *n > 0) {
                b["winners"] = json!(n.min(MAX_GEWINNER));
            }
        }
        if self.tool_seit(GIVEAWAY).is_none() {
            bail!("Das Giveaway-Tool ist nicht verbunden (Dienste → Meine Tools)");
        }
        self.broadcast_json(&json!({ "giveaway": b }).to_string());
        Ok(())
    }

    /// `aktion`: `ziehen` (mit Zuschauer), `test` oder `entfernen`
    pub fn sammlung_steuern(&self, aktion: &str, nutzer: &str) -> Result<()> {
        if aktion == "ziehen" && nutzer.is_empty() {
            bail!("Zuschauer fehlt");
        }
        if self.tool_seit(SAMMLUNG).is_none() {
            bail!("Die Chat-Collection ist nicht verbunden (Dienste → Meine Tools)");
        }
        self.broadcast_json(
            &json!({ "chatcollection": { "cmd": aktion, "login": nutzer } }).to_string(),
        );
        Ok(())
    }
}

pub fn register(core: &CoreRef) {
    core.register_op(
        "giveaway.stand",
        "Stand des Giveaway-Tools {verbunden, phase (unbekannt|bereit|offen|auslosung|gezogen), keyword, preis, ende, teilnehmer, gewinner}.",
        |c, _| async move { Ok(c.giveaway_stand()) },
    );
    core.register_op(
        "giveaway.steuern",
        "Giveaway-Tool steuern. {aktion: umschalten|auslosen|reset|autoAn|autoAus|bestaetigen|neuZiehen, keyword?, dauer? (Minuten oder mm:ss), gewinner?, login? (bestaetigen, neuZiehen)}",
        |c, v| async move {
            c.giveaway_steuern(v["aktion"].as_str().unwrap_or(""), &v)?;
            Ok(json!({ "ok": true }))
        },
    );
    core.register_op(
        "chatcollection.stand",
        "Die letzten Ziehungen der Chat-Collection. {verbunden, ziehungen}",
        |c, _| async move {
            let l = c.fernsteuerung.ziehungen.lock().clone();
            Ok(json!({ "verbunden": c.tool_seit(SAMMLUNG).is_some(), "ziehungen": l }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn melde(c: &Core, name: &str, mut v: Value) {
        v["triggerName"] = json!(name);
        c.fernsteuerung_trigger(v.as_object().unwrap());
    }

    fn verbinde(c: &Core, seit: &str) {
        c.set_status(
            "tools",
            json!({ GIVEAWAY: { "seit": seit }, SAMMLUNG: { "seit": seit } }),
        );
    }

    #[tokio::test]
    async fn giveaway_ablauf() {
        let c = crate::engine::tests::test_core();
        assert_eq!(c.giveaway_stand(), json!({ "verbunden": false }));
        verbinde(&c, "1");
        assert_eq!(c.giveaway_stand()["phase"], "unbekannt");
        melde(
            &c,
            "giveaway_open",
            json!({ "keyword": "!join", "duration": 60, "prize": "Key" }),
        );
        melde(&c, "giveaway_join", json!({ "participants": 3 }));
        let s = c.giveaway_stand();
        assert_eq!(
            (&s["phase"], &s["teilnehmer"], &s["preis"]),
            (&json!("offen"), &json!(3), &json!("Key"))
        );
        assert!(s["ende"].as_i64().unwrap() > Utc::now().timestamp_millis());
        melde(&c, "giveaway_draw", json!({ "participants": 3 }));
        assert_eq!(c.giveaway_stand()["phase"], "auslosung");
        for (i, n) in ["Anna", "Ben"].iter().enumerate() {
            melde(
                &c,
                "giveaway_winner",
                json!({ "user": n, "userName": n.to_lowercase(), "number": i + 1, "participants": 3,
                    "claim": true, "claimSeconds": 60 }),
            );
        }
        melde(&c, "giveaway_claimed", json!({ "userName": "anna" }));
        melde(
            &c,
            "giveaway_redraw",
            json!({ "oldUserName": "ben", "user": "Carl", "userName": "carl", "claim": false }),
        );
        let s = c.giveaway_stand();
        let l: Vec<_> = s["gewinner"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| (g["login"].as_str().unwrap(), g["claim"].as_str().unwrap()))
            .collect();
        assert_eq!(l, [("anna", "ok"), ("carl", "")]);
        melde(
            &c,
            "giveaway_prize_expired",
            json!({ "oldUserName": "carl" }),
        );
        assert_eq!(c.giveaway_stand()["gewinner"].as_array().unwrap().len(), 1);
        // neu verbunden: Der alte Stand kann überholt sein
        verbinde(&c, "2");
        assert_eq!(c.giveaway_stand()["phase"], "unbekannt");
        melde(&c, "giveaway_reset", json!({}));
        assert_eq!(c.giveaway_stand()["phase"], "bereit");
    }

    #[tokio::test]
    async fn giveaway_befehle() {
        let c = crate::engine::tests::test_core();
        assert!(c.giveaway_steuern("reset", &Value::Null).is_err());
        verbinde(&c, "1");
        let mut rx = c.bus.subscribe();
        let start = json!({ "keyword": "!los", "dauer": "2:30", "gewinner": 2 });
        for (aktion, v, soll) in [
            (
                "umschalten",
                start,
                json!({ "cmd": "toggle", "keyword": "!los", "duration": "2:30", "winners": 2 }),
            ),
            (
                "umschalten",
                Value::Null,
                json!({ "cmd": "toggle", "keyword": "", "duration": "" }),
            ),
            (
                "neuZiehen",
                json!({ "login": "@Anna" }),
                json!({ "cmd": "reroll", "login": "anna" }),
            ),
            (
                "autoAn",
                Value::Null,
                json!({ "cmd": "auto", "enabled": true }),
            ),
        ] {
            c.giveaway_steuern(aktion, &v).unwrap();
            assert_eq!(rx.recv().await.unwrap().data["giveaway"], soll);
        }
        for (aktion, v) in [
            ("umschalten", json!({ "dauer": "bald" })),
            ("umschalten", json!({ "keyword": "a b" })),
            ("bestaetigen", json!({})),
            ("quatsch", json!({})),
        ] {
            assert!(c.giveaway_steuern(aktion, &v).is_err(), "{aktion} {v}");
        }
    }

    #[test]
    fn dauer() {
        for gut in ["5", "2:30", "0", "1,5", "0:05"] {
            assert!(dauer_ok(gut), "{gut}");
        }
        for schlecht in ["5m", "1:99", ":30", "-1", "1:2:3", "NaN", "inf"] {
            assert!(!dauer_ok(schlecht), "{schlecht}");
        }
    }

    #[tokio::test]
    async fn letzte_ziehungen() {
        let c = crate::engine::tests::test_core();
        for i in 0..25 {
            melde(
                &c,
                "chatcollection_draw",
                json!({ "user": "Anna", "item": format!("Eumel {i}"), "isNew": true }),
            );
        }
        let s = c.call_op("chatcollection.stand", json!({})).await.unwrap();
        let l = s["ziehungen"].as_array().unwrap();
        assert_eq!(
            (l.len(), &l[0]["item"]),
            (MAX_ZIEHUNGEN, &json!("Eumel 24"))
        );
        assert_eq!(s["verbunden"], false);
        assert!(c.sammlung_steuern("test", "").is_err());
    }
}
