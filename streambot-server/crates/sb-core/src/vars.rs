//! Platzhalter: `%argument%` und `~globaleVariable~`.

use crate::event::Args;
use crate::store::Store;
use crate::util::value_to_text;
use serde_json::Value;

fn is_key_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | ':')
}

/// Stück einer Vorlage: fester Text oder der Wert eines Platzhalters.
enum Teil<'a> {
    Text(&'a str),
    Wert { name: String, wert: String },
}

/// Ersetzt `delim…delim`; `lookup` bekommt den rohen Text dazwischen.
fn zerlegen<'a>(
    text: &'a str,
    delims: &[char],
    lookup: &dyn Fn(char, &str) -> Option<(String, String)>,
) -> Vec<Teil<'a>> {
    let mut teile = Vec::new();
    let (mut fest, mut ab) = (0, 0);
    while let Some(p) = text[ab..].find(delims) {
        let start = ab + p;
        let innen = start + 1; // beide Zeichen sind ein Byte lang
        let delim = char::from(text.as_bytes()[start]);
        ab = innen;
        if let Some(n) = text[innen..].find(delim)
            && let Some((name, wert)) = lookup(delim, &text[innen..innen + n])
        {
            teile.push(Teil::Text(&text[fest..start]));
            teile.push(Teil::Wert { name, wert });
            fest = innen + n + 1;
            ab = fest;
        }
    }
    teile.push(Teil::Text(&text[fest..]));
    teile
}

fn zusammen(teile: Vec<Teil>) -> String {
    teile
        .into_iter()
        .map(|t| match t {
            Teil::Text(t) => t.to_string(),
            Teil::Wert { wert, .. } => wert,
        })
        .collect()
}

/// Ein Durchgang für beide Arten: Was eingesetzt wurde, wird nicht noch einmal durchsucht. Sonst
/// könnte ein Zuschauer mit `~name~` im Chat Variablen auslesen. Argumente im Namen einer
/// Variable (`~punkte_%user%~`) gehen, weil sie dort in der Vorlage stehen.
fn teile<'a>(text: &'a str, args: &Args, store: &Store) -> Vec<Teil<'a>> {
    let gueltig = |k: &str| !k.is_empty() && k.chars().all(is_key_char);
    let arg = |k: &str| {
        let wert = gueltig(k).then(|| args.get(k)).flatten()?;
        Some((k.to_string(), value_to_text(wert)))
    };
    zerlegen(text, &['%', '~'], &|delim, k| {
        if delim == '%' {
            return arg(k);
        }
        let name = zusammen(zerlegen(k, &['%'], &|_, k| arg(k)));
        let wert = gueltig(&name)
            .then(|| store.get_global(&name, true))
            .flatten()?;
        Some((name, value_to_text(&wert)))
    })
}

pub fn substitute(text: &str, args: &Args, store: &Store) -> String {
    if !text.contains(['%', '~']) {
        return text.to_string();
    }
    zusammen(teile(text, args, store))
}

/// Wie [`substitute`] für eine JSON-Vorlage: Werte können weder aus einem Text in
/// Anführungszeichen ausbrechen noch eigene Felder hinzufügen.
pub fn substitute_json(vorlage: &str, args: &Args, store: &Store) -> String {
    let mut out = String::with_capacity(vorlage.len());
    let (mut im_text, mut maskiert) = (false, false);
    for t in teile(vorlage, args, store) {
        match t {
            Teil::Text(t) => {
                for c in t.chars() {
                    match c {
                        _ if maskiert => maskiert = false,
                        '\\' if im_text => maskiert = true,
                        '"' => im_text = !im_text,
                        _ => {}
                    }
                }
                out.push_str(t);
            }
            Teil::Wert { name, wert } => {
                // hier sind die Anführungszeichen schon maskiert, aber nur die
                let wert = if name == "rawInputEscaped" {
                    wert.replace("\\\"", "\"")
                } else {
                    wert
                };
                let json = Value::String(wert.clone()).to_string();
                if im_text {
                    out.push_str(&json[1..json.len() - 1]);
                } else if serde_json::from_str::<Vec<Value>>(&format!("[{wert}]")).is_ok() {
                    // Zahl, Objekt oder Liste von Werten
                    out.push_str(&wert);
                } else {
                    out.push_str(&json);
                }
            }
        }
    }
    out
}

/// Wie [`substitute`] für eine Adresse: Werte im Pfad oder dahinter können keine weiteren
/// Parameter anhängen. Schon kodierte Werte bleiben, wie sie sind.
pub fn substitute_url(vorlage: &str, args: &Args, store: &Store) -> String {
    let mut out = String::with_capacity(vorlage.len());
    for t in teile(vorlage, args, store) {
        match t {
            Teil::Text(t) => out.push_str(t),
            Teil::Wert { wert, .. } => {
                let hinter_host = out
                    .split_once("://")
                    .is_some_and(|(_, rest)| rest.contains(['/', '?']));
                let abfrage = out.contains('?');
                if !hinter_host {
                    out.push_str(&wert);
                    continue;
                }
                let bytes = wert.as_bytes();
                for (i, &b) in bytes.iter().enumerate() {
                    let kodiert = b == b'%'
                        && bytes
                            .get(i + 1..i + 3)
                            .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit));
                    let frei = b.is_ascii_alphanumeric()
                        || b"-_.~".contains(&b)
                        || kodiert
                        || (!abfrage && b"/:@,".contains(&b));
                    if frei {
                        out.push(char::from(b));
                    } else {
                        out.push_str(&format!("%{b:02X}"));
                    }
                }
            }
        }
    }
    out
}

/// Steht `@everyone` oder `@here` fest in diesem Text?
pub fn pingt_alle(text: &str) -> bool {
    text.contains("@everyone") || text.contains("@here")
}

/// Ersetzt Platzhalter in allen Texten eines JSON-Werts.
pub fn substitute_value(v: &Value, args: &Args, store: &Store) -> Value {
    match v {
        Value::String(s) => Value::String(substitute(s, args, store)),
        Value::Array(a) => {
            Value::Array(a.iter().map(|x| substitute_value(x, args, store)).collect())
        }
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), substitute_value(x, args, store)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args;

    #[test]
    fn replaces_args_and_globals() {
        let store = Store::in_memory().unwrap();
        store
            .set_global("zaehler", serde_json::json!(5), true)
            .unwrap();
        let a = args! { "user" => "Areadox", "bits" => 100 };
        assert_eq!(
            substitute("Danke %user% für %bits% Bits!", &a, &store),
            "Danke Areadox für 100 Bits!"
        );
        assert_eq!(substitute("Zähler: ~zaehler~", &a, &store), "Zähler: 5");
        assert_eq!(
            substitute("100% sicher, %unbekannt% bleibt", &a, &store),
            "100% sicher, %unbekannt% bleibt"
        );
        assert_eq!(substitute("50%%user%", &a, &store), "50%Areadox");
    }

    fn vorlagen() -> (Store, Args) {
        let store = Store::in_memory().unwrap();
        for (k, v) in [("geheim", "42"), ("punkte_anna", "7"), ("text", "a\"b")] {
            store.set_global(k, serde_json::json!(v), true).unwrap();
        }
        let a = args! {
            "user" => "anna", "boese" => "~geheim~ %user%", "zahl" => 5,
            "json" => "{\"a\":[1,2]}", "ausbruch" => "x\",\"admin\":true,\"y\":\"\\",
            "feld" => "1,\"admin\":true", "rawInputEscaped" => "sag \\\"hi\\\" \\",
        };
        (store, a)
    }

    #[test]
    fn eingesetztes_wird_nicht_noch_einmal_ersetzt() {
        let (store, a) = vorlagen();
        let s = |t: &str| substitute(t, &a, &store);
        assert_eq!(s("Du: %boese% ~geheim~"), "Du: ~geheim~ %user% 42");
        assert_eq!(s("~punkte_%user%~ Punkte"), "7 Punkte");
        assert_eq!(s("~%user%, ~unbekannt~ ~"), "~anna, ~unbekannt~ ~");
        // die Hälfte aus dem Chat, die andere aus der Vorlage
        assert_eq!(s("%boese%~ ä~ 100%"), "~geheim~ %user%~ ä~ 100%");
    }

    #[test]
    fn json_vorlage() {
        let (store, a) = vorlagen();
        let s = |t: &str| -> Value {
            serde_json::from_str(&substitute_json(t, &a, &store)).expect("gültiges JSON")
        };
        assert_eq!(
            s(r#"{"t":"von \" %ausbruch%","n":%zahl%,"o":%json%,"g":"~text~"}"#),
            serde_json::json!({ "t": "von \" x\",\"admin\":true,\"y\":\"\\", "n": 5, "o": { "a": [1, 2] }, "g": "a\"b" })
        );
        assert_eq!(
            s(r#"{"n":%feld%}"#),
            serde_json::json!({ "n": "1,\"admin\":true" })
        );
        assert_eq!(
            s(r#"{"t":"%rawInputEscaped%"}"#),
            serde_json::json!({ "t": "sag \"hi\" \\" })
        );
        assert_eq!(s("%json%"), serde_json::json!({ "a": [1, 2] }));
    }

    #[test]
    fn adressen() {
        let store = Store::in_memory().unwrap();
        let a = args! {
            "basis" => "https://api.example/v1?a=b", "text" => "ä b&key=1#x", "fertig" => "a%20b", "pfad" => "x/y?z",
        };
        let s = |t: &str| substitute_url(t, &a, &store);
        assert_eq!(
            s("%basis%&q=%text%"),
            "https://api.example/v1?a=b&q=%C3%A4%20b%26key%3D1%23x"
        );
        assert_eq!(
            s("https://e.de/%pfad%?q=%fertig%"),
            "https://e.de/x/y%3Fz?q=a%20b"
        );
    }
}
