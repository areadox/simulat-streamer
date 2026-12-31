//! Sprachausgabe für das Vorlesen: freie Piper-Stimmen, gesprochen von sherpa-onnx. Beides läuft auf
//! diesem Rechner, kein Text geht an einen Dienst.
//!
//! Nichts davon wird mit ausgeliefert. Der Server lädt es, wenn der Streamer eine Stimme installiert,
//! prüft die Prüfsumme und legt es für alle Benutzer in `<Datenordner>/vorlesen` ab. Gesprochen wird
//! in einem eigenen Prozess: Stürzt der ab, läuft der Server weiter.

use anyhow::{Context, Result, anyhow, bail};
use parking_lot::Mutex;
use sb_core::CoreRef;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Semaphore;

/// Letzte Ausgabe, die Text selbst in Laute umsetzt. Ab 2.0 fehlt espeak-ng, dann bleiben die Stimmen stumm.
const VERSION: &str = "1.13.8";
const PROGRAMM: &str = if cfg!(windows) {
    "sherpa-onnx-offline-tts.exe"
} else {
    "sherpa-onnx-offline-tts"
};
const BIBLIOTHEK: &str = if cfg!(windows) {
    "onnxruntime.dll"
} else if cfg!(target_os = "macos") {
    "libonnxruntime.dylib"
} else {
    "libonnxruntime.so"
};
/// So lange darf eine Ansage höchstens brauchen
const SPRECH_ZEIT: Duration = Duration::from_secs(60);
const LADE_ZEIT: Duration = Duration::from_secs(1800);
const MAX_LADEN: u64 = 200 << 20;

struct Paket {
    url: &'static str,
    sha256: &'static str,
    /// ungefähr, nur für die Anzeige
    bytes: u64,
}

const fn paket(url: &'static str, sha256: &'static str, bytes: u64) -> Paket {
    Paket { url, sha256, bytes }
}

/// Programm und seine Bibliothek, beide aus den Python-Paketen von sherpa-onnx (Wheels sind ZIP-Dateien)
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const PAKETE: &[Paket] = &[
    paket(
        "https://files.pythonhosted.org/packages/bd/4b/21755f37fbdc8b5eb8a482f549f1d8f22e8b15d5c35f09848fa9ad3d0507/sherpa_onnx_bin-1.13.8-py3-none-manylinux2014_x86_64.whl",
        "cb835b6fd48a1d74809bf327b01515ec94c93428203c858885e9b09f3fe63227",
        19_121_634,
    ),
    paket(
        "https://files.pythonhosted.org/packages/b6/ca/e27c1fb5c54b181d4a5450f3d5c789d9da02eb42dc9b20cfdab5dda4c864/sherpa_onnx_core-1.13.8-py3-none-manylinux2014_x86_64.whl",
        "4da90acf435373d7b2ba9cc0be806e7e274d28f63f5780880b5dea6721626e36",
        10_642_497,
    ),
];
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const PAKETE: &[Paket] = &[
    paket(
        "https://files.pythonhosted.org/packages/fa/64/5ce93a8dd038bc98844e04f5272ffb4b99c896d8974c9b6eec002572c83a/sherpa_onnx_bin-1.13.8-py3-none-manylinux2014_aarch64.whl",
        "7529a3d1f7f1e9313a230238b2104cfb3648dec53612611513b9929d8810e510",
        17_810_761,
    ),
    paket(
        "https://files.pythonhosted.org/packages/9c/72/02227b14cd3fb3d504a8814ad144ed321a53331948c893821e02f4abb1d7/sherpa_onnx_core-1.13.8-py3-none-manylinux2014_aarch64.whl",
        "a51a03d55c376c32e15dd63ea852236042ba91a5cd73e253bbf7cf21f6582ba9",
        13_353_426,
    ),
];
#[cfg(target_os = "macos")]
const PAKETE: &[Paket] = &[
    paket(
        "https://files.pythonhosted.org/packages/1c/f0/f809f27e3583b8b2dc7b4d2c8ba2c79247aae4f91ad704f4ada0476f8353/sherpa_onnx_bin-1.13.8-py3-none-macosx_10_15_universal2.whl",
        "8786405822a23f379273d39c1a0bbcf88c33327680d14d92fd8bae58264bd0ab",
        25_699_834,
    ),
    paket(
        "https://files.pythonhosted.org/packages/86/9d/3df22f9c151f4158c99cb38c2bf75cb864c9306316f16870b58ab0252dc7/sherpa_onnx_core-1.13.8-py3-none-macosx_10_15_universal2.whl",
        "b279ad024b37f2999834abc5583fe9e70df0fb3f37c20a2d1e76e75ad2ccb1a1",
        20_398_884,
    ),
];
#[cfg(all(windows, target_arch = "x86_64"))]
const PAKETE: &[Paket] = &[
    paket(
        "https://files.pythonhosted.org/packages/38/b9/ad8cd468f0adb37f2701c5067d5b19b141bf815c6434a8749b02d688f3b9/sherpa_onnx_bin-1.13.8-py3-none-win_amd64.whl",
        "9549d3c1a9ec325fb7315006407ffde5bdeee99f3625c03d0b7967009e869a9a",
        18_148_074,
    ),
    paket(
        "https://files.pythonhosted.org/packages/94/38/64356ad97f68fffcf01fe7545407ad18a2ea86c1ffae5b0950f7fac73638/sherpa_onnx_core-1.13.8-py3-none-win_amd64.whl",
        "5579e80196d516e6dae23c8f629292ce3142ab8869925d32b94612fd86f93733",
        16_903_581,
    ),
];
#[cfg(not(any(
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    target_os = "macos",
    all(windows, target_arch = "x86_64")
)))]
const PAKETE: &[Paket] = &[];

pub struct Stimme {
    /// zugleich der Name der Modelldatei
    pub id: &'static str,
    pub name: &'static str,
    pub deutsch: bool,
    paket: Paket,
}

/// Nur Stimmen, deren Aufnahmen gemeinfrei sind (CC0 oder Public Domain)
pub const STIMMEN: &[Stimme] = &[
    Stimme {
        id: "de_DE-thorsten-medium",
        name: "Thorsten",
        deutsch: true,
        paket: paket(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-de_DE-thorsten-medium.tar.bz2",
            "50487d9c95fdf2191f31d2588569381063ba1591dcd4c7d4bdd30f12b2191714",
            67_214_254,
        ),
    },
    Stimme {
        id: "de_DE-kerstin-low",
        name: "Kerstin",
        deutsch: true,
        paket: paket(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-de_DE-kerstin-low.tar.bz2",
            "4bfe121d5f690a3b87acecd7ae1e70b48f4589ce6ae9f45a1809e6eb19fad97b",
            67_107_768,
        ),
    },
    Stimme {
        id: "en_US-ljspeech-medium",
        name: "LJ (Englisch)",
        deutsch: false,
        paket: paket(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-en_US-ljspeech-medium.tar.bz2",
            "3dfb4b759d8be032a4903a9538d128b0fda2a06ab1de6cbc2d93a97e2dd83dba",
            67_169_893,
        ),
    },
];

pub fn stimme(id: &str) -> Option<&'static Stimme> {
    STIMMEN.iter().find(|s| s.id == id)
}

/// Läuft gerade ein Download? Stimme, geladene und erwartete Bytes. Gilt für den ganzen Server.
static LAEDT: Mutex<Option<(&'static str, u64, u64)>> = Mutex::new(None);
/// Nur eine Ansage zur Zeit, damit das Vorlesen dem Stream keine Rechenzeit wegnimmt
static SPRICHT: Semaphore = Semaphore::const_new(1);

/// Prozent des laufenden Downloads mit der Kennung der Stimme
pub fn laedt() -> Option<(&'static str, u64)> {
    LAEDT
        .lock()
        .map(|(id, da, alle)| (id, (da * 100 / alle.max(1)).min(99)))
}

/// Gibt [`LAEDT`] auch dann wieder frei, wenn die Installation abbricht
struct Laedt;
impl Drop for Laedt {
    fn drop(&mut self) {
        *LAEDT.lock() = None;
    }
}

pub struct Sprecher {
    ordner: PathBuf,
}

impl Sprecher {
    pub fn neu(core: &CoreRef) -> Self {
        // Jeder Benutzer hat seinen Datenordner unter users/<name>, die Stimmen teilen sich alle
        let d = &core.config.data_dir;
        let gemeinsam = d
            .parent()
            .filter(|p| p.file_name().is_some_and(|n| n == "users"))
            .and_then(Path::parent)
            .unwrap_or(d);
        Sprecher {
            ordner: gemeinsam.join("vorlesen"),
        }
    }

    /// Gibt es das Sprachprogramm für diesen Rechner?
    pub fn moeglich() -> bool {
        !PAKETE.is_empty()
    }

    fn programm(&self) -> PathBuf {
        self.ordner.join(format!("programm-{VERSION}"))
    }

    fn stimm_ordner(&self, s: &Stimme) -> PathBuf {
        self.ordner.join("stimmen").join(s.id)
    }

    pub fn installiert(&self, s: &Stimme) -> bool {
        self.programm().is_dir() && self.stimm_ordner(s).is_dir()
    }

    /// Was für diese Stimme noch zu laden ist
    pub fn fehlende_bytes(&self, s: &Stimme) -> u64 {
        let mut n = 0;
        if !self.programm().is_dir() {
            n += PAKETE.iter().map(|p| p.bytes).sum::<u64>();
        }
        if !self.stimm_ordner(s).is_dir() {
            n += s.paket.bytes;
        }
        n
    }

    pub async fn installieren(&self, core: &CoreRef, s: &'static Stimme) -> Result<()> {
        if !Self::moeglich() {
            bail!("Für diesen Rechner gibt es das Sprachprogramm nicht");
        }
        {
            let mut l = LAEDT.lock();
            if l.is_some() {
                bail!("Es wird gerade schon eine Stimme geladen");
            }
            *l = Some((s.id, 0, self.fehlende_bytes(s)));
        }
        let _laedt = Laedt;
        if !self.programm().is_dir() {
            let mut teile = Vec::new();
            for p in PAKETE {
                teile.push(laden(core, p).await?);
            }
            let ziel = self.programm();
            fertigstellen(ziel, move |neu| {
                aus_wheel(&teile[0], PROGRAMM, neu)?;
                aus_wheel(&teile[1], BIBLIOTHEK, neu)?;
                #[cfg(windows)]
                utf8_manifest(&neu.join(PROGRAMM))?;
                Ok(())
            })
            .await?;
        }
        if !self.stimm_ordner(s).is_dir() {
            let daten = laden(core, &s.paket).await?;
            fertigstellen(self.stimm_ordner(s), move |neu| {
                stimme_auspacken(&daten, s, neu)
            })
            .await?;
        }
        Ok(())
    }

    /// Spricht den Text und liefert ihn als WAV. `tempo` 1 = normal.
    pub async fn sprechen(&self, s: &Stimme, text: &str, tempo: f64) -> Result<Vec<u8>> {
        if !self.installiert(s) {
            bail!("Die Stimme ist noch nicht installiert");
        }
        // Eine Nachricht darf nie als Option des Programms gelten
        let text = text.trim_start_matches(|c: char| c == '-' || c.is_whitespace());
        if text.is_empty() {
            bail!("Kein Text zum Vorlesen");
        }
        let _p = SPRICHT.acquire().await?;
        let ordner = self.stimm_ordner(s);
        let datei = format!("ton-{}.wav", uuid::Uuid::new_v4());
        // Alle Pfade sind relativ, dann stören Umlaute im Datenordner nicht
        let mut cmd = Command::new(std::path::absolute(self.programm().join(PROGRAMM))?);
        cmd.current_dir(&ordner)
            .arg(format!("--vits-model={}.onnx", s.id))
            .args(["--vits-tokens=tokens.txt", "--vits-data-dir=espeak-ng-data"])
            .args(["--num-threads=2", &format!("--speed={tempo:.2}")])
            .arg(format!("--output-filename={datei}"))
            .arg(text)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // sonst geht beim Windows-Programm für jede Ansage ein Konsolenfenster auf
        #[cfg(windows)]
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        let lauf = tokio::time::timeout(SPRECH_ZEIT, cmd.output()).await;
        let ton = tokio::fs::read(ordner.join(&datei)).await;
        let _ = tokio::fs::remove_file(ordner.join(&datei)).await;
        let lauf = lauf
            .map_err(|_| anyhow!("Das Sprachprogramm antwortet nicht"))?
            .context("Das Sprachprogramm startet nicht")?;
        match ton {
            Ok(t) if lauf.status.success() => Ok(t),
            _ => {
                tracing::warn!(
                    "Vorlesen: {}: {}",
                    lauf.status,
                    String::from_utf8_lossy(&lauf.stderr).trim()
                );
                bail!("Das Sprachprogramm hat einen Fehler gemeldet, Näheres steht im Live-Log")
            }
        }
    }
}

async fn laden(core: &CoreRef, p: &Paket) -> Result<Vec<u8>> {
    let mut r = core
        .http
        .get(p.url)
        .timeout(LADE_ZEIT)
        .send()
        .await?
        .error_for_status()
        .context("Download fehlgeschlagen")?;
    let mut daten = Vec::new();
    while let Some(teil) = r.chunk().await.context("Download abgebrochen")? {
        if (daten.len() + teil.len()) as u64 > MAX_LADEN {
            bail!("Die Datei ist größer als erwartet");
        }
        daten.extend_from_slice(&teil);
        if let Some(l) = LAEDT.lock().as_mut() {
            l.1 += teil.len() as u64;
        }
    }
    if hex(&Sha256::digest(&daten)) != p.sha256 {
        bail!(
            "Die geladene Datei ist nicht die erwartete (Prüfsumme falsch). Es wurde nichts installiert."
        );
    }
    Ok(daten)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Füllt erst einen Ordner daneben und benennt ihn dann um. So gibt es `ziel` nur vollständig.
async fn fertigstellen(
    ziel: PathBuf,
    fuellen: impl FnOnce(&Path) -> Result<()> + Send + 'static,
) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        let neu = ziel.with_extension("neu");
        let _ = std::fs::remove_dir_all(&neu);
        std::fs::create_dir_all(&neu)?;
        let r = fuellen(&neu).and_then(|()| Ok(std::fs::rename(&neu, &ziel)?));
        if r.is_err() {
            let _ = std::fs::remove_dir_all(&neu);
        }
        r.context("Auspacken fehlgeschlagen")
    })
    .await?
}

/// Eine einzelne Datei aus einem Wheel holen, egal in welchem Ordner sie dort liegt
fn aus_wheel(wheel: &[u8], name: &str, ziel: &Path) -> Result<()> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(wheel))?;
    let innen = z
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .find(|n| n.rsplit('/').next() == Some(name))
        .ok_or_else(|| anyhow!("{name} fehlt im Paket"))?;
    let mut daten = Vec::new();
    z.by_name(&innen)?.read_to_end(&mut daten)?;
    let datei = ziel.join(name);
    std::fs::write(&datei, daten)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&datei, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Im Archiv liegt alles in einem Ordner `vits-piper-<id>`, hier direkt in `ziel`
fn stimme_auspacken(archiv: &[u8], s: &Stimme, ziel: &Path) -> Result<()> {
    let mut a = tar::Archive::new(bzip2::read::BzDecoder::new(archiv));
    a.unpack(ziel)?;
    let innen = ziel.join(format!("vits-piper-{}", s.id));
    for e in std::fs::read_dir(&innen).context("Unerwarteter Aufbau")? {
        let e = e?;
        std::fs::rename(e.path(), ziel.join(e.file_name()))?;
    }
    std::fs::remove_dir(&innen)?;
    for noetig in [&format!("{}.onnx", s.id), "tokens.txt", "espeak-ng-data"] {
        if !ziel.join(noetig).exists() {
            bail!("{noetig} fehlt im Paket");
        }
    }
    Ok(())
}

/// Das Programm liest seine Argumente in der alten Windows-Zeichentabelle und verstünde keine Umlaute.
/// Mit diesem Eintrag im Manifest gibt Windows sie ihm als UTF-8 (ab Windows 10 1903).
#[cfg(windows)]
fn utf8_manifest(exe: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
    };
    const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage></windowsSettings></application>
</assembly>"#;
    /// Art der Ressource (RT_MANIFEST), ihre Nummer im Programm und die Sprache, unter der sie liegt
    const RT_MANIFEST: usize = 24;
    const NUMMER: usize = 1;
    const ENGLISCH: u16 = 0x409;
    let pfad: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let fehler = || anyhow!(std::io::Error::last_os_error());
    // SAFETY: `pfad` endet mit 0 und lebt wie `MANIFEST` bis nach den Aufrufen; Art und Nummer sind
    // als kleine Zahlen in Zeigerform erlaubt (MAKEINTRESOURCE).
    unsafe {
        let h = BeginUpdateResourceW(pfad.as_ptr(), 0);
        if h.is_null() {
            return Err(fehler());
        }
        let ok = UpdateResourceW(
            h,
            RT_MANIFEST as *const u16,
            NUMMER as *const u16,
            ENGLISCH,
            MANIFEST.as_ptr().cast(),
            MANIFEST.len() as u32,
        );
        let f = fehler();
        if EndUpdateResourceW(h, i32::from(ok == 0)) == 0 {
            return Err(fehler());
        }
        if ok == 0 {
            return Err(f);
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// Legt ein Programm an, das statt zu sprechen seine Argumente in die WAV-Datei schreibt
    #[cfg(unix)]
    pub(crate) fn attrappe(core: &CoreRef) -> Sprecher {
        let sp = Sprecher::neu(core);
        std::fs::create_dir_all(sp.programm()).unwrap();
        for s in STIMMEN {
            std::fs::create_dir_all(sp.stimm_ordner(s)).unwrap();
        }
        let skript = "#!/bin/sh\nfor a; do case $a in --output-filename=*) z=${a#*=};; esac; t=$a; done\n[ \"$t\" = kaputt ] && exit 1\nprintf 'RIFF%s' \"$t\" > \"$z\"\n";
        let p = sp.programm().join(PROGRAMM);
        std::fs::write(&p, skript).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        sp
    }

    fn ordner() -> PathBuf {
        let o = std::env::temp_dir().join(format!("stimme-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&o).unwrap();
        o
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sprechen_mit_attrappe() {
        let mut c = sb_core::Config::from_env();
        let o = ordner();
        c.data_dir = o.join("users/anna");
        let core = sb_core::Core::new(c, sb_core::Store::in_memory().unwrap());
        let sp = attrappe(&core);
        assert_eq!(sp.ordner, o.join("vorlesen"));
        let s = &STIMMEN[0];
        let ton = sp.sprechen(s, " --speed=9 Grüße", 1.0).await.unwrap();
        assert_eq!(ton, "RIFFspeed=9 Grüße".as_bytes());
        assert!(sp.sprechen(s, "kaputt", 1.0).await.is_err());
        assert!(sp.sprechen(s, " -- ", 1.0).await.is_err());
        // keine Tonreste
        assert_eq!(std::fs::read_dir(sp.stimm_ordner(s)).unwrap().count(), 0);
        std::fs::remove_dir(sp.stimm_ordner(s)).unwrap();
        assert!(!sp.installiert(s) && sp.installiert(&STIMMEN[1]));
        assert_eq!(sp.fehlende_bytes(s), s.paket.bytes);
        std::fs::remove_dir_all(o).unwrap();
    }

    #[tokio::test]
    async fn auspacken() {
        let o = ordner();
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file("a.data/bin/prog", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"hallo").unwrap();
        let wheel = z.finish().unwrap().into_inner();
        aus_wheel(&wheel, "prog", &o).unwrap();
        assert_eq!(std::fs::read(o.join("prog")).unwrap(), b"hallo");
        assert!(aus_wheel(&wheel, "rog", &o).is_err());

        let s = &STIMMEN[0];
        let archiv = |mit_modell: bool| {
            let bz = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
            let mut t = tar::Builder::new(bz);
            for n in ["espeak-ng-data/de_dict", "tokens.txt", "x.onnx"] {
                if n == "x.onnx" && !mit_modell {
                    continue;
                }
                let n = n.replace("x.onnx", &format!("{}.onnx", s.id));
                let mut h = tar::Header::new_gnu();
                h.set_size(1);
                h.set_mode(0o644);
                h.set_cksum();
                t.append_data(&mut h, format!("vits-piper-{}/{n}", s.id), &b"x"[..])
                    .unwrap();
            }
            t.into_inner().unwrap().finish().unwrap()
        };
        let ziel = o.join("stimmen").join(s.id);
        for (gut, a) in [(false, archiv(false)), (true, archiv(true))] {
            let r = fertigstellen(ziel.clone(), move |neu| stimme_auspacken(&a, s, neu)).await;
            assert_eq!(r.is_ok(), gut);
            assert_eq!(ziel.is_dir(), gut);
        }
        assert!(ziel.join("espeak-ng-data/de_dict").is_file());
        assert_eq!(std::fs::read_dir(o.join("stimmen")).unwrap().count(), 1);
        std::fs::remove_dir_all(o).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn manifest_eintragen() {
        let o = ordner();
        let exe = o.join("probe.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        utf8_manifest(&exe).unwrap();
        let d = std::fs::read(&exe).unwrap();
        assert!(d.windows(14).any(|w| w == b"activeCodePage"));
        // läuft danach noch
        let r = std::process::Command::new(&exe).arg("--list").output();
        assert!(r.unwrap().status.success());
        std::fs::remove_dir_all(o).unwrap();
    }
}
