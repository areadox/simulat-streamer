//! Zweiter Ort für die täglichen Sicherungen: ein Ordner auf einem NAS oder in einer Cloud (WebDAV).

use crate::Core;
use crate::util::p;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

const EINSTELLUNG: &str = "sicherungsort";

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Ort {
    url: String,
    benutzer: String,
    passwort: String,
    /// letzte gelungene Übertragung
    zeit: String,
    fehler: String,
}

impl Ort {
    fn zeigen(&self) -> Value {
        json!({ "url": self.url, "benutzer": self.benutzer, "zeit": self.zeit, "fehler": self.fehler })
    }
}

impl Core {
    fn sicherungsort(&self) -> Ort {
        self.store.setting(EINSTELLUNG).unwrap_or_default()
    }

    /// Name am zweiten Ort, mit dem Benutzer darin, weil mehrere denselben Ordner nehmen können.
    fn name_am_ort(&self, name: &str) -> String {
        let wer = self.config.data_dir.file_name().unwrap_or_default();
        format!("{}-{name}", wer.to_string_lossy())
    }

    /// Überträgt eine Sicherung und löscht dort die, die es hier nicht mehr gibt. Ein Fehler wird
    /// gemerkt und in der Oberfläche gezeigt, die Sicherung auf dem Server gilt trotzdem.
    pub(crate) async fn an_zweiten_ort(&self, datei: &Path, name: &str, weg: &[String]) {
        let mut o = self.sicherungsort();
        if o.url.is_empty() {
            return;
        }
        match self.uebertragen(&o, datei, name).await {
            Ok(()) => {
                o.zeit = chrono::Utc::now().to_rfc3339();
                o.fehler.clear();
                for alt in weg {
                    let r = self.anfrage(&o, reqwest::Method::DELETE, alt).send().await;
                    if let Err(e) = r {
                        tracing::warn!("Alte Sicherung am zweiten Ort nicht gelöscht: {e}");
                    }
                }
            }
            Err(e) => {
                tracing::warn!("Sicherung am zweiten Ort: {e:#}");
                o.fehler = format!("{e:#}");
            }
        }
        let _ = self.store.set_setting(EINSTELLUNG, &o);
    }

    fn anfrage(&self, o: &Ort, m: reqwest::Method, name: &str) -> reqwest::RequestBuilder {
        let url = format!("{}/{}", o.url.trim_end_matches('/'), self.name_am_ort(name));
        let r = self.http.request(m, url);
        if o.benutzer.is_empty() {
            r
        } else {
            r.basic_auth(&o.benutzer, Some(&o.passwort))
        }
    }

    async fn uebertragen(&self, o: &Ort, datei: &Path, name: &str) -> Result<()> {
        let daten = tokio::fs::read(datei).await?;
        let r = self
            .anfrage(o, reqwest::Method::PUT, name)
            .timeout(std::time::Duration::from_secs(1800))
            .body(daten)
            .send()
            .await
            .map_err(|e| e.without_url())
            .context("Der zweite Ort ist nicht erreichbar")?;
        match r.status().as_u16() {
            200..=299 => Ok(()),
            401 | 403 => bail!("Benutzer oder Passwort falsch, oder kein Schreibrecht im Ordner"),
            404 | 409 => bail!("Den Ordner gibt es dort nicht"),
            s => bail!("Der zweite Ort hat die Sicherung abgelehnt (Fehler {s})"),
        }
    }
}

pub(crate) fn register_ops(core: &crate::CoreRef) {
    core.register_op(
        "core.backupZiel",
        "Zweiter Ort für die Sicherungen. Ergebnis: {url, benutzer, zeit, fehler}",
        |c, _| async move { Ok(c.sicherungsort().zeigen()) },
    );
    core.register_op(
        "core.backupZielSetzen",
        "Zweiten Ort für die Sicherungen einstellen (WebDAV). {url (leer = aus), benutzer?, passwort? (leer = unverändert)}",
        |c, v| async move {
            let alt = c.sicherungsort();
            let mut o = Ort {
                url: p(&v, "url").trim().to_string(),
                benutzer: p(&v, "benutzer").trim().to_string(),
                passwort: p(&v, "passwort"),
                ..Default::default()
            };
            if !o.url.is_empty() {
                let u = reqwest::Url::parse(&o.url).context("Die Adresse ist ungültig")?;
                if !matches!(u.scheme(), "http" | "https") {
                    bail!("Die Adresse muss mit https:// oder http:// anfangen");
                }
                let gleich = reqwest::Url::parse(&alt.url)
                    .is_ok_and(|a| a.origin() == u.origin());
                if o.passwort.is_empty() && !alt.passwort.is_empty() {
                    // sonst ließe sich das gespeicherte Passwort an einen fremden Server schicken
                    if !gleich {
                        bail!("Für einen anderen Server bitte das Passwort neu eingeben");
                    }
                    o.passwort = alt.passwort;
                }
            }
            c.store.set_setting(EINSTELLUNG, &o)?;
            Ok(o.zeigen())
        },
    );
}
