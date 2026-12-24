//! Aufruf von FFmpeg.

use tokio::process::{Child, Command};

pub(crate) fn ffmpeg() -> Command {
    let bin = std::env::var("STREAMBOT_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(bin);
    // sonst geht beim Windows-Programm für jedes FFmpeg ein Konsolenfenster auf
    #[cfg(windows)]
    cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    cmd
}

/// Wie `spawn`. Unter Windows endet das FFmpeg außerdem mit dem Programm, auch wenn es abstürzt
/// oder im Task-Manager beendet wird; sonst liefe die Übertragung unbemerkt weiter.
pub(crate) fn starten(cmd: &mut Command) -> std::io::Result<Child> {
    let kind = cmd.kill_on_drop(true).spawn()?;
    #[cfg(windows)]
    if let Some(h) = kind.raw_handle() {
        gruppe::aufnehmen(h);
    }
    Ok(kind)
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
