//! Offline-Tools: was der Bot im Chat tut, solange kein Stream läuft. Im Stream machen sie Pause.
//!
//! Jedes Tool lässt sich einzeln installieren und entfernen. Der Info-Bot beantwortet Fragen und
//! begrüßt Zuschauer im Offline-Chat. Dazu kommen die Spiele-Module, siehe [`sb_core::offline`].

use crate::{Community, fill};
use anyhow::{Result, anyhow, bail};
use chrono::{DateTime, Datelike, Local, Timelike, Utc};
use sb_core::offline::Modul;
use sb_core::util::{p, value_to_text};
use sb_core::{CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SETTINGS_KEY: &str = "offline";
const INFOBOT: &str = "infobot";
/// Befehl eines Spiele-Moduls, der den Namen des Zuschauers merkt
const NAME_MERKEN: &str = "ich";
const AUFRAEUMEN: &str = "aufraeumen";
/// Lehnt Twitch das Leeren ab, erst nach dieser Pause wieder versuchen
const LEEREN_PAUSE: Duration = Duration::from_secs(600);
/// Ein verpasstes Ende (OBS abgestürzt, Webhook verloren) soll nicht ewig als Stream gelten
const LIVE_HOECHSTENS: Duration = Duration::from_secs(24 * 3600);
/// Nicht mehrere Zuschauer auf einmal begrüßen, z. B. nach einem Raid
const GRUSS_ABSTAND: i64 = 20;
const PLAN_ALTER: Duration = Duration::from_secs(60);
/// Twitch nimmt höchstens 500 Zeichen
const MAX_ZEICHEN: usize = 480;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Daten {
    /// `None` = nicht installiert
    infobot: Option<Infobot>,
    aufraeumen: Option<Aufraeumen>,
    /// installierte Spiele-Module nach ID
    module: BTreeMap<String, Spiel>,
}

/// Leert den Twitch-Chat, wenn eine Weile niemand geschrieben hat.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Aufraeumen {
    an: bool,
    minuten: i64,
}

impl Default for Aufraeumen {
    fn default() -> Self {
        Aufraeumen {
            an: true,
            minuten: 30,
        }
    }
}

/// Wie ein Zuschauer in einem Spiel heißt. Schlüssel ist `plattform:ID`, die bleibt auch dann,
/// wenn er sich auf der Plattform umbenennt.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Spielname {
    login: String,
    zuschauer: String,
    name: String,
}
type Spielnamen = BTreeMap<String, Spielname>;

fn namen_key(modul: &str) -> String {
    format!("offline.namen.{modul}")
}

struct Zuschauer {
    plattform: String,
    id: String,
    login: String,
    name: String,
}

impl Zuschauer {
    fn schluessel(&self) -> String {
        let id = if self.id.is_empty() {
            &self.login
        } else {
            &self.id
        };
        format!("{}:{id}", self.plattform)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Infobot {
    an: bool,
    /// Sekunden, bis dieselbe Frage wieder beantwortet wird
    abstand: i64,
    eintraege: Vec<Eintrag>,
    /// `{naechster}`, wenn im Twitch-Zeitplan nichts steht
    ohne_plan: String,
    gruss: bool,
    gruss_text: String,
    /// Stunden, bis derselbe Zuschauer wieder begrüßt wird
    gruss_stunden: i64,
    /// Minuten nach Streamende, in denen noch niemand begrüßt wird
    gruss_nach: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Eintrag {
    an: bool,
    /// Befehle (`!discord`) oder Wortfolgen (`wann streamst du`), mit Komma getrennt
    frage: String,
    antwort: String,
}

impl Default for Eintrag {
    fn default() -> Self {
        Eintrag {
            an: true,
            frage: String::new(),
            antwort: String::new(),
        }
    }
}

impl Infobot {
    fn aktive(&self) -> impl Iterator<Item = &Eintrag> {
        self.eintraege.iter().filter(|e| e.an)
    }
}

impl Default for Infobot {
    fn default() -> Self {
        let e = |frage: &str, antwort: &str| Eintrag {
            an: true,
            frage: frage.into(),
            antwort: antwort.into(),
        };
        Infobot {
            an: true,
            abstand: 15,
            eintraege: vec![
                e(
                    "!stream, wann streamst du, wann kommt der nächste stream",
                    "@{user} {naechster}",
                ),
                e("!info", "@{user} Das kannst du mich fragen: {befehle}"),
            ],
            ohne_plan: "Wann der nächste Stream kommt, steht noch nicht fest.".into(),
            gruss: false,
            gruss_text: "Hallo {user}! Gerade läuft kein Stream. {naechster}".into(),
            gruss_stunden: 24,
            gruss_nach: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Spiel {
    an: bool,
    /// Sekunden, bis derselbe Zuschauer denselben Befehl wieder benutzen kann
    abstand: i64,
    /// Befehl → Wort im Chat, leer = aus; fehlt er, gilt die Vorgabe des Moduls
    befehle: BTreeMap<String, String>,
    /// abgewählte Befehle
    aus: Vec<String>,
    felder: BTreeMap<String, String>,
}

impl Default for Spiel {
    fn default() -> Self {
        Spiel {
            an: true,
            abstand: 5,
            befehle: BTreeMap::new(),
            aus: Vec::new(),
            felder: BTreeMap::new(),
        }
    }
}

impl Spiel {
    fn wort<'a>(&'a self, b: &'a sb_core::offline::Befehl) -> &'a str {
        self.befehle.get(b.id).map_or(b.vorgabe, |w| w.trim())
    }

    /// Alle angewählten Befehle mit ihrem Wort im Chat
    fn aktive<'a>(
        &'a self,
        m: &'static Modul,
    ) -> impl Iterator<Item = (&'static sb_core::offline::Befehl, &'a str)> {
        m.befehle
            .iter()
            .filter(|b| !self.aus.iter().any(|a| a == b.id))
            .map(|b| (b, self.wort(b)))
            .filter(|(_, w)| !w.is_empty())
    }
}

/// Läuft gerade ein Stream? Gezählt werden alle Plattformen, OBS und der Multistream.
#[derive(Default)]
pub(crate) struct Stand {
    twitch: Option<bool>,
    andere: HashMap<&'static str, Instant>,
    ende: Option<Instant>,
    begruesst: HashMap<String, Instant>,
    plan: Option<(Instant, Option<Termin>)>,
    /// letzte Nachricht im Twitch-Chat, `None` = seit dem Leeren (oder Serverstart) keine
    geschrieben: Option<Instant>,
    /// Leeren zuletzt fehlgeschlagen
    leeren_fehler: Option<(Instant, String)>,
}

#[derive(Clone)]
struct Termin {
    start: DateTime<Utc>,
    titel: String,
}

impl Stand {
    pub(crate) fn ereignis(&mut self, ev: &Event) {
        if ev.args.get("isTest") == Some(&json!(true)) {
            return;
        }
        let (wo, an) = match (ev.source.as_str(), ev.kind.as_str()) {
            ("Twitch", "ChatMessage") => {
                self.geschrieben = Some(Instant::now());
                return;
            }
            ("Twitch", "StreamOnline") => return self.twitch(true),
            ("Twitch", "StreamOffline") => return self.twitch(false),
            ("Kick", "StreamOnline") => ("kick", true),
            ("Kick", "StreamOffline") => ("kick", false),
            ("Multistream", "Started") => ("multistream", true),
            ("Multistream", "Stopped") => ("multistream", false),
            ("Obs", "StreamingStarted") => ("obs", true),
            ("Obs", "StreamingStopped" | "Disconnected") => ("obs", false),
            _ => return,
        };
        if an {
            self.andere.insert(wo, Instant::now());
        } else if self.andere.remove(wo).is_some() {
            self.ende = Some(Instant::now());
        }
    }

    pub(crate) fn twitch(&mut self, live: bool) {
        if self.twitch == Some(true) && !live {
            self.ende = Some(Instant::now());
        }
        self.twitch = Some(live);
    }

    pub(crate) fn bekannt(&self) -> bool {
        self.twitch.is_some()
    }

    /// `None` = unbekannt, weil Twitch (noch) nichts gesagt hat
    fn live(&self) -> Option<bool> {
        if self.andere.values().any(|t| t.elapsed() < LIVE_HOECHSTENS) {
            return Some(true);
        }
        self.twitch
    }

    fn ruhe_nach_ende(&self, minuten: i64) -> bool {
        let d = Duration::from_secs(minuten.max(0) as u64 * 60);
        self.ende.is_some_and(|t| t.elapsed() < d)
    }

    /// Hat seit so vielen Minuten niemand geschrieben? Die Zeit zählt frühestens ab Streamende.
    fn leeren_faellig(&self, minuten: i64, jetzt: Instant) -> bool {
        let d = Duration::from_secs(minuten.max(1) as u64 * 60);
        let her = |t: Instant| jetzt.saturating_duration_since(t);
        self.live() == Some(false)
            && self.geschrieben.is_some_and(|t| her(t) >= d)
            && self.ende.is_none_or(|t| her(t) >= d)
            && self
                .leeren_fehler
                .as_ref()
                .is_none_or(|(t, _)| her(*t) >= LEEREN_PAUSE)
    }

    /// `true`, wenn der Zuschauer jetzt begrüßt werden soll (und merkt ihn sich).
    fn gruss_faellig(&mut self, wer: String, stunden: i64) -> bool {
        let d = Duration::from_secs(stunden.max(1) as u64 * 3600);
        if self.begruesst.len() > 1000 {
            self.begruesst.retain(|_, t| t.elapsed() < d);
        }
        if self.begruesst.get(&wer).is_some_and(|t| t.elapsed() < d) {
            return false;
        }
        self.begruesst.insert(wer, Instant::now());
        true
    }
}

/// Kleinbuchstaben, Satzzeichen weg, Wörter mit je einem Leerzeichen
fn worte(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Befehle vergleichen das erste Wort, alles andere darf irgendwo in der Nachricht stehen.
fn passt(frage: &str, text: &str) -> bool {
    let erstes = text.split_whitespace().next().unwrap_or("").to_lowercase();
    let gesagt = format!(" {} ", worte(text));
    frage
        .split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .any(|f| {
            if f.starts_with('!') {
                return f.to_lowercase() == erstes;
            }
            let f = worte(f);
            !f.is_empty() && gesagt.contains(&format!(" {f} "))
        })
}

fn termin_text(t: &Termin) -> String {
    const TAGE: [&str; 7] = [
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
        "Sonntag",
    ];
    let z = t.start.with_timezone(&Local);
    let tage = (z.date_naive() - Local::now().date_naive()).num_days();
    let wochentag = TAGE[z.weekday().num_days_from_monday() as usize];
    let wann = match tage {
        0 => "heute".to_string(),
        1 => "morgen".to_string(),
        2..=6 => format!("am {wochentag}"),
        _ => format!("am {wochentag}, {:02}.{:02}.,", z.day(), z.month()),
    };
    let titel = if t.titel.is_empty() {
        String::new()
    } else {
        format!(": {}", t.titel)
    };
    format!(
        "Der nächste Stream ist {wann} um {:02}:{:02} Uhr{titel}",
        z.hour(),
        z.minute()
    )
}

/// Nächster Termin aus der Antwort von `/schedule`, ohne abgesagte und ohne Urlaub.
fn naechster_termin(v: &Value, jetzt: DateTime<Utc>) -> Option<Termin> {
    let zeit = |v: &Value| Some(DateTime::parse_from_rfc3339(v.as_str()?).ok()?.to_utc());
    let d = &v["data"];
    let urlaub = zeit(&d["vacation"]["start_time"]).zip(zeit(&d["vacation"]["end_time"]));
    d["segments"]
        .as_array()?
        .iter()
        .filter(|s| s["canceled_until"].is_null())
        .filter_map(|s| {
            Some(Termin {
                start: zeit(&s["start_time"])?,
                titel: p(s, "title"),
            })
        })
        .filter(|t| t.start > jetzt && urlaub.is_none_or(|(a, b)| t.start < a || t.start > b))
        .min_by_key(|t| t.start)
}

impl Community {
    fn offline_daten(&self) -> Daten {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    async fn naechster_stream(&self) -> Option<Termin> {
        if let Some((t, x)) = &self.state.lock().offline.plan
            && t.elapsed() < PLAN_ALTER
        {
            return x.clone();
        }
        let id = self.broadcaster_id().await?;
        // ohne Zeitplan antwortet Twitch mit 404
        let r = self
            .helix("/schedule", json!({ "broadcaster_id": id, "first": 10 }))
            .await
            .unwrap_or_default();
        let t = naechster_termin(&r, Utc::now());
        self.state.lock().offline.plan = Some((Instant::now(), t.clone()));
        t
    }

    /// Platzhalter in einer Antwort des Info-Bots füllen.
    async fn info_text(&self, d: &Daten, vorlage: &str, user: &str) -> String {
        let hat = |k: &str| vorlage.contains(k);
        let info = d.infobot.clone().unwrap_or_default();
        let mut vars = Vec::new();
        if hat("{naechster}") {
            let termin = self.naechster_stream().await;
            vars.push((
                "naechster",
                termin.map_or_else(|| info.ohne_plan.clone(), |t| termin_text(&t)),
            ));
        }
        if hat("{titel}") || hat("{spiel}") {
            let mut k = Value::Null;
            if let Some(id) = self.broadcaster_id().await {
                k = self
                    .helix("/channels", json!({ "broadcaster_id": id }))
                    .await
                    .unwrap_or_default();
            }
            vars.push(("titel", p(&k["data"][0], "title")));
            vars.push(("spiel", p(&k["data"][0], "game_name")));
        }
        if hat("{befehle}") {
            vars.push(("befehle", self.befehlsliste(d)));
        }
        vars.push(("kanal", self.broadcaster_name()));
        // zuletzt, damit niemand über seinen Namen Platzhalter einschleust
        vars.push(("user", user.to_string()));
        fill(vorlage, &vars)
    }

    /// Erster Befehl jedes Eintrags und die Befehle der eingeschalteten Spiele-Module
    fn befehlsliste(&self, d: &Daten) -> String {
        let mut l: Vec<String> = Vec::new();
        for e in d.infobot.iter().flat_map(|i| i.aktive()) {
            l.extend(
                e.frage
                    .split(',')
                    .map(str::trim)
                    .find(|f| f.starts_with('!'))
                    .map(String::from),
            );
        }
        for m in self.core.offline_module() {
            let Some(s) = d.module.get(m.id).filter(|s| s.an) else {
                continue;
            };
            l.extend(s.aktive(m).map(|(_, w)| w.to_string()));
        }
        l.join(" ")
    }

    fn spielnamen(&self, modul: &str) -> Spielnamen {
        self.core
            .store
            .setting(&namen_key(modul))
            .unwrap_or_default()
    }

    /// Einen Namen merken oder vergessen (`None`).
    fn spielname_setzen(&self, modul: &str, schluessel: &str, x: Option<Spielname>) -> Result<()> {
        // hält Lesen, Ändern und Schreiben zusammen, wenn mehrere gleichzeitig schreiben
        let st = self.state.lock();
        let mut l = self.spielnamen(modul);
        match x {
            Some(x) => l.insert(schluessel.to_string(), x),
            None => l.remove(schluessel),
        };
        self.core.store.set_setting(&namen_key(modul), &l)?;
        drop(st);
        self.spielnamen_melden();
        Ok(())
    }

    /// Programme, die die Namen benutzen, sollen sie neu holen.
    fn spielnamen_melden(&self) {
        self.core
            .bus
            .publish(Event::new("Offline", "Spielnamen", Default::default()));
    }

    /// Gemerkte Namen für andere Programme. Die kennen nur den Twitch-Login.
    fn spielnamen_liste(&self, m: &'static Modul) -> Value {
        let d = self.offline_daten();
        let s = d.module.get(m.id);
        let befehl = s.and_then(|s| s.aktive(m).find(|(b, _)| b.id == NAME_MERKEN));
        let namen: Vec<Value> = self
            .spielnamen(m.id)
            .into_iter()
            .filter(|(k, _)| k.starts_with("twitch:"))
            .map(|(_, x)| json!({ "login": x.login, "name": x.name }))
            .collect();
        json!({ "an": s.is_some_and(|s| s.an), "befehl": befehl.map(|(_, w)| w), "namen": namen })
    }

    /// Das Giveaway-Tool läuft im Stream und braucht dort die Namen der Teilnehmer.
    fn giveaway_verbunden(&self) -> bool {
        let st = self.core.status();
        st.get("tools")
            .is_some_and(|t| !t["giveaway_tool"].is_null())
    }

    /// Antwort eines Spiele-Moduls. Fehler landen als Text im Chat, damit niemand ins Leere fragt.
    /// Ohne Zuschauer (Ausprobieren) wird nichts gemerkt.
    async fn spiel_antwort(
        &self,
        m: &Modul,
        s: &Spiel,
        befehl: &str,
        text: &str,
        wer: Option<&Zuschauer>,
    ) -> String {
        let eingabe = text
            .trim()
            .split_once(char::is_whitespace)
            .map_or("", |x| x.1.trim());
        let von = eingabe.strip_prefix('@').unwrap_or("").to_lowercase();
        let gemerkt = wer.and_then(|w| {
            let l = self.spielnamen(m.id);
            if von.is_empty() {
                l.get(&w.schluessel()).map(|x| x.name.clone())
            } else {
                let vorn = format!("{}:", w.plattform);
                l.iter()
                    .find(|(k, x)| k.starts_with(&vorn) && x.login == von)
                    .map(|(_, x)| x.name.clone())
            }
        });
        let r = self
            .core
            .call_op(
                &format!("{}.chat", m.id),
                json!({ "befehl": befehl, "eingabe": eingabe, "felder": s.felder,
                    "gemerkt": gemerkt, "von": von }),
            )
            .await;
        match r {
            Ok(v) if v.is_object() => {
                if let (Some(w), Some(name)) = (wer, v.get("merken")) {
                    let x = name.as_str().map(|n| Spielname {
                        login: w.login.clone(),
                        zuschauer: w.name.clone(),
                        name: n.to_string(),
                    });
                    if let Err(e) = self.spielname_setzen(m.id, &w.schluessel(), x) {
                        tracing::warn!("Spielname speichern: {e:#}");
                        return "Das konnte ich gerade nicht speichern.".into();
                    }
                }
                p(&v, "text")
            }
            Ok(v) => value_to_text(&v),
            Err(e) => {
                tracing::warn!("{} im Chat ({text}): {e:#}", m.name);
                e.to_string()
            }
        }
    }

    /// Nachricht aus dem Chat: im Hintergrund beantworten, Abfragen dürfen dauern.
    pub(crate) fn offline_chat(self: &Arc<Self>, ev: &Event, login: &str, display: &str) {
        let d = self.offline_daten();
        if d.infobot.is_none() && d.module.is_empty() {
            return;
        }
        let konto = |rolle: &str| {
            self.core
                .status()
                .get("twitch")
                .map(|t| p(&t[rolle], "login").to_lowercase())
                .filter(|l| !l.is_empty())
        };
        let twitch = ev.source == "Twitch";
        let kanal = ev.args.get("isBroadcaster") == Some(&json!(true))
            || twitch && konto("broadcaster").as_deref() == Some(login);
        // Der eigene Bot soll sich nicht selbst antworten
        if twitch && !kanal && konto("bot").as_deref() == Some(login)
            || sb_core::doppelt::BOTS.contains(&login)
        {
            return;
        }
        let text = ev
            .args
            .get("message")
            .map(value_to_text)
            .unwrap_or_default();
        let wer = Zuschauer {
            plattform: ev.source.to_lowercase(),
            id: ev.args.get("userId").map(value_to_text).unwrap_or_default(),
            login: login.to_string(),
            name: display.to_string(),
        };
        let me = self.clone();
        self.core.spawn_task(async move {
            me.offline_antworten(&d, &text, &wer, kanal).await;
        });
    }

    async fn offline_antworten(&self, d: &Daten, text: &str, wer: &Zuschauer, kanal: bool) {
        let (plattform, display) = (wer.plattform.as_str(), wer.name.as_str());
        let live = self.state.lock().offline.live();
        let im_stream = live == Some(true);
        if im_stream && !self.giveaway_verbunden() {
            return;
        }
        let befehl = text.trim_start().starts_with('!');
        for m in self.core.offline_module() {
            let Some(s) = d.module.get(m.id) else {
                continue;
            };
            if !s.an {
                continue;
            }
            let Some((b, _)) = s.aktive(m).find(|(_, w)| passt_befehl(w, text)) else {
                continue;
            };
            if im_stream && b.id != NAME_MERKEN {
                return;
            }
            let sperre = format!("offline:{}:{}:{}", m.id, b.id, wer.schluessel());
            if self.cooldown_ok(&sperre, s.abstand) {
                let a = self.spiel_antwort(m, s, b.id, text, Some(wer)).await;
                let a = kurz(&format!("@{display} {a}"));
                self.say_von(m.name, plattform, &a).await;
            }
            return;
        }
        if im_stream {
            return;
        }
        let Some(i) = d.infobot.as_ref().filter(|i| i.an) else {
            return;
        };
        // Ohne eigenes Bot-Konto schreibt der Server als Kanal: dort zählen nur Befehle,
        // sonst könnte er sich selbst antworten
        if (befehl || !kanal)
            && let Some(e) = i.aktive().find(|e| passt(&e.frage, text))
        {
            if self.cooldown_ok(&format!("offline:info:{}", e.frage), i.abstand) {
                let a = kurz(&self.info_text(d, &e.antwort, display).await);
                self.say_von("Info-Bot", plattform, &a).await;
            }
            return;
        }
        if i.gruss && live == Some(false) && !befehl && !kanal {
            let jetzt = {
                let mut st = self.state.lock();
                !st.offline.ruhe_nach_ende(i.gruss_nach)
                    && st.offline.gruss_faellig(wer.schluessel(), i.gruss_stunden)
            };
            if jetzt && self.cooldown_ok("offline:gruss", GRUSS_ABSTAND) {
                let a = kurz(&self.info_text(d, &i.gruss_text, display).await);
                self.say_von("Info-Bot", plattform, &a).await;
            }
        }
    }

    /// Jede Minute: Chat leeren, wenn es so weit ist. Nur Twitch kann das.
    pub(crate) async fn chat_aufraeumen(&self, jetzt: Instant) {
        let Some(a) = self.offline_daten().aufraeumen.filter(|a| a.an) else {
            return;
        };
        let vorher = {
            let st = self.state.lock();
            if !st.offline.leeren_faellig(a.minuten, jetzt) {
                return;
            }
            st.offline.geschrieben
        };
        let r = self.core.call_op("twitch.clearChat", json!({})).await;
        let mut st = self.state.lock();
        match r {
            Ok(_) => {
                st.offline.leeren_fehler = None;
                // inzwischen Geschriebenes zählt für das nächste Mal
                if st.offline.geschrieben == vorher {
                    st.offline.geschrieben = None;
                }
                tracing::info!("Offline-Tools: Twitch-Chat geleert");
            }
            Err(e) => {
                tracing::warn!("Offline-Tools: Chat leeren: {e:#}");
                st.offline.leeren_fehler = Some((jetzt, e.to_string()));
            }
        }
    }

    /// Was würde der Bot antworten? Ohne Chat, Abklingzeit und Schalter.
    async fn offline_probe(&self, text: &str) -> Value {
        let d = self.offline_daten();
        for m in self.core.offline_module() {
            if let Some(s) = d.module.get(m.id)
                && let Some((b, _)) = s.aktive(m).find(|(_, w)| passt_befehl(w, text))
            {
                let a = self.spiel_antwort(m, s, b.id, text, None).await;
                return json!({ "tool": m.id, "antwort": kurz(&format!("@TestUser {a}")) });
            }
        }
        let mut e = d.infobot.iter().flat_map(|i| i.aktive());
        match e.find(|e| passt(&e.frage, text)) {
            Some(e) => {
                let a = self.info_text(&d, &e.antwort, "TestUser").await;
                json!({ "tool": INFOBOT, "antwort": kurz(&a) })
            }
            None => json!({ "tool": null, "antwort": null }),
        }
    }

    fn offline_aendern(&self, f: impl FnOnce(&mut Daten) -> Result<()>) -> Result<Value> {
        let mut d = self.offline_daten();
        f(&mut d)?;
        self.core.store.set_setting(SETTINGS_KEY, &d)?;
        self.spielnamen_melden();
        Ok(self.offline_liste())
    }

    fn offline_liste(&self) -> Value {
        let d = self.offline_daten();
        let module: Vec<Value> = self
            .core
            .offline_module()
            .into_iter()
            .map(|m| {
                let mut v = json!(m);
                v["einst"] = json!(d.module.get(m.id).map(|s| {
                    let mut s = s.clone();
                    // Vorgaben dazu, damit die Oberfläche sie nicht kennen muss
                    s.befehle = m
                        .befehle
                        .iter()
                        .map(|b| (b.id.to_string(), s.wort(b).to_string()))
                        .collect();
                    s
                }));
                v["namen"] = json!(self.spielnamen(m.id));
                v
            })
            .collect();
        json!({
            "live": self.state.lock().offline.live(),
            "infobot": d.infobot,
            "aufraeumen": d.aufraeumen,
            "aufraeumenStand": { "error": self.state.lock().offline.leeren_fehler.as_ref().map(|f| &f.1) },
            "module": module,
        })
    }

    fn offline_modul_id(&self, id: &str) -> Result<&'static Modul> {
        self.core
            .offline_module()
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| anyhow!("Unbekanntes Tool {id}"))
    }
}

fn passt_befehl(wort: &str, text: &str) -> bool {
    !wort.is_empty()
        && text
            .split_whitespace()
            .next()
            .is_some_and(|t| t.to_lowercase() == wort.to_lowercase())
}

fn kurz(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() <= MAX_ZEICHEN {
        return s.to_string();
    }
    let mut k: String = s.chars().take(MAX_ZEICHEN - 1).collect();
    k.push('…');
    k
}

/// Befehle im Chat fangen immer mit ! an und haben kein Leerzeichen.
fn als_befehl(w: &str) -> String {
    let w = w.split_whitespace().next().unwrap_or("");
    let w = w.trim_start_matches('!');
    if w.is_empty() {
        String::new()
    } else {
        format!("!{w}")
    }
}

pub(crate) fn start(core: &CoreRef, c: &Arc<Community>) {
    let me = c.clone();
    core.register_op(
        "offline.liste",
        "Offline-Tools mit Einstellungen (null = nicht installiert) und ob gerade ein Stream läuft.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.offline_liste()) }
        },
    );
    let me = c.clone();
    core.register_op(
        "offline.installieren",
        "Ein Offline-Tool installieren. {id: infobot, aufraeumen oder ein Spiele-Modul}",
        move |_, v| {
            let me = me.clone();
            async move {
                let id = p(&v, "id");
                if id != INFOBOT && id != AUFRAEUMEN {
                    me.offline_modul_id(&id)?;
                }
                me.offline_aendern(|d| {
                    if id == INFOBOT {
                        d.infobot.get_or_insert_default();
                    } else if id == AUFRAEUMEN {
                        d.aufraeumen.get_or_insert_default();
                    } else {
                        d.module.entry(id).or_default();
                    }
                    Ok(())
                })
            }
        },
    );
    let me = c.clone();
    core.register_op(
        "offline.entfernen",
        "Ein Offline-Tool samt Einstellungen entfernen. {id}",
        move |_, v| {
            let me = me.clone();
            async move {
                let id = p(&v, "id");
                me.offline_aendern(|d| {
                    if id == INFOBOT {
                        d.infobot = None;
                    } else if id == AUFRAEUMEN {
                        d.aufraeumen = None;
                        me.state.lock().offline.leeren_fehler = None;
                    } else if d.module.remove(&id).is_some() {
                        me.core.store.delete_setting(&namen_key(&id))?;
                    }
                    Ok(())
                })
            }
        },
    );
    let me = c.clone();
    core.register_op(
        "offline.speichern",
        "Einstellungen eines installierten Offline-Tools ändern. {id, einst}. Nicht genannte Felder bleiben.",
        move |_, v| {
            let me = me.clone();
            async move {
                let id = p(&v, "id");
                let neu = v["einst"].as_object().cloned().unwrap_or_default();
                fn misch<T: Serialize + serde::de::DeserializeOwned>(
                    alt: &T,
                    neu: serde_json::Map<String, Value>,
                ) -> Result<T> {
                    let mut a = serde_json::to_value(alt)?;
                    for (k, x) in neu {
                        a[k] = x;
                    }
                    Ok(serde_json::from_value(a)?)
                }
                me.offline_aendern(|d| {
                    if id == INFOBOT {
                        let Some(i) = &mut d.infobot else {
                            bail!("Das Tool ist nicht installiert");
                        };
                        *i = misch(i, neu)?;
                        i.eintraege.retain(|e| {
                            !e.frage.trim().is_empty() && !e.antwort.trim().is_empty()
                        });
                    } else if id == AUFRAEUMEN {
                        let Some(a) = &mut d.aufraeumen else {
                            bail!("Das Tool ist nicht installiert");
                        };
                        *a = misch(a, neu)?;
                        a.minuten = a.minuten.clamp(1, 1440);
                    } else {
                        let Some(s) = d.module.get_mut(&id) else {
                            bail!("Das Tool ist nicht installiert");
                        };
                        *s = misch(s, neu)?;
                        for w in s.befehle.values_mut() {
                            *w = als_befehl(w);
                        }
                        // leeres Feld: wieder das vorgegebene Wort, abgewählt wird mit dem Schalter
                        s.befehle.retain(|_, w| !w.is_empty());
                    }
                    Ok(())
                })
            }
        },
    );
    let me = c.clone();
    core.register_op(
        "offline.vergessen",
        "Den gemerkten Spielnamen eines Zuschauers löschen. {id, schluessel}",
        move |_, v| {
            let me = me.clone();
            async move {
                let m = me.offline_modul_id(&p(&v, "id"))?;
                me.spielname_setzen(m.id, &p(&v, "schluessel"), None)?;
                Ok(me.offline_liste())
            }
        },
    );
    let me = c.clone();
    core.register_op(
        "offline.spielnamen",
        "Gemerkte Spielnamen der Twitch-Zuschauer für andere Programme. {id} → {an, befehl, namen: [{login, name}]}",
        move |_, v| {
            let me = me.clone();
            async move { Ok(me.spielnamen_liste(me.offline_modul_id(&p(&v, "id"))?)) }
        },
    );
    let me = c.clone();
    core.register_op(
        "offline.probe",
        "Was die Offline-Tools auf eine Nachricht antworten würden, ohne in den Chat zu schreiben. {text}",
        move |_, v| {
            let me = me.clone();
            async move { Ok(me.offline_probe(&p(&v, "text")).await) }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::args;

    #[test]
    fn fragen_erkennen() {
        let f = "!stream, wann streamst du";
        assert!(passt(f, "!STREAM bitte"));
        assert!(passt(f, "Hey, wann streamst du?"));
        assert!(!passt(f, "!streamer"));
        assert!(!passt(f, "sag mal !stream"));
        assert!(!passt(f, "irgendwann streamst du"));
        assert!(!passt(" , ", "hallo"));
        assert!(passt_befehl("!Preis", "!preis PLEX"));
        assert!(!passt_befehl("", "!preis"));
        assert_eq!(als_befehl("  preis plex"), "!preis");
        assert_eq!(als_befehl("!"), "");
    }

    #[test]
    fn live_oder_nicht() {
        let mut s = Stand::default();
        let ev = |q: &str, k: &str| Event::new(q, k, args! {});
        assert_eq!(s.live(), None);
        s.twitch(false);
        assert_eq!(s.live(), Some(false));
        assert!(!s.ruhe_nach_ende(30));
        s.ereignis(&ev("Kick", "StreamOnline"));
        assert_eq!(s.live(), Some(true));
        s.ereignis(&ev("Kick", "StreamOffline"));
        assert_eq!(s.live(), Some(false));
        assert!(s.ruhe_nach_ende(30));
        s.ereignis(&Event::new(
            "Twitch",
            "StreamOnline",
            args! { "isTest" => true },
        ));
        assert_eq!(s.live(), Some(false));
        assert!(s.gruss_faellig("twitch:anna".into(), 24));
        assert!(!s.gruss_faellig("twitch:anna".into(), 24));
    }

    #[tokio::test]
    async fn chat_leeren() {
        let core = sb_core::Core::new(
            sb_core::config::Config::from_env(),
            sb_core::store::Store::in_memory().unwrap(),
        );
        let geleert = Arc::new(parking_lot::Mutex::new((0, false)));
        let g = geleert.clone();
        core.register_op("twitch.clearChat", "", move |_, _| {
            let g = g.clone();
            async move {
                let mut g = g.lock();
                g.0 += 1;
                if g.1 {
                    bail!("abgelehnt")
                }
                Ok(Value::Null)
            }
        });
        let c = Community {
            core,
            state: Default::default(),
        };
        let start = Instant::now();
        let nach = |min: u64| start + Duration::from_secs(min * 60 + 5);
        let schreiben = || {
            let ev = Event::new("Twitch", "ChatMessage", args! {});
            c.state.lock().offline.ereignis(&ev);
        };
        schreiben();
        c.state.lock().offline.twitch(false);
        c.chat_aufraeumen(nach(60)).await;
        assert_eq!(geleert.lock().0, 0, "nicht installiert");

        c.offline_aendern(|d| {
            d.aufraeumen = Some(Aufraeumen::default());
            Ok(())
        })
        .unwrap();
        c.chat_aufraeumen(nach(29)).await;
        assert_eq!(geleert.lock().0, 0, "zu früh");
        c.state.lock().offline.twitch(true);
        c.chat_aufraeumen(nach(60)).await;
        assert_eq!(geleert.lock().0, 0, "im Stream");
        c.state.lock().offline.twitch(false);
        c.chat_aufraeumen(nach(31)).await;
        c.chat_aufraeumen(nach(90)).await;
        assert_eq!(geleert.lock().0, 1, "nur einmal, solange niemand schreibt");

        schreiben();
        geleert.lock().1 = true;
        c.chat_aufraeumen(nach(31)).await;
        c.chat_aufraeumen(nach(35)).await;
        assert_eq!(geleert.lock().0, 2, "Pause nach einem Fehler");
        assert_eq!(c.offline_liste()["aufraeumenStand"]["error"], "abgelehnt");
        geleert.lock().1 = false;
        c.chat_aufraeumen(nach(45)).await;
        assert_eq!(geleert.lock().0, 3);
        assert!(c.offline_liste()["aufraeumenStand"]["error"].is_null());
    }

    #[tokio::test]
    async fn spielnamen_fuer_das_giveaway_tool() {
        static M: Modul = Modul {
            id: "spiel",
            name: "Spiel",
            symbol: "",
            description: "",
            notes: &[],
            befehle: &[
                sb_core::offline::Befehl {
                    id: "status",
                    vorgabe: "!status",
                    description: "",
                    beispiel: "",
                },
                sb_core::offline::Befehl {
                    id: NAME_MERKEN,
                    vorgabe: "!ichbin",
                    description: "",
                    beispiel: "",
                },
            ],
            felder: &[],
        };
        let core = sb_core::Core::new(
            sb_core::config::Config::from_env(),
            sb_core::store::Store::in_memory().unwrap(),
        );
        core.offline_modul(&M);
        core.register_op("spiel.chat", "", |_, v| async move {
            Ok(json!({ "text": "ok", "merken": v["eingabe"] }))
        });
        let c = Community {
            core: core.clone(),
            state: Default::default(),
        };
        assert_eq!(c.spielnamen_liste(&M)["an"], false, "nicht installiert");
        c.offline_aendern(|d| {
            d.module.entry("spiel".into()).or_default().abstand = 0;
            Ok(())
        })
        .unwrap();
        let wer = |plattform: &str| Zuschauer {
            plattform: plattform.into(),
            id: "1".into(),
            login: "anna".into(),
            name: "Anna".into(),
        };
        let twitch = wer("twitch");
        let namen = || c.spielnamen_liste(&M)["namen"].clone();
        c.state.lock().offline.twitch(true);
        let d = c.offline_daten();
        c.offline_antworten(&d, "!ichbin Pilot A", &twitch, false)
            .await;
        assert_eq!(namen(), json!([]), "im Stream ist Pause");

        core.set_status("tools", json!({ "giveaway_tool": { "version": "1" } }));
        let mut bus = core.bus.subscribe();
        c.offline_antworten(&d, "!ichbin Pilot A", &twitch, false)
            .await;
        c.offline_antworten(&d, "!ichbin Pilot K", &wer("kick"), false)
            .await;
        assert_eq!(namen(), json!([{ "login": "anna", "name": "Pilot A" }]));
        assert_eq!(c.spielnamen_liste(&M)["befehl"], "!ichbin");
        assert_eq!(bus.recv().await.unwrap().name(), "Offline.Spielnamen");
    }

    #[test]
    fn termin_aus_dem_zeitplan() {
        let jetzt = "2026-12-28T12:00:00Z".parse().unwrap();
        let s = |start: &str, titel: &str, ab: Value| json!({ "start_time": start, "title": titel, "canceled_until": ab });
        let mut v = json!({ "data": { "vacation": null, "segments": [
            s("2026-12-28T10:00:00Z", "läuft schon", Value::Null),
            s("2026-12-29T19:00:00Z", "abgesagt", json!("2026-12-29T22:00:00Z")),
            s("2026-12-30T19:00:00Z", "Mining", Value::Null),
            s("2027-01-09T19:00:00Z", "PvP", Value::Null),
        ] } });
        assert_eq!(naechster_termin(&v, jetzt).unwrap().titel, "Mining");
        v["data"]["vacation"] =
            json!({ "start_time": "2026-12-29T00:00:00Z", "end_time": "2027-01-05T00:00:00Z" });
        assert_eq!(naechster_termin(&v, jetzt).unwrap().titel, "PvP");
        assert!(naechster_termin(&Value::Null, jetzt).is_none());
    }
}
