//! Tailscale Funnel für Kick und Ko-fi, über das auf dem PC installierte Tailscale.
//!
//! Mit der Weboberfläche spricht dieses Modul über dieselben Dateien in `data/tailscale/` wie der
//! Tailscale-Container neben dem Server (`tailscale/dienst.sh`). Anders als dort gehört Tailscale hier
//! dem Benutzer: Es wird nie ausgeschaltet oder abgemeldet, und eine fremde Freigabe bleibt stehen.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::{Child, Command};

pub struct Tailscale {
    dir: PathBuf,
    /// Webhook-Port auf diesem PC, das Einzige, was ins Internet geht
    ziel: String,
    /// Läuft gerade: `tailscale up` (wartet auf die Anmeldung) und `funnel` (wartet auf Freigabe)
    up: Option<Child>,
    funnel: Option<Child>,
}

fn programm() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("STREAMBOT_TAILSCALE") {
        return Some(p.into()).filter(|p: &PathBuf| p.is_file());
    }
    let orte: Vec<PathBuf> = if cfg!(windows) {
        ["ProgramFiles", "ProgramW6432"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|p| Path::new(&p).join("Tailscale").join("tailscale.exe"))
            .collect()
    } else {
        // auf dem Mac zuerst die App, sonst Homebrew oder das Paket der Distribution
        [
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
            "/opt/homebrew/bin/tailscale",
            "/usr/local/bin/tailscale",
            "/usr/bin/tailscale",
            "/usr/sbin/tailscale",
        ]
        .map(PathBuf::from)
        .into()
    };
    orte.into_iter().find(|p| p.is_file())
}

fn befehl(exe: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(exe);
    c.args(args).stdin(Stdio::null()).kill_on_drop(true);
    // die Mac-App benimmt sich damit wie das Kommandozeilenprogramm
    #[cfg(target_os = "macos")]
    c.env("TAILSCALE_BE_CLI", "1");
    #[cfg(windows)]
    c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    c
}

async fn ausgabe(exe: &Path, args: &[&str]) -> String {
    let c = befehl(exe, args).stderr(Stdio::null()).output();
    match tokio::time::timeout(Duration::from_secs(15), c).await {
        Ok(Ok(o)) => String::from_utf8_lossy(&o.stdout).into_owned(),
        _ => String::new(),
    }
}

fn laeuft(kind: &mut Option<Child>) -> bool {
    kind.as_mut()
        .is_some_and(|k| matches!(k.try_wait(), Ok(None)))
}

/// Wohin Funnel auf Port 443 gerade zeigt.
fn freigabe(status: &str) -> Option<String> {
    let v: Value = serde_json::from_str(status).ok()?;
    let host = v["AllowFunnel"]
        .as_object()?
        .iter()
        .find(|(k, an)| k.ends_with(":443") && **an == true)?
        .0
        .clone();
    let wege = v["Web"][&host]["Handlers"].as_object();
    Some(
        wege.and_then(|h| h.get("/"))
            .and_then(|h| h["Proxy"].as_str())
            .unwrap_or("etwas anderes")
            .to_string(),
    )
}

impl Tailscale {
    pub fn neu(data_dir: &Path, port: u16) -> Self {
        Tailscale {
            dir: data_dir.join("tailscale"),
            ziel: format!("http://127.0.0.1:{port}"),
            up: None,
            funnel: None,
        }
    }

    fn da(&self, name: &str) -> bool {
        self.dir.join(name).exists()
    }

    fn weg(&self, namen: &[&str]) {
        for n in namen {
            let _ = std::fs::remove_file(self.dir.join(n));
        }
    }

    fn schreibe(&self, name: &str, text: &str) {
        let tmp = self.dir.join(format!("{name}.tmp"));
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, self.dir.join(name));
        }
    }

    async fn runde(&mut self) {
        self.weg(&["abmelden"]);
        if !self.da("an") {
            // `offen` merkt sich, dass die Freigabe von hier kommt
            if self.da("offen")
                && let Some(exe) = programm()
            {
                let st = ausgabe(&exe, &["funnel", "status", "--json"]).await;
                if freigabe(&st).as_deref() == Some(&self.ziel) {
                    ausgabe(&exe, &["funnel", "--https=443", "off"]).await;
                }
            }
            (self.up, self.funnel) = (None, None);
            self.weg(&[
                "offen",
                "status.json",
                "funnel.json",
                "funnel.txt",
                "fehlt",
                "rechte",
                "up.txt",
                "lebt",
            ]);
            return;
        }
        self.schreibe("lebt", "");
        let Some(exe) = programm() else {
            self.schreibe("fehlt", "");
            return;
        };
        self.weg(&["fehlt"]);
        let st = ausgabe(&exe, &["status", "--json", "--peers=false"]).await;
        if !st.is_empty() {
            self.schreibe("status.json", &st);
        }
        let st: Value = serde_json::from_str(&st).unwrap_or(Value::Null);
        match st["BackendState"].as_str() {
            Some("Running") => {
                self.freigeben(&exe).await;
                let text = std::fs::read_to_string(self.dir.join("funnel.txt"));
                self.rechte(&text.unwrap_or_default());
            }
            // „NeedsMachineAuth“ und „Starting“ erledigen sich ohne uns
            Some("NeedsLogin" | "Stopped" | "NoState") if !laeuft(&mut self.up) => {
                let text = std::fs::read_to_string(self.dir.join("up.txt"));
                self.rechte(&text.unwrap_or_default());
                let meldungen = std::fs::File::create(self.dir.join("up.txt"));
                // den Anmelde-Link liefert danach `status`
                self.up = befehl(&exe, &["up", "--timeout=10m"])
                    .stdout(Stdio::null())
                    .stderr(meldungen.map_or_else(|_| Stdio::null(), Stdio::from))
                    .spawn()
                    .ok();
            }
            _ => {}
        }
    }

    /// Unter Linux darf anfangs nur root Tailscale bedienen. Die Weboberfläche nennt dann den
    /// Befehl, der es dem Benutzer erlaubt; danach geht es hier von selbst weiter.
    fn rechte(&self, meldung: &str) {
        if meldung.to_lowercase().contains("access denied") {
            self.schreibe("rechte", "");
        } else {
            self.weg(&["rechte"]);
        }
    }

    async fn freigeben(&mut self, exe: &Path) {
        let st = ausgabe(exe, &["funnel", "status", "--json"]).await;
        match freigabe(&st) {
            Some(z) if z == self.ziel => {
                self.schreibe("offen", "");
                self.weg(&["funnel.txt"]);
                self.schreibe("funnel.json", &st);
            }
            Some(z) => {
                self.weg(&["funnel.json"]);
                self.schreibe(
                    "funnel.txt",
                    &format!(
                        "Tailscale Funnel ist auf diesem PC schon für {z} eingerichtet. Bitte dort erst ausschalten."
                    ),
                );
            }
            None => {
                self.weg(&["funnel.json"]);
                if laeuft(&mut self.funnel) {
                    return;
                }
                // Ist Funnel im Konto noch nicht erlaubt, nennt der Befehl einen Link und wartet.
                let datei = || std::fs::File::create(self.dir.join("funnel.txt"));
                let (Ok(aus), Ok(err)) = (
                    datei(),
                    std::fs::OpenOptions::new()
                        .append(true)
                        .create(true)
                        .open(self.dir.join("funnel.txt")),
                ) else {
                    return;
                };
                self.funnel = befehl(exe, &["funnel", "--bg", "--yes", &self.ziel])
                    .stdout(aus)
                    .stderr(err)
                    .spawn()
                    .ok();
            }
        }
    }

    pub async fn laufen(mut self) {
        loop {
            if self.dir.is_dir() {
                self.runde().await;
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freigabe_lesen() {
        let st = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"pc.x.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8092"}}}},"AllowFunnel":{"pc.x.ts.net:443":true}}"#;
        assert_eq!(freigabe(st).as_deref(), Some("http://127.0.0.1:8092"));
        assert_eq!(freigabe("{}"), None);
        assert_eq!(freigabe(""), None);
        assert_eq!(
            freigabe(&st.replace("Proxy", "Path")).as_deref(),
            Some("etwas anderes")
        );
    }

    /// Mit einem nachgemachten `tailscale`, das seinen Zustand in Dateien hält.
    #[cfg(unix)]
    #[tokio::test]
    async fn ein_und_ausschalten() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("sb-tsw-{}", uuid::Uuid::new_v4()));
        let mut t = Tailscale::neu(&d, 8092);
        std::fs::create_dir_all(&t.dir).unwrap();
        let exe = d.join("ts-test");
        std::fs::write(&exe, format!(r#"#!/bin/sh
cd {d:?}
case "$*" in
  "status "*) [ -e up ] && echo '{{"BackendState":"Running"}}' || echo '{{"BackendState":"NeedsLogin","AuthURL":"https://login.tailscale.com/a/1"}}' ;;
  "up "*) touch up ;;
  "funnel status --json") cat funnel 2>/dev/null || echo '{{}}' ;;
  "funnel --https=443 off") rm funnel ;;
  "funnel --bg --yes http://127.0.0.1:8092") echo '{{"Web":{{"a:443":{{"Handlers":{{"/":{{"Proxy":"http://127.0.0.1:8092"}}}}}}}},"AllowFunnel":{{"a:443":true}}}}' > funnel ;;
esac
"#)).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        unsafe { std::env::set_var("STREAMBOT_TAILSCALE", &exe) };
        let warten = || tokio::time::sleep(Duration::from_millis(300));

        std::fs::write(t.dir.join("an"), "").unwrap();
        t.runde().await;
        assert!(
            std::fs::read_to_string(t.dir.join("status.json"))
                .unwrap()
                .contains("AuthURL")
        );
        warten().await;
        t.runde().await;
        warten().await;
        t.runde().await;
        assert!(t.da("funnel.json") && t.da("offen"));
        std::fs::remove_file(t.dir.join("an")).unwrap();
        t.runde().await;
        assert!(!d.join("funnel").exists() && !t.da("offen") && !t.da("funnel.json"));

        // eine fremde Freigabe wird weder ersetzt noch ausgeschaltet
        std::fs::write(d.join("funnel"), r#"{"AllowFunnel":{"a:443":true}}"#).unwrap();
        std::fs::write(t.dir.join("an"), "").unwrap();
        t.runde().await;
        assert!(!t.da("funnel.json"));
        assert!(
            std::fs::read_to_string(t.dir.join("funnel.txt"))
                .unwrap()
                .contains("schon")
        );
        std::fs::remove_file(t.dir.join("an")).unwrap();
        t.runde().await;
        assert!(d.join("funnel").exists());
    }
}
