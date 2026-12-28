//! Welche hochgeladenen Overlays nur anzeigen dürfen.
//!
//! Neu hochgeladene Seiten kommen vielleicht von Fremden. Bis der Streamer sie freigibt, bekommen sie
//! eine eigene Adresse und ein eigenes Passwort statt seines WebSocket-Passworts (`sb-host`), laufen im
//! Browser abgeschottet (`sb-api/src/overlays.rs`) und dürfen am WebSocket nur lesen (`ws.rs`).
//! Seiten, die hier nicht stehen, gab es schon vorher: Sie dürfen alles.

use crate::Core;
use crate::util::{random_b64, sha256_b64};
use anyhow::Result;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SETTINGS_KEY: &str = "overlayRechte";
/// Lesen, ändern, speichern gehört zusammen
static AENDERN: Mutex<()> = Mutex::new(());

#[derive(Default, Serialize, Deserialize)]
struct Rechte {
    /// Damit sich aus einem Schlüssel nicht das WebSocket-Passwort durchprobieren lässt
    geheim: String,
    /// Seite → freigegeben?
    seiten: BTreeMap<String, bool>,
}

/// Dieselbe Datei hat immer denselben Pfad, `None` bei `..`
pub fn normal(pfad: &str) -> Option<String> {
    let pfad = pfad.trim().replace('\\', "/");
    let teile: Vec<&str> = pfad
        .split('/')
        .filter(|t| !t.is_empty() && *t != ".")
        .collect();
    if teile.contains(&"..") {
        return None;
    }
    let p = teile.join("/");
    Some(if cfg!(any(windows, target_os = "macos")) {
        p.to_lowercase()
    } else {
        p
    })
}

pub fn ist_seite(pfad: &str) -> bool {
    let p = pfad.to_lowercase();
    p.ends_with(".html") || p.ends_with(".htm")
}

/// Welche Dateien eine eingeschränkte Seite laden darf: ihren eigenen Ordner. Im Hauptordner und bei den
/// Diensten liegen auch Einstellungen und fremde Adressen, dort nur Medien und Code.
pub fn darf_laden(seite: &str, datei: &str) -> bool {
    if seite == datei {
        return true;
    }
    let ordner = seite.rsplit_once('/').map_or("", |x| x.0);
    let rest = if ordner.is_empty() {
        Some(datei)
    } else {
        datei.strip_prefix(ordner).and_then(|r| r.strip_prefix('/'))
    };
    let Some(rest) = rest else {
        return false;
    };
    if !ordner.is_empty() && !ordner.eq_ignore_ascii_case("dienste") {
        return true;
    }
    let endung = rest.rsplit_once('.').map_or("", |x| x.1).to_lowercase();
    !rest.contains('/') && !["", "json", "txt", "html", "htm"].contains(&endung.as_str())
}

impl Core {
    fn rechte(&self) -> Rechte {
        self.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn rechte_aendern(&self, f: impl FnOnce(&mut BTreeMap<String, bool>)) -> Result<()> {
        let _sperre = AENDERN.lock();
        let mut r = self.rechte();
        let vorher = r.seiten.clone();
        f(&mut r.seiten);
        if r.seiten == vorher {
            return Ok(());
        }
        if r.geheim.is_empty() {
            r.geheim = random_b64(32);
        }
        self.store.set_setting(SETTINGS_KEY, &r)
    }

    /// Seite → freigegeben? Nur Seiten, für die etwas festgelegt ist.
    pub fn overlay_rechte(&self) -> BTreeMap<String, bool> {
        self.rechte().seiten
    }

    pub fn overlay_nur_anzeigen(&self, pfad: &str) -> bool {
        normal(pfad).is_some_and(|p| self.rechte().seiten.get(&p) == Some(&false))
    }

    pub fn overlay_freigeben(&self, pfad: &str, frei: bool) -> Result<()> {
        let Some(p) = normal(pfad) else {
            return Ok(());
        };
        self.rechte_aendern(|s| {
            s.insert(p, frei);
        })
    }

    /// Datei oder Ordner ist gelöscht.
    pub fn overlay_rechte_vergessen(&self, pfad: &str) -> Result<()> {
        self.overlay_rechte_verschieben(pfad, None)
    }

    /// Datei oder Ordner heißt jetzt anders (`None` = gelöscht).
    pub fn overlay_rechte_verschieben(&self, von: &str, nach: Option<&str>) -> Result<()> {
        let Some(von) = normal(von) else {
            return Ok(());
        };
        let nach = nach.and_then(normal);
        self.rechte_aendern(|s| {
            for (p, frei) in std::mem::take(s) {
                match p.strip_prefix(&von) {
                    Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                        if let Some(n) = &nach {
                            s.insert(format!("{n}{rest}"), frei);
                        }
                    }
                    _ => {
                        s.insert(p, frei);
                    }
                }
            }
        })
    }

    /// Schlüssel aller Seiten mit festgelegten Rechten: (Seite, freigegeben, Schlüssel). Er steht in der
    /// Adresse und ist zugleich das Passwort der Seite; ein neues WebSocket-Passwort ändert auch ihn.
    pub fn overlay_schluessel(&self, ws_passwort: &str) -> Vec<(String, bool, String)> {
        let r = self.rechte();
        r.seiten
            .into_iter()
            .map(|(p, frei)| {
                let k = sha256_b64(&format!("{}\n{ws_passwort}\n{p}", r.geheim))
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .take(32)
                    .collect();
                (p, frei, k)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Store};

    #[test]
    fn pfade() {
        assert_eq!(normal("a//b/./c.html").as_deref(), Some("a/b/c.html"));
        assert_eq!(normal("a\\b.html").as_deref(), Some("a/b.html"));
        assert_eq!(normal("a/../b.html"), None);
        assert!(ist_seite("x/Y.HTML"));

        assert!(darf_laden("neu/a.html", "neu/bild/x.png"));
        assert!(darf_laden("neu/a.html", "neu/daten.json"));
        assert!(!darf_laden("neu/a.html", "neu2/x.png"));
        assert!(!darf_laden("neu/a.html", "overlay-szene.json"));
        assert!(darf_laden("a.html", "a.html"));
        assert!(darf_laden("a.html", "x.png"));
        for d in ["dienste.json", "b.html", "alert-overlay/alerts.json", "x"] {
            assert!(!darf_laden("a.html", d), "{d}");
        }
        assert!(!darf_laden("dienste/a.html", "dienste/tangia.html"));
    }

    #[test]
    fn rechte_merken() {
        let c = Core::new(Config::from_env(), Store::in_memory().unwrap());
        assert!(!c.overlay_nur_anzeigen("alt.html"));
        c.overlay_freigeben("neu/a.html", false).unwrap();
        c.overlay_freigeben("neu/b.html", false).unwrap();
        assert!(c.overlay_nur_anzeigen("neu//a.html"));
        let k = c.overlay_schluessel("pw");
        assert_eq!(k[0].2.len(), 32);
        assert_ne!(k[0].2, k[1].2);
        assert_ne!(k[0].2, c.overlay_schluessel("pw2")[0].2);

        c.overlay_freigeben("neu/a.html", true).unwrap();
        assert!(!c.overlay_nur_anzeigen("neu/a.html"));
        c.overlay_rechte_verschieben("neu", Some("anders")).unwrap();
        assert!(c.overlay_nur_anzeigen("anders/b.html"));
        assert!(!c.overlay_nur_anzeigen("neu/b.html"));
        c.overlay_rechte_vergessen("ander").unwrap();
        assert_eq!(c.overlay_rechte().len(), 2);
        c.overlay_rechte_vergessen("anders").unwrap();
        assert!(c.overlay_rechte().is_empty());
    }
}
