//! Alles, was nur Linux betrifft: AppImage, Symbol in der Leiste, Eintrag im Anwendungsmenü.

use crate::unix::{self, Art, Befehl, NAME, Zeile, ausfuehren, los};
use anyhow::{Context, Result};
use ksni::TrayMethods;
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
use sb_sprache::lokal;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const HEIMNETZ_AN: &str = "Andere Geräte in deinem Netz erreichen danach die Weboberfläche und die Overlays. Läuft auf diesem Computer eine Firewall, dort bitte die Ports 8080 und 8091 erlauben.\n\nDas Programm startet dafür kurz neu. Jetzt umschalten?";

/// Name der `.desktop`-Dateien und des Symbols
const KENNUNG: &str = "simulat-streamer";

/// Ordner nach der XDG-Regel: aus der Variable, sonst unter `$HOME`.
fn xdg(variable: &str, sonst: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|h| h.join(sonst)))
}

pub fn ordner() -> Option<PathBuf> {
    Some(xdg("XDG_DATA_HOME", ".local/share")?.join(NAME))
}

pub fn englisch() -> bool {
    let sprache = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty());
    !sprache.is_some_and(|s| s.starts_with("de"))
}

/// Die AppImage-Datei, wenn das Programm aus einer läuft.
fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && std::env::var_os("APPDIR").is_some())
}

/// Ohne FUSE packt sich die AppImage beim Start aus, statt sich einzuhängen. Das muss sie beim
/// Neustart wieder tun.
fn ausgepackt() -> bool {
    std::env::var_os("APPIMAGE_EXTRACT_AND_RUN").is_some()
        || std::env::var("APPDIR").is_ok_and(|d| d.contains("appimage_extracted_"))
}

pub fn darf_starten() -> bool {
    // Die AppImage bleibt eingehängt, solange jemand ihre offene Leitung geerbt hat. Der Browser,
    // den das Programm öffnet, soll sie nicht festhalten.
    if appimage().is_some() {
        for fd in 3..256 {
            unsafe {
                let f = libc::fcntl(fd, libc::F_GETFD);
                if f >= 0 {
                    libc::fcntl(fd, libc::F_SETFD, f | libc::FD_CLOEXEC);
                }
            }
        }
    }
    true
}

pub fn startbefehl() -> Result<Command> {
    let mut c = Command::new(match appimage() {
        Some(p) => p,
        None => std::env::current_exe()?,
    });
    if ausgepackt() {
        c.env("APPIMAGE_EXTRACT_AND_RUN", "1");
    }
    for v in ["APPIMAGE", "APPDIR", "OWD", "ARGV0"] {
        c.env_remove(v);
    }
    Ok(c)
}

/// Adresse, Ordner oder Datei mit dem dafür vorgesehenen Programm öffnen.
pub fn oeffnen(ziel: &OsStr) {
    if let Err(e) = los(Command::new("xdg-open").arg(ziel)) {
        tracing::warn!("{e:#}");
    }
}

/// Fenster über zenity oder kdialog, eines davon bringt fast jeder Desktop mit. Sonst nur ein
/// Hinweis; eine Frage gilt dann als bejaht, denn der Benutzer hat den Punkt selbst angeklickt.
pub fn meldung(text: &str, art: Art) -> bool {
    let text = lokal(text);
    eprintln!("{text}");
    let zenity = match art {
        Art::Fehler => "--error",
        Art::Hinweis => "--info",
        Art::Frage => "--question",
    };
    let kdialog = match art {
        Art::Fehler => "--error",
        Art::Hinweis => "--msgbox",
        Art::Frage => "--yesno",
    };
    let titel = format!("--title={NAME}");
    let mut z = Command::new("zenity");
    z.args([zenity, &titel, "--no-markup", "--width=420"])
        .arg(format!("--text={text}"));
    let mut k = Command::new("kdialog");
    k.args([&titel, kdialog, &text]);
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
    for c in if kde {
        [&mut k, &mut z]
    } else {
        [&mut z, &mut k]
    } {
        // 0 = ja, 1 = nein; alles andere heißt, dass kein Fenster zu sehen war
        if let Ok(s) = c.status()
            && let Some(n @ (0 | 1)) = s.code()
        {
            return n == 0;
        }
    }
    hinweis(&text);
    art == Art::Frage
        && std::env::var_os("DISPLAY")
            .or(std::env::var_os("WAYLAND_DISPLAY"))
            .is_some()
}

fn hinweis(text: &str) {
    let mut c = Command::new("notify-send");
    let _ = los(c.args(["-a", NAME, "-i", KENNUNG, NAME, text]));
}

// ---------- Autostart und Anwendungsmenü ----------

/// Wert für `Exec=`: in Anführungszeichen, Sonderzeichen nach der Desktop-Entry-Regel geschützt.
fn exec(p: &Path) -> String {
    let mut s = String::from("\"");
    for c in p.to_string_lossy().chars() {
        match c {
            // erst für die Anführungszeichen, dann noch einmal, weil \ in jedem Wert zählt
            '"' | '`' | '$' => {
                s.push_str("\\\\");
                s.push(c);
            }
            '\\' => s.push_str("\\\\\\\\"),
            '%' => s.push_str("%%"),
            c => s.push(c),
        }
    }
    s + "\""
}

fn eintrag(pfad: &Path, argumente: &str, mehr: &str) -> String {
    let vorweg = if ausgepackt() {
        "env APPIMAGE_EXTRACT_AND_RUN=1 "
    } else {
        ""
    };
    let e = exec(pfad);
    format!(
        "[Desktop Entry]\nType=Application\nName={NAME}\nComment=Overlays, Actions und Multistream für deinen Stream\nComment[en]=Overlays, actions and multistream for your stream\nExec={vorweg}{e}{argumente}\nTryExec={}\nIcon={KENNUNG}\nTerminal=false\nStartupNotify=false\nCategories=AudioVideo;\n{}",
        pfad.to_string_lossy().replace('\\', "\\\\"),
        mehr.replace("{exec}", &format!("{vorweg}{e}")),
    )
}

pub fn autostart_datei() -> Option<PathBuf> {
    Some(
        xdg("XDG_CONFIG_HOME", ".config")?
            .join("autostart")
            .join(format!("{KENNUNG}.desktop")),
    )
}

pub fn autostart_text() -> Result<String> {
    let pfad = appimage().map_or_else(std::env::current_exe, Ok)?;
    Ok(eintrag(&pfad, " --leise", ""))
}

/// Eintrag im Anwendungsmenü anlegen und auf dem aktuellen Stand halten. Wird die AppImage
/// gelöscht, verschwindet er wegen `TryExec` von selbst.
fn menueeintrag(pfad: &Path) -> Result<()> {
    let daten = xdg("XDG_DATA_HOME", ".local/share").context("HOME fehlt")?;
    let schreiben = |p: PathBuf, neu: &[u8]| -> Result<()> {
        if std::fs::read(&p).is_ok_and(|alt| alt == neu) {
            return Ok(());
        }
        std::fs::create_dir_all(p.parent().context("Ordner fehlt")?)?;
        std::fs::write(&p, neu).with_context(|| format!("{p:?}"))
    };
    schreiben(
        daten.join(format!("icons/hicolor/256x256/apps/{KENNUNG}.png")),
        include_bytes!("../simulat-streamer.png"),
    )?;
    schreiben(
        daten.join(format!("applications/{KENNUNG}.desktop")),
        eintrag(
            pfad,
            "",
            "Actions=beenden;\n\n[Desktop Action beenden]\nName=Quit\nName[de]=Beenden\nExec={exec} --beenden\n",
        )
        .as_bytes(),
    )
}

// ---------- Symbol ----------

struct Symbol {
    bild: Vec<ksni::Icon>,
}

/// Das Symbol in dem Format, das die Leiste erwartet (ARGB statt RGBA).
fn bild() -> Vec<ksni::Icon> {
    let lesen = || -> Result<ksni::Icon> {
        let mut r =
            png::Decoder::new(std::io::Cursor::new(include_bytes!("../symbol.png"))).read_info()?;
        let mut data = vec![0; r.output_buffer_size().context("Größe")?];
        let i = r.next_frame(&mut data)?;
        data.truncate(i.buffer_size());
        data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1));
        Ok(ksni::Icon {
            width: i.width as i32,
            height: i.height as i32,
            data,
        })
    };
    lesen()
        .inspect_err(|e| tracing::warn!("Symbol: {e:#}"))
        .into_iter()
        .collect()
}

impl ksni::Tray for Symbol {
    fn id(&self) -> String {
        KENNUNG.into()
    }
    fn title(&self) -> String {
        NAME.into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.bild.clone()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: NAME.into(),
            ..Default::default()
        }
    }
    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        klick(Befehl::Oeffnen);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        unix::menue()
            .into_iter()
            .map(|z| match z {
                Zeile::Strich => MenuItem::Separator,
                Zeile::Punkt(b, label) => StandardItem {
                    label,
                    activate: Box::new(move |_, _| klick(b)),
                    ..Default::default()
                }
                .into(),
                Zeile::Haken(b, label, checked) => CheckmarkItem {
                    label,
                    checked,
                    activate: Box::new(move |_, _| klick(b)),
                    ..Default::default()
                }
                .into(),
            })
            .collect()
    }
}

/// Nicht im D-Bus-Dienst selbst, sonst steht das Symbol, solange ein Fenster offen ist.
fn klick(b: Befehl) {
    std::thread::spawn(move || ausfuehren(b));
}

/// Symbol zeigen und laufen, bis das Programm beendet wird.
pub fn symbol(rt: &tokio::runtime::Runtime, leise: bool) -> Result<()> {
    if let Some(p) = appimage() {
        if let Err(e) = menueeintrag(&p) {
            tracing::warn!("Eintrag im Anwendungsmenü: {e:#}");
        }
        unix::autostart_auffrischen();
    }
    rt.block_on(async {
        // Beim Anmelden kann die Leiste später kommen als das Programm, auf GNOME gibt es sie nur
        // mit einer Erweiterung. Das Symbol erscheint dann, sobald es geht.
        let s = Symbol { bild: bild() };
        match s.assume_sni_available(true).spawn().await {
            Ok(h) => {
                if !leise {
                    hinweis(&lokal(
                        "Läuft jetzt im Hintergrund. Über das Symbol in der Leiste oder das Anwendungsmenü geht es zur Weboberfläche und zum Beenden.",
                    ));
                }
                loop {
                    // Häkchen und Zahl der Neuerungen im Menü
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    h.update(|_| ()).await;
                }
            }
            Err(e) => {
                tracing::warn!("Kein Symbol in der Leiste: {e}");
                std::future::pending::<()>().await;
            }
        }
    });
    Ok(())
}

// ---------- Update ----------

/// Die AppImage durch die geladene ersetzen. Erst daneben schreiben, dann umbenennen: So gibt es
/// immer eine ganze Datei, und die laufende behält ihren Inhalt.
pub fn installieren(neu: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let ziel = appimage().context(
        "Nur die AppImage kann sich selbst erneuern. Bitte die neue Version von Hand holen",
    )?;
    // hinter einem Link die Datei selbst ersetzen
    let ziel = ziel.canonicalize().unwrap_or(ziel);
    let tmp = ziel.with_file_name(format!(".{KENNUNG}.neu"));
    let r = std::fs::copy(neu, &tmp)
        .and_then(|_| std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)))
        .and_then(|_| std::fs::rename(&tmp, &ziel));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.with_context(|| format!("{ziel:?} lässt sich nicht ersetzen"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eintrag_mit_sonderzeichen() {
        let t = eintrag(Path::new("/home/a b/100%/x$.AppImage"), " --leise", "");
        assert!(t.contains("\nExec=\"/home/a b/100%%/x\\\\$.AppImage\" --leise\n"));
        assert!(t.contains("\nTryExec=/home/a b/100%/x$.AppImage\n"));
    }

    #[test]
    fn symbol_lesbar() {
        let b = bild();
        assert_eq!(b[0].data.len(), (b[0].width * b[0].height * 4) as usize);
    }
}
