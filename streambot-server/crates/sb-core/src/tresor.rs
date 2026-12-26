//! Verschlüsselung der gespeicherten Zugänge (Stream-Keys, Tokens, Passwörter).
//!
//! In den Datenbanken stehen Zugänge nur verschlüsselt (XChaCha20-Poly1305). Der Schlüssel liegt in
//! einer eigenen Datei außerhalb des Datenordners: Eine Datenbank oder Sicherung allein nützt nichts.
//! Unverschlüsselte Werte aus älteren Versionen stellt [`Tabelle::verschluesseln`] beim Start um.

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rusqlite::{Connection, params};
use std::io::Write as _;
use std::path::Path;

/// Kennzeichen verschlüsselter Werte (JSON kann so nicht anfangen).
const PREFIX: &str = "verschl1:";
const DATEI: &str = "streambot.key";
const NONCE: usize = 24;
/// Kennzeichen der Zeile mit dem Schlüssel in einer heruntergeladenen Schlüsseldatei.
const KOPIE: &str = "streambot-schluessel-1:";
/// Name der heruntergeladenen Schlüsseldatei.
pub const KOPIE_DATEI: &str = "streambot-schluessel.txt";
/// Mindestlänge für das Passwort der Schlüsseldatei: Wer sie hat, kann beliebig oft raten.
pub const KOPIE_PASSWORT_MIN: usize = 12;

pub struct Tresor {
    cipher: XChaCha20Poly1305,
    schluessel: [u8; 32],
}

impl Tresor {
    /// Neuer zufälliger Schlüssel, noch nicht gespeichert.
    pub fn neu() -> Self {
        Self::aus(rand::random())
    }

    fn aus(schluessel: [u8; 32]) -> Self {
        Tresor {
            cipher: XChaCha20Poly1305::new(&schluessel.into()),
            schluessel,
        }
    }

    /// Schlüssel aus dem Ordner lesen; `None`, wenn es noch keinen gibt.
    pub fn laden(dir: &Path) -> Result<Option<Self>> {
        let pfad = dir.join(DATEI);
        let text = match std::fs::read_to_string(&pfad) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("Schlüsseldatei {pfad:?}")),
        };
        let bytes: [u8; 32] = B64
            .decode(text.trim())
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| {
                anyhow!("Schlüsseldatei {pfad:?} ist beschädigt, bitte die Kopie zurückspielen")
            })?;
        Ok(Some(Self::aus(bytes)))
    }

    /// Schlüssel dauerhaft ablegen (nur für den Dienst lesbar). Überschreibt nie einen vorhandenen.
    pub fn speichern(&self, dir: &Path) -> Result<()> {
        let pfad = dir.join(DATEI);
        self.ablegen(dir, &pfad)
            .with_context(|| format!("Schlüsseldatei {pfad:?} kann nicht angelegt werden"))
    }

    fn ablegen(&self, dir: &Path, pfad: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{DATEI}.tmp"));
        let _ = std::fs::remove_file(&tmp);
        let mut opt = std::fs::OpenOptions::new();
        opt.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
            opt.mode(0o600);
        }
        let mut f = opt.open(&tmp)?;
        writeln!(f, "{}", B64.encode(self.schluessel))?;
        // Der Schlüssel muss sicher auf der Platte sein, bevor etwas damit verschlüsselt wird.
        f.sync_all()?;
        if pfad.exists() {
            bail!("Datei gibt es schon");
        }
        std::fs::rename(&tmp, pfad)?;
        #[cfg(unix)]
        std::fs::File::open(dir)?.sync_all()?;
        Ok(())
    }

    /// Schlüssel als Textdatei zum Aufbewahren, mit einem Passwort verschlüsselt.
    pub fn kopie(&self, passwort: &str) -> Result<String> {
        if passwort.chars().count() < KOPIE_PASSWORT_MIN {
            bail!("Das Passwort für die Datei braucht mindestens {KOPIE_PASSWORT_MIN} Zeichen");
        }
        let salz: [u8; 16] = rand::random();
        let geheim =
            Self::aus_passwort(passwort, &salz)?.zu(KOPIE, &B64.encode(self.schluessel))?;
        Ok(format!(
            "Schlüssel deines Simulat-Streamer-Servers, mit deinem Passwort geschützt.\n\
             Getrennt von den Sicherungen aufbewahren. Zurückspielen: Datei in den Ordner schluessel/ legen, dann im\n\
             Ordner streambot-server: docker compose run --rm streambot streambot schluessel-wiederherstellen\n\
             (beim Programm unter Windows: im Startmenü „Schlüssel wiederherstellen“; Mac und Linux: siehe Hilfe)\n\n\
             {KOPIE}{}:{geheim}\n",
            B64.encode(salz)
        ))
    }

    /// Liest eine mit [`Tresor::kopie`] erzeugte Datei.
    pub fn aus_kopie(text: &str, passwort: &str) -> Result<Self> {
        let (salz, geheim) = text
            .lines()
            .find_map(|z| z.trim().strip_prefix(KOPIE))
            .and_then(|z| z.split_once(':'))
            .ok_or_else(|| anyhow!("Das ist keine Schlüsseldatei dieses Servers"))?;
        let b64 = Self::aus_passwort(passwort, &B64.decode(salz)?)?
            .auf(KOPIE, geheim)
            .map_err(|_| anyhow!("Falsches Passwort oder beschädigte Datei"))?;
        let bytes: [u8; 32] = B64
            .decode(b64)?
            .try_into()
            .map_err(|_| anyhow!("Schlüsseldatei beschädigt"))?;
        Ok(Self::aus(bytes))
    }

    /// Argon2id mit 64 MiB und 3 Durchgängen, damit Ausprobieren teuer bleibt.
    fn aus_passwort(passwort: &str, salz: &[u8]) -> Result<Self> {
        let params = argon2::Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| anyhow!("{e}"))?;
        let mut out = [0u8; 32];
        argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
            .hash_password_into(passwort.as_bytes(), salz, &mut out)
            .map_err(|e| anyhow!("{e}"))?;
        Ok(Self::aus(out))
    }

    /// Schlüssel im Ordner durch diesen ersetzen; ein anderer vorhandener bleibt daneben liegen.
    /// `false`, wenn genau dieser Schlüssel schon da ist.
    pub fn einsetzen(&self, dir: &Path) -> Result<bool> {
        if let Ok(Some(da)) = Self::laden(dir)
            && da.schluessel == self.schluessel
        {
            return Ok(false);
        }
        let pfad = dir.join(DATEI);
        if pfad.exists() {
            let zeit = chrono::Local::now().format("%Y%m%d-%H%M%S");
            std::fs::rename(&pfad, dir.join(format!("{DATEI}.alt-{zeit}")))?;
        }
        self.speichern(dir)?;
        Ok(true)
    }

    /// `zweck` bindet den Wert an seinen Platz: Vertauschte Werte lassen sich nicht lesen.
    pub fn zu(&self, zweck: &str, klartext: &str) -> Result<String> {
        let nonce: [u8; NONCE] = rand::random();
        let payload = Payload {
            msg: klartext.as_bytes(),
            aad: zweck.as_bytes(),
        };
        let geheim = self
            .cipher
            .encrypt(&XNonce::from(nonce), payload)
            .map_err(|_| anyhow!("Verschlüsseln fehlgeschlagen"))?;
        let mut roh = nonce.to_vec();
        roh.extend(geheim);
        Ok(format!("{PREFIX}{}", B64.encode(roh)))
    }

    /// Wert lesen. Unverschlüsselte Werte aus älteren Versionen kommen unverändert zurück.
    pub fn auf(&self, zweck: &str, wert: &str) -> Result<String> {
        let Some(b64) = wert.strip_prefix(PREFIX) else {
            return Ok(wert.to_string());
        };
        let roh = B64.decode(b64)?;
        let (nonce, geheim) = roh
            .split_first_chunk::<NONCE>()
            .ok_or_else(|| anyhow!("Verschlüsselter Wert ist zu kurz"))?;
        let payload = Payload {
            msg: geheim,
            aad: zweck.as_bytes(),
        };
        let klar = self
            .cipher
            .decrypt(&XNonce::from(*nonce), payload)
            .map_err(|_| anyhow!("Der Schlüssel passt nicht zu {zweck}"))?;
        Ok(String::from_utf8(klar)?)
    }
}

/// Tabelle mit geheimen Werten: Zeile = `name`, Geheimnis = `wert`.
pub struct Tabelle {
    tabelle: &'static str,
    name: &'static str,
    wert: &'static str,
}

/// Einstellungen eines Benutzers (`streambot.db`).
pub const EINSTELLUNGEN: Tabelle = Tabelle {
    tabelle: "settings",
    name: "key",
    wert: "value",
};
/// WebSocket-Passwörter (`users.db`).
pub const BENUTZER: Tabelle = Tabelle {
    tabelle: "users",
    name: "name",
    wert: "ws_password",
};

impl Tabelle {
    pub fn zweck(&self, name: &str) -> String {
        format!("{}/{name}", self.tabelle)
    }

    fn zeilen(&self, conn: &Connection) -> Result<Vec<(String, String)>> {
        if !conn.table_exists(None, self.tabelle)? {
            return Ok(Vec::new());
        }
        let mut stmt = conn.prepare(&format!(
            "SELECT {}, {} FROM {}",
            self.name, self.wert, self.tabelle
        ))?;
        let zeilen = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(zeilen.collect::<rusqlite::Result<_>>()?)
    }

    /// Namen der Werte, die sich mit diesem Schlüssel nicht lesen lassen.
    pub fn unlesbar(&self, conn: &Connection, tresor: &Tresor) -> Result<Vec<String>> {
        Ok(self
            .zeilen(conn)?
            .into_iter()
            .filter(|(n, w)| tresor.auf(&self.zweck(n), w).is_err())
            .map(|(n, _)| n)
            .collect())
    }

    /// Stellt unverschlüsselte Werte um (alle oder keinen) und tilgt ihre Reste aus der Datei.
    /// Liefert die Zahl der umgestellten Werte.
    pub fn verschluesseln(&self, conn: &mut Connection, tresor: &Tresor) -> Result<usize> {
        let offen: Vec<_> = self
            .zeilen(conn)?
            .into_iter()
            .filter(|(_, w)| !w.is_empty() && !w.starts_with(PREFIX))
            .collect();
        if offen.is_empty() {
            return Ok(0);
        }
        let tx = conn.transaction()?;
        for (name, klar) in &offen {
            let zweck = self.zweck(name);
            let geheim = tresor.zu(&zweck, klar)?;
            if tresor.auf(&zweck, &geheim)? != *klar {
                bail!("Prüfung nach dem Verschlüsseln fehlgeschlagen ({zweck})");
            }
            tx.execute(
                &format!(
                    "UPDATE {} SET {} = ?2 WHERE {} = ?1",
                    self.tabelle, self.wert, self.name
                ),
                params![name, geheim],
            )?;
        }
        tx.commit()?;
        // Gelöschter Text bleibt sonst in freien Bereichen der Datei und im WAL lesbar.
        if let Err(e) = conn.execute_batch(
            "PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
        ) {
            tracing::warn!("Alte Klartext-Reste nicht aus der Datenbank entfernt: {e}");
        }
        Ok(offen.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        let t = Tresor::neu();
        let a = t.zu("settings/x", "geheim").unwrap();
        assert!(a.starts_with(PREFIX) && !a.contains("geheim"));
        assert_ne!(a, t.zu("settings/x", "geheim").unwrap(), "jedes Mal anders");
        assert_eq!(t.auf("settings/x", &a).unwrap(), "geheim");
        assert_eq!(t.auf("settings/x", "{\"alt\":1}").unwrap(), "{\"alt\":1}");
        assert!(t.auf("settings/y", &a).is_err(), "an den Platz gebunden");
        assert!(Tresor::neu().auf("settings/x", &a).is_err());
        assert!(t.auf("settings/x", PREFIX).is_err());
    }

    #[test]
    fn kopie_mit_passwort() {
        let t = Tresor::neu();
        assert!(t.kopie("zu kurz").is_err());
        let text = t.kopie("ein langes Passwort").unwrap();
        assert!(!text.contains(&B64.encode(t.schluessel)));
        assert!(Tresor::aus_kopie(&text, "ein falsches Passwort").is_err());
        assert!(Tresor::aus_kopie("irgendwas", "ein langes Passwort").is_err());
        // Windows-Zeilenenden dürfen nicht stören
        let k = Tresor::aus_kopie(&text.replace('\n', "\r\n"), "ein langes Passwort").unwrap();
        assert_eq!(k.schluessel, t.schluessel);

        let dir = std::env::temp_dir().join(format!("tresor-{}", uuid::Uuid::new_v4()));
        assert!(k.einsetzen(&dir).unwrap());
        assert!(!k.einsetzen(&dir).unwrap());
        assert!(Tresor::neu().einsetzen(&dir).unwrap());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "alter bleibt");
    }

    #[test]
    fn schluesseldatei() {
        let dir = std::env::temp_dir().join(format!("tresor-{}", uuid::Uuid::new_v4()));
        assert!(Tresor::laden(&dir).unwrap().is_none());
        let t = Tresor::neu();
        t.speichern(&dir).unwrap();
        assert!(Tresor::neu().speichern(&dir).is_err(), "nie überschreiben");
        assert_eq!(
            Tresor::laden(&dir).unwrap().unwrap().schluessel,
            t.schluessel
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modus = std::fs::metadata(dir.join(DATEI)).unwrap().permissions();
            assert_eq!(modus.mode() & 0o777, 0o600);
        }
        std::fs::write(dir.join(DATEI), "kaputt").unwrap();
        assert!(Tresor::laden(&dir).is_err());
    }
}
