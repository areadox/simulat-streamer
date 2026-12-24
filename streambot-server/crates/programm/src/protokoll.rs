//! Meldungen in `protokoll/simulat-streamer.log`, weil das Programm kein Konsolenfenster hat.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const DATEI: &str = "simulat-streamer.log";
const HOECHSTENS: u64 = 5 << 20;

/// Wird die Datei zu groß, heißt sie `…alt.log` und es geht mit einer leeren weiter.
struct Protokoll {
    pfad: PathBuf,
    datei: File,
    groesse: u64,
}

impl Protokoll {
    fn oeffnen(pfad: PathBuf) -> std::io::Result<Self> {
        let datei = File::options().create(true).append(true).open(&pfad)?;
        let groesse = datei.metadata()?.len();
        Ok(Protokoll {
            pfad,
            datei,
            groesse,
        })
    }
}

impl Write for Protokoll {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.groesse > HOECHSTENS {
            // Klappt das Umbenennen nicht, weil ein Editor die Datei festhält, geht es in ihr weiter.
            let _ = std::fs::rename(&self.pfad, self.pfad.with_extension("alt.log"));
            *self = Self::oeffnen(self.pfad.clone())?;
            if self.groesse > HOECHSTENS {
                self.groesse = 0;
            }
        }
        let n = self.datei.write(b)?;
        self.groesse += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.datei.flush()
    }
}

pub fn starten(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let filter = tracing_subscriber::EnvFilter::try_from_env("STREAMBOT_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_ansi(false)
        .with_writer(Mutex::new(Protokoll::oeffnen(dir.join(DATEI))?))
        .init();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wechselt_bei_groesse() {
        let d = std::env::temp_dir().join(format!("sb-log-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        let mut p = Protokoll::oeffnen(d.join(DATEI)).unwrap();
        p.write_all(b"alt").unwrap();
        p.groesse = HOECHSTENS + 1;
        p.write_all(b"neu").unwrap();
        let lies = |n: &str| std::fs::read_to_string(d.join(n)).unwrap();
        assert_eq!(lies(DATEI), "neu");
        assert_eq!(lies("simulat-streamer.alt.log"), "alt");
    }
}
