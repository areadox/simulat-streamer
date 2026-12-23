//! Overlays und Soundboard von außen steuern (z. B. vom Stream Deck), ohne Weboberfläche.
//!
//! - Soundboard-Einträge stehen in `soundboard-overlay/soundboard.json`; abgespielt wird wie im
//!   Tab Soundboard per `General.Custom` mit `{areadox: "soundboard", …}`.
//! - Welche Overlays in „Alle Overlays zusammen“ sichtbar sind, steht in `overlay-szene.json`
//!   (`ebenen[].an`); die Seite liest die Datei alle 2 Sekunden.

use crate::{Core, CoreRef};
use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

const SBD: &str = "soundboard-overlay/soundboard.json";
const SZENE: &str = "overlay-szene.json";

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
        _ => pfad.to_string(),
    }
}

impl Core {
    async fn json_datei(&self, rel: &str) -> Result<Option<Value>> {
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
        let msg = json!({
            "areadox": "soundboard", "id": e["id"], "name": e["name"],
            "sound": e["sound"].as_str().unwrap_or(""), "bild": e["bild"].as_str().unwrap_or(""),
            "dauer": zahl("dauer", 0.0), "lautstaerke": zahl("lautstaerke", 1.0),
            "groesse": groesse,
            "text": e["text"].as_str().unwrap_or(""), "user": user,
        });
        self.broadcast_json(&msg.to_string());
        Ok(json!({ "name": e["name"] }))
    }

    /// Ebenen aus overlay-szene.json mit Namen
    pub async fn overlay_ebenen(&self) -> Result<Vec<Value>> {
        let d = self.json_datei(SZENE).await?.unwrap_or(Value::Null);
        Ok(d["ebenen"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let pfad = e["pfad"].as_str()?;
                Some(json!({ "pfad": pfad, "name": ebenen_name(pfad), "an": e["an"].as_bool() != Some(false) }))
            })
            .collect())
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
        let e = ebenen
            .iter_mut()
            .find(|e| e["pfad"].as_str() == Some(pfad))
            .ok_or_else(|| anyhow!("Overlay „{pfad}“ ist nicht in der Szene"))?;
        let neu = an.unwrap_or(e["an"].as_bool() == Some(false));
        e["an"] = json!(neu);
        let text = serde_json::to_string_pretty(&d)? + "\n";
        self.write_bytes(SZENE, text.as_bytes(), false).await?;
        Ok(neu)
    }
}

pub fn register(core: &CoreRef) {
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
    fn namen() {
        assert_eq!(ebenen_name("alert-overlay/follow-alert.html"), "Alerts");
        assert_eq!(
            ebenen_name("subathon-overlay/subathon-legende.html"),
            "Subathon-Legende"
        );
        assert_eq!(ebenen_name("eigene/szene.html"), "eigene/szene.html");
    }
}
