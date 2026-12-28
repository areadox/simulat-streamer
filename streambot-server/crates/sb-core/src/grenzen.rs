//! Was ein Benutzer darf, damit er andere auf demselben Server nicht stört: Ordner anderer Benutzer
//! bleiben zu, und wer kein Admin ist, kann weder die Platte noch den Arbeitsspeicher füllen.

use crate::Core;
use anyhow::{Result, anyhow, bail};
use parking_lot::{Mutex, RwLock};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Platz für die Dateien eines Benutzers, der kein Admin ist
const MAX_DATEIEN: u64 = 5 << 30;
/// Skripte, die bei ihm zugleich laufen; jedes darf bis zu 128 MB Arbeitsspeicher belegen
const MAX_SKRIPTE: usize = 16;
/// So lange gilt der gemessene Platz, danach wird neu gezählt
const MESSEN: Duration = Duration::from_secs(60);

pub(crate) struct Grenzen {
    begrenzt: AtomicBool,
    /// Ordner anderer Benutzer innerhalb des eigenen Dateiordners (der erste Admin hat den Hauptordner)
    fremd: RwLock<Vec<PathBuf>>,
    belegt: Mutex<Option<(Instant, u64)>>,
    skripte: Arc<Semaphore>,
}

impl Default for Grenzen {
    fn default() -> Self {
        Grenzen {
            begrenzt: AtomicBool::new(false),
            fremd: RwLock::default(),
            belegt: Mutex::default(),
            skripte: Arc::new(Semaphore::new(MAX_SKRIPTE)),
        }
    }
}

fn groesse(ordner: &Path) -> u64 {
    let mut summe = 0;
    let mut offen = vec![ordner.to_path_buf()];
    while let Some(d) = offen.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => offen.push(e.path()),
                Ok(_) => summe += e.metadata().map_or(0, |m| m.len()),
                Err(_) => {}
            }
        }
    }
    summe
}

/// Liegt `pfad` in `ordner`? Unter Windows und macOS ist `Anna` derselbe Ordner wie `anna`.
fn liegt_in(pfad: &Path, ordner: &Path) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        let klein = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        klein(pfad).starts_with(klein(ordner))
    } else {
        pfad.starts_with(ordner)
    }
}

impl Core {
    /// Grenzen für Benutzer ohne Admin-Rechte ein- oder ausschalten.
    pub fn begrenzen(&self, ja: bool) {
        self.grenzen.begrenzt.store(ja, Ordering::Relaxed);
    }

    pub fn begrenzt(&self) -> bool {
        self.grenzen.begrenzt.load(Ordering::Relaxed)
    }

    pub fn fremde_ordner(&self, ordner: Vec<PathBuf>) {
        *self.grenzen.fremd.write() = ordner;
    }

    /// Gehört dieser Pfad einem anderen Benutzer?
    pub fn ist_fremd(&self, pfad: &Path) -> bool {
        self.grenzen.fremd.read().iter().any(|o| liegt_in(pfad, o))
    }

    /// Vor dem Schreiben von `neu` Bytes in den Dateiordner.
    pub(crate) async fn platz_pruefen(&self, neu: usize) -> Result<()> {
        if !self.begrenzt() {
            return Ok(());
        }
        let bekannt = *self.grenzen.belegt.lock();
        let belegt = match bekannt {
            Some((t, n)) if t.elapsed() < MESSEN => n,
            _ => {
                let ordner = self.config.files_dir.clone();
                let n = tokio::task::spawn_blocking(move || groesse(&ordner)).await?;
                *self.grenzen.belegt.lock() = Some((Instant::now(), n));
                n
            }
        };
        if belegt + neu as u64 > MAX_DATEIEN {
            bail!(
                "Dein Speicherplatz ist voll (höchstens {} GB). Bitte alte Dateien löschen",
                MAX_DATEIEN >> 30
            );
        }
        if let Some((_, n)) = self.grenzen.belegt.lock().as_mut() {
            *n += neu as u64;
        }
        Ok(())
    }

    /// Platz für ein Skript, `None` = ohne Grenze. Er wird frei, wenn der Wert verschwindet.
    pub fn skript_platz(&self) -> Result<Option<OwnedSemaphorePermit>> {
        if !self.begrenzt() {
            return Ok(None);
        }
        // nicht warten: Skripte können andere starten und würden sich gegenseitig blockieren
        self.grenzen
            .skripte
            .clone()
            .try_acquire_owned()
            .map(Some)
            .map_err(|_| anyhow!("Es laufen schon {MAX_SKRIPTE} Skripte gleichzeitig"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Store};

    #[tokio::test]
    async fn grenzen() {
        let mut cfg = Config::from_env();
        cfg.files_dir = std::env::temp_dir().join(format!("sbgrenzen-{}", uuid::Uuid::new_v4()));
        let c = Core::new(cfg, Store::in_memory().unwrap());
        let alle: Vec<_> = (0..MAX_SKRIPTE + 1).map(|_| c.skript_platz()).collect();
        assert!(alle.iter().all(|p| p.is_ok()), "Admins ohne Grenze");
        c.begrenzen(true);
        let alle: Vec<_> = (0..MAX_SKRIPTE)
            .map(|_| c.skript_platz().unwrap())
            .collect();
        assert!(c.skript_platz().is_err());
        drop(alle);
        assert!(c.skript_platz().is_ok());

        c.write_bytes("a/b.txt", b"abc", false).await.unwrap();
        c.write_bytes("c.txt", b"de", false).await.unwrap();
        assert_eq!(groesse(&c.config.files_dir), 5);
        *c.grenzen.belegt.lock() = Some((Instant::now(), MAX_DATEIEN - 1));
        assert!(c.write_bytes("d.txt", b"zu viel", false).await.is_err());
        c.begrenzen(false);
        c.write_bytes("d.txt", b"geht", false).await.unwrap();
        std::fs::remove_dir_all(&c.config.files_dir).unwrap();
    }
}
