//! Aufruf von FFmpeg.

use std::io::ErrorKind;
use std::net::UdpSocket;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{mpsc, watch};

pub(crate) fn ffmpeg() -> Command {
    let bin = std::env::var("STREAMBOT_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let mut cmd = Command::new(bin);
    if let Ok(z) = std::env::var("STREAMBOT_FFMPEG_ZERTIFIKATE") {
        cmd.env("SSL_CERT_FILE", z);
    }
    // sonst geht beim Windows-Programm für jedes FFmpeg ein Konsolenfenster auf
    #[cfg(windows)]
    cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    cmd
}

/// Prozessgruppe für jedes FFmpeg, 0 = keine eigene. Das Programm für Mac und Linux beendet darüber
/// alle, wenn es selbst endet (`crates/programm/src/unix.rs`).
#[cfg(unix)]
pub static PROZESSGRUPPE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Wie `spawn`. Beim Programm endet das FFmpeg außerdem mit ihm, auch wenn es abstürzt oder im
/// Task-Manager beendet wird; sonst liefe die Übertragung unbemerkt weiter.
pub(crate) fn starten(cmd: &mut Command) -> std::io::Result<Child> {
    #[cfg(unix)]
    match PROZESSGRUPPE.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {}
        gruppe => {
            cmd.process_group(gruppe);
        }
    }
    let kind = cmd.kill_on_drop(true).spawn()?;
    #[cfg(windows)]
    if let Some(h) = kind.raw_handle() {
        gruppe::aufnehmen(h);
    }
    Ok(kind)
}

/// Ziele (IDs), deren Übertragung absichtlich endet.
pub(crate) type Beendet = watch::Receiver<Vec<String>>;

/// So lange darf ein FFmpeg nach dem Ende der Daten noch brauchen, um sich abzumelden.
const ABMELDEN: Duration = Duration::from_secs(5);

/// Gibt den Stream von einem lokalen UDP-Port an die Standardeingabe eines FFmpeg weiter, bis das
/// Ziel in `beendet` steht. Dann endet die Eingabe, und FFmpeg meldet den Stream bei der Plattform
/// ab. Läse FFmpeg selbst per UDP, bliebe nur der Abbruch von außen, und Twitch zeigt nach einem
/// Abbruch eine Unterbrechung an.
///
/// Kehrt erst zurück, wenn FFmpeg danach genug Zeit hatte; läuft es dann noch, hängt es.
pub(crate) async fn einspeisen(port: u16, mut ziel: ChildStdin, mut beendet: Beendet, id: &str) {
    // Puffer (rund 37 MB), falls die Plattform kurz stockt
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(28_000);
    // Ein eigener Thread, weil der Empfangspuffer klein ist und sonst Pakete verloren gehen, wenn
    // der Server gerade anderes zu tun hat. Er endet, sobald `rx` weg ist.
    let empfang = std::thread::Builder::new()
        .name("multistream-udp".into())
        .spawn(move || {
            if let Err(e) = empfangen(port, &tx) {
                tracing::warn!("Multistream: UDP-Port {port}: {e}");
            }
        });
    if let Err(e) = empfang {
        tracing::warn!("Multistream: {e}");
        return;
    }
    let weitergeben = async {
        while let Some(p) = rx.recv().await {
            if ziel.write_all(&p).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = weitergeben => {}
        _ = beendet.wait_for(|b| b.iter().any(|x| x == id)) => {}
    }
    drop(rx);
    drop(ziel);
    tokio::time::sleep(ABMELDEN).await;
}

/// Liest, bis der Empfänger weg ist oder 10 s lang nichts kommt.
fn empfangen(port: u16, tx: &mpsc::Sender<Vec<u8>>) -> std::io::Result<()> {
    let quelle = UdpSocket::bind(("127.0.0.1", port))?;
    // Ein Schlüsselbild kommt als Schwall. Mehr als `net.core.rmem_max` gibt Linux nicht her.
    socket2::SockRef::from(&quelle).set_recv_buffer_size(4 << 20)?;
    quelle.set_read_timeout(Some(Duration::from_millis(200)))?;
    let mut puffer = vec![0u8; 65536];
    let mut zuletzt = Instant::now();
    while !tx.is_closed() && zuletzt.elapsed() < Duration::from_secs(10) {
        match quelle.recv(&mut puffer) {
            Ok(n) => {
                zuletzt = Instant::now();
                // Ist der Puffer voll, geht das Paket verloren, der Stream läuft weiter
                let _ = tx.try_send(puffer[..n].to_vec());
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(windows)]
mod gruppe {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::*;

    /// Windows schließt das Handle beim Ende des Programms und beendet damit alle Prozesse darin.
    pub fn aufnehmen(prozess: std::os::windows::io::RawHandle) {
        static JOB: OnceLock<usize> = OnceLock::new();
        let job = *JOB.get_or_init(|| unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            );
            job as usize
        });
        if unsafe { AssignProcessToJobObject(job as _, prozess as _) } == 0 {
            tracing::warn!(
                "FFmpeg nicht an das Programm gebunden: {}",
                std::io::Error::last_os_error()
            );
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Stdio;

    #[tokio::test]
    async fn eingabe_endet_mit_dem_ziel() {
        let port = crate::freier_udp_port().unwrap();
        let mut kind = starten(
            Command::new("cat")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped()),
        )
        .unwrap();
        let eingabe = kind.stdin.take().unwrap();
        let (beendet, rx) = watch::channel(Vec::new());
        let sender = async {
            let s = UdpSocket::bind("127.0.0.1:0").unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
            s.send_to(b"abc", ("127.0.0.1", port)).unwrap();
            beendet.send_replace(vec!["anderes".into()]);
            tokio::time::sleep(Duration::from_millis(300)).await;
            s.send_to(b"def", ("127.0.0.1", port)).unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
            beendet.send_replace(vec!["anderes".into(), "ziel".into()]);
            std::future::pending::<()>().await;
        };
        // `cat` endet von selbst, weil die Eingabe endet, und nicht durch einen Abbruch
        let ausgabe = tokio::select! {
            r = kind.wait_with_output() => r.unwrap(),
            _ = einspeisen(port, eingabe, rx, "ziel") => panic!("Eingabe blieb offen"),
            _ = sender => unreachable!(),
        };
        assert!(ausgabe.status.success());
        assert_eq!(ausgabe.stdout, b"abcdef");
    }
}
