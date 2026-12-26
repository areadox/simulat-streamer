//! Schlüssel für die gespeicherten Zugänge beim Start laden oder anlegen und alles umstellen, was
//! noch unverschlüsselt ist: Benutzerliste, Datenbanken aller (auch gelöschter) Benutzer, Sicherungen.

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, params};
use sb_core::tresor::{BENUTZER, EINSTELLUNGEN, KOPIE_DATEI};
use sb_core::{Config, Tresor};
use sb_sprache::lokal;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

/// Legt der Admin diese (leere) Datei in den Schlüsselordner, verwirft der nächste Start alle
/// Zugänge, zu denen der Schlüssel fehlt, statt abzubrechen.
const NEU_ANFANGEN: &str = "neu-anfangen";

pub fn oeffnen(config: &Config, users: &mut Connection) -> Result<Tresor> {
    let dir = config.schluessel_ordner();
    if config.schluessel_dir.is_none() {
        tracing::warn!(
            "STREAMBOT_SCHLUESSEL_DIR fehlt: Der Schlüssel für die Zugänge liegt im Datenordner und damit neben den Datenbanken"
        );
    }
    let vorhanden = Tresor::laden(&dir)?;
    let neuer = vorhanden.is_none();
    let tresor = vorhanden.unwrap_or_else(Tresor::neu);
    let mut datenbanken = datenbanken(&config.data_dir);

    // Erst prüfen, dann schreiben: Mit falschem oder fehlendem Schlüssel bleibt alles unverändert,
    // damit die Zugänge nach dem Zurückspielen des richtigen wieder da sind.
    let mut unlesbar = BENUTZER.unlesbar(users, &tresor)?.len();
    // Defekte Dateien überspringen: Gehören sie zu einem gelöschten Benutzer, stören sie nicht,
    // sonst meldet sie gleich der Start seiner Instanz.
    datenbanken.retain(|pfad| {
        let r = Connection::open(pfad)
            .map_err(anyhow::Error::from)
            .and_then(|c| EINSTELLUNGEN.unlesbar(&c, &tresor));
        match r {
            Ok(l) => {
                unlesbar += l.len();
                true
            }
            Err(e) => {
                tracing::warn!("Datenbank {pfad:?} nicht lesbar: {e:#}");
                false
            }
        }
    });
    let neu_anfangen = dir.join(NEU_ANFANGEN);
    if unlesbar > 0 && !neu_anfangen.exists() {
        bail!(
            "Der Schlüssel in {dir:?} {}. Bitte die Datei streambot.key aus deiner Kopie dorthin zurücklegen \
             oder eine heruntergeladene Schlüsseldatei {} einspielen. \
             Gibt es keine Kopie mehr: im selben Ordner eine leere Datei „{NEU_ANFANGEN}“ anlegen und neu starten, \
             dann musst du Twitch, OBS, Stream-Keys usw. neu eintragen (Actions, Punkte und Overlays bleiben)",
            if neuer {
                "fehlt, die gespeicherten Zugänge sind aber verschlüsselt"
            } else {
                "passt nicht zu den gespeicherten Zugängen"
            },
            if config.programm && cfg!(windows) {
                "(streambot-schluessel.txt dorthin legen, dann im Startmenü „Schlüssel wiederherstellen“)"
            } else if config.programm {
                "(streambot-schluessel.txt dorthin legen, dann das Programm im Terminal mit --schluessel-wiederherstellen starten)"
            } else {
                "mit „streambot schluessel-wiederherstellen“"
            }
        );
    }
    if neuer {
        tresor.speichern(&dir)?;
        tracing::info!(
            "Neuer Schlüssel für die Zugänge in {dir:?} angelegt, bitte getrennt von den Daten sichern"
        );
    }

    if unlesbar > 0 {
        for name in BENUTZER.unlesbar(users, &tresor)? {
            // nicht leeren: Ohne Passwort könnte jeder im Netz die Overlays steuern
            let ws = tresor.zu(&BENUTZER.zweck(&name), &crate::ws_passwort_neu())?;
            users.execute(
                "UPDATE users SET ws_password = ?2 WHERE name = ?1",
                params![name, ws],
            )?;
        }
        for pfad in &datenbanken {
            let conn = Connection::open(pfad)?;
            for key in EINSTELLUNGEN.unlesbar(&conn, &tresor)? {
                conn.execute("DELETE FROM settings WHERE key = ?1", [&key])?;
            }
        }
        tracing::warn!("{unlesbar} Zugänge ohne passenden Schlüssel verworfen");
    }
    if neu_anfangen.exists() {
        std::fs::remove_file(&neu_anfangen)?;
    }

    let mut n = BENUTZER.verschluesseln(users, &tresor)?;
    for pfad in &datenbanken {
        n += EINSTELLUNGEN
            .verschluesseln(&mut Connection::open(pfad)?, &tresor)
            .with_context(|| format!("Datenbank {pfad:?}"))?;
    }
    if n > 0 {
        tracing::info!("{n} gespeicherte Einstellungen und Zugänge verschlüsselt");
    }
    // Eine beschädigte Sicherung darf den Start nicht verhindern.
    for pfad in sicherungen(&config.data_dir) {
        let r = Connection::open(&pfad)
            .map_err(anyhow::Error::from)
            .and_then(|mut c| EINSTELLUNGEN.verschluesseln(&mut c, &tresor));
        match r {
            Ok(0) => {}
            Ok(_) => tracing::info!("Sicherung {pfad:?} nachträglich verschlüsselt"),
            Err(e) => tracing::warn!("Sicherung {pfad:?} nicht verschlüsselt: {e:#}"),
        }
    }
    Ok(tresor)
}

/// Eingabe im Terminal anzeigen oder nicht.
fn echo(an: bool) {
    if !std::io::stdin().is_terminal() {
        return;
    }
    #[cfg(unix)]
    let _ = std::process::Command::new("stty")
        .arg(if an { "echo" } else { "-echo" })
        .status();
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::*;
        let h = GetStdHandle(STD_INPUT_HANDLE);
        let mut modus = 0;
        if GetConsoleMode(h, &mut modus) != 0 {
            let neu = if an {
                modus | ENABLE_ECHO_INPUT
            } else {
                modus & !ENABLE_ECHO_INPUT
            };
            SetConsoleMode(h, neu);
        }
    }
}

/// Heruntergeladene Schlüsseldatei einspielen. Ohne Angabe wird sie im Schlüsselordner gesucht.
pub fn schluessel_wiederherstellen(config: &Config, datei: Option<&Path>) -> Result<()> {
    let dir = config.schluessel_ordner();
    let datei = datei.map_or_else(|| dir.join(KOPIE_DATEI), Into::into);
    let text = std::fs::read_to_string(&datei)
        .with_context(|| format!("Schlüsseldatei {datei:?} nicht lesbar"))?;
    print!("{} ", lokal("Passwort der Schlüsseldatei:"));
    std::io::stdout().flush()?;
    let mut pw = String::new();
    echo(false);
    let gelesen = std::io::stdin().read_line(&mut pw);
    echo(true);
    println!();
    gelesen?;
    if Tresor::aus_kopie(&text, pw.trim_end_matches(['\r', '\n']))?.einsetzen(&dir)? {
        println!(
            "{}",
            lokal(if config.programm {
                "Schlüssel wiederhergestellt. Jetzt das Programm starten."
            } else {
                "Schlüssel wiederhergestellt. Jetzt den Server starten: docker compose up -d"
            })
        );
    } else {
        println!("{}", lokal("Dieser Schlüssel ist schon eingerichtet."));
    }
    Ok(())
}

fn benutzerordner(data: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(data.join("users"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

/// Datenbanken aller Benutzer, dazu die einer alten Einzelbenutzer-Installation.
fn datenbanken(data: &Path) -> Vec<PathBuf> {
    benutzerordner(data)
        .into_iter()
        .chain([data.to_path_buf()])
        .map(|d| d.join("streambot.db"))
        .filter(|p| p.is_file())
        .collect()
}

fn sicherungen(data: &Path) -> Vec<PathBuf> {
    benutzerordner(data)
        .into_iter()
        .filter_map(|d| std::fs::read_dir(d.join("backups")).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "db"))
        .collect()
}
