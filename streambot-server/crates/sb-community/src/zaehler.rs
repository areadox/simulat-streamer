//! Zahlen für das Zähler-Overlay: Zuschauer, Follower und Subs aller Plattformen plus
//! alles, was seit Streamstart passiert ist (neue Follower, Bits, Nachrichten …).
//!
//! Die Plattformen werden nur gefragt, wenn jemand die Zahlen sehen will (`zaehler.get`),
//! und auch dann höchstens alle paar Sekunden. YouTube seltener, weil Google nur
//! 10.000 Abfragen am Tag erlaubt.

use anyhow::{Result, anyhow};
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use sb_core::util::value_to_text;
use sb_core::{CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SETTINGS_KEY: &str = "zaehler";
/// (Plattform, Abstand der Abfragen)
const QUELLEN: [(&str, Duration); 3] = [
    ("twitch", Duration::from_secs(20)),
    ("youtube", Duration::from_secs(60)),
    ("kick", Duration::from_secs(30)),
];
/// So lange gelten alte Zahlen weiter, wenn eine Plattform nicht antwortet
const VERALTET: Duration = Duration::from_secs(300);

/// Was seit Streamstart passiert ist
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sitzung {
    pub start: Option<DateTime<Utc>>,
    pub follower: i64,
    pub subs: i64,
    pub resubs: i64,
    pub geschenkt: i64,
    pub bits: i64,
    pub spenden: f64,
    pub waehrung: String,
    pub raids: i64,
    pub nachrichten: i64,
    pub chatter: BTreeSet<String>,
    pub spitze: i64,
}

impl Sitzung {
    /// Zählt ein Ereignis mit. `true` = etwas hat sich geändert.
    fn on_event(&mut self, ev: &Event) -> bool {
        let a = &ev.args;
        let zahl = |k: &str| {
            a.get(k)
                .and_then(|x| x.as_f64().or_else(|| x.as_str()?.trim().parse().ok()))
                .unwrap_or(0.0)
        };
        match (ev.source.as_str(), ev.kind.as_str()) {
            ("Twitch" | "Kick", "Follow") => self.follower += 1,
            ("Twitch", "Sub") | ("YouTube", "NewSponsor") | ("Kick", "Subscription") => {
                self.subs += 1
            }
            ("Twitch", "ReSub") | ("YouTube", "MemberMileStone") | ("Kick", "Resubscription") => {
                self.resubs += 1
            }
            // eine Gift-Bombe kommt zusätzlich als einzelne GiftSubs, darum nur die zählen
            ("Twitch", "GiftSub")
            | ("YouTube", "GiftMembershipReceived")
            | ("Kick", "GiftSubscription") => {
                self.subs += 1;
                self.geschenkt += 1;
            }
            ("Twitch", "Cheer") => self.bits += zahl("bits") as i64,
            ("Twitch", "Raid") => self.raids += 1,
            _ if ev.is_echo() => return false,
            _ if ev.is_chat() => {
                self.nachrichten += 1;
                if a.get("isBroadcaster").and_then(|x| x.as_bool()) != Some(true) {
                    let login = a.get("userName").or(a.get("user")).map(value_to_text);
                    if let Some(l) = login.filter(|l| !l.is_empty()) {
                        self.chatter.insert(l.to_lowercase());
                    }
                }
            }
            ("StreamElements", "Tip")
            | ("Streamlabs", "Donation")
            | ("Kofi", "Donation")
            | ("YouTube", "SuperChat" | "SuperSticker") => {
                self.spenden += zahl("amount");
                if let Some(w) = a.get("currency").and_then(|x| x.as_str()) {
                    self.waehrung = w.to_uppercase();
                }
            }
            _ => return false,
        }
        true
    }

    /// Neuer Stream: alles auf null. Derselbe Start (EventSub und Helix melden ihn beide,
    /// auf die Sekunde genau oder mit Bruchteilen) ändert nichts.
    fn stream_start(&mut self, start: DateTime<Utc>) -> bool {
        if self
            .start
            .is_some_and(|s| (s - start).num_seconds().abs() < 120)
        {
            return false;
        }
        *self = Sitzung {
            start: Some(start),
            ..Default::default()
        };
        true
    }
}

#[derive(Default)]
struct Quelle {
    /// letzte Abfrage (auch fehlgeschlagene)
    gefragt: Option<Instant>,
    erfolg: Option<Instant>,
    laeuft: bool,
    werte: Value,
}

struct Zustand {
    sitzung: Sitzung,
    /// noch nicht gespeicherte Änderungen
    offen: bool,
    quellen: [Quelle; 3],
}

pub struct Zaehler {
    core: CoreRef,
    z: Mutex<Zustand>,
}

fn zeit(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// Summe über alle Plattformen, die eine Zahl liefern (keine = keine Zahl)
fn summe(werte: &[&Value]) -> Value {
    let l: Vec<i64> = werte.iter().filter_map(|v| v.as_i64()).collect();
    if l.is_empty() {
        Value::Null
    } else {
        json!(l.iter().sum::<i64>())
    }
}

impl Zaehler {
    fn speichern(&self, z: &mut Zustand) {
        if z.offen {
            z.offen = false;
            if let Err(e) = self.core.store.set_setting(SETTINGS_KEY, &z.sitzung) {
                tracing::warn!("Zähler speichern: {e:#}");
            }
        }
    }

    fn on_event(&self, ev: &Event) {
        let mut z = self.z.lock();
        if ev.source == "Twitch" && ev.kind == "StreamOnline" {
            let start = ev.args.get("startedAt").and_then(zeit);
            z.offen |= z.sitzung.stream_start(start.unwrap_or(ev.timestamp));
        } else if z.sitzung.on_event(ev) {
            z.offen = true;
            // Gesamtzahlen gleich neu holen
            if matches!(ev.kind.as_str(), "Follow" | "Sub" | "GiftSub") {
                z.quellen[0].gefragt = None;
            }
        }
    }

    async fn helix(&self, path: &str, query: Value) -> Result<Value> {
        self.core
            .call_op(
                "twitch.helix",
                json!({ "method": "GET", "path": path, "query": query }),
            )
            .await
    }

    async fn twitch(&self) -> Result<Value> {
        let st = self.core.call_op("twitch.status", json!({})).await?;
        let id = st["broadcaster"]["id"]
            .as_str()
            .ok_or_else(|| anyhow!("Twitch ist nicht verbunden"))?;
        let (stream, follower, subs) = tokio::join!(
            self.helix("/streams", json!({ "user_id": id })),
            self.helix(
                "/channels/followers",
                json!({ "broadcaster_id": id, "first": 1 })
            ),
            self.helix(
                "/subscriptions",
                json!({ "broadcaster_id": id, "first": 1 })
            ),
        );
        let stream = stream?["data"][0].clone();
        // Subs gibt es erst ab Affiliate; Fehler dort dürfen den Rest nicht verhindern
        let subs = subs.unwrap_or_else(|e| {
            tracing::debug!("Zähler: Twitch-Subs: {e:#}");
            Value::Null
        });
        let follower = follower.unwrap_or_else(|e| {
            tracing::debug!("Zähler: Twitch-Follower: {e:#}");
            Value::Null
        });
        Ok(json!({
            "live": stream.is_object(),
            "start": stream["started_at"],
            "zuschauer": stream["viewer_count"].as_i64().unwrap_or(0),
            "follower": follower["total"],
            // Twitch zählt den Streamer selbst als Sub mit
            "subs": subs["total"].as_i64().map(|n| (n - 1).max(0)),
            "punkte": subs["points"],
        }))
    }

    async fn abfragen(self: Arc<Self>, i: usize) {
        let plattform = QUELLEN[i].0;
        let r = if plattform == "twitch" {
            self.twitch().await
        } else {
            self.core
                .call_op("streaminfo.zahlen", json!({ "plattform": plattform }))
                .await
        };
        let mut z = self.z.lock();
        if i == 0
            && let Ok(v) = &r
            && v["live"] == json!(true)
            && let Some(s) = zeit(&v["start"])
        {
            // Streamstart verpasst (z. B. Server war aus): hier nachholen
            z.offen |= z.sitzung.stream_start(s);
        }
        let q = &mut z.quellen[i];
        q.laeuft = false;
        match r {
            Ok(v) => {
                q.erfolg = Some(Instant::now());
                q.werte = v;
            }
            Err(e) => {
                tracing::debug!("Zähler: {plattform}: {e:#}");
                if q.erfolg.is_none_or(|t| t.elapsed() > VERALTET) {
                    q.werte = Value::Null;
                }
            }
        }
        let zuschauer = z.zuschauer();
        if z.quellen.iter().any(|q| q.werte["live"] == json!(true))
            && let Some(n) = zuschauer.as_i64()
            && n > z.sitzung.spitze
        {
            z.sitzung.spitze = n;
            z.offen = true;
        }
    }

    /// Fällige Abfragen starten. Beim allerersten Mal kurz auf die Zahlen warten.
    async fn aktualisieren(self: &Arc<Self>) {
        let mut warten = Vec::new();
        for (i, (_, abstand)) in QUELLEN.iter().enumerate() {
            let erstes_mal = {
                let q = &mut self.z.lock().quellen[i];
                if q.laeuft || q.gefragt.is_some_and(|t| t.elapsed() < *abstand) {
                    continue;
                }
                q.laeuft = true;
                q.gefragt = Some(Instant::now());
                q.erfolg.is_none()
            };
            let t = tokio::spawn(self.clone().abfragen(i));
            if erstes_mal {
                warten.push(t);
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(4), async {
            for t in warten {
                let _ = t.await;
            }
        })
        .await;
    }

    pub async fn get(self: &Arc<Self>) -> Value {
        self.aktualisieren().await;
        let mut z = self.z.lock();
        self.speichern(&mut z);
        z.json()
    }
}

impl Zustand {
    fn zuschauer(&self) -> Value {
        let [t, y, k] = &self.quellen;
        summe(&[
            &t.werte["zuschauer"],
            &y.werte["zuschauer"],
            &k.werte["zuschauer"],
        ])
    }

    fn json(&self) -> Value {
        let [t, y, k] = [
            &self.quellen[0].werte,
            &self.quellen[1].werte,
            &self.quellen[2].werte,
        ];
        let s = &self.sitzung;
        let live = [t, y, k].iter().any(|q| q["live"] == json!(true));
        let mut w = Map::new();
        for (name, wert) in [
            ("zuschauer", self.zuschauer()),
            ("zuschauerTwitch", t["zuschauer"].clone()),
            ("zuschauerYoutube", y["zuschauer"].clone()),
            ("zuschauerKick", k["zuschauer"].clone()),
            ("spitze", json!(s.spitze)),
            ("follower", t["follower"].clone()),
            ("aboYoutube", y["abonnenten"].clone()),
            ("subs", summe(&[&t["subs"], &k["subs"]])),
            ("subsTwitch", t["subs"].clone()),
            ("subsKick", k["subs"].clone()),
            ("subPunkte", t["punkte"].clone()),
            ("neueFollower", json!(s.follower)),
            ("neueSubs", json!(s.subs)),
            ("resubs", json!(s.resubs)),
            ("geschenkt", json!(s.geschenkt)),
            ("bits", json!(s.bits)),
            ("spenden", json!(s.spenden)),
            ("raids", json!(s.raids)),
            ("nachrichten", json!(s.nachrichten)),
            ("chatter", json!(s.chatter.len())),
            (
                "laufzeit",
                match s.start.filter(|_| live) {
                    Some(t) => json!((Utc::now() - t).num_seconds().max(0)),
                    None => json!(0),
                },
            ),
        ] {
            w.insert(name.into(), wert);
        }
        json!({
            "live": live,
            "waehrung": if s.waehrung.is_empty() { "EUR" } else { &s.waehrung },
            "werte": w,
        })
    }
}

pub fn start(core: &CoreRef) -> Arc<Zaehler> {
    let me = Arc::new(Zaehler {
        core: core.clone(),
        z: Mutex::new(Zustand {
            sitzung: core.store.setting(SETTINGS_KEY).unwrap_or_default(),
            offen: false,
            quellen: Default::default(),
        }),
    });
    let m = me.clone();
    let mut rx = core.bus.subscribe();
    core.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => m.on_event(&ev),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
    // auch ohne offenes Overlay regelmäßig sichern
    let m = me.clone();
    core.spawn_task(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            m.speichern(&mut m.z.lock());
        }
    });
    let m = me.clone();
    core.register_op(
        "zaehler.get",
        "Zahlen fürs Zähler-Overlay: Zuschauer, Follower, Subs und alles seit Streamstart.",
        move |_, _| {
            let m = m.clone();
            async move { Ok(m.get().await) }
        },
    );
    let m = me.clone();
    core.register_op(
        "zaehler.nullen",
        "Zähler seit Streamstart auf 0 setzen (Laufzeit bleibt).",
        move |_, _| {
            let m = m.clone();
            async move {
                let mut z = m.z.lock();
                z.sitzung = Sitzung {
                    start: z.sitzung.start,
                    ..Default::default()
                };
                z.offen = true;
                m.speichern(&mut z);
                Ok(json!({}))
            }
        },
    );
    me
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::args;

    fn ev(quelle: &str, art: &str, a: sb_core::Args) -> Event {
        Event::new(quelle, art, a)
    }

    #[test]
    fn zaehlt_seit_streamstart() {
        let mut s = Sitzung::default();
        assert!(s.on_event(&ev("Twitch", "Follow", args! {})));
        assert!(s.on_event(&ev("Twitch", "Sub", args! {})));
        assert!(!s.on_event(&ev("Twitch", "GiftBomb", args! { "gifts" => 2 })));
        for _ in 0..2 {
            s.on_event(&ev("Twitch", "GiftSub", args! { "fromSubBomb" => true }));
        }
        s.on_event(&ev("Twitch", "Cheer", args! { "bits" => 150 }));
        s.on_event(&ev(
            "Kofi",
            "Donation",
            args! { "amount" => 2.5, "currency" => "eur" },
        ));
        for wer in ["Anna", "anna", "Ben"] {
            s.on_event(&ev("Twitch", "ChatMessage", args! { "userName" => wer }));
        }
        assert_eq!((s.follower, s.subs, s.geschenkt, s.bits), (1, 3, 2, 150));
        assert_eq!((s.nachrichten, s.chatter.len()), (3, 2));
        assert_eq!((s.spenden, s.waehrung.as_str()), (2.5, "EUR"));
    }

    #[test]
    fn neuer_stream_setzt_zurueck() {
        let t = |x: &str| zeit(&json!(x)).unwrap();
        let mut s = Sitzung::default();
        assert!(s.stream_start(t("2026-12-23T18:00:00.123Z")));
        s.follower = 4;
        // Helix meldet denselben Start ohne Bruchteile
        assert!(!s.stream_start(t("2026-12-23T18:00:00Z")));
        assert_eq!(s.follower, 4);
        assert!(s.stream_start(t("2026-12-24T18:00:00Z")));
        assert_eq!(s.follower, 0);
    }

    #[test]
    fn summe_nur_ueber_vorhandene() {
        assert_eq!(summe(&[&json!(3), &Value::Null, &json!(4)]), json!(7));
        assert_eq!(summe(&[&Value::Null]), Value::Null);
    }
}
