//! Overlay-Module von außen steuern (Stream Deck): Subathon, Alerts, Shoutout, Werbung, Abspann,
//! Soundboard, Roulette, VIP-Begrüßung.
//!
//! - `module.liste` nennt Module und ihre Aktionen (für Auswahllisten).
//! - `module.aktion {modul, aktion, wert?}` führt eine Aktion aus.
//! - `subathon.stand` liefert die Restzeit; der Timer im Overlay schickt seinen Stand über den
//!   Subathon-Bus (General.Custom mit `subathon: 1`), den merkt sich der Server hier.
//! - Der letzte Raider wird für „Shoutout an letzten Raider“ gemerkt.

use crate::{Core, CoreRef};
use anyhow::{Result, anyhow, bail};
use chrono::Utc;
use serde_json::{Value, json};

const STAND: &str = "__subathonStand";
const RAIDER: &str = "__letzterRaider";

/// Modul, Name, Aktionen (Kennung, Name, Hinweis für das Wertfeld – leer = kein Wert)
type Aktionen = &'static [(&'static str, &'static str, &'static str)];
const MODULE: &[(&str, &str, Aktionen)] = &[
    (
        "subathon",
        "Subathon-Timer",
        &[
            ("umschalten", "Start / Pause", ""),
            ("start", "Start / Weiter", ""),
            ("pause", "Pause", ""),
            ("plus", "Zeit dazu", "Dauer, z. B. 5m oder 1h30m"),
            ("minus", "Zeit abziehen", "Dauer, z. B. 5m"),
            ("setzen", "Zeit setzen", "Dauer, z. B. 2h"),
            ("happyAn", "Happy Hour an", "Faktor und Dauer, z. B. 2 30m"),
            ("happyAus", "Happy Hour aus", ""),
            ("platzhalter", "Platzhalter statt Zeit", ""),
            ("zeitZeigen", "Zeit wieder zeigen", ""),
            ("ausblenden", "Ganz ausblenden", ""),
            ("einblenden", "Wieder einblenden", ""),
            ("finale", "Finale testen", ""),
            ("reset", "Zurücksetzen (2× drücken)", ""),
        ],
    ),
    (
        "alerts",
        "Alerts",
        &[
            ("follow", "Test: Follow", ""),
            ("sub", "Test: Sub", ""),
            ("resub", "Test: Resub", ""),
            ("giftsub", "Test: Gift-Sub", ""),
            ("giftbomb", "Test: Gift-Bombe", ""),
            ("cheer", "Test: Bits", ""),
            ("raid", "Test: Raid", ""),
            ("spende", "Test: Spende", ""),
        ],
    ),
    (
        "shoutout",
        "Shoutout",
        &[
            ("raider", "Shoutout an letzten Raider", ""),
            ("kanal", "Shoutout an Kanal", "Kanalname"),
        ],
    ),
    (
        "werbung",
        "Werbung",
        &[("zeigen", "Nächste Werbung zeigen", "")],
    ),
    (
        "abspann",
        "Abspann",
        &[
            ("start", "Abspann starten", ""),
            ("stop", "Abspann stoppen", ""),
        ],
    ),
    (
        "soundboard",
        "Soundboard",
        &[
            ("zufall", "Zufälliger Eintrag", ""),
            ("stop", "Alles stoppen", ""),
        ],
    ),
    (
        "roulette",
        "Roulette",
        &[("drehen", "Rad drehen", "Rad (Name), leer = erstes")],
    ),
    ("vip", "VIP-Begrüßung", &[("test", "Test-Begrüßung", "")]),
];

/// Dauer lesen: „5m“, „1h30m“, „90s“, „1:30:00“, „45“ (= Minuten). Ergebnis in Millisekunden.
pub fn dauer_ms(text: &str) -> Option<i64> {
    let t = text.trim().to_lowercase().replace(' ', "");
    if t.is_empty() {
        return None;
    }
    if t.contains(':') {
        let teile: Vec<i64> = t
            .split(':')
            .map(|x| x.parse().ok())
            .collect::<Option<_>>()?;
        let s = teile.iter().fold(0i64, |a, x| a * 60 + x);
        return Some(s * 1000);
    }
    if let Ok(m) = t.replace(',', ".").parse::<f64>() {
        return Some((m * 60_000.0).round() as i64);
    }
    let (mut summe, mut zahl) = (0f64, String::new());
    for ch in t.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == ',' {
            zahl.push(if ch == ',' { '.' } else { ch });
            continue;
        }
        let faktor = match ch {
            'h' => 3_600_000.0,
            's' => 1000.0,
            'm' => 60_000.0,
            'd' => 86_400_000.0,
            _ => return None,
        };
        summe += zahl.parse::<f64>().ok()? * faktor;
        zahl.clear();
    }
    if !zahl.is_empty() {
        return None;
    }
    Some(summe.round() as i64)
}

/// Bus-Paket an das Subathon-Overlay (gleiches Format wie das Dock)
fn subathon_paket(typ: &str, cmd: Option<(&str, Value)>) -> String {
    let id = format!(
        "streambot-{}-{}",
        Utc::now().timestamp_millis(),
        rand::random::<u32>()
    );
    let mut p = json!({ "subathon": 1, "_id": id, "_from": "streambot-server", "type": typ });
    if let Some((c, a)) = cmd {
        p["cmd"] = json!(c);
        p["arg"] = a;
    }
    p.to_string()
}

impl Core {
    fn subathon_befehl(&self, cmd: &str, arg: Value) {
        self.broadcast_json(&subathon_paket("cmd", Some((cmd, arg))));
    }

    /// letzter bekannter Stand des Subathon-Timers
    pub fn subathon_stand(&self) -> Value {
        let Some(s) = self.store.get_global(STAND, false) else {
            return json!({ "bekannt": false });
        };
        let jetzt = Utc::now().timestamp_millis();
        let erhalten = s["erhalten"].as_i64().unwrap_or(0);
        let alter = jetzt - erhalten;
        let st = &s["state"];
        let status = st["status"].as_str().unwrap_or("idle").to_string();
        // Restzeit: läuft der Timer, zählt sie seit dem Empfang weiter herunter
        let rest = if status == "running" {
            let ende = st["endsAt"].as_i64().unwrap_or(0);
            let damals = s["now"].as_i64().unwrap_or(ende);
            (ende - damals - alter).max(0)
        } else {
            st["remainingMs"].as_i64().unwrap_or(0)
        };
        json!({
            "bekannt": alter < 120_000,
            "status": status,
            "restMs": rest,
            "multiplikator": st["multiplier"].as_f64().unwrap_or(1.0),
            "platzhalter": st["hidden"].as_bool().unwrap_or(false),
            "unsichtbar": st["invisible"].as_bool().unwrap_or(false),
            "alterMs": alter,
        })
    }

    pub async fn modul_aktion(
        self: &std::sync::Arc<Self>,
        modul: &str,
        aktion: &str,
        wert: &str,
    ) -> Result<Value> {
        let wert = wert.trim();
        let dauer = || {
            dauer_ms(wert).ok_or_else(|| {
                anyhow!("Dauer „{wert}“ verstehe ich nicht (z. B. 5m, 1h30m, 1:30:00)")
            })
        };
        match (modul, aktion) {
            ("subathon", "umschalten") => {
                let s = self.subathon_stand();
                let cmd = if s["status"] == "running" { "pause" } else { "start" };
                self.subathon_befehl(cmd, Value::Null);
            }
            ("subathon", "start" | "pause" | "finale" | "reset") => self.subathon_befehl(aktion, Value::Null),
            ("subathon", "plus") => self.subathon_befehl("add", json!(dauer()?)),
            ("subathon", "minus") => self.subathon_befehl("add", json!(-dauer()?)),
            ("subathon", "setzen") => self.subathon_befehl("set", json!(dauer()?)),
            ("subathon", "happyAn") => {
                let mut teile = wert.split_whitespace();
                let f: f64 = teile.next().unwrap_or("2").replace(',', ".").parse().map_err(|_| anyhow!("Faktor fehlt, z. B. 2 30m"))?;
                let ms = teile.next().and_then(dauer_ms).unwrap_or(0);
                self.subathon_befehl("happy", json!({ "factor": f, "ms": ms }));
            }
            ("subathon", "happyAus") => self.subathon_befehl("happy", json!({ "factor": 1 })),
            ("subathon", "platzhalter") => self.subathon_befehl("hide", json!(true)),
            ("subathon", "zeitZeigen") => self.subathon_befehl("hide", json!(false)),
            ("subathon", "ausblenden") => self.subathon_befehl("invisible", json!(true)),
            ("subathon", "einblenden") => self.subathon_befehl("invisible", json!(false)),
            ("alerts", typ) => {
                let daten = match typ {
                    "follow" => json!({ "user": "NightCityRunner" }),
                    "sub" => json!({ "user": "Chromefox", "tier": "1" }),
                    "resub" => json!({ "user": "V_the_Merc", "amount": 14, "tier": "prime" }),
                    "giftsub" => json!({ "user": "Glitch_Queen_2077", "recipient": "NightCityRunner", "tier": "1" }),
                    "giftbomb" => json!({ "user": "Arasaka_Exec", "amount": 10, "tier": "1" }),
                    "cheer" => json!({ "user": "WortgewandtPro", "amount": 500 }),
                    "raid" => json!({ "user": "NetwatchAgent", "amount": 42 }),
                    "spende" => json!({ "user": "Corpo_Sponsor", "amount": "10", "nachricht": "Weiter so!" }),
                    _ => bail!("Alert „{typ}“ gibt es nicht"),
                };
                let mut m = daten;
                m["areadox"] = json!("alert");
                m["type"] = json!(typ);
                m["test"] = json!(true);
                self.broadcast_json(&m.to_string());
            }
            ("shoutout", "raider" | "kanal") => {
                let login = if aktion == "raider" {
                    self.store
                        .get_global(RAIDER, false)
                        .and_then(|v| v.as_str().map(String::from))
                        .ok_or_else(|| anyhow!("Seit dem Start des Servers hat noch niemand geraidet"))?
                } else {
                    wert.trim_start_matches('@').to_lowercase()
                };
                if login.is_empty() {
                    bail!("Kanalname fehlt");
                }
                let mut args = crate::event::Args::new();
                args.insert("command".into(), json!("!so"));
                args.insert("input0".into(), json!(login));
                args.insert("rawInput".into(), json!(login));
                args.insert("__source".into(), json!("StreamDeck"));
                self.run_action("Shoutout", args, false)
                    .await
                    .map_err(|e| anyhow!("{e} (Shoutout-Overlay im Tab Overlays installieren)"))?;
                return Ok(json!({ "login": login }));
            }
            ("werbung", "zeigen") => self.broadcast_json(r#"{"areadox":"werbung"}"#),
            ("abspann", "start" | "stop") => {
                self.broadcast_json(&json!({ "areadox": "abspann", "aktion": aktion }).to_string())
            }
            ("soundboard", "stop") => self.broadcast_json(r#"{"areadox":"soundboard","aktion":"stop"}"#),
            ("soundboard", "zufall") => {
                let l = self.soundboard_liste_an().await?;
                if l.is_empty() {
                    bail!("Im Soundboard ist noch kein Eintrag");
                }
                let e = &l[rand::random::<u32>() as usize % l.len()];
                let id = e["id"].as_str().or(e["name"].as_str()).unwrap_or("").to_string();
                return self.soundboard_abspielen(&id, "").await;
            }
            ("roulette", "drehen") => {
                return self.roulette_drehen(wert, "").await;
            }
            ("vip", "test") => self.broadcast_json(
                &json!({ "areadox": "vip", "login": "glitch_queen", "name": "Glitch_Queen", "avatar": "",
                    "nachricht": "Test vom Stream Deck", "test": true })
                .to_string(),
            ),
            _ => bail!("Unbekannte Aktion „{aktion}“ für „{modul}“"),
        }
        Ok(json!({ "ok": true }))
    }
}

/// Merkt sich Subathon-Stand und letzten Raider (läuft im Hintergrund)
pub fn spawn(core: CoreRef) {
    let mut rx = core.bus.subscribe();
    let c = core.clone();
    c.spawn_task(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            match (ev.source.as_str(), ev.kind.as_str()) {
                ("General", "Custom") if ev.data["subathon"] == 1 && ev.data["type"] == "state" => {
                    let mut s = json!({
                        "state": ev.data["state"].clone(),
                        "now": ev.data["state"]["now"].clone(),
                        "erhalten": Utc::now().timestamp_millis(),
                    });
                    if s["now"].is_null() {
                        s["now"] = s["erhalten"].clone();
                    }
                    let _ = core.store.set_global(STAND, s, false);
                }
                ("Twitch", "Raid") => {
                    let login = ev
                        .args
                        .get("userName")
                        .or(ev.args.get("user"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if !login.is_empty() {
                        let _ = core
                            .store
                            .set_global(RAIDER, json!(login.to_lowercase()), false);
                    }
                }
                _ => {}
            }
        }
    });
}

pub fn register(core: &CoreRef) {
    core.register_op("module.liste", "Overlay-Module und ihre Aktionen (für das Stream Deck).", |_c, _p| async move {
        Ok(json!(MODULE
            .iter()
            .map(|(id, name, aktionen)| json!({
                "id": id, "name": name,
                "aktionen": aktionen.iter().map(|(a, n, w)| json!({ "id": a, "name": n, "wert": w })).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>()))
    });
    core.register_op(
        "module.aktion",
        "Aktion eines Overlay-Moduls ausführen. {modul, aktion, wert?}",
        |c, p| async move {
            let s = |k: &str| {
                p[k].as_str().map(String::from).unwrap_or_else(|| {
                    if p[k].is_null() {
                        String::new()
                    } else {
                        p[k].to_string()
                    }
                })
            };
            c.modul_aktion(&s("modul"), &s("aktion"), &s("wert")).await
        },
    );
    core.register_op(
        "subathon.stand",
        "Stand des Subathon-Timers {bekannt, status, restMs, multiplikator}. Fragt das Overlay neu, wenn der Stand alt ist.",
        |c, _p| async move {
            let s = c.subathon_stand();
            if s["alterMs"].as_i64().is_none_or(|a| a > 20_000) {
                c.broadcast_json(&subathon_paket("sync", None));
            }
            Ok(s)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dauer_lesen() {
        assert_eq!(dauer_ms("5m"), Some(300_000));
        assert_eq!(dauer_ms("1h30m"), Some(5_400_000));
        assert_eq!(dauer_ms("90s"), Some(90_000));
        assert_eq!(dauer_ms("1:30:00"), Some(5_400_000));
        assert_eq!(dauer_ms("10"), Some(600_000));
        assert_eq!(dauer_ms("1,5h"), Some(5_400_000));
        assert_eq!(dauer_ms("abc"), None);
        assert_eq!(dauer_ms(""), None);
    }
}
