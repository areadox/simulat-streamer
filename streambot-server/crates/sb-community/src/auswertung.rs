//! Live-Auswertung: hält während des Streams jede Minute fest, wie viele zuschauen und was seit
//! Streamstart passiert ist. Dazu jeder Wechsel von Titel und Kategorie, damit man sieht, was wie
//! gut lief. Vergangene Streams bleiben zum Vergleichen gespeichert.

use crate::num;
use crate::zaehler::{Sitzung, Zaehler, zeit};
use anyhow::{Result, anyhow, bail};
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use sb_core::util::value_to_text;
use sb_core::{CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So viele Streams bleiben gespeichert
const BEHALTEN: usize = 100;
/// Ereignisse je Stream (die ältesten fallen heraus)
const MAX_EREIGNISSE: usize = 500;
/// So lange darf der Stream weg sein (in Sekunden), ohne dass eine neue Auswertung beginnt
const PAUSE: i64 = 600;
/// Nach einem Startsignal auch YouTube und Kick fragen, bis einer live ist
const SUCHEN: Duration = Duration::from_secs(900);
/// Meldet Twitch einen neuen Titel, hinkt die Abfrage noch eine Weile hinterher
const TITEL_GILT: Duration = Duration::from_secs(300);
/// Etwas weniger als der Takt von einer Minute, damit keine Abfrage ausfällt
const MINUTE: Duration = Duration::from_secs(50);
/// YouTube seltener: Google erlaubt nur 10.000 Abfragen am Tag, und die braucht auch der Chat
const YOUTUBE: Duration = Duration::from_secs(170);
const PLATTFORMEN: [&str; 3] = ["Twitch", "YouTube", "Kick"];

/// Summen seit Beginn der Auswertung zu einem Zeitpunkt
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Stand {
    nachrichten: i64,
    follower: i64,
    subs: i64,
}

/// Messung einer Minute
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Punkt {
    /// Unix-Sekunden
    t: i64,
    /// Zuschauer bei Twitch, YouTube und Kick (`None` = dort nicht live)
    z: [Option<i64>; 3],
    #[serde(flatten)]
    stand: Stand,
}

impl Punkt {
    fn zuschauer(&self) -> i64 {
        self.z.iter().flatten().sum()
    }
}

/// Zeitraum mit gleichem Titel und gleicher Kategorie
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Abschnitt {
    t: i64,
    titel: String,
    kategorie: String,
    /// Summen beim Wechsel
    stand: Stand,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Ereignis {
    t: i64,
    art: String,
    name: String,
    wert: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct Chatter {
    name: String,
    nachrichten: i64,
    /// schreibt in diesem Stream zum ersten Mal
    neu: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Stream {
    /// Streamstart in Unix-Sekunden, zugleich der Schlüssel in der Datenbank
    start: i64,
    /// ab hier wurde gemessen (später als `start`, wenn der Server erst danach lief)
    ab: i64,
    zahlen: Sitzung,
    punkte: Vec<Punkt>,
    abschnitte: Vec<Abschnitt>,
    ereignisse: Vec<Ereignis>,
    chatter: BTreeMap<String, Chatter>,
}

/// Durchschnitt und Spitze der Zuschauer: (Durchschnitt, Spitze, Zeitpunkt der Spitze)
fn zuschauer<'a>(punkte: impl Iterator<Item = &'a Punkt>) -> Option<(f64, i64, i64)> {
    let (mut n, mut summe, mut spitze) = (0, 0, None::<(i64, i64)>);
    for p in punkte {
        let z = p.zuschauer();
        n += 1;
        summe += z;
        if spitze.is_none_or(|(s, _)| z > s) {
            spitze = Some((z, p.t));
        }
    }
    spitze.map(|(s, t)| (summe as f64 / n as f64, s, t))
}

impl Stream {
    fn neu(start: i64, jetzt: i64) -> Self {
        Stream {
            start,
            ab: jetzt,
            ..Default::default()
        }
    }

    fn zuletzt(&self) -> i64 {
        self.punkte.last().map_or(self.ab, |p| p.t)
    }

    /// Gehört ein jetzt laufender Stream noch zu dieser Auswertung?
    fn geht_weiter(&self, start: Option<i64>, jetzt: i64) -> bool {
        start.is_some_and(|s| (s - self.start).abs() < 120) || jetzt - self.zuletzt() <= PAUSE
    }

    fn stand(&self) -> Stand {
        Stand {
            nachrichten: self.zahlen.nachrichten,
            follower: self.zahlen.follower,
            subs: self.zahlen.subs,
        }
    }

    /// Zählt ein Ereignis. `schon_da` sagt, ob ein Chatter vor diesem Zeitpunkt schon bekannt war.
    fn on_event(&mut self, ev: &Event, schon_da: impl Fn(&str, i64) -> bool) {
        if !self.zahlen.on_event(ev) {
            return;
        }
        let a = &ev.args;
        let text = |k: &str| a.get(k).map(value_to_text).unwrap_or_default();
        let zahl = |k: &str| text(k).trim().parse::<f64>().unwrap_or(0.0);
        let ja = |k: &str| a.get(k).and_then(Value::as_bool) == Some(true);
        // die Liste der Sitzung dient nur als Zwischenschritt, hier wird je Chatter gezählt
        for login in std::mem::take(&mut self.zahlen.chatter) {
            let ab = self.ab;
            let c = self.chatter.entry(login).or_insert_with_key(|l| Chatter {
                neu: !schon_da(l, ab),
                ..Default::default()
            });
            c.name = Some(text("user"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| text("userName"));
            c.nachrichten += 1;
        }
        let (art, wert) = match ev.kind.as_str() {
            _ if ev.is_chat() => return,
            "Follow" => ("follow", 0.0),
            "Sub" | "NewSponsor" | "Subscription" => ("sub", 0.0),
            "ReSub" | "MemberMileStone" | "Resubscription" => ("resub", zahl("cumulative")),
            "GiftSub" | "GiftMembershipReceived" | "GiftSubscription" => ("geschenkt", 1.0),
            "Cheer" => ("bits", zahl("bits")),
            "Raid" => ("raid", zahl("viewers")),
            _ => ("spende", zahl("amount")),
        };
        let name = if ja("anonymous") {
            String::new()
        } else {
            text("user")
        };
        let t = ev.timestamp.timestamp();
        // Gift-Bomben kommen als einzelne Subs an: zu einem Eintrag zusammenfassen
        if art == "geschenkt"
            && let Some(l) = self.ereignisse.last_mut()
            && l.art == art
            && l.name == name
            && t - l.t < 30
        {
            l.wert += 1.0;
            return;
        }
        self.ereignisse.push(Ereignis {
            t,
            art: art.into(),
            name,
            wert,
        });
        if self.ereignisse.len() > MAX_EREIGNISSE {
            self.ereignisse.remove(0);
        }
    }

    /// Titel und Kategorie merken; ein Wechsel beginnt einen neuen Abschnitt.
    fn info(&mut self, t: i64, titel: &str, kategorie: &str) {
        if titel.is_empty() && kategorie.is_empty() {
            return;
        }
        let gleich = |a: &Abschnitt| a.titel == titel && a.kategorie == kategorie;
        if self.abschnitte.last().is_some_and(gleich) {
            return;
        }
        // noch keine Messung im letzten Abschnitt: Titel und Kategorie wurden kurz nacheinander geändert
        let zuletzt = self.zuletzt();
        if self
            .abschnitte
            .last()
            .is_some_and(|a| self.punkte.is_empty() || a.t > zuletzt)
        {
            let alt = self.abschnitte.pop().unwrap();
            if self.abschnitte.last().is_some_and(gleich) {
                return;
            }
            self.abschnitte.push(Abschnitt {
                titel: titel.into(),
                kategorie: kategorie.into(),
                ..alt
            });
            return;
        }
        self.abschnitte.push(Abschnitt {
            t: if self.abschnitte.is_empty() {
                self.ab
            } else {
                t
            },
            titel: titel.into(),
            kategorie: kategorie.into(),
            stand: if self.abschnitte.is_empty() {
                Stand::default()
            } else {
                self.stand()
            },
        });
    }

    fn messen(&mut self, t: i64, z: [Option<i64>; 3]) {
        let stand = self.stand();
        self.punkte.push(Punkt { t, z, stand });
    }

    fn abschnitte_json(&self) -> Vec<Value> {
        let ende = self.zuletzt();
        (0..self.abschnitte.len())
            .map(|i| {
                let a = &self.abschnitte[i];
                let (bis, stand) = self
                    .abschnitte
                    .get(i + 1)
                    .map_or((ende, self.stand()), |n| (n.t, n.stand));
                let z = zuschauer(self.punkte.iter().filter(|p| {
                    p.t >= a.t && (p.t < bis || (p.t == bis && i + 1 == self.abschnitte.len()))
                }));
                json!({
                    "t": a.t,
                    "bis": bis,
                    "titel": a.titel,
                    "kategorie": a.kategorie,
                    "schnitt": z.map(|z| z.0),
                    "spitze": z.map(|z| z.1),
                    "nachrichten": stand.nachrichten - a.stand.nachrichten,
                    "follower": stand.follower - a.stand.follower,
                    "subs": stand.subs - a.stand.subs,
                })
            })
            .collect()
    }

    /// Kurzfassung für die Liste der Streams
    fn kopf(&self) -> Value {
        let z = zuschauer(self.punkte.iter());
        json!({
            "start": self.start,
            "ab": self.ab,
            "ende": self.zuletzt(),
            "titel": self.abschnitte.last().map(|a| &a.titel),
            "schnitt": z.map(|z| z.0),
            "spitze": z.map(|z| z.1),
            "spitzeUm": z.map(|z| z.2),
            "nachrichten": self.zahlen.nachrichten,
            "chatter": self.chatter.len(),
            "follower": self.zahlen.follower,
            "subs": self.zahlen.subs,
            "abschnitte": self.abschnitte_json(),
        })
    }

    fn json(&self, live: bool) -> Value {
        let mut v = self.kopf();
        let s = &self.zahlen;
        let mut top: Vec<&Chatter> = self.chatter.values().collect();
        top.sort_by_key(|c| std::cmp::Reverse(c.nachrichten));
        top.truncate(10);
        for (k, x) in [
            ("live", json!(live)),
            ("plattformen", json!(PLATTFORMEN)),
            (
                "waehrung",
                json!(if s.waehrung.is_empty() {
                    "EUR"
                } else {
                    &s.waehrung
                }),
            ),
            ("resubs", json!(s.resubs)),
            ("geschenkt", json!(s.geschenkt)),
            ("bits", json!(s.bits)),
            ("spenden", json!(s.spenden)),
            ("raids", json!(s.raids)),
            (
                "neueChatter",
                json!(self.chatter.values().filter(|c| c.neu).count()),
            ),
            ("topChatter", json!(top)),
            ("punkte", json!(self.punkte)),
            ("ereignisse", json!(self.ereignisse)),
        ] {
            v[k] = x;
        }
        v
    }
}

/// Welche Kategorie lief über alle Streams wie gut? Die mit der längsten Zeit zuerst.
fn kategorien(koepfe: &[Value]) -> Vec<Value> {
    #[derive(Default)]
    struct Summe {
        streams: i64,
        sekunden: i64,
        /// Zuschauer mal Sekunden, für den gewichteten Durchschnitt
        zuschauer: f64,
        spitze: i64,
        nachrichten: i64,
        follower: i64,
    }
    let mut m: BTreeMap<&str, Summe> = BTreeMap::new();
    for k in koepfe {
        let mut hier: Vec<&str> = Vec::new();
        for a in k["abschnitte"].as_array().into_iter().flatten() {
            let (Some(name), Some(schnitt)) = (a["kategorie"].as_str(), a["schnitt"].as_f64())
            else {
                continue;
            };
            let zahl = |k: &str| a[k].as_i64().unwrap_or(0);
            let sekunden = zahl("bis") - zahl("t");
            if name.is_empty() || sekunden <= 0 {
                continue;
            }
            let s = m.entry(name).or_default();
            if !hier.contains(&name) {
                hier.push(name);
                s.streams += 1;
            }
            s.sekunden += sekunden;
            s.zuschauer += schnitt * sekunden as f64;
            s.spitze = s.spitze.max(zahl("spitze"));
            s.nachrichten += zahl("nachrichten");
            s.follower += zahl("follower");
        }
    }
    let mut l: Vec<(&str, Summe)> = m.into_iter().collect();
    l.sort_by_key(|(_, s)| std::cmp::Reverse(s.sekunden));
    l.into_iter()
        .map(|(name, s)| {
            json!({
                "kategorie": name,
                "streams": s.streams,
                "sekunden": s.sekunden,
                "schnitt": s.zuschauer / s.sekunden as f64,
                "spitze": s.spitze,
                "nachrichten": s.nachrichten,
                "follower": s.follower,
            })
        })
        .collect()
}

#[derive(Default)]
struct Zustand {
    /// läuft gerade oder war der letzte
    stream: Option<Stream>,
    laeuft: bool,
    /// bis dahin auch YouTube und Kick fragen, obwohl noch nichts live ist
    suchen_bis: Option<Instant>,
    /// Titel und Kategorie aus dem letzten Twitch-Ereignis
    gemeldet: Option<(Instant, String, String)>,
}

pub struct Auswertung {
    core: CoreRef,
    zaehler: Arc<Zaehler>,
    z: Mutex<Zustand>,
}

impl Auswertung {
    /// Der Stream läuft: Auswertung fortsetzen oder neu beginnen.
    fn beginnen(z: &mut Zustand, start: Option<DateTime<Utc>>, jetzt: i64) {
        let start = start.map(|s| s.timestamp());
        if !z
            .stream
            .as_ref()
            .is_some_and(|s| s.geht_weiter(start, jetzt))
        {
            z.stream = Some(Stream::neu(start.unwrap_or(jetzt), jetzt));
        }
        z.laeuft = true;
    }

    fn on_event(&self, ev: &Event) {
        let mut z = self.z.lock();
        match (ev.source.as_str(), ev.kind.as_str()) {
            ("Twitch" | "Kick", "StreamOnline") => {
                z.suchen_bis = Some(Instant::now() + SUCHEN);
                let start = ev.args.get("startedAt").and_then(zeit);
                Self::beginnen(&mut z, start, ev.timestamp.timestamp());
            }
            ("Obs", "StreamingStarted") => z.suchen_bis = Some(Instant::now() + SUCHEN),
            ("Twitch", "StreamUpdate") => {
                let text = |k: &str| ev.args.get(k).map(value_to_text).unwrap_or_default();
                let (titel, kategorie) = (text("title"), text("gameName"));
                if z.laeuft
                    && let Some(s) = &mut z.stream
                {
                    s.info(ev.timestamp.timestamp(), &titel, &kategorie);
                }
                z.gemeldet = Some((Instant::now(), titel, kategorie));
            }
            _ if z.laeuft => {
                let schon_da = |login: &str, ab: i64| {
                    let v = self.core.store.viewer(login).ok().flatten();
                    v.and_then(|v| DateTime::parse_from_rfc3339(&v.first_seen).ok())
                        .is_some_and(|t| t.timestamp() < ab)
                };
                if let Some(s) = &mut z.stream {
                    s.on_event(ev, schon_da);
                }
            }
            _ => {}
        }
    }

    async fn takt(&self) {
        let alle = {
            let z = self.z.lock();
            z.laeuft || z.suchen_bis.is_some_and(|t| t > Instant::now())
        };
        // ist nichts los, reicht ein Blick auf Twitch
        let werte = self
            .zaehler
            .messen([
                Some(MINUTE),
                alle.then_some(YOUTUBE),
                alle.then_some(MINUTE),
            ])
            .await;
        self.auswerten(&werte, Utc::now().timestamp());
    }

    fn auswerten(&self, werte: &[Value; 3], jetzt: i64) {
        let live = |v: &Value| v["live"] == json!(true);
        let mut z = self.z.lock();
        if !werte.iter().any(live) {
            if z.laeuft
                && z.stream
                    .as_ref()
                    .is_none_or(|s| jetzt - s.zuletzt() > PAUSE)
            {
                z.laeuft = false;
            }
            return;
        }
        let start = Some(&werte[0])
            .filter(|v| live(v))
            .and_then(|v| zeit(&v["start"]));
        Self::beginnen(&mut z, start, jetzt);
        let gemeldet = z
            .gemeldet
            .clone()
            .filter(|(t, ..)| live(&werte[0]) && t.elapsed() < TITEL_GILT);
        // Titel und Kategorie: Twitch, sonst Kick, sonst YouTube
        let erster = |k: &str| {
            [0, 2, 1]
                .iter()
                .filter(|i| live(&werte[**i]))
                .filter_map(|i| werte[*i][k].as_str())
                .find(|s| !s.is_empty())
                .unwrap_or_default()
        };
        let Some(s) = &mut z.stream else { return };
        match &gemeldet {
            Some((_, titel, kategorie)) => s.info(jetzt, titel, kategorie),
            None => s.info(jetzt, erster("titel"), erster("kategorie")),
        }
        s.messen(
            jetzt,
            werte
                .each_ref()
                .map(|v| v["zuschauer"].as_i64().filter(|_| live(v))),
        );
        let r = serde_json::to_string(s).map_err(Into::into).and_then(|d| {
            self.core
                .store
                .auswertung_speichern(s.start, &s.kopf(), &d, BEHALTEN)
        });
        if let Err(e) = r {
            tracing::warn!("Auswertung speichern: {e:#}");
        }
    }

    /// Ein Stream mit allen Daten; ohne Start der laufende oder letzte. `null` = noch keiner.
    fn stand(&self, start: Option<i64>) -> Result<Value> {
        let z = self.z.lock();
        if let Some(s) = &z.stream
            && !s.punkte.is_empty()
            && start.is_none_or(|t| t == s.start)
        {
            return Ok(s.json(z.laeuft));
        }
        match self.core.store.auswertung(start)? {
            Some(d) => Ok(serde_json::from_str::<Stream>(&d)?.json(false)),
            None if start.is_some() => Err(anyhow!("Stream nicht gefunden")),
            None => Ok(Value::Null),
        }
    }

    fn liste(&self) -> Result<Value> {
        let streams = self.core.store.auswertungen()?;
        let kategorien = kategorien(&streams);
        let z = self.z.lock();
        let laeuft = z.stream.as_ref().filter(|_| z.laeuft).map(|s| s.start);
        Ok(json!({ "streams": streams, "kategorien": kategorien, "laeuft": laeuft }))
    }

    fn loeschen(&self, start: i64) -> Result<Value> {
        let mut z = self.z.lock();
        if z.stream.as_ref().is_some_and(|s| s.start == start) {
            if z.laeuft {
                bail!("Dieser Stream läuft noch");
            }
            z.stream = None;
        }
        Ok(json!(self.core.store.auswertung_loeschen(start)?))
    }
}

pub fn start(core: &CoreRef, zaehler: Arc<Zaehler>) {
    let jetzt = Utc::now().timestamp();
    // nach einem Neustart mitten im Stream geht es mit denselben Zahlen weiter
    let stream = core
        .store
        .auswertung(None)
        .ok()
        .flatten()
        .and_then(|d| serde_json::from_str::<Stream>(&d).ok());
    let me = Arc::new(Auswertung {
        core: core.clone(),
        zaehler,
        z: Mutex::new(Zustand {
            laeuft: stream.as_ref().is_some_and(|s| s.geht_weiter(None, jetzt)),
            stream,
            ..Default::default()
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
    let m = me.clone();
    core.spawn_task(async move {
        // Anmeldungen beim Start abwarten
        tokio::time::sleep(Duration::from_secs(5)).await;
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            m.takt().await;
        }
    });
    let m = me.clone();
    core.register_op(
        "auswertung.stand",
        "Auswertung des laufenden oder letzten Streams mit allen Messwerten. {start? (aus auswertung.liste)}",
        move |_, v| {
            let m = m.clone();
            async move { m.stand(num(&v, "start")) }
        },
    );
    let m = me.clone();
    core.register_op(
        "auswertung.liste",
        "Kurzfassung der gespeicherten Streams und Vergleich der Kategorien.",
        move |_, _| {
            let m = m.clone();
            async move { m.liste() }
        },
    );
    core.register_op(
        "auswertung.loeschen",
        "Auswertung eines vergangenen Streams löschen. {start}",
        move |_, v| {
            let m = me.clone();
            async move { m.loeschen(num(&v, "start").ok_or_else(|| anyhow!("Start fehlt"))?) }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::args;

    fn chat(wer: &str) -> Event {
        Event::new(
            "Twitch",
            "ChatMessage",
            args! { "userName" => wer.to_lowercase(), "user" => wer },
        )
    }

    #[test]
    fn abschnitte_je_titel_und_kategorie() {
        let mut s = Stream::neu(0, 0);
        s.info(0, "Hallo", "Just Chatting");
        s.on_event(&chat("Anna"), |_, _| true);
        s.messen(60, [Some(10), None, Some(2)]);
        s.messen(120, [Some(20), None, Some(4)]);
        // erst die Kategorie, gleich danach der Titel: ein Wechsel, nicht zwei
        s.info(130, "Hallo", "Minecraft");
        s.info(131, "Wir bauen", "Minecraft");
        s.on_event(&chat("Ben"), |_, _| false);
        s.on_event(&chat("ben"), |_, _| false);
        s.on_event(
            &Event::new("Twitch", "Follow", args! { "user" => "Ben" }),
            |_, _| true,
        );
        s.messen(180, [Some(40), None, None]);

        let a = s.abschnitte_json();
        assert_eq!(a.len(), 2);
        assert_eq!(
            (&a[0]["schnitt"], &a[0]["spitze"]),
            (&json!(18.0), &json!(24))
        );
        assert_eq!(a[0]["nachrichten"], json!(1));
        assert_eq!(a[1]["titel"], json!("Wir bauen"));
        assert_eq!(
            (&a[1]["schnitt"], &a[1]["bis"]),
            (&json!(40.0), &json!(180))
        );
        assert_eq!(
            (&a[1]["nachrichten"], &a[1]["follower"]),
            (&json!(2), &json!(1))
        );

        let v = s.json(true);
        assert_eq!((&v["chatter"], &v["neueChatter"]), (&json!(2), &json!(1)));
        assert_eq!(v["topChatter"][0]["nachrichten"], json!(2));
        assert_eq!((&v["spitze"], &v["spitzeUm"]), (&json!(40), &json!(180)));

        // übersteht das Speichern
        let t = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Stream>(&t).unwrap(), s);
    }

    #[test]
    fn kurz_geaendert_und_zurueck_ist_kein_wechsel() {
        let mut s = Stream::neu(0, 0);
        s.info(0, "A", "Spiel");
        s.messen(60, [Some(1), None, None]);
        s.info(70, "B", "Spiel");
        s.info(80, "A", "Spiel");
        assert_eq!(s.abschnitte.len(), 1);
        // in derselben Minute gemessen: der Abschnitt bleibt stehen
        s.info(120, "C", "Spiel");
        s.messen(120, [Some(1), None, None]);
        s.info(130, "A", "Spiel");
        assert_eq!(s.abschnitte.len(), 3);
        // unbekannter Titel (Plattform antwortet nicht) ebenso
        s.info(140, "", "");
        assert_eq!(s.abschnitte.len(), 3);
    }

    #[test]
    fn gift_bombe_ist_ein_ereignis() {
        let mut s = Stream::neu(0, 0);
        for _ in 0..5 {
            s.on_event(
                &Event::new("Twitch", "GiftSub", args! { "user" => "Anna" }),
                |_, _| true,
            );
        }
        s.on_event(
            &Event::new("Twitch", "Raid", args! { "user" => "Ben", "viewers" => 12 }),
            |_, _| true,
        );
        assert_eq!(s.ereignisse.len(), 2);
        assert_eq!((s.ereignisse[0].wert, s.ereignisse[1].wert), (5.0, 12.0));
        assert_eq!(s.zahlen.geschenkt, 5);
    }

    #[test]
    fn kategorien_ueber_alle_streams() {
        let k = |liste: Value| json!({ "abschnitte": liste });
        let a = |kat: &str, t: i64, bis: i64, schnitt: f64| json!({ "kategorie": kat, "t": t, "bis": bis, "schnitt": schnitt, "spitze": 30, "nachrichten": 5, "follower": 1 });
        let v = kategorien(&[
            k(json!([
                a("Minecraft", 0, 3600, 10.0),
                a("EVE", 3600, 7200, 5.0),
                a("Minecraft", 7200, 10800, 10.0)
            ])),
            k(json!([
                a("Minecraft", 0, 7200, 20.0),
                a("", 7200, 9000, 9.0)
            ])),
        ]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0]["kategorie"], json!("Minecraft"));
        assert_eq!(
            (&v[0]["streams"], &v[0]["schnitt"]),
            (&json!(2), &json!(15.0))
        );
        assert_eq!(v[0]["nachrichten"], json!(15));
    }

    #[tokio::test]
    async fn stream_beginnt_pausiert_und_endet() {
        let core = sb_core::Core::new(
            sb_core::Config::from_env(),
            sb_core::Store::in_memory().unwrap(),
        );
        let a = Auswertung {
            core: core.clone(),
            zaehler: crate::zaehler::start(&core),
            z: Default::default(),
        };
        let aus = [json!({ "live": false }), Value::Null, Value::Null];
        let an = |start: &str, titel: &str| {
            [
                json!({ "live": true, "start": start, "zuschauer": 5, "titel": titel, "kategorie": "EVE Online" }),
                Value::Null,
                json!({ "live": true, "zuschauer": 2, "titel": "Kick" }),
            ]
        };
        let t0 = zeit(&json!("2026-12-24T18:00:00Z")).unwrap().timestamp();
        a.auswerten(&aus, t0);
        assert_eq!(a.stand(None).unwrap(), Value::Null);

        a.auswerten(&an("2026-12-24T18:00:00Z", "Eins"), t0 + 60);
        a.auswerten(&aus, t0 + 120); // kurzer Aussetzer
        a.auswerten(&an("2026-12-24T18:03:00Z", "Eins"), t0 + 240);
        let v = a.stand(None).unwrap();
        assert_eq!((&v["live"], &v["start"]), (&json!(true), &json!(t0)));
        assert_eq!(v["punkte"].as_array().unwrap().len(), 2);
        assert_eq!((&v["titel"], &v["schnitt"]), (&json!("Eins"), &json!(7.0)));
        assert!(a.loeschen(t0).is_err());

        a.auswerten(&aus, t0 + 240 + PAUSE + 1);
        assert_eq!(a.stand(None).unwrap()["live"], json!(false));

        a.auswerten(&an("2026-12-25T18:00:00Z", "Zwei"), t0 + 86400);
        assert_eq!(a.liste().unwrap()["streams"].as_array().unwrap().len(), 2);
        assert_eq!(a.stand(Some(t0)).unwrap()["titel"], json!("Eins"));
        assert!(a.loeschen(t0).unwrap().as_bool().unwrap());
        assert!(a.stand(Some(t0)).is_err());
    }
}
