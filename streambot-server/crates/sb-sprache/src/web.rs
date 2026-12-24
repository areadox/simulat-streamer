//! Übersetzt ganze JavaScript- und HTML-Dateien beim ersten Aufruf: Die Dateien bleiben deutsch, die
//! englischen Texte stehen in einer Tabelle (`deutsch => englisch`, eine Zeile je Text).
//!
//! - Ein Text ist ein String ohne Tags oder ein Stück zwischen zwei Block-Tags, dazu die Attribute
//!   `title`, `placeholder`, `aria-label`, `alt` und `label`.
//! - `${…}` steht in der Tabelle als `{}`, im Englischen bei anderer Reihenfolge als `{1}`, `{2}` ….
//!   Strings innerhalb von `${…}` werden für sich übersetzt.
//! - `<b>`, `<i>`, `<code>`, `<br>`, `<a>` … gehören zum Text; Attribute lässt die Tabelle weg.
//! - Einzelne klein geschriebene Wörter (`aus`) gelten nur zwischen Tags, in Strings sind es meist Kennungen.
//! - Zeilen mit `!` am Anfang ersetzen vorab wörtlich im Quelltext (für Sonderfälle).

use std::collections::HashMap;

pub struct Tabelle {
    texte: HashMap<String, String>,
    roh: Vec<(String, String)>,
}

impl Tabelle {
    pub fn neu(inhalt: &str) -> Self {
        let mut t = Tabelle {
            texte: HashMap::new(),
            roh: Vec::new(),
        };
        for zeile in inhalt.lines().filter(|z| !z.starts_with('#')) {
            let Some((de, en)) = zeile.split_once(" => ") else {
                continue;
            };
            match de.strip_prefix('!') {
                Some(de) => t
                    .roh
                    .push((de.replace("\\n", "\n"), en.replace("\\n", "\n"))),
                None => {
                    // `\!` am Anfang: Text beginnt wirklich mit einem Ausrufezeichen
                    let de = de
                        .strip_prefix('\\')
                        .filter(|d| d.starts_with('!'))
                        .unwrap_or(de);
                    t.texte.insert(de.to_string(), en.to_string());
                }
            }
        }
        t
    }
}

const INLINE: &[&str] = &[
    "b", "i", "em", "strong", "code", "br", "a", "small", "kbd", "u",
];
const ATTRIBUTE: &[&str] = &["title", "placeholder", "aria-label", "alt", "label"];
/// Platzhalter für `${…}` während der Verarbeitung
const MARKE: u32 = 0xE000;

pub struct Uebersetzer<'a> {
    tab: &'a Tabelle,
    pub gesehen: Vec<String>,
    pub fehlt: Vec<String>,
}

fn marke(c: char) -> Option<usize> {
    let c = c as u32;
    (MARKE..0xF8FF).contains(&c).then(|| (c - MARKE) as usize)
}

impl<'a> Uebersetzer<'a> {
    pub fn neu(tab: &'a Tabelle) -> Self {
        Self {
            tab,
            gesehen: Vec::new(),
            fehlt: Vec::new(),
        }
    }

    pub fn datei(&mut self, name: &str, quelle: &str) -> String {
        let mut q = quelle.to_string();
        for (de, en) in &self.tab.roh {
            if q.contains(de.as_str()) {
                self.gesehen.push(format!("!{de}"));
                q = q.replace(de.as_str(), en);
            }
        }
        if name.ends_with(".html") {
            self.html(&q)
        } else {
            self.js(&q)
        }
    }

    /// Schlüssel eines Textstücks nachschlagen; Leerraum außen bleibt erhalten.
    fn text(&mut self, s: &str, sicher: bool) -> String {
        let kern = s.trim();
        if !kern
            .chars()
            .any(|c| c.is_alphabetic() && marke(c).is_none())
        {
            return s.to_string();
        }
        // Schlüssel bauen: Leerraum glätten, Marken → {}, Tags ohne Attribute
        let (mut key, mut marken, mut tags) = (String::new(), Vec::new(), Vec::new());
        let mut rest = kern;
        while let Some(c) = rest.chars().next() {
            if let Some(n) = marke(c) {
                marken.push(n);
                key.push_str("{}");
                rest = &rest[c.len_utf8()..];
            } else if c == '<' {
                let ende = tag_ende(rest);
                let tag = &rest[..ende];
                let name = tag_name(tag);
                if tag.starts_with("</") {
                    key.push_str(tag);
                } else {
                    tags.push(tag.to_string());
                    key.push_str(&format!("<{name}>"));
                }
                rest = &rest[ende..];
            } else {
                if c.is_whitespace() {
                    if !key.ends_with(' ') {
                        key.push(' ');
                    }
                } else {
                    key.push(c);
                }
                rest = &rest[c.len_utf8()..];
            }
        }
        // Einzelne klein geschriebene Wörter sind in Strings meist Kennungen ('aus', 'von'): nur zwischen Tags
        let kennung = !sicher && key.chars().all(|c| c.is_ascii_lowercase());
        let Some(en) = self.tab.texte.get(&key).filter(|_| !kennung) else {
            if sicher || verdaechtig(&key) {
                self.fehlt.push(key);
            }
            return s.to_string();
        };
        self.gesehen.push(key);
        // Marken und Tags wieder einsetzen
        let (mut aus, mut m, mut t) = (String::new(), 0, 0);
        let mut rest = en.as_str();
        while let Some(c) = rest.chars().next() {
            if let Some(r) = rest.strip_prefix("{}") {
                if let Some(n) = marken.get(m) {
                    aus.push(char::from_u32(MARKE + *n as u32).unwrap());
                }
                m += 1;
                rest = r;
                continue;
            }
            if c == '{'
                && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
                && rest.as_bytes().get(2) == Some(&b'}')
            {
                let n = marken[(rest.as_bytes()[1] - b'1') as usize];
                aus.push(char::from_u32(MARKE + n as u32).unwrap());
                rest = &rest[3..];
                continue;
            }
            if c == '<'
                && !rest.starts_with("</")
                && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic())
            {
                let ende = tag_ende(rest);
                aus.push_str(tags.get(t).map_or(&rest[..ende], |x| x.as_str()));
                t += 1;
                rest = &rest[ende..];
                continue;
            }
            aus.push(c);
            rest = &rest[c.len_utf8()..];
        }
        let vorn = &s[..s.len() - s.trim_start().len()];
        let hinten = &s[s.trim_end().len()..];
        format!("{vorn}{aus}{hinten}")
    }

    fn tag(&mut self, tag: &str) -> String {
        let mut aus = String::new();
        let mut rest = tag;
        'suche: while !rest.is_empty() {
            for a in ATTRIBUTE {
                for q in ['"', '\''] {
                    let vorn = format!(" {a}={q}");
                    if let Some(r) = rest.strip_prefix(vorn.as_str())
                        && let Some(e) = r.find(q)
                    {
                        aus.push_str(&vorn);
                        let wert = self.text(&r[..e], false);
                        aus.push_str(&wert);
                        aus.push(q);
                        rest = &r[e + 1..];
                        continue 'suche;
                    }
                }
            }
            let c = rest.chars().next().unwrap();
            aus.push(c);
            rest = &rest[c.len_utf8()..];
        }
        aus
    }

    /// Text mit Tags: an Block-Tags trennen.
    fn gemischt(&mut self, s: &str) -> String {
        let mut stuecke: Vec<(bool, String)> = Vec::new(); // (Block-Tag?, Inhalt)
        let mut text = String::new();
        let mut rest = s;
        while let Some(c) = rest.chars().next() {
            let ist_tag = c == '<'
                && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
            if !ist_tag {
                text.push(c);
                rest = &rest[c.len_utf8()..];
                continue;
            }
            let ende = if rest.starts_with("<!--") {
                rest.find("-->").map_or(rest.len(), |e| e + 3)
            } else {
                tag_ende(rest)
            };
            let tag = &rest[..ende];
            if INLINE.contains(&tag_name(tag).as_str()) {
                let t = self.tag(tag);
                text.push_str(&t);
            } else {
                stuecke.push((false, std::mem::take(&mut text)));
                let t = self.tag(tag);
                stuecke.push((true, t));
            }
            rest = &rest[ende..];
        }
        stuecke.push((false, text));
        let mehrere = stuecke.len() > 1;
        stuecke
            .into_iter()
            .map(|(tag, x)| if tag { x } else { self.umhuellt(&x, mehrere) })
            .collect()
    }

    /// Steht ein ganzes Stück in einem Inline-Tag, wird nur der Inhalt nachgeschlagen.
    fn umhuellt(&mut self, x: &str, sicher: bool) -> String {
        let k = x.trim();
        if k.starts_with('<') && k.ends_with('>') {
            let e = tag_ende(k);
            let zu = format!("</{}>", tag_name(&k[..e]));
            if k.ends_with(&zu) && k.matches(&zu).count() == 1 && k.len() > e + zu.len() {
                let vorn = &x[..x.len() - x.trim_start().len()];
                let hinten = &x[x.trim_end().len()..];
                let innen = self.umhuellt(&k[e..k.len() - zu.len()], true);
                return format!("{vorn}{}{innen}{zu}{hinten}", &k[..e]);
            }
        }
        self.text(x, sicher)
    }

    fn html(&mut self, s: &str) -> String {
        let (mut aus, mut rest) = (String::new(), s);
        // <script> und <style> getrennt behandeln
        loop {
            let naechste = ["<script", "<style"]
                .iter()
                .filter_map(|t| rest.find(t))
                .min();
            let Some(i) = naechste else { break };
            let a = i + rest[i..].find('>').unwrap() + 1;
            let zu = if rest[i..].starts_with("<script") {
                "</script>"
            } else {
                "</style>"
            };
            let e = a + rest[a..].find(zu).unwrap();
            let h = self.gemischt(&rest[..i]);
            aus.push_str(&h);
            aus.push_str(&rest[i..a]);
            if zu == "</script>" && !rest[i..a].contains("json") {
                let j = self.js(&rest[a..e]);
                aus.push_str(&j);
            } else {
                aus.push_str(&rest[a..e]);
            }
            aus.push_str(zu);
            rest = &rest[e + zu.len()..];
        }
        let h = self.gemischt(rest);
        aus.push_str(&h);
        aus
    }

    fn js(&mut self, s: &str) -> String {
        let b = s.as_bytes();
        let (mut aus, mut i, mut start) = (String::new(), 0, 0);
        let mut davor = b'('; // letztes Zeichen vor der Stelle (ohne Leerraum), für Regex-Erkennung
        while i < b.len() {
            match b[i] {
                b'/' if b.get(i + 1) == Some(&b'/') => {
                    i += s[i..].find('\n').unwrap_or(s.len() - i)
                }
                b'/' if b.get(i + 1) == Some(&b'*') => {
                    i += s[i..].find("*/").map_or(s.len() - i, |e| e + 2)
                }
                b'/' if b"(,=:[!&|?{};+\n".contains(&davor)
                    || s[..i].trim_end().ends_with("return") =>
                {
                    let mut klasse = false;
                    i += 1;
                    while b[i] != b'/' || klasse {
                        match b[i] {
                            b'\\' => i += 1,
                            b'[' => klasse = true,
                            b']' => klasse = false,
                            _ => {}
                        }
                        i += 1;
                    }
                    i += 1;
                    davor = b'a';
                }
                q @ (b'\'' | b'"') => {
                    let a = i + 1;
                    i = a;
                    while b[i] != q {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                    aus.push_str(&s[start..a]);
                    let neu = self.string(&s[a..i]);
                    // ein Anführungszeichen im Englischen darf den String nicht beenden
                    let mut vorher = ' ';
                    for c in neu.chars() {
                        if c == q as char && vorher != '\\' {
                            aus.push('\\');
                        }
                        aus.push(c);
                        vorher = c;
                    }
                    start = i;
                    i += 1;
                    davor = b'a';
                }
                b'`' => {
                    let a = i + 1;
                    aus.push_str(&s[start..a]);
                    let (mut text, mut teile) = (String::new(), Vec::new());
                    i = a;
                    let mut anfang = a;
                    while b[i] != b'`' {
                        if b[i] == b'\\' {
                            i += 2;
                        } else if b[i] == b'$' && b[i + 1] == b'{' {
                            text.push_str(&s[anfang..i]);
                            let e = ausdruck_ende(s, i + 2);
                            text.push(char::from_u32(MARKE + teile.len() as u32).unwrap());
                            let innen = self.js(&s[i + 2..e]);
                            teile.push(innen);
                            i = e + 1;
                            anfang = i;
                        } else {
                            i += 1;
                        }
                    }
                    text.push_str(&s[anfang..i]);
                    let neu = self.string(&text);
                    for c in neu.chars() {
                        match marke(c) {
                            Some(n) => aus.push_str(&format!("${{{}}}", teile[n])),
                            None => aus.push(c),
                        }
                    }
                    start = i;
                    i += 1;
                    davor = b'a';
                }
                c => {
                    if !c.is_ascii_whitespace() {
                        davor = c;
                    }
                    i += 1;
                }
            }
        }
        aus.push_str(&s[start..]);
        aus
    }

    fn string(&mut self, s: &str) -> String {
        if s.contains('<') || s.contains("=\"") {
            self.gemischt(s)
        } else {
            self.text(s, false)
        }
    }
}

/// Position der schließenden `}` eines `${…}`
fn ausdruck_ende(s: &str, mut i: usize) -> usize {
    let b = s.as_bytes();
    let mut tiefe = 0;
    loop {
        match b[i] {
            b'{' => tiefe += 1,
            b'}' if tiefe == 0 => return i,
            b'}' => tiefe -= 1,
            q @ (b'\'' | b'"') if b[i - 1] != b'\\' && !in_regex(b, i) => {
                i += 1;
                while b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'`' => {
                i += 1;
                while b[i] != b'`' {
                    if b[i] == b'\\' {
                        i += 1;
                    } else if b[i] == b'$' && b[i + 1] == b'{' {
                        i = ausdruck_ende(s, i + 2);
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Anführungszeichen direkt hinter `/` oder `[` gehört zu einem regulären Ausdruck (`/"/g`).
fn in_regex(b: &[u8], i: usize) -> bool {
    b[i - 1] == b'/' && b.get(i + 1) == Some(&b'/')
}

/// Länge eines Tags am Anfang von `s` (Anführungszeichen beachtet)
fn tag_ende(s: &str) -> usize {
    let mut q = None;
    for (i, c) in s.char_indices() {
        match (q, c) {
            (None, '>') => return i + 1,
            (None, '"' | '\'') => q = Some(c),
            (Some(x), c) if x == c => q = None,
            _ => {}
        }
    }
    s.len()
}

fn tag_name(tag: &str) -> String {
    tag.trim_start_matches(['<', '/'])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// Sieht ein nicht übersetzter Text nach Anzeige aus (und nicht nach Kennung oder CSS)?
fn verdaechtig(s: &str) -> bool {
    let ohne: String = s.replace("{}", " ");
    if ohne.chars().any(|c| "äöüßÄÖÜ„…→".contains(c)) {
        return true;
    }
    let k = ohne.trim();
    if k.contains(' ')
        && k.split(|c: char| !c.is_alphabetic()).any(|w| {
            [
                "und", "oder", "nicht", "der", "die", "das", "des", "dem", "den", "ist", "mit",
                "wie", "für", "von", "weitere", "im", "in", "bei", "als", "fehlt", "keine", "noch",
                "auf", "aus", "zu",
            ]
            .contains(&w)
        })
    {
        return true;
    }
    if [" von", "von "].contains(&ohne.as_str()) {
        return true;
    }
    k.split_whitespace().any(|w| {
        w.len() > 2
            && w.starts_with(|c: char| c.is_uppercase())
            && w[1..]
                .chars()
                .all(|c| c.is_lowercase() || ",.!?:-".contains(c))
    }) || (k.contains(' ')
        && k.split_whitespace().all(|w| {
            w.chars()
                .all(|c| c.is_alphabetic() || ".,!?:()".contains(c))
        }))
}
