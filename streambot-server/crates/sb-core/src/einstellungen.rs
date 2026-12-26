//! Einstellungsdatei des Programms (`einstellungen.env`), aufgebaut wie die `.env` für Docker.

use anyhow::{Context, Result, bail};
use std::path::Path;

pub const ZEILENENDE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// Alle Einträge `NAME=Wert`; leere Zeilen und Kommentare (`#`) zählen nicht.
pub fn lesen(text: &str) -> Vec<(String, String)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|z| !z.starts_with('#'))
        .filter_map(|z| z.split_once('='))
        .map(|(k, v)| {
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(v);
            (k.trim().to_string(), v.to_string())
        })
        .filter(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect()
}

/// Einen Eintrag ändern oder anhängen; alles andere in der Datei bleibt, wie es ist.
pub fn setzen(datei: &Path, name: &str, wert: &str) -> Result<()> {
    if wert.contains(['\r', '\n', '"']) {
        bail!("Ungültiger Wert für {name}");
    }
    let alt = match std::fs::read_to_string(datei) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("{datei:?} nicht lesbar")),
    };
    let neu = format!("{name}={wert}");
    let mut gefunden = false;
    let mut zeilen: Vec<&str> = Vec::new();
    for z in alt.lines() {
        if z.split_once('=').is_some_and(|(k, _)| k.trim() == name) {
            if !gefunden {
                zeilen.push(&neu);
            }
            gefunden = true;
        } else {
            zeilen.push(z);
        }
    }
    if !gefunden {
        zeilen.push(&neu);
    }
    let tmp = datei.with_extension("tmp");
    std::fs::write(&tmp, zeilen.join(ZEILENENDE) + ZEILENENDE)?;
    std::fs::rename(&tmp, datei).with_context(|| format!("{datei:?} nicht gespeichert"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lesen_und_setzen() {
        let d = std::env::temp_dir().join(format!("sb-env-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("einstellungen.env");
        std::fs::write(&f, "# Hinweis\n#B=0\nA=1\n\nB = \"zwei = 2\"\n").unwrap();
        setzen(&f, "A", "3").unwrap();
        setzen(&f, "C", "x").unwrap();
        assert!(setzen(&f, "C", "x\nD=1").is_err());
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.starts_with(&["# Hinweis", "#B=0", ""].join(ZEILENENDE)));
        let p = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(lesen(&t), [p("A", "3"), p("B", "zwei = 2"), p("C", "x")]);
    }
}
