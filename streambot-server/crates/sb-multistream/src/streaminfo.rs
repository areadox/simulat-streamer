//! Titel, Spiel/Kategorie und Tags für alle Plattformen auf einmal setzen.
//!
//! - Twitch über die vorhandene Twitch-Anmeldung (`twitch.updateChannel`).
//! - YouTube über die YouTube Data API v3. Anmeldung per Geräte-Code (Google-OAuth-Client
//!   vom Typ „Fernseher und Geräte mit begrenzter Eingabe“), Scope `youtube`. Gesetzt wird
//!   der laufende oder nächste geplante Livestream (Titel, Tags, Kategorie Gaming/People).
//! - Kick über die Kick Public API (OAuth 2.1 mit PKCE, Scope `channel:write`).

use crate::steamkategorie::gleich;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use parking_lot::Mutex;
use sb_core::CoreRef;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;

const KEY: &str = "streaminfo";
const YT_SCOPE: &str = "https://www.googleapis.com/auth/youtube";
const YT_API: &str = "https://www.googleapis.com/youtube/v3";
const GOOGLE_TOKEN: &str = "https://oauth2.googleapis.com/token";
const KICK_ID: &str = "https://id.kick.com";
const KICK_API: &str = "https://api.kick.com/public";
const KICK_SCOPES: &str = "user:read channel:read channel:write chat:write events:subscribe";
/// Nur auf Wunsch (Chat-Schutz): Kick lehnt die Anmeldung ab, wenn die App ein Recht nicht hat
pub(crate) const KICK_LOESCHEN: &str = "moderation:chat_message:manage";
pub(crate) const KICK_TIMEOUT: &str = "moderation:ban";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Konto {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
    pub access_token: String,
    /// Ablauf des Access-Tokens (Unix-Sekunden)
    pub ablauf: i64,
    pub name: String,
    /// Erteilte Berechtigungen (nur Kick; leer = vor dem Chat verbunden)
    pub rechte: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Daten {
    pub titel: String,
    pub spiel: String,
    pub tags: Vec<String>,
    /// YouTube hatte beim letzten Setzen keinen Stream: beim nächsten Start nachholen
    pub youtube_offen: bool,
    /// Dasselbe, aber nur die Kategorie (steamkategorie.rs)
    pub youtube_offen_spiel: bool,
    /// Kick war beim letzten Setzen kein Ziel: nachholen, sobald dorthin gesendet wird
    pub kick_offen: bool,
    pub kick_offen_spiel: bool,
    pub youtube: Konto,
    pub kick: Konto,
}

/// Ablehnung einer Plattform, damit Aufrufer auf den Status reagieren können
#[derive(Debug)]
pub(crate) struct HttpFehler {
    pub(crate) status: u16,
    text: String,
}

impl std::fmt::Display for HttpFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for HttpFehler {}

pub struct StreamInfo {
    pub(crate) core: CoreRef,
    pub(crate) http: reqwest::Client,
    /// Adressen der Dienste (für Tests über Umgebungsvariablen änderbar)
    pub(crate) yt_api: String,
    google_token: String,
    pub(crate) kick_api: String,
    kick_id: String,
    /// Kick-Anmeldung: (state, code_verifier, redirect_uri)
    kick_pkce: Mutex<Option<(String, String, String)>>,
    /// YouTube-Anmeldung läuft: (user_code, verification_url) oder letzter Fehler
    yt_anmeldung: Mutex<Option<Value>>,
    /// Ergebnis des letzten Setzens aus dem OBS-Dock (geht mit „melden“ zurück)
    pub dock_ergebnis: Mutex<Option<Value>>,
    /// Was zuletzt wegen eines Steam-Spiels gesetzt wurde (steamkategorie.rs)
    pub(crate) steam_ergebnis: Mutex<Option<Value>>,
    /// Gerade in einer OBS-Szene mit fester Kategorie (steamkategorie.rs)
    pub(crate) szene: Mutex<Option<crate::steamkategorie::Szene>>,
}

pub(crate) fn jetzt() -> i64 {
    chrono::Utc::now().timestamp()
}

fn zufall(n: usize) -> String {
    let b: Vec<u8> = (0..n).map(|_| rand::random::<u8>()).collect();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

pub(crate) fn p(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Zahl, auch wenn sie als Text kommt (YouTube)
fn zahl(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

/// Tags aus Liste oder Komma-Text, ohne # und Doppelte.
pub fn tags_lesen(v: Option<&Value>) -> Vec<String> {
    let roh: Vec<String> = match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect(),
        Some(Value::String(s)) => s.split([',', ';', '\n']).map(String::from).collect(),
        _ => Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    for t in roh {
        let t = t.trim().trim_start_matches('#').trim().to_string();
        if !t.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            out.push(t);
        }
    }
    out.truncate(10);
    out
}

/// YouTube-Kategorie: Gaming (20) bei einem Spiel, sonst „Menschen & Blogs“ (22).
pub fn youtube_kategorie(spiel: &str) -> &'static str {
    let s = spiel.trim().to_lowercase();
    if s.is_empty()
        || [
            "just chatting",
            "talk shows & podcasts",
            "irl",
            "music",
            "art",
        ]
        .contains(&s.as_str())
    {
        "22"
    } else {
        "20"
    }
}

impl StreamInfo {
    /// Dem Chat (chat.rs) Bescheid geben, dass sich eine Anmeldung geändert hat
    fn konto_geaendert(&self) {
        self.core
            .bus
            .publish(sb_core::Event::new("Plattform", "Konto", sb_core::Args::new()).internal());
    }

    pub(crate) fn yt_verbunden(&self) -> bool {
        !self.daten().youtube.refresh_token.is_empty()
    }

    pub(crate) fn kick_verbunden(&self) -> bool {
        let k = self.daten().kick;
        !k.refresh_token.is_empty() || (!k.access_token.is_empty() && k.ablauf > jetzt())
    }

    /// Ist die Plattform ein eingeschaltetes Ziel des Multistreams?
    pub(crate) fn ist_ziel(&self, plattform: &str) -> bool {
        let c: crate::Einstellungen = self
            .core
            .store
            .setting(crate::SETTINGS_KEY)
            .unwrap_or_default();
        c.sendet_an(plattform)
    }

    pub(crate) fn kick_hat_recht(&self, recht: &str) -> bool {
        self.daten()
            .kick
            .rechte
            .split([' ', ','])
            .any(|r| r == recht)
    }

    pub fn daten(&self) -> Daten {
        self.core.store.setting(KEY).unwrap_or_default()
    }

    fn speichern(&self, d: &Daten) -> Result<()> {
        self.core.store.set_setting(KEY, d)
    }

    pub(crate) fn aendern<F: FnOnce(&mut Daten)>(&self, f: F) -> Result<Daten> {
        let mut d = self.daten();
        f(&mut d);
        self.speichern(&d)?;
        Ok(d)
    }

    pub(crate) async fn json(&self, r: reqwest::RequestBuilder, was: &str) -> Result<Value> {
        let r = r
            .send()
            .await
            .with_context(|| format!("{was}: keine Verbindung"))?;
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            let msg = v["error"]["message"]
                .as_str()
                .or_else(|| v["error_description"].as_str())
                // Kick nennt den Grund in „data“, in „message“ steht nur „Bad request“
                .or_else(|| v["data"].as_str().filter(|x| !x.trim().is_empty()))
                .or_else(|| v["message"].as_str())
                .or_else(|| v["error"].as_str())
                .map(String::from)
                .unwrap_or_else(|| text.chars().take(200).collect());
            return Err(HttpFehler {
                status: status.as_u16(),
                text: format!("{was}: {msg} (HTTP {})", status.as_u16()),
            }
            .into());
        }
        Ok(v)
    }

    // ---------- YouTube ----------

    async fn yt_anmelden(self: &Arc<Self>) -> Result<Value> {
        let k = self.daten().youtube;
        if k.client_id.is_empty() || k.client_secret.is_empty() {
            bail!("Bitte zuerst Client-ID und Client-Secret von Google eintragen");
        }
        let v = self
            .json(
                self.http
                    .post("https://oauth2.googleapis.com/device/code")
                    .form(&[("client_id", k.client_id.as_str()), ("scope", YT_SCOPE)]),
                "YouTube-Anmeldung",
            )
            .await?;
        let anzeige = json!({
            "code": v["user_code"],
            "url": v["verification_url"].as_str().or(v["verification_uri"].as_str()).unwrap_or("https://www.google.com/device"),
        });
        *self.yt_anmeldung.lock() = Some(anzeige.clone());
        let me = self.clone();
        let device = p(&v, "device_code");
        let intervall = v["interval"].as_u64().unwrap_or(5).max(5);
        let bis = jetzt() + v["expires_in"].as_i64().unwrap_or(1800);
        self.core.spawn_task(async move {
            let ergebnis = me.yt_warten(&device, intervall, bis).await;
            *me.yt_anmeldung.lock() = match ergebnis {
                Ok(()) => None,
                Err(e) => Some(json!({ "fehler": e.to_string() })),
            };
        });
        Ok(anzeige)
    }

    async fn yt_warten(&self, device: &str, mut intervall: u64, bis: i64) -> Result<()> {
        loop {
            tokio::time::sleep(Duration::from_secs(intervall)).await;
            if jetzt() > bis {
                bail!("Code abgelaufen, bitte neu anmelden");
            }
            let k = self.daten().youtube;
            let r = self
                .http
                .post(&self.google_token)
                .form(&[
                    ("client_id", k.client_id.as_str()),
                    ("client_secret", k.client_secret.as_str()),
                    ("device_code", device),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ])
                .send()
                .await?;
            let v: Value = r.json().await.unwrap_or(Value::Null);
            match v["error"].as_str() {
                Some("authorization_pending") => continue,
                Some("slow_down") => {
                    intervall += 5;
                    continue;
                }
                Some("access_denied") => bail!("Anmeldung abgelehnt"),
                Some(e) => bail!("YouTube: {}", v["error_description"].as_str().unwrap_or(e)),
                None => {}
            }
            let access = p(&v, "access_token");
            if access.is_empty() {
                bail!("YouTube: keine Antwort mit Token");
            }
            let refresh = p(&v, "refresh_token");
            let ablauf = jetzt() + v["expires_in"].as_i64().unwrap_or(3600) - 60;
            self.aendern(|d| {
                d.youtube.access_token = access.clone();
                if !refresh.is_empty() {
                    d.youtube.refresh_token = refresh.clone();
                }
                d.youtube.ablauf = ablauf;
            })?;
            let name = self
                .json(
                    self.http
                        .get(format!("{}/channels", self.yt_api))
                        .query(&[("part", "snippet"), ("mine", "true")])
                        .bearer_auth(&access),
                    "YouTube-Kanal",
                )
                .await
                .map(|v| p(&v["items"][0]["snippet"], "title"))
                .unwrap_or_default();
            self.aendern(|d| d.youtube.name = name.clone())?;
            tracing::info!("YouTube verbunden: {name}");
            self.konto_geaendert();
            return Ok(());
        }
    }

    pub(crate) async fn yt_token(&self) -> Result<String> {
        let k = self.daten().youtube;
        if k.refresh_token.is_empty() {
            bail!("YouTube ist nicht verbunden");
        }
        if !k.access_token.is_empty() && k.ablauf > jetzt() {
            return Ok(k.access_token);
        }
        let v = self
            .json(
                self.http.post(&self.google_token).form(&[
                    ("client_id", k.client_id.as_str()),
                    ("client_secret", k.client_secret.as_str()),
                    ("refresh_token", k.refresh_token.as_str()),
                    ("grant_type", "refresh_token"),
                ]),
                "YouTube-Token",
            )
            .await
            .map_err(|e| anyhow!("{e} – bitte YouTube neu verbinden"))?;
        let access = p(&v, "access_token");
        let ablauf = jetzt() + v["expires_in"].as_i64().unwrap_or(3600) - 60;
        self.aendern(|d| {
            d.youtube.access_token = access.clone();
            d.youtube.ablauf = ablauf;
        })?;
        Ok(access)
    }

    /// Laufende, sonst geplante Livestreams von YouTube (Video-IDs).
    async fn yt_streams(&self, token: &str) -> Result<Vec<String>> {
        for status in ["active", "upcoming"] {
            let v = self
                .json(
                    self.http
                        .get(format!("{}/liveBroadcasts", self.yt_api))
                        .query(&[
                            ("part", "id"),
                            ("broadcastStatus", status),
                            ("broadcastType", "all"),
                            ("maxResults", "5"),
                        ])
                        .bearer_auth(token),
                    "YouTube-Livestreams",
                )
                .await?;
            let ids: Vec<String> = v["items"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x["id"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if !ids.is_empty() {
                // geplant: nur den nächsten
                return Ok(if status == "active" {
                    ids
                } else {
                    ids.into_iter().take(1).collect()
                });
            }
        }
        Ok(Vec::new())
    }

    async fn yt_setzen(&self, d: &Daten) -> Result<String> {
        self.yt_schreiben(d, false).await
    }

    /// Nur die Kategorie, Titel und Tags bleiben wie bei YouTube.
    pub(crate) async fn yt_kategorie_setzen(&self, spiel: &str) -> Result<String> {
        let d = Daten {
            spiel: spiel.into(),
            ..Default::default()
        };
        self.yt_schreiben(&d, true).await
    }

    async fn yt_schreiben(&self, d: &Daten, nur_spiel: bool) -> Result<String> {
        let token = self.yt_token().await?;
        let ids = self.yt_streams(&token).await?;
        if ids.is_empty() {
            self.aendern(|x| {
                if nur_spiel {
                    x.youtube_offen_spiel = true;
                } else {
                    x.youtube_offen = true;
                }
            })?;
            return Ok("noch kein YouTube-Stream da, wird beim Start übernommen".into());
        }
        for id in &ids {
            let v = self
                .json(
                    self.http
                        .get(format!("{}/videos", self.yt_api))
                        .query(&[("part", "snippet"), ("id", id.as_str())])
                        .bearer_auth(&token),
                    "YouTube-Video",
                )
                .await?;
            let alt = &v["items"][0]["snippet"];
            let mut snippet = json!({
                "title": if d.titel.is_empty() { alt["title"].clone() } else { json!(d.titel.chars().take(100).collect::<String>()) },
                "description": alt["description"],
                "categoryId": if d.spiel.is_empty() { alt["categoryId"].clone() } else { json!(youtube_kategorie(&d.spiel)) },
                "tags": if nur_spiel { alt.get("tags").cloned().unwrap_or(json!([])) } else { json!(d.tags) },
            });
            if let Some(l) = alt.get("defaultLanguage") {
                snippet["defaultLanguage"] = l.clone();
            }
            self.json(
                self.http
                    .put(format!("{}/videos", self.yt_api))
                    .query(&[("part", "snippet")])
                    .bearer_auth(&token)
                    .json(&json!({ "id": id, "snippet": snippet })),
                "YouTube speichern",
            )
            .await?;
        }
        self.aendern(|x| {
            x.youtube_offen_spiel = false;
            if !nur_spiel {
                x.youtube_offen = false;
            }
        })?;
        Ok("ok".into())
    }

    // ---------- Kick ----------

    fn kick_url(&self, redirect: &str, moderation: bool) -> Result<String> {
        let k = self.daten().kick;
        if k.client_id.is_empty() || k.client_secret.is_empty() {
            bail!("Bitte zuerst Client-ID und Client-Secret der Kick-App eintragen");
        }
        if !(redirect.starts_with("http://") || redirect.starts_with("https://")) {
            bail!("Ungültige Weiterleitungs-Adresse");
        }
        let state = zufall(16);
        let verifier = zufall(48);
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(Sha256::digest(verifier.as_bytes()));
        *self.kick_pkce.lock() = Some((state.clone(), verifier, redirect.to_string()));
        let rechte = if moderation {
            format!("{KICK_SCOPES} {KICK_LOESCHEN} {KICK_TIMEOUT}")
        } else {
            KICK_SCOPES.to_string()
        };
        let url = reqwest::Url::parse_with_params(
            &format!("{}/oauth/authorize", self.kick_id),
            &[
                ("response_type", "code"),
                ("client_id", k.client_id.as_str()),
                ("redirect_uri", redirect),
                ("scope", rechte.as_str()),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
                ("state", state.as_str()),
            ],
        )?;
        Ok(url.to_string())
    }

    async fn kick_code(&self, code: &str, state: &str) -> Result<String> {
        let (s, verifier, redirect) = self
            .kick_pkce
            .lock()
            .clone()
            .ok_or_else(|| anyhow!("Keine Kick-Anmeldung offen, bitte neu starten"))?;
        if s != state {
            bail!("Die Antwort passt nicht zur Anmeldung (state), bitte neu anmelden");
        }
        let k = self.daten().kick;
        let v = self
            .json(
                self.http
                    .post(format!("{}/oauth/token", self.kick_id))
                    .form(&[
                        ("grant_type", "authorization_code"),
                        ("code", code),
                        ("client_id", k.client_id.as_str()),
                        ("client_secret", k.client_secret.as_str()),
                        ("redirect_uri", redirect.as_str()),
                        ("code_verifier", verifier.as_str()),
                    ]),
                "Kick-Anmeldung",
            )
            .await?;
        *self.kick_pkce.lock() = None;
        self.kick_tokens_speichern(&v)?;
        let token = self.daten().kick.access_token;
        let name = self
            .json(
                self.http
                    .get(format!("{}/v1/users", self.kick_api))
                    .bearer_auth(&token),
                "Kick-Benutzer",
            )
            .await
            .map(|v| p(&v["data"][0], "name"))
            .unwrap_or_default();
        self.aendern(|d| d.kick.name = name.clone())?;
        self.konto_geaendert();
        Ok(name)
    }

    fn kick_tokens_speichern(&self, v: &Value) -> Result<()> {
        let access = p(v, "access_token");
        if access.is_empty() {
            bail!("Kick: kein Token erhalten");
        }
        let refresh = p(v, "refresh_token");
        let laenge = v["expires_in"]
            .as_i64()
            .or_else(|| v["expires_in"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(3600);
        self.aendern(|d| {
            d.kick.access_token = access;
            if !refresh.is_empty() {
                d.kick.refresh_token = refresh;
            }
            d.kick.ablauf = jetzt() + laenge - 60;
            let rechte = p(v, "scope");
            if !rechte.is_empty() {
                d.kick.rechte = rechte;
            }
        })?;
        Ok(())
    }

    pub(crate) async fn kick_token(&self) -> Result<String> {
        let k = self.daten().kick;
        if k.refresh_token.is_empty() && k.access_token.is_empty() {
            bail!("Kick ist nicht verbunden");
        }
        if !k.access_token.is_empty() && k.ablauf > jetzt() {
            return Ok(k.access_token);
        }
        let v = self
            .json(
                self.http
                    .post(format!("{}/oauth/token", self.kick_id))
                    .form(&[
                        ("grant_type", "refresh_token"),
                        ("refresh_token", k.refresh_token.as_str()),
                        ("client_id", k.client_id.as_str()),
                        ("client_secret", k.client_secret.as_str()),
                    ]),
                "Kick-Token",
            )
            .await
            .map_err(|e| anyhow!("{e} – bitte Kick neu verbinden"))?;
        self.kick_tokens_speichern(&v)?;
        Ok(self.daten().kick.access_token)
    }

    async fn kick_setzen(&self, d: &Daten) -> Result<String> {
        let token = self.kick_token().await?;
        let mut body = json!({ "custom_tags": d.tags });
        if !d.titel.is_empty() {
            body["stream_title"] = json!(d.titel);
        }
        let mut hinweis = String::new();
        if !d.spiel.is_empty() {
            // Kategorie suchen; schlägt das fehl, Titel und Tags trotzdem setzen
            match self
                .json(
                    self.http
                        .get(format!("{}/v2/categories", self.kick_api))
                        .query(&[("name", d.spiel.as_str())])
                        .bearer_auth(&token),
                    "Kick-Kategorie",
                )
                .await
            {
                Ok(v) => {
                    let liste = v["data"].as_array().cloned().unwrap_or_default();
                    let treffer = liste
                        .iter()
                        .find(|c| {
                            c["name"]
                                .as_str()
                                .is_some_and(|n| n.eq_ignore_ascii_case(&d.spiel))
                        })
                        .or_else(|| liste.first());
                    match treffer.and_then(|c| c["id"].as_u64()) {
                        Some(id) => body["category_id"] = json!(id),
                        None => {
                            hinweis = format!(" (Kategorie „{}“ gibt es bei Kick nicht)", d.spiel)
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("{e}");
                    hinweis = format!(" (Kategorie nicht gesetzt: {e})");
                }
            }
        }
        let senden = |b: &Value| {
            self.json(
                self.http
                    .patch(format!("{}/v1/channels", self.kick_api))
                    .bearer_auth(&token)
                    .json(b),
                "Kick speichern",
            )
        };
        if let Err(e) = senden(&body).await {
            // Kick antwortet bei Tags, die es nicht mag, gern mit HTTP 500: dann ohne Tags,
            // und wenn das auch nicht geht, ohne Kategorie noch einmal
            let mut b = body.clone();
            let mut weg = Vec::new();
            let mut ok = false;
            for feld in ["custom_tags", "category_id"] {
                if b.get(feld).is_none() || (feld == "custom_tags" && d.tags.is_empty()) {
                    continue;
                }
                b.as_object_mut().map(|o| o.remove(feld));
                weg.push(if feld == "custom_tags" {
                    "Tags"
                } else {
                    "Kategorie"
                });
                if senden(&b).await.is_ok() {
                    ok = true;
                    break;
                }
            }
            if !ok {
                tracing::warn!("Kick: {e} – gesendet: {body}");
                return Err(e);
            }
            tracing::warn!("Kick: {e} – ohne {} gesetzt", weg.join(" und "));
            hinweis.push_str(&format!(
                " (ohne {}: Kick hat sie abgelehnt)",
                weg.join(" und ")
            ));
        }
        self.aendern(|x| {
            x.kick_offen = false;
            x.kick_offen_spiel = false;
        })?;
        Ok(format!("ok{hinweis}"))
    }

    /// Nur die Kategorie setzen, bei genauem Treffer. `None` = Kick kennt keinen der Namen.
    pub(crate) async fn kick_kategorie_setzen(&self, namen: &[String]) -> Result<Option<String>> {
        let token = self.kick_token().await?;
        for name in namen {
            let v = self
                .json(
                    self.http
                        .get(format!("{}/v2/categories", self.kick_api))
                        .query(&[("name", name.as_str())])
                        .bearer_auth(&token),
                    "Kick-Kategorie",
                )
                .await?;
            let treffer = v["data"].as_array().into_iter().flatten().find_map(|c| {
                let n = c["name"].as_str().filter(|n| gleich(n, name))?;
                Some((c["id"].as_u64()?, n.to_string()))
            });
            if let Some((id, n)) = treffer {
                self.json(
                    self.http
                        .patch(format!("{}/v1/channels", self.kick_api))
                        .bearer_auth(&token)
                        .json(&json!({ "category_id": id })),
                    "Kick speichern",
                )
                .await?;
                return Ok(Some(n));
            }
        }
        Ok(None)
    }

    // ---------- Zahlen fürs Zähler-Overlay ----------

    /// Zuschauer und Abonnenten bei YouTube: {live, zuschauer, abonnenten}
    async fn yt_zahlen(&self) -> Result<Value> {
        let token = self.yt_token().await?;
        let kanal = self
            .json(
                self.http
                    .get(format!("{}/channels", self.yt_api))
                    .query(&[("part", "statistics"), ("mine", "true")])
                    .bearer_auth(&token),
                "YouTube-Kanal",
            )
            .await?;
        let aktiv = self
            .json(
                self.http
                    .get(format!("{}/liveBroadcasts", self.yt_api))
                    .query(&[
                        ("part", "id,snippet"),
                        ("broadcastStatus", "active"),
                        ("broadcastType", "all"),
                    ])
                    .bearer_auth(&token),
                "YouTube-Livestreams",
            )
            .await?;
        let ids: Vec<&str> = aktiv["items"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x["id"].as_str()).collect())
            .unwrap_or_default();
        let mut zuschauer = 0;
        if !ids.is_empty() {
            let v = self
                .json(
                    self.http
                        .get(format!("{}/videos", self.yt_api))
                        .query(&[
                            ("part", "liveStreamingDetails"),
                            ("id", ids.join(",").as_str()),
                        ])
                        .bearer_auth(&token),
                    "YouTube-Zuschauer",
                )
                .await?;
            zuschauer = v["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| zahl(&x["liveStreamingDetails"]["concurrentViewers"]))
                .sum();
        }
        Ok(json!({
            "live": !ids.is_empty(),
            "zuschauer": zuschauer,
            "titel": aktiv["items"][0]["snippet"]["title"],
            "abonnenten": zahl(&kanal["items"][0]["statistics"]["subscriberCount"]),
        }))
    }

    /// Zuschauer und Subs bei Kick: {live, zuschauer, subs}
    async fn kick_zahlen(&self) -> Result<Value> {
        let token = self.kick_token().await?;
        let v = self
            .json(
                self.http
                    .get(format!("{}/v1/channels", self.kick_api))
                    .bearer_auth(&token),
                "Kick-Kanal",
            )
            .await?;
        let k = &v["data"][0];
        let live = k["stream"]["is_live"].as_bool().unwrap_or(false);
        Ok(json!({
            "live": live,
            "zuschauer": if live { zahl(&k["stream"]["viewer_count"]).unwrap_or(0) } else { 0 },
            "titel": k["stream_title"],
            "kategorie": k["category"]["name"],
            "subs": zahl(&k["active_subscribers_count"]),
        }))
    }

    // ---------- alles zusammen ----------

    /// Ohne Auswahl: Twitch immer, YouTube und Kick nur, wenn sie angemeldet und ein
    /// eingeschaltetes Ziel sind. Sonst wird es beim nächsten Start dorthin nachgeholt.
    pub async fn setzen(&self, plattformen: &[String]) -> Value {
        let d = self.daten();
        let alle = plattformen.is_empty();
        let will = |p: &str| {
            if alle {
                p == "twitch" || self.ist_ziel(p)
            } else {
                plattformen.iter().any(|x| x == p)
            }
        };
        let (youtube, kick) = (will("youtube"), will("kick"));
        if alle && !(youtube && kick) {
            let _ = self.aendern(|x| {
                x.youtube_offen |= !youtube;
                x.kick_offen |= !kick;
            });
        }
        let mut out = json!({});
        if will("twitch") {
            out["twitch"] = json!(match self
                .core
                .call_op(
                    "twitch.updateChannel",
                    json!({ "title": d.titel, "game": d.spiel, "tags": d.tags }),
                )
                .await
            {
                Ok(_) => "ok".to_string(),
                Err(e) => e.to_string(),
            });
        }
        if youtube && !d.youtube.refresh_token.is_empty() {
            out["youtube"] = json!(match self.yt_setzen(&d).await {
                Ok(t) => t,
                Err(e) => e.to_string(),
            });
        }
        if kick && (!d.kick.refresh_token.is_empty() || !d.kick.access_token.is_empty()) {
            out["kick"] = json!(match self.kick_setzen(&d).await {
                Ok(t) => t,
                Err(e) => e.to_string(),
            });
        }
        out
    }

    /// Nach dem Start des Multistreams: YouTube legt den Stream oft erst jetzt an.
    /// Kick war beim Setzen vielleicht noch kein Ziel.
    pub async fn nach_start(self: Arc<Self>) {
        self.kick_nachholen().await;
        for warten in [20u64, 60, 120] {
            tokio::time::sleep(Duration::from_secs(warten)).await;
            let d = self.daten();
            if !(d.youtube_offen || d.youtube_offen_spiel)
                || d.youtube.refresh_token.is_empty()
                || !self.ist_ziel("youtube")
            {
                return;
            }
            let r = if d.youtube_offen {
                self.yt_setzen(&d).await
            } else {
                self.yt_kategorie_setzen(&d.spiel).await
            };
            match r {
                Ok(t) if t == "ok" => {
                    tracing::info!("YouTube: Titel/Tags nach dem Start übernommen");
                    return;
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("YouTube: {e}"),
            }
        }
    }

    async fn kick_nachholen(&self) {
        let d = self.daten();
        if !(d.kick_offen || d.kick_offen_spiel) || !self.kick_verbunden() || !self.ist_ziel("kick")
        {
            return;
        }
        let r = if d.kick_offen {
            self.kick_setzen(&d).await.map(|_| ())
        } else {
            self.kick_kategorie_setzen(std::slice::from_ref(&d.spiel))
                .await
                .and_then(|_| self.aendern(|x| x.kick_offen_spiel = false).map(|_| ()))
        };
        match r {
            Ok(()) => tracing::info!("Kick: Titel/Tags nach dem Start übernommen"),
            Err(e) => tracing::warn!("Kick: {e}"),
        }
    }

    fn uebersicht(&self) -> Value {
        let d = self.daten();
        let konto = |k: &Konto| {
            json!({
                "clientGesetzt": !k.client_id.is_empty() && !k.client_secret.is_empty(),
                "clientId": k.client_id,
                "verbunden": !k.refresh_token.is_empty() || (!k.access_token.is_empty() && k.ablauf > jetzt()),
                "name": k.name,
            })
        };
        let mut yt = konto(&d.youtube);
        yt["anmeldung"] = self.yt_anmeldung.lock().clone().unwrap_or(Value::Null);
        yt["offen"] = json!(d.youtube_offen);
        yt["ziel"] = json!(self.ist_ziel("youtube"));
        let mut kick = konto(&d.kick);
        kick["ziel"] = json!(self.ist_ziel("kick"));
        json!({
            "titel": d.titel,
            "spiel": d.spiel,
            "tags": d.tags,
            "youtube": yt,
            "kick": kick,
            "steam": self.steam_json(),
        })
    }
}

fn leer(core: &CoreRef) -> Arc<StreamInfo> {
    let adresse = |k: &str, std: &str| std::env::var(k).unwrap_or_else(|_| std.to_string());
    Arc::new(StreamInfo {
        core: core.clone(),
        yt_api: adresse("STREAMBOT_YOUTUBE_API", YT_API),
        google_token: adresse("STREAMBOT_GOOGLE_TOKEN", GOOGLE_TOKEN),
        kick_api: adresse("STREAMBOT_KICK_API", KICK_API),
        kick_id: adresse("STREAMBOT_KICK_ID", KICK_ID),
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .expect("http"),
        kick_pkce: Mutex::new(None),
        yt_anmeldung: Mutex::new(None),
        dock_ergebnis: Mutex::new(None),
        steam_ergebnis: Mutex::new(None),
        szene: Mutex::new(None),
    })
}

pub fn start(core: &CoreRef) -> Arc<StreamInfo> {
    let s = leer(core);

    // Titel/Spiel/Tags aus dem OBS-Dock (Vendor-Event „streaminfo“ des Plugins)
    let me = s.clone();
    let mut rx = core.bus.subscribe();
    core.spawn_task(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            if ev.source != "Obs"
                || ev.kind != "Event"
                || ev.args.get("vendorName").and_then(|v| v.as_str()) != Some("streambot")
            {
                continue;
            }
            let d = ev.args.get("eventData").cloned().unwrap_or_default();
            if d["art"].as_str() != Some("streaminfo") {
                continue;
            }
            let titel: String = p(&d, "titel").chars().take(140).collect();
            let (spiel, tags) = (p(&d, "spiel"), tags_lesen(d.get("tags")));
            tracing::info!("Streaminfo aus OBS: {titel} / {spiel}");
            let _ = me.aendern(|x| {
                x.titel = titel;
                x.spiel = spiel;
                x.tags = tags;
            });
            *me.dock_ergebnis.lock() = Some(json!({ "laeuft": true }));
            let ergebnis = me.setzen(&[]).await;
            *me.dock_ergebnis.lock() = Some(ergebnis);
        }
    });

    let me = s.clone();
    core.register_op(
        "streaminfo.get",
        "Titel, Spiel, Tags und Verbindungen zu YouTube/Kick.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.uebersicht()) }
        },
    );
    let me = s.clone();
    core.register_op(
        "streaminfo.setzen",
        "Titel/Spiel/Tags speichern und auf Twitch, YouTube und Kick setzen. {titel, spiel, tags, plattformen?: [twitch|youtube|kick] (leer = Twitch und die eingeschalteten Ziele)}",
        move |_, v| {
            let me = me.clone();
            async move {
                let titel = p(&v, "titel");
                if titel.chars().count() > 140 {
                    bail!("Der Titel ist zu lang (höchstens 140 Zeichen, YouTube nimmt 100)");
                }
                let (spiel, tags) = (p(&v, "spiel"), tags_lesen(v.get("tags")));
                me.aendern(|d| {
                    d.titel = titel;
                    d.spiel = spiel;
                    d.tags = tags;
                })?;
                let plattformen: Vec<String> = v["plattformen"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                Ok(me.setzen(&plattformen).await)
            }
        },
    );
    let me = s.clone();
    core.register_op(
        "streaminfo.zahlen",
        "Zuschauer und Abonnenten von YouTube oder Kick. {plattform}",
        move |_, v| {
            let me = me.clone();
            async move {
                match p(&v, "plattform").as_str() {
                    "youtube" => me.yt_zahlen().await,
                    "kick" => me.kick_zahlen().await,
                    x => bail!("Unbekannte Plattform „{x}“"),
                }
            }
        },
    );
    let me = s.clone();
    core.register_op(
        "streaminfo.zugang",
        "Client-ID/Secret für YouTube oder Kick speichern. {plattform, clientId, clientSecret? (leer = behalten)}",
        move |_, v| {
            let me = me.clone();
            async move {
                let (pl, id, secret) = (p(&v, "plattform"), p(&v, "clientId"), p(&v, "clientSecret"));
                me.aendern(|d| {
                    let k = match pl.as_str() {
                        "youtube" => &mut d.youtube,
                        _ => &mut d.kick,
                    };
                    if k.client_id != id {
                        // anderer Client: alte Anmeldung gilt nicht mehr
                        *k = Konto::default();
                    }
                    k.client_id = id;
                    if !secret.is_empty() {
                        k.client_secret = secret;
                    }
                })?;
                Ok(me.uebersicht())
            }
        },
    );
    let me = s.clone();
    core.register_op(
        "streaminfo.youtubeAnmelden",
        "YouTube verbinden: liefert Code und Adresse (google.com/device).",
        move |_, _| {
            let me = me.clone();
            async move { me.yt_anmelden().await }
        },
    );
    let me = s.clone();
    core.register_op(
        "streaminfo.kickAnmelden",
        "Kick verbinden: liefert die Anmelde-Adresse. {redirect, moderation? (Nachrichten löschen und Timeouts)}",
        move |_, v| {
            let me = me.clone();
            async move {
                let url = me.kick_url(&p(&v, "redirect"), v["moderation"] == true)?;
                Ok(json!({ "url": url }))
            }
        },
    );
    let me = s.clone();
    core.register_op(
        "streaminfo.kickCode",
        "Kick-Anmeldung abschließen. {code, state} oder {url} (Adresse nach der Weiterleitung)",
        move |_, v| {
            let me = me.clone();
            async move {
                let (mut code, mut state) = (p(&v, "code"), p(&v, "state"));
                let url = p(&v, "url");
                if !url.is_empty() {
                    let u =
                        reqwest::Url::parse(&url).map_err(|_| anyhow!("Das ist keine Adresse"))?;
                    for (k, w) in u.query_pairs() {
                        match k.as_ref() {
                            "code" => code = w.to_string(),
                            "state" => state = w.to_string(),
                            _ => {}
                        }
                    }
                }
                if code.is_empty() {
                    bail!("In der Adresse steht kein Code");
                }
                Ok(json!({ "name": me.kick_code(&code, &state).await? }))
            }
        },
    );
    let me = s.clone();
    core.register_op(
        "streaminfo.abmelden",
        "YouTube oder Kick trennen. {plattform}",
        move |_, v| {
            let me = me.clone();
            async move {
                let pl = p(&v, "plattform");
                me.aendern(|d| {
                    let k = if pl == "youtube" {
                        &mut d.youtube
                    } else {
                        &mut d.kick
                    };
                    k.access_token.clear();
                    k.refresh_token.clear();
                    k.ablauf = 0;
                    k.name.clear();
                    k.rechte.clear();
                })?;
                me.konto_geaendert();
                Ok(me.uebersicht())
            }
        },
    );
    crate::steamkategorie::start(core, &s);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_und_kategorie() {
        assert_eq!(
            tags_lesen(Some(&json!("#Deutsch, gaming, Gaming,  ,Chill"))),
            vec!["Deutsch", "gaming", "Chill"]
        );
        assert_eq!(tags_lesen(Some(&json!(["a", "b"]))), vec!["a", "b"]);
        assert_eq!(youtube_kategorie("Minecraft"), "20");
        assert_eq!(youtube_kategorie("Just Chatting"), "22");
        assert_eq!(youtube_kategorie(""), "22");
    }

    /// Nachbau von YouTube und Kick: merkt sich jede Anfrage als „METHODE /pfad“
    async fn plattformen_nachbau() -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let anfragen = Arc::new(Mutex::new(Vec::new()));
        let a = anfragen.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut b = vec![0u8; 16384];
                let n = s.read(&mut b).await.unwrap_or(0);
                let kopf = String::from_utf8_lossy(&b[..n]).to_string();
                let zeile = kopf.split(['?', '\r']).next().unwrap_or("");
                a.lock().push(zeile.replace(" HTTP/1.1", ""));
                let r = r#"{"items":[],"data":[{"user_id":7}]}"#;
                let _ = s
                    .write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{r}",
                            r.len()
                        )
                        .as_bytes(),
                    )
                    .await;
            }
        });
        (url, anfragen)
    }

    #[tokio::test]
    async fn nur_eingeschaltete_ziele() {
        use sb_core::{Config, Core, Store};
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        core.register_op("twitch.updateChannel", "", |_, _| async { Ok(Value::Null) });
        let (url, anfragen) = plattformen_nachbau().await;
        let mut s = Arc::into_inner(leer(&core)).unwrap();
        s.yt_api = url.clone();
        s.kick_api = url;
        let konto = || Konto {
            access_token: "a".into(),
            refresh_token: "r".into(),
            ablauf: jetzt() + 3600,
            ..Default::default()
        };
        s.aendern(|d| {
            d.titel = "Titel".into();
            d.youtube = konto();
            d.kick = konto();
        })
        .unwrap();
        let ziele = |yt: bool, kick: bool| {
            let c: crate::Einstellungen = serde_json::from_value(json!({ "an": true, "ziele": [
                { "plattform": "twitch", "url": "rtmp://t", "an": true },
                { "plattform": "youtube", "url": "rtmp://y", "an": yt },
                { "plattform": "kick", "url": "rtmp://k", "an": kick },
            ]}))
            .unwrap();
            core.store.set_setting(crate::SETTINGS_KEY, &c).unwrap();
        };
        let holen = || std::mem::take(&mut *anfragen.lock());

        // aus: keine Anfrage und keine Meldung, aber fürs Nachholen gemerkt
        ziele(false, false);
        assert_eq!(s.setzen(&[]).await, json!({ "twitch": "ok" }));
        assert!(holen().is_empty());
        assert!(s.daten().youtube_offen && s.daten().kick_offen);
        s.kick_nachholen().await;
        assert!(holen().is_empty());

        // Kick eingeschaltet: beim Start nachgeholt, YouTube bleibt in Ruhe
        ziele(false, true);
        s.kick_nachholen().await;
        assert_eq!(holen(), ["PATCH /v1/channels"]);
        assert!(!s.daten().kick_offen);

        // beide an
        ziele(true, true);
        let r = s.setzen(&[]).await;
        assert!(r["youtube"].is_string() && r["kick"] == "ok");
        assert!(holen().contains(&"GET /liveBroadcasts".to_string()));

        // im Tab von Hand angehakt: geht auch ohne Ziel
        ziele(false, false);
        s.setzen(&["youtube".into()]).await;
        assert!(holen().contains(&"GET /liveBroadcasts".to_string()));
    }

    #[tokio::test]
    async fn chat_moderieren() {
        use sb_core::{Config, Core, Store};
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        let (url, anfragen) = plattformen_nachbau().await;
        let mut s = Arc::into_inner(leer(&core)).unwrap();
        s.yt_api = url.clone();
        s.kick_api = url;
        let konto = |rechte: &str| Konto {
            access_token: "a".into(),
            refresh_token: "r".into(),
            ablauf: jetzt() + 3600,
            rechte: rechte.into(),
            ..Default::default()
        };
        s.aendern(|d| {
            d.youtube = konto("");
            d.kick = konto(KICK_SCOPES);
        })
        .unwrap();
        let s = Arc::new(s);
        crate::chat::start(&core, s.clone());
        let weg = json!({ "msgId": "a/b" });
        let raus = json!({ "userId": "12", "duration": 90 });
        let hat = |x: &str| anfragen.lock().iter().any(|a| a == x);

        core.call_op("youtube.deleteMessage", weg.clone())
            .await
            .unwrap();
        assert!(hat("DELETE /liveChat/messages"));
        // ohne laufenden Stream gibt es keinen Chat, aus dem man jemanden ausschließen kann
        assert!(core.call_op("youtube.timeout", raus.clone()).await.is_err());

        // Kick erst mit den Rechten zur Moderation
        assert!(
            core.call_op("kick.deleteMessage", weg.clone())
                .await
                .is_err()
        );
        assert!(core.call_op("kick.timeout", raus.clone()).await.is_err());
        s.aendern(|d| d.kick = konto(&format!("{KICK_LOESCHEN} {KICK_TIMEOUT}")))
            .unwrap();
        core.call_op("kick.deleteMessage", weg).await.unwrap();
        core.call_op("kick.timeout", raus).await.unwrap();
        assert!(hat("DELETE /v1/chat/a%2Fb"));
        assert!(hat("POST /v1/moderation/bans"));
    }

    #[test]
    fn ziel_erkennen() {
        let c = |v: Value| serde_json::from_value::<crate::Einstellungen>(v).unwrap();
        // nichts eingerichtet: Multistream aus = wie bisher, an = kein Ziel
        assert!(c(json!({ "an": false })).sendet_an("youtube"));
        assert!(!c(json!({ "an": true })).sendet_an("youtube"));
        // abgeschaltetes Ziel zählt auch bei ausgeschaltetem Multistream
        let aus = json!([{ "plattform": "youtube", "url": "rtmp://y", "an": false }]);
        assert!(!c(json!({ "an": false, "ziele": aus })).sendet_an("youtube"));
        let eigen = json!([{ "plattform": "eigen", "url": "rtmp://a.rtmp.youtube.com/live2" }]);
        assert!(c(json!({ "an": true, "ziele": eigen })).sendet_an("youtube"));
    }
}
