//! EVE Online im Chat (Offline-Tools): Marktpreise, Piloten, Systeme und Serverstatus.
//!
//! Alles kommt aus den öffentlichen Teilen von ESI, eine Anmeldung ist nicht nötig.

use crate::eve::{charakter, esi, liste, passende};
use crate::p;
use anyhow::{Result, bail};
use parking_lot::Mutex;
use sb_core::CoreRef;
use sb_core::offline::{Befehl, Feld, Modul};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

static MODUL: Modul = Modul {
    id: "eve",
    name: "EVE Online",
    symbol: "🚀",
    description: "Marktpreise, Piloten, Sonnensysteme und Serverstatus aus EVE Online per Chatbefehl.",
    notes: &[
        "EVE Online gehört CCP hf. Die Daten kommen aus der öffentlichen Schnittstelle von CCP.",
    ],
    befehle: &[
        Befehl {
            id: "preis",
            vorgabe: "!preis",
            description: "Günstigstes Angebot und höchstes Gebot in Jita, auch mit Menge davor",
            beispiel: "100 Tritanium",
        },
        Befehl {
            id: "pilot",
            vorgabe: "!pilot",
            description: "Corporation, Allianz und Sicherheitsstatus eines Piloten; ohne Namen der gemerkte, sonst deiner",
            beispiel: "",
        },
        Befehl {
            id: "ich",
            vorgabe: "!ichbin",
            description: "Merkt sich den Piloten eines Zuschauers; mit „weg“ dahinter wird er gelöscht",
            beispiel: "",
        },
        Befehl {
            id: "system",
            vorgabe: "!system",
            description: "Sicherheit, Sprünge und Abschüsse eines Sonnensystems in der letzten Stunde",
            beispiel: "Jita",
        },
        Befehl {
            id: "status",
            vorgabe: "!eve",
            description: "Ob der EVE-Server läuft und wie viele Piloten online sind",
            beispiel: "",
        },
    ],
    felder: &[Feld {
        id: "pilot",
        description: "Dein Pilot (genauer Name)",
    }],
};

const THE_FORGE: i64 = 10000002;
const JITA_4_4: i64 = 60003760;
/// PLEX wird seit 2025 auf einem eigenen Markt für ganz New Eden gehandelt
const PLEX: i64 = 44992;
const PLEX_REGION: i64 = 19000001;
const MAX_SEITEN: u64 = 10;
/// ESI erneuert Aufträge alle 5 Minuten, Abschüsse und Sprünge jede Stunde
const PREIS_ALTER: Duration = Duration::from_secs(300);
const KARTE_ALTER: Duration = Duration::from_secs(900);

type Preis = (Option<f64>, Option<f64>);
static PREISE: LazyLock<Mutex<HashMap<i64, (Instant, Preis)>>> = LazyLock::new(Mutex::default);
static KARTEN: LazyLock<Mutex<HashMap<&str, (Instant, Value)>>> = LazyLock::new(Mutex::default);

/// `1234567.8` → `1.234.567,80`
fn zahl(x: f64, stellen: usize) -> String {
    let t = format!("{:.*}", stellen, x.abs());
    let (ganz, rest) = t.split_once('.').unwrap_or((&t, ""));
    let mut aus = String::new();
    for (i, c) in ganz.chars().enumerate() {
        if i > 0 && (ganz.len() - i).is_multiple_of(3) {
            aus.push('.');
        }
        aus.push(c);
    }
    let minus = if x < 0.0 && t.chars().any(|c| ('1'..='9').contains(&c)) {
        "-"
    } else {
        ""
    };
    let komma = if rest.is_empty() { "" } else { "," };
    format!("{minus}{aus}{komma}{rest}")
}

fn isk(x: f64) -> String {
    match x {
        x if x >= 1e12 => format!("{} Bio. ISK", zahl(x / 1e12, 2)),
        x if x >= 1e9 => format!("{} Mrd. ISK", zahl(x / 1e9, 2)),
        x if x >= 1e6 => format!("{} Mio. ISK", zahl(x / 1e6, 2)),
        x => format!("{} ISK", zahl(x, 2)),
    }
}

/// `100 Tritanium` oder `100x Tritanium` → Menge und Name
fn menge(eingabe: &str) -> (u64, &str) {
    if let Some((vorn, name)) = eingabe.split_once(char::is_whitespace)
        && let Ok(n) = vorn.trim_end_matches(['x', 'X']).replace('.', "").parse()
        && (1..=1_000_000_000_000).contains(&n)
    {
        return (n, name.trim());
    }
    (1, eingabe)
}

/// Sicherheit wie im Spiel: eine Stelle, alles knapp über 0 zählt als 0,1
fn sicherheit(s: f64) -> String {
    zahl(if s > 0.0 && s < 0.05 { 0.1 } else { s }, 1)
}

/// ID und richtige Schreibweise zu einem genauen Namen
async fn genau(core: &CoreRef, art: &str, name: &str) -> Result<Option<(i64, String)>> {
    let (r, _) = esi(core, "/universe/ids", Some(&json!([name]))).await?;
    Ok(r[art]
        .get(0)
        .and_then(|x| Some((x["id"].as_i64()?, x["name"].as_str()?.to_string()))))
}

async fn preis_holen(core: &CoreRef, id: i64) -> Result<Preis> {
    if let Some((t, x)) = PREISE.lock().get(&id)
        && t.elapsed() < PREIS_ALTER
    {
        return Ok(*x);
    }
    let region = if id == PLEX { PLEX_REGION } else { THE_FORGE };
    let mut beide = [None, None];
    for (art, bester) in ["sell", "buy"].into_iter().zip(&mut beide) {
        let mut seite = 1;
        loop {
            let pfad =
                format!("/markets/{region}/orders?order_type={art}&type_id={id}&page={seite}");
            let (v, seiten) = esi(core, &pfad, None).await?;
            for o in v.as_array().into_iter().flatten() {
                if id != PLEX && o["location_id"] != JITA_4_4 {
                    continue;
                }
                let Some(x) = o["price"].as_f64() else {
                    continue;
                };
                *bester = Some(match *bester {
                    None => x,
                    Some(b) if art == "sell" => x.min(b),
                    Some(b) => x.max(b),
                });
            }
            seite += 1;
            if seite > seiten.min(MAX_SEITEN) {
                break;
            }
        }
    }
    let x = (beide[0], beide[1]);
    let mut m = PREISE.lock();
    m.retain(|_, (t, _)| t.elapsed() < PREIS_ALTER);
    m.insert(id, (Instant::now(), x));
    Ok(x)
}

async fn preis(core: &CoreRef, eingabe: &str) -> Result<String> {
    if eingabe.is_empty() {
        return Ok("Welcher Gegenstand? Zum Beispiel: PLEX oder 100 Tritanium".into());
    }
    let (n, name) = menge(eingabe);
    // Teile eines Namens findet nur die Liste, die der Server beim ersten Mal im Hintergrund lädt
    let gefunden = match genau(core, "inventory_types", name).await? {
        Some(x) => Some(x),
        None => match liste(core).await {
            Some(l) => passende(&l, name).first().map(|x| (*x).clone()),
            None => {
                return Ok(format!(
                    "„{name}“ kenne ich nicht. Ich brauche gerade noch den genauen englischen Namen."
                ));
            }
        },
    };
    let Some((id, name)) = gefunden else {
        return Ok(format!(
            "„{name}“ kenne ich nicht. Ich brauche den englischen Namen."
        ));
    };
    let ort = if id == PLEX { "" } else { " in Jita" };
    let (verkauf, kauf) = preis_holen(core, id).await?;
    let teile: Vec<String> = [("kaufen ab", verkauf), ("verkaufen für", kauf)]
        .into_iter()
        .filter_map(|(t, x)| Some(format!("{t} {}", isk(x? * n as f64))))
        .collect();
    let vorn = if n > 1 {
        format!("{} × {name}", zahl(n as f64, 0))
    } else {
        name
    };
    Ok(if teile.is_empty() {
        format!("{vorn}: gerade keine Angebote{ort}")
    } else {
        format!("{vorn}{ort}: {}", teile.join(", "))
    })
}

async fn pilot(core: &CoreRef, name: &str) -> Result<String> {
    if name.is_empty() {
        return Ok("Welcher Pilot? Ich brauche den genauen Namen.".into());
    }
    let Some((id, _)) = genau(core, "characters", name).await? else {
        return Ok(format!(
            "Einen Piloten „{name}“ finde ich nicht. Ich brauche den genauen Namen."
        ));
    };
    let c = charakter(core, &json!({ "id": id })).await?;
    let gruppe = |k: &str| {
        c[k]["name"]
            .as_str()
            .map(|n| format!("{n} [{}]", p(&c[k], "kuerzel")))
    };
    let mut teile: Vec<String> = [gruppe("corp"), gruppe("allianz")]
        .into_iter()
        .flatten()
        .collect();
    if let Some(s) = c["sicherheit"].as_f64() {
        teile.push(format!("Sicherheitsstatus {}", zahl(s, 1)));
    }
    if let Some(j) = c["geburtstag"].as_str().and_then(|g| g.get(..4)) {
        teile.push(format!("dabei seit {j}"));
    }
    Ok(format!(
        "{}: {} · https://zkillboard.com/character/{id}/",
        p(&c, "name"),
        teile.join(", ")
    ))
}

/// Zeile eines Systems aus `system_kills` oder `system_jumps`. Systeme ohne Ereignisse fehlen dort.
async fn karte(core: &CoreRef, was: &'static str, id: i64) -> Result<Value> {
    let zeile = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .find(|x| x["system_id"] == id)
            .cloned()
            .unwrap_or_default()
    };
    if let Some((t, v)) = KARTEN.lock().get(was)
        && t.elapsed() < KARTE_ALTER
    {
        return Ok(zeile(v));
    }
    let (v, _) = esi(core, &format!("/universe/{was}"), None).await?;
    let z = zeile(&v);
    KARTEN.lock().insert(was, (Instant::now(), v));
    Ok(z)
}

async fn system(core: &CoreRef, name: &str) -> Result<String> {
    if name.is_empty() {
        return Ok("Welches System? Zum Beispiel: Jita".into());
    }
    let Some((id, name)) = genau(core, "systems", name).await? else {
        return Ok(format!(
            "Ein System „{name}“ finde ich nicht. Ich brauche den genauen Namen."
        ));
    };
    let (s, _) = esi(core, &format!("/universe/systems/{id}"), None).await?;
    let sprung = karte(core, "system_jumps", id).await?;
    let tot = karte(core, "system_kills", id).await?;
    let n = |v: &Value, k: &str| zahl(v[k].as_f64().unwrap_or(0.0), 0);
    Ok(format!(
        "{name} ({}), letzte Stunde: {} Sprünge, {} Schiffe und {} Kapseln abgeschossen, {} NPCs zerstört",
        sicherheit(s["security_status"].as_f64().unwrap_or(0.0)),
        n(&sprung, "ship_jumps"),
        n(&tot, "ship_kills"),
        n(&tot, "pod_kills"),
        n(&tot, "npc_kills"),
    ))
}

async fn status(core: &CoreRef) -> Result<String> {
    Ok(match esi(core, "/status", None).await {
        Ok((v, _)) => {
            let vip = if v["vip"] == true {
                " (nur für CCP offen)"
            } else {
                ""
            };
            format!(
                "Der EVE-Server läuft{vip}, {} Piloten sind online.",
                zahl(v["players"].as_f64().unwrap_or(0.0), 0)
            )
        }
        Err(_) => "Der EVE-Server antwortet gerade nicht. Jeden Tag um 11:00 Uhr EVE-Zeit (UTC) startet er neu.".into(),
    })
}

/// Piloten des Zuschauers merken, nennen oder vergessen. Gemerkt wird nur, wen es in EVE gibt.
async fn ich(core: &CoreRef, name: &str, gemerkt: &str) -> Result<Value> {
    if name.is_empty() {
        return Ok(json!(if gemerkt.is_empty() {
            "Schreib deinen genauen Pilotennamen dahinter, dann merke ich ihn mir.".to_string()
        } else {
            format!("Dein Pilot ist {gemerkt}. Mit „weg“ dahinter vergesse ich ihn.")
        }));
    }
    if ["weg", "löschen", "vergessen"].contains(&name.to_lowercase().as_str()) {
        return Ok(json!({ "text": "Ich habe deinen Piloten vergessen.", "merken": null }));
    }
    Ok(match genau(core, "characters", name).await? {
        Some((_, name)) => {
            json!({ "text": format!("Dein Pilot {name} ist gemerkt."), "merken": name })
        }
        None => json!(format!(
            "Einen Piloten „{name}“ finde ich nicht. Ich brauche den genauen Namen."
        )),
    })
}

async fn chat(core: &CoreRef, v: &Value) -> Result<Value> {
    // Namen in EVE sind kürzer; der Text eines Zuschauers landet sonst ungekürzt in der Antwort
    let eingabe: String = p(v, "eingabe").trim().chars().take(100).collect();
    let (gemerkt, von) = (p(v, "gemerkt"), p(v, "von"));
    let text = match p(v, "befehl").as_str() {
        "ich" => return ich(core, &eingabe, &gemerkt).await,
        "preis" => preis(core, &eingabe).await,
        "pilot" if !von.is_empty() && gemerkt.is_empty() => {
            Ok(format!("Von {von} kenne ich keinen Piloten."))
        }
        "pilot" if !von.is_empty() => pilot(core, &gemerkt).await,
        "pilot" if !eingabe.is_empty() => pilot(core, &eingabe).await,
        "pilot" if !gemerkt.is_empty() => pilot(core, &gemerkt).await,
        "pilot" => pilot(core, p(&v["felder"], "pilot").trim()).await,
        "system" => system(core, &eingabe).await,
        "status" => status(core).await,
        b => bail!("Unbekannter Befehl {b}"),
    };
    Ok(json!(text?))
}

pub fn start(core: &CoreRef) {
    core.offline_modul(&MODUL);
    let c = core.clone();
    core.register_op(
        "eve.chat",
        "Antwort des EVE-Moduls der Offline-Tools. {befehl: preis|pilot|ich|system|status, eingabe?, felder?, gemerkt?, von?}",
        move |_, v| {
            let c = c.clone();
            async move { chat(&c, &v).await }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahlen() {
        assert_eq!(zahl(1234567.8, 2), "1.234.567,80");
        assert_eq!(zahl(999.0, 0), "999");
        assert_eq!(zahl(-5.04, 1), "-5,0");
        assert_eq!(zahl(-0.01, 1), "0,0");
        assert_eq!(isk(4.05), "4,05 ISK");
        assert_eq!(isk(2_500_000_000.0), "2,50 Mrd. ISK");
        assert_eq!(sicherheit(0.02), "0,1");
        assert_eq!(sicherheit(0.9459), "0,9");
    }

    #[test]
    fn mengen() {
        assert_eq!(menge("100 Tritanium"), (100, "Tritanium"));
        assert_eq!(
            menge("1.000x Large Skill Injector"),
            (1000, "Large Skill Injector")
        );
        assert_eq!(menge("50MN Afterburner"), (1, "50MN Afterburner"));
        assert_eq!(menge("PLEX"), (1, "PLEX"));
    }
}
