//! Doppelte Chatmeldungen: verhindern, mitschreiben und Überschneidungen suchen.
//!
//! - `einmal` lässt eine Meldung, die mehrere offene Kopien eines Overlays schicken, nur einmal durch.
//! - Jede gesendete Chatnachricht wird mit Action und auslösendem Ereignis gemerkt (nur im
//!   Arbeitsspeicher). Eigene Nachrichten, die der Server nicht geschickt hat, kommen von einem
//!   anderen Programm.
//! - `chat.doppelt` meldet, was wirklich doppelt kam, und welche Actions und Befehle auf
//!   dasselbe Ereignis in den Chat schreiben. Geändert wird dabei nichts.

use crate::commands::match_command;
use crate::event::{Args, Event};
use crate::model::{Action, Command, SubAction, SubActionEntry, Trigger};
use crate::util::value_to_text;
use crate::{Core, CoreRef};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

const MERKEN: usize = 1000;
/// gleicher Text ohne gemeinsames Ereignis gilt so lange als doppelt
const GLEICH_MS: i64 = 10_000;
/// so lange nach einem Ereignis gehört die Nachricht eines anderen Bots noch dazu
const ANDERER_BOT: Duration = Duration::from_secs(20);
/// Twitch schickt eigene Nachrichten zurück, manchmal bevor das Senden bestätigt ist
const ECHO_WARTEN: Duration = Duration::from_secs(5);

/// Bots, die oft selbst auf Follows, Raids usw. antworten
pub const BOTS: &[&str] = &[
    "streamelements",
    "streamlabs",
    "nightbot",
    "moobot",
    "fossabot",
    "wizebot",
    "sery_bot",
    "soundalerts",
    "tangiabot",
    "kofistreambot",
    "botrixoficial",
];

/// Ereignisse, auf die Bots üblicherweise mit einer Nachricht antworten
const MELDUNGEN: &[&str] = &[
    "Follow",
    "Sub",
    "ReSub",
    "GiftSub",
    "GiftBomb",
    "Cheer",
    "Raid",
    "Tip",
    "Donation",
    "Subscription",
    "Resubscription",
    "GiftSubscription",
    "MassGiftSubscription",
    "NewSponsor",
    "MemberMileStone",
    "MembershipGift",
    "SuperChat",
    "SuperSticker",
];

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Eintrag {
    zeit: i64,
    plattform: String,
    text: String,
    action: String,
    action_id: String,
    /// auslösendes Ereignis, z. B. `Twitch.Raid`
    quelle: String,
    user: String,
    /// Kennung des auslösenden Ereignisses, leer = unbekannt
    ereignis: String,
    /// Konto eines anderen Programms, leer = vom Server gesendet
    fremd: String,
    #[serde(skip)]
    zurueck: bool,
}

struct Meldung {
    wann: Instant,
    id: String,
    name: String,
    user: String,
}

#[derive(Default)]
struct Zustand {
    nr: u64,
    eintraege: VecDeque<Eintrag>,
    /// Schlüssel → (gültig bis, wie oft zu viel)
    einmal: HashMap<String, Instant>,
    /// Art → (wie oft verhindert, zuletzt)
    verhindert: BTreeMap<String, (u64, i64)>,
    meldungen: VecDeque<Meldung>,
}

#[derive(Default)]
pub struct Doppelt {
    z: Mutex<Zustand>,
}

fn jetzt() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Leerzeichen und Groß-/Kleinschreibung vereinheitlichen
fn norm(t: &str) -> String {
    t.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Angaben für `__von`: welche Action schreibt und wodurch sie gestartet wurde
/// (Skripte machen dasselbe in prelude.js).
pub fn von(args: &Args) -> Value {
    let t = |k: &str| args.get(k).map(value_to_text).unwrap_or_default();
    json!({
        "action": t("actionName"), "actionId": t("actionId"), "quelle": t("__source"),
        "user": t("user"), "ereignis": t("__ereignis"),
    })
}

impl Doppelt {
    /// `true` beim ersten Mal, danach `false`, bis die Zeit um ist.
    fn einmal(&self, art: &str, schluessel: &str, dauer: Duration) -> bool {
        let mut z = self.z.lock();
        let nun = Instant::now();
        z.einmal.retain(|_, bis| *bis > nun);
        if z.einmal.contains_key(schluessel) {
            let v = z.verhindert.entry(art.to_string()).or_default();
            v.0 += 1;
            v.1 = jetzt();
            return false;
        }
        z.einmal.insert(schluessel.to_string(), nun + dauer);
        true
    }

    /// Overlays melden „bin gerade zu sehen“, damit eine Action in den Chat schreibt. Ist das Overlay
    /// mehrfach offen (Szenen, „Alle Overlays zusammen“, Vorschau), kommt die Meldung mehrfach.
    /// `false` = kam schon.
    pub fn overlay_meldung(&self, args: &Args) -> bool {
        let t = |k: &str| args.get(k).map(value_to_text).unwrap_or_default();
        if args.contains_key("soModus") {
            // Karten warten auf die passende Szene, darum gilt die Nummer lange. Ohne Nummer: alte Seite.
            return match t("soNr") {
                nr if !nr.is_empty() => self.einmal(
                    "shoutout",
                    &format!("so:{nr}"),
                    Duration::from_secs(12 * 3600),
                ),
                _ => self.einmal(
                    "shoutout",
                    &format!("so-login:{}", t("soLogin").to_lowercase()),
                    Duration::from_secs(60),
                ),
            };
        }
        if t("werbungModus") == "chat" {
            let minuten: f64 = t("werbungIntervall").parse().unwrap_or(0.0);
            // Jede Kopie zählt ihr Intervall selbst: zusammen nur eine Nachricht je Intervall
            if t("werbungQuelle") == "Intervall" && minuten > 0.0 {
                let s = (minuten * 54.0).clamp(1.0, 86_400.0);
                return self.einmal("werbung", "werbung-intervall", Duration::from_secs_f64(s));
            }
            return self.einmal(
                "werbung",
                &format!("werbung:{}", norm(&t("werbungText"))),
                Duration::from_secs(20),
            );
        }
        true
    }

    /// Kennung für ein Ereignis; Chatnachricht, Befehl und „erste Nachricht“ teilen sich eine.
    pub(crate) fn ereignis(&self, ev: &Event) -> String {
        let id = ev
            .args
            .get("__ereignis")
            .or_else(|| ev.args.get("msgId"))
            .map(value_to_text)
            .unwrap_or_default();
        let mut z = self.z.lock();
        let id = if id.is_empty() {
            z.nr += 1;
            format!("e{}", z.nr)
        } else {
            id
        };
        if MELDUNGEN.contains(&ev.kind.as_str()) {
            let t = |k: &str| ev.args.get(k).map(value_to_text).unwrap_or_default();
            z.meldungen.push_back(Meldung {
                wann: Instant::now(),
                id: id.clone(),
                name: ev.name(),
                user: t("user"),
            });
            if z.meldungen.len() > 50 {
                z.meldungen.pop_front();
            }
        }
        id
    }

    pub(crate) fn gesendet(&self, plattform: &str, text: &str, von: &Value) {
        let t = |k: &str| von.get(k).map(value_to_text).unwrap_or_default();
        self.dazu(Eintrag {
            zeit: jetzt(),
            plattform: plattform.into(),
            text: text.into(),
            action: t("action"),
            action_id: t("actionId"),
            quelle: t("quelle"),
            user: t("user"),
            ereignis: t("ereignis"),
            ..Default::default()
        });
    }

    fn dazu(&self, e: Eintrag) {
        let mut z = self.z.lock();
        z.eintraege.push_back(e);
        if z.eintraege.len() > MERKEN {
            z.eintraege.pop_front();
        }
    }

    /// Nachricht eines eigenen Kontos oder bekannten Bots: Hat der Server sie geschickt?
    /// Wenn nicht und sie zu einem Ereignis oder einer eigenen Nachricht passt, wird sie gemerkt.
    fn fremde_nachricht(&self, konto: &str, eigenes: bool, text: &str, empfangen: Instant) {
        let n = norm(text);
        let mut z = self.z.lock();
        let ab = jetzt() - 60_000;
        let mut gleich: Option<Eintrag> = None;
        for e in z.eintraege.iter_mut().rev() {
            if e.zeit < ab {
                break;
            }
            if e.plattform != "twitch" || !e.fremd.is_empty() || norm(&e.text) != n {
                continue;
            }
            if eigenes && !e.zurueck {
                e.zurueck = true;
                return;
            }
            gleich.get_or_insert_with(|| e.clone());
        }
        let klein = text.to_lowercase();
        let (quelle, user, ereignis) = match gleich {
            Some(e) => (e.quelle, e.user, e.ereignis),
            None => {
                let Some(m) = z.meldungen.iter().rev().find(|m| {
                    m.wann <= empfangen
                        && empfangen - m.wann < ANDERER_BOT
                        && !m.user.is_empty()
                        && klein.contains(&m.user.to_lowercase())
                }) else {
                    return;
                };
                (m.name.clone(), m.user.clone(), m.id.clone())
            }
        };
        drop(z);
        self.dazu(Eintrag {
            zeit: jetzt(),
            plattform: "twitch".into(),
            text: text.into(),
            quelle,
            user,
            ereignis,
            fremd: konto.into(),
            ..Default::default()
        });
    }

    /// Was wirklich doppelt kam, gleiche Fälle zusammengefasst, das Neueste zuerst
    fn vorfaelle(&self) -> Vec<Value> {
        let eintraege: Vec<Eintrag> = self.z.lock().eintraege.iter().cloned().collect();
        let mut gruppen: Vec<Vec<Eintrag>> = Vec::new();
        let mut nach_ereignis: HashMap<(String, String), usize> = HashMap::new();
        for e in eintraege {
            let ziel = if e.ereignis.is_empty() {
                gruppen.iter().rposition(|g| {
                    let l = &g[g.len() - 1];
                    l.plattform == e.plattform
                        && e.zeit - l.zeit <= GLEICH_MS
                        && norm(&l.text) == norm(&e.text)
                })
            } else {
                nach_ereignis
                    .get(&(e.plattform.clone(), e.ereignis.clone()))
                    .copied()
            };
            match ziel {
                Some(i) => gruppen[i].push(e),
                None => {
                    if !e.ereignis.is_empty() {
                        nach_ereignis
                            .insert((e.plattform.clone(), e.ereignis.clone()), gruppen.len());
                    }
                    gruppen.push(vec![e]);
                }
            }
        }
        // Signatur → (Anzahl, letzter Fall)
        let mut faelle: Vec<(String, usize, Vec<Eintrag>, bool)> = Vec::new();
        for g in gruppen {
            let texte: BTreeSet<String> = g.iter().map(|e| norm(&e.text)).collect();
            let gleich = texte.len() < g.len();
            let quellen: BTreeSet<(&str, &str)> = g
                .iter()
                .map(|e| (e.action.as_str(), e.fremd.as_str()))
                .collect();
            if g.len() < 2 || !(gleich || quellen.len() > 1) {
                continue;
            }
            let ausloeser = g
                .iter()
                .map(|e| e.quelle.as_str())
                .find(|q| !q.is_empty() && *q != "WebsocketServer")
                .unwrap_or("");
            let sig = format!("{ausloeser}|{gleich}|{quellen:?}");
            match faelle.iter().position(|f| f.0 == sig) {
                Some(i) => {
                    let (s, n, ..) = faelle.remove(i);
                    faelle.push((s, n + 1, g, gleich));
                }
                None => faelle.push((sig, 1, g, gleich)),
            }
        }
        faelle
            .into_iter()
            .rev()
            .map(|(_, anzahl, g, gleich)| {
                let wichtig = g
                    .iter()
                    .find(|e| !e.quelle.is_empty() && e.quelle != "WebsocketServer")
                    .unwrap_or(&g[0]);
                json!({
                    "anzahl": anzahl, "gleich": gleich, "zeit": g[g.len() - 1].zeit,
                    "ereignis": wichtig.quelle, "user": wichtig.user,
                    "plattform": g[0].plattform, "meldungen": g,
                })
            })
            .collect()
    }
}

impl Core {
    /// Chatnachrichten eigener Konten und bekannter Bots mit dem Gesendeten vergleichen.
    /// YouTube und Kick kennzeichnen eigene Nachrichten schon selbst (`vomServer`).
    pub(crate) fn chat_vergleichen(self: &Arc<Self>, ev: &Event) {
        if ev.source != "Twitch" || ev.kind != "ChatMessage" {
            return;
        }
        let t = |k: &str| ev.args.get(k).map(value_to_text).unwrap_or_default();
        let login = t("userName").to_lowercase();
        let eigenes = self.status.read().get("twitch").is_some_and(|s| {
            ["broadcaster", "bot"]
                .iter()
                .any(|r| s[*r]["login"].as_str() == Some(login.as_str()))
        });
        if !eigenes && !BOTS.contains(&login.as_str()) {
            return;
        }
        let (core, text, empfangen) = (self.clone(), t("message"), Instant::now());
        self.spawn_task(async move {
            tokio::time::sleep(ECHO_WARTEN).await;
            core.doppelt
                .fremde_nachricht(&login, eigenes, &text, empfangen);
        });
    }

    async fn doppelt_bericht(self: &Arc<Self>) -> Value {
        let actions = self.store.actions();
        let config = self
            .call_op("community.config", Value::Null)
            .await
            .unwrap_or_default();
        let verhindert: Vec<Value> = self
            .doppelt
            .z
            .lock()
            .verhindert
            .iter()
            .map(|(art, (n, zeit))| json!({ "art": art, "anzahl": n, "zeit": zeit }))
            .collect();
        json!({
            "vorfaelle": self.doppelt.vorfaelle(),
            "verhindert": verhindert,
            "actions": gleiche_ereignisse(self, &actions),
            "befehle": gleiche_befehle(self, &actions, &self.store.commands(), &config),
        })
    }
}

pub(crate) fn register(core: &CoreRef) {
    core.register_op(
        "chat.doppelt",
        "Doppelte Chatmeldungen und Actions, die auf dasselbe Ereignis in den Chat schreiben.",
        |c, _| async move { Ok(c.doppelt_bericht().await) },
    );
}

// ---------- Einstellungen durchsuchen ----------

static SENDET: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"\bCPH\s*\.\s*(Send(YouTube|Kick)?Message(ToAll)?|SendAction|TwitchAnnounce)\s*\(|(sendMessage|twitch\.announce)['\x22`]",
    )
    .unwrap()
});
static STARTET: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"\bCPH\s*\.\s*RunAction(?:ById)?\s*\(\s*['\x22`]([^'\x22`]+)['\x22`]")
        .unwrap()
});

fn sendet_op(op: &str) -> bool {
    op.ends_with(".sendMessage") && !op.starts_with("discord.") || op == "twitch.announce"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Schreibt {
    Nein,
    /// nur unter einer Bedingung oder in einem Skript
    Vielleicht,
    Ja,
}

fn schreibt(core: &Core, liste: &[SubActionEntry], tiefe: u32) -> Schreibt {
    let bedingt = |l: &[SubActionEntry]| schreibt(core, l, tiefe).min(Schreibt::Vielleicht);
    let andere = |name: &str| match core.store.find_action(name) {
        Some(a) if a.enabled && tiefe < 8 => schreibt(core, &a.sub_actions, tiefe + 1),
        _ => Schreibt::Nein,
    };
    liste
        .iter()
        .filter(|e| e.enabled)
        .map(|e| match &e.action {
            SubAction::Call { op, .. } if sendet_op(op) => Schreibt::Ja,
            SubAction::RunAction { action, .. } => andere(action),
            SubAction::If {
                then, otherwise, ..
            } => bedingt(then).max(bedingt(otherwise)),
            SubAction::While { body, .. } | SubAction::Random { body } => bedingt(body),
            SubAction::Script { code, .. } => {
                let code: String = code
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("//"))
                    .flat_map(|l| [l, "\n"])
                    .collect();
                if SENDET.is_match(&code) {
                    return Schreibt::Vielleicht;
                }
                STARTET
                    .captures_iter(&code)
                    .map(|c| andere(&c[1]).min(Schreibt::Vielleicht))
                    .max()
                    .unwrap_or(Schreibt::Nein)
            }
            _ => Schreibt::Nein,
        })
        .max()
        .unwrap_or(Schreibt::Nein)
}

/// Name der mitgelieferten Action, an der ersten Zeile ihres Skripts erkannt
fn mitgeliefert(a: &Action) -> Option<&str> {
    a.sub_actions.iter().find_map(|e| match &e.action {
        SubAction::Script { code, .. } => code
            .lines()
            .next()?
            .strip_prefix("// Action „")?
            .split('“')
            .next(),
        _ => None,
    })
}

/// Unter welchem Namen der Text dieses Ereignisses bei „Alerts Chat“ steht (wie `typ()` in alerts-chat.js)
fn alert_art(kind: &str) -> &'static str {
    match kind.split_once('.').unwrap_or(("", kind)) {
        ("Twitch" | "Kick", "Follow") => "follow",
        ("Twitch", "Sub") | ("Kick", "Subscription") | ("YouTube", "NewSponsor") => "sub",
        ("Twitch", "ReSub") | ("Kick", "Resubscription") | ("YouTube", "MemberMileStone") => {
            "resub"
        }
        ("Twitch", "GiftSub") | ("Kick", "GiftSubscription") => "giftsub",
        ("Twitch", "GiftBomb")
        | ("Kick", "MassGiftSubscription")
        | ("YouTube", "MembershipGift") => "giftbomb",
        ("Twitch", "Cheer") => "cheer",
        ("Twitch", "Raid") => "raid",
        _ => "spende",
    }
}

/// Schreibt die Action auf diesen Trigger hin in den Chat? Bei den mitgelieferten hängt das an
/// ihren Einstellungen; was nur für einzelne Einträge gilt, zeigen die Vorfälle.
fn trigger_schreibt(core: &Core, a: &Action, t: &Trigger, allgemein: Schreibt) -> Schreibt {
    match mitgeliefert(a) {
        Some("Alerts Chat") => {
            let text = core
                .store
                .get_global(&format!("alertChat_{}", alert_art(&t.kind)), true)
                .map(|v| value_to_text(&v))
                .unwrap_or_default();
            if text.trim().is_empty() {
                Schreibt::Nein
            } else {
                Schreibt::Ja
            }
        }
        Some("Shoutout") if t.kind.eq_ignore_ascii_case("Twitch.FirstWord") => Schreibt::Nein,
        Some("Shoutout") => Schreibt::Ja,
        Some("Soundboard" | "Alerts Eigene" | "VIP Begrüßung" | "Roulette") => Schreibt::Nein,
        _ => allgemein,
    }
}

/// Können beide Trigger auf dasselbe Ereignis anspringen?
fn ueberschneidet(a: &Trigger, b: &Trigger) -> bool {
    let teile = |t: &Trigger| {
        let (s, k) = t.kind.split_once('.').unwrap_or((t.kind.as_str(), ""));
        (s.to_lowercase(), k.to_lowercase())
    };
    let ((qa, ka), (qb, kb)) = (teile(a), teile(b));
    if qa != qb || !(ka == kb || ka == "*" || kb == "*") {
        return false;
    }
    a.filter.iter().all(|(k, x)| {
        let Some(y) = b.filter.get(k) else {
            return true;
        };
        let (x, y) = (value_to_text(x), value_to_text(y));
        let muster = |s: &str| s.starts_with("re:") || s.starts_with("zahl:");
        match (muster(&x), muster(&y)) {
            (true, true) => x == y,
            (true, false) => crate::engine::filter_passt(&x, &y),
            (false, true) => crate::engine::filter_passt(&y, &x),
            (false, false) => x.eq_ignore_ascii_case(&y),
        }
    })
}

/// Ohne Filter laufen Actions auf solche Ereignisse oft und prüfen erst selbst, was zu tun ist
fn prueft_selbst(t: &Trigger) -> bool {
    let k = t.kind.to_lowercase();
    t.filter.is_empty()
        && (k.ends_with(".*")
            || [
                "chatmessage",
                "youtube.message",
                "rewardredemption",
                "firstword",
                "command.triggered",
                "timer.elapsed",
                "codetrigger",
            ]
            .iter()
            .any(|x| k.ends_with(x)))
}

fn action_json(a: &Action) -> Value {
    json!({ "id": a.id, "name": a.name, "group": a.group })
}

/// Actions, die auf dasselbe Ereignis in den Chat schreiben, je Gruppe von Actions ein Eintrag
fn gleiche_ereignisse(core: &Core, actions: &[Action]) -> Vec<Value> {
    let mut alle: Vec<(usize, &Trigger, Schreibt)> = Vec::new();
    for (i, a) in actions.iter().enumerate().filter(|(_, a)| a.enabled) {
        let allgemein = schreibt(core, &a.sub_actions, 0);
        for t in a.triggers.iter().filter(|t| t.enabled) {
            let s = trigger_schreibt(core, a, t, allgemein);
            if s != Schreibt::Nein {
                alle.push((i, t, s));
            }
        }
    }
    // beteiligte Actions → (Ereignisse, sicher)
    let mut funde: BTreeMap<BTreeSet<usize>, (BTreeSet<String>, bool)> = BTreeMap::new();
    for (i, t, s) in &alle {
        let mut dabei = BTreeSet::from([*i]);
        let mut sicher = *s == Schreibt::Ja && !prueft_selbst(t);
        for (j, u, r) in &alle {
            if j != i && ueberschneidet(t, u) {
                dabei.insert(*j);
                sicher &= *r == Schreibt::Ja && !prueft_selbst(u);
            }
        }
        if dabei.len() > 1 && !t.kind.ends_with(".*") {
            let filter: Vec<String> = t
                .filter
                .iter()
                .map(|(k, v)| format!("{k} = {}", value_to_text(v)))
                .collect();
            let name = if filter.is_empty() {
                t.kind.clone()
            } else {
                format!("{} ({})", t.kind, filter.join(", "))
            };
            let f = funde.entry(dabei).or_insert((BTreeSet::new(), false));
            f.0.insert(name);
            f.1 |= sicher;
        }
    }
    let mut l: Vec<Value> = funde
        .into_iter()
        .map(|(dabei, (ereignisse, sicher))| {
            json!({
                "ereignisse": ereignisse, "sicher": sicher,
                "actions": dabei.iter().map(|i| action_json(&actions[*i])).collect::<Vec<_>>(),
            })
        })
        .collect();
    l.sort_by_key(|f| f["sicher"] != true);
    l
}

/// Befehle, die auf dasselbe Wort hören und jeweils in den Chat schreiben
fn gleiche_befehle(
    core: &Core,
    actions: &[Action],
    befehle: &[Command],
    config: &Value,
) -> Vec<Value> {
    // Actions, die ein Befehl startet und die schreiben
    let dazu = |c: &Command| -> Vec<&Action> {
        let args = crate::args! { "commandName" => c.name, "commandId" => c.id };
        let ev = Event::new("Command", "Triggered", args);
        actions
            .iter()
            .filter(|a| {
                a.enabled
                    && a.triggers.iter().any(|t| {
                        !t.filter.is_empty()
                            && crate::engine::trigger_matches(t, &ev)
                            && trigger_schreibt(core, a, t, schreibt(core, &a.sub_actions, 0))
                                != Schreibt::Nein
                    })
            })
            .collect()
    };
    let an: Vec<(&Command, Vec<&Action>)> = befehle
        .iter()
        .filter(|c| c.enabled)
        .map(|c| (c, dazu(c)))
        .filter(|(_, a)| !a.is_empty())
        .collect();
    let wort = |a: &Command, b: &Command| {
        a.commands
            .iter()
            .find(|w| match_command(b, w).is_some())
            .cloned()
    };
    let mut l = Vec::new();
    for (i, (a, xa)) in an.iter().enumerate() {
        for (b, xb) in &an[i + 1..] {
            let zusammen = a.plattformen.is_empty()
                || b.plattformen.is_empty()
                || a.plattformen.iter().any(|p| b.on_platform(p));
            if !zusammen {
                continue;
            }
            if let Some(w) = wort(a, b).or_else(|| wort(b, a)) {
                l.push(json!({
                    "wort": w, "befehle": [a.name, b.name], "eingebaut": "",
                    "actions": xa.iter().chain(xb).map(|x| action_json(x)).collect::<Vec<_>>(),
                }));
            }
        }
        for (bereich, feld, name) in [
            ("points", "commandPoints", "Punkte"),
            ("points", "commandTop", "Punkte"),
            ("quotes", "command", "Zitate"),
        ] {
            let w = config[bereich][feld].as_str().unwrap_or("").trim();
            if config[bereich]["enabled"] == true && !w.is_empty() && match_command(a, w).is_some()
            {
                l.push(json!({
                    "wort": w, "befehle": [a.name], "eingebaut": name,
                    "actions": xa.iter().map(|x| action_json(x)).collect::<Vec<_>>(),
                }));
            }
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Store, args};

    fn core() -> CoreRef {
        let c = Core::new(Config::from_env(), Store::in_memory().unwrap());
        for p in ["twitch", "kick"] {
            c.register_op(&format!("{p}.sendMessage"), "", |_, v| async move {
                assert!(
                    v.get("__von").is_none(),
                    "__von darf nicht weitergegeben werden"
                );
                Ok(Value::Null)
            });
        }
        c
    }

    fn action(c: &CoreRef, name: &str, trigger: Value, schritte: Value) {
        let a = serde_json::from_value(
            json!({ "name": name, "triggers": trigger, "subActions": schritte }),
        )
        .unwrap();
        c.store.put_action(&a).unwrap();
    }

    fn sagt(text: &str) -> Value {
        json!([{ "type": "call", "op": "twitch.sendMessage", "params": { "message": text } }])
    }

    #[test]
    fn overlay_mehrfach_offen() {
        let d = Doppelt::default();
        let so = |nr: &str| args! { "soModus" => "angezeigt", "soLogin" => "anna", "soNr" => nr };
        assert!(d.overlay_meldung(&so("1")));
        assert!(!d.overlay_meldung(&so("1")));
        assert!(!d.overlay_meldung(&so("1")));
        // zweiter Shoutout für dieselbe Person
        assert!(d.overlay_meldung(&so("2")));
        // alte Seite ohne Nummer
        assert!(d.overlay_meldung(&so("")));
        assert!(!d.overlay_meldung(&so("")));
        let w = |q: &str, t: &str| args! { "werbungModus" => "chat", "werbungQuelle" => q, "werbungIntervall" => 15, "werbungText" => t };
        assert!(d.overlay_meldung(&w("Intervall", "A")));
        assert!(!d.overlay_meldung(&w("Intervall", "B")));
        assert!(d.overlay_meldung(&w("Chat", "A")));
        assert!(!d.overlay_meldung(&w("Chat", "A")));
        // alles andere geht durch
        assert!(d.overlay_meldung(&args! { "x" => 1 }));
        assert!(d.overlay_meldung(&args! { "x" => 1 }));
        assert_eq!(d.z.lock().verhindert["shoutout"].0, 3);
    }

    #[tokio::test]
    async fn vorfall_bei_raid() {
        let c = core();
        let raid = json!([{ "type": "Twitch.Raid" }]);
        action(&c, "Danke", raid.clone(), sagt("Danke %user%"));
        action(&c, "Import", raid, sagt("Willkommen %user%"));
        action(
            &c,
            "Follow",
            json!([{ "type": "Twitch.Follow" }]),
            sagt("Hi"),
        );
        c.handle_event(&Event::new("Twitch", "Raid", args! { "user" => "Anna" }));
        c.handle_event(&Event::new("Twitch", "Follow", args! { "user" => "Bob" }));
        tokio::time::sleep(Duration::from_millis(200)).await;
        let b = c.call_op("chat.doppelt", Value::Null).await.unwrap();
        let v = b["vorfaelle"].as_array().unwrap();
        assert_eq!(v.len(), 1, "{b:#}");
        assert_eq!(v[0]["ereignis"], "Twitch.Raid");
        assert_eq!(v[0]["user"], "Anna");
        assert_eq!(v[0]["gleich"], false);
        assert_eq!(v[0]["meldungen"].as_array().unwrap().len(), 2);
        let a = b["actions"].as_array().unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0]["ereignisse"], json!(["Twitch.Raid"]));
        assert_eq!(a[0]["sicher"], true);
    }

    #[test]
    fn anderes_programm() {
        let d = Doppelt::default();
        let ev = Event::new("Twitch", "Raid", args! { "user" => "Anna" });
        let id = d.ereignis(&ev);
        d.gesendet(
            "twitch",
            "Danke Anna",
            &json!({ "action": "Danke", "quelle": "Twitch.Raid", "ereignis": id }),
        );
        // das eigene Echo ist keine fremde Nachricht
        d.fremde_nachricht("kanal", true, "Danke  Anna", Instant::now());
        assert!(d.vorfaelle().is_empty());
        // von Hand geschrieben: kein Vorfall
        d.fremde_nachricht("kanal", true, "Na, wie geht es euch?", Instant::now());
        assert!(d.vorfaelle().is_empty());
        // dieselbe Nachricht noch einmal, ohne dass der Server sie geschickt hat
        d.fremde_nachricht("kanal", true, "Danke Anna", Instant::now());
        let v = d.vorfaelle();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["gleich"], true);
        // anderer Bot zum selben Raid
        d.fremde_nachricht("nightbot", false, "Raid von ANNA!", Instant::now());
        assert_eq!(d.vorfaelle()[0]["meldungen"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn mehrere_plattformen_sind_nicht_doppelt() {
        let d = Doppelt::default();
        let von = json!({ "action": "A", "ereignis": "e1" });
        d.gesendet("twitch", "Hallo", &von);
        d.gesendet("kick", "Hallo", &von);
        assert!(d.vorfaelle().is_empty());
        d.gesendet("kick", "Hallo", &von);
        assert_eq!(d.vorfaelle().len(), 1);
    }

    #[tokio::test]
    async fn mitgelieferte_und_filter() {
        let c = core();
        let skript = |s: &str| json!([{ "type": "script", "code": s }]);
        action(
            &c,
            "Alerts Chat",
            json!([{ "type": "Twitch.Raid" }, { "type": "Twitch.Follow" }]),
            skript(include_str!("../../../scripts/alerts-chat.js")),
        );
        action(
            &c,
            "Shoutout",
            json!([{ "type": "Twitch.Raid" }, { "type": "Twitch.FirstWord" }]),
            skript(include_str!("../../../scripts/shoutout.js")),
        );
        let f =
            |n: &str| json!([{ "type": "Twitch.RewardRedemption", "filter": { "rewardName": n } }]);
        action(&c, "Trinken", f("Trinken"), sagt("Prost"));
        action(&c, "Witz", f("Witz"), sagt("Haha"));
        action(
            &c,
            "Kommentar",
            json!([{ "type": "Twitch.Raid" }]),
            skript("// CPH.SendMessage('x')"),
        );
        let actions = c.store.actions();
        assert!(
            gleiche_ereignisse(&c, &actions).is_empty(),
            "ohne Text schreibt Alerts Chat nichts"
        );
        c.store
            .set_global("alertChat_raid", json!("Danke {name}"), true)
            .unwrap();
        let g = gleiche_ereignisse(&c, &actions);
        assert_eq!(g.len(), 1, "{g:#?}");
        assert_eq!(g[0]["ereignisse"], json!(["Twitch.Raid"]));
        assert_eq!(g[0]["actions"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn befehle_mit_gleichem_wort() {
        let c = core();
        for (n, w) in [("A", "!so"), ("B", "!SO"), ("C", "!top"), ("D", "!still")] {
            c.store
                .put_command(
                    &serde_json::from_value(json!({ "name": n, "commands": [w] })).unwrap(),
                )
                .unwrap();
            if n != "D" {
                let t = json!([{ "type": "Command.Triggered", "filter": { "commandName": n } }]);
                action(&c, n, t, sagt("x"));
            }
        }
        let config = json!({ "points": { "enabled": true, "commandPoints": "!punkte", "commandTop": "!top" } });
        let l = gleiche_befehle(&c, &c.store.actions(), &c.store.commands(), &config);
        assert_eq!(l.len(), 2, "{l:#?}");
        assert!(l.iter().any(|x| x["befehle"] == json!(["A", "B"])));
        assert!(
            l.iter()
                .any(|x| x["eingebaut"] == "Punkte" && x["wort"] == "!top")
        );
    }
}
