use anyhow::{Result, bail};
use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

/// base64(sha256(text)) – so rechnen Streamer.bot und OBS bei der Anmeldung.
pub fn sha256_b64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(text.as_bytes()))
}

pub fn random_b64(len: usize) -> String {
    let bytes: Vec<u8> = (0..len).map(|_| rand::random::<u8>()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Pfad relativ zu `root` auflösen, ohne aus `root` herauszukommen.
pub fn safe_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = rel.trim().replace('\\', "/");
    let p = Path::new(rel.trim_start_matches("./"));
    let mut out = root.to_path_buf();
    for c in p.components() {
        match c {
            Component::Normal(s) => {
                let name = s.to_string_lossy();
                if cfg!(windows) && !windows_name(&name) {
                    bail!("Name nicht erlaubt: {name}");
                }
                out.push(s);
            }
            Component::CurDir => {}
            _ => bail!("Pfad nicht erlaubt: {rel} (nur relativ zum Dateiordner, ohne ..)"),
        }
    }
    Ok(out)
}

/// Unter Windows wäre `C:x` mitten im Pfad ein anderes Laufwerk, `a.html::$DATA` ein anderer Name
/// für `a.html`, und `con` oder `com1` sind Geräte. Endende Punkte und Leerzeichen lässt Windows weg.
fn windows_name(name: &str) -> bool {
    let stamm = name.split('.').next().unwrap_or("").trim_end();
    let stamm = stamm.to_ascii_lowercase();
    let geraet = matches!(
        stamm.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) || ["com", "lpt"]
        .iter()
        .filter_map(|p| stamm.strip_prefix(p))
        .any(|z| z.chars().count() == 1 && z.chars().all(|c| "0123456789¹²³".contains(c)));
    !geraet
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"|?*"#.contains(c))
}

/// Wert als Text, wie er in Platzhaltern erscheint.
pub fn value_to_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Feld `k` aus den Parametern einer Funktion als Text, leer wenn es fehlt.
pub fn p(v: &serde_json::Value, k: &str) -> String {
    v.get(k).map(value_to_text).unwrap_or_default()
}

/// So viel dürfen „URL abrufen“ und Skripte auf einmal laden.
pub const MAX_ABRUF: usize = 10 << 20;

/// Antwort laden, aber abbrechen, sobald sie größer als `max` Bytes ist.
pub async fn begrenzt_laden(mut r: reqwest::Response, max: usize) -> Result<Vec<u8>> {
    let zu_gross = || anyhow::anyhow!("Antwort zu groß (max. {} MB)", max >> 20);
    if r.content_length().is_some_and(|n| n > max as u64) {
        return Err(zu_gross());
    }
    let mut daten = Vec::new();
    while let Some(teil) = r.chunk().await? {
        if daten.len() + teil.len() > max {
            return Err(zu_gross());
        }
        daten.extend_from_slice(&teil);
    }
    Ok(daten)
}

pub async fn begrenzt_text(r: reqwest::Response, max: usize) -> Result<String> {
    let daten = begrenzt_laden(r, max).await?;
    let daten = daten.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&daten);
    Ok(String::from_utf8_lossy(daten).into_owned())
}

/// Funktion eines Moduls anmelden: `op!(core, modul, "name", "Beschreibung", |modul, params| …)`
#[macro_export]
macro_rules! op {
    ($core:expr, $modul:expr, $name:expr, $desc:expr, |$m:ident, $v:ident| $body:expr) => {{
        let modul = $modul.clone();
        $core.register_op($name, $desc, move |_, $v| {
            let $m = modul.clone();
            async move { $body }
        });
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_path_blocks_escape() {
        let root = Path::new("/data/files");
        assert_eq!(
            safe_path(root, "a/b.txt").unwrap(),
            Path::new("/data/files/a/b.txt")
        );
        assert_eq!(
            safe_path(root, "a\\b.txt").unwrap(),
            Path::new("/data/files/a/b.txt")
        );
        assert!(safe_path(root, "../x").is_err());
        assert!(safe_path(root, "/etc/passwd").is_err());
        assert!(safe_path(root, "a/../../x").is_err());
    }

    #[test]
    fn windows_namen() {
        for n in [
            "a.txt",
            "alert-overlay",
            "Ton 1.mp3",
            "common.js",
            "com10",
            ".x",
        ] {
            assert!(windows_name(n), "{n}");
        }
        for n in [
            "C:x",
            "a.html::$DATA",
            "con",
            "NUL.txt",
            "com1.log",
            "a.",
            "a ",
            "a?",
        ] {
            assert!(!windows_name(n), "{n}");
        }
        #[cfg(windows)]
        assert!(safe_path(Path::new("x"), "a/C:b").is_err());
    }

    #[test]
    fn sha_matches_known_value() {
        // echo -n "abc" | sha256sum | xxd -r -p | base64
        assert_eq!(
            sha256_b64("abc"),
            "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0="
        );
    }
}
