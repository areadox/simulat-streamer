//! Passwort-Hashes: Argon2id (OWASP-Empfehlung: 19 MiB, 2 Durchgänge). Ältere Hashes
//! (SHA-256 in Schleife) werden noch erkannt und beim nächsten Login ersetzt.

use argon2::Argon2;
use base64::Engine as _;
use sb_core::util::sha256_b64;

const KENNUNG: &str = "argon2id:";
const ALTE_RUNDEN: usize = 20_000;

pub fn hash_neu(salt: &str, pw: &str) -> String {
    let mut out = [0u8; 32];
    Argon2::default()
        .hash_password_into(pw.as_bytes(), salt.as_bytes(), &mut out)
        .expect("Argon2 mit festen Werten");
    format!(
        "{KENNUNG}{}",
        base64::engine::general_purpose::STANDARD.encode(out)
    )
}

pub fn hash_alt(salt: &str, pw: &str) -> String {
    let mut h = sha256_b64(&format!("{salt}:{pw}"));
    for _ in 0..ALTE_RUNDEN {
        h = sha256_b64(&format!("{salt}{h}"));
    }
    h
}

pub fn veraltet(hash: &str) -> bool {
    !hash.starts_with(KENNUNG)
}

pub fn passt(salt: &str, pw: &str, hash: &str) -> bool {
    let h = if veraltet(hash) {
        hash_alt(salt, pw)
    } else {
        hash_neu(salt, pw)
    };
    // ohne vorzeitigen Abbruch vergleichen
    h.len() == hash.len() && h.bytes().zip(hash.bytes()).fold(0, |a, (x, y)| a | (x ^ y)) == 0
}
