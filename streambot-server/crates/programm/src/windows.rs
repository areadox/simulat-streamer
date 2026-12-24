//! Alles, was nur Windows betrifft: Symbol neben der Uhr, Menü, Autostart, Meldungsfenster.

use crate::update::Updater;
use crate::{Ende, protokoll, starten, vorbereiten};
use anyhow::{Context, Result, bail};
use sb_core::{Config, einstellungen};
use sb_host::Host;
use sb_sprache::lokal;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::System::Console::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const NAME: &str = "Simulat-Streamer";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Läuft das Programm schon? (`Local\` = pro angemeldetem Benutzer)
const MUTEX: &str = r"Local\Simulat-Streamer";
/// Damit bittet der Installer das laufende Programm, sich zu beenden.
const BEENDEN: &str = r"Local\Simulat-Streamer-Beenden";

const WM_SYMBOL: u32 = WM_APP + 1;
const M_OEFFNEN: usize = 1;
const M_ORDNER: usize = 2;
const M_PROTOKOLL: usize = 3;
const M_AUTOSTART: usize = 4;
const M_HEIMNETZ: usize = 5;
const M_UPDATE: usize = 6;
const M_BEENDEN: usize = 7;

struct Programm {
    base: PathBuf,
    host: Arc<Host>,
    updater: Arc<Updater>,
}

static PROGRAMM: OnceLock<Programm> = OnceLock::new();
/// Windows schickt diese Nachricht, wenn die Taskleiste neu entsteht; dann fehlt das Symbol.
static TASKLEISTE_NEU: AtomicU32 = AtomicU32::new(0);

fn w(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn meldung(text: &str, art: u32) -> i32 {
    let text = lokal(text);
    unsafe {
        MessageBoxW(
            null_mut(),
            w(text).as_ptr(),
            w(NAME).as_ptr(),
            art | MB_SETFOREGROUND,
        )
    }
}

/// Adresse, Ordner oder Datei mit dem Programm öffnen, das Windows dafür vorsieht.
fn oeffnen(ziel: impl AsRef<std::ffi::OsStr>) {
    unsafe {
        ShellExecuteW(
            null_mut(),
            w("open").as_ptr(),
            w(ziel).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Windows ist nicht auf Deutsch eingestellt (die unteren 10 Bit nennen die Sprache, 7 = Deutsch).
fn windows_englisch() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3ff != 7 }
}

fn oberflaeche(config: &Config, tab: &str) {
    oeffnen(format!("http://127.0.0.1:{}/{tab}", config.http_port));
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hat = |a: &str| args.iter().any(|x| x == a);
    let base = std::env::var_os("STREAMBOT_ORDNER")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|p| Path::new(&p).join(NAME)));
    let Some(base) = base else {
        meldung("LOCALAPPDATA fehlt", MB_ICONERROR);
        return;
    };
    if hat("--beenden") {
        std::process::exit(i32::from(!andere_beenden()));
    }
    if hat("--autostart-an") {
        autostart_setzen(true);
        return;
    }
    // Safety: noch gibt es keinen zweiten Thread
    if let Err(e) = unsafe { vorbereiten(&base, windows_englisch()) } {
        meldung(&format!("{e:#}"), MB_ICONERROR);
        return;
    }
    if hat("--schluessel-wiederherstellen") {
        return schluessel_wiederherstellen();
    }
    // `--leise`: Autostart und Neustart, ohne die Weboberfläche zu öffnen
    let leise = hat("--leise");
    if !allein(hat("--warten")) {
        if !leise {
            oberflaeche(&Config::from_env(), "");
        }
        return;
    }
    if let Err(e) = laufen(base.clone(), leise) {
        tracing::error!("{e:#}");
        let text = format!(
            "Der Simulat-Streamer kann nicht starten:\n\n{e:#}\n\nPorts und andere Werte stehen in der Datei einstellungen.env. Den Ordner jetzt öffnen?"
        );
        if meldung(&text, MB_ICONERROR | MB_YESNO) == IDYES {
            oeffnen(&base);
        }
        std::process::exit(1);
    }
}

/// Stellt sicher, dass das Programm nur einmal läuft. `warten`: Das alte beendet sich gerade.
fn allein(warten: bool) -> bool {
    unsafe {
        let m = CreateMutexW(null(), 0, w(MUTEX).as_ptr());
        let r = WaitForSingleObject(m, if warten { 20_000 } else { 0 });
        r == WAIT_OBJECT_0 || r == WAIT_ABANDONED
    }
}

/// Laufendes Programm beenden (vor Update und Deinstallation). `false`, wenn es weiterläuft.
fn andere_beenden() -> bool {
    unsafe {
        let ev = OpenEventW(EVENT_MODIFY_STATE, 0, w(BEENDEN).as_ptr());
        if !ev.is_null() {
            SetEvent(ev);
            CloseHandle(ev);
        }
    }
    let beendet = allein(true);
    // Der Mutex ist frei, kurz bevor Windows das Programm und sein FFmpeg ganz abgeräumt hat. Erst
    // dann lassen sich ihre Dateien ersetzen.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    beendet
}

fn selbst_starten() -> Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .args(["--leise", "--warten"])
        .spawn()?;
    std::process::exit(0)
}

fn laufen(base: PathBuf, leise: bool) -> Result<()> {
    protokoll::starten(&base.join("protokoll"))?;
    let rt = tokio::runtime::Runtime::new()?;
    let (host, updater) = rt.block_on(starten(|e| match e {
        Ende::Neustart => selbst_starten(),
        Ende::Installieren(p) => {
            tracing::info!("Installiere Update");
            std::process::Command::new(p)
                .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
                .spawn()?;
            std::process::exit(0)
        }
    }))?;
    let config = host.config.clone();
    let _ = PROGRAMM.set(Programm {
        base,
        host,
        updater,
    });
    let fenster = fenster()?;
    symbol(fenster, NIM_ADD, None);
    beenden_abwarten(fenster);
    if !leise {
        oberflaeche(&config, "");
        symbol(
            fenster,
            NIM_MODIFY,
            Some("Läuft jetzt hier neben der Uhr. Doppelklick öffnet die Weboberfläche."),
        );
    }
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    symbol(fenster, NIM_DELETE, None);
    tracing::info!("Beendet");
    // nicht auf hängende Verbindungen warten; FFmpeg endet mit dem Programm
    std::process::exit(0)
}

/// Unsichtbares Fenster, das die Klicks auf das Symbol bekommt.
fn fenster() -> Result<HWND> {
    unsafe {
        TASKLEISTE_NEU.store(
            RegisterWindowMessageW(w("TaskbarCreated").as_ptr()),
            Ordering::Relaxed,
        );
        let modul = GetModuleHandleW(null());
        let klasse = w("SimulatStreamer");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(nachricht);
        wc.hInstance = modul;
        wc.lpszClassName = klasse.as_ptr();
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            0,
            klasse.as_ptr(),
            w(NAME).as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            modul,
            null(),
        );
        if h.is_null() {
            bail!("Fenster: {}", std::io::Error::last_os_error());
        }
        Ok(h)
    }
}

fn kopieren<const N: usize>(ziel: &mut [u16; N], text: &str) {
    for (z, c) in ziel[..N - 1].iter_mut().zip(text.encode_utf16()) {
        *z = c;
    }
}

fn symbol(fenster: HWND, was: u32, hinweis: Option<&str>) {
    unsafe {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = fenster;
        d.uID = 1;
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = WM_SYMBOL;
        // winresource legt das Symbol der .exe unter der Nummer 1 ab
        d.hIcon = LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(1));
        if d.hIcon.is_null() {
            d.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        kopieren(&mut d.szTip, NAME);
        if let Some(t) = hinweis {
            d.uFlags |= NIF_INFO;
            d.dwInfoFlags = NIIF_INFO;
            kopieren(&mut d.szInfoTitle, NAME);
            kopieren(&mut d.szInfo, &lokal(t));
        }
        if Shell_NotifyIconW(was, &d) == 0 && was == NIM_ADD {
            tracing::warn!("Symbol neben der Uhr fehlt (noch keine Taskleiste)");
        }
    }
}

/// Auf die Bitte des Installers warten.
fn beenden_abwarten(fenster: HWND) {
    let fenster = fenster as usize;
    std::thread::spawn(move || unsafe {
        let ev = CreateEventW(null(), 0, 0, w(BEENDEN).as_ptr());
        if WaitForSingleObject(ev, INFINITE) == WAIT_OBJECT_0 {
            PostMessageW(fenster as HWND, WM_CLOSE, 0, 0);
        }
    });
}

unsafe extern "system" fn nachricht(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SYMBOL => match lp as u32 {
            WM_LBUTTONDBLCLK => befehl(h, M_OEFFNEN),
            WM_RBUTTONUP => {
                if let Some(b) = menue(h) {
                    befehl(h, b);
                }
            }
            _ => {}
        },
        WM_CLOSE => unsafe {
            DestroyWindow(h);
        },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        m if m != 0 && m == TASKLEISTE_NEU.load(Ordering::Relaxed) => symbol(h, NIM_ADD, None),
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

fn menue(h: HWND) -> Option<usize> {
    let p = PROGRAMM.get()?;
    let haken = |an: bool| if an { MF_CHECKED } else { 0 };
    let neu = p.updater.neuerungen.load(Ordering::Relaxed);
    let update = match neu {
        0 => "Updates …".to_string(),
        1 => "Update verfügbar (1 Neuerung) …".to_string(),
        n => format!("Update verfügbar ({n} Neuerungen) …"),
    };
    unsafe {
        let m = CreatePopupMenu();
        let zeile = |id: usize, art: u32, text: &str| {
            AppendMenuW(m, MF_STRING | art, id, w(lokal(text)).as_ptr());
        };
        let strich = || {
            AppendMenuW(m, MF_SEPARATOR, 0, null());
        };
        zeile(M_OEFFNEN, 0, "Weboberfläche öffnen");
        zeile(M_ORDNER, 0, "Ordner mit Overlays und Sounds");
        zeile(M_PROTOKOLL, 0, "Protokoll ansehen");
        strich();
        zeile(M_AUTOSTART, haken(autostart_an()), "Mit Windows starten");
        zeile(
            M_HEIMNETZ,
            haken(!p.host.nur_lokal()),
            "Im Heimnetz erreichbar",
        );
        strich();
        zeile(M_UPDATE, 0, &update);
        zeile(M_BEENDEN, 0, "Beenden");
        SetMenuDefaultItem(m, M_OEFFNEN as u32, 0);
        let mut pos = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pos);
        // sonst schließt sich das Menü nicht, wenn man daneben klickt
        SetForegroundWindow(h);
        let wahl = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pos.x,
            pos.y,
            0,
            h,
            null(),
        );
        DestroyMenu(m);
        (wahl > 0).then_some(wahl as usize)
    }
}

fn befehl(h: HWND, id: usize) {
    let Some(p) = PROGRAMM.get() else { return };
    let c = &p.host.config;
    match id {
        M_OEFFNEN => oberflaeche(c, ""),
        M_ORDNER => oeffnen(&c.files_dir),
        M_PROTOKOLL => oeffnen(p.base.join("protokoll").join(protokoll::DATEI)),
        M_AUTOSTART => autostart_setzen(!autostart_an()),
        M_HEIMNETZ => {
            if let Err(e) = heimnetz_umschalten(p) {
                meldung(&format!("{e:#}"), MB_ICONERROR);
            }
        }
        M_UPDATE => oberflaeche(c, "#benutzer"),
        M_BEENDEN => unsafe {
            PostMessageW(h, WM_CLOSE, 0, 0);
        },
        _ => {}
    }
}

fn heimnetz_umschalten(p: &Programm) -> Result<()> {
    let an = p.host.nur_lokal();
    if an && p.host.open_mode().is_some() {
        meldung(
            "Bitte erst ein Login-Passwort setzen (Weboberfläche → Übersicht → Mein Konto). Sonst könnte jeder in deinem Netz alles ändern.",
            MB_ICONINFORMATION,
        );
        oberflaeche(&p.host.config, "");
        return Ok(());
    }
    let text = if an {
        "Andere Geräte in deinem Netz erreichen danach die Weboberfläche und die Overlays. Fragt die Windows-Firewall, bitte private Netzwerke erlauben.\n\nDas Programm startet dafür kurz neu. Jetzt umschalten?"
    } else {
        "Danach ist das Programm nur noch auf diesem PC erreichbar. Es startet dafür kurz neu. Jetzt umschalten?"
    };
    if meldung(text, MB_ICONQUESTION | MB_OKCANCEL) != IDOK {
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
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(RUN).as_ptr(),
            w(NAME).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == ERROR_SUCCESS
    }
}

fn autostart_setzen(an: bool) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let wert = w(format!("\"{}\" --leise", exe.display()));
    let r = unsafe {
        if an {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w(RUN).as_ptr(),
                w(NAME).as_ptr(),
                REG_SZ,
                wert.as_ptr().cast(),
                (wert.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, w(RUN).as_ptr(), w(NAME).as_ptr())
        }
    };
    if r != ERROR_SUCCESS {
        tracing::warn!("Autostart nicht geändert (Fehler {r})");
    }
}

// ---------- Schlüssel ----------

/// Braucht eine Eingabe und bekommt dafür ein eigenes Konsolenfenster.
fn schluessel_wiederherstellen() {
    unsafe {
        AllocConsole();
        SetConsoleOutputCP(65001);
    }
    let config = Config::from_env();
    let r = sb_host::schluessel_wiederherstellen(&config, None).with_context(|| {
        format!(
            "Die heruntergeladene Datei streambot-schluessel.txt muss in {:?} liegen",
            config.schluessel_ordner()
        )
    });
    if let Err(e) = r {
        println!("\n{}", lokal(&format!("{e:#}")));
    }
    println!("\n{}", lokal("Enter schließt dieses Fenster."));
    let _ = std::io::stdin().read_line(&mut String::new());
}
