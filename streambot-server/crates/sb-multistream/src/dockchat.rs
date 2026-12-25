//! Chat-Reiter im Dock des OBS-Plugins: Der Server schickt die Nachrichten von Twitch, YouTube und
//! Kick über obs-websocket (Vendor-Anfrage „chat“), das Plugin schickt Geschriebenes zurück
//! (Vendor-Event „chatSenden“).
//!
//! Jeder Eintrag hat eine laufende Nummer. Das Plugin antwortet mit der letzten, die es hat
//! (`stand`), und ob der Reiter überhaupt eingeschaltet ist (`an`). So kommt nach einem Neustart
//! von OBS der bisherige Chat noch einmal, und ausgeschaltet geht kein Chat über die Leitung.

use super::{Multistream, dock_text};
use parking_lot::Mutex;
use sb_core::event::Event;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::sync::broadcast::error::RecvError;

/// So viele Einträge bekommt ein frisch geöffnetes Dock
const VERLAUF: usize = 100;
/// Neue Nachrichten kurz sammeln, damit ein schneller Chat nicht für jede eine Anfrage braucht
const SAMMELN: Duration = Duration::from_millis(250);
/// Ohne neue Nachrichten: Verbindungen melden und nachsehen, ob OBS neu gestartet wurde
const RUHE: Duration = Duration::from_secs(5);
/// OBS nicht verbunden oder Plugin ohne Chat-Reiter
const FEHLT: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Verlauf {
    nummer: u64,
    liste: VecDeque<Value>,
}

impl Verlauf {
    fn dazu(&mut self, mut e: Value) {
        self.nummer += 1;
        e["n"] = json!(self.nummer);
        self.liste.push_back(e);
        while self.liste.len() > VERLAUF {
            self.liste.pop_front();
        }
    }

    /// Ereignis übernehmen; false, wenn es den Chat nicht betrifft
    fn ereignis(&mut self, ev: &Event) -> bool {
        let p = ev.source.to_lowercase();
        let arg = |k: &str| text(ev.args.get(k).unwrap_or(&Value::Null));
        match (ev.source.as_str(), ev.kind.as_str()) {
            ("Twitch" | "Kick", "ChatMessage")
            | ("YouTube", "Message" | "SuperChat" | "SuperSticker") => {
                let bits = arg("bits");
                let betrag = if !bits.is_empty() && bits != "0" {
                    format!("{bits} Bits")
                } else {
                    arg("formattedAmount")
                };
                self.dazu(json!({
                    "art": "text", "p": p, "zeit": ev.timestamp.timestamp(),
                    "id": arg("msgId"), "nutzer": arg("userId"), "name": arg("user"),
                    "farbe": arg("color"), "betrag": betrag, "text": arg("message"),
                    "rolle": ev.args.get("role").and_then(Value::as_i64).unwrap_or(1),
                }));
            }
            (_, "ChatMessageDeleted" | "MessageDeleted") => {
                self.weg(json!({ "art": "weg", "p": p, "id": arg("msgId") }), "id");
            }
            (_, "ChatUserCleared" | "UserBanned" | "UserTimedOut") => {
                self.weg(
                    json!({ "art": "weg", "p": p, "nutzer": arg("userId") }),
                    "nutzer",
                );
            }
            ("Twitch", "ChatCleared") => {
                self.liste.retain(|e| e["p"] != json!(p));
                self.dazu(json!({ "art": "weg", "p": p, "alle": true }));
            }
            _ => return false,
        }
        true
    }

    /// Gelöschtes auch aus dem Verlauf nehmen, sonst käme es beim nächsten Öffnen wieder
    fn weg(&mut self, e: Value, feld: &str) {
        if text(&e[feld]).is_empty() {
            return;
        }
        self.liste
            .retain(|x| !(x["art"] == "text" && x["p"] == e["p"] && x[feld] == e[feld]));
        self.dazu(e);
    }

    fn ab(&self, stand: u64) -> Vec<Value> {
        self.liste
            .iter()
            .filter(|e| e["n"].as_u64() > Some(stand))
            .cloned()
            .collect()
    }
}

#[derive(Default)]
pub struct DockChat {
    verlauf: Mutex<Verlauf>,
    wecken: Notify,
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

impl DockChat {
    fn hinweis(&self, text: String, fehler: bool) {
        self.verlauf.lock().dazu(json!({
            "art": "hinweis", "text": text, "fehler": fehler, "zeit": chrono::Utc::now().timestamp(),
        }));
        self.wecken.notify_one();
    }
}

impl Multistream {
    pub(crate) async fn dockchat_sammeln(self: Arc<Self>) {
        let mut rx = self.core.bus.subscribe();
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            if self.dockchat.verlauf.lock().ereignis(&ev) {
                self.dockchat.wecken.notify_one();
            } else if ev.source == "Obs" && ev.kind == "Event" {
                if ev.args.get("vendorName").and_then(Value::as_str) != Some("streambot") {
                    continue;
                }
                let d = ev.args.get("eventData").cloned().unwrap_or_default();
                match d["art"].as_str() {
                    Some("chatSenden") => {
                        let me = self.clone();
                        self.core.spawn_task(async move {
                            me.dockchat_senden(&text(&d["ziel"]), text(&d["text"]).trim())
                                .await;
                        });
                    }
                    // Reiter gerade ein- oder ausgeschaltet
                    Some("chatReiter") => self.dockchat.wecken.notify_one(),
                    _ => {}
                }
            } else if ev.source == "Obs" && ev.kind == "Connected" {
                self.dockchat.wecken.notify_one();
            }
        }
    }

    pub(crate) async fn dockchat_melden(self: Arc<Self>) {
        // unterscheidet nach einem Neustart des Servers alte Nummern von neuen
        let lauf = uuid::Uuid::new_v4().to_string();
        let mut stand = 0;
        let mut an = false;
        loop {
            let (liste, bis) = {
                let v = self.dockchat.verlauf.lock();
                (if an { v.ab(stand) } else { Vec::new() }, v.nummer)
            };
            let daten = json!({
                "lauf": lauf, "von": stand, "bis": if an { bis } else { stand },
                "liste": liste, "kanaele": self.dockchat_kanaele().await,
            });
            let pause = match self.plugin("chat", daten).await {
                Ok(r) => {
                    let war_an = std::mem::replace(&mut an, r["an"].as_bool().unwrap_or(false));
                    stand = r["stand"].as_u64().unwrap_or(0);
                    self.dock_englisch.store(
                        r["sprache"].as_str() == Some("en"),
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    // gleich weiter, wenn dem Plugin noch etwas fehlt
                    if an && (!war_an || stand < bis) {
                        SAMMELN
                    } else {
                        RUHE
                    }
                }
                Err(_) => {
                    (stand, an) = (0, false);
                    FEHLT
                }
            };
            if pause == SAMMELN {
                tokio::time::sleep(SAMMELN).await;
            } else if tokio::time::timeout(pause, self.dockchat.wecken.notified())
                .await
                .is_ok()
            {
                // ausgeschaltet oder ohne OBS nicht bei jeder Chatnachricht anfragen
                tokio::time::sleep(if an { SAMMELN } else { Duration::from_secs(1) }).await;
            }
        }
    }

    /// Verbundene Plattformen: liest = Nachrichten kommen an, schreibt = Senden geht gerade
    async fn dockchat_kanaele(&self) -> Vec<Value> {
        let mut l = Vec::new();
        let tw = self
            .core
            .status()
            .get("twitch")
            .cloned()
            .unwrap_or_default();
        if !tw["broadcaster"].is_null() {
            l.push(json!({ "id": "twitch", "liest": tw["eventsub"] == true, "schreibt": true }));
        }
        let c = self
            .core
            .call_op("chat.status", json!({}))
            .await
            .unwrap_or_default();
        let (yt, kick) = (&c["youtube"], &c["kick"]);
        if yt["verbunden"] == true {
            l.push(json!({ "id": "youtube", "liest": yt["liest"], "schreibt": yt["liest"] }));
        }
        if kick["verbunden"] == true {
            l.push(
                json!({ "id": "kick", "liest": kick["an"] == true && kick["abonniert"] == true,
                "schreibt": self.info.kick_hat_recht("chat:write") }),
            );
        }
        l
    }

    /// Schreibt als Streamer selbst, nicht als Bot (Kick erlaubt nur den Bot der eigenen App)
    async fn dockchat_senden(&self, ziel: &str, nachricht: &str) {
        if nachricht.is_empty() {
            return;
        }
        let kanaele = self.dockchat_kanaele().await;
        let ziele: Vec<&Value> = kanaele
            .iter()
            .filter(|k| k["id"] == ziel || (ziel == "alle" && k["schreibt"] == true))
            .collect();
        if ziele.is_empty() {
            self.dockchat_fehler("Kein Chat verbunden", nachricht);
        }
        for k in ziele {
            let id = text(&k["id"]);
            let name = match id.as_str() {
                "twitch" => "Twitch",
                "youtube" => "YouTube",
                _ => "Kick",
            };
            let r = self
                .core
                .call_op(
                    &format!("{id}.sendMessage"),
                    json!({ "message": nachricht, "bot": false }),
                )
                .await;
            match r {
                Err(e) => {
                    let e = format!("{e:#}");
                    // die Meldungen von YouTube und Kick nennen die Plattform meist schon selbst
                    let grund = if e.contains(name) {
                        e
                    } else {
                        format!("{name}: {e}")
                    };
                    self.dockchat_fehler(&grund, nachricht);
                }
                // Kommt der Chat nicht an, sähe man die eigene Nachricht sonst nirgends
                Ok(_) if k["liest"] != true => self
                    .dockchat
                    .hinweis(format!("→ {name}: {nachricht}"), false),
                Ok(_) => {}
            }
        }
    }

    fn dockchat_fehler(&self, grund: &str, nachricht: &str) {
        let mut g = json!(grund);
        if self.dock_englisch() {
            dock_text(&mut g);
        }
        self.dockchat
            .hinweis(format!("✗ {} → {nachricht}", text(&g)), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::args;

    fn nachricht(quelle: &str, id: &str, nutzer: &str) -> Event {
        let art = if quelle == "YouTube" {
            "Message"
        } else {
            "ChatMessage"
        };
        Event::new(
            quelle,
            art,
            args! { "msgId" => id, "userId" => nutzer, "user" => nutzer, "message" => "hallo", "role" => 3 },
        )
    }

    fn ids(v: &Verlauf, stand: u64) -> Vec<String> {
        v.ab(stand)
            .iter()
            .filter(|e| e["art"] == "text")
            .map(|e| text(&e["id"]))
            .collect()
    }

    #[test]
    fn verlauf_nur_neues() {
        let mut v = Verlauf::default();
        assert!(v.ereignis(&nachricht("Twitch", "a", "1")));
        assert!(v.ereignis(&nachricht("YouTube", "b", "2")));
        assert!(!v.ereignis(&Event::new("Twitch", "Follow", args! {})));
        assert_eq!(ids(&v, 0), ["a", "b"]);
        assert_eq!(ids(&v, 1), ["b"]);
        assert_eq!(v.ab(0)[0]["rolle"], 3);
        for i in 0..300 {
            v.ereignis(&nachricht("Kick", &i.to_string(), "3"));
        }
        assert_eq!(v.ab(0).len(), VERLAUF);
        assert_eq!(v.nummer, 302);
    }

    #[test]
    fn geloeschtes_kommt_nicht_wieder() {
        let mut v = Verlauf::default();
        for (q, id, n) in [
            ("Twitch", "a", "1"),
            ("Twitch", "b", "2"),
            ("Kick", "a", "1"),
        ] {
            v.ereignis(&nachricht(q, id, n));
        }
        v.ereignis(&Event::new(
            "Twitch",
            "ChatMessageDeleted",
            args! { "msgId" => "a" },
        ));
        assert_eq!(ids(&v, 0), ["b", "a"]);
        // wer die Nachricht schon hat, bekommt die Löschung
        assert_eq!(v.ab(3)[0]["art"], "weg");
        v.ereignis(&Event::new("Kick", "UserBanned", args! { "userId" => "1" }));
        assert_eq!(ids(&v, 0), ["b"]);
        v.ereignis(&Event::new("Twitch", "ChatCleared", args! {}));
        assert!(ids(&v, 0).is_empty());
        // ohne Kennung nichts löschen
        v.ereignis(&nachricht("Twitch", "", "9"));
        v.ereignis(&Event::new("Twitch", "ChatMessageDeleted", args! {}));
        assert_eq!(ids(&v, 0).len(), 1);
    }
}
