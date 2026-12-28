//! Chat-Schutz: prüft jede Chatnachricht, bevor Befehle, Punkte und Overlays sie bekommen.
//!
//! Was hängen bleibt, wird auf der Plattform gelöscht. Wer es zu oft macht, bekommt einen Timeout.
//! Kanal, Moderatoren und das Bot-Konto sind immer ausgenommen, der Rest ist einstellbar.
//! Nachrichten aus den Chats der Mitstreamer (Stream Together) prüft er nur, wenn das eingestellt
//! ist, und löscht sie dann bloß: Hinweis und Timeout sind Sache des anderen Kanals.

use crate::{Community, fill};
use anyhow::{Result, bail};
use parking_lot::Mutex;
use regex::Regex;
use sb_core::community::norm_login;
use sb_core::gemeinsam::Was;
use sb_core::util::{p, value_to_text};
use sb_core::{CoreRef, Event, args};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

const SETTINGS_KEY: &str = "chatSchutz";
const VERLAUF: usize = 100;
/// Mehr merkt sich der Schutz je Zuschauer nicht
const MAX_GEMERKT: usize = 60;
const MAX_FENSTER: i64 = 3600;
/// Hinweise im Chat nicht öfter, sonst macht der Bot den Spam noch größer
const HINWEIS_ABSTAND: Duration = Duration::from_secs(5);
/// Nachrichten, die beim Timeout schon unterwegs waren, lösen keinen zweiten aus
const TIMEOUT_NACHLAUF: Duration = Duration::from_secs(10);

/// Reihenfolge = Reihenfolge der Prüfung und in der Oberfläche
const FILTER: [&str; 9] = [
    "werbung",
    "woerter",
    "links",
    "gross",
    "zeichen",
    "emotes",
    "laenge",
    "wiederholung",
    "flut",
];

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
struct Filter {
    an: bool,
    /// gleich Timeout statt erst löschen
    sofort: bool,
    /// Hinweis im Chat, leer = keiner
    hinweis: String,
    /// Grenzwert, die Bedeutung hängt vom Filter ab
    wert: i64,
    /// zweiter Wert: Prozent oder Sekunden
    wert2: i64,
    /// erlaubte Seiten oder gesperrte Wörter
    liste: Vec<String>,
}

fn vorgabe(id: &str) -> Filter {
    let f = |wert, wert2, hinweis: &str| Filter {
        an: true,
        hinweis: hinweis.into(),
        wert,
        wert2,
        ..Default::default()
    };
    match id {
        "werbung" => f(0, 0, ""),
        "woerter" => f(0, 0, "@{user} Bitte achte auf deine Wortwahl."),
        "links" => Filter {
            liste: vec!["clips.twitch.tv".into()],
            ..f(0, 0, "@{user} Bitte keine Links ohne Erlaubnis.")
        },
        "gross" => f(12, 70, "@{user} Bitte nicht alles in Großbuchstaben."),
        "zeichen" => f(15, 0, "@{user} Bitte keinen Zeichen-Spam."),
        "emotes" => f(15, 0, "@{user} Bitte nicht so viele Emotes auf einmal."),
        "laenge" => Filter {
            an: false,
            ..f(300, 0, "@{user} Bitte fasse dich etwas kürzer.")
        },
        "wiederholung" => f(3, 30, "@{user} Bitte nicht immer dasselbe schreiben."),
        "flut" => f(6, 8, "@{user} Bitte nicht so viele Nachrichten auf einmal."),
        _ => Filter::default(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Einst {
    an: bool,
    /// ausgenommen sind …
    vips: bool,
    abos: bool,
    ausnahmen: Vec<String>,
    /// Hinweise in den Chat schreiben
    hinweise: bool,
    /// Timeout ab dem wievielten Verstoß, 0 = nie
    timeout_ab: i64,
    timeout_sekunden: i64,
    /// Minuten, in denen Verstöße zusammenzählen
    merken_minuten: i64,
    /// Befehl für Mods: Zuschauer darf kurz Links schreiben, leer = aus
    erlauben: String,
    erlauben_sekunden: i64,
    filter: BTreeMap<String, Filter>,
}

impl Default for Einst {
    fn default() -> Self {
        Einst {
            an: false,
            vips: true,
            abos: false,
            ausnahmen: Vec::new(),
            hinweise: true,
            timeout_ab: 3,
            timeout_sekunden: 300,
            merken_minuten: 10,
            erlauben: "!permit".into(),
            erlauben_sekunden: 60,
            filter: FILTER
                .iter()
                .map(|id| (id.to_string(), vorgabe(id)))
                .collect(),
        }
    }
}

impl Einst {
    /// Unbekanntes weg, Fehlendes dazu, Zahlen in sinnvolle Grenzen
    fn ordnen(mut self) -> Self {
        self.filter.retain(|id, _| FILTER.contains(&id.as_str()));
        for id in FILTER {
            let f = self
                .filter
                .entry(id.to_string())
                .or_insert_with(|| vorgabe(id));
            f.hinweis = f.hinweis.trim().chars().take(300).collect();
            let (min, min2, max2) = match id {
                "gross" => (4, 30, 100),
                "zeichen" => (4, 0, 0),
                "emotes" => (1, 0, 0),
                "laenge" => (20, 0, 0),
                "wiederholung" => (2, 5, MAX_FENSTER),
                "flut" => (2, 1, MAX_FENSTER),
                _ => (0, 0, 0),
            };
            let max = if matches!(id, "wiederholung" | "flut") {
                MAX_GEMERKT as i64 - 1
            } else {
                500
            };
            f.wert = f.wert.clamp(min, max);
            f.wert2 = f.wert2.clamp(min2, max2);
            f.liste = saubere_liste(&f.liste, 500);
        }
        self.ausnahmen = saubere_liste(&self.ausnahmen, 500);
        self.timeout_ab = self.timeout_ab.clamp(0, 20);
        self.timeout_sekunden = self.timeout_sekunden.clamp(1, 1_209_600);
        self.merken_minuten = self.merken_minuten.clamp(1, 1440);
        self.erlauben_sekunden = self.erlauben_sekunden.clamp(10, 3600);
        self.erlauben = self
            .erlauben
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_lowercase();
        self
    }
}

fn saubere_liste(l: &[String], max: usize) -> Vec<String> {
    let mut da = HashSet::new();
    l.iter()
        .map(|x| x.trim().chars().take(100).collect::<String>())
        .filter(|x| !x.is_empty() && da.insert(x.to_lowercase()))
        .take(max)
        .collect()
}

/// Einstellungen mit fertig vorbereiteten Listen
struct Fertig {
    e: Einst,
    woerter: Option<Regex>,
    seiten: Vec<String>,
    ausnahmen: HashSet<String>,
}

impl Fertig {
    fn neu(e: Einst) -> Self {
        let e = e.ordnen();
        // „*“ steht für beliebige Buchstaben, sonst zählt nur das ganze Wort
        let teile: Vec<String> = e.filter["woerter"]
            .liste
            .iter()
            .filter(|w| w.chars().any(|c| c != '*' && !c.is_whitespace()))
            .map(|w| {
                regex::escape(w)
                    .replace(r"\*", r"\w*")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(r"\s+")
            })
            .collect();
        let woerter = (!teile.is_empty())
            .then(|| Regex::new(&format!(r"(?i)(?:^|\W)(?:{})(?:$|\W)", teile.join("|"))))
            .and_then(|r| {
                r.inspect_err(|e| tracing::warn!("Chat-Schutz, gesperrte Wörter: {e}"))
                    .ok()
            });
        Fertig {
            woerter,
            seiten: e.filter["links"]
                .liste
                .iter()
                .map(|s| ohne_schema(s).trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            ausnahmen: e.ausnahmen.iter().map(|n| norm_login(n)).collect(),
            e,
        }
    }

    fn filter(&self, id: &str) -> Option<&Filter> {
        self.e.filter.get(id).filter(|f| f.an)
    }
}

// ---------- Erkennen ----------

/// Kleingeschrieben, ohne `https://`, Zugangsdaten und `www.`
fn ohne_schema(s: &str) -> String {
    let s = s.trim().to_lowercase();
    let s = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(&s);
    // „twitch.tv@boese.com“ führt zu boese.com
    let ende = s.find(['/', '?', '#', '\\']).unwrap_or(s.len());
    let s = match s[..ende].rfind('@') {
        Some(i) => &s[i + 1..],
        None => s,
    };
    s.strip_prefix("www.").unwrap_or(s).to_string()
}

/// `(dot)`, `[.]`, `(punkt)`: beliebte Umwege um Linkfilter
static PUNKT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*[(\[{]\s*(?:dot|punkt|\.)\s*[)\]}]\s*").unwrap());
/// Ohne `https://` zählen nur bekannte Endungen, sonst wäre „hallo.wie gehts“ ein Link.
/// Endungen, die auch Wörter sind, brauchen dahinter einen Pfad (`t.me/…`).
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(?:https?://|www\.)[^\s<>]+",
        r"|(?:[\p{L}\d_-]+\.)+(?P<sicher>com|net|org|de|at|ch|eu|tv|gg|io|uk|fr|nl|pl|ru|su|ua|cz|dk|se|br|ca|au|jp|cn|xyz|biz|dev|ly|cc|ws|tk|ml|ga|cf|gq|icu|shop|store|site|website|online|click|cloud|tech|space|bet|casino|vip|stream|porn|xxx|sex)(?::\d+)?(?:[/?#][^\s<>]*)?",
        r"|(?:[\p{L}\d_-]+\.)+[a-z]{2,10}/[^\s<>]+",
    ))
    .unwrap()
});

fn links(text: &str) -> Vec<String> {
    let text = PUNKT.replace_all(text, ".");
    LINK.captures_iter(&text)
        .filter(|c| {
            let m = c.get(0).unwrap();
            let Some(endung) = c.name("sicher") else {
                return true;
            };
            // „twitch.television“ ist keine .tv-Adresse, und eine Mailadresse kein Link
            let danach = text[m.end()..].chars().next();
            if danach.is_some_and(|z| z.is_alphanumeric() || z == '_' || z == '-') {
                return false;
            }
            if text[..m.start()].ends_with('@') {
                return false;
            }
            // „Nein.De…“: neuer Satz ohne Leerzeichen
            let e = endung.as_str();
            let davor = &text[m.start()..endung.start()];
            !(e.starts_with(char::is_uppercase)
                && e[1..].chars().any(char::is_lowercase)
                && davor.chars().any(char::is_lowercase))
        })
        .map(|c| {
            ohne_schema(c[0].trim_end_matches(['.', ',', '!', '?', ')', ']', ';', ':', '"', '\'']))
        })
        .collect()
}

/// Ist der Link erlaubt? `twitch.tv` erlaubt auch `clips.twitch.tv`, `twitch.tv/ich` nur diese Seite.
fn link_erlaubt(link: &str, seiten: &[String]) -> bool {
    let teilen = |s: &str| {
        let i = s.find(['/', '?', '#', ':', '\\']).unwrap_or(s.len());
        (s[..i].to_string(), s[i..].to_string())
    };
    let (host, pfad) = teilen(link);
    seiten.iter().any(|s| {
        let (h, p) = teilen(s);
        let h = h.trim_start_matches("*.");
        let host_ok = host == h || host.strip_suffix(h).is_some_and(|r| r.ends_with('.'));
        host_ok
            && (p.is_empty()
                || pfad
                    .strip_prefix(p.as_str())
                    .is_some_and(|r| r.is_empty() || r.starts_with(['/', '?', '#'])))
    })
}

fn ist_emoji(c: char) -> bool {
    matches!(c as u32,
        0x1F300..=0x1F3FA | 0x1F400..=0x1FAFF | 0x1F000..=0x1F2FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF)
}

/// Selbst nichts zu sehen: Hautton, Variante, unsichtbarer Verbinder
/// Zeichen ohne Breite. In ein Wort gesetzt sieht es für Zuschauer aus wie vorher, für Filter nicht.
fn ist_unsichtbar(c: char) -> bool {
    matches!(c as u32, 0x00AD | 0x034F | 0x061C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFEFF | 0xFFA0 | 0xE0000..=0xE0FFF)
}

fn ist_beiwerk(c: char) -> bool {
    matches!(c as u32, 0x1F3FB..=0x1F3FF | 0xFE00..=0xFE0F | 0x20E3) || ist_unsichtbar(c)
}

/// YouTube schickt eigene Emotes als `:name:` im Text
static YT_EMOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":[A-Za-z_][\w-]*:").unwrap());

struct Text {
    ganz: String,
    /// `ganz` ohne unsichtbare Zeichen
    sichtbar: String,
    /// ohne Emotes und Erwähnungen
    nur_text: String,
    emotes: usize,
}

impl Text {
    fn neu(text: &str, fragmente: &Value, youtube: bool) -> Self {
        let mut nur = String::new();
        let mut emotes = 0;
        match fragmente.as_array() {
            Some(l) if !l.is_empty() => {
                for f in l {
                    match f["type"].as_str() {
                        Some("emote") => emotes += 1,
                        Some("mention" | "cheermote") => {}
                        _ => nur.push_str(f["text"].as_str().unwrap_or("")),
                    }
                    nur.push(' ');
                }
            }
            _ => nur.push_str(text),
        }
        if youtube {
            emotes += YT_EMOTE.find_iter(&nur).count();
            nur = YT_EMOTE.replace_all(&nur, " ").into_owned();
        }
        // zusammengesetzte Emojis (Familie, Flagge) zählen einmal
        let (mut verbunden, mut flaggen) = (false, 0);
        for c in nur.chars() {
            if matches!(c as u32, 0x1F1E6..=0x1F1FF) {
                flaggen += 1;
            } else if ist_emoji(c) && !ist_beiwerk(c) && !verbunden {
                emotes += 1;
            }
            verbunden = c == '\u{200D}';
        }
        Text {
            ganz: text.to_string(),
            sichtbar: text.chars().filter(|c| !ist_unsichtbar(*c)).collect(),
            nur_text: nur,
            emotes: emotes + (flaggen + 1) / 2,
        }
    }

    /// Jedes Wort zählt einmal, damit „KEKW KEKW KEKW“ kein Geschrei ist.
    fn geschrei(&self, ab: i64, prozent: i64) -> bool {
        let mut da = HashSet::new();
        let (mut gross, mut alle) = (0i64, 0i64);
        for w in self.nur_text.split_whitespace() {
            if w.starts_with('@') || w.contains("://") || !da.insert(w) {
                continue;
            }
            for c in w.chars() {
                if c.is_uppercase() {
                    gross += 1;
                    alle += 1;
                } else if c.is_lowercase() {
                    alle += 1;
                }
            }
        }
        alle >= ab && gross * 100 >= alle * prozent
    }

    fn zeichen_spam(&self, max: i64) -> bool {
        let (mut vorher, mut lauf) = ('\0', 0);
        let (mut haufen, mut bild) = (0, 0);
        for c in self.nur_text.chars() {
            if c.is_whitespace() || ist_emoji(c) || ist_beiwerk(c) {
                (vorher, lauf) = ('\0', 0);
                continue;
            }
            // aufgetürmte Zusatzzeichen („Zalgo“)
            if matches!(c as u32, 0x0300..=0x036F | 0x0483..=0x0489 | 0x1AB0..=0x1AFF | 0x20D0..=0x20FF)
            {
                haufen += 1;
                continue;
            }
            // Bilder aus Rahmen-, Block- und Punktzeichen
            if matches!(c as u32, 0x2500..=0x25FF | 0x2800..=0x28FF) {
                bild += 1;
            }
            lauf = if c == vorher { lauf + 1 } else { 1 };
            vorher = c;
            if lauf >= max {
                return true;
            }
        }
        haufen >= 12 || bild >= 25
    }
}

/// Typische Werbe-Bots („Best viewers on …“). Eine Aufforderung und ein Ziel müssen zusammenkommen,
/// damit „ich hab die besten Viewer“ stehen bleibt.
fn werbe_bot(text: &str) -> bool {
    static WARE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"\b(?:best|cheap|cheapest|buy|top|free|real|get|become|promote|billige?|günstige?|kaufe?n?)\b.{0,40}\b(?:viewers?|followers?|primes|famous|channel|zuschauer|viewbots?|chatbots?)\b|\b(?:viewers?|followers?|zuschauer) kaufen\b",
        )
        .unwrap()
    });
    // auch auseinandergezogene Adressen wie „streamboo . com“
    static ZIEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[\w-]{3,}\s*[.,]\s*(?:com|ru|org|net|shop|store|xyz|online|pro|top|site|live|gg|io|cc|de)\b|\b(?:discord|telegram|bigfollows)\b").unwrap()
    });
    // gleich aussehende kyrillische Buchstaben und Akzente zurückübersetzen
    let glatt: String = PUNKT
        .replace_all(&text.to_lowercase(), ".")
        .chars()
        .filter(|c| !matches!(*c as u32, 0x0300..=0x036F) && !ist_beiwerk(*c))
        .map(|c| match c {
            'а' => 'a',
            'е' | 'ё' | 'é' | 'è' | 'ê' | 'ë' => 'e',
            'о' | 'ó' | 'ò' | 'ô' => 'o',
            'р' => 'p',
            'с' => 'c',
            'х' => 'x',
            'і' | 'í' | 'ì' | 'î' | 'ı' => 'i',
            'у' => 'y',
            'á' | 'à' | 'â' => 'a',
            'ѕ' => 's',
            'ԝ' => 'w',
            c => c,
        })
        .collect();
    WARE.is_match(&glatt) && (ZIEL.is_match(&glatt) || !links(&glatt).is_empty())
}

/// Prüfungen, die nur den Text brauchen. Gibt die ID des Filters zurück, der anschlägt.
fn inhalt(f: &Fertig, t: &Text, links_erlaubt: bool) -> Option<&'static str> {
    FILTER.into_iter().find(|id| {
        let Some(x) = f.filter(id) else { return false };
        match *id {
            "werbung" => werbe_bot(&t.ganz),
            "woerter" => f.woerter.as_ref().is_some_and(|r| {
                // auch mit ihnen, sonst fände man gesperrte zusammengesetzte Emojis nicht
                r.is_match(&t.sichtbar) || r.is_match(&t.ganz)
            }),
            "links" => {
                !links_erlaubt
                    && links(&t.sichtbar)
                        .iter()
                        .any(|l| !link_erlaubt(l, &f.seiten))
            }
            "gross" => t.geschrei(x.wert, x.wert2),
            "zeichen" => t.zeichen_spam(x.wert),
            "emotes" => t.emotes as i64 > x.wert,
            "laenge" => t.ganz.chars().count() as i64 > x.wert,
            _ => false,
        }
    })
}

// ---------- Gedächtnis ----------

#[derive(Default)]
struct Gast {
    nachrichten: VecDeque<(Instant, String)>,
    verstoesse: VecDeque<Instant>,
    timeout: Option<Instant>,
    zuletzt: Option<Instant>,
}

#[derive(Default)]
struct Stand {
    leute: HashMap<String, Gast>,
    /// `plattform:login` → bis wann Links erlaubt sind
    erlaubt: HashMap<String, Instant>,
    hinweis: Option<Instant>,
    verlauf: VecDeque<Value>,
    nummer: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Strafe {
    Loeschen,
    Timeout,
    /// Timeout läuft schon, nur noch aufräumen
    Nachzuegler,
}

impl Stand {
    /// Merkt sich die Nachricht und prüft auf Wiederholung und zu viele Nachrichten.
    fn takt(&mut self, f: &Fertig, wer: &str, text: &str, jetzt: Instant) -> Option<&'static str> {
        let her = |t: Instant| jetzt.saturating_duration_since(t);
        if self.leute.len() > 1000 {
            let alt = Duration::from_secs(f.e.merken_minuten as u64 * 60);
            self.leute
                .retain(|_, g| g.zuletzt.is_some_and(|t| her(t) < alt));
        }
        let norm = text
            .to_lowercase()
            .replace(ist_unsichtbar, "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let g = self.leute.entry(wer.to_string()).or_default();
        g.zuletzt = Some(jetzt);
        g.nachrichten.push_back((jetzt, norm.clone()));
        if g.nachrichten.len() > MAX_GEMERKT {
            g.nachrichten.pop_front();
        }
        let im = |sek: i64, x: &(Instant, String)| her(x.0) < Duration::from_secs(sek as u64);
        // kurze Zurufe („gg“) und Befehle darf man wiederholen
        if let Some(x) = f.filter("wiederholung")
            && norm.chars().count() >= 8
            && !norm.starts_with('!')
            && g.nachrichten
                .iter()
                .filter(|n| im(x.wert2, n) && n.1 == norm)
                .count() as i64
                >= x.wert
        {
            return Some("wiederholung");
        }
        if let Some(x) = f.filter("flut")
            && g.nachrichten.iter().filter(|n| im(x.wert2, n)).count() as i64 > x.wert
        {
            return Some("flut");
        }
        None
    }

    fn strafe(&mut self, e: &Einst, sofort: bool, wer: &str, jetzt: Instant) -> Strafe {
        let her = |t: Instant| jetzt.saturating_duration_since(t);
        let g = self.leute.entry(wer.to_string()).or_default();
        if g.timeout.is_some_and(|t| her(t) < TIMEOUT_NACHLAUF) {
            return Strafe::Nachzuegler;
        }
        let fenster = Duration::from_secs(e.merken_minuten as u64 * 60);
        g.verstoesse.retain(|t| her(*t) < fenster);
        g.verstoesse.push_back(jetzt);
        let genug = e.timeout_ab > 0 && g.verstoesse.len() as i64 >= e.timeout_ab;
        if sofort || genug {
            g.timeout = Some(jetzt);
            Strafe::Timeout
        } else {
            Strafe::Loeschen
        }
    }

    fn darf_links(&mut self, wer: &str, jetzt: Instant) -> bool {
        self.erlaubt.retain(|_, bis| *bis > jetzt);
        self.erlaubt.contains_key(wer)
    }
}

pub struct Schutz {
    c: Arc<Community>,
    fertig: Mutex<Arc<Fertig>>,
    stand: Mutex<Stand>,
}

struct Fall {
    nummer: u64,
    plattform: String,
    id: String,
    user_id: String,
    login: String,
    user: String,
    text: String,
    filter: &'static str,
    strafe: Strafe,
    hinweis: String,
    sekunden: i64,
}

/// `anna@youtube` → `anna`, die Plattform steht schon im Schlüssel
fn schluessel(plattform: &str, login: &str) -> String {
    let login = norm_login(login);
    let login = login
        .strip_suffix(&format!("@{plattform}"))
        .unwrap_or(&login);
    format!("{plattform}:{login}")
}

impl Schutz {
    /// Läuft in `Bus::publish`, also vor allen anderen. `false` = abfangen.
    fn pruefen(self: &Arc<Self>, ev: &Event) -> bool {
        let f = self.fertig.lock().clone();
        if !f.e.an || ev.is_echo() {
            return true;
        }
        let a = &ev.args;
        let ja = |k: &str| a.get(k) == Some(&json!(true));
        if ja("isTest") {
            return true;
        }
        let arg = |k: &str| a.get(k).map(value_to_text).unwrap_or_default();
        let plattform = ev.source.to_lowercase();
        let (login, text) = (arg("userName"), arg("message"));
        let wer = schluessel(&plattform, &login);
        if ja("isBroadcaster") || ja("isModerator") {
            self.erlauben(&f.e, &plattform, &text);
            return true;
        }
        let name = norm_login(&login);
        if (ja("isVip") && f.e.vips)
            || (ja("isSubscribed") && f.e.abos)
            || !ev.darf(Was::Schutz)
            || ja("sharedChatMod")
            || f.ausnahmen.contains(&name)
            || wer
                .split_once(':')
                .is_some_and(|(_, n)| f.ausnahmen.contains(n))
        {
            return true;
        }
        let jetzt = Instant::now();
        let t = Text::neu(
            &text,
            &ev.data["message"]["fragments"],
            plattform == "youtube",
        );
        let mut st = self.stand.lock();
        let takt = st.takt(&f, &wer, &text, jetzt);
        let darf = st.darf_links(&wer, jetzt);
        let Some(id) = inhalt(&f, &t, darf).or(takt) else {
            return true;
        };
        if plattform == "twitch" && self.bot_konto(&name) {
            return true;
        }
        let x = &f.e.filter[id];
        let strafe = if ev.fremd() {
            Strafe::Loeschen
        } else {
            st.strafe(&f.e, x.sofort, &wer, jetzt)
        };
        let mut hinweis = String::new();
        if f.e.hinweise
            && !ev.fremd()
            && strafe != Strafe::Nachzuegler
            && !x.hinweis.is_empty()
            && st
                .hinweis
                .is_none_or(|t| jetzt.saturating_duration_since(t) >= HINWEIS_ABSTAND)
        {
            st.hinweis = Some(jetzt);
            hinweis = fill(&x.hinweis, &[("user", arg("user"))]);
        }
        st.nummer += 1;
        let fall = Fall {
            nummer: st.nummer,
            id: arg("msgId"),
            user_id: arg("userId"),
            user: arg("user"),
            login,
            text,
            filter: id,
            strafe,
            hinweis,
            sekunden: f.e.timeout_sekunden,
            plattform,
        };
        st.verlauf.push_front(json!({
            "nummer": fall.nummer, "zeit": ev.timestamp, "plattform": fall.plattform,
            "user": fall.user, "login": fall.login, "text": fall.text, "filter": id,
            "timeout": strafe == Strafe::Timeout, "fehler": "",
        }));
        st.verlauf.truncate(VERLAUF);
        drop(st);
        let me = self.clone();
        self.c
            .core
            .spawn_task(async move { me.durchgreifen(fall).await });
        false
    }

    fn bot_konto(&self, login: &str) -> bool {
        self.c
            .core
            .status()
            .get("twitch")
            .and_then(|t| t["bot"]["login"].as_str())
            .is_some_and(|b| b.eq_ignore_ascii_case(login))
    }

    /// `!permit @name`
    fn erlauben(self: &Arc<Self>, e: &Einst, plattform: &str, text: &str) {
        let mut w = text.split_whitespace();
        let befehl = w.next().unwrap_or("").to_lowercase();
        if e.erlauben.is_empty() || befehl != e.erlauben || !e.filter["links"].an {
            return;
        }
        let Some(name) = w.next().map(|n| n.trim_start_matches('@').to_string()) else {
            return;
        };
        self.stand.lock().erlaubt.insert(
            schluessel(plattform, &name),
            Instant::now() + Duration::from_secs(e.erlauben_sekunden as u64),
        );
        let (me, plattform) = (self.clone(), plattform.to_string());
        let text = format!(
            "@{name} Du darfst jetzt {} Sekunden lang Links schreiben.",
            e.erlauben_sekunden
        );
        self.c.core.spawn_task(async move {
            me.c.say_von("Chat-Schutz", &plattform, &text).await;
        });
    }

    async fn durchgreifen(&self, f: Fall) {
        let core = &self.c.core;
        let mut fehler = Vec::new();
        let mut raus = false;
        if f.strafe == Strafe::Timeout {
            let r = core
                .call_op(
                    &format!("{}.timeout", f.plattform),
                    json!({ "user": f.login, "userId": f.user_id, "duration": f.sekunden, "reason": "Chat-Schutz" }),
                )
                .await;
            match r {
                Ok(_) => raus = true,
                Err(e) => fehler.push(format!("{e:#}")),
            }
        }
        // Twitch entfernt beim Timeout alle Nachrichten des Zuschauers selbst
        if !(raus && f.plattform == "twitch") {
            let op = format!("{}.deleteMessage", f.plattform);
            if let Err(e) = core.call_op(&op, json!({ "msgId": f.id })).await {
                fehler.push(format!("{e:#}"));
            }
        }
        fehler.dedup();
        if !fehler.is_empty() {
            let fehler = fehler.join(" · ");
            tracing::warn!("Chat-Schutz ({}): {fehler}", f.plattform);
            let mut st = self.stand.lock();
            if let Some(v) = st.verlauf.iter_mut().find(|v| v["nummer"] == f.nummer) {
                v["fehler"] = json!(fehler);
            }
        }
        if !f.hinweis.is_empty() {
            self.c
                .say_von("Chat-Schutz", &f.plattform, &f.hinweis)
                .await;
        }
        let mut a = args! {
            "user" => f.user, "userName" => f.login, "userId" => f.user_id, "message" => f.text,
            "filter" => f.filter, "timeout" => raus,
        };
        // Antworten einer Action gehen in den Chat, aus dem die Nachricht kam
        if f.plattform != "twitch" {
            a.insert("chatPlattform".into(), json!(f.plattform));
        }
        core.bus
            .publish(Event::new("ChatSchutz", "Blockiert", a).internal());
    }

    fn einst(&self) -> Einst {
        self.fertig.lock().e.clone()
    }

    fn liste(&self) -> Value {
        let mut v = json!({ "einst": self.einst(), "reihenfolge": FILTER });
        v["verlauf"] = json!(self.stand.lock().verlauf);
        v
    }

    /// Nur die übergebenen Felder ändern, bei den Filtern jedes für sich
    fn speichern(&self, v: &Value) -> Result<()> {
        let mut e = json!(self.einst());
        let Some(neu) = v.as_object() else {
            bail!("Einstellungen fehlen");
        };
        for (k, x) in neu {
            if k == "filter" {
                for (id, felder) in x.as_object().into_iter().flatten() {
                    for (feld, w) in felder.as_object().into_iter().flatten() {
                        e["filter"][id][feld] = w.clone();
                    }
                }
            } else {
                e[k] = x.clone();
            }
        }
        let f = Fertig::neu(serde_json::from_value(e)?);
        if !f.e.filter["woerter"].liste.is_empty() && f.woerter.is_none() {
            bail!("Die Liste der gesperrten Wörter ist zu groß oder ungültig");
        }
        self.c.core.store.set_setting(SETTINGS_KEY, &f.e)?;
        *self.fertig.lock() = Arc::new(f);
        Ok(())
    }

    /// Welcher Filter würde anschlagen? Auch, solange der Schutz aus ist.
    fn probe(&self, text: &str) -> Value {
        let f = self.fertig.lock().clone();
        json!({ "filter": inhalt(&f, &Text::neu(text, &Value::Null, false), false) })
    }
}

fn neu(c: &Arc<Community>) -> Arc<Schutz> {
    let e: Einst = c.core.store.setting(SETTINGS_KEY).unwrap_or_default();
    Arc::new(Schutz {
        c: c.clone(),
        fertig: Mutex::new(Arc::new(Fertig::neu(e))),
        stand: Mutex::default(),
    })
}

pub(crate) fn start(core: &CoreRef, c: &Arc<Community>) {
    let s = neu(c);
    let me = Arc::downgrade(&s);
    core.bus
        .waechter(move |ev| me.upgrade().is_none_or(|s| s.pruefen(ev)));
    let me = s.clone();
    core.register_op(
        "schutz.liste",
        "Chat-Schutz: Einstellungen und die zuletzt entfernten Nachrichten.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.liste()) }
        },
    );
    let me = s.clone();
    core.register_op(
        "schutz.speichern",
        "Chat-Schutz einstellen, auch nur einzelne Felder. {an?, vips?, abos?, ausnahmen?, hinweise?, timeoutAb?, timeoutSekunden?, merkenMinuten?, erlauben?, erlaubenSekunden?, filter?: {links: {an?, sofort?, hinweis?, wert?, wert2?, liste?}, …}}",
        move |_, v| {
            let me = me.clone();
            async move {
                me.speichern(&v)?;
                Ok(me.liste())
            }
        },
    );
    core.register_op(
        "schutz.probe",
        "Welcher Filter des Chat-Schutzes bei einem Text anschlägt. {text}",
        move |_, v| {
            let me = s.clone();
            async move { Ok(me.probe(&p(&v, "text"))) }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Text {
        Text::neu(s, &Value::Null, false)
    }

    #[test]
    fn links_finden() {
        for (text, soll) in [
            ("schau https://Evil.example/x!", "evil.example/x"),
            ("komm auf discord.gg/abc", "discord.gg/abc"),
            ("www.test.info", "test.info"),
            ("billig (dot) com", "billig.com"),
            ("t.me/kanal", "t.me/kanal"),
            ("https://twitch.tv@boese.com/a", "boese.com/a"),
            ("BESUCH SPAM.COM", "spam.com"),
        ] {
            assert_eq!(links(text), [soll], "{text}");
        }
        for text in [
            "hallo.wie gehts",
            "z.B. so",
            "Nein.De war gut",
            "3.5 Stunden",
            "ok...com",
            "twitch.television",
            "gut.es war schön",
            "und/oder",
            "ich@web.de",
            "streamer.bot",
        ] {
            assert!(links(text).is_empty(), "{text}: {:?}", links(text));
        }
    }

    #[test]
    fn links_erlauben() {
        let l = ["twitch.tv".to_string(), "youtube.com/@ich".to_string()];
        assert!(link_erlaubt("clips.twitch.tv/x", &l));
        assert!(link_erlaubt("youtube.com/@ich/videos", &l));
        assert!(!link_erlaubt("youtube.com/@ichnicht", &l));
        assert!(!link_erlaubt("nottwitch.tv", &l));
        assert!(!link_erlaubt("twitch.tv.boese.com", &l));
        assert!(!link_erlaubt("boese.com/twitch.tv", &l));
    }

    #[test]
    fn schreien() {
        assert!(t("WARUM MACHST DU DAS").geschrei(12, 70));
        assert!(t("ÜBERALL GRÖSSER ÄRGER").geschrei(12, 70));
        assert!(!t("Warum machst DU das").geschrei(12, 70));
        assert!(!t("KEKW KEKW KEKW KEKW").geschrei(12, 70));
        assert!(!t("GG WP").geschrei(12, 70));
        let teile = json!([{ "type": "emote", "text": "AREADOXLIEBEGROSS" }, { "type": "text", "text": " hallo" }]);
        assert!(!Text::neu("AREADOXLIEBEGROSS hallo", &teile, false).geschrei(12, 70));
    }

    #[test]
    fn zeichen_und_emotes() {
        assert!(t("aaaaaaaaaaaaaaaaaaaa").zeichen_spam(15));
        assert!(!t("jaaaaaaa!!!!").zeichen_spam(15));
        assert!(!t("😂😂😂😂😂😂😂😂😂😂😂😂😂😂😂😂").zeichen_spam(15));
        assert!(t("h̷̡̢̛̛̛a̷̡̢̛̛̛l̷̡̢̛̛̛").zeichen_spam(15));
        assert!(t(&"█░".repeat(20)).zeichen_spam(15));
        assert_eq!(t("😂 ❤️ 👨‍👩‍👧 👍🏽 🇩🇪").emotes, 5);
        assert_eq!(Text::neu("hi :lol: :_ich:", &Value::Null, true).emotes, 2);
    }

    #[test]
    fn unsichtbare_zeichen() {
        let mut e = Einst::default();
        for (id, eintrag) in [("woerter", "mist"), ("links", "twitch.tv")] {
            let x = e.filter.get_mut(id).unwrap();
            x.an = true;
            x.liste = vec![eintrag.into()];
        }
        let f = Fertig::neu(e);
        for (text, soll) in [
            ("so ein mi\u{200B}st", Some("woerter")),
            ("so ein m\u{AD}ist", Some("woerter")),
            ("komm auf disc\u{2060}ord.g\u{200C}g/abc", Some("links")),
            ("👨\u{200D}👩\u{200D}👧 hallo", None),
        ] {
            assert_eq!(inhalt(&f, &t(text), false), soll, "{text}");
        }
        let (mut st, jetzt) = (Stand::default(), Instant::now());
        assert_eq!(st.takt(&f, "a", "kauf mein zeug", jetzt), None);
        assert_eq!(st.takt(&f, "a", "kauf mein zeug \u{E0000}", jetzt), None);
        assert_eq!(
            st.takt(&f, "a", "kauf mein\u{200B} zeug", jetzt),
            Some("wiederholung")
        );
    }

    #[test]
    fn werbung() {
        assert!(werbe_bot(
            "Best viewers on streamboo .com ( remove the space )"
        ));
        assert!(werbe_bot("Cheар Viewеrs on https://cutt.ly/abc"));
        assert!(!werbe_bot("ich hab die besten Viewer"));
        assert!(!werbe_bot("best viewers ever"));
        assert!(!werbe_bot("ich würde nie follower kaufen"));
        assert!(!werbe_bot("youtube.com ist besser"));
    }

    #[test]
    fn gesperrte_woerter() {
        let mut e = Einst::default();
        e.filter.get_mut("woerter").unwrap().liste = vec![
            "doof*".into(),
            "böses  wort".into(),
            "*".into(),
            "a.b".into(),
        ];
        let r = Fertig::neu(e).woerter.unwrap();
        assert!(r.is_match("du DOOFKOPF!"));
        assert!(r.is_match("ein Böses Wort"));
        assert!(!r.is_match("kein doo f"));
        assert!(!r.is_match("axb"));
    }

    #[test]
    fn takt_und_strafe() {
        let f = Fertig::neu(Einst::default());
        let mut st = Stand::default();
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        assert_eq!(st.takt(&f, "a", "Kauf mein Zeug", s(0)), None);
        assert_eq!(st.takt(&f, "a", "kauf  mein zeug", s(9)), None);
        assert_eq!(st.takt(&f, "b", "kauf mein zeug", s(9)), None);
        assert_eq!(
            st.takt(&f, "a", "KAUF MEIN ZEUG", s(18)),
            Some("wiederholung")
        );
        assert_eq!(st.takt(&f, "a", "kauf mein zeug", s(60)), None);
        for i in 0..6 {
            assert_eq!(st.takt(&f, "c", &format!("nr {i}"), s(100)), None);
        }
        assert_eq!(st.takt(&f, "c", "nr 7", s(101)), Some("flut"));

        assert_eq!(st.strafe(&f.e, false, "a", s(0)), Strafe::Loeschen);
        assert_eq!(st.strafe(&f.e, false, "a", s(1)), Strafe::Loeschen);
        assert_eq!(st.strafe(&f.e, false, "a", s(2)), Strafe::Timeout);
        assert_eq!(st.strafe(&f.e, false, "a", s(3)), Strafe::Nachzuegler);
        assert_eq!(st.strafe(&f.e, false, "b", s(0)), Strafe::Loeschen);
        assert_eq!(st.strafe(&f.e, false, "b", s(700)), Strafe::Loeschen);
        assert_eq!(st.strafe(&f.e, true, "d", s(0)), Strafe::Timeout);
    }

    /// Vom Ereignis bis zum Löschen: Wer sieht was, und was geht an die Plattform?
    #[tokio::test]
    async fn abfangen() {
        let core = sb_core::Core::new(
            sb_core::config::Config::from_env(),
            sb_core::store::Store::in_memory().unwrap(),
        );
        let rufe = Arc::new(Mutex::new(Vec::<String>::new()));
        for op in [
            "twitch.deleteMessage",
            "twitch.timeout",
            "twitch.sendMessage",
            "kick.deleteMessage",
        ] {
            let r = rufe.clone();
            core.register_op(op, "", move |_, v| {
                r.lock()
                    .push(format!("{op} {}{}", p(&v, "msgId"), p(&v, "message")));
                async { Ok(Value::Null) }
            });
        }
        let c = Arc::new(Community {
            core: core.clone(),
            state: Default::default(),
        });
        start(&core, &c);
        let ev = |quelle: &str, wer: &str, text: &str, dazu: Value| {
            let mut a = args! { "user" => wer, "userName" => wer, "userId" => wer, "message" => text, "msgId" => format!("id-{wer}") };
            a.extend(dazu.as_object().unwrap().clone());
            Event::new(quelle, "ChatMessage", a)
        };
        let link = "schau evil.com";
        assert!(
            core.bus.publish(ev("Twitch", "anna", link, json!({}))),
            "aus"
        );
        core.call_op("schutz.speichern", json!({ "an": true }))
            .await
            .unwrap();
        for dazu in [
            "isModerator",
            "isBroadcaster",
            "isVip",
            "isTest",
            "isFromSharedChatGuest",
        ] {
            assert!(
                core.bus
                    .publish(ev("Twitch", "m", link, json!({ dazu: true }))),
                "{dazu}"
            );
        }
        assert!(!core.bus.publish(ev("Twitch", "anna", link, json!({}))));
        assert!(core.bus.publish(ev("Twitch", "anna", "hallo", json!({}))));
        assert!(!core.bus.publish(ev("Kick", "ben@kick", link, json!({}))));
        tokio::time::sleep(Duration::from_millis(100)).await;
        {
            let mut r = rufe.lock();
            assert!(
                r.contains(&"twitch.deleteMessage id-anna".to_string()),
                "{r:?}"
            );
            assert!(
                r.contains(&"kick.deleteMessage id-ben@kick".to_string()),
                "{r:?}"
            );
            assert_eq!(r.iter().filter(|x| x.contains("sendMessage")).count(), 1);
            r.clear();
        }
        // Stream Together: nur auf Wunsch, dann ohne Hinweis und Timeout
        let fremd = |dazu: Value| {
            let mut e = ev("Twitch", "fremd", link, dazu);
            e.args.insert("isFromSharedChatGuest".into(), json!(true));
            sb_core::gemeinsam::Regeln {
                schutz: true,
                ..Default::default()
            }
            .eintragen(&mut e);
            e
        };
        assert!(core.bus.publish(fremd(json!({ "sharedChatMod": true }))));
        for _ in 0..4 {
            assert!(!core.bus.publish(fremd(json!({}))));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        {
            let mut r = rufe.lock();
            assert_eq!(*r, vec!["twitch.deleteMessage id-fremd"; 4]);
            r.clear();
        }
        // !permit gilt für den genannten Zuschauer auf derselben Plattform
        let permit = ev(
            "Twitch",
            "mod",
            "!permit @Anna",
            json!({ "isModerator": true }),
        );
        assert!(core.bus.publish(permit));
        assert!(core.bus.publish(ev("Twitch", "anna", link, json!({}))));
        assert!(!core.bus.publish(ev("Twitch", "carl", link, json!({}))));
        // nur ein Feld ändern, der Rest bleibt
        let v = core
            .call_op(
                "schutz.speichern",
                json!({ "ausnahmen": ["@Carl"], "filter": { "links": { "sofort": true } } }),
            )
            .await
            .unwrap();
        assert_eq!(v["einst"]["filter"]["links"]["liste"][0], "clips.twitch.tv");
        assert!(core.bus.publish(ev("Twitch", "carl", link, json!({}))));
        rufe.lock().clear();
        assert!(!core.bus.publish(ev("Twitch", "dora", link, json!({}))));
        tokio::time::sleep(Duration::from_millis(100)).await;
        let r = rufe.lock();
        assert!(r.iter().any(|x| x.starts_with("twitch.timeout")), "{r:?}");
        assert!(!r.contains(&"twitch.deleteMessage id-dora".to_string()));
        assert_eq!(v["verlauf"].as_array().unwrap().len(), 7);
    }
}
