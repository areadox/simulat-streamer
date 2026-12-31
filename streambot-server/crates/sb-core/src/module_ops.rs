//! Overlay-Module steuern (Actions, Kanalpunkte, Stream Deck): Subathon, Alerts,
//! Shoutout, Maskottchen, Soundboard, Roulette, Overlays ein- und ausblenden …
//!
//! - `module.liste` nennt Module und ihre Aktionen (für Auswahllisten).
//! - `module.aktion {modul, aktion, wert?, user?}` führt eine Aktion aus.
//! - `subathon.stand` liefert die Restzeit; der Timer im Overlay schickt seinen Stand über den
//!   Subathon-Bus (General.Custom mit `subathon: 1`), den merkt sich der Server hier.
//! - Der letzte Raider wird für „Shoutout an letzten Raider“ gemerkt.

use crate::{Core, CoreRef};
use anyhow::{Result, anyhow, bail};
use chrono::Utc;
use serde_json::{Value, json};

const STAND: &str = "__subathonStand";
const RAIDER: &str = "__letzterRaider";

/// Eine Aktion eines Moduls. `name` und `wert` zeigt auch das Stream-Deck-Plugin.
struct Aktion {
    id: &'static str,
    name: &'static str,
    /// Hinweis für das Wertfeld (leer = kein Wert)
    wert: &'static str,
    /// Name in Actions und Kanalpunkten, falls er dort anders lautet
    anzeige: &'static str,
    /// Vorgabe für das Wertfeld in Actions und Kanalpunkten
    vorgabe: &'static str,
    /// Zuschauer, den das Overlay nennt: Vorgabe (`%user%` oder `%userName%`), leer = keiner
    nutzer: &'static str,
    /// Der Wert kommt aus einer Liste, siehe [`Core::modul_werte`]
    liste: bool,
}

const fn ak(id: &'static str, name: &'static str, wert: &'static str) -> Aktion {
    Aktion {
        id,
        name,
        wert,
        anzeige: "",
        vorgabe: "",
        nutzer: "",
        liste: false,
    }
}

impl Aktion {
    const fn anzeige(mut self, a: &'static str) -> Self {
        self.anzeige = a;
        self
    }
    const fn vorgabe(mut self, v: &'static str) -> Self {
        self.vorgabe = v;
        self
    }
    const fn nutzer(mut self, n: &'static str) -> Self {
        self.nutzer = n;
        self
    }
    const fn liste(mut self) -> Self {
        self.liste = true;
        self
    }
}

struct Modul {
    id: &'static str,
    name: &'static str,
    /// Seite des Overlays; gibt es sie nicht, ist es nicht installiert (leer = immer da)
    seite: &'static str,
    aktionen: &'static [Aktion],
}

const USER: &str = "%user%";
const ANZAHL: &str = "Anzahl, leer = Beispiel";

const MODULE: &[Modul] = &[
    Modul {
        id: "subathon",
        name: "Subathon-Timer",
        seite: "subathon-overlay/subathon.html",
        aktionen: &[
            ak("umschalten", "Start / Pause", ""),
            ak("start", "Start / Weiter", ""),
            ak("pause", "Pause", ""),
            ak("plus", "Zeit dazu", "Dauer, z. B. 5m oder 1h30m").vorgabe("5m"),
            ak("minus", "Zeit abziehen", "Dauer, z. B. 5m").vorgabe("5m"),
            ak("setzen", "Zeit setzen", "Dauer, z. B. 2h"),
            ak("happyAn", "Happy Hour an", "Faktor und Dauer, z. B. 2 30m").vorgabe("2 30m"),
            ak("happyAus", "Happy Hour aus", ""),
            ak("platzhalter", "Platzhalter statt Zeit", ""),
            ak("zeitZeigen", "Zeit wieder zeigen", ""),
            ak("ausblenden", "Ganz ausblenden", ""),
            ak("einblenden", "Wieder einblenden", ""),
            ak("finale", "Finale testen", "").anzeige("Finale zeigen (Feuerwerk)"),
            ak("reset", "Zurücksetzen (2× drücken)", "").anzeige("Zurücksetzen"),
        ],
    },
    Modul {
        id: "alerts",
        name: "Alerts",
        seite: "alert-overlay/follow-alert.html",
        aktionen: &[
            ak("follow", "Test: Follow", "")
                .anzeige("Follow-Alert")
                .nutzer(USER),
            ak("sub", "Test: Sub", "").anzeige("Sub-Alert").nutzer(USER),
            ak("resub", "Test: Resub", "Monate, leer = Beispiel")
                .anzeige("Resub-Alert")
                .nutzer(USER),
            ak("giftsub", "Test: Gift-Sub", "Empfänger, leer = Beispiel")
                .anzeige("Gift-Sub-Alert")
                .nutzer(USER),
            ak("giftbomb", "Test: Gift-Bombe", ANZAHL)
                .anzeige("Gift-Bomben-Alert")
                .nutzer(USER),
            ak("cheer", "Test: Bits", ANZAHL)
                .anzeige("Bits-Alert")
                .nutzer(USER),
            ak("raid", "Test: Raid", ANZAHL)
                .anzeige("Raid-Alert")
                .nutzer(USER),
            ak("spende", "Test: Spende", "Betrag, leer = Beispiel")
                .anzeige("Spenden-Alert")
                .nutzer(USER),
            ak("eigen", "Eigener Alert", "Name des eigenen Alerts")
                .nutzer(USER)
                .liste(),
        ],
    },
    Modul {
        id: "shoutout",
        name: "Shoutout",
        seite: "shoutout-overlay/shoutout.html",
        aktionen: &[
            ak("raider", "Shoutout an letzten Raider", ""),
            ak("kanal", "Shoutout an Kanal", "Kanalname").vorgabe("%input0%"),
        ],
    },
    Modul {
        id: "vip",
        name: "VIP-Begrüßung",
        seite: "vip-overlay/vip.html",
        aktionen: &[ak("test", "Test-Begrüßung", "")
            .anzeige("Zuschauer begrüßen")
            .nutzer("%userName%")],
    },
    Modul {
        id: "maskottchen",
        name: "Maskottchen",
        seite: "maskottchen-overlay/maskottchen.html",
        aktionen: &[
            ak("sagen", "Etwas sagen", "Text").vorgabe("Danke, %user%!"),
            ak("winken", "Winken", "").nutzer(USER),
            ak("tanzen", "Tanzen", "").nutzer(USER),
            ak("umarmen", "Umarmen", "").nutzer(USER),
            ak("brumm", "Brummen", "").nutzer(USER),
            ak("follow", "Neuen Freund begrüßen", "").nutzer(USER),
            ak("sub", "Über ein Abo jubeln", "").nutzer(USER),
            ak("raid", "Raid-Alarm", ANZAHL).nutzer(USER),
        ],
    },
    Modul {
        id: "soundboard",
        name: "Soundboard",
        seite: "soundboard-overlay/soundboard.html",
        aktionen: &[
            ak("abspielen", "Eintrag abspielen", "Name des Eintrags")
                .nutzer(USER)
                .liste(),
            ak("zufall", "Zufälliger Eintrag", "").nutzer(USER),
            ak("stop", "Alles stoppen", ""),
        ],
    },
    Modul {
        id: "sound",
        name: "Sounds",
        seite: "sound-overlay/sound.html",
        aktionen: &[ak("abspielen", "Sound abspielen", "Dateiname des Sounds").liste()],
    },
    Modul {
        id: "roulette",
        name: "Roulette",
        seite: "roulette-overlay/roulette.html",
        aktionen: &[ak("drehen", "Rad drehen", "Rad (Name), leer = erstes")
            .nutzer(USER)
            .liste()],
    },
    Modul {
        id: "spielautomat",
        name: "Spielautomat",
        seite: "spielautomat-overlay/spielautomat.html",
        aktionen: &[ak("probe", "Proberunde (ohne Punkte)", "").nutzer(USER)],
    },
    Modul {
        id: "werbung",
        name: "Werbung",
        seite: "werbe-overlay/werbung.html",
        aktionen: &[ak("zeigen", "Nächste Werbung zeigen", "")],
    },
    Modul {
        id: "abspann",
        name: "Abspann",
        seite: "abspann-overlay/abspann.html",
        aktionen: &[
            ak("start", "Abspann starten", ""),
            ak("stop", "Abspann stoppen", ""),
        ],
    },
    Modul {
        id: "zaehler",
        name: "Zähler",
        seite: "zaehler-overlay/zaehler.html",
        aktionen: &[ak("nullen", "Zähler seit Streamstart auf 0", "")],
    },
    Modul {
        id: "musik",
        name: "Musik (Jellyfin Stream Music)",
        seite: "",
        aktionen: &[
            ak("umschalten", "Play / Pause", ""),
            ak("start", "Abspielen", ""),
            ak("pause", "Pause", ""),
            ak("weiter", "Nächster Titel", ""),
            ak("zurueck", "Voriger Titel", ""),
            ak("lauter", "Lauter", ""),
            ak("leiser", "Leiser", ""),
            ak("wunsch", "Songwunsch", "Titel, z. B. Africa - Toto")
                .vorgabe("%rawInput%")
                .nutzer(USER),
            ak("wuenscheAn", "Songwünsche an", ""),
            ak("wuenscheAus", "Songwünsche aus", ""),
        ],
    },
    Modul {
        id: "vorlesen",
        name: "Vorlesen",
        seite: "",
        aktionen: &[
            ak("wechseln", "Zwischen Chat und Ereignissen wechseln", ""),
            ak("chat", "Ganzen Chat vorlesen", ""),
            ak("ereignisse", "Nur Ereignisse vorlesen", ""),
            ak("aus", "Vorlesen aus", ""),
            ak("stopp", "Ansage abbrechen", ""),
            ak("sagen", "Text vorlesen", "Text, z. B. Bitte trinken").vorgabe("%rawInput%"),
        ],
    },
    Modul {
        id: "giveaway",
        name: "Giveaway-Tool",
        seite: "",
        aktionen: &[
            ak("umschalten", "Starten / Schließen und auslosen", ""),
            ak("auslosen", "Jetzt auslosen", ""),
            ak("reset", "Zurücksetzen", ""),
            ak("autoAn", "Auto-Giveaway an", ""),
            ak("autoAus", "Auto-Giveaway aus", ""),
        ],
    },
    Modul {
        id: "chatcollection",
        name: "Chat-Collection",
        seite: "",
        aktionen: &[
            ak("ziehen", "Zuschauer zieht ein Item", "").nutzer("%userName%"),
            ak("test", "Test-Ziehung", ""),
            ak("entfernen", "Karte entfernen", ""),
        ],
    },
    Modul {
        id: "overlays",
        name: "Overlay ein-/ausblenden",
        seite: "",
        aktionen: &[
            ak("umschalten", "Umschalten", "Name des Overlays").liste(),
            ak("an", "Einblenden", "Name des Overlays").liste(),
            ak("aus", "Ausblenden", "Name des Overlays").liste(),
        ],
    },
];

/// Übrig gebliebener Platzhalter: Das Argument gibt es bei diesem Auslöser nicht.
fn ohne_platzhalter(s: &str) -> &str {
    let t = s.trim();
    let innen = t.strip_prefix('%').and_then(|x| x.strip_suffix('%'));
    match innen {
        Some(x) if !x.is_empty() && !x.contains(['%', ' ']) => "",
        _ => t,
    }
}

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
        nutzer: &str,
    ) -> Result<Value> {
        let wert = ohne_platzhalter(wert);
        let nutzer = ohne_platzhalter(nutzer);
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
            ("alerts", "eigen") => {
                // Die Action kennt Profilbild und Chatnachricht des Alerts
                let l = self.eigene_alerts().await?;
                let (key, _) = l
                    .iter()
                    .find(|(k, n)| k == wert || n.eq_ignore_ascii_case(wert))
                    .ok_or_else(|| anyhow!("Den eigenen Alert „{wert}“ gibt es nicht"))?;
                let mut args = crate::event::Args::new();
                args.insert("alertEigen".into(), json!(key));
                if !nutzer.is_empty() {
                    args.insert("user".into(), json!(nutzer));
                    let login = nutzer.trim_start_matches('@').to_lowercase();
                    args.insert("userName".into(), json!(login));
                }
                self.run_action("Alerts Eigene", args, false).await?;
            }
            ("alerts", typ) => {
                let mut m = match typ {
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
                if !nutzer.is_empty() {
                    m["user"] = json!(nutzer);
                    if let Some(o) = m.as_object_mut() {
                        o.remove("nachricht");
                    }
                }
                if !wert.is_empty() {
                    m[if typ == "giftsub" { "recipient" } else { "amount" }] = json!(wert);
                }
                m["areadox"] = json!("alert");
                m["type"] = json!(typ);
                m["test"] = json!(true);   // auch zeigen, wenn dieser Alert sonst ausgeschaltet ist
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
                return self.soundboard_abspielen(&id, nutzer).await;
            }
            ("soundboard", "abspielen") => return self.soundboard_abspielen(wert, nutzer).await,
            ("sound", "abspielen") => {
                if wert.is_empty() {
                    bail!("Kein Sound gewählt");
                }
                return self.call_op("sound.play", json!({ "file": wert })).await;
            }
            ("zaehler", "nullen") => return self.call_op("zaehler.nullen", json!({})).await,
            ("musik", "wunsch") => {
                if wert.is_empty() {
                    bail!("Titel fehlt");
                }
                let v = json!({ "text": wert, "user": nutzer, "antworten": true });
                return self.call_op("musik.wunsch", v).await;
            }
            ("vorlesen", "sagen") => return self.call_op("vorlesen.sagen", json!({ "text": wert })).await,
            ("vorlesen", "stopp") => return self.call_op("vorlesen.stopp", json!({})).await,
            ("vorlesen", _) => return self.call_op("vorlesen.schalten", json!({ "modus": aktion })).await,
            ("musik", _) => return self.call_op("musik.steuern", json!({ "aktion": aktion })).await,
            ("maskottchen", "sagen") => {
                if wert.is_empty() {
                    bail!("Text fehlt");
                }
                self.broadcast_json(&json!({ "areadox": "maskottchen", "text": wert }).to_string())
            }
            ("maskottchen", "winken" | "tanzen" | "umarmen" | "brumm" | "follow" | "sub" | "raid") => {
                let mut m = json!({ "areadox": "maskottchen", "aktion": aktion });
                if !nutzer.is_empty() {
                    m["name"] = json!(nutzer);
                }
                if let Ok(n) = wert.parse::<u32>() {
                    m["anzahl"] = json!(n);
                }
                self.broadcast_json(&m.to_string())
            }
            ("overlays", "umschalten" | "an" | "aus") => {
                // vom Stream Deck kommt der Name statt des Pfads
                let l = self.overlay_ebenen().await?;
                let pfad = l
                    .iter()
                    .find(|e| e["pfad"] == wert)
                    .or_else(|| {
                        l.iter().find(|e| {
                            e["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(wert))
                        })
                    })
                    .and_then(|e| e["pfad"].as_str())
                    .unwrap_or(wert);
                let soll = (aktion != "umschalten").then_some(aktion == "an");
                let an = self.overlay_schalten(pfad, soll).await?;
                return Ok(json!({ "pfad": pfad, "an": an }));
            }
            // eigenes Programm auf dem Streaming-PC, siehe `ToolAnmelden` im WebSocket-Server
            ("chatcollection", "ziehen" | "test" | "entfernen") => self.sammlung_steuern(aktion, nutzer)?,
            ("giveaway", _) => self.giveaway_steuern(aktion, &json!({ "login": nutzer }))?,
            ("roulette", "drehen") => {
                return self.roulette_drehen(wert, nutzer).await;
            }
            ("spielautomat", "probe") => {
                let mut args = crate::event::Args::new();
                args.insert("probe".into(), json!(true));
                if !nutzer.is_empty() {
                    args.insert("user".into(), json!(nutzer));
                }
                self.run_action("Spielautomat", args, false).await?;
            }
            ("vip", "test") if !nutzer.is_empty() => {
                // Die Action holt Name und Profilbild
                let mut args = crate::event::Args::new();
                args.insert("vipLogin".into(), json!(nutzer));
                self.run_action("VIP Begrüßung", args, false).await?;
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

    /// eingeschaltete eigene Alerts aus alerts.json (Schlüssel, Name)
    async fn eigene_alerts(&self) -> Result<Vec<(String, String)>> {
        let d = self
            .json_datei("alert-overlay/alerts.json")
            .await?
            .unwrap_or(Value::Null);
        Ok(d["alerts"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, a)| k.starts_with("eigen_") && a["aktiv"] != false)
            .map(|(k, a)| (k.clone(), a["name"].as_str().unwrap_or(k).to_string()))
            .collect())
    }

    /// Auswahl für das Wertfeld einer Aktion: Paare aus Wert und Name
    async fn modul_werte(
        self: &std::sync::Arc<Self>,
        modul: &str,
    ) -> Result<Vec<(String, String)>> {
        let paare = |l: Vec<Value>, wert: &str| {
            l.iter()
                .filter_map(|e| {
                    let w = e[wert].as_str().or(e["name"].as_str())?;
                    Some((w.to_string(), e["name"].as_str().unwrap_or(w).to_string()))
                })
                .collect()
        };
        Ok(match modul {
            "alerts" => self.eigene_alerts().await?,
            "soundboard" => paare(self.soundboard_liste_an().await?, "id"),
            "roulette" => paare(self.roulette_raeder().await?, "id"),
            "overlays" => paare(self.overlay_ebenen().await?, "pfad"),
            "sound" => {
                let l = self.call_op("sound.list", json!({})).await?;
                l.as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str())
                    .map(|x| {
                        (
                            x.into(),
                            x.trim_start_matches("sound-overlay/sounds/").into(),
                        )
                    })
                    .collect()
            }
            _ => vec![],
        })
    }

    async fn modul_liste(self: &std::sync::Arc<Self>, mit_werten: bool) -> Value {
        let mut aus = Vec::new();
        for m in MODULE {
            let mut aktionen = Vec::new();
            for a in m.aktionen {
                let anzeige = if a.anzeige.is_empty() {
                    a.name
                } else {
                    a.anzeige
                };
                let mut x = json!({ "id": a.id, "name": a.name, "wert": a.wert });
                if mit_werten {
                    x["anzeige"] = json!(anzeige);
                    x["hinweis"] = json!(a.wert);
                    x["vorgabe"] = json!(a.vorgabe);
                    x["nutzer"] = json!(a.nutzer);
                    if a.liste {
                        // eine kaputte Datei soll die übrigen Aktionen nicht mitreißen
                        let l = self.modul_werte(m.id).await.unwrap_or_default();
                        x["werte"] = json!(l);
                    }
                }
                aktionen.push(x);
            }
            let mut x = json!({ "id": m.id, "name": m.name, "aktionen": aktionen });
            if mit_werten {
                x["anzeige"] = json!(m.name);
                x["installiert"] =
                    json!(m.seite.is_empty() || self.path_exists(m.seite).await.is_ok_and(|p| p.0));
            }
            aus.push(x);
        }
        json!(aus)
    }
}

/// Merkt sich Subathon-Stand, letzten Raider und den Stand der eigenen Programme (läuft im Hintergrund)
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
                ("Custom", "CodeTrigger") => core.fernsteuerung_trigger(&ev.args),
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
    core.register_op(
        "module.liste",
        "Overlay-Module und ihre Aktionen. {werte? (true = mit Auswahllisten)}",
        |c, p| async move { Ok(c.modul_liste(p["werte"] == true).await) },
    );
    core.register_op(
        "module.aktion",
        "Aktion eines Overlay-Moduls ausführen. {modul, aktion, wert?, user?}",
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
            c.modul_aktion(&s("modul"), &s("aktion"), &s("wert"), &s("user"))
                .await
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
    fn platzhalter_ohne_argument() {
        assert_eq!(ohne_platzhalter("%user%"), "");
        assert_eq!(ohne_platzhalter(" Anna "), "Anna");
        assert_eq!(ohne_platzhalter("50% von 100%"), "50% von 100%");
        assert_eq!(ohne_platzhalter("%a% und %b%"), "%a% und %b%");
    }

    #[tokio::test]
    async fn aktionen_senden() {
        let core = crate::engine::tests::test_core();
        let mut rx = core.bus.subscribe();
        for (modul, aktion, wert, user, soll) in [
            (
                "alerts",
                "raid",
                "7",
                "Anna",
                json!({ "type": "raid", "user": "Anna", "amount": "7" }),
            ),
            (
                "alerts",
                "follow",
                "",
                "%user%",
                json!({ "type": "follow", "user": "NightCityRunner" }),
            ),
            (
                "maskottchen",
                "sagen",
                "Hallo",
                "",
                json!({ "areadox": "maskottchen", "text": "Hallo" }),
            ),
            (
                "maskottchen",
                "winken",
                "",
                "Anna",
                json!({ "aktion": "winken", "name": "Anna" }),
            ),
            (
                "subathon",
                "plus",
                "5m",
                "",
                json!({ "cmd": "add", "arg": 300_000 }),
            ),
        ] {
            core.modul_aktion(modul, aktion, wert, user).await.unwrap();
            let d = rx.recv().await.unwrap().data.clone();
            for (k, v) in soll.as_object().unwrap() {
                assert_eq!(&d[k], v, "{modul}.{aktion}: {d}");
            }
        }
    }

    /// Jede angebotene Aktion muss es geben.
    #[tokio::test]
    async fn liste_passt_zu_aktionen() {
        let core = crate::engine::tests::test_core();
        for m in MODULE {
            for a in m.aktionen {
                if let Err(e) = core.modul_aktion(m.id, a.id, "", "").await {
                    let e = e.to_string();
                    assert!(
                        !e.contains("Unbekannte Aktion") && !e.starts_with("Alert „"),
                        "{}.{}: {e}",
                        m.id,
                        a.id
                    );
                }
            }
        }
    }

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
