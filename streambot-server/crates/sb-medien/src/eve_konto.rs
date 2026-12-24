//! Anmeldung mit EVE-Charakteren und Abfrage ihres Kontostands für die ISK-Zähler.
//!
//! Die Anmeldung läuft über eine eigene App bei CCP (nur Client-ID, PKCE ohne Secret). Sie bekommt
//! allein das Recht, den Kontostand zu lesen. Die Token liegen verschlüsselt in den Einstellungen.
//! Gezählt wird in `sb-community::zaehler`, hier entstehen nur die Messwerte (`zaehler.isk`).

use crate::eve::esi_mit;
use crate::p;
use anyhow::{Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use parking_lot::Mutex;
use sb_core::CoreRef;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

const SETTINGS_KEY: &str = "eve.konten";
const RECHT: &str = "esi-wallet.read_character_wallet.v1";
/// Die Seite lädt absichtlich nicht: Die Adresse mit dem Code wird von Hand eingefügt. So passt
/// dieselbe App für jeden Server, egal unter welcher Adresse er läuft.
const WEITERLEITUNG: &str = "http://localhost/callback";
/// ESI erneuert den Kontostand alle 120 Sekunden
const ABSTAND: Duration = Duration::from_secs(125);

fn sso_base() -> String {
    std::env::var("EVE_SSO_URL").unwrap_or_else(|_| "https://login.eveonline.com".into())
}

fn jetzt() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Konto {
    id: i64,
    name: String,
    access: String,
    refresh: String,
    ablauf: i64,
    /// CCP nimmt die Anmeldung nicht mehr an
    ungueltig: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Daten {
    client_id: String,
    konten: Vec<Konto>,
}

pub struct Konten {
    core: CoreRef,
    /// schützt Lesen-Ändern-Schreiben der Einstellungen
    schreiben: Mutex<()>,
    /// offene Anmeldung: (state, code_verifier)
    pkce: Mutex<Option<(String, String)>>,
    /// letzter Fehler je Charakter
    fehler: Mutex<HashMap<i64, String>>,
    wecken: Notify,
}

/// Charakter-ID und Name aus dem Access-Token. Es kommt direkt über TLS vom Token-Endpunkt,
/// darum genügt der Inhalt.
fn charakter_aus(token: &str) -> Option<(i64, String)> {
    let mitte = token.split('.').nth(1)?.trim_end_matches('=');
    let v: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(mitte).ok()?).ok()?;
    let id = v["sub"].as_str()?.rsplit(':').next()?; // CHARACTER:EVE:<ID>
    Some((id.parse().ok()?, v["name"].as_str()?.to_string()))
}

impl Konten {
    fn daten(&self) -> Daten {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn aendern(&self, f: impl FnOnce(&mut Daten)) -> Result<()> {
        {
            let _s = self.schreiben.lock();
            let mut d = self.daten();
            f(&mut d);
            self.core.store.set_setting(SETTINGS_KEY, &d)?;
        }
        self.melden();
        Ok(())
    }

    fn stand(&self) -> Value {
        let d = self.daten();
        let fehler = self.fehler.lock();
        json!({
            "clientId": d.client_id,
            "weiterleitung": WEITERLEITUNG,
            "recht": RECHT,
            "konten": d.konten.iter().map(|k| json!({
                "id": k.id, "name": k.name,
                "fehler": if k.ungueltig {
                    Some("Anmeldung abgelaufen, bitte neu anmelden")
                } else {
                    fehler.get(&k.id).map(String::as_str)
                },
            })).collect::<Vec<_>>(),
        })
    }

    fn melden(&self) {
        self.core.set_status("eve", self.stand());
    }

    fn anmelde_url(&self) -> Result<String> {
        let d = self.daten();
        if d.client_id.is_empty() {
            bail!("Bitte zuerst die Client-ID der EVE-App eintragen");
        }
        let zufall = |n: usize| {
            URL_SAFE_NO_PAD.encode((0..n).map(|_| rand::random::<u8>()).collect::<Vec<_>>())
        };
        let (state, verifier) = (zufall(16), zufall(32));
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let url = reqwest::Url::parse_with_params(
            &format!("{}/v2/oauth/authorize", sso_base()),
            &[
                ("response_type", "code"),
                ("client_id", d.client_id.as_str()),
                ("redirect_uri", WEITERLEITUNG),
                ("scope", RECHT),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
                ("state", state.as_str()),
            ],
        )?;
        *self.pkce.lock() = Some((state, verifier));
        Ok(url.to_string())
    }

    /// Token holen. `Err(true)` = CCP lehnt ab, `Err(false)` = gerade nicht erreichbar.
    async fn token(&self, form: &[(&str, &str)]) -> Result<(String, String, i64), bool> {
        let r = self
            .core
            .http
            .post(format!("{}/v2/oauth/token", sso_base()))
            .form(form)
            .send()
            .await
            .map_err(|_| false)?;
        let status = r.status();
        if !status.is_success() {
            tracing::warn!("EVE-Anmeldung: {status}");
            return Err(matches!(status.as_u16(), 400 | 401));
        }
        let v: Value = r.json().await.map_err(|_| false)?;
        let access = p(&v, "access_token");
        if access.is_empty() {
            return Err(false);
        }
        let dauer = v["expires_in"].as_i64().unwrap_or(1200);
        Ok((access, p(&v, "refresh_token"), jetzt() + dauer - 60))
    }

    async fn abschliessen(&self, url: &str) -> Result<Value> {
        let u = reqwest::Url::parse(url.trim()).map_err(|_| anyhow!("Das ist keine Adresse"))?;
        let teil = |k: &str| {
            u.query_pairs()
                .find(|(n, _)| n == k)
                .map(|(_, w)| w.to_string())
                .unwrap_or_default()
        };
        let (code, state) = (teil("code"), teil("state"));
        if code.is_empty() {
            bail!("In der Adresse fehlt der Code, bitte die ganze Adresse kopieren");
        }
        let (soll, verifier) = self
            .pkce
            .lock()
            .clone()
            .ok_or_else(|| anyhow!("Keine EVE-Anmeldung offen, bitte neu starten"))?;
        if soll != state {
            bail!("Die Antwort passt nicht zur Anmeldung (state), bitte neu anmelden");
        }
        let client_id = self.daten().client_id;
        let (access, refresh, ablauf) = self
            .token(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("client_id", &client_id),
                ("code_verifier", &verifier),
            ])
            .await
            .map_err(|abgelehnt| {
                if abgelehnt {
                    anyhow!("EVE Online lehnt die Anmeldung ab. Stimmt die Client-ID?")
                } else {
                    anyhow!("EVE Online ist gerade nicht erreichbar")
                }
            })?;
        let (id, name) =
            charakter_aus(&access).ok_or_else(|| anyhow!("Antwort von EVE Online nicht lesbar"))?;
        if refresh.is_empty() {
            bail!("Der EVE-App fehlt das Recht {RECHT}");
        }
        *self.pkce.lock() = None;
        self.fehler.lock().remove(&id);
        let neu = Konto {
            id,
            name: name.clone(),
            access,
            refresh,
            ablauf,
            ungueltig: false,
        };
        self.aendern(|d| match d.konten.iter_mut().find(|k| k.id == id) {
            Some(k) => *k = neu,
            None => d.konten.push(neu),
        })?;
        self.wecken.notify_one();
        Ok(json!({ "name": name }))
    }

    async fn kontostand(&self, k: &Konto, client_id: &str) -> Result<f64, String> {
        let mut access = k.access.clone();
        if k.ablauf <= jetzt() {
            match self
                .token(&[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", &k.refresh),
                    ("client_id", client_id),
                ])
                .await
            {
                Ok((a, refresh, ablauf)) => {
                    access = a.clone();
                    self.konto_aendern(k, |x| {
                        x.access = a;
                        x.ablauf = ablauf;
                        if !refresh.is_empty() {
                            x.refresh = refresh;
                        }
                    });
                }
                Err(true) => {
                    self.konto_aendern(k, |x| x.ungueltig = true);
                    return Err("Anmeldung abgelaufen, bitte neu anmelden".into());
                }
                Err(false) => return Err("EVE Online ist gerade nicht erreichbar".into()),
            }
        }
        let (v, _) = esi_mit(
            &self.core,
            &format!("/characters/{}/wallet", k.id),
            None,
            Some(&access),
        )
        .await
        .map_err(|e| e.text)?;
        v.as_f64()
            .ok_or_else(|| "Antwort von EVE Online nicht lesbar".into())
    }

    /// Nur ändern, wenn inzwischen niemand das Konto entfernt oder neu angemeldet hat.
    fn konto_aendern(&self, alt: &Konto, f: impl FnOnce(&mut Konto)) {
        let r = self.aendern(|d| {
            if let Some(x) = d
                .konten
                .iter_mut()
                .find(|x| x.id == alt.id && x.refresh == alt.refresh)
            {
                f(x);
            }
        });
        if let Err(e) = r {
            tracing::warn!("EVE-Konto speichern: {e:#}");
        }
    }

    async fn messen(&self) {
        let d = self.daten();
        for k in d.konten.iter().filter(|k| !k.ungueltig) {
            let r = self.kontostand(k, &d.client_id).await;
            // in der Zwischenzeit entfernt?
            if !self.daten().konten.iter().any(|x| x.id == k.id) {
                continue;
            }
            match r {
                Ok(stand) => {
                    self.fehler.lock().remove(&k.id);
                    let v = json!({ "id": k.id, "stand": stand });
                    if let Err(e) = self.core.call_op("zaehler.isk", v).await {
                        tracing::warn!("ISK-Zähler: {e:#}");
                    }
                }
                Err(e) => {
                    self.fehler.lock().insert(k.id, e);
                }
            }
        }
        if !d.konten.is_empty() {
            self.melden();
        }
    }
}

pub fn start(core: &CoreRef) {
    let me = Arc::new(Konten {
        core: core.clone(),
        schreiben: Mutex::new(()),
        pkce: Mutex::new(None),
        fehler: Mutex::default(),
        wecken: Notify::new(),
    });
    me.melden();
    let m = me.clone();
    core.spawn_task(async move {
        loop {
            // kurz warten, damit beim Start schon alle Bausteine da sind
            tokio::time::sleep(Duration::from_secs(1)).await;
            m.messen().await;
            let _ = tokio::time::timeout(ABSTAND, m.wecken.notified()).await;
        }
    });
    let m = me.clone();
    core.register_op(
        "eve.konten",
        "Angemeldete EVE-Charaktere für die ISK-Zähler.",
        move |_, _| {
            let m = m.clone();
            async move { Ok(m.stand()) }
        },
    );
    let m = me.clone();
    core.register_op(
        "eve.clientId",
        "Client-ID der eigenen EVE-App speichern. {clientId}",
        move |_, v| {
            let m = m.clone();
            async move {
                m.aendern(|d| d.client_id = p(&v, "clientId").trim().to_string())?;
                Ok(m.stand())
            }
        },
    );
    let m = me.clone();
    core.register_op(
        "eve.anmelden",
        "EVE-Charakter anmelden. Ergebnis: {url} zum Öffnen im Browser",
        move |_, _| {
            let m = m.clone();
            async move { Ok(json!({ "url": m.anmelde_url()? })) }
        },
    );
    let m = me.clone();
    core.register_op(
        "eve.anmeldungAbschliessen",
        "EVE-Anmeldung abschließen. {url} (Adresse nach der Weiterleitung)",
        move |_, v| {
            let m = m.clone();
            async move { m.abschliessen(&p(&v, "url")).await }
        },
    );
    let m = me.clone();
    core.register_op(
        "eve.abmelden",
        "EVE-Charakter entfernen. {id}",
        move |_, v| {
            let m = m.clone();
            async move {
                let id = v["id"].as_i64().unwrap_or(0);
                m.aendern(|d| d.konten.retain(|k| k.id != id))?;
                m.core
                    .call_op("zaehler.isk", json!({ "id": id, "weg": true }))
                    .await?;
                Ok(m.stand())
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charakter_im_token() {
        let t = |v: Value| format!("x.{}.y", URL_SAFE_NO_PAD.encode(v.to_string()));
        assert_eq!(
            charakter_aus(&t(
                json!({ "sub": "CHARACTER:EVE:90000001", "name": "Test Pilot" })
            )),
            Some((90000001, "Test Pilot".into()))
        );
        assert_eq!(charakter_aus(&t(json!({ "sub": "x" }))), None);
        assert_eq!(charakter_aus("kaputt"), None);
    }
}
