//! Alles, was nur den Mac betrifft: Symbol in der Menüleiste, Meldungsfenster, Autostart, Austausch
//! des Programms beim Update.

use crate::unix::{self, Art, Befehl, NAME, Zeile, ausfuehren, los};
use anyhow::{Context, Result, bail};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSApplicationActivationPolicy,
    NSApplicationDelegate, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSActivityOptions, NSData, NSLocale, NSProcessInfo, NSSize, NSString};
use sb_sprache::lokal;
use std::cell::OnceCell;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const HEIMNETZ_AN: &str = "Andere Geräte in deinem Netz erreichen danach die Weboberfläche und die Overlays. Fragt der Mac, ob das Programm eingehende Verbindungen annehmen darf, bitte erlauben.\n\nDas Programm startet dafür kurz neu. Jetzt umschalten?";

const KENNUNG: &str = "de.areadox.simulat-streamer";

pub fn ordner() -> Option<PathBuf> {
    Some(
        std::env::home_dir()?
            .join("Library/Application Support")
            .join(NAME),
    )
}

pub fn englisch() -> bool {
    let sprachen = NSLocale::preferredLanguages();
    !sprachen
        .firstObject()
        .is_some_and(|s| s.to_string().starts_with("de"))
}

/// Das Programm als `….app`, wenn es aus einer läuft.
fn app() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.ancestors().nth(3)?;
    (app.extension()? == "app").then(|| app.to_path_buf())
}

/// Direkt nach dem Download führt macOS ein Programm aus einem versteckten, schreibgeschützten
/// Ordner aus, und im geöffneten Download liegt es auf einem Laufwerk, das wieder verschwindet.
/// Autostart und Updates gingen dann ins Leere.
pub fn darf_starten() -> bool {
    // Ein Programm, das der Finder startet, darf sonst nur 256 Dateien und Verbindungen offen haben.
    unsafe {
        let mut r: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut r) == 0 && r.rlim_cur < 4096 {
            r.rlim_cur = r.rlim_max.min(4096);
            libc::setrlimit(libc::RLIMIT_NOFILE, &r);
        }
    }
    let falsch = app().is_some_and(|a| {
        a.starts_with("/Volumes") || a.to_string_lossy().contains("/AppTranslocation/")
    });
    if falsch {
        meldung(
            "Bitte den Simulat-Streamer erst in den Ordner „Programme“ ziehen und dort starten.",
            Art::Hinweis,
        );
    }
    !falsch
}

pub fn startbefehl() -> Result<Command> {
    Ok(match app() {
        // über das System, damit macOS es als Programm mit Symbol und Rechten kennt
        Some(app) => {
            let mut c = Command::new("/usr/bin/open");
            c.arg("-n").arg(app).arg("--args");
            c
        }
        None => Command::new(std::env::current_exe()?),
    })
}

pub fn oeffnen(ziel: &OsStr) {
    if let Err(e) = los(Command::new("/usr/bin/open").arg(ziel)) {
        tracing::warn!("{e:#}");
    }
}

/// Meldungsfenster. Geht nur im Hauptthread; dort laufen der Start und alle Klicks im Menü.
pub fn meldung(text: &str, art: Art) -> bool {
    let text = lokal(text);
    eprintln!("{text}");
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let nsapp = NSApplication::sharedApplication(mtm);
    nsapp.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let a = NSAlert::new(mtm);
    a.setMessageText(&NSString::from_str(NAME));
    a.setInformativeText(&NSString::from_str(&text));
    a.setAlertStyle(match art {
        Art::Fehler => NSAlertStyle::Critical,
        _ => NSAlertStyle::Informational,
    });
    a.addButtonWithTitle(&NSString::from_str("OK"));
    if art == Art::Frage {
        a.addButtonWithTitle(&NSString::from_str(&lokal("Abbrechen")));
    }
    // sonst liegt das Fenster hinter dem Browser
    #[allow(deprecated)]
    nsapp.activateIgnoringOtherApps(true);
    a.runModal() == NSAlertFirstButtonReturn
}

// ---------- Autostart ----------

pub fn autostart_datei() -> Option<PathBuf> {
    Some(
        std::env::home_dir()?
            .join("Library/LaunchAgents")
            .join(format!("{KENNUNG}.plist")),
    )
}

pub fn autostart_text() -> Result<String> {
    let exe = std::env::current_exe()?;
    let exe = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;");
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{KENNUNG}</string>
	<key>AssociatedBundleIdentifiers</key>
	<string>{KENNUNG}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
		<string>--leise</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
</dict>
</plist>
"#
    ))
}

// ---------- Symbol ----------

struct Werte {
    symbol: OnceCell<Retained<NSStatusItem>>,
}

define_class!(
    // SAFETY: NSObject stellt keine Anforderungen an Unterklassen, `Drop` gibt es nicht.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Werte]
    struct Bedienung;

    unsafe impl NSObjectProtocol for Bedienung {}

    unsafe impl NSApplicationDelegate for Bedienung {
        /// Das laufende Programm noch einmal geöffnet, z. B. im Launchpad
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn noch_einmal(&self, _app: &NSApplication, _fenster: bool) -> bool {
            ausfuehren(Befehl::Oeffnen);
            false
        }
    }

    unsafe impl NSMenuDelegate for Bedienung {
        /// Kurz vor dem Aufklappen: Häkchen und Zahl der Neuerungen stimmen dann
        #[unsafe(method(menuNeedsUpdate:))]
        fn menue(&self, menu: &NSMenu) {
            self.fuellen(menu);
        }
    }

    impl Bedienung {
        #[unsafe(method(klick:))]
        fn klick(&self, eintrag: &NSMenuItem) {
            if let Some(b) = Befehl::ALLE.get(eintrag.tag() as usize) {
                ausfuehren(*b);
            }
        }
    }
);

impl Bedienung {
    fn neu(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Werte {
            symbol: OnceCell::new(),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn fuellen(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        menu.removeAllItems();
        for z in unix::menue() {
            let (b, text, an) = match z {
                Zeile::Strich => {
                    menu.addItem(&NSMenuItem::separatorItem(mtm));
                    continue;
                }
                Zeile::Punkt(b, t) => (b, t, false),
                Zeile::Haken(b, t, an) => (b, t, an),
            };
            let e = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&text),
                    Some(sel!(klick:)),
                    &NSString::new(),
                )
            };
            let ich: &AnyObject = self;
            unsafe { e.setTarget(Some(ich)) };
            let nr = Befehl::ALLE
                .iter()
                .position(|x| *x == b)
                .unwrap_or(usize::MAX);
            e.setTag(nr as isize);
            if an {
                e.setState(NSControlStateValueOn);
            }
            menu.addItem(&e);
        }
    }

    fn anzeigen(&self) {
        let mtm = self.mtm();
        let s = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let bild = NSImage::initWithData(
            NSImage::alloc(),
            &NSData::with_bytes(include_bytes!("../symbol.png")),
        );
        if let Some(k) = s.button(mtm) {
            match bild {
                Some(b) => {
                    b.setSize(NSSize::new(18.0, 18.0));
                    k.setImage(Some(&b));
                }
                None => k.setTitle(&NSString::from_str(NAME)),
            }
            k.setToolTip(Some(&NSString::from_str(NAME)));
        }
        let menu = NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        s.setMenu(Some(&menu));
        let _ = self.ivars().symbol.set(s);
    }
}

/// Symbol zeigen und laufen, bis das Programm beendet wird.
pub fn symbol(_rt: &tokio::runtime::Runtime, _leise: bool) -> Result<()> {
    let mtm = MainThreadMarker::new().context("nicht im Hauptthread")?;
    if app().is_some() {
        unix::autostart_auffrischen();
    }
    // Ohne Fenster bremst macOS ein Programm sonst nach einer Weile aus (App Nap). Der Mac selbst
    // darf weiter schlafen gehen.
    let _wach = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &NSString::from_str("Overlays und Actions für den Stream"),
    );
    let nsapp = NSApplication::sharedApplication(mtm);
    nsapp.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let b = Bedienung::neu(mtm);
    nsapp.setDelegate(Some(ProtocolObject::from_ref(&*b)));
    b.anzeigen();
    nsapp.run();
    Ok(())
}

// ---------- Update ----------

fn aufruf(cmd: &mut Command) -> Result<()> {
    let o = cmd.output()?;
    if !o.status.success() {
        bail!(
            "{:?}: {}",
            cmd.get_program(),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(())
}

/// Die `.app` durch die aus dem geladenen DMG ersetzen. Die neue wird erst daneben gelegt und
/// geprüft; klappt der Tausch nicht, kommt die alte zurück.
pub fn installieren(dmg: &Path) -> Result<()> {
    let ziel = app().context("Nur das installierte Programm kann sich selbst erneuern")?;
    let ordner = ziel.parent().context("Ordner fehlt")?;
    let (neu, alt) = (
        ordner.join(format!(".{NAME}-neu.app")),
        ordner.join(format!(".{NAME}-alt.app")),
    );
    let bild = dmg.with_extension("inhalt");
    let weg = |p: &Path| {
        if p.exists() {
            let _ = std::fs::remove_dir_all(p);
        }
    };
    weg(&neu);
    weg(&alt);
    std::fs::create_dir_all(&bild)?;
    aufruf(
        Command::new("/usr/bin/hdiutil")
            .args([
                "attach",
                "-nobrowse",
                "-readonly",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(&bild)
            .arg(dmg),
    )?;
    let kopiert = aufruf(
        Command::new("/usr/bin/ditto")
            .arg(bild.join(format!("{NAME}.app")))
            .arg(&neu),
    )
    .and_then(|()| {
        aufruf(
            Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&neu),
        )
    });
    let _ = aufruf(
        Command::new("/usr/bin/hdiutil")
            .args(["detach", "-force"])
            .arg(&bild),
    );
    let _ = std::fs::remove_dir(&bild);
    let getauscht = kopiert.and_then(|()| {
        std::fs::rename(&ziel, &alt)?;
        std::fs::rename(&neu, &ziel).inspect_err(|_| {
            let _ = std::fs::rename(&alt, &ziel);
        })?;
        Ok(())
    });
    weg(&neu);
    weg(&alt);
    getauscht.with_context(|| {
        format!(
            "{ziel:?} lässt sich nicht ersetzen. Entweder unter Systemeinstellungen → Datenschutz & Sicherheit → App-Verwaltung den Simulat-Streamer erlauben oder die neue Version von Hand holen"
        )
    })
}
