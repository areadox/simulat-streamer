//! Deutsch und Englisch. Im Quelltext stehen die deutschen Texte, das Englische in Tabellen:
//! `sb-api/web/en.txt` für die Weboberfläche (siehe [`web`]) und `meldungen-en.txt` für Meldungen
//! und Beschreibungen aus dem Server. Meldungen entstehen oft im Hintergrund, ohne dass jemand
//! zuschaut; darum werden sie erst bei der Ausgabe übersetzt. Neue deutsche Texte dort eintragen,
//! ein fehlender Eintrag bleibt einfach deutsch.
//!
//! Nicht übersetzt werden Protokoll (Log), Chat-Antworten und alles, was gespeichert wird.

pub mod web;

use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Soll die Antwort englisch sein? Die eigene Wahl (Cookie `sprache`) gilt vor der Browsersprache.
pub fn englisch(cookie: Option<&str>, accept_language: Option<&str>) -> bool {
    let wahl = cookie
        .unwrap_or("")
        .split(';')
        .find_map(|c| c.trim().strip_prefix("sprache="));
    match wahl {
        Some("en") => true,
        Some("de") => false,
        // Browser nennen die Lieblingssprache zuerst; ohne Angabe (Skripte) bleibt es deutsch
        _ => accept_language
            .map(|a| a.trim().to_lowercase())
            .is_some_and(|a| !a.is_empty() && !a.starts_with("de") && !a.starts_with('*')),
    }
}

enum Teil {
    Fest(String),
    /// `{}`: Name, Zahl … bleibt, wie es ist
    Wert,
    /// `{e}`: eingesetzte Meldung, wird selbst übersetzt
    Meldung,
}

struct Vorlage {
    de: Vec<Teil>,
    en: Vec<Teil>,
    /// Länge des festen Textes; die genaueste Vorlage gewinnt
    fest: usize,
}

struct Tabelle {
    fest: HashMap<String, String>,
    vorlagen: Vec<Vorlage>,
}

fn zerlegen(s: &str) -> Vec<Teil> {
    let mut aus = Vec::new();
    let mut rest = s;
    loop {
        let naechste = [("{}", Teil::Wert), ("{e}", Teil::Meldung)]
            .into_iter()
            .filter_map(|(z, t)| rest.find(z).map(|i| (i, z.len(), t)))
            .min_by_key(|x| x.0);
        let Some((i, len, t)) = naechste else { break };
        if i > 0 {
            aus.push(Teil::Fest(rest[..i].into()));
        }
        aus.push(t);
        rest = &rest[i + len..];
    }
    if !rest.is_empty() {
        aus.push(Teil::Fest(rest.into()));
    }
    aus
}

static TABELLE: LazyLock<Tabelle> = LazyLock::new(|| {
    let mut t = Tabelle {
        fest: HashMap::new(),
        vorlagen: Vec::new(),
    };
    for z in include_str!("../meldungen-en.txt").lines() {
        let Some((de, en)) = z.split_once(" => ").filter(|_| !z.starts_with('#')) else {
            continue;
        };
        let en = en.replace("\\n", "\n");
        let teile = zerlegen(de);
        if teile.iter().all(|t| matches!(t, Teil::Fest(_))) {
            t.fest.insert(de.into(), en);
        } else {
            let fest = teile
                .iter()
                .map(|t| if let Teil::Fest(f) = t { f.len() } else { 0 })
                .sum();
            t.vorlagen.push(Vorlage {
                de: teile,
                en: zerlegen(&en),
                fest,
            });
        }
    }
    t.vorlagen.sort_by_key(|v| std::cmp::Reverse(v.fest));
    t
});

/// Eingesetzte Werte, wenn `s` zur Vorlage passt.
fn passt<'a>(teile: &[Teil], s: &'a str) -> Option<Vec<&'a str>> {
    match teile {
        [] => s.is_empty().then(Vec::new),
        [Teil::Fest(f), rest @ ..] => passt(rest, s.strip_prefix(f.as_str())?),
        [_] => Some(vec![s]),
        [_, rest @ ..] => {
            let Teil::Fest(f) = &rest[0] else { return None };
            s.match_indices(f.as_str()).find_map(|(i, _)| {
                let mut w = passt(rest, &s[i..])?;
                w.insert(0, &s[..i]);
                Some(w)
            })
        }
    }
}

fn suchen(s: &str) -> Option<String> {
    if let Some(en) = TABELLE.fest.get(s) {
        return Some(en.clone());
    }
    TABELLE.vorlagen.iter().find_map(|v| {
        let werte = passt(&v.de, s)?;
        // „{} nicht gefunden“ soll nicht über eine Fehlerkette hinweg greifen
        if matches!(v.de[0], Teil::Wert) && werte[0].contains(": ") {
            return None;
        }
        // Werte und eingesetzte Meldungen behalten je für sich ihre Reihenfolge
        let art = |m: bool| {
            let mut i = werte.iter();
            v.de.iter()
                .filter(|t| !matches!(t, Teil::Fest(_)))
                .filter_map(move |t| Some((matches!(t, Teil::Meldung), *i.next()?)))
                .filter_map(move |(x, w)| (x == m).then_some(w))
        };
        let (mut einfach, mut meldung) = (art(false), art(true));
        Some(
            v.en.iter()
                .map(|t| match t {
                    Teil::Fest(f) => f.clone(),
                    Teil::Wert => einfach.next().unwrap_or("").into(),
                    Teil::Meldung => meldung.next().map(uebersetzen).unwrap_or_default(),
                })
                .collect(),
        )
    })
}

/// Meldung oder Beschreibung ins Englische; Unbekanntes bleibt, wie es ist.
pub fn uebersetzen(s: &str) -> String {
    let glatt = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if glatt.is_empty() {
        return s.into();
    }
    if let Some(en) = suchen(&glatt) {
        return en;
    }
    // Fehlerkette „Zusammenhang: Ursache“
    for (i, _) in s.match_indices(": ") {
        let (vorn, hinten) = (&s[..i], &s[i + 2..]);
        let (v, h) = (suchen(vorn.trim()), uebersetzen(hinten));
        if v.is_some() || h != hinten {
            return format!("{}: {h}", v.as_deref().unwrap_or(vorn));
        }
    }
    s.into()
}

/// Texte des Programms selbst (Menü, Fenster, Konsole): englisch bei `STREAMBOT_SPRACHE=en`. Das
/// Programm setzt die Variable nach der Sprache des Systems, wenn sie fehlt.
pub fn lokal(s: &str) -> String {
    if lokal_englisch() {
        uebersetzen(s)
    } else {
        s.into()
    }
}

pub fn lokal_englisch() -> bool {
    std::env::var("STREAMBOT_SPRACHE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("en"))
}

/// Felder in den Antworten des Servers, die Meldungen für Menschen enthalten. Unter `twitch`,
/// `youtube` und `kick` steht beim Setzen des Titels, was daraus geworden ist.
const FELDER: &[&str] = &[
    "anzeige",
    "error",
    "errors",
    "fehler",
    "info",
    "hinweis",
    "meldung",
    "description",
    "notes",
    "warnings",
    "zustand",
    "plugin",
    "twitch",
    "youtube",
    "kick",
];

/// Meldungen in einer JSON-Antwort übersetzen. Alle anderen Felder (Namen, Inhalte) bleiben.
pub fn json_uebersetzen(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match x {
                    Value::String(s) if FELDER.contains(&k.as_str()) => *s = uebersetzen(s),
                    Value::Array(l) if FELDER.contains(&k.as_str()) => {
                        for x in l {
                            match x {
                                Value::String(s) => *s = uebersetzen(s),
                                x => json_uebersetzen(x),
                            }
                        }
                    }
                    x => json_uebersetzen(x),
                }
            }
        }
        Value::Array(l) => l.iter_mut().for_each(json_uebersetzen),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wahl_der_sprache() {
        assert!(!englisch(None, None));
        assert!(!englisch(None, Some("de-DE,de;q=0.9,en;q=0.8")));
        assert!(englisch(None, Some("en-GB,en;q=0.9,de;q=0.8")));
        assert!(!englisch(Some("a=b; sprache=de"), Some("en")));
        assert!(englisch(Some("sprache=en"), Some("de")));
    }

    #[test]
    fn meldungen() {
        for (de, en) in [
            ("OBS ist nicht verbunden", "OBS is not connected"),
            (
                "Action „Chat“ ist ausgeschaltet",
                "Action “Chat” is switched off",
            ),
            (
                "Datei a.txt lesen: Datei nicht gefunden",
                "Reading file a.txt: File not found",
            ),
            (
                "Belohnung „Hydrate“ nicht gefunden",
                "Reward “Hydrate” not found",
            ),
            (
                "Chatnachricht senden. {message, bot?}",
                "Send a chat message. {message, bot?}",
            ),
            (
                "OBS schickt nicht beide Tonspuren (1 und 2)",
                "OBS does not send both audio tracks (1 and 2)",
            ),
            (
                "ok (Kategorie „X“ gibt es bei Kick nicht) (ohne Tags: Kick hat sie abgelehnt)",
                "ok (the category “X” does not exist on Kick) (without Tags: Kick rejected them)",
            ),
            (
                "Der Simulat-Streamer kann nicht starten:\n\nPort 8080 ist schon von einem anderen Programm belegt\n\nPorts und andere Werte stehen in der Datei einstellungen.env. Den Ordner jetzt öffnen?",
                "The Simulat-Streamer cannot start:\n\nPort 8080 is already in use by another program\n\nPorts and other values are in the file einstellungen.env. Open the folder now?",
            ),
            (
                "Schlüssel wiederhergestellt. Jetzt das Programm starten.",
                "Key restored. Now start the program.",
            ),
            ("Something else: x", "Something else: x"),
        ] {
            assert_eq!(uebersetzen(de), en);
        }
    }

    #[test]
    fn json_nur_meldungen() {
        let mut v = json!({ "name": "Fehler", "error": "Name fehlt", "notes": ["Keine Tools eingetragen"], "x": [{ "info": "nicht verbunden", "text": "Name fehlt" }] });
        json_uebersetzen(&mut v);
        assert_eq!(
            v,
            json!({ "name": "Fehler", "error": "Name is missing", "notes": ["No tools entered"], "x": [{ "info": "not connected", "text": "Name fehlt" }] })
        );
    }

    /// Beide Seiten einer Zeile brauchen dieselben Platzhalter.
    #[test]
    fn tabelle_stimmig() {
        for z in include_str!("../meldungen-en.txt").lines() {
            let Some((de, en)) = z.split_once(" => ").filter(|_| !z.starts_with('#')) else {
                assert!(z.starts_with('#') || z.is_empty(), "{z}");
                continue;
            };
            assert!(
                de.matches("{e}").count() >= en.matches("{e}").count(),
                "{z}"
            );
            assert!(de.matches("{}").count() >= en.matches("{}").count(), "{z}");
        }
    }
}
