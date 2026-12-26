//! Gemeinsames für Mac und Linux: Ablauf, Menü, nur einmal laufen, beenden. Was die Systeme
//! unterscheidet (Symbol, Meldungsfenster, Autostart, Austausch beim Update), steht in `system`,
//! also in `linux.rs` und `mac.rs`.

use crate::update::Updater;
use crate::{Ende, protokoll, starten, system, vorbereiten};
use anyhow::{Context, Result, bail};
use sb_core::{Config, einstellungen};
use sb_host::Host;
use sb_sprache::lokal;
use std::fs::{File, TryLockError};
use std::io::{Read, Seek, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const NAME: &str = "Simulat-Streamer";
/// Hält das laufende Programm gesperrt; darin steht seine Prozessnummer.
const SPERRE: &str = "laeuft.lock";

struct Programm {
    base: PathBuf,
    host: Arc<Host>,
    updater: Arc<Updater>,
}

static PROGRAMM: OnceLock<Programm> = OnceLock::new();

#[derive(Clone, Copy, PartialEq)]
pub enum Art {
    Fehler,
    Hinweis,
    /// mit „Abbrechen“; die Antwort ist der Rückgabewert von `system::meldung`
    Frage,
}

pub fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hat = |a: &str| args.iter().any(|x| x == a);
    let base = std::env::var_os("STREAMBOT_ORDNER")
        .map(PathBuf::from)
        .or_else(system::ordner)
        .context("Persönlicher Ordner nicht gefunden (HOME fehlt)")?;
    if hat("--beenden") {
        return andere_beenden(&base);
    }
    if hat("--autostart-an") {
        return autostart_setzen(true);
    }
    // Safety: noch gibt es keinen zweiten Thread
    if let Err(e) = unsafe { vorbereiten(&base, system::englisch()) } {
        system::meldung(&format!("{e:#}"), Art::Fehler);
        return Err(e);
    }
    if hat("--schluessel-wiederherstellen") {
        let config = Config::from_env();
        return sb_host::schluessel_wiederherstellen(&config, None)
            .with_context(|| {
                format!(
                    "Die heruntergeladene Datei streambot-schluessel.txt muss in {:?} liegen",
                    config.schluessel_ordner()
                )
            })
            .map_err(|e| anyhow::anyhow!(lokal(&format!("{e:#}"))));
    }
    // `--leise`: Autostart und Neustart, ohne die Weboberfläche zu öffnen
    let leise = hat("--leise");
    if !system::darf_starten() {
        return Ok(());
    }
    let Some(sperre) = sperren(&base, hat("--warten"))? else {
        if !leise {
            oberflaeche(&Config::from_env(), "");
        }
        return Ok(());
    };
    if let Err(e) = laufen(base.clone(), leise) {
        tracing::error!("{e:#}");
        drop(sperre);
        let text = format!(
            "Der Simulat-Streamer kann nicht starten:\n\n{e:#}\n\nPorts und andere Werte stehen in der Datei einstellungen.env. Den Ordner jetzt öffnen?"
        );
        if system::meldung(&text, Art::Frage) {
            system::oeffnen(base.as_os_str());
        }
        std::process::exit(1);
    }
    Ok(())
}

/// Sorgt dafür, dass das Programm nur einmal läuft. `None`: Es läuft schon. `warten`: Das alte
/// beendet sich gerade.
fn sperren(base: &Path, warten: bool) -> Result<Option<File>> {
    let mut datei = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(base.join(SPERRE))?;
    let bis = Instant::now() + Duration::from_secs(if warten { 20 } else { 0 });
    loop {
        match datei.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) if Instant::now() < bis => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
    }
    datei.set_len(0)?;
    datei.rewind()?;
    write!(datei, "{}", std::process::id())?;
    Ok(Some(datei))
}

/// Laufendes Programm beenden.
fn andere_beenden(base: &Path) -> Result<()> {
    let Ok(mut datei) = File::open(base.join(SPERRE)) else {
        return Ok(());
    };
    // Nur wenn die Sperre gehalten wird, gehört die Prozessnummer noch zum Programm.
    match datei.try_lock_shared() {
        Ok(()) => return Ok(()),
        Err(TryLockError::WouldBlock) => {}
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    let mut pid = String::new();
    datei.read_to_string(&mut pid)?;
    let pid: libc::pid_t = pid.trim().parse().context("Prozessnummer fehlt")?;
    if pid <= 1 || unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
        bail!("Beenden: {}", std::io::Error::last_os_error());
    }
    let bis = Instant::now() + Duration::from_secs(20);
    while datei.try_lock_shared().is_err() {
        if Instant::now() > bis {
            bail!("Der Simulat-Streamer läuft noch und lässt sich nicht beenden.");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Programm mit eigener Prozessgruppe starten, damit es Strg+C und das Ende dieses Programms
/// übersteht. Nur für Aufrufe, die für sich weiterlaufen (Browser, Neustart).
pub fn los(cmd: &mut Command) -> Result<()> {
    let mut kind = cmd
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("{:?} startet nicht", cmd.get_program()))?;
    // abholen, sonst bleibt nach dem Ende ein Zombie stehen
    std::thread::spawn(move || kind.wait());
    Ok(())
}

pub fn selbst_starten() -> Result<()> {
    los(system::startbefehl()?.args(["--leise", "--warten"]))?;
    std::process::exit(0)
}

/// Eine Shell, die auf das Ende dieses Programms wartet und dann ihre Prozessgruppe beendet, also
/// auch jedes FFmpeg darin. So läuft nach einem Absturz keine Übertragung unbemerkt weiter.
fn waechter() -> Result<()> {
    let kind = Command::new("/bin/sh")
        .args(["-c", "read -r _; kill -9 0"])
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    sb_multistream::PROZESSGRUPPE.store(kind.id() as i32, Ordering::Relaxed);
    // das andere Ende der Leitung bleibt offen, bis es dieses Programm nicht mehr gibt
    std::mem::forget(kind);
    Ok(())
}

fn laufen(base: PathBuf, leise: bool) -> Result<()> {
    protokoll::starten(&base.join("protokoll"))?;
    waechter()?;
    let rt = tokio::runtime::Runtime::new()?;
    let (host, updater) = rt.block_on(starten(|e| match e {
        Ende::Neustart => selbst_starten(),
        Ende::Installieren(p) => {
            tracing::info!("Installiere Update");
            system::installieren(&p)?;
            selbst_starten()
        }
    }))?;
    let config = host.config.clone();
    let _ = PROGRAMM.set(Programm {
        base,
        host,
        updater,
    });
    rt.spawn(async {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut term), Ok(mut hup)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        ) else {
            return;
        };
        tokio::select! {
            _ = term.recv() => {}
            _ = hup.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
        beenden();
    });
    println!(
        "Simulat-Streamer: http://127.0.0.1:{}/  (Ctrl+C)",
        config.http_port
    );
    if !leise {
        oberflaeche(&config, "");
    }
    system::symbol(&rt, leise)
}

pub fn beenden() -> ! {
    tracing::info!("Beendet");
    // nicht auf hängende Verbindungen warten; FFmpeg endet mit dem Programm
    std::process::exit(0)
}

fn oberflaeche(config: &Config, tab: &str) {
    system::oeffnen(format!("http://127.0.0.1:{}/{tab}", config.http_port).as_ref());
}

// ---------- Menü ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Befehl {
    Oeffnen,
    Ordner,
    Protokoll,
    Autostart,
    Heimnetz,
    Update,
    Beenden,
}

#[cfg(target_os = "macos")]
impl Befehl {
    /// Am Eintrag im Mac-Menü steht nur eine Nummer, die Stelle in dieser Liste.
    pub const ALLE: [Befehl; 7] = [
        Befehl::Oeffnen,
        Befehl::Ordner,
        Befehl::Protokoll,
        Befehl::Autostart,
        Befehl::Heimnetz,
        Befehl::Update,
        Befehl::Beenden,
    ];
}

pub enum Zeile {
    Punkt(Befehl, String),
    Haken(Befehl, String, bool),
    Strich,
}

pub fn menue() -> Vec<Zeile> {
    let Some(p) = PROGRAMM.get() else {
        return Vec::new();
    };
    let update = match p.updater.neuerungen.load(Ordering::Relaxed) {
        0 => "Updates …".to_string(),
        1 => "Update verfügbar (1 Neuerung) …".to_string(),
        n => format!("Update verfügbar ({n} Neuerungen) …"),
    };
    vec![
        Zeile::Punkt(Befehl::Oeffnen, lokal("Weboberfläche öffnen")),
        Zeile::Punkt(Befehl::Ordner, lokal("Ordner mit Overlays und Sounds")),
        Zeile::Punkt(Befehl::Protokoll, lokal("Protokoll ansehen")),
        Zeile::Strich,
        Zeile::Haken(
            Befehl::Autostart,
            lokal("Bei der Anmeldung starten"),
            autostart_an(),
        ),
        Zeile::Haken(
            Befehl::Heimnetz,
            lokal("Im Heimnetz erreichbar"),
            !p.host.nur_lokal(),
        ),
        Zeile::Strich,
        Zeile::Punkt(Befehl::Update, lokal(&update)),
        Zeile::Punkt(Befehl::Beenden, lokal("Beenden")),
    ]
}

/// Zeigt auch Fenster an, blockiert also, bis der Benutzer geantwortet hat.
pub fn ausfuehren(b: Befehl) {
    let Some(p) = PROGRAMM.get() else { return };
    let c = &p.host.config;
    let r = match b {
        Befehl::Oeffnen => {
            oberflaeche(c, "");
            Ok(())
        }
        Befehl::Ordner => {
            system::oeffnen(c.files_dir.as_os_str());
            Ok(())
        }
        Befehl::Protokoll => {
            system::oeffnen(p.base.join("protokoll").join(protokoll::DATEI).as_os_str());
            Ok(())
        }
        Befehl::Autostart => autostart_setzen(!autostart_an()),
        Befehl::Heimnetz => heimnetz_umschalten(p),
        Befehl::Update => {
            oberflaeche(c, "#benutzer");
            Ok(())
        }
        Befehl::Beenden => beenden(),
    };
    if let Err(e) = r {
        tracing::warn!("{b:?}: {e:#}");
        system::meldung(&format!("{e:#}"), Art::Fehler);
    }
}

fn heimnetz_umschalten(p: &Programm) -> Result<()> {
    let an = p.host.nur_lokal();
    if an && p.host.open_mode().is_some() {
        system::meldung(
            "Bitte erst ein Login-Passwort setzen (Weboberfläche → Übersicht → Mein Konto). Sonst könnte jeder in deinem Netz alles ändern.",
            Art::Hinweis,
        );
        oberflaeche(&p.host.config, "");
        return Ok(());
    }
    let text = if an {
        system::HEIMNETZ_AN
    } else {
        "Danach ist das Programm nur noch auf diesem Computer erreichbar. Es startet dafür kurz neu. Jetzt umschalten?"
    };
    if !system::meldung(text, Art::Frage) {
        return Ok(());
    }
    einstellungen::setzen(
        &p.base.join("einstellungen.env"),
        "STREAMBOT_NUR_LOKAL",
        if an { "0" } else { "1" },
    )?;
    selbst_starten()
}

// ---------- Autostart ----------

fn autostart_an() -> bool {
    system::autostart_datei().is_some_and(|p| p.exists())
}

fn autostart_setzen(an: bool) -> Result<()> {
    let datei =
        system::autostart_datei().context("Persönlicher Ordner nicht gefunden (HOME fehlt)")?;
    if !an {
        std::fs::remove_file(&datei)?;
    } else {
        std::fs::create_dir_all(datei.parent().unwrap_or(Path::new("/")))?;
        std::fs::write(&datei, system::autostart_text()?)?;
    }
    Ok(())
}

/// Liegt das Programm jetzt woanders, startet sonst bei der Anmeldung nichts mehr.
pub fn autostart_auffrischen() {
    if let Some(datei) = system::autostart_datei()
        && let Ok(alt) = std::fs::read_to_string(&datei)
        && let Ok(neu) = system::autostart_text()
        && alt != neu
        && let Err(e) = std::fs::write(&datei, neu)
    {
        tracing::warn!("Autostart: {e}");
    }
}
