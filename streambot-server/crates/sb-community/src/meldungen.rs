//! Meldungen: eine Nachricht an mehrere Ziele auf einmal schicken, sofort oder zu einer Uhrzeit.
//!
//! Ein Ziel hat eine ID der Form `<art>:<name>`:
//! - `webhook:<Name>`  Discord-Webhook aus Community → Discord
//! - `bot:<Kanal-ID>`  Discord-Kanal über den eigenen Bot
//!
//! Weitere Plattformen (Instagram, Bluesky …) bekommen später eine eigene Art; dafür müssen nur
//! `ziele()` und `an_ziel()` erweitert werden.

use anyhow::{Result, anyhow, bail};
use sb_core::CoreRef;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

const KEY: &str = "meldungen";
const VERLAUF_MAX: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Meldung {
    /// Text der Nachricht
    pub text: String,
    /// Karte (optional)
    pub titel: String,
    pub beschreibung: String,
    pub link: String,
    pub bild: String,
    pub farbe: String,
    /// hochgeladenes Bild im Dateiordner (z. B. meldungen/bild.png), wird als Anhang geschickt
    pub datei: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Vorlage {
    pub id: String,
    pub name: String,
    pub meldung: Meldung,
    pub ziele: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Geplant {
    pub id: String,
    /// RFC 3339
    pub zeit: String,
    pub meldung: Meldung,
    pub ziele: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Gesendet {
    pub zeit: String,
    pub meldung: Meldung,
    /// je Ziel: {ziel, name, ok, fehler?}
    pub ergebnisse: Vec<Value>,
    pub geplant: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Daten {
    pub vorlagen: Vec<Vorlage>,
    pub geplant: Vec<Geplant>,
    pub verlauf: Vec<Gesendet>,
}

fn laden(core: &CoreRef) -> Daten {
    core.store.setting(KEY).unwrap_or_default()
}

fn speichern(core: &CoreRef, d: &Daten) -> Result<()> {
    core.store.set_setting(KEY, d)
}

fn neue_id() -> String {
    format!(
        "{:x}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    )
}

impl Meldung {
    fn leer(&self) -> bool {
        self.text.trim().is_empty()
            && self.titel.trim().is_empty()
            && self.beschreibung.trim().is_empty()
            && self.bild.trim().is_empty()
            && self.datei.trim().is_empty()
    }

    /// Felder im Format von discord.send / discord.botSend
    fn discord(&self) -> Value {
        let mut v = json!({});
        for (k, x) in [
            ("content", &self.text),
            ("title", &self.titel),
            ("description", &self.beschreibung),
            ("url", &self.link),
            ("image", &self.bild),
            ("color", &self.farbe),
            ("file", &self.datei),
        ] {
            if !x.trim().is_empty() {
                v[k] = json!(x.trim());
            }
        }
        // ein Link ohne Karte gehört in den Text, sonst geht er verloren
        if v.get("url").is_some() && v.get("title").is_none() && v.get("description").is_none() {
            let t = format!("{}\n{}", self.text.trim(), self.link.trim());
            v["content"] = json!(t.trim());
            v.as_object_mut().map(|o| o.remove("url"));
        }
        v
    }
}

/// Alle Ziele, an die gerade gesendet werden kann.
pub async fn ziele(core: &CoreRef) -> Vec<Value> {
    let mut l = Vec::new();
    let cfg: crate::CommunityConfig = core.store.setting(crate::SETTINGS_KEY).unwrap_or_default();
    for w in &cfg.discord.webhooks {
        if !w.url.is_empty() {
            l.push(json!({ "id": format!("webhook:{}", w.name), "name": w.name, "plattform": "Discord", "art": "Webhook" }));
        }
    }
    let bot_an = core
        .status()
        .get("discord")
        .is_some_and(|s| s["connected"].as_bool() == Some(true));
    if bot_an && let Ok(Value::Array(k)) = core.call_op("discordBot.channels", json!({})).await {
        for c in k {
            l.push(json!({ "id": format!("bot:{}", c["id"].as_str().unwrap_or("")), "name": format!("#{}", c["name"].as_str().unwrap_or("")), "plattform": "Discord", "art": "Bot" }));
        }
    }
    l
}

async fn an_ziel(core: &CoreRef, ziel: &str, m: &Meldung) -> Result<()> {
    let (art, name) = ziel
        .split_once(':')
        .ok_or_else(|| anyhow!("Unbekanntes Ziel „{ziel}“"))?;
    let mut v = m.discord();
    match art {
        "webhook" => {
            v["webhook"] = json!(name);
            v["everyone"] = json!(true); // den Text hat der Streamer selbst geschrieben
            core.call_op("discord.send", v).await?;
        }
        "bot" => {
            v["channel"] = json!(name);
            core.call_op("discord.botSend", v).await?;
        }
        _ => bail!("Ziel „{art}“ gibt es (noch) nicht"),
    }
    Ok(())
}

/// An alle Ziele senden und im Verlauf merken.
pub async fn senden(
    core: &CoreRef,
    m: &Meldung,
    ziele_ids: &[String],
    geplant: bool,
) -> Result<Value> {
    if m.leer() {
        bail!("Die Meldung ist leer");
    }
    if ziele_ids.is_empty() {
        bail!("Bitte mindestens ein Ziel auswählen");
    }
    let namen = ziele(core).await;
    let mut ergebnisse = Vec::new();
    for z in ziele_ids {
        let name = namen
            .iter()
            .find(|x| x["id"] == json!(z))
            .map(|x| {
                format!(
                    "{} {}",
                    x["plattform"].as_str().unwrap_or(""),
                    x["name"].as_str().unwrap_or("")
                )
            })
            .unwrap_or_else(|| z.clone());
        let r = an_ziel(core, z, m).await;
        if let Err(e) = &r {
            tracing::warn!("Meldung an {name}: {e:#}");
        }
        ergebnisse.push(match r {
            Ok(()) => json!({ "ziel": z, "name": name, "ok": true }),
            Err(e) => json!({ "ziel": z, "name": name, "ok": false, "fehler": format!("{e:#}") }),
        });
    }
    let mut d = laden(core);
    d.verlauf.insert(
        0,
        Gesendet {
            zeit: chrono::Utc::now().to_rfc3339(),
            meldung: m.clone(),
            ergebnisse: ergebnisse.clone(),
            geplant,
        },
    );
    d.verlauf.truncate(VERLAUF_MAX);
    speichern(core, &d)?;
    Ok(json!({ "ergebnisse": ergebnisse }))
}

fn meldung_aus(v: &Value) -> Result<(Meldung, Vec<String>)> {
    let m: Meldung =
        serde_json::from_value(v.get("meldung").cloned().unwrap_or_else(|| v.clone()))?;
    let z: Vec<String> = serde_json::from_value(v.get("ziele").cloned().unwrap_or(json!([])))?;
    Ok((m, z))
}

/// Fällige geplante Meldungen senden (läuft alle 20 s).
async fn faellige(core: &CoreRef) {
    let jetzt = chrono::Utc::now();
    let mut d = laden(core);
    let (faellig, rest): (Vec<Geplant>, Vec<Geplant>) = d
        .geplant
        .drain(..)
        .partition(|g| chrono::DateTime::parse_from_rfc3339(&g.zeit).is_ok_and(|t| t <= jetzt));
    if faellig.is_empty() {
        return;
    }
    d.geplant = rest;
    if let Err(e) = speichern(core, &d) {
        tracing::warn!("Meldungen speichern: {e:#}");
        return;
    }
    for g in faellig {
        let _ = senden(core, &g.meldung, &g.ziele, true).await;
    }
}

pub fn start(core: &CoreRef) {
    let c = core.clone();
    core.spawn_task(async move {
        let mut takt = tokio::time::interval(Duration::from_secs(20));
        loop {
            takt.tick().await;
            faellige(&c).await;
        }
    });

    macro_rules! op {
        ($name:expr, $desc:expr, |$c:ident, $v:ident| $body:expr) => {{
            core.register_op($name, $desc, move |$c, $v| async move { $body });
        }};
    }
    op!(
        "meldungen.get",
        "Vorlagen, geplante Meldungen und Verlauf.",
        |c, _v| Ok(json!(laden(&c)))
    );
    op!(
        "meldungen.ziele",
        "Ziele, an die eine Meldung gehen kann.",
        |c, _v| Ok(json!(ziele(&c).await))
    );
    op!(
        "meldungen.senden",
        "Meldung an mehrere Ziele schicken. {text?, titel?, beschreibung?, link?, bild?, farbe?, datei? (Bild aus dem Dateiordner), ziele}",
        |c, v| {
            let (m, z) = meldung_aus(&v)?;
            senden(&c, &m, &z, false).await
        }
    );
    op!(
        "meldungen.planen",
        "Meldung für später planen. {meldung, ziele, zeit (RFC 3339)}",
        |c, v| {
            let (m, z) = meldung_aus(&v)?;
            if m.leer() {
                bail!("Die Meldung ist leer");
            }
            if z.is_empty() {
                bail!("Bitte mindestens ein Ziel auswählen");
            }
            let zeit = v["zeit"].as_str().unwrap_or("");
            let t = chrono::DateTime::parse_from_rfc3339(zeit)
                .map_err(|_| anyhow!("Ungültige Uhrzeit"))?;
            if t <= chrono::Utc::now() {
                bail!("Die Uhrzeit liegt in der Vergangenheit");
            }
            let mut d = laden(&c);
            let id = neue_id();
            d.geplant.push(Geplant {
                id: id.clone(),
                zeit: t.to_rfc3339(),
                meldung: m,
                ziele: z,
            });
            d.geplant.sort_by(|a, b| a.zeit.cmp(&b.zeit));
            speichern(&c, &d)?;
            Ok(json!({ "id": id }))
        }
    );
    op!(
        "meldungen.geplantLoeschen",
        "Geplante Meldung löschen. {id}",
        |c, v| {
            let mut d = laden(&c);
            d.geplant.retain(|g| g.id != v["id"].as_str().unwrap_or(""));
            speichern(&c, &d)?;
            Ok(Value::Null)
        }
    );
    op!(
        "meldungen.vorlageSpeichern",
        "Vorlage speichern. {id?, name, meldung, ziele}",
        |c, v| {
            let (m, z) = meldung_aus(&v)?;
            let name = v["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() {
                bail!("Name fehlt");
            }
            let mut d = laden(&c);
            let id = v["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(neue_id);
            let neu = Vorlage {
                id: id.clone(),
                name,
                meldung: m,
                ziele: z,
            };
            match d.vorlagen.iter_mut().find(|x| x.id == id) {
                Some(x) => *x = neu,
                None => d.vorlagen.push(neu),
            }
            speichern(&c, &d)?;
            Ok(json!({ "id": id }))
        }
    );
    op!(
        "meldungen.vorlageLoeschen",
        "Vorlage löschen. {id}",
        |c, v| {
            let mut d = laden(&c);
            d.vorlagen
                .retain(|x| x.id != v["id"].as_str().unwrap_or(""));
            speichern(&c, &d)?;
            Ok(Value::Null)
        }
    );
    op!(
        "meldungen.verlaufLeeren",
        "Verlauf der Meldungen leeren.",
        |c, _v| {
            let mut d = laden(&c);
            d.verlauf.clear();
            speichern(&c, &d)?;
            Ok(Value::Null)
        }
    );
}
