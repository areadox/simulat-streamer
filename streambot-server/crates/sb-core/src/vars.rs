//! Platzhalter: `%argument%` und `~globaleVariable~`.

use crate::event::Args;
use crate::store::Store;
use crate::util::value_to_text;
use serde_json::Value;

fn is_key_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | ':')
}

fn replace_delim(text: &str, delim: char, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(delim) {
        out.push_str(&rest[..start]);
        let after = &rest[start + delim.len_utf8()..];
        if let Some(end) = after.find(delim) {
            let key = &after[..end];
            if !key.is_empty()
                && key.chars().all(is_key_char)
                && let Some(v) = lookup(key)
            {
                out.push_str(&v);
                rest = &after[end + delim.len_utf8()..];
                continue;
            }
        }
        out.push(delim);
        rest = after;
    }
    out.push_str(rest);
    out
}

pub fn substitute(text: &str, args: &Args, store: &Store) -> String {
    if !text.contains('%') && !text.contains('~') {
        return text.to_string();
    }
    let step = replace_delim(text, '%', &|k| args.get(k).map(value_to_text));
    replace_delim(&step, '~', &|k| {
        store.get_global(k, true).map(|v| value_to_text(&v))
    })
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
}
