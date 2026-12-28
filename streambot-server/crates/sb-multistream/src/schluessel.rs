//! Die SRT-Adresse samt Passwort verschlüsselt an das OBS-Plugin schicken.
//!
//! Im Heimnetz läuft obs-websocket ohne TLS. Das Plugin nennt deshalb in seinem Status einen
//! öffentlichen Schlüssel (X25519, bei jedem Start von OBS neu). Der Server erzeugt für jede Nachricht
//! einen eigenen, und beide berechnen daraus denselben Schlüssel für XChaCha20-Poly1305. Gegenstück:
//! `obs-plugin/src/schluessel.cpp`.

use anyhow::{Result, anyhow, bail};
use aws_lc_rs::agreement::{EphemeralPrivateKey, UnparsedPublicKey, X25519, agree_ephemeral};
use aws_lc_rs::rand::SystemRandom;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const KENNUNG: &[u8] = b"simulat-streamer-plugin-1";

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn aus_hex(t: &str) -> Option<Vec<u8>> {
    if t.len() % 2 != 0 || !t.is_ascii() {
        return None;
    }
    (0..t.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok())
        .collect()
}

fn ableiten(gemeinsam: &[u8], server: &[u8], plugin: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    for teil in [KENNUNG, gemeinsam, server, plugin] {
        h.update(teil);
    }
    h.finalize().into()
}

/// `{schluessel, nonce, daten}` (hexadezimal) für die Anfrage „einstellen“; in `daten` steht hinten
/// die Prüfsumme (16 Bytes).
pub(crate) fn verschliessen(plugin: &str, text: &str) -> Result<Value> {
    let plugin = aus_hex(plugin)
        .filter(|k| k.len() == 32)
        .ok_or_else(|| anyhow!("Das OBS-Plugin hat einen ungültigen Schlüssel geschickt"))?;
    let fehler = || anyhow!("Schlüsselaustausch mit dem OBS-Plugin fehlgeschlagen");
    let geheim =
        EphemeralPrivateKey::generate(&X25519, &SystemRandom::new()).map_err(|_| fehler())?;
    let server = geheim.compute_public_key().map_err(|_| fehler())?;
    let schluessel = agree_ephemeral(
        geheim,
        &UnparsedPublicKey::new(&X25519, &plugin),
        fehler(),
        |k| Ok(ableiten(k, server.as_ref(), &plugin)),
    )?;
    let nonce: [u8; 24] = rand::random();
    let Ok(daten) =
        XChaCha20Poly1305::new(&schluessel.into()).encrypt(&XNonce::from(nonce), text.as_bytes())
    else {
        bail!(fehler());
    };
    Ok(json!({ "schluessel": hex(server.as_ref()), "nonce": hex(&nonce), "daten": hex(&daten) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        let plugin = EphemeralPrivateKey::generate(&X25519, &SystemRandom::new()).unwrap();
        let oeffentlich = plugin.compute_public_key().unwrap();
        let text = "srt://h:9000?passphrase=geheim";
        let v = verschliessen(&hex(oeffentlich.as_ref()), text).unwrap();
        assert!(!v.to_string().contains("geheim"));
        let feld = |n: &str| aus_hex(v[n].as_str().unwrap()).unwrap();
        let server = feld("schluessel");
        let k = agree_ephemeral(plugin, &UnparsedPublicKey::new(&X25519, &server), (), |k| {
            Ok(ableiten(k, &server, oeffentlich.as_ref()))
        })
        .unwrap();
        let nonce: [u8; 24] = feld("nonce").try_into().unwrap();
        let klar = XChaCha20Poly1305::new(&k.into())
            .decrypt(&XNonce::from(nonce), &feld("daten")[..])
            .unwrap();
        assert_eq!(klar, text.as_bytes());
    }

    #[test]
    fn unbrauchbare_schluessel() {
        for k in [
            "",
            "abc",
            "äö",
            &"00".repeat(31),
            &"00".repeat(32),
            &"zz".repeat(32),
        ] {
            assert!(verschliessen(k, "x").is_err(), "{k}");
        }
    }
}
