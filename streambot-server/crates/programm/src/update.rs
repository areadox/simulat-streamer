//! Updates für das Programm.
//!
//! Die Weboberfläche benutzt dafür dieselben Dateien in `data/update/` wie unter Linux: Sie legt
//! `pruefen` oder `starten` ab und liest `stand.json` und `log.txt`. Statt des Systemdienstes mit
//! `update.sh` achtet hier das Programm selbst darauf und holt die fertige Ausgabe für sein System von GitHub.

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const REPO: &str = "areadox/simulat-streamer";
/// Datei im Release, die Angaben dazu und deren Echtheitsnachweis, für jedes System eigene.
#[cfg(windows)]
const DATEIEN: (&str, &str, &str) = (
    "simulat-streamer-setup.exe",
    "stand.json",
    "stand.sigstore.json",
);
#[cfg(target_os = "macos")]
const DATEIEN: (&str, &str, &str) = (
    "simulat-streamer-mac.dmg",
    "stand-mac.json",
    "stand-mac.sigstore.json",
);
#[cfg(target_os = "linux")]
const DATEIEN: (&str, &str, &str) = (
    "simulat-streamer-linux.AppImage",
    "stand-linux.json",
    "stand-linux.sigstore.json",
);
const SETUP: &str = DATEIEN.0;

/// Ein Stand des Programms. `nummer` ist die Zahl der Commits und wächst mit jeder Änderung.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stand {
    pub nummer: u64,
    pub commit: String,
    pub text: String,
    pub zeit: String,
}

/// `stand*.json` im Release, von den Workflows `windows-programm.yaml` und
/// `mac-linux-programm.yaml` geschrieben.
#[derive(Debug, Deserialize)]
struct Angebot {
    #[serde(flatten)]
    stand: Stand,
    sha256: String,
    /// Ordner, aus dem dieses Angebot stammt
    #[serde(skip)]
    quelle: String,
}

/// Der Stand, aus dem dieses Programm gebaut wurde (setzt der Workflow beim Bauen).
fn eigener() -> Stand {
    Stand {
        nummer: option_env!("SIMULAT_NUMMER")
            .and_then(|n| n.parse().ok())
            .unwrap_or(0),
        commit: option_env!("SIMULAT_COMMIT").unwrap_or("lokal").into(),
        text: option_env!("SIMULAT_TEXT")
            .unwrap_or("selbst gebaut")
            .into(),
        zeit: option_env!("SIMULAT_ZEIT").unwrap_or_default().into(),
    }
}

pub struct Updater {
    dir: PathBuf,
    http: reqwest::Client,
    /// Ordner mit der stabilen Ausgabe
    quelle: String,
    /// Ordner mit der neuesten Vorabversion
    vorab: String,
    github: String,
    /// Nur für den Test im Workflow, siehe [`ungeprueft`]
    ungeprueft: bool,
    ich: Stand,
    /// Zahl der Neuerungen, für das Menü am Symbol
    pub neuerungen: AtomicUsize,
}

/// Beim Ausprobieren im Workflow gibt es noch keinen Nachweis. Abschalten lässt sich die Prüfung
/// deshalb nur für Dateien von diesem Computer, nie für einen Download aus dem Netz.
fn ungeprueft(quelle: &str, schalter: Option<&str>) -> bool {
    schalter == Some("1") && quelle.starts_with("http://127.0.0.1:")
}

fn jetzt() -> String {
    chrono::Local::now().to_rfc3339()
}

fn lese(p: &Path) -> Value {
    std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

/// Was eine neue Version bringt: Commits (neueste zuerst) und die Overlays, die sich ändern.
#[derive(Default)]
struct Neues {
    commits: Vec<Value>,
    overlays: Vec<String>,
    /// Installiert ist eine Vorabversion, die neuer ist als die stabile Ausgabe.
    voraus: bool,
}

/// Mitgelieferte Overlays, deren Programmdateien (HTML/JS/CSS) unter den geänderten Dateien sind.
fn geaenderte_overlays(compare: &Value) -> Vec<String> {
    let mut l: Vec<String> = compare["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["filename"].as_str())
        .filter(|p| [".html", ".js", ".css"].iter().any(|e| p.ends_with(e)))
        .filter_map(|p| p.split_once('/'))
        .filter(|(ordner, _)| ordner.ends_with("-overlay"))
        .map(|(ordner, _)| ordner.to_string())
        .collect();
    l.sort();
    l.dedup();
    l
}

/// Erst in eine Nebendatei, damit die Weboberfläche nie eine halbe Datei liest.
fn schreibe(p: &Path, v: &Value) -> Result<()> {
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, v.to_string())?;
    std::fs::rename(&tmp, p)?;
    Ok(())
}

impl Updater {
    pub fn neu(data_dir: &Path) -> Result<Self> {
        let env = |k: &str, std: String| std::env::var(k).unwrap_or(std);
        let dir = data_dir.join("update");
        std::fs::create_dir_all(&dir)?;
        let release = format!("https://github.com/{REPO}/releases/download");
        let quelle = env(
            "STREAMBOT_UPDATE_URL",
            format!("{release}/windows-programm"),
        );
        let vorab = env("STREAMBOT_UPDATE_URL", format!("{release}/vorabversion"));
        let schalter = std::env::var("STREAMBOT_UPDATE_UNGEPRUEFT").ok();
        Ok(Updater {
            dir,
            http: reqwest::Client::builder()
                .user_agent("simulat-streamer")
                .connect_timeout(Duration::from_secs(15))
                .build()?,
            ungeprueft: ungeprueft(&quelle, schalter.as_deref()),
            quelle,
            vorab,
            github: env("STREAMBOT_GITHUB_API", "https://api.github.com".into()),
            ich: eigener(),
            neuerungen: AtomicUsize::new(0),
        })
    }

    fn log(&self, neu: bool, text: &str) {
        let f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(!neu)
            .truncate(neu)
            .open(self.dir.join("log.txt"));
        if let Ok(mut f) = f {
            let _ = writeln!(f, "{text}");
        }
    }

    fn letztes(&self, zustand: &str, meldung: &str, nachher: &str, dauer: u64) -> Result<()> {
        schreibe(
            &self.dir.join("letztes.json"),
            &json!({ "zustand": zustand, "meldung": meldung, "vorher": self.ich.commit,
                "nachher": nachher, "zeit": jetzt(), "dauer": dauer }),
        )
    }

    /// `stand.json` neu schreiben. Ohne `neu` bleibt die Liste der Neuerungen.
    fn stand(&self, neu: Option<Neues>) -> Result<()> {
        let p = self.dir.join("stand.json");
        let alt = lese(&p);
        // nach einem Update gilt die alte Liste nicht mehr
        let gleich = alt["aktuell"] == self.ich.commit.as_str();
        let geprueft = match (&neu, alt["geprueft"].as_str()) {
            (None, Some(g)) => g.to_string(),
            _ => jetzt(),
        };
        let (neu, overlays, voraus) = match neu {
            Some(n) => (json!(n.commits), json!(n.overlays), n.voraus),
            None => {
                let behalten = |k: &str| {
                    if gleich && alt[k].is_array() {
                        alt[k].clone()
                    } else {
                        json!([])
                    }
                };
                let voraus = gleich && alt["voraus"] == true;
                (behalten("neu"), behalten("overlays"), voraus)
            }
        };
        self.neuerungen
            .store(neu.as_array().map_or(0, Vec::len), Ordering::Relaxed);
        schreibe(
            &p,
            &json!({ "dienst": 1, "aktuell": self.ich.commit, "aktuellText": self.ich.text,
                "aktuellZeit": self.ich.zeit, "geprueft": geprueft, "neu": neu, "overlays": overlays,
                "voraus": voraus, "update": lese(&self.dir.join("letztes.json")) }),
        )
    }

    async fn text(&self, quelle: &str, datei: &str) -> Result<String> {
        Ok(self
            .http
            .get(format!("{quelle}/{datei}"))
            .timeout(Duration::from_secs(30))
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?)
    }

    /// Die Angaben zur Ausgabe in diesem Ordner, auch im Wortlaut für [`Self::echt`].
    async fn angebot(&self, quelle: &str) -> Result<(Angebot, String)> {
        let text = self.text(quelle, DATEIEN.1).await?;
        let mut a: Angebot =
            serde_json::from_str(&text).context("Antwort von GitHub nicht lesbar")?;
        a.quelle = quelle.into();
        Ok((a, text))
    }

    /// Stammen die Angaben wirklich aus unserem Projekt? Darin stehen Nummer und Prüfsumme, also
    /// sind damit auch der Download und die Reihenfolge der Versionen gesichert. Ohne Nachweis wird
    /// nichts installiert: Sonst müsste ein Angreifer ihn nur weglassen.
    async fn echt(&self, quelle: &str, angaben: &str) -> Result<()> {
        if self.ungeprueft {
            self.log(false, "Echtheit nicht geprüft (Testbetrieb)");
            return Ok(());
        }
        let nachweis = self.text(quelle, DATEIEN.2).await.map_err(|e| {
            anyhow!("Nicht installiert: Der Echtheitsnachweis für das Update ließ sich nicht laden. Bitte später noch einmal versuchen. ({e:#})")
        })?;
        let schluessel = sb_echtheit::schluessel(&self.http, &self.dir.join("sigstore")).await?;
        sb_echtheit::pruefen(
            angaben.as_bytes(),
            &nachweis,
            &schluessel,
            sb_echtheit::BRANCH,
        )
        .map_err(|e| {
            anyhow!("Nicht installiert: Es ist nicht nachgewiesen, dass dieses Update vom Simulat-Streamer stammt. Vielleicht wird gerade eine neue Version veröffentlicht, bitte in ein paar Minuten noch einmal versuchen. Bleibt die Meldung, nichts von Hand installieren und den Fehler melden. ({e:#})")
        })?;
        self.log(false, "Echtheit geprüft");
        Ok(())
    }

    /// Unterschied zwischen dem eigenen und dem neuen Stand.
    async fn aenderungen(&self, neu: &Stand) -> Result<Neues> {
        let v: Value = self
            .http
            .get(format!(
                "{}/repos/{REPO}/compare/{}...{}",
                self.github, self.ich.commit, neu.commit
            ))
            .timeout(Duration::from_secs(30))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let commits = v["commits"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .take(50)
            .map(|c| {
                let hash = c["sha"].as_str().unwrap_or("").chars().take(7);
                let text = c["commit"]["message"].as_str().unwrap_or("");
                json!({ "hash": hash.collect::<String>(), "text": text.lines().next() })
            })
            .collect();
        Ok(Neues {
            commits,
            overlays: geaenderte_overlays(&v),
            voraus: false,
        })
    }

    /// Das neueste Angebot, falls es neuer ist als dieses Programm. Vorabversionen zählen nur, wenn
    /// sie in der Weboberfläche eingeschaltet sind (leere Datei `vorabversionen`).
    async fn neues(&self) -> Result<(Option<(Angebot, String)>, Neues)> {
        let (mut a, mut angaben) = self
            .angebot(&self.quelle)
            .await
            .context("GitHub nicht erreichbar")?;
        let voraus = a.stand.nummer < self.ich.nummer;
        if self.dir.join("vorabversionen").exists() {
            match self.angebot(&self.vorab).await {
                Ok(v) if v.0.stand.nummer > a.stand.nummer => (a, angaben) = v,
                Ok(_) => {}
                Err(e) => tracing::warn!("Nach Vorabversionen sehen: {e:#}"),
            }
        }
        if a.stand.nummer <= self.ich.nummer {
            return Ok((
                None,
                Neues {
                    voraus,
                    ..Neues::default()
                },
            ));
        }
        let mut l = self.aenderungen(&a.stand).await.unwrap_or_default();
        l.voraus = voraus;
        if l.commits.is_empty() {
            l.commits
                .push(json!({ "hash": a.stand.commit, "text": a.stand.text }));
        }
        Ok((Some((a, angaben)), l))
    }

    async fn pruefen(&self) -> Result<()> {
        let (_, neu) = self.neues().await?;
        self.stand(Some(neu))
    }

    /// Lädt die neue Ausgabe und gibt seinen Pfad zurück; `None`, wenn es nichts Neues gibt.
    async fn holen(&self) -> Result<Option<PathBuf>> {
        let start = Instant::now();
        self.log(true, "==> Neuen Stand holen …");
        self.letztes("laeuft", "Update läuft …", "", 0)?;
        self.stand(None)?;
        let (angebot, neu) = self.neues().await?;
        let Some((a, angaben)) = angebot else {
            self.log(false, "Es gibt nichts Neues.");
            self.letztes("aktuell", "Schon aktuell", &self.ich.commit, 0)?;
            self.stand(Some(neu))?;
            return Ok(None);
        };
        self.echt(&a.quelle, &angaben).await?;
        let daten = self
            .http
            .get(format!("{}/{SETUP}", a.quelle))
            .timeout(Duration::from_secs(1800))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
            .context("Download abgebrochen")?;
        let summe: String = Sha256::digest(&daten)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if summe != a.sha256.to_lowercase() {
            bail!(
                "Die geladene Datei passt nicht zur Prüfsumme. Vielleicht wird gerade eine neue Version veröffentlicht, bitte in ein paar Minuten noch einmal versuchen."
            );
        }
        let pfad = self.dir.join(SETUP);
        tokio::fs::write(&pfad, &daten).await?;
        // liest das neue Programm nach dem Start, siehe `abschliessen`
        schreibe(
            &self.dir.join("neu.json"),
            &json!({ "nummer": a.stand.nummer, "neu": neu.commits, "sekunden": start.elapsed().as_secs() }),
        )?;
        self.log(
            false,
            &format!("{} MB geladen\n==> Neu starten …", daten.len() >> 20),
        );
        self.letztes("laeuft", "Update läuft …", &a.stand.commit, 0)?;
        self.stand(None)?;
        Ok(Some(pfad))
    }

    fn fehler(&self, e: &anyhow::Error) {
        tracing::warn!("Update: {e:#}");
        self.log(false, &format!("{e:#}"));
        let _ = self.letztes("fehler", &format!("{e:#}"), &self.ich.commit, 0);
        let _ = self.stand(None);
    }

    /// Beim Start: Lief gerade ein Update, das Ergebnis eintragen.
    pub fn abschliessen(&self) -> Result<()> {
        let l = lese(&self.dir.join("letztes.json"));
        let neu = lese(&self.dir.join("neu.json"));
        if l["zustand"] == "laeuft" {
            let vorher = l["vorher"].as_str().unwrap_or("").to_string();
            if neu["nummer"].as_u64().is_some_and(|n| self.ich.nummer >= n) {
                let mut t = format!("==> Fertig: {vorher} → {}", self.ich.commit);
                for c in neu["neu"].as_array().into_iter().flatten() {
                    let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
                    t.push_str(&format!("\n    {} {}", s("hash"), s("text")));
                }
                self.log(false, &t);
                let dauer = l["zeit"]
                    .as_str()
                    .and_then(|z| chrono::DateTime::parse_from_rfc3339(z).ok())
                    .map_or(0, |z| (chrono::Utc::now() - z.to_utc()).num_seconds())
                    .max(0) as u64
                    + neu["sekunden"].as_u64().unwrap_or(0);
                self.letztes("fertig", "Update fertig", &self.ich.commit, dauer)?;
            } else {
                self.fehler(&anyhow::anyhow!(
                    "Das Update wurde nicht zu Ende installiert, das Programm läuft mit dem bisherigen Stand weiter."
                ));
            }
        }
        for d in ["neu.json", SETUP] {
            let _ = std::fs::remove_file(self.dir.join(d));
        }
        self.stand(None)
    }

    /// Wartet auf Aufträge der Weboberfläche und der Automatik (`sb-api/src/autoupdate.rs`). `installieren` startet den geladenen Installer.
    pub async fn laufen(&self, installieren: impl Fn(&Path) -> Result<()>) {
        loop {
            let auftrag = |n: &str| {
                let p = self.dir.join(n);
                p.exists() && std::fs::remove_file(p).is_ok()
            };
            if auftrag("starten") {
                let _ = auftrag("pruefen");
                match self.holen().await {
                    Ok(None) => {}
                    Ok(Some(p)) => {
                        if let Err(e) = installieren(&p) {
                            self.fehler(&e.context("Update nicht installiert"));
                        }
                    }
                    Err(e) => self.fehler(&e),
                }
            } else if auftrag("pruefen")
                && let Err(e) = self.pruefen().await
            {
                tracing::warn!("Nach Updates sehen: {e:#}");
                let _ = self.stand(None);
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::get};

    async fn updater(nummer: u64, sha: &str) -> Updater {
        let sha = sha.to_string();
        let app = Router::new()
            .route(&format!("/dl/{}", DATEIEN.1), get(move || {
                let v = json!({ "nummer": nummer, "commit": "bbbbbbb", "text": "Neu", "zeit": "2026-01-02T00:00:00Z", "sha256": sha });
                async move { axum::Json(v) }
            }))
            .route(&format!("/dl/{SETUP}"), get(|| async { "setup" }))
            .route(&format!("/vorab/{}", DATEIEN.1), get(|| async {
                axum::Json(json!({ "nummer": 20, "commit": "ccccccc", "text": "Vorab", "zeit": "2026-01-03T00:00:00Z",
                    "sha256": summe_von(b"vorab") }))
            }))
            .route(&format!("/vorab/{SETUP}"), get(|| async { "vorab" }))
            .route("/repos/areadox/simulat-streamer/compare/{x}", get(|| async {
                axum::Json(json!({ "commits": [
                    { "sha": "aaaaaaaaaaaa", "commit": { "message": "Erstes\n\nmehr" } },
                    { "sha": "bbbbbbbbbbbb", "commit": { "message": "Zweites" } } ], "files": [
                    { "filename": "alert-overlay/follow-alert.html" },
                    { "filename": "alert-overlay/standard.js" },
                    { "filename": "vip-overlay/README.md" },
                    { "filename": "streambot-server/crates/sb-api/web/app.js" } ] }))
            }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        let d = std::env::temp_dir().join(format!("sb-upd-{}", uuid::Uuid::new_v4()));
        let mut u = Updater::neu(&d).unwrap();
        u.quelle = format!("{url}/dl");
        u.vorab = format!("{url}/vorab");
        u.ungeprueft = true;
        u.github = url;
        u.ich = Stand {
            nummer: 10,
            commit: "1234567".into(),
            text: "Alt".into(),
            zeit: String::new(),
        };
        u
    }

    #[tokio::test]
    async fn ohne_nachweis_kein_update() {
        let mut u = updater(12, &summe()).await;
        u.ungeprueft = false;
        // angeboten wird es, installiert nicht
        u.pruefen().await.unwrap();
        assert_eq!(u.neuerungen.load(Ordering::Relaxed), 2);
        let e = u.holen().await.unwrap_err();
        assert!(e.to_string().contains("ließ sich nicht laden"), "{e:#}");
        assert!(!u.dir.join(SETUP).exists());
        u.fehler(&e);
        let l = lese(&u.dir.join("stand.json"))["update"].clone();
        assert_eq!(l["zustand"], "fehler");
        assert!(l["meldung"].as_str().unwrap().contains("Echtheitsnachweis"));
    }

    #[test]
    fn pruefung_nur_lokal_abschaltbar() {
        assert!(ungeprueft("http://127.0.0.1:8099", Some("1")));
        assert!(!ungeprueft("http://127.0.0.1:8099", None));
        for fremd in [
            "https://github.com/areadox/simulat-streamer",
            "http://127.0.0.1.boese.example:80",
            "http://127.0.0.1@boese.example",
        ] {
            assert!(!ungeprueft(fremd, Some("1")), "{fremd}");
        }
    }

    fn summe_von(daten: &[u8]) -> String {
        Sha256::digest(daten)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn summe() -> String {
        summe_von(b"setup")
    }

    #[tokio::test]
    async fn vorabversion_nur_auf_wunsch() {
        // stabil ist 9, installiert 10, vorab 20
        let u = updater(9, &summe()).await;
        u.pruefen().await.unwrap();
        let s = lese(&u.dir.join("stand.json"));
        assert_eq!((&s["neu"], &s["voraus"]), (&json!([]), &json!(true)));
        assert!(u.holen().await.unwrap().is_none());

        std::fs::write(u.dir.join("vorabversionen"), b"").unwrap();
        let p = u.holen().await.unwrap().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"vorab");

        // eine neuere stabile Ausgabe gewinnt auch dann
        let u = updater(30, &summe()).await;
        std::fs::write(u.dir.join("vorabversionen"), b"").unwrap();
        let p = u.holen().await.unwrap().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"setup");
        assert_eq!(lese(&u.dir.join("stand.json"))["voraus"], false);
    }

    #[tokio::test]
    async fn update_ablauf() {
        let mut u = updater(12, &summe()).await;
        u.pruefen().await.unwrap();
        let s = lese(&u.dir.join("stand.json"));
        assert_eq!(s["neu"][0], json!({ "hash": "bbbbbbb", "text": "Zweites" }));
        assert_eq!(s["neu"][1]["text"], "Erstes");
        assert_eq!(s["overlays"], json!(["alert-overlay"]));
        assert_eq!(u.neuerungen.load(Ordering::Relaxed), 2);

        let p = u.holen().await.unwrap().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"setup");
        assert_eq!(
            lese(&u.dir.join("stand.json"))["update"]["zustand"],
            "laeuft"
        );

        // Installer lief durch: das neue Programm startet
        u.ich.nummer = 12;
        u.ich.commit = "bbbbbbb".into();
        u.abschliessen().unwrap();
        let s = lese(&u.dir.join("stand.json"));
        assert_eq!(s["update"]["zustand"], "fertig");
        assert_eq!(s["neu"], json!([]));
        assert_eq!(s["overlays"], json!([]));
        assert!(!p.exists());
        let log = std::fs::read_to_string(u.dir.join("log.txt")).unwrap();
        assert!(log.contains("==> Fertig: 1234567 → bbbbbbb\n    bbbbbbb Zweites\n"));
    }

    #[tokio::test]
    async fn abgebrochenes_update() {
        let u = updater(12, &summe()).await;
        u.holen().await.unwrap().unwrap();
        u.abschliessen().unwrap();
        let s = lese(&u.dir.join("stand.json"));
        assert_eq!(s["update"]["zustand"], "fehler");
    }

    #[tokio::test]
    async fn falsche_datei_und_nichts_neues() {
        let u = updater(12, "00").await;
        assert!(u.holen().await.is_err());
        assert!(!u.dir.join(SETUP).exists());
        // auch ein älterer Stand im Release ist kein Update
        let u = updater(9, &summe()).await;
        assert!(u.holen().await.unwrap().is_none());
        assert_eq!(
            lese(&u.dir.join("stand.json"))["update"]["zustand"],
            "aktuell"
        );
    }
}
