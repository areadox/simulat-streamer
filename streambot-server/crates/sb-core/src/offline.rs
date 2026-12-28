//! Spiele-Module der Offline-Tools: Chatbefehle mit Daten aus der Schnittstelle eines Spiels.
//!
//! Ein neues Spiel braucht nur zweierlei:
//! 1. eine Beschreibung ([`Modul`]), angemeldet mit [`Core::offline_modul`],
//! 2. eine Funktion `<id>.chat` (`register_op`). Sie bekommt `{befehl, eingabe, felder, gemerkt,
//!    von}` und gibt den fertigen Antworttext zurück oder `{text, merken}`.
//!
//! `merken` speichert den Namen des Zuschauers im Spiel (`null` löscht ihn). Beim nächsten Mal
//! steht er in `gemerkt`. Fragt jemand nach `@anna`, ist `von` „anna“ und `gemerkt` deren Name.
//!
//! Merkt sich ein Befehl den Namen, heißt er `ich`: Er antwortet auch im Stream, solange das
//! Giveaway-Tool verbunden ist, denn das holt sich die Namen von hier (`GetSpielnamen`).
//!
//! Installieren, Einstellungen, Abklingzeit und Chat erledigt `sb-community/src/offline.rs`, die
//! Oberfläche baut sich aus der Beschreibung auf. Ein Beispiel ist `sb-medien/src/eve_chat.rs`.

use crate::Core;
use serde::Serialize;

/// Ein Chatbefehl des Moduls. `description` übersetzt `sb-sprache/meldungen-en.txt`.
#[derive(Serialize)]
pub struct Befehl {
    pub id: &'static str,
    /// Wort im Chat, solange der Streamer nichts anderes einträgt
    pub vorgabe: &'static str,
    pub description: &'static str,
    /// Eingabe zum Ausprobieren, leer = der Befehl steht allein
    pub beispiel: &'static str,
}

/// Eine zusätzliche Angabe des Streamers, z. B. der Name seines Charakters.
#[derive(Serialize)]
pub struct Feld {
    pub id: &'static str,
    pub description: &'static str,
}

#[derive(Serialize)]
pub struct Modul {
    pub id: &'static str,
    pub name: &'static str,
    pub symbol: &'static str,
    pub description: &'static str,
    /// Hinweis zu Rechten und Herkunft der Daten
    pub notes: &'static [&'static str],
    pub befehle: &'static [Befehl],
    pub felder: &'static [Feld],
}

impl Core {
    pub fn offline_modul(&self, m: &'static Modul) {
        let mut l = self.offline.write();
        l.retain(|x| x.id != m.id);
        l.push(m);
    }

    pub fn offline_module(&self) -> Vec<&'static Modul> {
        self.offline.read().clone()
    }
}
