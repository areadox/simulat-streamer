//! Musik aus „Jellyfin Stream Music“ (eigenes Programm auf dem Streaming-PC): laufender Titel,
//! Songwünsche aus Chat und Kanalpunkten und die Steuerung aus Actions.
//!
//! Das Programm verbindet sich über den WebSocket, nicht umgekehrt. Es meldet sich mit
//! `MusikStand`, hört auf `General.Custom` mit `{"musik": …}` und beantwortet Wünsche mit
//! `MusikAntwort`. Suche, Grenzen und Sperrliste liegen im Programm, darum gelten sie auch ohne
//! Server.

use crate::p;
use anyhow::{Result, anyhow, bail};
use parking_lot::Mutex;
use sb_core::commands::user_level;
use sb_core::gemeinsam::Was;
use sb_core::model::Permission;
use sb_core::{Args, CoreRef, Event, args, op};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const SETTINGS_KEY: &str = "musik";
/// Das Programm sucht dafür auf dem Musikserver
const ANTWORT_ZEIT: Duration = Duration::from_secs(20);
const WUNSCH_ABSTAND: Duration = Duration::from_secs(5);
const TITEL_ABSTAND: Duration = Duration::from_secs(10);
const MAX_BILD: usize = 1 << 20;
/// Twitch nimmt höchstens 500 Zeichen
const MAX_ZEICHEN: usize = 480;

const NICHT_VERBUNDEN: &str = "Jellyfin Stream Music ist gerade nicht verbunden";
/// Aktionen, die das Programm kennt
const AKTIONEN: &[&str] = &[
    "umschalten",
    "start",
    "pause",
    "weiter",
    "zurueck",
    "lauter",
    "leiser",
    "wuenscheAn",
    "wuenscheAus",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Einst {
    wunsch: bool,
    wunsch_befehl: String,
    wunsch_recht: Permission,
    titel: bool,
    titel_befehl: String,
    /// Kanalpunkte-Belohnung für Songwünsche, leer = keine
    belohnung_id: String,
    belohnung_name: String,
    /// Punkte zurückgeben, wenn der Wunsch nicht klappt
    erstatten: bool,
}

impl Default for Einst {
    fn default() -> Self {
        Einst {
            wunsch: false,
            wunsch_befehl: "!sr".into(),
            wunsch_recht: Permission::Everyone,
            titel: false,
            titel_befehl: "!song".into(),
            belohnung_id: String::new(),
            belohnung_name: String::new(),
            erstatten: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Titel {
    /// bei jedem Abspielen neu, auch wenn derselbe Titel noch einmal kommt
    id: String,
    titel: String,
    interpret: String,
    album: String,
    wunsch_von: String,
    dauer: f64,
}

impl Titel {
    /// `Interpret – Titel`
    fn song(&self) -> String {
        if self.interpret.is_empty() {
            self.titel.clone()
        } else {
            format!("{} – {}", self.interpret, self.titel)
        }
    }
}

struct Stand {
    /// Kennung der WebSocket-Verbindung, von der er stammt
    verbindung: String,
    titel: Option<Titel>,
    spielt: bool,
    position: f64,
    erhalten: Instant,
    naechster: String,
    /// nimmt das Programm gerade Wünsche an?
    wuensche: bool,
    /// Cover als `data:`-Adresse; der Musikserver ist von außen meist nicht erreichbar
    bild: String,
    /// Titel, für den `Musik.TitelGestartet` schon kam
    gemeldet: String,
}

pub struct Musik {
    core: CoreRef,
    stand: Mutex<Option<Stand>>,
    offen: Mutex<HashMap<String, oneshot::Sender<Value>>>,
    zuletzt: Mutex<HashMap<String, Instant>>,
}

/// Höchstens `n` Zeichen
fn kurz(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut k: String = s.chars().take(n - 1).collect();
    k.push('…');
    k
}

/// Text hinter dem Befehl; `None`, wenn die Nachricht ein anderer ist
fn hinter_befehl<'a>(befehl: &str, text: &'a str) -> Option<&'a str> {
    let text = text.trim();
    let (wort, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    (!befehl.is_empty() && wort.to_lowercase() == befehl.to_lowercase()).then_some(rest.trim())
}

/// Befehle fangen immer mit ! an und haben kein Leerzeichen
fn als_befehl(s: &str) -> String {
    let w = s.split_whitespace().next().unwrap_or("");
    let w = w.trim_start_matches('!');
    if w.is_empty() {
        String::new()
    } else {
        format!("!{w}")
    }
}

fn bild_ok(s: &str) -> bool {
    s.len() <= MAX_BILD
        && ["png", "jpeg", "webp", "gif"].iter().any(|t| {
            s.strip_prefix(&format!("data:image/{t};base64,"))
                .is_some_and(|b| {
                    b.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))
                })
        })
}

impl Musik {
    fn einst(&self) -> Einst {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn verbunden(&self) -> bool {
        self.stand.lock().is_some()
    }

    /// `true`, wenn `was` seit `abstand` nicht mehr dran war
    fn frei(&self, was: String, abstand: Duration) -> bool {
        let mut z = self.zuletzt.lock();
        z.retain(|_, t| t.elapsed() < Duration::from_secs(60));
        if z.get(&was).is_some_and(|t| t.elapsed() < abstand) {
            return false;
        }
        z.insert(was, Instant::now());
        true
    }

    fn json(&self, mit_bild: bool) -> Value {
        let s = self.stand.lock();
        let Some(s) = s.as_ref() else {
            return json!({ "verbunden": false });
        };
        let mut position = s.position;
        if s.spielt {
            position += s.erhalten.elapsed().as_secs_f64();
        }
        let mut v = json!({ "verbunden": true, "spielt": s.spielt, "wuensche": s.wuensche, "naechster": s.naechster });
        if let Some(t) = &s.titel {
            if t.dauer > 0.0 {
                position = position.min(t.dauer);
            }
            v["titel"] = json!({
                "id": t.id, "titel": t.titel, "interpret": t.interpret, "album": t.album, "song": t.song(),
                "wunschVon": t.wunsch_von, "dauer": t.dauer, "position": position,
            });
            if mit_bild {
                v["titel"]["bild"] = json!(s.bild);
            }
        }
        v
    }

    /// Nach jeder Änderung: Anzeige, Variablen und Overlays
    fn melden(&self) {
        let mut v = self.json(false);
        let t = v["titel"].take();
        let an = v["spielt"] == true;
        self.core.set_status(
            "musik",
            json!({ "verbunden": v["verbunden"], "spielt": an, "wuensche": v["wuensche"], "song": t["song"] }),
        );
        for (name, feld) in [
            ("musikSong", "song"),
            ("musikTitel", "titel"),
            ("musikInterpret", "interpret"),
            ("musikWunschVon", "wunschVon"),
        ] {
            let neu = if an { p(&t, feld) } else { String::new() };
            let alt = self.core.store.get_global(name, true);
            if alt.as_ref().and_then(Value::as_str).unwrap_or("") != neu {
                let _ = self.core.store.set_global(name, json!(neu), true);
            }
        }
        self.core
            .bus
            .publish(Event::new("Musik", "Stand", Args::new()));
    }

    /// `MusikStand` vom Programm. Das Bild kommt später nach, solange gilt das alte nur für
    /// denselben Titel.
    fn empfangen(&self, v: &Value) {
        let text = |k: &str| kurz(&p(v, k), 300);
        let zahl = |k: &str| {
            v[k].as_f64()
                .filter(|x| x.is_finite() && *x >= 0.0)
                .unwrap_or(0.0)
        };
        let titel = Some(Titel {
            id: text("titelId"),
            titel: text("titel"),
            interpret: text("interpret"),
            album: text("album"),
            wunsch_von: text("wunschVon"),
            dauer: zahl("dauer"),
        })
        .filter(|t| !t.titel.is_empty());
        let spielt = v["spielt"] == true && titel.is_some();
        let verbindung = p(v, "verbindung");
        let id = titel.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        let gestartet = {
            let mut st = self.stand.lock();
            let alt = st.take();
            let (alte_verbindung, alte_id, altes_bild, mut gemeldet) = match alt {
                Some(a) => (
                    a.verbindung,
                    a.titel.map(|t| t.id).unwrap_or_default(),
                    a.bild,
                    a.gemeldet,
                ),
                None => Default::default(),
            };
            let bild = match v["bild"].as_str() {
                Some(b) if bild_ok(b) => b.to_string(),
                None if alte_id == id && alte_verbindung == verbindung => altes_bild,
                _ => String::new(),
            };
            // Was beim Verbinden schon läuft, ist nicht neu, sondern nur neu für den Server
            if alte_verbindung != verbindung {
                gemeldet = id.clone();
            }
            let neu = spielt && gemeldet != id;
            if neu {
                gemeldet = id;
            }
            let gestartet = titel.clone().filter(|_| neu);
            *st = Some(Stand {
                verbindung,
                titel,
                spielt,
                position: zahl("position"),
                erhalten: Instant::now(),
                naechster: text("naechster"),
                wuensche: v["wuensche"] == true,
                bild,
                gemeldet,
            });
            gestartet
        };
        self.melden();
        if let Some(t) = gestartet {
            self.core.bus.publish(Event::new(
                "Musik",
                "TitelGestartet",
                args! { "song" => t.song(), "title" => t.titel, "artist" => t.interpret, "album" => t.album,
                "requestedBy" => t.wunsch_von, "duration" => t.dauer.round() as i64 },
            ));
        }
    }

    fn getrennt(&self, verbindung: &str) {
        {
            let mut s = self.stand.lock();
            if s.as_ref().is_none_or(|s| s.verbindung != verbindung) {
                return;
            }
            *s = None;
        }
        // wartende Wünsche nicht bis zum Zeitlimit hängen lassen
        self.offen.lock().clear();
        self.melden();
    }

    fn senden(&self, v: Value) -> Result<()> {
        if !self.verbunden() {
            bail!(NICHT_VERBUNDEN);
        }
        self.core.broadcast_json(&json!({ "musik": v }).to_string());
        Ok(())
    }

    /// Wunsch ans Programm geben. Ergebnis: hat es geklappt, und die Antwort für den Chat.
    async fn wunsch(&self, text: &str, user: &str) -> (bool, String) {
        let id = format!("{:032x}", rand::random::<u128>());
        let (tx, rx) = oneshot::channel();
        self.offen.lock().insert(id.clone(), tx);
        let r = match self
            .senden(json!({ "aktion": "wunsch", "id": id, "text": kurz(text, 200), "user": user }))
        {
            Ok(()) => tokio::time::timeout(ANTWORT_ZEIT, rx).await,
            Err(_) => {
                self.offen.lock().remove(&id);
                return (false, format!("{NICHT_VERBUNDEN}."));
            }
        };
        self.offen.lock().remove(&id);
        match r {
            Ok(Ok(v)) => (v["ok"] == true, chat_text(&v)),
            _ => (false, "Das Musikprogramm antwortet gerade nicht.".into()),
        }
    }

    async fn sagen(&self, plattform: &str, user: &str, text: &str) {
        let text = if user.is_empty() || text.starts_with('@') {
            text.to_string()
        } else {
            format!("@{user} {text}")
        };
        let r = self
            .core
            .call_op(
                &format!("{plattform}.sendMessage"),
                json!({ "message": kurz(&text, MAX_ZEICHEN), "__von": { "action": "Musik" } }),
            )
            .await;
        if let Err(e) = r {
            tracing::warn!("Musik: Antwort im Chat nicht möglich: {e:#}");
        }
    }

    fn titel_text(&self) -> String {
        let v = self.json(false);
        let t = &v["titel"];
        if v["spielt"] != true || t.is_null() {
            return "Gerade läuft keine Musik.".into();
        }
        let von = p(t, "wunschVon");
        let wunsch = if von.is_empty() {
            String::new()
        } else {
            format!(" (Wunsch von {von})")
        };
        format!("Gerade läuft: {}{wunsch}", p(t, "song"))
    }

    fn chat(self: &Arc<Self>, ev: &Event) {
        // ohne Programm still bleiben: Vielleicht wird heute gar keine Musik gespielt
        if ev.is_echo() || !ev.darf(Was::Befehle) || !self.verbunden() {
            return;
        }
        let text = ev.args.get("message").and_then(Value::as_str).unwrap_or("");
        if !text.trim_start().starts_with('!') {
            return;
        }
        let e = self.einst();
        let plattform = ev.source.to_lowercase();
        let feld = |k: &str| ev.args.get(k).and_then(Value::as_str).unwrap_or("");
        let user = Some(feld("user"))
            .filter(|u| !u.is_empty())
            .unwrap_or(feld("userName"))
            .to_string();
        let me = self.clone();
        if e.titel && hinter_befehl(&e.titel_befehl, text).is_some() {
            if self.frei(format!("titel:{plattform}"), TITEL_ABSTAND) {
                let antwort = self.titel_text();
                self.core
                    .spawn_task(async move { me.sagen(&plattform, "", &antwort).await });
            }
        } else if e.wunsch
            && let Some(rest) = hinter_befehl(&e.wunsch_befehl, text)
            && user_level(&ev.args) >= e.wunsch_recht
            && self.frei(format!("wunsch:{plattform}:{user}"), WUNSCH_ABSTAND)
        {
            let rest = rest.to_string();
            self.core.spawn_task(async move {
                let (_, antwort) = me.wunsch(&rest, &user).await;
                me.sagen(&plattform, &user, &antwort).await;
            });
        }
    }

    fn einloesung(self: &Arc<Self>, ev: &Event) {
        let e = self.einst();
        let feld = |k: &str| ev.args.get(k).and_then(Value::as_str).unwrap_or("");
        if e.belohnung_id.is_empty() || feld("rewardId") != e.belohnung_id {
            return;
        }
        let user = Some(feld("user"))
            .filter(|u| !u.is_empty())
            .unwrap_or(feld("userName"))
            .to_string();
        let text = feld("rawInput").to_string();
        let einloesung =
            json!({ "rewardId": feld("rewardId"), "redemptionId": feld("redemptionId") });
        let me = self.clone();
        self.core.spawn_task(async move {
            let (ok, mut antwort) = me.wunsch(&text, &user).await;
            if ok || e.erstatten {
                let f = if ok {
                    "twitch.fulfillRedemption"
                } else {
                    "twitch.cancelRedemption"
                };
                match me.core.call_op(f, einloesung).await {
                    Ok(_) if !ok => antwort.push_str(" Du bekommst deine Punkte zurück."),
                    Ok(_) => {}
                    // im Twitch-Dashboard angelegte Belohnungen darf nur der Streamer abschließen
                    Err(e) => tracing::warn!("Songwunsch: Einlösung nicht abgeschlossen: {e:#}"),
                }
            }
            me.sagen("twitch", &user, &antwort).await;
        });
    }

    fn einstellen(&self, v: &Value) -> Result<Value> {
        let mut alle = serde_json::to_value(self.einst())?;
        if let (Some(alt), Some(neu)) = (alle.as_object_mut(), v.as_object()) {
            for (k, x) in neu {
                if alt.contains_key(k) {
                    alt.insert(k.clone(), x.clone());
                }
            }
        }
        let mut e: Einst =
            serde_json::from_value(alle).map_err(|_| anyhow!("Ungültige Einstellungen"))?;
        e.wunsch_befehl = als_befehl(&e.wunsch_befehl);
        e.titel_befehl = als_befehl(&e.titel_befehl);
        if (e.wunsch && e.wunsch_befehl.is_empty()) || (e.titel && e.titel_befehl.is_empty()) {
            bail!("Der Chatbefehl fehlt");
        }
        if e.wunsch && e.titel && e.wunsch_befehl.to_lowercase() == e.titel_befehl.to_lowercase() {
            bail!("Die beiden Chatbefehle müssen verschieden sein");
        }
        self.core.store.set_setting(SETTINGS_KEY, &e)?;
        Ok(json!(e))
    }
}

pub fn start(core: &CoreRef) {
    let m = Arc::new(Musik {
        core: core.clone(),
        stand: Mutex::default(),
        offen: Mutex::default(),
        zuletzt: Mutex::default(),
    });
    // Variablen vom letzten Lauf leeren
    m.melden();

    let me = m.clone();
    let mut rx = core.bus.subscribe();
    core.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) if ev.is_chat() => me.chat(&ev),
                Ok(ev) if ev.source == "Twitch" && ev.kind == "RewardRedemption" => {
                    me.einloesung(&ev)
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });

    op!(
        core,
        m,
        "musik.stand",
        "Laufender Titel aus Jellyfin Stream Music. {bild? (true = mit Cover)}",
        |m, v| Ok(m.json(v["bild"] == true))
    );
    op!(
        core,
        m,
        "musik.einstellungen",
        "Songwünsche und Chatbefehle der Musik, ohne Felder nur lesen. {wunsch?, wunschBefehl?, wunschRecht?, titel?, titelBefehl?, belohnungId?, belohnungName?, erstatten?}",
        |m, v| if v.as_object().is_some_and(|o| !o.is_empty()) {
            m.einstellen(&v)
        } else {
            Ok(json!(m.einst()))
        }
    );
    op!(
        core,
        m,
        "musik.wunsch",
        "Songwunsch an Jellyfin Stream Music geben. {text, user?, antworten? (true = Antwort in den Twitch-Chat)}. Ergebnis: {ok, text}",
        |m, v| {
            let user = p(&v, "user");
            let user = user.trim().trim_start_matches('@');
            let (ok, text) = m.wunsch(&p(&v, "text"), user).await;
            if v["antworten"] == true {
                m.sagen("twitch", user, &text).await;
            }
            Ok(json!({ "ok": ok, "text": text }))
        }
    );
    op!(
        core,
        m,
        "musik.steuern",
        "Jellyfin Stream Music steuern. {aktion: umschalten|start|pause|weiter|zurueck|lauter|leiser|wuenscheAn|wuenscheAus}",
        |m, v| {
            let aktion = p(&v, "aktion");
            if !AKTIONEN.contains(&aktion.as_str()) {
                bail!("Unbekannte Aktion „{aktion}“ für „musik“");
            }
            m.senden(json!({ "aktion": aktion }))?;
            Ok(json!({ "ok": true }))
        }
    );
    // Die folgenden ruft nur der WebSocket-Server auf
    op!(
        core,
        m,
        "musik.empfangen",
        "Intern: Stand von Jellyfin Stream Music.",
        |m, v| {
            m.empfangen(&v);
            Ok(json!({}))
        }
    );
    op!(
        core,
        m,
        "musik.antwort",
        "Intern: Antwort auf einen Songwunsch.",
        |m, v| {
            if let Some(tx) = m.offen.lock().remove(&p(&v, "wunsch")) {
                let _ = tx.send(v);
            }
            Ok(json!({}))
        }
    );
    op!(
        core,
        m,
        "musik.getrennt",
        "Intern: Jellyfin Stream Music hat die Verbindung beendet.",
        |m, v| {
            m.getrennt(&p(&v, "verbindung"));
            Ok(json!({}))
        }
    );
}

/// Antwort des Programms für den Chat. Technische Fehler nennen Adressen, die Zuschauer nichts angehen.
fn chat_text(v: &Value) -> String {
    let text = p(v, "text");
    if v["ok"] != true && text.contains("://") {
        tracing::warn!("Songwunsch: Das Musikprogramm meldet einen Fehler beim Musikserver");
        return "Der Musikserver ist gerade nicht erreichbar.".into();
    }
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn fehler_ohne_adresse() {
        let t = |ok: bool, text: &str| chat_text(&json!({ "ok": ok, "text": text }));
        assert_eq!(
            t(
                false,
                "Suche fehlgeschlagen (error for url (http://nas:1/x))."
            ),
            "Der Musikserver ist gerade nicht erreichbar."
        );
        assert_eq!(t(false, "Nichts gefunden."), "Nichts gefunden.");
        assert_eq!(t(true, "„http://“ läuft jetzt"), "„http://“ läuft jetzt");
    }

    use super::*;
    use sb_core::{Config, Core, Store};

    type Gesagt = Arc<Mutex<Vec<String>>>;

    fn aufbau() -> (CoreRef, Gesagt) {
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        let gesagt = Gesagt::default();
        for name in [
            "twitch.sendMessage",
            "kick.sendMessage",
            "twitch.fulfillRedemption",
            "twitch.cancelRedemption",
        ] {
            let g = gesagt.clone();
            core.register_op(name, "", move |_, v| {
                let g = g.clone();
                async move {
                    let was = if name.ends_with("sendMessage") {
                        p(&v, "message")
                    } else {
                        p(&v, "redemptionId")
                    };
                    g.lock().push(format!("{name}: {was}"));
                    Ok(Value::Null)
                }
            });
        }
        start(&core);
        (core, gesagt)
    }

    async fn stand(core: &CoreRef, v: Value) {
        core.call_op("musik.empfangen", v).await.unwrap();
    }

    fn africa(id: &str) -> Value {
        json!({ "verbindung": "a", "titelId": id, "titel": "Africa", "interpret": "Toto", "dauer": 295, "position": 10,
            "spielt": true, "wuensche": true, "wunschVon": "Anna" })
    }

    /// Spielt das Programm: beantwortet jeden Wunsch, „nix“ mit einem Fehler
    fn programm(core: &CoreRef) {
        let (c, mut rx) = (core.clone(), core.bus.subscribe());
        tokio::spawn(async move {
            while let Ok(ev) = rx.recv().await {
                let m = &ev.data["musik"];
                if m["aktion"] == "wunsch" {
                    let ok = m["text"] != "nix";
                    let text = if ok {
                        "kommt als Nächstes"
                    } else {
                        "Nichts gefunden."
                    };
                    let v = json!({ "wunsch": m["id"], "ok": ok, "text": text });
                    c.call_op("musik.antwort", v).await.unwrap();
                }
            }
        });
    }

    async fn warte_auf(g: &Gesagt, n: usize) -> Vec<String> {
        for _ in 0..200 {
            if g.lock().len() >= n {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        std::mem::take(&mut *g.lock())
    }

    fn sagt(core: &CoreRef, wer: &str, text: &str) {
        core.bus.publish(Event::new(
            "Twitch",
            "ChatMessage",
            args! { "user" => wer, "userName" => wer.to_lowercase(), "message" => text },
        ));
    }

    #[tokio::test]
    async fn titel_und_variablen() {
        let (core, _) = aufbau();
        let mut rx = core.bus.subscribe();
        let variable = |n: &str| core.store.get_global(n, true).unwrap_or_default();
        // beim Verbinden läuft schon etwas: kein neuer Titel
        stand(&core, africa("1")).await;
        assert_eq!(rx.recv().await.unwrap().name(), "Musik.Stand");
        assert!(rx.try_recv().is_err());
        assert_eq!(variable("musikSong"), "Toto – Africa");
        let mut v = africa("1");
        v["bild"] = json!("data:image/png;base64,AAAA");
        stand(&core, v).await;
        let mit = json!({ "bild": true });
        let s = core.call_op("musik.stand", mit.clone()).await.unwrap();
        assert_eq!(s["titel"]["bild"], "data:image/png;base64,AAAA");
        assert!(s["titel"]["position"].as_f64().unwrap() >= 10.0);
        // nächster Titel: Ereignis, altes Bild ist weg
        rx.recv().await.unwrap();
        stand(&core, africa("2")).await;
        rx.recv().await.unwrap();
        let ev = rx.recv().await.unwrap();
        assert_eq!(ev.name(), "Musik.TitelGestartet");
        assert_eq!(ev.args["requestedBy"], "Anna");
        let s = core.call_op("musik.stand", mit).await.unwrap();
        assert_eq!(s["titel"]["bild"], "");
        // eine alte Verbindung räumt den neuen Stand nicht weg
        for (verbindung, da) in [("alt", true), ("a", false)] {
            let v = json!({ "verbindung": verbindung });
            core.call_op("musik.getrennt", v).await.unwrap();
            let s = core.call_op("musik.stand", Value::Null).await.unwrap();
            assert_eq!(s["verbunden"], da);
        }
        assert_eq!(variable("musikSong"), "");
        let steuern = core.call_op("musik.steuern", json!({ "aktion": "weiter" }));
        assert!(steuern.await.is_err());
    }

    #[tokio::test]
    async fn wuensche_aus_chat_und_kanalpunkten() {
        let (core, gesagt) = aufbau();
        programm(&core);
        let e =
            json!({ "wunsch": true, "titel": true, "titelBefehl": "song", "belohnungId": "r1" });
        let e = core.call_op("musik.einstellungen", e).await.unwrap();
        assert_eq!(e["titelBefehl"], "!song");
        // ohne Programm bleibt der Chat still, Punkte gehen aber zurück
        sagt(&core, "Bea", "!sr Africa");
        let einloesen = |text: &str| {
            core.bus.publish(Event::new(
                "Twitch",
                "RewardRedemption",
                args! { "user" => "Anna", "rewardId" => "r1", "redemptionId" => "e1", "rawInput" => text },
            ));
        };
        einloesen("Africa");
        let l = warte_auf(&gesagt, 2).await;
        assert_eq!(l[0], "twitch.cancelRedemption: e1");
        assert!(l[1].contains("nicht verbunden") && l[1].ends_with("Punkte zurück."));
        assert_eq!(l.len(), 2);

        stand(&core, africa("1")).await;
        sagt(&core, "Anna", "!SR Africa");
        assert_eq!(
            warte_auf(&gesagt, 1).await,
            ["twitch.sendMessage: @Anna kommt als Nächstes"]
        );
        // gleich noch einmal: zu schnell. Ein anderer Befehl mit gleichem Anfang zählt nicht.
        sagt(&core, "Anna", "!sr Rosanna");
        sagt(&core, "Carl", "!srx Rosanna");
        sagt(&core, "Carl", "!song");
        assert_eq!(
            warte_auf(&gesagt, 1).await,
            ["twitch.sendMessage: Gerade läuft: Toto – Africa (Wunsch von Anna)"]
        );
        einloesen("Africa");
        assert_eq!(
            warte_auf(&gesagt, 2).await[0],
            "twitch.fulfillRedemption: e1"
        );
        einloesen("nix");
        assert_eq!(
            warte_auf(&gesagt, 2).await,
            [
                "twitch.cancelRedemption: e1",
                "twitch.sendMessage: @Anna Nichts gefunden. Du bekommst deine Punkte zurück."
            ]
        );
        // nur für Mods
        let e = json!({ "wunschRecht": Permission::Moderator });
        core.call_op("musik.einstellungen", e).await.unwrap();
        sagt(&core, "Dora", "!sr Africa");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(gesagt.lock().is_empty());
        let gleich = json!({ "titelBefehl": "!SR" });
        assert!(core.call_op("musik.einstellungen", gleich).await.is_err());
    }

    #[test]
    fn bilder() {
        assert!(bild_ok("data:image/jpeg;base64,/9j/4AA="));
        assert!(!bild_ok("data:image/svg+xml;base64,AAAA"));
        assert!(!bild_ok("https://example.com/a.png"));
        assert!(!bild_ok("data:image/png;base64,\"><script>"));
    }
}
