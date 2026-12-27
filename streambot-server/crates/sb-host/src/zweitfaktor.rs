//! Zweiter Faktor für die Weboberfläche: Einmalcodes aus einer Authenticator-App (TOTP, RFC 6238).
//!
//! Nach dem Passwort fragt die Oberfläche einen Code ab und merkt sich den Browser für 30 Tage über
//! ein signiertes Cookie. Programme wie das Stream-Deck-Plugin können keinen Code eingeben, sie
//! bekommen ein eigenes App-Passwort, das nur für Actions und Funktionen gilt.

use crate::{Host, Instance};
use anyhow::{Result, bail};
use rand::Rng;
use sb_core::util::sha256_b64;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::sync::Arc;

const EINSTELLUNG: &str = "zweitfaktor";
/// Legt der Admin diese (leere) Datei in den Schlüsselordner, schaltet der nächste Start den zweiten
/// Faktor bei allen aus, z. B. nach einem verlorenen Handy.
pub(crate) const AUS_DATEI: &str = "zweitfaktor-aus";
const SCHRITT: i64 = 30;
pub const GEMERKT_TAGE: i64 = 30;
const BASE32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

#[derive(Serialize, Deserialize)]
struct Daten {
    /// gemeinsames Geheimnis mit der App, base32
    geheim: String,
    /// Hash des App-Passworts
    app: String,
}

fn zufall(n: usize) -> String {
    let mut r = rand::rng();
    (0..n)
        .map(|_| BASE32[r.random_range(0..32)] as char)
        .collect()
}

fn base32(text: &str) -> Vec<u8> {
    let (mut wert, mut bits, mut out) = (0u32, 0, Vec::new());
    for z in text.bytes() {
        let Some(i) = BASE32.iter().position(|b| *b == z.to_ascii_uppercase()) else {
            continue;
        };
        wert = (wert << 5) | i as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((wert >> bits) as u8);
        }
    }
    out
}

fn hmac_sha1(schluessel: &[u8], text: &[u8]) -> [u8; 20] {
    // unsere Schlüssel sind mit 20 Bytes immer kürzer als ein Block
    let mut block = [0u8; 64];
    block[..schluessel.len()].copy_from_slice(schluessel);
    let innen = Sha1::new()
        .chain_update(block.map(|b| b ^ 0x36))
        .chain_update(text)
        .finalize();
    Sha1::new()
        .chain_update(block.map(|b| b ^ 0x5c))
        .chain_update(innen)
        .finalize()
        .into()
}

fn code(geheim: &str, schritt: i64) -> String {
    let h = hmac_sha1(&base32(geheim), &schritt.to_be_bytes());
    let ab = (h[19] & 0xf) as usize;
    let n = u32::from_be_bytes([h[ab] & 0x7f, h[ab + 1], h[ab + 2], h[ab + 3]]);
    format!("{:06}", n % 1_000_000)
}

/// Zeitschritt, zu dem der Code passt. Die Uhr des Handys darf 30 Sekunden danebenliegen.
fn passender_schritt(geheim: &str, eingabe: &str, zeit: i64) -> Option<i64> {
    let eingabe: String = eingabe.chars().filter(|c| !c.is_whitespace()).collect();
    let jetzt = zeit / SCHRITT;
    (jetzt - 1..=jetzt + 1).find(|s| code(geheim, *s) == eingabe)
}

fn merker(geheim: &str, name: &str, pw_hash: &str, bis: i64) -> String {
    let innen = sha256_b64(&format!("{geheim}\0{name}\0{pw_hash}\0{bis}"));
    sha256_b64(&format!("{geheim}\0{innen}"))
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

pub fn neues_geheimnis() -> String {
    zufall(32)
}

impl Instance {
    fn zweitfaktor(&self) -> Option<Daten> {
        self.core.store.setting(EINSTELLUNG)
    }

    pub fn zweitfaktor_an(&self) -> bool {
        self.zweitfaktor().is_some()
    }

    /// Einschalten, wenn der erste Code stimmt. Gibt das App-Passwort zurück, es ist nur jetzt lesbar.
    pub fn zweitfaktor_einschalten(&self, geheim: &str, eingabe: &str) -> Result<String> {
        if base32(geheim).len() != 20 {
            bail!("Ungültiges Geheimnis, bitte neu anfangen");
        }
        let jetzt = chrono::Utc::now().timestamp();
        if passender_schritt(geheim, eingabe, jetzt).is_none() {
            bail!("Der Code stimmt nicht. Geht die Uhr des Handys richtig?");
        }
        let app = format!("app-{}", zufall(32).to_lowercase());
        self.core.store.set_setting(
            EINSTELLUNG,
            &Daten {
                geheim: geheim.into(),
                app: sha256_b64(&app),
            },
        )?;
        Ok(app)
    }

    pub fn zweitfaktor_ausschalten(&self) -> Result<()> {
        self.core.store.delete_setting(EINSTELLUNG)
    }

    /// Prüft einen Code; jeder gilt nur einmal.
    pub fn zweitfaktor_code(&self, eingabe: &str) -> bool {
        let Some(d) = self.zweitfaktor() else {
            return false;
        };
        let jetzt = chrono::Utc::now().timestamp();
        let Some(s) = passender_schritt(&d.geheim, eingabe, jetzt) else {
            return false;
        };
        let mut letzter = self.letzter_code.lock();
        if s <= *letzter {
            return false;
        }
        *letzter = s;
        true
    }

    /// Wert für das Cookie, mit dem dieser Browser 30 Tage lang keinen Code mehr braucht. Nach
    /// einer Passwortänderung oder neuem Einrichten gilt er nicht mehr.
    pub fn browser_merken(&self) -> Option<String> {
        let d = self.zweitfaktor()?;
        let bis = chrono::Utc::now().timestamp() + GEMERKT_TAGE * 86400;
        let u = self.user.read();
        Some(format!(
            "{bis}.{}",
            merker(&d.geheim, &u.name, &u.pw_hash, bis)
        ))
    }

    pub fn browser_bekannt(&self, wert: &str) -> bool {
        let Some(d) = self.zweitfaktor() else {
            return true;
        };
        let Some((bis, m)) = wert.split_once('.') else {
            return false;
        };
        let Ok(bis) = bis.parse::<i64>() else {
            return false;
        };
        let u = self.user.read();
        bis > chrono::Utc::now().timestamp() && merker(&d.geheim, &u.name, &u.pw_hash, bis) == m
    }
}

impl Host {
    /// Anmeldung eines Programms mit seinem App-Passwort.
    pub fn app_login(&self, name: &str, pw: &str) -> Option<Arc<Instance>> {
        if !pw.starts_with("app-") {
            return None;
        }
        let inst = self.get(name)?;
        (inst.zweitfaktor()?.app == sha256_b64(pw)).then_some(inst)
    }

    /// Beim Start: [`AUS_DATEI`] beachten.
    pub(crate) fn zweitfaktor_notausgang(&self) -> Result<()> {
        let datei = self.config.schluessel_ordner().join(AUS_DATEI);
        if datei.exists() {
            for i in self.instances() {
                i.zweitfaktor_ausschalten()?;
            }
            std::fs::remove_file(datei)?;
            tracing::warn!("Zweiter Faktor bei allen Benutzern ausgeschaltet");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_wie_im_standard() {
        // Testwerte aus RFC 6238 (letzte 6 Stellen), Geheimnis „12345678901234567890“
        let g = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(base32(g), b"12345678901234567890");
        for (zeit, soll) in [
            (59, "287082"),
            (1111111109, "081804"),
            (20000000000, "353130"),
        ] {
            assert_eq!(code(g, zeit / SCHRITT), soll);
        }
        assert_eq!(passender_schritt(g, "287 082", 80), Some(1));
        assert_eq!(passender_schritt(g, "287082", 120), None);
        assert_eq!(base32(&neues_geheimnis()).len(), 20);
    }
}
