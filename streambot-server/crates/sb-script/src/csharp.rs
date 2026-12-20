//! Übersetzt typische Streamer.bot-Skripte (C#) nach JavaScript.
//!
//! Das ist kein vollständiger C#-Compiler, sondern eine Übersetzung Token für
//! Token mit den Mustern, die in Streamer.bot-Skripten üblich sind: Variablen,
//! `CPH.TryGetArg(..., out ...)`, Strings mit `$"..."`, Schleifen, Listen,
//! String-Methoden, `Convert`/`int.Parse`, `Math`, `Thread.Sleep` …
//!
//! Was sich nicht sicher übersetzen lässt, landet in `warnings`. Nur wenn es
//! keine Warnungen gibt und QuickJS den Code fehlerfrei einliest, ist `ok`
//! gesetzt; dann kann der Schritt gleich eingeschaltet werden.

use sb_core::sbimport::CsTranslation;
use std::collections::{BTreeSet, HashMap, HashSet};

// ---------------------------------------------------------------- Tokens

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum K {
    Ws,
    Comment,
    Ident,
    Num,
    Str,
    Punct,
}

#[derive(Clone, Debug)]
struct T {
    k: K,
    s: String,
}

fn t(k: K, s: impl Into<String>) -> T {
    T { k, s: s.into() }
}
fn p(s: &str) -> T {
    t(K::Punct, s)
}
fn id(s: &str) -> T {
    t(K::Ident, s)
}
fn sp() -> T {
    t(K::Ws, " ")
}

impl T {
    fn is(&self, s: &str) -> bool {
        matches!(self.k, K::Punct | K::Ident) && self.s == s
    }
    fn sig(&self) -> bool {
        !matches!(self.k, K::Ws | K::Comment)
    }
}

const PUNCT3: [&str; 4] = ["??=", "<<=", "...", "!=="];
const PUNCT2: [&str; 20] = [
    "?.", "??", "=>", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "%=",
    "&=", "|=", "^=", "::",
];

/// C#-Text in Tokens zerlegen. Strings kommen schon als JavaScript heraus.
fn lex(src: &str, w: &mut Warn) -> Vec<T> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            let st = i;
            while i < c.len() && c[i].is_whitespace() {
                i += 1;
            }
            out.push(t(K::Ws, c[st..i].iter().collect::<String>()));
        } else if ch == '/' && at(i + 1) == '/' {
            let st = i;
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            out.push(t(K::Comment, c[st..i].iter().collect::<String>()));
        } else if ch == '/' && at(i + 1) == '*' {
            let st = i;
            i += 2;
            while i < c.len() && !(c[i] == '*' && at(i + 1) == '/') {
                i += 1;
            }
            i = (i + 2).min(c.len());
            out.push(t(K::Comment, c[st..i].iter().collect::<String>()));
        } else if ch == '#' && line_start(&c, i) {
            let st = i;
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            let line: String = c[st..i].iter().collect();
            out.push(t(K::Comment, format!("// {line}")));
        } else if ch == '"' && at(i + 1) == '"' && at(i + 2) == '"' {
            // Raw-String (C# 11) – selten
            let st = i;
            i += 3;
            while i < c.len() && !(c[i] == '"' && at(i + 1) == '"' && at(i + 2) == '"') {
                i += 1;
            }
            i = (i + 3).min(c.len());
            let inner: String = c[(st + 3).min(i)..i.saturating_sub(3).max(st + 3)]
                .iter()
                .collect();
            out.push(t(K::Str, js_string(inner.trim_matches('\n'))));
        } else if (ch == '$' || ch == '@')
            && (at(i + 1) == '"' || (at(i + 1) == '$' || at(i + 1) == '@') && at(i + 2) == '"')
        {
            let (interp, verbatim, start) = match (ch, at(i + 1)) {
                ('$', '"') => (true, false, i + 2),
                ('@', '"') => (false, true, i + 2),
                _ => (true, true, i + 3),
            };
            let (tok, next) = if interp {
                lex_interpolated(&c, start, verbatim, w)
            } else {
                let (text, next) = read_verbatim(&c, start);
                (t(K::Str, js_string(&text)), next)
            };
            out.push(tok);
            i = next;
        } else if ch == '"' {
            let st = i;
            i += 1;
            while i < c.len() && c[i] != '"' && c[i] != '\n' {
                if c[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(c.len());
            out.push(t(K::Str, c[st..i].iter().collect::<String>()));
        } else if ch == '\'' {
            let st = i;
            i += 1;
            while i < c.len() && c[i] != '\'' && c[i] != '\n' {
                if c[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(c.len());
            let inner: String = c[(st + 1).min(i)..i.saturating_sub(1).max(st + 1)]
                .iter()
                .collect();
            let inner = if inner == "\"" {
                "\\\"".to_string()
            } else {
                inner.replace("\\'", "'")
            };
            out.push(t(K::Str, format!("\"{inner}\"")));
        } else if ch.is_ascii_digit() || (ch == '.' && at(i + 1).is_ascii_digit()) {
            let st = i;
            if ch == '0' && matches!(at(i + 1), 'x' | 'X' | 'b' | 'B') {
                i += 2;
                while i < c.len() && (c[i].is_ascii_hexdigit() || c[i] == '_') {
                    i += 1;
                }
            } else {
                while i < c.len()
                    && (c[i].is_ascii_digit()
                        || c[i] == '_'
                        || (c[i] == '.' && at(i + 1).is_ascii_digit())
                        || (matches!(c[i], 'e' | 'E')
                            && (at(i + 1).is_ascii_digit() || matches!(at(i + 1), '+' | '-'))))
                {
                    if matches!(c[i], 'e' | 'E') {
                        i += 1;
                    }
                    i += 1;
                }
            }
            let num: String = c[st..i].iter().filter(|x| **x != '_').collect();
            while i < c.len()
                && matches!(
                    c[i],
                    'f' | 'F' | 'd' | 'D' | 'm' | 'M' | 'l' | 'L' | 'u' | 'U'
                )
            {
                i += 1;
            }
            out.push(t(K::Num, num));
        } else if ch.is_alphabetic()
            || ch == '_'
            || (ch == '@' && (at(i + 1).is_alphabetic() || at(i + 1) == '_'))
        {
            if ch == '@' {
                i += 1;
            }
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(t(K::Ident, c[st..i].iter().collect::<String>()));
        } else {
            let rest: String = c[i..(i + 3).min(c.len())].iter().collect();
            let op = PUNCT3
                .iter()
                .chain(PUNCT2.iter())
                .find(|o| rest.starts_with(**o))
                .map(|o| o.to_string())
                .unwrap_or_else(|| ch.to_string());
            i += op.chars().count();
            // `x?\n.Trim()` → `?.`
            if op == "."
                && let Some(q) = out.iter().rposition(|t: &T| t.sig())
                && out[q].is("?")
                && out[q + 1..].iter().all(|t| t.k == K::Ws)
            {
                let ws: Vec<T> = out.split_off(q + 1);
                out.pop();
                out.extend(ws);
                out.push(p("?."));
                continue;
            }
            out.push(p(&op));
        }
    }
    out
}

fn line_start(c: &[char], i: usize) -> bool {
    let mut j = i;
    while j > 0 {
        j -= 1;
        if c[j] == '\n' {
            return true;
        }
        if !c[j].is_whitespace() {
            return false;
        }
    }
    true
}

fn read_verbatim(c: &[char], mut i: usize) -> (String, usize) {
    let mut s = String::new();
    while i < c.len() {
        if c[i] == '"' {
            if c.get(i + 1) == Some(&'"') {
                s.push('"');
                i += 2;
                continue;
            }
            return (s, i + 1);
        }
        s.push(c[i]);
        i += 1;
    }
    (s, i)
}

/// Inhalt als JavaScript-String mit doppelten Anführungszeichen.
fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// `$"Hallo {name}"` → `` `Hallo ${name}` ``
fn lex_interpolated(c: &[char], mut i: usize, verbatim: bool, w: &mut Warn) -> (T, usize) {
    let mut out = String::from("`");
    while i < c.len() {
        let ch = c[i];
        if ch == '"' {
            if verbatim && c.get(i + 1) == Some(&'"') {
                out.push('"');
                i += 2;
                continue;
            }
            i += 1;
            break;
        }
        if !verbatim && ch == '\n' {
            break;
        }
        if ch == '{' && c.get(i + 1) == Some(&'{') {
            out.push('{');
            i += 2;
        } else if ch == '}' && c.get(i + 1) == Some(&'}') {
            out.push('}');
            i += 2;
        } else if ch == '{' {
            // Ausdruck bis zur passenden Klammer (Strings und Klammern beachten)
            let st = i + 1;
            let (mut depth, mut j) = (0i32, st);
            let mut colon = None;
            while j < c.len() {
                match c[j] {
                    '"' | '\'' => {
                        let q = c[j];
                        j += 1;
                        while j < c.len() && c[j] != q {
                            if c[j] == '\\' {
                                j += 1;
                            }
                            j += 1;
                        }
                    }
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' => depth -= 1,
                    '}' if depth == 0 => break,
                    '}' => depth -= 1,
                    ':' | ',' if depth == 0 && colon.is_none() => {
                        // `?:` gehört zum Ausdruck, `::` gibt es hier nicht
                        let expr: String = c[st..j].iter().collect();
                        if !(c[j] == ':' && expr.contains('?')) {
                            colon = Some(j);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            let expr: String = c[st..colon.unwrap_or(j)].iter().collect();
            let fmt: String = colon
                .map(|k| c[k + 1..j].iter().collect())
                .unwrap_or_default();
            let mut code = translate_expr(&expr, w);
            if let Some(k) = colon {
                code = apply_format(&code, c[k], &fmt, w);
            }
            out.push_str("${");
            out.push_str(&code);
            out.push('}');
            i = (j + 1).min(c.len());
        } else if ch == '`' {
            out.push_str("\\`");
            i += 1;
        } else if ch == '$' && c.get(i + 1) == Some(&'{') {
            out.push_str("\\$");
            i += 1;
        } else if ch == '\\' {
            if verbatim {
                out.push_str("\\\\");
                i += 1;
            } else {
                out.push('\\');
                if let Some(n) = c.get(i + 1) {
                    out.push(*n);
                }
                i += 2;
            }
        } else if ch == '\n' {
            out.push('\n');
            i += 1;
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out.push('`');
    (t(K::Str, out), i)
}

/// Formatangabe in `{x:F2}` / `{x,5}` umsetzen.
fn apply_format(code: &str, sep: char, fmt: &str, w: &mut Warn) -> String {
    let f = fmt.trim();
    let simple = code
        .chars()
        .all(|c| c.is_alphanumeric() || "_.[]\"".contains(c));
    let wrap = if simple {
        code.to_string()
    } else {
        format!("({code})")
    };
    if sep == ':' {
        let up = f.to_ascii_uppercase();
        let digits = |s: &str| s.parse::<usize>().ok();
        if let Some(rest) = up.strip_prefix('F').or_else(|| up.strip_prefix('N'))
            && let Some(n) = if rest.is_empty() {
                Some(2)
            } else {
                digits(rest)
            }
        {
            return format!("{wrap}.toFixed({n})");
        }
        if !f.is_empty() && f.chars().all(|c| c == '0' || c == '#' || c == '.') {
            let n = f.split('.').nth(1).map(|d| d.len()).unwrap_or(0);
            return format!("Number({code}).toFixed({n})");
        }
        if up == "D" || up == "G" {
            return code.to_string();
        }
    }
    w.add(format!(
        "Formatangabe „{{…{sep}{f}}}“ wurde weggelassen – bitte prüfen"
    ));
    code.to_string()
}

// ---------------------------------------------------------------- Warnungen

#[derive(Default)]
struct Warn {
    list: Vec<String>,
}

impl Warn {
    fn add(&mut self, s: impl Into<String>) {
        let s = s.into();
        if !self.list.contains(&s) {
            self.list.push(s);
        }
    }
}

// ---------------------------------------------------------------- Hilfen

const TYPE_WORDS: [&str; 20] = [
    "string", "int", "long", "short", "byte", "uint", "ulong", "ushort", "sbyte", "double",
    "float", "decimal", "bool", "object", "char", "var", "dynamic", "void", "String", "Object",
];
const NOT_TYPES: [&str; 30] = [
    "return", "throw", "new", "await", "yield", "goto", "case", "else", "do", "typeof", "sizeof",
    "in", "is", "as", "out", "ref", "break", "continue", "using", "if", "while", "for", "foreach",
    "switch", "try", "catch", "finally", "lock", "default", "const",
];
const MODIFIERS: [&str; 15] = [
    "public",
    "private",
    "protected",
    "internal",
    "static",
    "async",
    "override",
    "virtual",
    "sealed",
    "new",
    "extern",
    "unsafe",
    "partial",
    "readonly",
    "abstract",
];

fn next_sig(v: &[T], i: usize) -> usize {
    let mut j = i;
    while j < v.len() && !v[j].sig() {
        j += 1;
    }
    j
}

fn prev_sig(v: &[T], i: usize) -> Option<usize> {
    let mut j = i;
    while j > 0 {
        j -= 1;
        if v[j].sig() {
            return Some(j);
        }
    }
    None
}

fn is_s(v: &[T], i: usize, s: &str) -> bool {
    v.get(i).is_some_and(|x| x.is(s))
}

/// Index der passenden schließenden Klammer zu `v[i]`.
fn matching(v: &[T], i: usize) -> usize {
    let (open, close) = match v[i].s.as_str() {
        "(" => ("(", ")"),
        "[" => ("[", "]"),
        "{" => ("{", "}"),
        "<" => ("<", ">"),
        _ => return i,
    };
    let mut depth = 0;
    for (j, x) in v.iter().enumerate().skip(i) {
        if x.k != K::Punct {
            continue;
        }
        if x.s == open {
            depth += 1;
        } else if x.s == close {
            depth -= 1;
            if depth == 0 {
                return j;
            }
        }
    }
    v.len().saturating_sub(1)
}

/// Endet bei `v[i]` ein Typ (`int`, `List<string>`, `string[]`, `Foo.Bar?`)?
/// Gibt den Index nach dem Typ zurück.
fn parse_type(v: &[T], i: usize) -> Option<usize> {
    let mut j = next_sig(v, i);
    if v.get(j)?.k != K::Ident || NOT_TYPES.contains(&v[j].s.as_str()) {
        return None;
    }
    j += 1;
    loop {
        let k = next_sig(v, j);
        if is_s(v, k, ".") && v.get(next_sig(v, k + 1)).is_some_and(|x| x.k == K::Ident) {
            j = next_sig(v, k + 1) + 1;
        } else {
            break;
        }
    }
    let k = next_sig(v, j);
    if is_s(v, k, "<") {
        // Generika: nur Typnamen, Kommas, Punkte, [] und ? erlaubt
        let mut depth = 0;
        let mut m = k;
        while m < v.len() {
            let x = &v[m];
            match x.k {
                K::Ws | K::Ident => {}
                K::Punct if x.s == "<" => depth += 1,
                K::Punct if x.s == ">" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                K::Punct if [",", ".", "[", "]", "?", "(", ")"].contains(&x.s.as_str()) => {}
                _ => return None,
            }
            m += 1;
        }
        if m >= v.len() {
            return None;
        }
        j = m + 1;
    }
    loop {
        let k = next_sig(v, j);
        if is_s(v, k, "?") && !is_s(v, next_sig(v, k + 1), "?") {
            // `int? x` – aber nicht `a ? b : c`
            let n = next_sig(v, k + 1);
            if v.get(n).is_some_and(|x| x.k == K::Ident)
                && v.get(next_sig(v, n + 1)).is_some_and(|x| {
                    [";", "=", ",", ")"].contains(&x.s.as_str()) && x.k == K::Punct
                })
            {
                j = k + 1;
                continue;
            }
            break;
        }
        if is_s(v, k, "[") && is_s(v, next_sig(v, k + 1), "]") {
            j = next_sig(v, k + 1) + 1;
            continue;
        }
        break;
    }
    Some(j)
}

fn type_text(v: &[T]) -> String {
    v.iter().filter(|x| x.sig()).map(|x| x.s.as_str()).collect()
}

/// Typ → Umwandlung für `CPH.TryGetArg(name, typ)`.
fn conv_kind(ty: &str) -> &'static str {
    match ty.trim_end_matches('?') {
        "int" | "long" | "short" | "byte" | "uint" | "ulong" | "ushort" | "Int32" | "Int64" => {
            "int"
        }
        "double" | "float" | "decimal" | "Double" | "Single" | "Decimal" => "double",
        "bool" | "Boolean" => "bool",
        "string" | "String" => "string",
        _ => "",
    }
}

fn is_int_type(ty: &str) -> bool {
    conv_kind(ty) == "int"
}

/// Argumentliste `( a, b )` ab `v[i]` (= `(`) in Teile zerlegen.
fn split_args(v: &[T], open: usize, close: usize) -> Vec<Vec<T>> {
    split_list(v, open, close, false)
}

/// Wie `split_args`, aber `<…>` (Typen in Parameterlisten) zählt als Klammer.
fn split_list(v: &[T], open: usize, close: usize, angle: bool) -> Vec<Vec<T>> {
    let mut parts = vec![Vec::new()];
    let mut depth = 0;
    for x in &v[open + 1..close] {
        if x.k == K::Punct {
            match x.s.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "<" if angle => depth += 1,
                ">" if angle => depth -= 1,
                "," if depth == 0 => {
                    parts.push(Vec::new());
                    continue;
                }
                _ => {}
            }
        }
        parts.last_mut().unwrap().push(x.clone());
    }
    if parts.len() == 1 && parts[0].iter().all(|x| !x.sig()) {
        return Vec::new();
    }
    parts
}

fn trim(v: &[T]) -> Vec<T> {
    let a = v.iter().position(|x| x.sig()).unwrap_or(v.len());
    let b = v.iter().rposition(|x| x.sig()).map(|x| x + 1).unwrap_or(a);
    v[a..b.max(a)].to_vec()
}

fn text(v: &[T]) -> String {
    v.iter().map(|x| x.s.as_str()).collect()
}

/// Einfacher Ausdruck (Name, Feld, Aufruf) – braucht keine Klammern.
fn simple(v: &[T]) -> bool {
    let v = trim(v);
    let mut depth = 0;
    for x in &v {
        match x.k {
            K::Ws => {
                if depth == 0 {
                    return false;
                }
            }
            K::Punct => match x.s.as_str() {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                "." | "?." => {}
                _ if depth == 0 => return false,
                _ => {}
            },
            _ => {}
        }
    }
    true
}

fn paren(v: Vec<T>) -> Vec<T> {
    if simple(&v) {
        trim(&v)
    } else {
        let mut o = vec![p("(")];
        o.extend(trim(&v));
        o.push(p(")"));
        o
    }
}

fn lexed(s: &str) -> Vec<T> {
    lex(s, &mut Warn::default())
}

// ---------------------------------------------------------------- Übersetzer

struct Tr<'a> {
    w: &'a mut Warn,
    /// bekannte Variablentypen (für Dictionary, Zähler …)
    types: HashMap<String, String>,
    /// Namen, die am Funktionsanfang schon mit `let` angelegt sind
    hoisted: HashSet<String>,
    /// selbst angelegte Namen (für die Prüfung auf unbekannte Bezeichner)
    declared: BTreeSet<String>,
    /// Klassen, die nur Daten enthalten (werden zu einfachen Objekten)
    data_classes: HashSet<String>,
}

impl<'a> Tr<'a> {
    fn new(w: &'a mut Warn) -> Self {
        Tr {
            w,
            types: HashMap::new(),
            hoisted: HashSet::new(),
            declared: BTreeSet::new(),
            data_classes: HashSet::new(),
        }
    }

    /// Anweisungen/Ausdrücke übersetzen.
    fn rw(&mut self, v: &[T]) -> Vec<T> {
        self.rw_from(v, true)
    }

    fn rw_from(&mut self, v: &[T], start: bool) -> Vec<T> {
        let mut o: Vec<T> = Vec::new();
        let mut i = 0;
        let mut stmt = start;
        let mut case_label = false;
        while i < v.len() {
            let x = &v[i];
            if !x.sig() {
                o.push(x.clone());
                i += 1;
                continue;
            }
            let was_stmt = stmt;
            stmt = false;
            // ---- Anweisungsanfang: Deklarationen, lokale Funktionen
            if was_stmt && let Some(n) = self.declaration(v, i, &mut o) {
                // nach einer lokalen Funktion beginnt wieder eine Anweisung
                stmt = o.iter().rev().find(|x| x.sig()).is_some_and(|x| x.is("}"));
                i = n;
                continue;
            }
            if x.k == K::Punct {
                match x.s.as_str() {
                    "{" if prev_sig(v, i).is_some_and(|q| v[q].is("=")) => {
                        // string[] a = { "x", "y" } / Dictionary d = { {"a", 1} }
                        let close = matching(v, i);
                        let parts = split_args(v, i, close);
                        let dict = parts.iter().any(|pt| {
                            let pt = trim(pt);
                            pt.first().is_some_and(|f| f.is("{")) || pt.iter().any(|x| x.is("="))
                        });
                        i = if dict {
                            self.dict_init(v, i, &mut o)
                        } else {
                            self.list_init(v, i, &mut o)
                        };
                        continue;
                    }
                    "{" | "}" | ";" => stmt = true,
                    ":" if case_label => {
                        stmt = true;
                        case_label = false;
                    }
                    "(" if self.is_cast(v, i) => {
                        i = self.cast(v, i, &mut o);
                        continue;
                    }
                    "!" if prev_sig(v, i)
                        .is_some_and(|q| v[q].k == K::Ident || v[q].is(")") || v[q].is("]"))
                        && v.get(next_sig(v, i + 1)).is_some_and(|n| {
                            [".", ")", ";", ",", "[", "?."].contains(&n.s.as_str())
                                && n.k == K::Punct
                        }) =>
                    {
                        // `x!.y` (null-forgiving) → `x.y`
                        i += 1;
                        continue;
                    }
                    "::" => self.w.add("„::“ gibt es in JavaScript nicht"),
                    "." | "?." => {
                        if let Some(n) = self.member(v, i, &mut o) {
                            i = n;
                            continue;
                        }
                    }
                    _ => {}
                }
                o.push(x.clone());
                i += 1;
                continue;
            }
            if x.k != K::Ident {
                o.push(x.clone());
                i += 1;
                continue;
            }
            let n1 = next_sig(v, i + 1);
            // benannte Argumente: f(name: wert) → f(wert)
            if is_s(v, n1, ":")
                && !case_label
                && prev_sig(v, i).map_or(!start, |q| v[q].is("(") || v[q].is(","))
            {
                i = n1 + 1;
                continue;
            }
            match x.s.as_str() {
                "case" | "default" if was_stmt => {
                    case_label = true;
                    if x.s == "default" && is_s(v, n1, "(") {
                        // default(int)
                        let close = matching(v, n1);
                        let ty = type_text(&v[n1 + 1..close]);
                        o.push(t(
                            K::Num,
                            if conv_kind(&ty) == "int" || conv_kind(&ty) == "double" {
                                "0"
                            } else {
                                "null"
                            },
                        ));
                        i = close + 1;
                        continue;
                    }
                }
                "default" => {
                    o.push(id("null"));
                    i += 1;
                    continue;
                }
                "else" | "do" | "try" | "finally" => stmt = true,
                "await" | "async" => {
                    i = next_sig(v, i + 1);
                    continue;
                }
                "this" if is_s(v, n1, ".") => {
                    i = next_sig(v, n1 + 1);
                    continue;
                }
                "foreach" if is_s(v, n1, "(") => {
                    i = self.foreach(v, n1, &mut o);
                    continue;
                }
                "using" if is_s(v, n1, "(") => {
                    // using (var x = …) { … } → { let x = …; … }
                    let close = matching(v, n1);
                    let head = self.rw(&v[n1 + 1..close]);
                    let b = next_sig(v, close + 1);
                    let end = if is_s(v, b, "{") {
                        matching(v, b)
                    } else {
                        skip_member(v, b).saturating_sub(1)
                    };
                    let inner_start = if is_s(v, b, "{") { b + 1 } else { b };
                    let inner_end = if is_s(v, b, "{") { end } else { end + 1 };
                    o.push(p("{"));
                    o.push(sp());
                    o.extend(trim(&head));
                    o.push(p(";"));
                    let body = self.rw(&v[inner_start..inner_end.min(v.len())]);
                    if !is_s(v, b, "{") {
                        o.push(sp());
                    }
                    o.extend(body);
                    if !is_s(v, b, "{") {
                        o.push(sp());
                    }
                    o.push(p("}"));
                    i = end + 1;
                    stmt = true;
                    continue;
                }
                "using" if was_stmt => {
                    // using var x = …;
                    i = n1;
                    stmt = true;
                    continue;
                }
                "for" if is_s(v, n1, "(") => {
                    o.push(x.clone());
                    o.extend(v[i + 1..n1].iter().cloned());
                    o.push(p("("));
                    i = n1 + 1;
                    stmt = true;
                    continue;
                }
                "lock" if is_s(v, n1, "(") => {
                    i = next_sig(v, matching(v, n1) + 1);
                    stmt = true;
                    continue;
                }
                "catch" => {
                    o.push(x.clone());
                    if is_s(v, n1, "(") {
                        let close = matching(v, n1);
                        let inner: Vec<&T> = v[n1 + 1..close].iter().filter(|t| t.sig()).collect();
                        if let Some(name) = inner.last().filter(|_| {
                            inner.len() >= 2 && inner.iter().all(|t| t.k == K::Ident || t.is("."))
                        }) {
                            o.push(sp());
                            o.push(p("("));
                            o.push(id(&name.s));
                            o.push(p(")"));
                            self.declared.insert(name.s.clone());
                        }
                        i = close + 1;
                        if is_s(v, next_sig(v, i), "when") {
                            self.w.add("„catch … when“ wird nicht übernommen");
                        }
                    } else {
                        i += 1;
                    }
                    continue;
                }
                "is" => {
                    // is null / is not null
                    if is_s(v, n1, "null") {
                        o.push(p("=="));
                        i = n1;
                        continue;
                    }
                    let n2 = next_sig(v, n1 + 1);
                    if is_s(v, n1, "not") && is_s(v, n2, "null") {
                        o.push(p("!="));
                        i = n2;
                        continue;
                    }
                    self.w
                        .add("„is“-Prüfungen auf Typen gibt es in JavaScript nicht");
                }
                "as" => {
                    if let Some(mut e) = parse_type(v, i + 1) {
                        if is_s(v, next_sig(v, e), "?")
                            && !is_s(v, next_sig(v, next_sig(v, e) + 1), "?")
                        {
                            let q = next_sig(v, e);
                            // `as bool?` – aber nicht `as X ? a : b`
                            let n = next_sig(v, q + 1);
                            if v.get(n)
                                .is_none_or(|t| t.is(")") || t.is(";") || t.is("??") || t.is(","))
                            {
                                e = q + 1;
                            }
                        }
                        i = e;
                        // Leerzeichen davor entfernen
                        while o.last().is_some_and(|t| t.k == K::Ws) {
                            o.pop();
                        }
                        continue;
                    }
                }
                "goto" => self.w.add("„goto“ gibt es in JavaScript nicht"),
                "switch" if !is_s(v, n1, "(") => self
                    .w
                    .add("switch-Ausdrücke (x switch { … }) bitte von Hand umbauen"),
                "when" if case_label => self.w.add("„case … when“ bitte von Hand umbauen"),
                "nameof" if is_s(v, n1, "(") => {
                    let close = matching(v, n1);
                    let last = v[n1 + 1..close]
                        .iter()
                        .rev()
                        .find(|t| t.k == K::Ident)
                        .map(|t| t.s.clone())
                        .unwrap_or_default();
                    o.push(t(K::Str, js_string(&last)));
                    i = close + 1;
                    continue;
                }
                "new" => {
                    i = self.new_expr(v, i, &mut o);
                    continue;
                }
                "out" | "ref" => {
                    if x.s == "out" {
                        self.w
                            .add("„out“-Parameter gibt es in JavaScript nicht – bitte prüfen");
                    }
                    i = n1;
                    continue;
                }
                _ => {}
            }
            // statische .NET-Aufrufe: Convert.ToInt32(…), string.IsNullOrEmpty(…), Math.Max(…) …
            if is_s(v, n1, ".")
                && let Some(n) = self.static_call(v, i, &mut o)
            {
                i = n;
                continue;
            }
            o.push(x.clone());
            i += 1;
        }
        o
    }

    /// `Typ name = …` / `var a, b;` / `const int x = 5;` / lokale Funktion.
    fn declaration(&mut self, v: &[T], i: usize, o: &mut Vec<T>) -> Option<usize> {
        let mut j = i;
        let mut kw = "let";
        if is_s(v, j, "const") {
            kw = "const";
            j = next_sig(v, j + 1);
        }
        while v.get(j).is_some_and(|x| x.is("static") || x.is("readonly")) {
            j = next_sig(v, j + 1);
        }
        let te = parse_type(v, j)?;
        let n = next_sig(v, te);
        let name = v.get(n).filter(|x| x.k == K::Ident)?;
        if NOT_TYPES.contains(&name.s.as_str()) || ["in", "is", "as"].contains(&name.s.as_str()) {
            return None;
        }
        let after = next_sig(v, n + 1);
        let mut ty = type_text(&v[j..te]);
        let a = v.get(after)?;
        if ty == "var" && a.is("=") {
            // var x = new Dictionary<…>() → Typ merken
            let nw = next_sig(v, after + 1);
            if is_s(v, nw, "new")
                && let Some(e) = parse_type(v, nw + 1)
            {
                ty = type_text(&v[next_sig(v, nw + 1)..e]);
            }
        }
        if a.is("(") {
            // lokale Funktion: Typ Name(params) { … } / => …;
            if TYPE_WORDS.contains(&ty.as_str())
                || ty.chars().next().is_some_and(|c| c.is_uppercase())
                || ty.contains('<')
            {
                let close = matching(v, after);
                let body = next_sig(v, close + 1);
                if is_s(v, body, "{") || is_s(v, body, "=>") {
                    return Some(self.function(&name.s, &ty, v, after, close, body, o));
                }
            }
            return None;
        }
        if !(a.is("=") || a.is(";") || a.is(",") || a.is(")")) {
            return None;
        }
        self.types.insert(name.s.clone(), ty.clone());
        self.declared.insert(name.s.clone());
        if self.hoisted.contains(&name.s) {
            // schon oben angelegt → nur zuweisen
            if a.is(";") {
                return Some(after + 1);
            }
            return Some(n);
        }
        o.push(id(kw));
        o.push(sp());
        // weitere Namen in `int a = 1, b = 2;` merken
        let mut depth = 0;
        let mut k = after;
        while k < v.len() {
            let x = &v[k];
            if x.k == K::Punct {
                match x.s.as_str() {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth -= 1,
                    ";" if depth == 0 => break,
                    "," if depth == 0 => {
                        let m = next_sig(v, k + 1);
                        if let Some(nm) = v.get(m).filter(|t| t.k == K::Ident) {
                            self.declared.insert(nm.s.clone());
                            self.types.insert(nm.s.clone(), ty.clone());
                        }
                    }
                    _ => {}
                }
                if depth < 0 {
                    break;
                }
            }
            k += 1;
        }
        Some(n)
    }

    /// Funktion (Methode oder lokal) übersetzen; gibt den Index danach zurück.
    #[allow(clippy::too_many_arguments)]
    fn function(
        &mut self,
        name: &str,
        ret: &str,
        v: &[T],
        open: usize,
        close: usize,
        body: usize,
        o: &mut Vec<T>,
    ) -> usize {
        let name = if name == "Execute" { "execute" } else { name };
        self.declared.insert(name.to_string());
        let params = self.params(v, open, close);
        o.push(id("function"));
        o.push(sp());
        o.push(id(name));
        o.push(p("("));
        o.extend(params);
        o.push(p(")"));
        o.push(sp());
        if is_s(v, body, "=>") {
            // Ausdruck bis zum `;`
            let mut k = body + 1;
            let mut depth = 0;
            while k < v.len() {
                let x = &v[k];
                if x.k == K::Punct {
                    match x.s.as_str() {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth -= 1,
                        ";" if depth == 0 => break,
                        _ => {}
                    }
                }
                k += 1;
            }
            let saved = std::mem::take(&mut self.hoisted);
            let expr = self.rw_from(&v[body + 1..k], false);
            self.hoisted = saved;
            o.push(p("{"));
            o.push(sp());
            if ret != "void" {
                o.push(id("return"));
                o.push(sp());
            }
            o.extend(trim(&expr));
            o.push(p(";"));
            o.push(sp());
            o.push(p("}"));
            return k + 1;
        }
        let end = matching(v, body);
        let inner = &v[body + 1..end];
        // out-Variablen vorab anlegen (C# erlaubt sie im ganzen Block)
        let outs = out_vars(inner);
        let saved = std::mem::replace(&mut self.hoisted, outs.iter().cloned().collect());
        o.push(p("{"));
        if !outs.is_empty() {
            let indent = inner
                .iter()
                .find(|x| x.k == K::Ws && x.s.contains('\n'))
                .map(|x| x.s.rsplit('\n').next().unwrap_or("").to_string())
                .unwrap_or_else(|| "  ".into());
            o.push(t(K::Ws, format!("\n{indent}")));
            o.push(id("let"));
            o.push(sp());
            for (n, name) in outs.iter().enumerate() {
                if n > 0 {
                    o.push(p(","));
                    o.push(sp());
                }
                o.push(id(name));
                self.declared.insert(name.clone());
            }
            o.push(p(";"));
        }
        let b = self.rw(inner);
        o.extend(b);
        o.push(p("}"));
        self.hoisted = saved;
        end + 1
    }

    /// Parameterliste ohne Typen: `(string a, int b = 5)` → `a, b = 5`
    fn params(&mut self, v: &[T], open: usize, close: usize) -> Vec<T> {
        let mut o = Vec::new();
        for (n, part) in split_list(v, open, close, true).into_iter().enumerate() {
            let part = trim(&part);
            let eq = part.iter().position(|x| x.is("="));
            let head = &part[..eq.unwrap_or(part.len())];
            let Some(name) = head.iter().rev().find(|x| x.k == K::Ident) else {
                continue;
            };
            if head.iter().any(|x| x.is("out") || x.is("ref")) {
                self.w
                    .add("Methoden mit „out“/„ref“-Parametern bitte von Hand umbauen");
            }
            if n > 0 {
                o.push(p(","));
                o.push(sp());
            }
            o.push(id(&name.s));
            self.declared.insert(name.s.clone());
            let ty: String = head
                .iter()
                .filter(|x| x.sig() && x.s != name.s)
                .map(|x| x.s.as_str())
                .collect();
            self.types.insert(name.s.clone(), ty);
            if let Some(e) = eq {
                o.push(sp());
                o.push(p("="));
                let rest = self.rw_from(&part[e + 1..], false);
                o.extend(rest);
            }
        }
        o
    }

    /// `foreach (Typ x in liste)` → `for (const x of liste)`
    fn foreach(&mut self, v: &[T], open: usize, o: &mut Vec<T>) -> usize {
        let close = matching(v, open);
        let inner = &v[open + 1..close];
        let Some(pos) = inner.iter().position(|x| x.is("in")) else {
            self.w.add("foreach ohne „in“ nicht verstanden");
            o.extend(v[open - 1..=close].iter().cloned());
            return close + 1;
        };
        let head: Vec<&T> = inner[..pos].iter().filter(|x| x.sig()).collect();
        let src = self.rw_from(&inner[pos + 1..], false);
        let src_t = trim(&src);
        o.push(id("for"));
        o.push(sp());
        o.push(p("("));
        o.push(id("const"));
        o.push(sp());
        let ty: String = head
            .iter()
            .take(head.len().saturating_sub(1))
            .map(|x| x.s.as_str())
            .collect();
        if head.len() >= 2 && head[head.len() - 2].is(")") {
            // var (a, b) – Dekonstruktion
            self.w.add("foreach mit „(a, b)“ bitte prüfen");
        }
        let name = head
            .last()
            .map(|x| x.s.clone())
            .unwrap_or_else(|| "item".into());
        self.declared.insert(name.clone());
        self.types.insert(name.clone(), ty.clone());
        o.push(id(&name));
        o.push(sp());
        o.push(id("of"));
        o.push(sp());
        let src_name = text(&src_t);
        let is_dict = ty.starts_with("KeyValuePair")
            || self
                .types
                .get(&src_name)
                .is_some_and(|t| t.contains("Dictionary"));
        if is_dict {
            o.extend(lexed("Object.entries("));
            o.extend(src_t);
            o.extend(lexed(").map(([Key, Value]) => ({ Key, Value }))"));
        } else {
            o.extend(src_t);
        }
        o.push(p(")"));
        close + 1
    }

    fn is_cast(&self, v: &[T], i: usize) -> bool {
        let Some(e) = parse_type(v, i + 1) else {
            return false;
        };
        let c = next_sig(v, e);
        if !is_s(v, c, ")") {
            return false;
        }
        let ty = type_text(&v[i + 1..e]);
        // davor darf kein Name/Aufruf stehen: f(x) ist kein Cast
        if let Some(q) = prev_sig(v, i)
            && (v[q].k == K::Ident && !["return", "case", "in", "else"].contains(&v[q].s.as_str())
                || v[q].is(")")
                || v[q].is("]"))
        {
            return false;
        }
        let n = next_sig(v, c + 1);
        let Some(nx) = v.get(n) else { return false };
        let operand = matches!(nx.k, K::Ident | K::Num | K::Str) || nx.is("(");
        let builtin = TYPE_WORDS.contains(&ty.trim_end_matches('?'));
        operand
            && (builtin
                || (ty.chars().next().is_some_and(|c| c.is_uppercase()) && nx.k == K::Ident)
                || builtin && nx.is("!"))
    }

    /// `(int)x` → `Math.trunc(x)`, `(string)x` → `x`
    fn cast(&mut self, v: &[T], i: usize, o: &mut Vec<T>) -> usize {
        let e = parse_type(v, i + 1).unwrap_or(i + 1);
        let ty = type_text(&v[i + 1..e]);
        let c = next_sig(v, e);
        let start = next_sig(v, c + 1);
        let end = operand_end(v, start);
        let inner = self.rw_from(&v[start..end], false);
        if is_int_type(&ty) {
            o.extend(lexed("Math.trunc("));
            o.extend(trim(&inner));
            o.push(p(")"));
        } else {
            o.extend(inner);
        }
        end
    }

    /// `new …`
    fn new_expr(&mut self, v: &[T], i: usize, o: &mut Vec<T>) -> usize {
        let n1 = next_sig(v, i + 1);
        // new[] { … } / new() …
        if is_s(v, n1, "[") {
            let c = matching(v, n1);
            let b = next_sig(v, c + 1);
            if is_s(v, b, "{") {
                return self.list_init(v, b, o);
            }
        }
        // anonymes Objekt: new { a = 1 }
        if is_s(v, n1, "{") {
            return self.dict_init(v, n1, o);
        }
        let Some(te) = parse_type(v, n1) else {
            o.push(v[i].clone());
            return i + 1;
        };
        let ty = type_text(&v[n1..te]);
        let base = ty.split('<').next().unwrap_or("").to_string();
        let mut k = next_sig(v, te);
        // Array: new string[3] / new int[] { … }
        if is_s(v, k, "[") {
            let c = matching(v, k);
            let size = trim(&v[k + 1..c]);
            let b = next_sig(v, c + 1);
            if is_s(v, b, "{") {
                return self.list_init(v, b, o);
            }
            if !size.is_empty() {
                let sz = self.rw_from(&size, false);
                let fill = match conv_kind(&base) {
                    "int" | "double" => "0",
                    "bool" => "false",
                    _ => "null",
                };
                o.extend(lexed("new Array("));
                o.extend(trim(&sz));
                o.extend(lexed(&format!(").fill({fill})")));
                return c + 1;
            }
        }
        if ty.ends_with("[]") && is_s(v, k, "{") {
            return self.list_init(v, k, o);
        }
        let mut call_args: Option<(usize, usize)> = None;
        if is_s(v, k, "(") {
            let c = matching(v, k);
            call_args = Some((k, c));
            k = next_sig(v, c + 1);
        }
        let has_init = is_s(v, k, "{");
        match base.as_str() {
            "List" | "IList" | "Collection" | "ArrayList" => {
                if has_init {
                    return self.list_init(v, k, o);
                }
                // new List<string>(andere) → [...andere]
                if let Some((a, c)) = call_args {
                    let args = split_args(v, a, c);
                    if let Some(first) = args.first()
                        && !first.iter().all(|x| x.k == K::Num || !x.sig())
                    {
                        let inner = self.rw_from(first, false);
                        o.extend(lexed("[..."));
                        o.extend(trim(&inner));
                        o.push(p("]"));
                        return c + 1;
                    }
                }
                o.extend(lexed("[]"));
                return call_args.map(|(_, c)| c + 1).unwrap_or(te);
            }
            "Dictionary" | "IDictionary" | "SortedDictionary" | "ConcurrentDictionary" => {
                if has_init {
                    return self.dict_init(v, k, o);
                }
                o.extend(lexed("{}"));
                return call_args.map(|(_, c)| c + 1).unwrap_or(te);
            }
            "Random" => {
                o.extend(lexed("new Random()"));
                return call_args.map(|(_, c)| c + 1).unwrap_or(te);
            }
            "DateTime" => {
                o.extend(lexed("new Date"));
                if let Some((a, c)) = call_args {
                    let args = self.rw_from(&v[a..=c], false);
                    o.extend(args);
                    self.w
                        .add("new DateTime(…) bitte prüfen (Monate zählen in JavaScript ab 0)");
                    return c + 1;
                }
                o.extend(lexed("()"));
                return te;
            }
            b if b == "Exception" || b.ends_with("Exception") => {
                o.extend(lexed("new Error"));
                if let Some((a, c)) = call_args {
                    let args = self.rw_from(&v[a..=c], false);
                    o.extend(args);
                    return c + 1;
                }
                o.extend(lexed("()"));
                return te;
            }
            _ => {}
        }
        if has_init {
            // new Foo { A = 1, B = 2 } → { A: 1, B: 2 }
            if !self.data_classes.contains(&base) {
                self.w.add(format!(
                    "„new {base} {{ … }}“ als einfaches Objekt übernommen – bitte prüfen"
                ));
            }
            return self.dict_init(v, k, o);
        }
        // sonst so lassen (Prüfung auf unbekannte Namen meldet es)
        o.push(v[i].clone());
        o.push(sp());
        o.push(id(&base));
        if let Some((a, c)) = call_args {
            let args = self.rw_from(&v[a..=c], false);
            o.extend(args);
            return c + 1;
        }
        te
    }

    /// `{ a, b }` → `[a, b]`
    fn list_init(&mut self, v: &[T], open: usize, o: &mut Vec<T>) -> usize {
        let close = matching(v, open);
        let inner = self.rw_from(&v[open + 1..close], false);
        o.push(p("["));
        o.extend(inner);
        o.push(p("]"));
        close + 1
    }

    /// `{ {"a", 1}, ["b"] = 2 }` → `{ ["a"]: 1, ["b"]: 2 }`
    fn dict_init(&mut self, v: &[T], open: usize, o: &mut Vec<T>) -> usize {
        let close = matching(v, open);
        o.push(p("{"));
        let mut n = 0;
        for part in split_args(v, open, close) {
            let part = trim(&part);
            if part.is_empty() {
                continue;
            }
            if n > 0 {
                o.push(p(","));
            }
            n += 1;
            o.push(sp());
            if part[0].is("{") {
                let c = matching(&part, 0);
                let kv = split_args(&part, 0, c);
                if kv.len() == 2 {
                    let key = self.rw_from(&kv[0], false);
                    let val = self.rw_from(&kv[1], false);
                    o.push(p("["));
                    o.extend(trim(&key));
                    o.push(p("]"));
                    o.push(p(":"));
                    o.push(sp());
                    o.extend(trim(&val));
                    continue;
                }
            }
            if let Some(eq) = part.iter().position(|x| x.is("=")) {
                let key = self.rw_from(&part[..eq], false);
                let val = self.rw_from(&part[eq + 1..], false);
                o.extend(trim(&key));
                o.push(p(":"));
                o.push(sp());
                o.extend(trim(&val));
                continue;
            }
            self.w.add("Dictionary-Startwerte nicht verstanden");
        }
        o.push(sp());
        o.push(p("}"));
        close + 1
    }

    /// Statische Aufrufe auf .NET-Typen.
    fn static_call(&mut self, v: &[T], i: usize, o: &mut Vec<T>) -> Option<usize> {
        let cls = v[i].s.as_str();
        let dot = next_sig(v, i + 1);
        let mi = next_sig(v, dot + 1);
        let m = v.get(mi).filter(|x| x.k == K::Ident)?.s.clone();
        let mut after = next_sig(v, mi + 1);
        // Generika am Methodennamen entfernen: GetGlobalVar<int>(…)
        let mut generic = String::new();
        if is_s(v, after, "<")
            && let Some(e) = parse_type_args(v, after)
        {
            generic = type_text(&v[after + 1..e - 1]);
            after = next_sig(v, e);
        }
        let call = is_s(v, after, "(");
        let (args, close) = if call {
            let c = matching(v, after);
            let a: Vec<Vec<T>> = split_args(v, after, c);
            (a, c)
        } else {
            (Vec::new(), mi)
        };
        let end = close + 1;
        let mut a: Vec<Vec<T>> = Vec::new();
        let rw_args = |me: &mut Self| -> Vec<Vec<T>> {
            args.iter().map(|x| trim(&me.rw_from(x, false))).collect()
        };

        let emit = |o: &mut Vec<T>, s: &str| o.extend(lexed(s));
        let is_str_cls = cls == "string" || cls == "String";
        match (cls, m.as_str()) {
            ("CPH", _) => {
                if call && m == "TryGetArg" && args.len() == 2 {
                    return Some(self.try_get_arg(v, i, &args, close, o));
                }
                if !generic.is_empty() && m != "GetGlobalVar" && m != "GetTwitchUserVar" {
                    // nichts weiter
                }
                emit(o, &format!("CPH.{m}"));
                if call {
                    a = rw_args(self);
                    push_call(o, &a);
                    return Some(end);
                }
                return Some(mi + 1);
            }
            ("Convert", "ToInt32" | "ToInt64" | "ToInt16" | "ToByte" | "ToUInt32") if call => {
                a = rw_args(self);
                emit(o, "parseInt");
                push_call(o, &a[..a.len().min(1)]);
            }
            ("Convert", "ToDouble" | "ToSingle" | "ToDecimal") if call => {
                a = rw_args(self);
                emit(o, "parseFloat");
                push_call(o, &a[..a.len().min(1)]);
            }
            ("Convert", "ToString") if call => {
                a = rw_args(self);
                emit(o, "String");
                push_call(o, &a[..a.len().min(1)]);
            }
            ("Convert", "ToBoolean") if call => {
                a = rw_args(self);
                emit(o, "(String");
                push_call(o, &a[..a.len().min(1)]);
                emit(o, ".toLowerCase() === \"true\")");
            }
            ("int" | "long" | "short" | "Int32" | "Int64", "Parse") if call => {
                a = rw_args(self);
                emit(o, "parseInt");
                push_call(o, &a[..a.len().min(1)]);
            }
            ("double" | "float" | "decimal" | "Double" | "Single" | "Decimal", "Parse") if call => {
                a = rw_args(self);
                emit(o, "parseFloat");
                push_call(o, &a[..a.len().min(1)]);
            }
            (
                "int" | "long" | "short" | "Int32" | "Int64" | "double" | "float" | "decimal"
                | "Double",
                "TryParse",
            ) if call && args.len() == 2 => {
                let name = out_name(&args[1])?;
                a = vec![trim(&self.rw_from(&args[0], false))];
                let f = if ["int", "long", "short", "Int32", "Int64"].contains(&cls) {
                    "parseInt"
                } else {
                    "parseFloat"
                };
                emit(o, &format!("!isNaN({name} = {f}("));
                o.extend(a[0].clone());
                emit(o, "))");
            }
            ("int" | "Int32", "MaxValue") => emit(o, "2147483647"),
            ("int" | "Int32", "MinValue") => emit(o, "-2147483648"),
            (_, "IsNullOrEmpty") if is_str_cls && call => {
                a = rw_args(self);
                o.push(p("!"));
                o.extend(paren(a.first().cloned().unwrap_or_default()));
            }
            (_, "IsNullOrWhiteSpace") if is_str_cls && call => {
                a = rw_args(self);
                emit(o, "!String(");
                o.extend(a.first().cloned().unwrap_or_default());
                emit(o, " ?? \"\").trim()");
            }
            (_, "Join") if is_str_cls && call && args.len() >= 2 => {
                a = rw_args(self);
                if a.len() > 2 {
                    o.push(p("["));
                    for (n, x) in a[1..].iter().enumerate() {
                        if n > 0 {
                            emit(o, ", ");
                        }
                        o.extend(x.clone());
                    }
                    o.push(p("]"));
                } else {
                    o.extend(paren(a[1].clone()));
                }
                emit(o, ".join");
                push_call(o, &a[..1]);
            }
            (_, "Concat") if is_str_cls && call => {
                a = rw_args(self);
                o.push(p("("));
                for (n, x) in a.iter().enumerate() {
                    if n > 0 {
                        emit(o, " + ");
                    }
                    o.extend(x.clone());
                }
                o.push(p(")"));
            }
            (_, "Format") if is_str_cls && call && !args.is_empty() => {
                a = rw_args(self);
                let f = &a[0];
                if f.len() == 1 && f[0].k == K::Str && f[0].s.starts_with('"') {
                    o.push(t(K::Str, format_template(&f[0].s, &a[1..], self.w)));
                } else {
                    self.w
                        .add("string.Format mit variablem Text bitte von Hand umbauen");
                    emit(o, "String");
                    push_call(o, &a);
                }
            }
            (_, "Empty") if is_str_cls => emit(o, "\"\""),
            ("Math", _) => {
                a = rw_args(self);
                let js = match m.as_str() {
                    "Ceiling" => "ceil".to_string(),
                    "Truncate" => "trunc".to_string(),
                    "PI" | "E" => m.clone(),
                    "Round" if a.len() == 2 => {
                        emit(o, "Number(");
                        o.extend(paren(a[0].clone()));
                        emit(o, ".toFixed(");
                        o.extend(a[1].clone());
                        emit(o, "))");
                        return Some(end);
                    }
                    "Clamp" if a.len() == 3 => {
                        emit(o, "Math.min(Math.max(");
                        o.extend(a[0].clone());
                        emit(o, ", ");
                        o.extend(a[1].clone());
                        emit(o, "), ");
                        o.extend(a[2].clone());
                        emit(o, ")");
                        return Some(end);
                    }
                    _ => {
                        let mut s = m.clone();
                        s[..1].make_ascii_lowercase();
                        s
                    }
                };
                emit(o, &format!("Math.{js}"));
                if call {
                    push_call(o, &a);
                } else {
                    return Some(mi + 1);
                }
            }
            ("Thread", "Sleep") | ("Task", "Delay") if call => {
                a = rw_args(self);
                emit(o, "CPH.Wait");
                push_call(o, &a);
                // .Wait() / .GetAwaiter().GetResult() danach entfällt
                return Some(skip_waits(v, end));
            }
            ("Console", "WriteLine" | "Write") if call => {
                a = rw_args(self);
                emit(o, "CPH.LogInfo");
                push_call(o, &a);
            }
            ("DateTime", "Now" | "UtcNow") if !call => emit(o, "new Date()"),
            ("DateTimeOffset", "Now" | "UtcNow") if !call => {
                // DateTimeOffset.UtcNow.ToUnixTimeSeconds()
                let d = next_sig(v, end);
                let m2 = next_sig(v, d + 1);
                let c2 = next_sig(v, m2 + 1);
                if is_s(v, d, ".") && is_s(v, c2, "(") {
                    let close2 = matching(v, c2);
                    match v[m2].s.as_str() {
                        "ToUnixTimeMilliseconds" => {
                            emit(o, "Date.now()");
                            return Some(close2 + 1);
                        }
                        "ToUnixTimeSeconds" => {
                            emit(o, "Math.floor(Date.now() / 1000)");
                            return Some(close2 + 1);
                        }
                        _ => {}
                    }
                }
                emit(o, "new Date()");
            }
            ("Platform", _) if !call => emit(o, &js_string(&m.to_lowercase())),
            ("Environment", "NewLine") => emit(o, "\"\\n\""),
            ("JsonConvert", "SerializeObject") if call => {
                a = rw_args(self);
                emit(o, "JSON.stringify");
                push_call(o, &a[..a.len().min(1)]);
            }
            ("JsonConvert", "DeserializeObject") | ("JObject" | "JArray" | "JToken", "Parse")
                if call =>
            {
                a = rw_args(self);
                emit(o, "JSON.parse");
                push_call(o, &a[..a.len().min(1)]);
            }
            ("Regex", "IsMatch") if call && args.len() >= 2 => {
                a = rw_args(self);
                emit(o, "new RegExp(");
                o.extend(a[1].clone());
                emit(o, ").test(");
                o.extend(a[0].clone());
                o.push(p(")"));
            }
            ("Regex", "Replace") if call && args.len() >= 3 => {
                a = rw_args(self);
                o.extend(paren(a[0].clone()));
                emit(o, ".replace(new RegExp(");
                o.extend(a[1].clone());
                emit(o, ", \"g\"), ");
                o.extend(a[2].clone());
                o.push(p(")"));
            }
            ("Regex", "Escape") if call => {
                a = rw_args(self);
                o.extend(paren(a.first().cloned().unwrap_or_default()));
                emit(o, ".replace(/[.*+?^${}()|[\\]\\\\]/g, \"\\\\$&\")");
            }
            _ => return None,
        }
        let _ = a;
        Some(end)
    }

    /// `CPH.TryGetArg("x", out string v)`
    fn try_get_arg(
        &mut self,
        v: &[T],
        i: usize,
        args: &[Vec<T>],
        close: usize,
        o: &mut Vec<T>,
    ) -> usize {
        let key = trim(&self.rw_from(&args[0], false));
        let outp: Vec<&T> = args[1].iter().filter(|x| x.sig()).collect();
        let name = outp.last().map(|x| x.s.clone()).unwrap_or_default();
        let ty: String = if outp.len() > 2 {
            outp[1..outp.len() - 1]
                .iter()
                .map(|x| x.s.as_str())
                .collect()
        } else {
            String::new()
        };
        if outp.len() > 2 {
            self.types.insert(name.clone(), ty.clone());
        }
        let kind = conv_kind(&ty);
        let mut call = vec![id("CPH"), p("."), id("TryGetArg"), p("(")];
        call.extend(key);
        if !kind.is_empty() {
            call.push(p(","));
            call.push(sp());
            call.push(t(K::Str, format!("\"{kind}\"")));
        }
        call.push(p(")"));
        // als eigene Anweisung: einfache Zuweisung
        let stmt_start =
            prev_sig(v, i).is_none_or(|q| v[q].is(";") || v[q].is("{") || v[q].is("}"));
        let after = next_sig(v, close + 1);
        if stmt_start && is_s(v, after, ";") {
            if name == "_" {
                o.extend(call);
                return close + 1;
            }
            if !self.hoisted.contains(&name) && outp.len() > 2 {
                o.push(id("let"));
                o.push(sp());
                self.hoisted.insert(name.clone());
            }
            self.declared.insert(name.clone());
            o.push(id(&name));
            o.extend(lexed(" = "));
            o.extend(call);
            // wie in C#: fehlt das Argument, ist der Wert 0 bzw. false
            match kind {
                "int" | "double" => o.extend(lexed(" ?? 0")),
                "bool" => o.extend(lexed(" ?? false")),
                _ => {}
            }
            return close + 1;
        }
        // in einer Bedingung: ((v = CPH.TryGetArg(…)) !== undefined)
        let mut negate = false;
        if let Some(q) = o.iter().rposition(|x| x.sig())
            && o[q].is("!")
        {
            o.truncate(q);
            negate = true;
        }
        let bare =
            o.iter().rev().find(|x| x.sig()).is_some_and(|x| x.is("(")) && is_s(v, after, ")");
        if !bare {
            o.push(p("("));
        }
        if name == "_" {
            o.extend(call);
        } else {
            self.declared.insert(name.clone());
            o.push(p("("));
            o.push(id(&name));
            o.extend(lexed(" = "));
            o.extend(call);
            o.push(p(")"));
        }
        o.extend(lexed(if negate {
            " === undefined"
        } else {
            " !== undefined"
        }));
        if !bare {
            o.push(p(")"));
        }
        close + 1
    }

    /// `.Methode(…)` / `.Eigenschaft` nach einem Punkt.
    fn member(&mut self, v: &[T], dot: usize, o: &mut Vec<T>) -> Option<usize> {
        let mi = next_sig(v, dot + 1);
        let m = v.get(mi).filter(|x| x.k == K::Ident)?.s.clone();
        let opt = v[dot].s == "?.";
        let d = if opt { "?." } else { "." };
        let mut after = next_sig(v, mi + 1);
        let mut had_generic = false;
        if is_s(v, after, "<")
            && let Some(e) = parse_type_args(v, after)
        {
            after = next_sig(v, e);
            had_generic = true;
        }
        let call = is_s(v, after, "(");
        let close = if call { matching(v, after) } else { mi };
        let raw_args = if call {
            split_args(v, after, close)
        } else {
            Vec::new()
        };
        let end = close + 1;
        let emit = |o: &mut Vec<T>, s: &str| o.extend(lexed(s));
        let recv_type = || -> String {
            let r = o
                .iter()
                .rev()
                .find(|x| x.sig())
                .map(|x| x.s.clone())
                .unwrap_or_default();
            self.types.get(&r).cloned().unwrap_or_default()
        };
        let rtype = recv_type();
        let is_dict = rtype.contains("Dictionary");
        let rename = |js: &str| Some(js.to_string());
        let simple_rename: Option<String> = match (m.as_str(), raw_args.len()) {
            ("ToLower" | "ToLowerInvariant", 0) => rename("toLowerCase"),
            ("ToUpper" | "ToUpperInvariant", 0) => rename("toUpperCase"),
            ("Trim", 0) => rename("trim"),
            ("TrimStart", 0) => rename("trimStart"),
            ("TrimEnd", 0) => rename("trimEnd"),
            ("Trim", _) => rename("sbTrim"),
            ("TrimStart", _) => rename("sbTrimStart"),
            ("TrimEnd", _) => rename("sbTrimEnd"),
            ("Contains", 1) => rename("includes"),
            ("StartsWith", 1) => rename("startsWith"),
            ("EndsWith", 1) => rename("endsWith"),
            ("Replace", 2) => rename("replaceAll"),
            ("Substring", _) => rename("substr"),
            ("IndexOf", 1 | 2) => rename("indexOf"),
            ("LastIndexOf", 1) => rename("lastIndexOf"),
            ("PadLeft", _) => rename("padStart"),
            ("PadRight", _) => rename("padEnd"),
            ("Add", 1) if !is_dict => rename("push"),
            ("AddRange", 1) => None,
            ("ToString", 0) => rename("toString"),
            ("Reverse", 0) => rename("reverse"),
            ("Sort", 0) => rename("sort"),
            ("Where", 1) => rename("filter"),
            ("Select", 1) => rename("map"),
            ("Any", 1) => rename("some"),
            ("All", 1) => rename("every"),
            ("FirstOrDefault" | "First", 1) => rename("find"),
            ("Split", 1) => rename("split"),
            ("ToArray" | "ToList", 0) => rename("slice"),
            ("Next" | "NextDouble", _) => Some(m.clone()),
            _ => None,
        };
        if let Some(js) = simple_rename {
            if !call && !matches!(m.as_str(), "Next") {
                // z. B. .Contains ohne Aufruf
                return None;
            }
            let a: Vec<Vec<T>> = raw_args
                .iter()
                .map(|x| trim(&self.rw_from(x, false)))
                .collect();
            emit(o, &format!("{d}{js}"));
            push_call(o, &a);
            return Some(end);
        }
        let a: Vec<Vec<T>> = raw_args
            .iter()
            .map(|x| {
                if out_name(x).is_some() && m == "TryGetValue" {
                    Vec::new()
                } else {
                    trim(&self.rw_from(x, false))
                }
            })
            .collect();
        match (m.as_str(), call) {
            ("Length" | "Count", false) | ("Count", true) if a.is_empty() => {
                if is_dict {
                    let r = take_receiver(o);
                    emit(o, "Object.keys(");
                    o.extend(r);
                    emit(o, ").length");
                } else {
                    emit(o, &format!("{d}length"));
                }
            }
            ("Count", true) if a.len() == 1 => {
                emit(o, &format!("{d}filter"));
                push_call(o, &a);
                emit(o, ".length");
            }
            ("Any", true) if a.is_empty() => {
                let r = take_receiver(o);
                o.push(p("("));
                o.extend(r);
                emit(o, ".length > 0)");
            }
            ("First" | "FirstOrDefault", true) if a.is_empty() => emit(o, "[0]"),
            ("Last" | "LastOrDefault", true) if a.is_empty() => emit(o, ".at(-1)"),
            ("Sum", true) if a.is_empty() => emit(o, ".reduce((a, b) => a + b, 0)"),
            ("Distinct", true) if a.is_empty() => {
                let r = take_receiver(o);
                emit(o, "[...new Set(");
                o.extend(r);
                emit(o, ")]");
            }
            ("Equals", true) if a.len() == 1 => {
                let r = take_receiver(o);
                o.push(p("("));
                o.extend(r);
                emit(o, " === ");
                o.extend(a[0].clone());
                o.push(p(")"));
            }
            ("ContainsKey", true) if a.len() == 1 => {
                let r = take_receiver(o);
                o.push(p("("));
                o.extend(a[0].clone());
                emit(o, " in ");
                o.extend(r);
                o.push(p(")"));
            }
            ("ContainsValue", true) if a.len() == 1 => {
                let r = take_receiver(o);
                emit(o, "Object.values(");
                o.extend(r);
                emit(o, ").includes(");
                o.extend(a[0].clone());
                o.push(p(")"));
            }
            ("Keys" | "Values", false) => {
                let r = take_receiver(o);
                emit(o, &format!("Object.{}(", m.to_lowercase()));
                o.extend(r);
                o.push(p(")"));
            }
            ("Add", true) if a.len() == 2 => {
                // Dictionary.Add(k, v) → d[k] = v
                o.push(p("["));
                o.extend(a[0].clone());
                emit(o, "] = ");
                o.extend(a[1].clone());
            }
            ("AddRange", true) if a.len() == 1 => {
                emit(o, &format!("{d}push(..."));
                o.extend(a[0].clone());
                o.push(p(")"));
            }
            ("Remove", true) if a.len() == 1 && is_dict => {
                let r = take_receiver(o);
                emit(o, "delete ");
                o.extend(r);
                o.push(p("["));
                o.extend(a[0].clone());
                o.push(p("]"));
            }
            ("Remove", true)
                if a.len() == 1 && (rtype.starts_with("List") || rtype.ends_with("[]")) =>
            {
                let r = take_receiver(o);
                o.extend(r.clone());
                emit(o, ".splice(");
                o.extend(r);
                emit(o, ".indexOf(");
                o.extend(a[0].clone());
                emit(o, "), 1)");
            }
            ("RemoveAt", true) if a.len() == 1 => {
                emit(o, ".splice(");
                o.extend(a[0].clone());
                emit(o, ", 1)");
            }
            ("Insert", true) if a.len() == 2 && !rtype.starts_with("string") => {
                emit(o, ".splice(");
                o.extend(a[0].clone());
                emit(o, ", 0, ");
                o.extend(a[1].clone());
                o.push(p(")"));
            }
            ("Clear", true) if a.is_empty() => emit(o, ".splice(0)"),
            ("Split", true) if a.len() == 2 => {
                let opt = text(&a[1]);
                emit(o, ".split(");
                o.extend(a[0].clone());
                o.push(p(")"));
                if opt.contains("RemoveEmptyEntries") {
                    emit(o, ".filter(Boolean)");
                } else {
                    self.w.add("Split mit zwei Angaben bitte prüfen");
                }
            }
            ("TryGetValue", true) if a.len() == 2 => {
                let name = out_name(&raw_args[1])?;
                let r = take_receiver(o);
                let declares = raw_args[1].iter().filter(|x| x.sig()).count() > 2;
                if declares && !self.hoisted.contains(&name) {
                    self.w.add(format!(
                        "„{name}“ aus TryGetValue bitte vorher mit let anlegen"
                    ));
                }
                emit(o, &format!("(({name} = "));
                o.extend(r);
                o.push(p("["));
                o.extend(a[0].clone());
                emit(o, "]) !== undefined)");
            }
            ("HasValue", false) => {
                let r = take_receiver(o);
                o.push(p("("));
                o.extend(r);
                emit(o, " != null)");
            }
            ("Wait" | "GetAwaiter" | "GetResult" | "ConfigureAwait", true) => {}
            ("Result", false) => {}
            ("ToString", true) => {
                self.w.add(format!(
                    "ToString mit Format „{}“ wurde weggelassen",
                    text(&a[0]).trim_matches('"')
                ));
                emit(o, ".toString()");
            }
            _ if had_generic && call => {
                // x.Foo<T>(…) → x.Foo(…)
                emit(o, &format!("{d}{m}"));
                push_call(o, &a);
            }
            _ => return None,
        }
        Some(end)
    }
}

/// Typargumente `<…>` ab `v[i]`; gibt den Index nach `>` zurück.
fn parse_type_args(v: &[T], i: usize) -> Option<usize> {
    let mut depth = 0;
    let mut m = i;
    while m < v.len() {
        let x = &v[m];
        match x.k {
            K::Ws | K::Ident => {}
            K::Punct if x.s == "<" => depth += 1,
            K::Punct if x.s == ">" => {
                depth -= 1;
                if depth == 0 {
                    return Some(m + 1);
                }
            }
            K::Punct if [",", ".", "[", "]", "?"].contains(&x.s.as_str()) => {}
            _ => return None,
        }
        m += 1;
    }
    None
}

fn push_call(o: &mut Vec<T>, a: &[Vec<T>]) {
    o.push(p("("));
    for (n, x) in a.iter().enumerate() {
        if n > 0 {
            o.push(p(","));
            o.push(sp());
        }
        o.extend(x.iter().cloned());
    }
    o.push(p(")"));
}

fn skip_waits(v: &[T], mut i: usize) -> usize {
    loop {
        let d = next_sig(v, i);
        let m = next_sig(v, d + 1);
        if is_s(v, d, ".")
            && v.get(m).is_some_and(|x| {
                ["Wait", "GetAwaiter", "GetResult", "ConfigureAwait"].contains(&x.s.as_str())
            })
            && is_s(v, next_sig(v, m + 1), "(")
        {
            i = matching(v, next_sig(v, m + 1)) + 1;
        } else {
            return i;
        }
    }
}

/// Ende eines Operanden ab `v[i]` (für Casts).
fn operand_end(v: &[T], i: usize) -> usize {
    let mut j = next_sig(v, i);
    while v
        .get(j)
        .is_some_and(|x| x.is("!") || x.is("-") || x.is("+"))
    {
        j = next_sig(v, j + 1);
    }
    let Some(x) = v.get(j) else { return j };
    if x.is("(") || x.is("[") {
        j = matching(v, j) + 1;
    } else if x.is("new") {
        let n = next_sig(v, j + 1);
        j = parse_type(v, n).unwrap_or(n + 1);
    } else {
        j += 1;
    }
    loop {
        let k = next_sig(v, j);
        match v.get(k) {
            Some(x) if x.is(".") || x.is("?.") => {
                let n = next_sig(v, k + 1);
                j = n + 1;
            }
            Some(x) if x.is("(") || x.is("[") => j = matching(v, k) + 1,
            _ => return j,
        }
    }
}

/// Empfänger (z. B. `args` in `args.ContainsKey(…)`) vom Ende der Ausgabe nehmen.
fn take_receiver(o: &mut Vec<T>) -> Vec<T> {
    let mut j = o.len();
    while let Some(q) = prev_sig(o, j) {
        let x = &o[q];
        if x.is(")") || x.is("]") {
            // passende öffnende Klammer rückwärts suchen
            let (open, close) = if x.is(")") { ("(", ")") } else { ("[", "]") };
            let mut depth = 0;
            let mut k = q + 1;
            while k > 0 {
                k -= 1;
                if o[k].is(close) {
                    depth += 1;
                } else if o[k].is(open) {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            j = k;
            // davor ein Name/Aufruf?
            if let Some(b) = prev_sig(o, j)
                && (o[b].k == K::Ident || o[b].is(")") || o[b].is("]"))
                && !["return", "in", "of", "typeof", "new", "delete"].contains(&o[b].s.as_str())
            {
                continue;
            }
            break;
        } else if matches!(x.k, K::Ident | K::Str | K::Num) {
            j = q;
            if let Some(b) = prev_sig(o, j)
                && (o[b].is(".") || o[b].is("?."))
            {
                j = b;
                continue;
            }
            break;
        } else {
            break;
        }
    }
    o.split_off(j)
}

/// Name einer `out`-Angabe: `out int x` / `out var x` / `out x`.
fn out_name(v: &[T]) -> Option<String> {
    let s: Vec<&T> = v.iter().filter(|x| x.sig()).collect();
    if !s.first()?.is("out") {
        return None;
    }
    s.last().filter(|x| x.k == K::Ident).map(|x| x.s.clone())
}

/// Alle mit `out Typ name` deklarierten Namen (für `let` am Funktionsanfang),
/// außer bei TryGetArg als eigener Anweisung (dort direkt `let`).
fn out_vars(v: &[T]) -> Vec<String> {
    let mut names = Vec::new();
    let mut i = 0;
    while i < v.len() {
        if v[i].is("out")
            && let Some(e) = parse_type(v, i + 1)
        {
            {
                let n = next_sig(v, e);
                if let Some(x) = v.get(n).filter(|x| x.k == K::Ident) {
                    let nx = next_sig(v, n + 1);
                    if (is_s(v, nx, ")") || is_s(v, nx, ",")) && x.s != "_" && !names.contains(&x.s)
                    {
                        // TryGetArg als eigene Anweisung ausnehmen
                        let standalone = is_s(v, nx, ")")
                            && is_s(v, next_sig(v, nx + 1), ";")
                            && stmt_call_start(v, i);
                        if !standalone {
                            names.push(x.s.clone());
                        }
                    }
                }
            }
        }
        i += 1;
    }
    names
}

/// Steht der Aufruf, in dem `v[i]` liegt, am Anfang einer Anweisung?
fn stmt_call_start(v: &[T], i: usize) -> bool {
    // rückwärts bis zur öffnenden Klammer des Aufrufs
    let mut depth = 0;
    let mut k = i;
    while k > 0 {
        k -= 1;
        if v[k].is(")") {
            depth += 1;
        } else if v[k].is("(") {
            if depth == 0 {
                break;
            }
            depth -= 1;
        }
    }
    // davor: CPH . TryGetArg
    let mut q = k;
    for _ in 0..3 {
        match prev_sig(v, q) {
            Some(b) => q = b,
            None => return false,
        }
    }
    if !v[q].is("CPH") {
        return false;
    }
    prev_sig(v, q).is_none_or(|b| v[b].is(";") || v[b].is("{") || v[b].is("}"))
}

/// `"Hallo {0}"` + Argumente → Template-Literal.
fn format_template(lit: &str, args: &[Vec<T>], w: &mut Warn) -> String {
    let inner = &lit[1..lit.len().saturating_sub(1)];
    let mut out = String::from("`");
    let c: Vec<char> = inner.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '{' && c.get(i + 1) == Some(&'{') {
            out.push('{');
            i += 2;
        } else if c[i] == '}' && c.get(i + 1) == Some(&'}') {
            out.push('}');
            i += 2;
        } else if c[i] == '{' {
            let end = c[i..]
                .iter()
                .position(|x| *x == '}')
                .map(|e| e + i)
                .unwrap_or(c.len());
            let spec: String = c[i + 1..end].iter().collect();
            let (idx, fmt) = match spec.find([':', ',']) {
                Some(k) => (
                    &spec[..k],
                    Some((spec.as_bytes()[k] as char, &spec[k + 1..])),
                ),
                None => (spec.as_str(), None),
            };
            let code = idx
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|n| args.get(n))
                .map(|a| text(a))
                .unwrap_or_else(|| "undefined".into());
            let code = match fmt {
                Some((sep, f)) => apply_format(&code, sep, f, w),
                None => code,
            };
            out.push_str("${");
            out.push_str(&code);
            out.push('}');
            i = end + 1;
        } else if c[i] == '`' {
            out.push_str("\\`");
            i += 1;
        } else if c[i] == '\\' && i + 1 < c.len() {
            out.push(c[i]);
            out.push(c[i + 1]);
            i += 2;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out.push('`');
    out
}

/// Ausdruck (z. B. aus `{…}` in `$"…"`) übersetzen.
fn translate_expr(src: &str, w: &mut Warn) -> String {
    let toks = lex(src, w);
    let mut tr = Tr::new(w);
    let out = tr.rw_from(&toks, false);
    text(&out).trim().to_string()
}

// ---------------------------------------------------------------- Aufbau

/// Klassen/Namespaces/usings auflösen. Gibt die übersetzten Tokens zurück.
fn structure(v: &[T], tr: &mut Tr) -> Vec<T> {
    let mut o = Vec::new();
    let mut i = 0;
    let has_class = v
        .iter()
        .any(|x| x.is("class") || x.is("struct") || x.is("record"));
    let member_mode = !has_class && looks_like_method(v);
    if !has_class && !member_mode {
        // nur Anweisungen (z. B. der Inhalt von Execute)
        let has_return = v.iter().any(|x| x.is("return"));
        let outs = out_vars(v);
        tr.hoisted = outs.iter().cloned().collect();
        let body = tr.rw(&strip_usings(v));
        if has_return {
            o.extend(lexed("function execute() {\n"));
            if !outs.is_empty() {
                o.extend(lexed(&format!("  let {};\n", outs.join(", "))));
            }
            o.extend(indent(body));
            o.extend(lexed("\n}\n"));
        } else {
            if !outs.is_empty() {
                o.extend(lexed(&format!("let {};\n", outs.join(", "))));
            }
            o.extend(body);
        }
        return o;
    }
    if member_mode {
        return members(&strip_usings(v), tr);
    }
    while i < v.len() {
        let x = &v[i];
        if !x.sig() {
            o.push(x.clone());
            i += 1;
            continue;
        }
        if x.is("using") && !is_s(v, next_sig(v, i + 1), "(") {
            i = skip_to(v, i, ";") + 1;
            continue;
        }
        if x.is("namespace") {
            let mut k = i + 1;
            while k < v.len() && !v[k].is("{") && !v[k].is(";") {
                k += 1;
            }
            if is_s(v, k, "{") {
                let end = matching(v, k);
                let inner = structure(&v[k + 1..end], tr);
                o.extend(inner);
                i = end + 1;
            } else {
                i = k + 1;
            }
            continue;
        }
        if x.is("[") {
            // Attribut
            i = matching(v, i) + 1;
            continue;
        }
        // [Modifizierer] class Name [: Basis] { … }
        let mut k = i;
        while v.get(k).is_some_and(|x| MODIFIERS.contains(&x.s.as_str())) {
            k = next_sig(v, k + 1);
        }
        if let Some(kw) = v.get(k).filter(|x| {
            x.is("class") || x.is("struct") || x.is("record") || x.is("enum") || x.is("interface")
        }) {
            let kw = kw.s.clone();
            let name = v
                .get(next_sig(v, k + 1))
                .map(|x| x.s.clone())
                .unwrap_or_default();
            let mut b = k;
            while b < v.len() && !v[b].is("{") {
                b += 1;
            }
            if b >= v.len() {
                break;
            }
            let end = matching(v, b);
            let body = &v[b + 1..end];
            if name == "CPHInline" {
                o.extend(members(body, tr));
            } else if kw == "enum" {
                o.extend(enum_obj(&name, body));
                tr.declared.insert(name.clone());
            } else if is_data_class(body) {
                tr.data_classes.insert(name.clone());
                o.extend(lexed(&format!("// Datenklasse „{name}“ wird in JavaScript nicht gebraucht (JSON.parse liefert passende Objekte)")));
            } else {
                tr.w.add(format!("Klasse „{name}“ wurde nicht übersetzt"));
                o.push(t(
                    K::Comment,
                    format!(
                        "/* Nicht übersetzt:\n{}\n*/",
                        text(&v[i..=end]).replace("*/", "* /")
                    ),
                ));
            }
            i = end + 1;
            continue;
        }
        // Unbekanntes oben → so lassen
        o.push(x.clone());
        i += 1;
    }
    o
}

fn strip_usings(v: &[T]) -> Vec<T> {
    let mut o = Vec::new();
    let mut i = 0;
    while i < v.len() {
        if v[i].is("using")
            && !is_s(v, next_sig(v, i + 1), "(")
            && prev_sig(v, i).is_none_or(|q| v[q].is(";"))
        {
            i = skip_to(v, i, ";") + 1;
            continue;
        }
        o.push(v[i].clone());
        i += 1;
    }
    o
}

fn skip_to(v: &[T], i: usize, s: &str) -> usize {
    let mut k = i;
    while k < v.len() && !v[k].is(s) {
        k += 1;
    }
    k
}

fn indent(v: Vec<T>) -> Vec<T> {
    let mut o = vec![t(K::Ws, "  ")];
    for x in v {
        if x.k == K::Ws && x.s.contains('\n') {
            o.push(t(K::Ws, x.s.replace('\n', "\n  ")));
        } else {
            o.push(x);
        }
    }
    o
}

/// Beginnt der Text mit einer Methodendeklaration (`public bool Execute() {`)?
fn looks_like_method(v: &[T]) -> bool {
    let v = strip_usings(v);
    let mut k = next_sig(&v, 0);
    while v.get(k).is_some_and(|x| MODIFIERS.contains(&x.s.as_str())) {
        k = next_sig(&v, k + 1);
    }
    let Some(e) = parse_type(&v, k) else {
        return false;
    };
    let n = next_sig(&v, e);
    if v.get(n).is_none_or(|x| x.k != K::Ident) {
        return false;
    }
    let o = next_sig(&v, n + 1);
    if !is_s(&v, o, "(") {
        return false;
    }
    let c = matching(&v, o);
    is_s(&v, next_sig(&v, c + 1), "{")
}

fn is_data_class(body: &[T]) -> bool {
    // nur Felder und Auto-Properties { get; set; }
    !body.iter().any(|x| x.is("(") || x.is("return"))
}

fn enum_obj(name: &str, body: &[T]) -> Vec<T> {
    let mut n = 0i64;
    let mut parts = Vec::new();
    for part in split_args(
        &[vec![p("(")], body.to_vec(), vec![p(")")]].concat(),
        0,
        body.len() + 1,
    ) {
        let s: Vec<&T> = part.iter().filter(|x| x.sig()).collect();
        let Some(first) = s.first() else { continue };
        if s.len() >= 3 && s[1].is("=") {
            n = s[2].s.parse().unwrap_or(n);
        }
        parts.push(format!("{}: {n}", first.s));
        n += 1;
    }
    lexed(&format!("const {name} = {{ {} }};", parts.join(", ")))
}

/// Mitglieder einer Klasse (Methoden, Felder).
fn members(v: &[T], tr: &mut Tr) -> Vec<T> {
    let mut o = Vec::new();
    let mut i = 0;
    let mut has_init = false;
    while i < v.len() {
        let x = &v[i];
        if !x.sig() {
            o.push(x.clone());
            i += 1;
            continue;
        }
        if x.is("[") {
            i = matching(v, i) + 1;
            continue;
        }
        let mut k = i;
        let mut is_static = false;
        let mut is_const = false;
        let mut readonly = false;
        while let Some(m) = v
            .get(k)
            .filter(|x| MODIFIERS.contains(&x.s.as_str()) || x.is("const"))
        {
            match m.s.as_str() {
                "static" => is_static = true,
                "const" => is_const = true,
                "readonly" => readonly = true,
                _ => {}
            }
            k = next_sig(v, k + 1);
        }
        // Konstruktor: CPHInline(...)
        if is_s(v, k, "CPHInline") && is_s(v, next_sig(v, k + 1), "(") {
            tr.w.add("Konstruktor wurde nicht übernommen");
            let c = matching(v, next_sig(v, k + 1));
            let b = next_sig(v, c + 1);
            i = if is_s(v, b, "{") {
                matching(v, b) + 1
            } else {
                skip_to(v, b, ";") + 1
            };
            continue;
        }
        let Some(te) = parse_type(v, k) else {
            // nicht verstanden → bis zum nächsten ; oder Block überspringen
            let end = skip_member(v, i);
            tr.w.add(format!(
                "Teil nicht verstanden: {}",
                text(&trim(&v[i..end])).chars().take(60).collect::<String>()
            ));
            o.push(t(
                K::Comment,
                format!(
                    "/* Nicht übersetzt: {} */",
                    text(&v[i..end]).replace("*/", "* /")
                ),
            ));
            i = end;
            continue;
        };
        let ty = type_text(&v[k..te]);
        let n = next_sig(v, te);
        let Some(name) = v.get(n).filter(|x| x.k == K::Ident).map(|x| x.s.clone()) else {
            let end = skip_member(v, i);
            o.push(t(
                K::Comment,
                format!(
                    "/* Nicht übersetzt: {} */",
                    text(&v[i..end]).replace("*/", "* /")
                ),
            ));
            tr.w.add("Teil der Klasse nicht verstanden");
            i = end;
            continue;
        };
        let mut a = next_sig(v, n + 1);
        if is_s(v, a, "<")
            && let Some(e) = parse_type_args(v, a)
        {
            a = next_sig(v, e);
        }
        if is_s(v, a, "(") {
            let c = matching(v, a);
            let body = next_sig(v, c + 1);
            if name == "Init" {
                has_init = true;
            }
            if is_s(v, body, "{") || is_s(v, body, "=>") {
                i = tr.function(&name, &ty, v, a, c, body, &mut o);
            } else {
                i = skip_to(v, body, ";") + 1;
            }
            continue;
        }
        if is_s(v, a, "{") {
            // Property { get; set; } [= wert;]
            let c = matching(v, a);
            let mut end = c + 1;
            let eq = next_sig(v, end);
            o.extend(lexed(&format!("let {name}")));
            if is_s(v, eq, "=") {
                let semi = skip_to(v, eq, ";");
                let init = tr.rw_from(&v[eq + 1..semi], false);
                o.extend(lexed(" ="));
                o.extend(init);
                end = semi + 1;
            }
            o.push(p(";"));
            tr.declared.insert(name.clone());
            i = end;
            continue;
        }
        // Feld: Typ name = …;
        let semi = {
            let mut depth = 0;
            let mut m = a;
            while m < v.len() {
                if v[m].is("(") || v[m].is("{") || v[m].is("[") {
                    depth += 1;
                } else if v[m].is(")") || v[m].is("}") || v[m].is("]") {
                    depth -= 1;
                } else if v[m].is(";") && depth == 0 {
                    break;
                }
                m += 1;
            }
            m
        };
        if is_static && !readonly && !is_const {
            tr.w.add(format!(
                "Feld „{name}“ behält hier seinen Wert nicht zwischen zwei Läufen – dafür CPH.SetGlobalVar nutzen"
            ));
        }
        tr.declared.insert(name.clone());
        tr.types.insert(name.clone(), ty.clone());
        o.push(id(if is_const { "const" } else { "let" }));
        o.push(sp());
        o.push(id(&name));
        let rest = tr.rw_from(&v[n + 1..semi], false);
        o.extend(rest);
        o.push(p(";"));
        i = semi + 1;
    }
    if has_init {
        o.extend(lexed(
            "\n\nInit(); // Streamer.bot ruft Init() beim Laden auf\n",
        ));
    }
    o
}

fn skip_member(v: &[T], i: usize) -> usize {
    let mut k = i;
    while k < v.len() {
        if v[k].is(";") {
            return k + 1;
        }
        if v[k].is("{") {
            return matching(v, k) + 1;
        }
        k += 1;
    }
    v.len()
}

// ---------------------------------------------------------------- Prüfung

const JS_GLOBALS: [&str; 22] = [
    "CPH", "Math", "JSON", "String", "Number", "Boolean", "Array", "Object", "Date", "Error",
    "RegExp", "Set", "Map", "Random", "Infinity", "NaN", "Key", "Value", "Promise", "Symbol", "PI",
    "E",
];
const LEFTOVER: [&str; 34] = [
    "string",
    "int",
    "long",
    "short",
    "byte",
    "uint",
    "ulong",
    "ushort",
    "sbyte",
    "double",
    "float",
    "decimal",
    "bool",
    "object",
    "char",
    "dynamic",
    "void",
    "ref",
    "out",
    "is",
    "as",
    "foreach",
    "using",
    "namespace",
    "class",
    "struct",
    "public",
    "private",
    "protected",
    "internal",
    "readonly",
    "base",
    "goto",
    "checked",
];

/// Felder, die die CPH-Funktionen hier genauso zurückgeben wie Streamer.bot
/// (z. B. TwitchGetExtendedUserInfoByLogin → info.UserLogin, info.Game).
const CPH_FELDER: &[&str] = &[
    "UserId",
    "UserLogin",
    "UserName",
    "ProfileImageUrl",
    "OfflineImageUrl",
    "Description",
    "CreatedAt",
    "UserType",
    "BroadcasterType",
    "Game",
    "GameId",
    "ChannelTitle",
    "Tags",
    "IsConnected",
];

/// Bezeichner prüfen, die es in JavaScript (oder im CPH-Objekt) nicht gibt.
fn check(out: &[T], cph: &[&str], tr: &mut Tr) {
    for (i, x) in out.iter().enumerate() {
        if x.k != K::Ident {
            continue;
        }
        let prev = prev_sig(out, i).map(|q| &out[q]);
        let after_dot = prev.is_some_and(|p| p.is(".") || p.is("?."));
        let pascal = x.s.chars().next().is_some_and(|c| c.is_uppercase())
            && x.s.chars().any(|c| c.is_lowercase());
        if after_dot {
            let recv = prev_sig(out, prev_sig(out, i).unwrap_or(0))
                .map(|q| out[q].s.as_str())
                .unwrap_or("");
            if recv == "CPH" {
                if !cph.contains(&x.s.as_str()) {
                    tr.w.add(format!("CPH.{} gibt es hier (noch) nicht", x.s));
                }
                continue;
            }
            if pascal
                && !["Key", "Value", "Next", "NextDouble"].contains(&x.s.as_str())
                && !CPH_FELDER.contains(&x.s.as_str())
                && !tr.declared.contains(&x.s)
            {
                tr.w.add(format!("„.{}“ (C#) bitte von Hand umbauen", x.s));
            }
            continue;
        }
        if LEFTOVER.contains(&x.s.as_str()) {
            tr.w.add(format!("„{}“ wurde nicht übersetzt", x.s));
            continue;
        }
        if pascal && !JS_GLOBALS.contains(&x.s.as_str()) && !tr.declared.contains(&x.s) {
            tr.w.add(format!("„{}“ (C#/.NET) gibt es in JavaScript nicht", x.s));
        }
    }
}

/// Einrückung angleichen: Tabs → 2 Leerzeichen pro Stufe, gemeinsame Einrückung weg.
fn tidy(code: &str) -> String {
    let lines: Vec<String> = code
        .lines()
        .map(|l| {
            let lead: String = l.chars().take_while(|c| c.is_whitespace()).collect();
            let rest = &l[lead.len()..];
            let width: usize = lead.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
            format!("{}{}", " ".repeat(width), rest.trim_end())
        })
        .collect();
    let code_line = |l: &&String| {
        let t = l.trim();
        !t.is_empty() && !t.starts_with("//") && !t.starts_with("/*") && !t.starts_with('*')
    };
    let min = lines
        .iter()
        .filter(code_line)
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let four = lines
        .iter()
        .filter(code_line)
        .all(|l| (l.len() - l.trim_start().len()).saturating_sub(min) % 4 == 0);
    let mut out = String::new();
    let mut blank = 0;
    for l in &lines {
        if l.trim().is_empty() {
            blank += 1;
            if blank > 1 || out.is_empty() {
                continue;
            }
            out.push('\n');
            continue;
        }
        blank = 0;
        // 4er-Einrückung → 2er
        let lead = (l.len() - l.trim_start().len()).saturating_sub(min);
        out.push_str(&" ".repeat(if four { lead / 2 } else { lead }));
        out.push_str(l.trim_start());
        out.push('\n');
    }
    out
}

/// Namen der CPH-Methoden aus prelude.js.
fn cph_names(prelude: &str) -> Vec<&str> {
    prelude
        .lines()
        .flat_map(|l| l.split(", "))
        .filter_map(|l| {
            let l = l.trim_start();
            let name: &str = &l[..l.find(':')?];
            (name.chars().next()?.is_ascii_uppercase()
                && name.chars().all(|c| c.is_ascii_alphanumeric()))
            .then_some(name)
        })
        .collect()
}

/// C#-Skript übersetzen. `compiles` prüft das Ergebnis (z. B. mit QuickJS).
pub fn translate(cs: &str, compiles: &dyn Fn(&str) -> Result<(), String>) -> CsTranslation {
    let mut w = Warn::default();
    let src = cs.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let toks = lex(&src, &mut w);
    let (out, names) = {
        let mut tr = Tr::new(&mut w);
        // Datenklassen vorab merken (stehen oft erst unter CPHInline)
        for (i, x) in toks.iter().enumerate() {
            if (x.is("class") || x.is("record") || x.is("struct"))
                && let Some(name) = toks.get(next_sig(&toks, i + 1)).filter(|t| t.k == K::Ident)
                && name.s != "CPHInline"
            {
                let b = skip_to(&toks, i, "{");
                if b < toks.len() && is_data_class(&toks[b + 1..matching(&toks, b)]) {
                    tr.data_classes.insert(name.s.clone());
                    tr.declared.insert(name.s.clone());
                }
            }
        }
        let out = structure(&toks, &mut tr);
        let prelude = crate::PRELUDE;
        let names = cph_names(prelude);
        check(&out, &names, &mut tr);
        (out, names.len())
    };
    let _ = names;
    let mut code = tidy(&text(&out));
    let mut ok = w.list.is_empty();
    if let Err(e) = compiles(&code) {
        w.add(format!("Ergebnis ist noch kein gültiges JavaScript: {e}"));
        ok = false;
    }
    if !code.contains("function execute") && !ok {
        // nichts weiter
    }
    let mut head = String::from("// Automatisch aus C# (Streamer.bot) übersetzt.\n");
    if !w.list.is_empty() {
        head.push_str("// Bitte prüfen, bevor der Schritt eingeschaltet wird:\n");
        for x in &w.list {
            head.push_str(&format!("//  - {x}\n"));
        }
    }
    head.push('\n');
    code = head + &code;
    CsTranslation {
        code,
        warnings: w.list,
        ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(cs: &str) -> CsTranslation {
        translate(cs, &crate::check_syntax)
    }

    #[test]
    fn typical_script() {
        let r = tr(r#"using System;

public class CPHInline
{
	public bool Execute()
	{
		CPH.TryGetArg("broadcastUser",out string broadcastUser);
		CPH.TryGetArg("uptime", out string uptime);
		if(uptime.Contains("offline"))
		{
			//Message if broadcaster is offline
			CPH.SendMessage($"{broadcastUser} is currently offline.");
			return false;
		}
		return true;
	}
}"#);
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        assert!(r.code.contains("function execute() {"), "{}", r.code);
        assert!(
            r.code
                .contains("let broadcastUser = CPH.TryGetArg(\"broadcastUser\", \"string\");"),
            "{}",
            r.code
        );
        assert!(
            r.code.contains("uptime.includes(\"offline\")"),
            "{}",
            r.code
        );
        assert!(
            r.code
                .contains("CPH.SendMessage(`${broadcastUser} is currently offline.`)"),
            "{}",
            r.code
        );
    }

    #[test]
    fn shoutout_wie_streamerbot() {
        let r = tr(r#"using System;
public class CPHInline {
  public bool Execute() {
    CPH.TryGetArg("input0", out string ziel);
    ziel = ziel.TrimStart('@').Trim();
    var info = CPH.TwitchGetExtendedUserInfoByLogin(ziel);
    if (info == null) return false;
    CPH.SendMessage($"Schaut bei {info.UserName} vorbei: twitch.tv/{info.UserLogin} – zuletzt {info.Game}");
    CPH.SetArgument("bild", info.ProfileImageUrl);
    return true;
  }
}"#);
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        assert!(
            r.code.contains("ziel.sbTrimStart(\"@\").trim()"),
            "{}",
            r.code
        );
    }

    #[test]
    fn conditions_and_convert() {
        let r = tr(r#"public class CPHInline {
  public bool Execute() {
    if (!CPH.TryGetArg("count", out int count)) { count = 1; }
    int max = Convert.ToInt32(args["max"] ?? 10);
    var list = new List<string>();
    foreach (var name in new[] { "a", "b" }) { list.Add(name.ToUpper()); }
    string text = string.Join(", ", list);
    if (string.IsNullOrEmpty(text) || list.Count > max) return false;
    double d = (double)count / 2;
    int r = new Random().Next(1, 7);
    Thread.Sleep(500);
    CPH.SetArgument("result", $"{text} ({d:F1}) {r}");
    CPH.SetGlobalVar("x", CPH.GetGlobalVar<int>("x") + 1, true);
    return true;
  }
}"#);
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        for s in [
            "let count;",
            "if ((count = CPH.TryGetArg(\"count\", \"int\")) === undefined)",
            "let max = parseInt(args[\"max\"] ?? 10);",
            "let list = [];",
            "for (const name of [ \"a\", \"b\" ])",
            "list.push(name.toUpperCase())",
            "let text = list.join(\", \");",
            "!text || list.length > max",
            "let d = count / 2;",
            "CPH.Wait(500);",
            "${d.toFixed(1)}",
            "CPH.GetGlobalVar(\"x\")",
        ] {
            assert!(r.code.contains(s), "fehlt: {s}\n{}", r.code);
        }
    }

    #[test]
    fn unknown_things_warn() {
        let r = tr(r#"public class CPHInline {
  private static int counter = 0;
  public bool Execute() {
    var sw = new Stopwatch();
    CPH.StreamDeckSetValue("x", "y");
    return true;
  }
}"#);
        assert!(!r.ok);
        let all = r.warnings.join("\n");
        assert!(all.contains("Stopwatch"), "{all}");
        assert!(all.contains("CPH.StreamDeckSetValue"), "{all}");
        assert!(all.contains("counter"), "{all}");
        assert!(r.code.starts_with("// Automatisch"), "{}", r.code);
    }

    #[test]
    fn plain_statements_and_methods() {
        let r = tr("CPH.SendMessage(\"Hallo\");\nreturn true;");
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        assert!(r.code.contains("function execute() {"));
        let r = tr(
            "public bool Execute()\n{\n    Helper(\"x\");\n    return true;\n}\nprivate void Helper(string s) => CPH.LogInfo(s);\n",
        );
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        assert!(
            r.code.contains("function Helper(s) { CPH.LogInfo(s); }"),
            "{}",
            r.code
        );
    }

    #[test]
    fn dictionaries() {
        let r = tr(r#"public class CPHInline { public bool Execute() {
  var d = new Dictionary<string, int> { { "a", 1 }, ["b"] = 2 };
  d.Add("c", 3);
  if (d.ContainsKey("a") && d.Count == 3) { d.Remove("a"); }
  foreach (var kv in d) { CPH.LogInfo($"{kv.Key}={kv.Value}"); }
  return true;
} }"#);
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        for s in [
            "[\"a\"]: 1",
            "[\"b\"]: 2",
            "d[\"c\"] = 3",
            "(\"a\" in d)",
            "Object.keys(d).length == 3",
            "delete d[\"a\"]",
            "Object.entries(d)",
        ] {
            assert!(r.code.contains(s), "fehlt: {s}\n{}", r.code);
        }
    }

    #[test]
    fn try_parse_and_named() {
        let r = tr(r#"public class CPHInline { public bool Execute() {
  int xPos, yPos;
  string[] cords = args["rawInput"].ToString().Split(',');
  if (int.TryParse(cords[0], out xPos) && int.TryParse(cords[1], out yPos)) { CPH.LogInfo(text: "ok"); }
  long t = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
  return true;
} }"#);
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        assert!(
            r.code.contains("!isNaN(xPos = parseInt(cords[0]))"),
            "{}",
            r.code
        );
        assert!(r.code.contains("CPH.LogInfo(\"ok\")"), "{}", r.code);
        assert!(
            r.code.contains("Math.floor(Date.now() / 1000)"),
            "{}",
            r.code
        );
    }

    #[test]
    fn verbatim_and_chars() {
        let r = tr(r#"public class CPHInline { public bool Execute() {
  string path = @"C:\temp\a.txt";
  string[] parts = "a b".Split(' ');
  char c = 'x';
  string s = parts.Length + "" + c;
  return true;
} }"#);
        assert!(r.ok, "{:?}\n{}", r.warnings, r.code);
        assert!(
            r.code.contains(r#"let path = "C:\\temp\\a.txt";"#),
            "{}",
            r.code
        );
        assert!(r.code.contains(r#".split(" ")"#), "{}", r.code);
        assert!(r.code.contains("parts.length"), "{}", r.code);
    }
}

#[cfg(test)]
mod samples {
    /// Übersetzt alle Dateien aus $CS_SAMPLES (nur von Hand: cargo test -- --ignored).
    #[test]
    #[ignore]
    fn print_samples() {
        let dir = std::env::var("CS_SAMPLES").unwrap_or_default();
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        files.sort();
        for f in files {
            let cs = std::fs::read_to_string(&f).unwrap();
            let r = super::translate(&cs, &crate::check_syntax);
            println!("===== {} ok={}\n{}", f.display(), r.ok, r.code);
        }
    }
}
