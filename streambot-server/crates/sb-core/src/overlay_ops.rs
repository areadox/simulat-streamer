//! Overlays und Soundboard von außen steuern (z. B. vom Stream Deck), ohne Weboberfläche.
//!
//! - Soundboard-Einträge stehen in `soundboard-overlay/soundboard.json`; abgespielt wird wie im
//!   Tab Soundboard per `General.Custom` mit `{areadox: "soundboard", …}`.
//! - Welche Overlays in „Alle Overlays zusammen“ sichtbar sind, steht in `overlay-szene.json`
//!   (`ebenen[].an`); die Seite liest die Datei alle 2 Sekunden.
//! - Roulette-Räder stehen in `roulette-overlay/einstellungen.json`; gedreht wird über die
//!   Action „Roulette“ mit dem Argument `rad`.

use crate::{Core, CoreRef};
use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

const SBD: &str = "soundboard-overlay/soundboard.json";
const SZENE: &str = "overlay-szene.json";
const ROULETTE: &str = "roulette-overlay/einstellungen.json";

/// feste Overlay-Aktionen: Kennung, Anzeigename, gesendete Nachricht
const AKTIONEN: &[(&str, &str, &str)] = &[
    (
        "werbung",
        "Werbung zeigen (nächste)",
        r#"{"areadox":"werbung"}"#,
    ),
    (
        "abspannStart",
        "Abspann starten",
        r#"{"areadox":"abspann","aktion":"start"}"#,
    ),
    (
        "abspannStop",
        "Abspann stoppen",
        r#"{"areadox":"abspann","aktion":"stop"}"#,
    ),
    (
        "soundboardStop",
        "Soundboard stoppen",
        r#"{"areadox":"soundboard","aktion":"stop"}"#,
    ),
];

/// lesbarer Name einer Overlay-Seite
pub fn ebenen_name(pfad: &str) -> String {
    let (ordner, datei) = pfad.split_once('/').unwrap_or(("", pfad));
    let datei = datei.trim_end_matches(".html");
    match (ordner, datei) {
        ("subathon-overlay", "subathon") => "Subathon-Timer".into(),
        ("subathon-overlay", "subathon-feuerwerk") => "Subathon-Feuerwerk".into(),
        ("subathon-overlay", "subathon-legende") => "Subathon-Legende".into(),
        ("alert-overlay", _) => "Alerts".into(),
        ("shoutout-overlay", _) => "Shoutout".into(),
        ("werbe-overlay", _) => "Werbung".into(),
        ("vip-overlay", _) => "VIP-Begrüßung".into(),
        ("abspann-overlay", _) => "Abspann".into(),
        ("sound-overlay", _) => "Sounds".into(),
        ("soundboard-overlay", _) => "Soundboard".into(),
        ("roulette-overlay", _) => "Roulette".into(),
        ("spielautomat-overlay", _) => "Spielautomat".into(),
        ("zaehler-overlay", _) => "Zähler".into(),
        ("chat-overlay", _) => "Chat".into(),
        ("maskottchen-overlay", _) => "Maskottchen".into(),
        ("eve-overlay", _) => "EVE-Charakter".into(),
        ("steam-overlay", "steam.html?nur=spiel") => "Steam: Spiel".into(),
        ("steam-overlay", "steam.html?nur=erfolg") => "Steam: Neuer Erfolg".into(),
        ("steam-overlay", _) => "Steam".into(),
        ("musik-overlay", _) => "Musik".into(),
        _ => pfad.to_string(),
    }
}

impl Core {
    pub(crate) async fn json_datei(&self, rel: &str) -> Result<Option<Value>> {
        Ok(match self.read_text(rel).await? {
            Some(t) => Some(
                serde_json::from_str(&t)
                    .map_err(|e| anyhow!("{rel} ist kein gültiges JSON: {e}"))?,
            ),
            None => None,
        })
    }

    async fn soundboard_eintraege(&self) -> Result<Vec<Value>> {
        let d = self.json_datei(SBD).await?.unwrap_or(Value::Null);
        Ok(d["eintraege"].as_array().cloned().unwrap_or_default())
    }

    /// eingeschaltete Soundboard-Einträge
    pub async fn soundboard_liste_an(&self) -> Result<Vec<Value>> {
        Ok(self
            .soundboard_eintraege()
            .await?
            .into_iter()
            .filter(|e| {
                e["an"].as_bool() != Some(false)
                    && (e["sound"].as_str().is_some_and(|s| !s.is_empty())
                        || e["bild"].as_str().is_some_and(|s| !s.is_empty()))
            })
            .collect())
    }

    /// Roulette-Rad drehen (Name oder ID, leer = erstes Rad)
    pub async fn roulette_drehen(
        self: &std::sync::Arc<Self>,
        rad: &str,
        user: &str,
    ) -> Result<Value> {
        let rad = rad.trim();
        let raeder = self.roulette_raeder().await?;
        if raeder.is_empty() {
            bail!("Noch kein Roulette eingerichtet");
        }
        let r = if rad.is_empty() {
            raeder[0].clone()
        } else {
            raeder
                .iter()
                .find(|r| r["id"].as_str() == Some(rad))
                .or_else(|| {
                    raeder.iter().find(|r| {
                        r["name"]
                            .as_str()
                            .is_some_and(|n| n.eq_ignore_ascii_case(rad))
                    })
                })
                .cloned()
                .ok_or_else(|| anyhow!("Das Rad „{rad}“ gibt es nicht"))?
        };
        let mut args = crate::event::Args::new();
        args.insert("rad".into(), r["id"].clone());
        args.insert("user".into(), json!(user));
        args.insert("__source".into(), json!("StreamDeck"));
        self.run_action("Roulette", args, false)
            .await
            .map_err(|e| anyhow!("{e} (Roulette einmal im Tab Overlays einrichten)"))?;
        Ok(json!({ "id": r["id"], "name": r["name"] }))
    }

    /// Soundboard-Eintrag nach ID oder Name abspielen
    pub async fn soundboard_abspielen(&self, wer: &str, user: &str) -> Result<Value> {
        let l = self.soundboard_eintraege().await?;
        let w = wer.trim();
        let e = l
            .iter()
            .find(|e| e["id"].as_str() == Some(w))
            .or_else(|| {
                l.iter().find(|e| {
                    e["name"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(w))
                })
            })
            .ok_or_else(|| anyhow!("Soundboard-Eintrag „{w}“ nicht gefunden"))?;
        let zahl = |k: &str, std: f64| {
            e[k].as_f64()
                .or_else(|| e[k].as_str().and_then(|s| s.parse().ok()))
                .unwrap_or(std)
        };
        let g = zahl("groesse", 100.0);
        let groesse = if g > 0.0 { g } else { 100.0 };
        let mut msg = json!({
            "areadox": "soundboard", "id": e["id"], "name": e["name"],
            "sound": e["sound"].as_str().unwrap_or(""), "bild": e["bild"].as_str().unwrap_or(""),
            "dauer": zahl("dauer", 0.0), "lautstaerke": zahl("lautstaerke", 1.0),
            "groesse": groesse,
            "text": e["text"].as_str().unwrap_or(""), "user": user,
        });
        // Darstellung (Position, Animation, Textfarbe) wie im Tab Soundboard
        for k in ["position", "animation", "textfarbe"] {
            if let Some(v) = e[k].as_str().filter(|v| !v.is_empty()) {
                msg[k] = json!(v);
            }
        }
        self.broadcast_json(&msg.to_string());
        Ok(json!({ "name": e["name"] }))
    }

    /// Räder des Roulettes (id, name); ältere Einstellungen kennen nur ein Rad
    pub async fn roulette_raeder(&self) -> Result<Vec<Value>> {
        let d = self.json_datei(ROULETTE).await?.unwrap_or(Value::Null);
        Ok(roulette_raeder(&d))
    }

    /// Ebenen aus overlay-szene.json mit Namen
    pub async fn overlay_ebenen(&self) -> Result<Vec<Value>> {
        let d = self.json_datei(SZENE).await?.unwrap_or(Value::Null);
        Ok(ebenen_liste(&d))
    }

    /// Ebene ein- oder ausschalten; `an` = None schaltet um. Ergebnis: neuer Zustand.
    pub async fn overlay_schalten(&self, pfad: &str, an: Option<bool>) -> Result<bool> {
        let mut d = self
            .json_datei(SZENE)
            .await?
            .ok_or_else(|| anyhow!("Noch keine Overlay-Szene: einmal den Tab Overlays öffnen"))?;
        let ebenen = d["ebenen"]
            .as_array_mut()
            .ok_or_else(|| anyhow!("overlay-szene.json hat keine Ebenen"))?;
        let neu = ebenen_schalten(ebenen, pfad, an)
            .ok_or_else(|| anyhow!("Overlay „{pfad}“ ist nicht in der Szene"))?;
        let text = serde_json::to_string_pretty(&d)? + "\n";
        self.write_bytes(SZENE, text.as_bytes(), false).await?;
        Ok(neu)
    }
}

/// Seite einer Ebene, die nur einen Teil davon zeigt (`zaehler.html?gruppe=z2` → `zaehler.html`)
fn ganze_seite(e: &Value) -> Option<&str> {
    Some(e["pfad"].as_str()?.split_once('?')?.0)
}

fn ist_an(e: &Value) -> bool {
    e["an"].as_bool() != Some(false)
}

/// Ebenen mit Namen. Ist eine Seite auf mehrere Ebenen verteilt, steht davor ein Eintrag für
/// alle zusammen; er behält den bisherigen Pfad, damit Stream-Deck-Tasten weiter funktionieren.
fn ebenen_liste(szene: &Value) -> Vec<Value> {
    let ebenen = szene["ebenen"].as_array().map_or(&[][..], |l| l);
    let mut aus: Vec<Value> = Vec::new();
    for e in ebenen {
        let Some(pfad) = e["pfad"].as_str() else {
            continue;
        };
        if let Some(seite) = ganze_seite(e)
            && !aus.iter().any(|x| x["pfad"] == seite)
        {
            let an = ebenen
                .iter()
                .any(|x| ganze_seite(x) == Some(seite) && ist_an(x));
            aus.push(json!({ "pfad": seite, "name": ebenen_name(seite), "an": an }));
        }
        let name = e["name"]
            .as_str()
            .map_or_else(|| ebenen_name(pfad), String::from);
        aus.push(json!({ "pfad": pfad, "name": name, "an": ist_an(e) }));
    }
    aus
}

/// Ebene (oder alle Teile einer Seite) schalten. Ergebnis: neuer Zustand, `None` = gibt es nicht.
fn ebenen_schalten(ebenen: &mut [Value], pfad: &str, an: Option<bool>) -> Option<bool> {
    let genau = ebenen.iter().any(|e| e["pfad"] == pfad);
    let mut ziele: Vec<&mut Value> = ebenen
        .iter_mut()
        .filter(|e| e["pfad"] == pfad || (!genau && ganze_seite(e) == Some(pfad)))
        .collect();
    if ziele.is_empty() {
        return None;
    }
    let neu = an.unwrap_or(!ziele.iter().any(|e| ist_an(e)));
    for e in &mut ziele {
        e["an"] = json!(neu);
    }
    Some(neu)
}

/// Räder aus den Roulette-Einstellungen (gleiche Regeln wie alleRaeder() in roulette.js)
pub fn roulette_raeder(d: &Value) -> Vec<Value> {
    let rad = |r: &Value| {
        let id = r["id"].as_str().unwrap_or("rad1");
        let name = r["name"]
            .as_str()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(id);
        json!({ "id": id, "name": name, "felder": r["felder"].as_array().map_or(0, |f| f.len()) })
    };
    match d["raeder"].as_array() {
        Some(l) => l.iter().filter(|r| r.is_object()).map(rad).collect(),
        None if d.is_object() => {
            let mut r = d.clone();
            r["id"] = json!("rad1");
            if r["name"].as_str().is_none() {
                r["name"] = json!("Roulette");
            }
            vec![rad(&r)]
        }
        None => vec![],
    }
}

pub fn register(core: &CoreRef) {
    core.register_op(
        "roulette.raeder",
        "Räder des Roulettes (id, name, felder).",
        |c, _p| async move { Ok(json!(c.roulette_raeder().await?)) },
    );
    core.register_op(
        "roulette.drehen",
        "Roulette-Rad drehen (Action „Roulette“). {rad (Name oder ID), user?}",
        |c, p| async move {
            c.roulette_drehen(
                p["rad"].as_str().unwrap_or(""),
                p["user"].as_str().unwrap_or(""),
            )
            .await
        },
    );
    core.register_op("soundboard.liste", "Einträge des Soundboards.", |c, _p| async move {
        Ok(json!(c
            .soundboard_eintraege()
            .await?
            .iter()
            .map(|e| json!({ "id": e["id"], "name": e["name"], "bild": e["bild"], "befehl": e["befehl"] }))
            .collect::<Vec<_>>()))
    });
    core.register_op(
        "soundboard.abspielen",
        "Soundboard-Eintrag abspielen. {eintrag (Name oder ID), user?}",
        |c, p| async move {
            let wer = p["eintrag"]
                .as_str()
                .or(p["id"].as_str())
                .or(p["name"].as_str())
                .unwrap_or("")
                .to_string();
            if wer.is_empty() {
                bail!("eintrag fehlt");
            }
            c.soundboard_abspielen(&wer, p["user"].as_str().unwrap_or(""))
                .await
        },
    );
    core.register_op(
        "overlays.ebenen",
        "Overlays in „Alle Overlays zusammen“ mit an/aus.",
        |c, _p| async move { Ok(json!(c.overlay_ebenen().await?)) },
    );
    core.register_op(
        "overlays.schalten",
        "Overlay in „Alle Overlays zusammen“ ein- oder ausblenden. {pfad, an? (leer = umschalten)}",
        |c, p| async move {
            let pfad = p["pfad"].as_str().unwrap_or("").to_string();
            let an = c.overlay_schalten(&pfad, p["an"].as_bool()).await?;
            Ok(json!({ "pfad": pfad, "an": an }))
        },
    );
    core.register_op(
        "overlays.aktionen",
        "Feste Overlay-Aktionen (Werbung, Abspann …).",
        |_c, _p| async move {
            Ok(json!(
                AKTIONEN
                    .iter()
                    .map(|(id, name, _)| json!({ "id": id, "name": name }))
                    .collect::<Vec<_>>()
            ))
        },
    );
    core.register_op(
        "overlays.aktion",
        "Overlay-Aktion auslösen. {aktion: werbung|abspannStart|abspannStop|soundboardStop}",
        |c, p| async move {
            let a = p["aktion"].as_str().unwrap_or("");
            let (_, _, msg) = AKTIONEN
                .iter()
                .find(|(id, _, _)| *id == a)
                .ok_or_else(|| anyhow!("Unbekannte Overlay-Aktion „{a}“"))?;
            c.broadcast_json(msg);
            Ok(Value::Null)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roulette_raeder_alt_und_neu() {
        let neu =
            json!({"raeder": [{"id": "a", "name": "Strafen", "felder": [1, 2]}, {"id": "b"}]});
        let l = roulette_raeder(&neu);
        assert_eq!(l[0], json!({"id": "a", "name": "Strafen", "felder": 2}));
        assert_eq!(l[1]["name"], "b");
        let alt = json!({"felder": [1, 2, 3]});
        assert_eq!(
            roulette_raeder(&alt),
            vec![json!({"id": "rad1", "name": "Roulette", "felder": 3})]
        );
        assert!(roulette_raeder(&Value::Null).is_empty());
    }

    #[test]
    fn geteilte_seite() {
        let mut d = json!({"ebenen": [
            {"pfad": "a/a.html"},
            {"pfad": "zaehler-overlay/zaehler.html?gruppe=z1", "name": "Zähler 1", "an": false},
            {"pfad": "zaehler-overlay/zaehler.html?gruppe=z2", "name": "Geld"}]});
        let namen: Vec<_> = ebenen_liste(&d)
            .iter()
            .map(|e| (e["name"].as_str().unwrap().to_string(), ist_an(e)))
            .collect();
        let soll = [
            ("a/a.html", true),
            ("Zähler", true),
            ("Zähler 1", false),
            ("Geld", true),
        ];
        assert_eq!(namen, soll.map(|(n, an)| (n.to_string(), an)));

        let l = d["ebenen"].as_array_mut().unwrap();
        let alle = "zaehler-overlay/zaehler.html";
        assert_eq!(ebenen_schalten(l, alle, None), Some(false));
        assert!(ist_an(&l[0]) && !ist_an(&l[1]) && !ist_an(&l[2]));
        assert_eq!(ebenen_schalten(l, alle, None), Some(true));
        assert!(ist_an(&l[1]) && ist_an(&l[2]));
        let einer = "zaehler-overlay/zaehler.html?gruppe=z1";
        assert_eq!(ebenen_schalten(l, einer, None), Some(false));
        assert!(!ist_an(&l[1]) && ist_an(&l[2]));
        assert_eq!(ebenen_schalten(l, "x.html", None), None);
    }

    #[test]
    fn namen() {
        assert_eq!(ebenen_name("alert-overlay/follow-alert.html"), "Alerts");
        assert_eq!(
            ebenen_name("subathon-overlay/subathon-legende.html"),
            "Subathon-Legende"
        );
        assert_eq!(ebenen_name("steam-overlay/steam.html"), "Steam");
        assert_eq!(
            ebenen_name("steam-overlay/steam.html?nur=erfolg"),
            "Steam: Neuer Erfolg"
        );
        assert_eq!(ebenen_name("eigene/szene.html"), "eigene/szene.html");
    }
}
