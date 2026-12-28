//! Zweiter Ort für die täglichen Sicherungen: ein Ordner auf einem NAS oder in einer Cloud (WebDAV).
//! Bei einer Nextcloud meldet sich der Benutzer im Browser an (Login Flow v2), der Server bekommt
//! ein eigenes App-Passwort und legt den Ordner selbst an.

use crate::Core;
use crate::util::{begrenzt_laden, p};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

const EINSTELLUNG: &str = "sicherungsort";

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Ort {
    url: String,
    benutzer: String,
    passwort: String,
    /// Adresse der Nextcloud, wenn der Ort darüber verbunden wurde, und der Ordner darin
    nextcloud: String,
    ordner: String,
    /// letzte gelungene Übertragung
    zeit: String,
    fehler: String,
}

impl Ort {
    fn zeigen(&self) -> Value {
        json!({ "url": self.url, "benutzer": self.benutzer, "nextcloud": self.nextcloud, "ordner": self.ordner, "zeit": self.zeit, "fehler": self.fehler })
    }
}

/// Eine begonnene Anmeldung an einer Nextcloud, bis der Benutzer sie im Browser bestätigt.
#[derive(Clone)]
pub(crate) struct Anmeldung {
    server: String,
    ordner: Vec<String>,
    token: String,
    seit: Instant,
}

/// Nextcloud verwirft eine nicht bestätigte Anmeldung nach 20 Minuten.
const ANMELDUNG_GILT: Duration = Duration::from_secs(20 * 60);

/// Adresse, wie man sie aus dem Browser kopiert, auf die der Nextcloud selbst kürzen.
fn server_adresse(eingabe: &str) -> Result<String> {
    let e = eingabe.trim();
    let mit = if e.contains("://") {
        e.to_string()
    } else {
        format!("https://{e}")
    };
    let mut u = reqwest::Url::parse(&mit).context("Die Adresse ist ungültig")?;
    if !matches!(u.scheme(), "http" | "https") {
        bail!("Die Adresse muss mit https:// oder http:// anfangen");
    }
    u.set_query(None);
    u.set_fragment(None);
    let _ = u.set_username("");
    let _ = u.set_password(None);
    let mut s = u.to_string();
    let ab = s.len() - u.path().len();
    for teil in [
        "/index.php",
        "/apps/",
        "/login",
        "/remote.php",
        "/status.php",
    ] {
        if let Some(i) = s[ab..].find(teil) {
            s.truncate(ab + i);
        }
    }
    Ok(s.trim_end_matches('/').to_string())
}

fn ordner_teile(eingabe: &str) -> Result<Vec<String>> {
    let teile: Vec<String> = eingabe
        .split(['/', '\\'])
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if teile.iter().any(|t| t == "." || t == "..") {
        bail!("Der Ordnername ist ungültig");
    }
    if teile.is_empty() {
        return Ok(vec!["Simulat-Streamer".into()]);
    }
    Ok(teile)
}

fn dav_adresse(server: &str, wer: &str, ordner: &[String]) -> Result<String> {
    let mut u = reqwest::Url::parse(server)?;
    u.path_segments_mut()
        .map_err(|_| anyhow!("Die Adresse ist ungültig"))?
        .pop_if_empty()
        .extend(["remote.php", "dav", "files", wer])
        .extend(ordner);
    Ok(u.to_string())
}

/// Die Antworten der Nextcloud sind kurz, mehr wird nicht eingelesen.
async fn json_laden(r: reqwest::Response) -> Result<Value> {
    serde_json::from_slice(&begrenzt_laden(r, 1 << 20).await?)
        .context("Die Antwort der Nextcloud ist nicht lesbar")
}

fn nicht_erreichbar(e: reqwest::Error) -> anyhow::Error {
    if format!("{e:?}").to_lowercase().contains("certificate") {
        return anyhow!(
            "Das Zertifikat der Nextcloud ist ungültig oder selbst ausgestellt, der Server lehnt es ab"
        );
    }
    anyhow::Error::from(e.without_url()).context("Die Nextcloud ist nicht erreichbar")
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
        let ergebnis = self.uebertragen(&o, datei, name).await;
        match &ergebnis {
            Ok(()) => {
                for alt in weg {
                    let r = self.anfrage(&o, reqwest::Method::DELETE, alt).send().await;
                    if let Err(e) = r {
                        tracing::warn!("Alte Sicherung am zweiten Ort nicht gelöscht: {e}");
                    }
                }
            }
            Err(e) => tracing::warn!("Sicherung am zweiten Ort: {e:#}"),
        }
        // Die Übertragung kann dauern: Wurde der Ort inzwischen geändert, gilt die neue Einstellung.
        let vorher = std::mem::replace(&mut o, self.sicherungsort());
        if o.url != vorher.url {
            return;
        }
        match ergebnis {
            Ok(()) => {
                o.zeit = chrono::Utc::now().to_rfc3339();
                o.fehler.clear();
            }
            Err(e) => o.fehler = format!("{e:#}"),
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
        let mut status = self.hochladen(o, datei, name).await?;
        if matches!(status, 404 | 409) && !o.nextcloud.is_empty() {
            self.ordner_anlegen(o).await?;
            status = self.hochladen(o, datei, name).await?;
        }
        match status {
            200..=299 => Ok(()),
            401 | 403 => bail!("Benutzer oder Passwort falsch, oder kein Schreibrecht im Ordner"),
            404 | 409 => bail!("Den Ordner gibt es dort nicht"),
            413 => bail!("Die Sicherung ist für den zweiten Ort zu groß"),
            507 => bail!("Am zweiten Ort ist kein Platz mehr"),
            s => bail!("Der zweite Ort hat die Sicherung abgelehnt (Fehler {s})"),
        }
    }

    async fn hochladen(&self, o: &Ort, datei: &Path, name: &str) -> Result<u16> {
        let daten = tokio::fs::read(datei).await?;
        let r = self
            .anfrage(o, reqwest::Method::PUT, name)
            .timeout(Duration::from_secs(1800))
            .body(daten)
            .send()
            .await
            .map_err(|e| e.without_url())
            .context("Der zweite Ort ist nicht erreichbar")?;
        Ok(r.status().as_u16())
    }

    /// Legt den Ordner in der Nextcloud an, Ebene für Ebene (405 = gibt es schon).
    async fn ordner_anlegen(&self, o: &Ort) -> Result<()> {
        let teile = ordner_teile(&o.ordner)?;
        // o.url endet mit genau diesen Ebenen
        let mut u = reqwest::Url::parse(&o.url)?;
        for _ in &teile {
            u.path_segments_mut()
                .map_err(|_| anyhow!("Die Adresse ist ungültig"))?
                .pop();
        }
        for t in &teile {
            u.path_segments_mut()
                .map_err(|_| anyhow!("Die Adresse ist ungültig"))?
                .push(t);
            let s = self
                .http
                .request(reqwest::Method::from_bytes(b"MKCOL")?, u.clone())
                .basic_auth(&o.benutzer, Some(&o.passwort))
                .send()
                .await
                .map_err(nicht_erreichbar)?
                .status()
                .as_u16();
            if !matches!(s, 200..=299 | 405) {
                bail!("Der Ordner ließ sich in der Nextcloud nicht anlegen (Fehler {s})");
            }
        }
        Ok(())
    }

    /// Beginnt die Anmeldung und liefert die Seite, auf der der Benutzer sie bestätigt.
    async fn nextcloud_start(&self, eingabe: &str, ordner: &str) -> Result<Value> {
        let ordner = ordner_teile(ordner)?;
        let server = server_adresse(eingabe)?;
        self.url_erlaubt(&server)?;
        let keine = "Unter dieser Adresse antwortet keine Nextcloud";
        let r = self
            .http
            .get(format!("{server}/status.php"))
            .send()
            .await
            .map_err(nicht_erreichbar)?;
        // Leitet der Server um (http auf https, anderer Name), gilt ab hier das Ziel.
        let server = server_adresse(r.url().as_str())?;
        let status = json_laden(r).await.map_err(|_| anyhow!(keine))?;
        if status["installed"] != true {
            bail!(keine);
        }
        if status["maintenance"] == true {
            bail!("Die Nextcloud ist gerade im Wartungsmodus");
        }
        let r = self
            .http
            .post(format!("{server}/index.php/login/v2"))
            // unter diesem Namen steht der Zugang später in der Nextcloud
            .header(reqwest::header::USER_AGENT, "Simulat-Streamer")
            .send()
            .await
            .map_err(nicht_erreichbar)?;
        if !r.status().is_success() {
            bail!(
                "Die Nextcloud hat die Anmeldung abgelehnt (Fehler {})",
                r.status().as_u16()
            );
        }
        let v = json_laden(r).await.map_err(|_| anyhow!(keine))?;
        let (token, login) = (p(&v["poll"], "token"), p(&v, "login"));
        // Die Adresse öffnet der Browser, also nur echte Webseiten durchlassen.
        if token.is_empty()
            || !reqwest::Url::parse(&login).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
        {
            bail!(keine);
        }
        *self.nextcloud.lock() = Some(Anmeldung {
            server,
            ordner,
            token,
            seit: Instant::now(),
        });
        Ok(json!({ "url": login }))
    }

    /// Fragt einmal nach, ob die Anmeldung bestätigt ist, und richtet dann den Ort ein.
    async fn nextcloud_warten(&self) -> Result<Value> {
        let offen = self.nextcloud.lock().clone();
        let a = offen.context("Es ist keine Anmeldung an der Nextcloud offen")?;
        if a.seit.elapsed() > ANMELDUNG_GILT {
            *self.nextcloud.lock() = None;
            bail!("Die Anmeldung ist abgelaufen, bitte noch einmal verbinden");
        }
        // Bewusst die eingegebene Adresse statt der aus der Antwort: Hinter einem Proxy nennt
        // Nextcloud manchmal eine, die von hier nicht oder nur ohne https erreichbar ist.
        let r = self
            .http
            .post(format!("{}/index.php/login/v2/poll", a.server))
            .form(&[("token", &a.token)])
            .send()
            .await;
        let r = match r {
            Ok(r) if r.status().is_success() => r,
            _ => return Ok(json!({ "wartet": true })),
        };
        // Den Zugang gibt es nur ein einziges Mal.
        *self.nextcloud.lock() = None;
        let v = json_laden(r).await?;
        let mut o = Ort {
            benutzer: p(&v, "loginName"),
            passwort: p(&v, "appPassword"),
            ordner: a.ordner.join("/"),
            nextcloud: a.server,
            ..Default::default()
        };
        match self.nextcloud_benutzer(&o).await {
            Ok(wer) => o.url = dav_adresse(&o.nextcloud, &wer, &a.ordner)?,
            Err(e) => {
                self.zugang_loeschen(&o).await;
                return Err(e);
            }
        }
        let alt = self.sicherungsort();
        self.store.set_setting(EINSTELLUNG, &o)?;
        self.zugang_loeschen(&alt).await;
        Ok(o.zeigen())
    }

    /// Kennung des Benutzers für die Ordneradresse. Sie kann vom Anmeldenamen abweichen,
    /// z. B. wenn man sich mit der E-Mail-Adresse anmeldet.
    async fn nextcloud_benutzer(&self, o: &Ort) -> Result<String> {
        let r = self
            .http
            .get(format!("{}/ocs/v2.php/cloud/user?format=json", o.nextcloud))
            .header("OCS-APIRequest", "true")
            .basic_auth(&o.benutzer, Some(&o.passwort))
            .send()
            .await
            .map_err(nicht_erreichbar)?;
        let v = json_laden(r).await.unwrap_or_default();
        let id = p(&v["ocs"]["data"], "id");
        if id.is_empty() {
            bail!("Die Nextcloud hat den Benutzer nicht genannt, bitte noch einmal verbinden");
        }
        Ok(id)
    }

    /// Löscht das App-Passwort in der Nextcloud. Klappt das nicht, bleibt es dort stehen und der
    /// Benutzer kann es in seinen Einstellungen löschen; `false` heißt genau das.
    async fn zugang_loeschen(&self, o: &Ort) -> bool {
        if o.nextcloud.is_empty() {
            return true;
        }
        let r = self
            .http
            .delete(format!("{}/ocs/v2.php/core/apppassword", o.nextcloud))
            .header("OCS-APIRequest", "true")
            .basic_auth(&o.benutzer, Some(&o.passwort))
            .send()
            .await;
        // 401: Der Benutzer hat es dort schon selbst gelöscht.
        r.is_ok_and(|r| r.status().is_success() || r.status().as_u16() == 401)
    }
}

pub(crate) fn register_ops(core: &crate::CoreRef) {
    core.register_op(
        "core.backupZiel",
        "Zweiter Ort für die Sicherungen. Ergebnis: {url, benutzer, nextcloud, ordner, zeit, fehler}",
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
                c.url_erlaubt(&o.url)?;
                let gleich = reqwest::Url::parse(&alt.url)
                    .is_ok_and(|a| a.origin() == u.origin());
                if o.passwort.is_empty() && !alt.passwort.is_empty() {
                    // sonst ließe sich das gespeicherte Passwort an einen fremden Server schicken
                    if !gleich {
                        bail!("Für einen anderen Server bitte das Passwort neu eingeben");
                    }
                    o.passwort = alt.passwort.clone();
                }
            }
            c.store.set_setting(EINSTELLUNG, &o)?;
            if o.passwort != alt.passwort {
                c.zugang_loeschen(&alt).await;
            }
            Ok(o.zeigen())
        },
    );
    core.register_op(
        "core.nextcloudStart",
        "Anmeldung an einer Nextcloud für die Sicherungen beginnen. {adresse, ordner?}. Ergebnis: {url} zum Bestätigen im Browser",
        |c, v| async move { c.nextcloud_start(&p(&v, "adresse"), &p(&v, "ordner")).await },
    );
    core.register_op(
        "core.nextcloudWarten",
        "Prüfen, ob die Anmeldung an der Nextcloud bestätigt ist. Ergebnis: {wartet} oder der eingerichtete Ort",
        |c, _| async move { c.nextcloud_warten().await },
    );
    core.register_op(
        "core.nextcloudTrennen",
        "Nextcloud für die Sicherungen trennen und den Zugang dort löschen. Ergebnis: {geloescht}",
        |c, _| async move {
            let alt = c.sicherungsort();
            if alt.nextcloud.is_empty() {
                bail!("Es ist keine Nextcloud verbunden");
            }
            c.store.set_setting(EINSTELLUNG, &Ort::default())?;
            Ok(json!({ "geloescht": c.zugang_loeschen(&alt).await }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Store};
    use std::sync::Arc;

    #[test]
    fn adressen() {
        for (ein, aus) in [
            ("cloud.example.de", "https://cloud.example.de"),
            (" https://cloud.example.de/ ", "https://cloud.example.de"),
            (
                "https://example.de/nextcloud/index.php/apps/files/?dir=/",
                "https://example.de/nextcloud",
            ),
            (
                "https://cloud.example.de/apps/dashboard/",
                "https://cloud.example.de",
            ),
            (
                "https://login.example.de/login?x=1",
                "https://login.example.de",
            ),
            (
                "http://192.168.0.5:8080/status.php",
                "http://192.168.0.5:8080",
            ),
        ] {
            assert_eq!(server_adresse(ein).unwrap(), aus, "{ein}");
        }
        assert!(server_adresse("ftp://cloud.example.de").is_err());
        assert!(server_adresse("").is_err());

        assert_eq!(
            ordner_teile(" /Stream/ Sicherung ").unwrap(),
            ["Stream", "Sicherung"]
        );
        assert_eq!(ordner_teile("").unwrap(), ["Simulat-Streamer"]);
        assert!(ordner_teile("a/../b").is_err());
        assert_eq!(
            dav_adresse("https://example.de/nc", "anna b", &["Für Stream".into()]).unwrap(),
            "https://example.de/nc/remote.php/dav/files/anna%20b/F%C3%BCr%20Stream"
        );
    }

    /// Kleine Nextcloud nach der Beschreibung des Login Flow v2; merkt sich alle Anfragen.
    async fn nextcloud() -> (String, Arc<parking_lot::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let basis = format!("http://{}", l.local_addr().unwrap());
        let log = Arc::new(parking_lot::Mutex::new(Vec::<String>::new()));
        let (b, merken) = (basis.clone(), log.clone());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut d = Vec::new();
                let (kopf, laenge) = loop {
                    if s.read_buf(&mut d).await.unwrap() == 0 {
                        break (String::new(), 0);
                    }
                    if let Some(i) = d.windows(4).position(|w| w == b"\r\n\r\n") {
                        let k = String::from_utf8_lossy(&d[..i]).to_string();
                        let n = k
                            .to_lowercase()
                            .lines()
                            .find_map(|z| z.strip_prefix("content-length: ")?.parse().ok())
                            .unwrap_or(0);
                        break (k, i + 4 + n);
                    }
                };
                while d.len() < laenge && s.read_buf(&mut d).await.unwrap() > 0 {}
                let zeile = kopf.lines().next().unwrap_or("");
                let zeile = zeile.trim_end_matches(" HTTP/1.1").to_string();
                let angemeldet = kopf.contains("Basic YW5uYUBleGFtcGxlLmRlOmdlaGVpbQ=="); // anna@example.de:geheim
                let schon = |z: &str| merken.lock().iter().filter(|x| *x == z).count();
                let ordner = "MKCOL /remote.php/dav/files/anna/Stream/Sicherung";
                let (status, text) = match zeile.as_str() {
                    "GET /status.php" => (200, json!({ "installed": true, "maintenance": false })),
                    "POST /index.php/login/v2" => (
                        200,
                        json!({ "poll": { "token": "tok", "endpoint": "http://falsch.invalid/" }, "login": format!("{b}/bestaetigen") }),
                    ),
                    "POST /index.php/login/v2/poll" if schon(&zeile) == 1 => (
                        200,
                        json!({ "server": "http://falsch.invalid", "loginName": "anna@example.de", "appPassword": "geheim" }),
                    ),
                    "POST /index.php/login/v2/poll" => (404, json!([])),
                    _ if !angemeldet => (401, json!({})),
                    "GET /ocs/v2.php/cloud/user?format=json" => {
                        (200, json!({ "ocs": { "data": { "id": "anna" } } }))
                    }
                    "DELETE /ocs/v2.php/core/apppassword" => (200, json!({})),
                    z if z.starts_with("MKCOL ") => {
                        (if schon(z) == 0 { 201 } else { 405 }, json!({}))
                    }
                    z if z.starts_with("PUT ") => {
                        (if schon(ordner) > 0 { 201 } else { 409 }, json!({}))
                    }
                    _ => (500, json!({})),
                };
                merken.lock().push(zeile);
                let text = text.to_string();
                let r = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                    text.len()
                );
                let _ = s.write_all(r.as_bytes()).await;
            }
        });
        (basis, log)
    }

    #[tokio::test]
    async fn nextcloud_von_anmelden_bis_trennen() {
        let (basis, log) = nextcloud().await;
        let dir = std::env::temp_dir().join(format!("nextcloud-{}", uuid::Uuid::new_v4()));
        let mut c = Config::from_env();
        c.data_dir = dir.join("thomas");
        c.internet = false;
        let core = Core::new(c.clone(), Store::in_memory().unwrap());

        assert!(
            core.call_op("core.nextcloudWarten", json!({}))
                .await
                .is_err()
        );
        let ein = json!({ "adresse": format!("{basis}/index.php/apps/files/"), "ordner": "Stream/Sicherung" });
        let r = core
            .call_op("core.nextcloudStart", ein.clone())
            .await
            .unwrap();
        assert_eq!(r["url"], format!("{basis}/bestaetigen"));
        let r = core
            .call_op("core.nextcloudWarten", json!({}))
            .await
            .unwrap();
        assert_eq!(r["wartet"], true);
        let r = core
            .call_op("core.nextcloudWarten", json!({}))
            .await
            .unwrap();
        assert_eq!(
            r["url"],
            format!("{basis}/remote.php/dav/files/anna/Stream/Sicherung")
        );
        assert!(!r.to_string().contains("geheim"));

        // Der Ordner fehlt noch: anlegen und noch einmal übertragen
        let name = core.backup_now().await.unwrap();
        let ziel = core.call_op("core.backupZiel", json!({})).await.unwrap();
        assert_eq!(ziel["fehler"], "");
        assert_ne!(ziel["zeit"], "");
        let put = format!("PUT /remote.php/dav/files/anna/Stream/Sicherung/thomas-{name}");
        assert_eq!(
            log.lock().split_off(5),
            [
                put.as_str(),
                "MKCOL /remote.php/dav/files/anna/Stream",
                "MKCOL /remote.php/dav/files/anna/Stream/Sicherung",
                put.as_str(),
            ]
        );

        let r = core
            .call_op("core.nextcloudTrennen", json!({}))
            .await
            .unwrap();
        assert_eq!(r["geloescht"], true);
        assert_eq!(
            log.lock().last().unwrap(),
            "DELETE /ocs/v2.php/core/apppassword"
        );
        let ziel = core.call_op("core.backupZiel", json!({})).await.unwrap();
        assert_eq!(ziel["url"], "");

        // Steht der Server im Internet, sind interne Adressen gesperrt
        c.internet = true;
        let core = Core::new(c, Store::in_memory().unwrap());
        assert!(core.call_op("core.nextcloudStart", ein).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
