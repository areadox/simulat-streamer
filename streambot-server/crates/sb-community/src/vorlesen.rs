//! Vorlesen: Chatnachrichten oder Ereignisse (Follows, Abos, Spenden …) als Sprache, gedacht für die
//! Ohren des Streamers. Gesprochen wird in [`crate::stimme`].
//!
//! Hörbar wird es auf der Seite `vorlesen.html` (sb-api), als Browserquelle in OBS oder in einem
//! Browser. Die Seite fragt per HTTP nach neuen Ansagen (`vorlesen.naechste`) und holt den Ton dazu
//! (`vorlesen.ton`). Erst dann rechnet der Server ihn aus: Hört niemand zu, kostet es nichts.

use crate::aktivitaeten::eintrag;
use crate::num;
use crate::stimme::{self, STIMMEN, Sprecher, Stimme};
use anyhow::{Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use parking_lot::Mutex;
use regex::Regex;
use sb_core::community::Aktivitaet;
use sb_core::util::p;
use sb_core::{CoreRef, Event, op};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::sync::watch;

const SETTINGS_KEY: &str = "vorlesen";
/// So viele Ansagen warten höchstens
const MAX_WARTEND: usize = 50;
/// Ältere Chatnachrichten fallen weg, sonst hängt das Vorlesen bei vollem Chat immer weiter hinterher
const CHAT_FRISCH: Duration = Duration::from_secs(45);
/// So lange wartet eine Abfrage der Seite auf etwas Neues
const WARTEN: Duration = Duration::from_secs(20);
/// Meldet sich eine Seite so lange nicht, hört sie nicht mehr zu
const HOERER_WEG: Duration = Duration::from_secs(30);

/// Was sich vorlesen lässt, wie in den Aktivitäten
const ARTEN: &[&str] = &[
    "follow",
    "sub",
    "resub",
    "geschenkt",
    "bits",
    "spende",
    "punkte",
    "raid",
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Modus {
    Aus,
    /// alle Chatnachrichten und die gewählten Ereignisse
    Chat,
    Ereignisse,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Einst {
    modus: Modus,
    arten: Vec<String>,
    stimme: String,
    tempo: f64,
    /// 0 bis 100
    lautstaerke: i64,
    /// „Anna sagt: …“ statt nur der Nachricht
    namen: bool,
    /// Zeichen je Nachricht, der Rest fällt weg
    hoechstens: usize,
    /// Namen (kleingeschrieben), deren Chatnachrichten nie vorgelesen werden
    auslassen: Vec<String>,
}

impl Default for Einst {
    fn default() -> Self {
        let l = |l: &[&str]| l.iter().map(|x| x.to_string()).collect();
        Einst {
            modus: Modus::Aus,
            arten: l(&ARTEN[..ARTEN.len() - 1]),
            stimme: STIMMEN[0].id.into(),
            tempo: 1.0,
            lautstaerke: 80,
            namen: true,
            hoechstens: 200,
            auslassen: l(&[
                "nightbot",
                "streamelements",
                "streamlabs",
                "moobot",
                "fossabot",
                "wizebot",
                "sery_bot",
            ]),
        }
    }
}

struct Ansage {
    /// steigt immer, auch über einen Neustart hinweg
    nr: u64,
    chat: bool,
    text: String,
    zeit: Instant,
}

struct Vorlesen {
    core: CoreRef,
    sprecher: Sprecher,
    wartend: Mutex<VecDeque<Ansage>>,
    neueste: watch::Sender<u64>,
    /// Alles bis zu dieser Nummer ist abgebrochen
    gestoppt: watch::Sender<u64>,
    /// zuletzt gesprochen, falls zwei Seiten zuhören
    toene: tokio::sync::Mutex<VecDeque<(u64, String)>>,
    /// offene Seiten: letzte Abfrage, und ob es OBS ist
    hoerer: Mutex<HashMap<String, (Instant, bool)>>,
}

static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:https?://|www\.)\S+").unwrap());

/// Macht aus einer Nachricht etwas, das sich vorlesen lässt: ohne Emotes, Emojis und Adressen,
/// Wiederholungen gekürzt. Leer, wenn nichts zum Sprechen übrig bleibt.
fn sprechbar(text: &str, fragmente: &Value, hoechstens: usize) -> String {
    let ohne_emotes = match fragmente.as_array() {
        Some(l) if !l.is_empty() => l
            .iter()
            .map(|f| match f["type"].as_str() {
                Some("emote" | "cheermote") => " ",
                _ => f["text"].as_str().unwrap_or(""),
            })
            .collect(),
        _ => text.to_string(),
    };
    let t = LINK.replace_all(&ohne_emotes, " Link ");
    let mut sauber = String::new();
    let (mut letztes, mut gleich) = (' ', 0);
    for c in t.chars() {
        let c = if c.is_alphanumeric() || ".,!?:;'’()%€$&+/-".contains(c) {
            c
        } else {
            ' '
        };
        gleich = if c == letztes { gleich + 1 } else { 1 };
        letztes = c;
        // „neeeeeein“ und „!!!!!!“, aber keine Zahlen verändern
        if c.is_ascii_digit() || gleich <= if c.is_alphabetic() { 3 } else { 1 } {
            sauber.push(c);
        }
    }
    let mut aus = String::new();
    let mut vorher = String::new();
    for wort in sauber.split_whitespace() {
        let klein = wort.to_lowercase();
        if klein == vorher && wort.chars().any(char::is_alphabetic) {
            continue;
        }
        // Geschrei buchstabiert die Stimme sonst
        let lang = wort.chars().filter(|c| c.is_alphabetic()).count() > 4;
        let wort = if lang && *wort == wort.to_uppercase() {
            &klein
        } else {
            wort
        };
        if aus.chars().count() + wort.chars().count() > hoechstens {
            // ein einzelnes Riesenwort wenigstens anfangen
            if aus.is_empty() {
                aus = wort.chars().take(hoechstens).collect();
            }
            break;
        }
        if !aus.is_empty() {
            aus.push(' ');
        }
        aus.push_str(wort);
        vorher = klein;
    }
    if aus.chars().any(char::is_alphanumeric) {
        aus
    } else {
        String::new()
    }
}

fn betrag(wert: f64, waehrung: &str, deutsch: bool) -> String {
    let zahl = if wert.fract() == 0.0 {
        format!("{wert:.0}")
    } else {
        format!("{wert:.2}")
    };
    let (zahl, einheit) = match (waehrung, deutsch) {
        ("EUR", true) => (zahl.replace('.', ","), "Euro"),
        ("USD", true) => (zahl.replace('.', ","), "Dollar"),
        ("CHF", true) => (zahl.replace('.', ","), "Franken"),
        ("EUR", false) => (zahl, "euros"),
        ("USD", false) => (zahl, "dollars"),
        (w, true) => (zahl.replace('.', ","), w),
        (w, false) => (zahl, w),
    };
    format!("{zahl} {einheit}")
}

/// Satz zu einem Ereignis in der Sprache der Stimme
fn satz(a: &Aktivitaet, deutsch: bool, hoechstens: usize) -> Option<String> {
    let rein = |t: &str| sprechbar(t, &Value::Null, hoechstens);
    let wer = Some(rein(&a.name))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| if deutsch { "Jemand" } else { "Someone" }.into());
    let (n, titel) = (a.wert as i64, rein(&a.titel));
    let bits = match a.quelle.as_str() {
        "Kick" => "Kicks",
        "YouTube" => "Jewels",
        _ => "Bits",
    };
    let mut s = match (a.art.as_str(), deutsch) {
        ("follow", true) => format!("{wer} folgt dir jetzt"),
        ("follow", false) => format!("{wer} is now following you"),
        ("sub", true) => format!("{wer} hat abonniert"),
        ("sub", false) => format!("{wer} subscribed"),
        ("resub", true) if n > 1 => format!("{wer} ist seit {n} Monaten dabei"),
        ("resub", false) if n > 1 => format!("{wer} subscribed for {n} months"),
        ("resub", true) => format!("{wer} hat das Abo verlängert"),
        ("resub", false) => format!("{wer} resubscribed"),
        ("geschenkt", true) if n > 1 => format!("{wer} verschenkt {n} Abos"),
        ("geschenkt", false) if n > 1 => format!("{wer} gifted {n} subs"),
        ("geschenkt", true) if titel.is_empty() => format!("{wer} verschenkt ein Abo"),
        ("geschenkt", false) if titel.is_empty() => format!("{wer} gifted a sub"),
        ("geschenkt", true) => format!("{wer} schenkt {titel} ein Abo"),
        ("geschenkt", false) => format!("{wer} gifted a sub to {titel}"),
        ("bits", true) => format!("{wer} schickt {n} {bits}"),
        ("bits", false) => format!("{wer} sent {n} {bits}"),
        ("spende", true) => format!("{wer} spendet {}", betrag(a.wert, &a.waehrung, true)),
        ("spende", false) => format!("{wer} donated {}", betrag(a.wert, &a.waehrung, false)),
        ("punkte", true) => format!("{wer} löst ein: {titel}"),
        ("punkte", false) => format!("{wer} redeemed: {titel}"),
        ("raid", true) => format!("Raid von {wer} mit {n} Zuschauern"),
        ("raid", false) => format!("Raid from {wer} with {n} viewers"),
        _ => return None,
    };
    let text = rein(&a.text);
    if text.is_empty() {
        s.push('.');
    } else {
        s = format!("{s}. {text}");
    }
    Some(s)
}

impl Vorlesen {
    fn einst(&self) -> Einst {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn stimme(e: &Einst) -> &'static Stimme {
        stimme::stimme(&e.stimme).unwrap_or(&STIMMEN[0])
    }

    /// Was zu diesem Ereignis gesagt wird; `true` = Chatnachricht
    fn text_zu(&self, ev: &Event) -> Option<(bool, String)> {
        let chat = ev.is_chat();
        if chat && (ev.is_echo() || !ev.darf_wirken()) {
            return None;
        }
        let e = self.einst();
        let an = |art: &str| e.arten.iter().any(|a| a == art);
        let deutsch = Self::stimme(&e).deutsch;
        if !chat {
            if e.modus == Modus::Aus {
                return None;
            }
            let a = eintrag(ev).filter(|a| an(&a.art))?;
            return satz(&a, deutsch, e.hoechstens).map(|t| (false, t));
        }
        if e.modus != Modus::Chat {
            return None;
        }
        let feld = |k: &str| ev.args.get(k).and_then(Value::as_str).unwrap_or("");
        // Twitch schickt Bits und Einlösungen mit Text zusätzlich als Chatnachricht
        let bits = ev.args.get("bits").and_then(Value::as_i64).unwrap_or(0) > 0;
        if bits && an("bits") || !feld("rewardId").is_empty() && an("punkte") {
            return None;
        }
        let text = feld("message");
        if text.trim_start().starts_with('!') {
            return None;
        }
        let name = Some(feld("user"))
            .filter(|n| !n.is_empty())
            .unwrap_or(feld("userName"));
        let weg = |n: &str| e.auslassen.contains(&n.to_lowercase());
        if weg(name) || weg(feld("userName")) {
            return None;
        }
        let text = sprechbar(text, &ev.data["message"]["fragments"], e.hoechstens);
        let name = sprechbar(name, &Value::Null, 40);
        if text.is_empty() {
            return None;
        }
        Some((
            true,
            match (e.namen && !name.is_empty(), deutsch) {
                (false, _) => text,
                (true, true) => format!("{name} sagt: {text}"),
                (true, false) => format!("{name} says: {text}"),
            },
        ))
    }

    fn ansagen(&self, chat: bool, text: String) {
        let mut w = self.wartend.lock();
        if w.len() >= MAX_WARTEND {
            let i = w.iter().position(|a| a.chat).unwrap_or(0);
            w.remove(i);
        }
        let nr = (*self.neueste.borrow() + 1).max(chrono::Utc::now().timestamp_millis() as u64);
        w.push_back(Ansage {
            nr,
            chat,
            text,
            zeit: Instant::now(),
        });
        self.neueste.send_replace(nr);
    }

    /// Bricht die laufende Ansage ab und verwirft alle wartenden
    fn stoppen(&self) {
        self.wartend.lock().clear();
        self.gestoppt.send_replace(*self.neueste.borrow());
    }

    fn hoerer(&self) -> (usize, bool) {
        let mut h = self.hoerer.lock();
        h.retain(|_, (t, _)| t.elapsed() < HOERER_WEG);
        (h.len(), h.values().any(|(_, obs)| *obs))
    }

    /// Abfrage der Seite. Ohne `nach` beginnt sie mit dem, was ab jetzt kommt.
    async fn naechste(&self, v: &Value) -> Value {
        let kennung: String = p(v, "hoerer").chars().take(40).collect();
        {
            let mut h = self.hoerer.lock();
            // Viele erfundene Kennungen sollen den Speicher nicht füllen
            if h.len() < 100 || h.contains_key(&kennung) {
                h.insert(kennung, (Instant::now(), p(v, "obs") == "1"));
            }
        }
        let Some(nach) = num(v, "nach").map(|n| n.max(0) as u64) else {
            return json!({ "nach": *self.neueste.borrow(), "stopp": *self.gestoppt.borrow(), "liste": [] });
        };
        let stopp = num(v, "stopp").unwrap_or(0).max(0) as u64;
        let (mut neu, mut halt) = (self.neueste.subscribe(), self.gestoppt.subscribe());
        let _ = tokio::time::timeout(WARTEN, async {
            tokio::select! {
                _ = neu.wait_for(|n| *n > nach) => {}
                _ = halt.wait_for(|n| *n > stopp) => {}
            }
        })
        .await;
        let mut w = self.wartend.lock();
        w.retain(|a| !a.chat || a.zeit.elapsed() < CHAT_FRISCH);
        let liste: Vec<u64> = w.iter().map(|a| a.nr).filter(|n| *n > nach).collect();
        json!({
            "nach": (*self.neueste.borrow()).max(nach), "stopp": *self.gestoppt.borrow(), "liste": liste,
            "lautstaerke": self.einst().lautstaerke,
        })
    }

    /// Ton zu einer Ansage als Base64, `None` = hat sich erledigt
    async fn ton(&self, nr: u64) -> Result<Option<String>> {
        let mut toene = self.toene.lock().await;
        if let Some((_, t)) = toene.iter().find(|(n, _)| *n == nr) {
            return Ok(Some(t.clone()));
        }
        let text = {
            let w = self.wartend.lock();
            w.iter()
                .find(|a| a.nr == nr && (!a.chat || a.zeit.elapsed() < CHAT_FRISCH))
                .map(|a| a.text.clone())
        };
        let Some(text) = text else {
            return Ok(None);
        };
        let e = self.einst();
        let ton = B64.encode(
            self.sprecher
                .sprechen(Self::stimme(&e), &text, e.tempo)
                .await?,
        );
        toene.push_back((nr, ton.clone()));
        if toene.len() > 3 {
            toene.pop_front();
        }
        Ok(Some(ton))
    }

    fn einstellen(&self, v: &Value) -> Result<Value> {
        let alt = self.einst();
        let mut alle = serde_json::to_value(&alt)?;
        if let (Some(a), Some(neu)) = (alle.as_object_mut(), v.as_object()) {
            for (k, x) in neu {
                if a.contains_key(k) {
                    a.insert(k.clone(), x.clone());
                }
            }
        }
        let mut e: Einst =
            serde_json::from_value(alle).map_err(|_| anyhow!("Ungültige Einstellungen"))?;
        let s = stimme::stimme(&e.stimme).ok_or_else(|| anyhow!("Unbekannte Stimme"))?;
        if e.modus != Modus::Aus && !self.sprecher.installiert(s) {
            bail!("Diese Stimme ist noch nicht installiert");
        }
        e.arten.retain(|a| ARTEN.contains(&a.as_str()));
        e.tempo = e.tempo.clamp(0.5, 2.0);
        e.lautstaerke = e.lautstaerke.clamp(0, 100);
        e.hoechstens = e.hoechstens.clamp(20, 500);
        for n in &mut e.auslassen {
            *n = n.trim().trim_start_matches('@').to_lowercase();
        }
        e.auslassen.retain(|n| !n.is_empty());
        e.auslassen.truncate(500);
        self.core.store.set_setting(SETTINGS_KEY, &e)?;
        if e.modus != alt.modus {
            // Was nach der alten Auswahl noch wartet, will jetzt niemand mehr hören
            self.stoppen();
        }
        Ok(json!(e))
    }

    fn stand(&self) -> Value {
        let (hoerer, obs) = self.hoerer();
        json!({
            "einst": self.einst(), "arten": ARTEN, "moeglich": Sprecher::moeglich(), "hoerer": hoerer, "obs": obs,
            "laedt": stimme::laedt().map(|(id, prozent)| json!({ "stimme": id, "prozent": prozent })),
            "stimmen": STIMMEN.iter().map(|s| json!({
                "id": s.id, "name": s.name, "installiert": self.sprecher.installiert(s),
                "mb": self.sprecher.fehlende_bytes(s).div_ceil(1_000_000),
            })).collect::<Vec<_>>(),
        })
    }

    /// `wechseln` springt zwischen Chat und Ereignissen hin und her
    fn schalten(&self, wert: &str) -> Result<Value> {
        let modus = match wert {
            "wechseln" if self.einst().modus == Modus::Chat => "ereignisse",
            "wechseln" => "chat",
            "aus" | "chat" | "ereignisse" => wert,
            _ => bail!("Unbekannte Aktion „{wert}“ für „vorlesen“"),
        };
        self.einstellen(&json!({ "modus": modus }))
    }
}

fn gewaehlt(v: &Value) -> Result<&'static Stimme> {
    stimme::stimme(&p(v, "stimme")).ok_or_else(|| anyhow!("Unbekannte Stimme"))
}

pub fn start(core: &CoreRef) {
    let m = Arc::new(Vorlesen {
        core: core.clone(),
        sprecher: Sprecher::neu(core),
        wartend: Mutex::default(),
        neueste: watch::channel(0).0,
        gestoppt: watch::channel(0).0,
        toene: Default::default(),
        hoerer: Mutex::default(),
    });
    let me = m.clone();
    let mut rx = core.bus.subscribe();
    core.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if let Some((chat, text)) = me.text_zu(&ev) {
                        me.ansagen(chat, text);
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });

    op!(
        core,
        m,
        "vorlesen.stand",
        "Vorlesen: Einstellungen, Stimmen und ob gerade jemand zuhört.",
        |m, _v| Ok(m.stand())
    );
    op!(
        core,
        m,
        "vorlesen.einstellen",
        "Vorlesen einstellen, nur genannte Felder ändern sich. {modus?: aus|chat|ereignisse, arten?, stimme?, tempo?, lautstaerke?, namen?, hoechstens?, auslassen?}",
        |m, v| m.einstellen(&v)
    );
    op!(
        core,
        m,
        "vorlesen.schalten",
        "Vorlesen umschalten. {modus: aus|chat|ereignisse|wechseln}",
        |m, v| m.schalten(&p(&v, "modus"))
    );
    op!(
        core,
        m,
        "vorlesen.stopp",
        "Laufende Ansage abbrechen und die wartenden verwerfen.",
        |m, _v| {
            m.stoppen();
            Ok(Value::Null)
        }
    );
    op!(
        core,
        m,
        "vorlesen.sagen",
        "Einen eigenen Text vorlesen, auch wenn das Vorlesen aus ist. {text}",
        |m, v| {
            let e = m.einst();
            if !m.sprecher.installiert(Vorlesen::stimme(&e)) {
                bail!("Diese Stimme ist noch nicht installiert");
            }
            let text = sprechbar(&p(&v, "text"), &Value::Null, 500);
            if text.is_empty() {
                bail!("Kein Text zum Vorlesen");
            }
            m.ansagen(false, text);
            Ok(json!({ "hoerer": m.hoerer().0 }))
        }
    );
    op!(
        core,
        m,
        "vorlesen.hoerprobe",
        "Text sprechen und den Ton zurückgeben, ohne ihn irgendwo abzuspielen. {text, stimme, tempo?}. Ergebnis: {wav (Base64)}",
        |m, v| {
            let text = sprechbar(&p(&v, "text"), &Value::Null, 500);
            let tempo = v["tempo"].as_f64().unwrap_or(1.0).clamp(0.5, 2.0);
            let ton = m.sprecher.sprechen(gewaehlt(&v)?, &text, tempo).await?;
            Ok(json!({ "wav": B64.encode(ton) }))
        }
    );
    op!(
        core,
        m,
        "vorlesen.installieren",
        "Stimme herunterladen, beim ersten Mal auch das Sprachprogramm. {stimme}",
        |m, v| {
            m.sprecher
                .installieren(&m.core, gewaehlt(&v)?)
                .await
                .map_err(|e| anyhow!("{e:#}"))?;
            Ok(Value::Null)
        }
    );
    // Die folgenden ruft nur die Seite vorlesen.html auf (sb-api/src/overlays.rs)
    op!(
        core,
        m,
        "vorlesen.naechste",
        "Intern: Nummern neuer Ansagen.",
        |m, v| Ok(m.naechste(&v).await)
    );
    op!(
        core,
        m,
        "vorlesen.ton",
        "Intern: Ton zu einer Ansage.",
        |m, v| Ok(json!(
            m.ton(num(&v, "nr").unwrap_or(0).max(0) as u64).await?
        ))
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Args, Config, Core, Store, args};

    fn s(t: &str) -> String {
        sprechbar(t, &Value::Null, 200)
    }

    #[test]
    fn nachricht_saeubern() {
        assert_eq!(
            s("Schau mal https://a.de/x?y=1 😂😂 an"),
            "Schau mal Link an"
        );
        assert_eq!(s("neeeeeeein!!!!!! 10000 Leute"), "neeein! 10000 Leute");
        assert_eq!(s("KEKW kekw KEKW WAHNSINN lol"), "KEKW wahnsinn lol");
        assert_eq!(s("😂 !? <3"), "!? 3");
        assert_eq!(s("😂 ♥ ..."), "");
        assert_eq!(s("Coole_Socke *hust*"), "Coole Socke hust");
        assert_eq!(sprechbar("eins zwei drei", &Value::Null, 9), "eins zwei");
        assert_eq!(sprechbar("abcdefgh", &Value::Null, 3), "abc");
        let f =
            json!([{ "type": "emote", "text": "Kappa" }, { "type": "text", "text": " hallo " }]);
        assert_eq!(sprechbar("Kappa hallo", &f, 200), "hallo");
    }

    fn satz_zu(quelle: &str, art: &str, a: Args, deutsch: bool) -> String {
        satz(&eintrag(&Event::new(quelle, art, a)).unwrap(), deutsch, 200).unwrap()
    }

    #[test]
    fn saetze() {
        let spende = || args! { "user" => "Dora", "amount" => 5.5, "currency" => "eur", "message" => "Weiter so 😂" };
        for (quelle, art, a, soll) in [
            (
                "Twitch",
                "Follow",
                args! { "user" => "Anna_B" },
                "Anna B folgt dir jetzt.",
            ),
            (
                "Twitch",
                "ReSub",
                args! { "user" => "Anna", "cumulative" => 12, "message" => "Hi" },
                "Anna ist seit 12 Monaten dabei. Hi",
            ),
            (
                "Twitch",
                "GiftBomb",
                args! { "user" => "", "anonymous" => true, "gifts" => 5 },
                "Jemand verschenkt 5 Abos.",
            ),
            (
                "Kofi",
                "Donation",
                spende(),
                "Dora spendet 5,50 Euro. Weiter so",
            ),
            (
                "Twitch",
                "RewardRedemption",
                args! { "user" => "Cem", "rewardName" => "Trinken", "rawInput" => "Prost" },
                "Cem löst ein: Trinken. Prost",
            ),
        ] {
            assert_eq!(satz_zu(quelle, art, a, true), soll);
        }
        assert_eq!(
            satz_zu("Kofi", "Donation", spende(), false),
            "Dora donated 5.50 euros. Weiter so"
        );
    }

    #[cfg(unix)]
    fn aufbau() -> (CoreRef, std::path::PathBuf) {
        let mut c = Config::from_env();
        let o = std::env::temp_dir().join(format!("vorlesen-{}", uuid::Uuid::new_v4()));
        c.data_dir = o.clone();
        let core = Core::new(c, Store::in_memory().unwrap());
        crate::stimme::tests::attrappe(&core);
        start(&core);
        (core, o)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn umschalten_und_abholen() {
        let (core, o) = aufbau();
        let op = |n: &'static str, v: Value| {
            let core = core.clone();
            async move { core.call_op(n, v).await.unwrap() }
        };
        let schreibt = |text: &str, mehr: Args| {
            let mut a = args! { "user" => "Anna", "userName" => "anna", "message" => text };
            a.extend(mehr);
            core.bus.publish(Event::new("Twitch", "ChatMessage", a));
        };
        let folgt = || {
            core.bus.publish(Event::new(
                "Twitch",
                "Follow",
                args! { "user" => "Ben", "userName" => "ben" },
            ))
        };
        let anfang = op("vorlesen.naechste", json!({ "hoerer": "a", "obs": "1" })).await;
        let mut nach = anfang["nach"].clone();
        // alles, was seit dem letzten Mal vorgelesen würde
        let mut neues = async || {
            // der Empfänger braucht einen Moment
            tokio::time::sleep(Duration::from_millis(50)).await;
            let v = json!({ "hoerer": "a", "obs": "1", "nach": nach, "stopp": i64::MAX });
            op("vorlesen.sagen", json!({ "text": "Ende" })).await;
            let r = op("vorlesen.naechste", v).await;
            nach = r["nach"].clone();
            let mut l = Vec::new();
            for nr in r["liste"].as_array().unwrap() {
                let t = op("vorlesen.ton", json!({ "nr": nr })).await;
                let t = B64.decode(t.as_str().unwrap()).unwrap();
                l.push(String::from_utf8(t).unwrap().replacen("RIFF", "", 1));
            }
            assert_eq!(l.pop().unwrap(), "Ende");
            l
        };
        // aus: nichts
        schreibt("Hallo", args! {});
        folgt();
        assert!(neues().await.is_empty());

        op("vorlesen.schalten", json!({ "modus": "ereignisse" })).await;
        schreibt("Hallo", args! {});
        folgt();
        assert_eq!(neues().await, ["Ben folgt dir jetzt."]);

        let e = op("vorlesen.schalten", json!({ "modus": "wechseln" })).await;
        assert_eq!(e["modus"], "chat");
        schreibt("Hallo", args! {});
        schreibt("!so ben", args! {});
        schreibt("Cheer100 toll", args! { "bits" => 100 });
        schreibt("Prost", args! { "rewardId" => "r1" });
        schreibt("fremd", args! { "isFromSharedChatGuest" => true });
        schreibt("bot", args! { "userName" => "nightbot" });
        folgt();
        assert_eq!(neues().await, ["Anna sagt: Hallo", "Ben folgt dir jetzt."]);

        op(
            "vorlesen.einstellen",
            json!({ "arten": ["sub", "quatsch"], "namen": false, "auslassen": ["@Anna "], "tempo": 9 }),
        )
        .await;
        let st = op("vorlesen.stand", json!({})).await;
        assert_eq!(st["einst"]["arten"], json!(["sub"]));
        assert_eq!(st["einst"]["tempo"], 2.0);
        assert_eq!((&st["hoerer"], &st["obs"]), (&json!(1), &json!(true)));
        schreibt("Hallo", args! {});
        schreibt(
            "Hi",
            args! { "user" => "Cem", "userName" => "cem", "bits" => 5 },
        );
        folgt();
        assert_eq!(neues().await, ["Hi"]);

        // Stopp verwirft, was wartet, und weckt die Seite
        op("vorlesen.sagen", json!({ "text": "weg" })).await;
        op("vorlesen.stopp", json!({})).await;
        let v = json!({ "hoerer": "a", "nach": i64::MAX, "stopp": 0 });
        let r = op("vorlesen.naechste", v).await;
        assert!(r["stopp"].as_u64().unwrap() > 0 && r["liste"] == json!([]));
        assert_eq!(
            op("vorlesen.ton", json!({ "nr": r["stopp"] })).await,
            Value::Null
        );
        std::fs::remove_dir_all(o).unwrap();
    }
}
