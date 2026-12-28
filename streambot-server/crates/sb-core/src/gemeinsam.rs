//! Stream Together: Ist der Chat mit anderen Kanälen verbunden, schickt Twitch auch die Nachrichten
//! aus deren Chats. Hier steht, was der Bot damit machen darf.
//!
//! Die Regeln wandern schon beim Empfang mit ins Ereignis ([`Regeln::eintragen`]), alle anderen
//! Stellen fragen nur noch [`Event::darf`].

use crate::{Core, CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const KEY: &str = "gemeinsamerChat";
const ERLAUBT: &str = "__darf";

/// Regeln für Nachrichten aus den Chats der Mitstreamer. Ohne Einstellung werden sie nur gezeigt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Regeln {
    pub anzeigen: bool,
    pub befehle: bool,
    pub ausloeser: bool,
    pub begruessen: bool,
    pub punkte: bool,
    pub zaehlen: bool,
    pub schutz: bool,
}

impl Default for Regeln {
    fn default() -> Self {
        Regeln {
            anzeigen: true,
            befehle: false,
            ausloeser: false,
            begruessen: false,
            punkte: false,
            zaehlen: false,
            schutz: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Was {
    /// Chat-Overlay, Dock und Dashboard
    Anzeigen,
    /// eigene und eingebaute Chatbefehle
    Befehle,
    /// Actions und Overlays, die auf gewöhnliche Nachrichten reagieren
    Ausloeser,
    /// „Erste Nachricht im Stream“
    Begruessen,
    Punkte,
    /// Zähler, Auswertung und Abspann
    Zaehlen,
    /// vom Chat-Schutz prüfen und löschen
    Schutz,
}

impl Regeln {
    /// Kennzeichnet ein Ereignis als fremd und hält fest, was damit erlaubt ist.
    pub fn eintragen(&self, ev: &mut Event) {
        let liste: Vec<Was> = [
            (self.anzeigen, Was::Anzeigen),
            (self.befehle, Was::Befehle),
            (self.ausloeser, Was::Ausloeser),
            (self.begruessen, Was::Begruessen),
            (self.punkte, Was::Punkte),
            (self.zaehlen, Was::Zaehlen),
            (self.schutz, Was::Schutz),
        ]
        .into_iter()
        .filter_map(|(an, was)| an.then_some(was))
        .collect();
        ev.args.insert(ERLAUBT.into(), json!(liste));
    }
}

impl Event {
    /// Kommt die Nachricht aus dem Chat eines Mitstreamers?
    pub fn fremd(&self) -> bool {
        self.args.get("isFromSharedChatGuest") == Some(&Value::Bool(true))
    }

    /// Bei eigenen Nachrichten immer `true`, bei fremden nach den Einstellungen.
    pub fn darf(&self, was: Was) -> bool {
        !self.fremd()
            || self
                .args
                .get(ERLAUBT)
                .and_then(Value::as_array)
                .is_some_and(|l| l.contains(&json!(was)))
    }

    /// Dürfen Actions und Overlays darauf reagieren? Nachrichten mit `!` gelten als Befehl, weil
    /// Soundboard, Alerts und manche Overlays ihre Befehle selbst aus der Nachricht lesen.
    pub fn darf_wirken(&self) -> bool {
        if !self.fremd() {
            return true;
        }
        if self.kind == "FirstWord" {
            return self.darf(Was::Begruessen);
        }
        if !self.is_chat() {
            // z. B. `Command.Triggered`: schon vorher geprüft
            return true;
        }
        let befehl = self
            .args
            .get("message")
            .and_then(Value::as_str)
            .is_some_and(|t| t.trim_start().starts_with('!'));
        self.darf(if befehl { Was::Befehle } else { Was::Ausloeser })
    }
}

impl Core {
    pub fn gemeinsam_regeln(&self) -> Regeln {
        self.store.setting(KEY).unwrap_or_default()
    }
}

pub(crate) fn register(core: &CoreRef) {
    core.register_op(
        "chat.gemeinsam",
        "Stream Together: was der Bot bei Nachrichten aus den Chats der Mitstreamer darf.",
        |c, _| async move { Ok(json!(c.gemeinsam_regeln())) },
    );
    core.register_op(
        "chat.gemeinsamEinstellen",
        "Stream Together einstellen. {anzeigen?, befehle?, ausloeser?, begruessen?, punkte?, zaehlen?, schutz?} (je true oder false)",
        |c, v| async move {
            let mut r = json!(c.gemeinsam_regeln());
            if let (Some(alt), Some(neu)) = (r.as_object_mut(), v.as_object()) {
                for (k, w) in neu {
                    if let (Some(x), true) = (alt.get_mut(k), w.is_boolean()) {
                        *x = w.clone();
                    }
                }
            }
            let r: Regeln = serde_json::from_value(r)?;
            c.store.set_setting(KEY, &r)?;
            Ok(json!(r))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args;

    fn nachricht(kind: &str, text: &str, regeln: Option<&Regeln>) -> Event {
        let mut ev = Event::new("Twitch", kind, args! { "message" => text });
        if let Some(r) = regeln {
            ev.args.insert("isFromSharedChatGuest".into(), json!(true));
            r.eintragen(&mut ev);
        }
        ev
    }

    #[test]
    fn regeln_gelten_nur_fuer_fremde() {
        let eigene = nachricht("ChatMessage", "!so", None);
        assert!(!eigene.fremd() && eigene.darf(Was::Punkte) && eigene.darf_wirken());

        let r = Regeln::default();
        let f = nachricht("ChatMessage", "Hallo", Some(&r));
        assert!(f.fremd() && f.darf(Was::Anzeigen));
        for was in [Was::Befehle, Was::Punkte, Was::Zaehlen, Was::Begruessen] {
            assert!(!f.darf(was), "{was:?}");
        }
        assert!(!f.darf_wirken());

        let r = Regeln { befehle: true, ..r };
        assert!(nachricht("ChatMessage", " !so", Some(&r)).darf_wirken());
        assert!(!nachricht("ChatMessage", "Hallo", Some(&r)).darf_wirken());
        assert!(!nachricht("FirstWord", "!so", Some(&r)).darf_wirken());
        let r = Regeln {
            begruessen: true,
            ..Default::default()
        };
        assert!(nachricht("FirstWord", "Hallo", Some(&r)).darf_wirken());
    }

    #[tokio::test]
    async fn einstellen_aendert_nur_genanntes() {
        let core = crate::engine::tests::test_core();
        let v = json!({ "befehle": true, "punkte": "ja", "quatsch": true });
        core.call_op("chat.gemeinsamEinstellen", v).await.unwrap();
        let soll = Regeln {
            befehle: true,
            ..Default::default()
        };
        assert_eq!(core.gemeinsam_regeln(), soll);
    }
}
