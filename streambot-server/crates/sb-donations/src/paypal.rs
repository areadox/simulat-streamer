//! PayPal: Spenden direkt auf das Geschäftskonto des Streamers, ohne Dienst dazwischen.
//!
//! PayPal meldet Spenden nur an eine Adresse im Internet, und die Umsatzliste hinkt bis zu drei
//! Stunden hinterher. Deshalb legt der Server jede Spende selbst als Bestellung an (Orders v2),
//! gibt dem Zuschauer den Bezahl-Link von PayPal und fragt nach, bis sie bestätigt ist. Dann zieht er
//! den Betrag ein und löst `PayPal.Donation` aus. Das geht alles von hier nach draußen.
//!
//! Den Link gibt es im Chat (`!spende 5 Weiter so`) und auf der Spendenseite `/spende/<schlüssel>`
//! des Webhook-Ports (`sb-api/src/spendenseite.rs`). Läuft der Server nicht, wird nichts eingezogen:
//! Eine bestätigte, aber nicht abgeholte Bestellung verfällt bei PayPal.

use crate::{amount_of, common, format_amount, new_key};
use anyhow::{Result, anyhow, bail};
use parking_lot::Mutex;
use sb_core::gemeinsam::Was;
use sb_core::util::p;
use sb_core::{Args, CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

const SETTINGS_KEY: &str = "paypal";
const OFFEN_KEY: &str = "paypalOffen";
const LIVE: &str = "https://api-m.paypal.com";
const SANDBOX: &str = "https://api-m.sandbox.paypal.com";
/// Währungen mit zwei Nachkommastellen, die PayPal annimmt
const WAEHRUNGEN: &[&str] = &[
    "EUR", "USD", "GBP", "CHF", "CAD", "AUD", "SEK", "NOK", "DKK", "PLN", "CZK",
];
const MAX_CENT: i64 = 1_000_000;
/// Offene Bestellungen verfallen bei PayPal nach etwa drei Stunden
const GUELTIG: i64 = 4 * 3600;
/// Von PayPal zurückgehaltene Zahlungen so lange weiter beobachten
const HAENGT_MAX: i64 = 14 * 24 * 3600;
const MAX_OFFEN: usize = 200;
/// Neue Links pro Minute, getrennt für Chat und Seite
const PRO_MINUTE: usize = 20;
const CHAT_ABSTAND: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Einst {
    pub enabled: bool,
    pub client_id: String,
    pub secret: String,
    /// PayPals Testumgebung mit eigenen Zugangsdaten und Spielgeld
    pub sandbox: bool,
    pub waehrung: String,
    /// kleinster Betrag
    pub minimum: f64,
    pub chat: bool,
    pub befehl: String,
    /// Spendenseite auf dem Webhook-Port
    pub seite: bool,
    pub schluessel: String,
}

impl Default for Einst {
    fn default() -> Self {
        Einst {
            enabled: false,
            client_id: String::new(),
            secret: String::new(),
            sandbox: false,
            waehrung: "EUR".into(),
            minimum: 1.0,
            chat: true,
            befehl: "!spende".into(),
            seite: false,
            schluessel: String::new(),
        }
    }
}

impl Einst {
    fn bereit(&self) -> bool {
        self.enabled && !self.client_id.is_empty() && !self.secret.is_empty()
    }
}

/// Eine angelegte Bestellung, deren Ausgang noch offen ist
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Bestellung {
    id: String,
    user: String,
    message: String,
    /// `twitch`, `youtube`, `kick` oder `seite`
    woher: String,
    sandbox: bool,
    erstellt: i64,
    /// bezahlt, aber PayPal hält das Geld noch zurück
    haengt: bool,
}

/// Wie eine Bestellung gerade steht
#[derive(Debug, PartialEq)]
enum Stand {
    Offen,
    Bestaetigt,
    /// Betrag, Währung, Kennung der Zahlung
    Bezahlt(f64, String, String),
    Haengt(String),
    Vorbei,
}

fn stand(v: &Value) -> Stand {
    let zahlungen = v
        .pointer("/purchase_units/0/payments/captures")
        .and_then(Value::as_array);
    if let Some(l) = zahlungen.filter(|l| !l.is_empty()) {
        let mit = |s: &[&str]| l.iter().find(|c| s.contains(&p(c, "status").as_str()));
        if let Some(c) = mit(&["COMPLETED"]) {
            return Stand::Bezahlt(
                amount_of(&c["amount"]["value"]),
                p(&c["amount"], "currency_code"),
                p(c, "id"),
            );
        }
        return match mit(&["PENDING"]) {
            Some(c) => Stand::Haengt(p(&c["status_details"], "reason")),
            None => Stand::Vorbei,
        };
    }
    match p(v, "status").as_str() {
        "APPROVED" => Stand::Bestaetigt,
        // bezahlt ohne Zahlung darin gibt es nicht; nicht als Spende melden
        "VOIDED" | "COMPLETED" => Stand::Vorbei,
        _ => Stand::Offen,
    }
}

#[derive(Default)]
struct Verbindung {
    ok: bool,
    info: String,
    /// letzte Spende oder letzter Fehler: {zeit, ok, info}
    zuletzt: Option<Value>,
}

pub struct Paypal {
    core: CoreRef,
    http: reqwest::Client,
    /// andere Adresse für Tests (STREAMBOT_PAYPAL_URL)
    basis: Option<String>,
    offen: Mutex<Vec<Bestellung>>,
    /// Zugangsschlüssel von PayPal: für welche Zugangsdaten, Schlüssel, gültig bis
    token: Mutex<Option<(String, String, Instant)>>,
    verbindung: Mutex<Verbindung>,
    zuletzt: Mutex<HashMap<String, Instant>>,
    angelegt: Mutex<HashMap<bool, Vec<Instant>>>,
    wecken: Notify,
    /// Läuft gerade eine Abfrage? Verhindert, dass zwei dieselbe Spende melden.
    abfrage: tokio::sync::Mutex<()>,
    melden: Box<dyn Fn() + Send + Sync>,
}

/// „5“, „5,50“, „5€“, „€5.50“ → Cent. Mehr als zwei Nachkommastellen („1.000“) sind mehrdeutig.
fn cent(s: &str) -> Option<i64> {
    let s = s.trim().to_lowercase();
    let s = s.trim_matches(['€', '$', '£', ' ']);
    let s = s
        .strip_suffix("euro")
        .or_else(|| s.strip_suffix("eur"))
        .unwrap_or(s)
        .trim();
    let (ganz, rest) = s.split_once([',', '.']).unwrap_or((s, ""));
    let ziffern = |t: &str| t.bytes().all(|c| c.is_ascii_digit());
    if ganz.is_empty() || ganz.len() > 7 || rest.len() > 2 || !ziffern(ganz) || !ziffern(rest) {
        return None;
    }
    let klein: i64 = format!("{rest:0<2}").parse().ok()?;
    Some(ganz.parse::<i64>().ok()? * 100 + klein)
}

/// Eine Zeile ohne Steuerzeichen, höchstens `n` Zeichen
fn sauber(s: &str, n: usize) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.chars().take(n).collect::<String>().trim().to_string()
}

fn jetzt() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Paypal {
    pub fn neu(
        core: &CoreRef,
        basis: Option<String>,
        melden: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Paypal {
            core: core.clone(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("http"),
            basis,
            offen: Mutex::new(core.store.setting(OFFEN_KEY).unwrap_or_default()),
            token: Mutex::default(),
            verbindung: Mutex::default(),
            zuletzt: Mutex::default(),
            angelegt: Mutex::default(),
            wecken: Notify::new(),
            abfrage: tokio::sync::Mutex::default(),
            melden: Box::new(melden),
        })
    }

    pub fn einst(&self) -> Einst {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    /// Für die Weboberfläche, ohne Secret
    pub fn status(&self) -> Value {
        let e = self.einst();
        let v = self.verbindung.lock();
        json!({
            "enabled": e.enabled,
            "hasToken": !e.client_id.is_empty() && !e.secret.is_empty(),
            "connected": v.ok,
            "info": v.info,
            "zuletzt": v.zuletzt,
            "offen": self.offen.lock().iter().filter(|b| !b.haengt).count(),
            "haengt": self.offen.lock().iter().filter(|b| b.haengt).count(),
            "clientId": e.client_id,
            "sandbox": e.sandbox,
            "waehrung": e.waehrung,
            "minimum": e.minimum,
            "chat": e.chat,
            "befehl": e.befehl,
            "seite": e.seite,
            "pfad": (!e.schluessel.is_empty()).then(|| format!("/spende/{}", e.schluessel)),
        })
    }

    fn verbunden(&self, ok: bool, info: &str) {
        {
            let mut v = self.verbindung.lock();
            v.ok = ok;
            v.info = info.into();
        }
        (self.melden)();
    }

    fn vermerken(&self, ok: bool, info: String) {
        self.verbindung.lock().zuletzt =
            Some(json!({ "zeit": chrono::Utc::now().to_rfc3339(), "ok": ok, "info": info }));
        (self.melden)();
    }

    /// Nur die mitgeschickten Felder ändern
    pub fn einstellen(self: &Arc<Self>, v: &Value) -> Result<()> {
        let mut e = self.einst();
        let text = |k: &str| v[k].as_str().map(|s| s.trim().to_string());
        let ja = |k: &str, feld: &mut bool| {
            if let Some(x) = v[k].as_bool() {
                *feld = x;
            }
        };
        ja("enabled", &mut e.enabled);
        ja("sandbox", &mut e.sandbox);
        ja("chat", &mut e.chat);
        ja("seite", &mut e.seite);
        if let Some(t) = text("clientId") {
            e.client_id = t;
        }
        if let Some(t) = text("secret").filter(|t| !t.is_empty()) {
            e.secret = t;
        }
        if let Some(t) = text("waehrung") {
            if !WAEHRUNGEN.contains(&t.as_str()) {
                bail!("Diese Währung geht nicht");
            }
            e.waehrung = t;
        }
        if let Some(m) = v["minimum"].as_f64() {
            if !(0.01..=MAX_CENT as f64 / 100.0).contains(&m) {
                bail!("Der kleinste Betrag muss zwischen 0,01 und 10000 liegen");
            }
            e.minimum = (m * 100.0).round() / 100.0;
        }
        if let Some(b) = text("befehl") {
            let b = b.split_whitespace().next().unwrap_or("").to_string();
            let b = b.trim_start_matches('!');
            e.befehl = if b.is_empty() {
                String::new()
            } else {
                format!("!{b}")
            };
        }
        if e.chat && e.befehl.is_empty() {
            bail!("Der Chatbefehl fehlt");
        }
        if e.schluessel.is_empty() || v["newKey"] == true {
            e.schluessel = new_key();
        }
        self.core.store.set_setting(SETTINGS_KEY, &e)?;
        *self.token.lock() = None;
        self.pruefen();
        self.wecken.notify_one();
        Ok(())
    }

    /// Im Hintergrund nachsehen, ob PayPal die Zugangsdaten annimmt
    fn pruefen(self: &Arc<Self>) {
        let e = self.einst();
        if !e.bereit() {
            return self.verbunden(
                false,
                if e.enabled {
                    "Zugangsdaten fehlen"
                } else {
                    "ausgeschaltet"
                },
            );
        }
        self.verbunden(false, "verbinde …");
        let me = self.clone();
        self.core.spawn_task(async move {
            for warten in [0, 30, 120, 600] {
                tokio::time::sleep(Duration::from_secs(warten)).await;
                // inzwischen geändert: Dann prüft schon ein anderer Aufruf
                let n = me.einst();
                if (n.enabled, &n.client_id, &n.secret, n.sandbox)
                    != (e.enabled, &e.client_id, &e.secret, e.sandbox)
                {
                    return;
                }
                // `zugang` meldet das Ergebnis selbst
                if me.zugang(&e, e.sandbox).await.is_ok() {
                    return;
                }
            }
        });
    }

    fn url(&self, sandbox: bool) -> &str {
        match &self.basis {
            Some(b) => b,
            None if sandbox => SANDBOX,
            None => LIVE,
        }
    }

    async fn zugang(&self, e: &Einst, sandbox: bool) -> Result<String> {
        let fuer = format!("{sandbox}:{}:{}", e.client_id, e.secret);
        if let Some((f, t, bis)) = &*self.token.lock()
            && *f == fuer
            && Instant::now() < *bis
        {
            return Ok(t.clone());
        }
        let r = self
            .http
            .post(format!("{}/v1/oauth2/token", self.url(sandbox)))
            .basic_auth(&e.client_id, Some(&e.secret))
            .form(&[("grant_type", "client_credentials")])
            .send()
            .await;
        let r = match r {
            Ok(r) => r,
            Err(f) => {
                self.verbunden(false, "PayPal ist gerade nicht erreichbar");
                return Err(f.without_url().into());
            }
        };
        let status = r.status().as_u16();
        let v: Value = r.json().await.unwrap_or_default();
        let t = p(&v, "access_token");
        if t.is_empty() {
            let grund = if status == 401 {
                "PayPal lehnt Client-ID oder Secret ab. Gehören beide zur gleichen App, und stimmt der Testmodus?"
            } else {
                "PayPal ist gerade nicht erreichbar"
            };
            self.verbunden(false, grund);
            bail!("PayPal: Anmeldung nicht möglich (HTTP {status})");
        }
        let sek = v["expires_in"].as_u64().unwrap_or(600);
        let bis = Instant::now() + Duration::from_secs(sek.saturating_sub(120).max(30));
        *self.token.lock() = Some((fuer, t.clone(), bis));
        if !self.verbindung.lock().ok {
            self.verbunden(true, "verbunden, wartet auf Spenden");
        }
        Ok(t)
    }

    /// Anfrage an PayPal: HTTP-Status und Antwort
    async fn anfrage(
        &self,
        sandbox: bool,
        pfad: &str,
        senden: Option<(&str, Value)>,
    ) -> Result<(u16, Value)> {
        let t = self.zugang(&self.einst(), sandbox).await?;
        let url = format!("{}{pfad}", self.url(sandbox));
        let r = match senden {
            // gleiche Kennung = PayPal führt eine wiederholte Anfrage nur einmal aus
            Some((kennung, body)) => self
                .http
                .post(url)
                .header("PayPal-Request-Id", kennung)
                .header("Prefer", "return=representation")
                .json(&body),
            None => self.http.get(url),
        };
        let r = r
            .bearer_auth(t)
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        let status = r.status().as_u16();
        if status == 401 {
            *self.token.lock() = None;
        }
        Ok((status, r.json().await.unwrap_or_default()))
    }

    // ---------- Spende anlegen ----------
    /// Bezahl-Link für eine Spende. Fehler darin sind Texte für Zuschauer.
    pub async fn link(&self, user: &str, betrag: i64, text: &str, woher: &str) -> Result<String> {
        const GEHT_NICHT: &str = "Der Spendenlink klappt gerade nicht, versuch es später nochmal.";
        let e = self.einst();
        if !e.bereit() {
            bail!("Spenden über PayPal sind gerade ausgeschaltet.");
        }
        let min = (e.minimum * 100.0).round() as i64;
        if betrag < min {
            bail!(
                "Der kleinste Betrag ist {}.",
                format_amount(e.minimum, &e.waehrung)
            );
        }
        if betrag > MAX_CENT {
            bail!("So viel geht auf einmal nicht.");
        }
        let voll = {
            let mut a = self.angelegt.lock();
            let l = a.entry(woher == "seite").or_default();
            l.retain(|t| t.elapsed() < Duration::from_secs(60));
            let voll = l.len() >= PRO_MINUTE;
            if !voll {
                l.push(Instant::now());
            }
            voll
        };
        if voll || self.offen.lock().len() >= MAX_OFFEN {
            bail!("Gerade spenden sehr viele, versuch es gleich nochmal.");
        }

        let kanal = self
            .core
            .status()
            .get("twitch")
            .map(|t| t["broadcaster"].clone())
            .unwrap_or_default();
        let login = p(&kanal, "login");
        // Wohin PayPal den Zuschauer danach schickt
        let zurueck = match sb_core::netz::oeffentliche_adresse() {
            Some(a) if e.seite => format!("{a}/spende/{}", e.schluessel),
            _ if !login.is_empty() => format!("https://www.twitch.tv/{login}"),
            _ => "https://www.paypal.com/".into(),
        };
        let danke = if zurueck.contains("/spende/") {
            format!("{zurueck}/danke")
        } else {
            zurueck.clone()
        };
        let mut ablauf = json!({
            "shipping_preference": "NO_SHIPPING",
            "user_action": "PAY_NOW",
            // keine Zahlungen, die erst nach Tagen ankommen
            "payment_method_preference": "IMMEDIATE_PAYMENT_REQUIRED",
            "return_url": danke,
            "cancel_url": zurueck,
        });
        let name = sauber(&p(&kanal, "name"), 100);
        if !name.is_empty() {
            ablauf["brand_name"] = json!(name);
        }
        let wert = format!("{}.{:02}", betrag / 100, betrag % 100);
        let body = json!({
            "intent": "CAPTURE",
            "purchase_units": [{
                "amount": { "currency_code": e.waehrung, "value": wert },
                "description": "Spende",
            }],
            "payment_source": { "paypal": { "experience_context": ablauf } },
        });
        let r = self
            .anfrage(e.sandbox, "/v2/checkout/orders", Some((&new_key(), body)))
            .await;
        let (status, v) = match r {
            Ok(x) => x,
            Err(f) => {
                tracing::warn!("PayPal: {f:#}");
                bail!(GEHT_NICHT);
            }
        };
        let id = p(&v, "id");
        let url = v["links"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|l| ["payer-action", "approve"].contains(&p(l, "rel").as_str()))
            .map(|l| p(l, "href"))
            .filter(|u| {
                u.starts_with("https://www.paypal.com/")
                    || u.starts_with("https://www.sandbox.paypal.com/")
            });
        let (Some(url), false) = (url, id.is_empty()) else {
            let grund = grund(&v);
            tracing::warn!("PayPal legt keine Spende an (HTTP {status}): {grund}");
            self.vermerken(false, format!("PayPal legt keine Spende an: {grund}"));
            bail!(GEHT_NICHT);
        };
        self.offen.lock().push(Bestellung {
            id,
            user: sauber(user, 50),
            message: sauber(text, 250),
            woher: woher.into(),
            sandbox: e.sandbox,
            erstellt: jetzt(),
            haengt: false,
        });
        self.sichern();
        self.wecken.notify_one();
        Ok(url)
    }

    fn sichern(&self) {
        let l = self.offen.lock().clone();
        if let Err(e) = self.core.store.set_setting(OFFEN_KEY, &l) {
            tracing::warn!("PayPal: offene Spenden nicht gespeichert: {e:#}");
        }
    }

    fn entfernen(&self, id: &str) {
        self.offen.lock().retain(|b| b.id != id);
        self.sichern();
    }

    // ---------- Nachfragen ----------
    /// Eine Bestellung nachsehen und, wenn bestätigt, einziehen. `true` = bezahlt.
    pub async fn nachsehen(&self, id: &str) -> Result<bool> {
        let _eine = self.abfrage.lock().await;
        let Some(b) = self.offen.lock().iter().find(|b| b.id == id).cloned() else {
            return Ok(false);
        };
        let pfad = format!("/v2/checkout/orders/{}", b.id);
        let (status, v) = self.anfrage(b.sandbox, &pfad, None).await?;
        let mut st = match status {
            200 => stand(&v),
            404 => Stand::Vorbei,
            _ => bail!("PayPal antwortet mit HTTP {status}"),
        };
        if st == Stand::Bestaetigt {
            let (status, v) = self
                .anfrage(
                    b.sandbox,
                    &format!("{pfad}/capture"),
                    Some((&format!("{}-einziehen", b.id), json!({}))),
                )
                .await?;
            st = if status < 300 {
                stand(&v)
            } else {
                // z. B. Karte abgelehnt: Der Zuschauer kann es auf derselben Seite nochmal versuchen
                tracing::warn!("PayPal zieht die Spende nicht ein: {}", grund(&v));
                Stand::Offen
            };
        }
        match st {
            Stand::Offen | Stand::Bestaetigt => Ok(false),
            Stand::Vorbei => {
                self.entfernen(id);
                (self.melden)();
                Ok(false)
            }
            Stand::Haengt(grund) => {
                if !b.haengt {
                    for x in self.offen.lock().iter_mut().filter(|x| x.id == b.id) {
                        x.haengt = true;
                    }
                    self.sichern();
                    tracing::warn!("PayPal hält eine Spende zurück: {grund}");
                    self.vermerken(
                        false,
                        "PayPal hält eine Spende noch zurück, bitte im PayPal-Konto nachsehen"
                            .into(),
                    );
                }
                Ok(false)
            }
            Stand::Bezahlt(betrag, waehrung, zahlung) => {
                self.spende(&b, betrag, &waehrung, &zahlung);
                self.entfernen(id);
                self.vermerken(true, format_amount(betrag, &waehrung));
                Ok(true)
            }
        }
    }

    fn spende(&self, b: &Bestellung, betrag: f64, waehrung: &str, zahlung: &str) {
        let user = if b.user.is_empty() { "Anonym" } else { &b.user };
        let mut a = Args::new();
        a.insert("donationId".into(), json!(b.id));
        a.insert("transactionId".into(), json!(zahlung));
        a.insert("from".into(), json!(user));
        a.insert("donationAmount".into(), json!(betrag));
        a.insert("platform".into(), json!(b.woher));
        if b.sandbox {
            a.insert("isTest".into(), json!(true));
        }
        common(&mut a, "PayPal", user, betrag, waehrung, &b.message);
        crate::ausloesen(&self.core, "PayPal", "Donation", a);
    }

    /// Test-Spende aus der Weboberfläche, ohne PayPal
    pub fn test(&self, user: &str, betrag: f64, waehrung: &str, text: &str) {
        let b = Bestellung {
            id: format!("test-{}", new_key()),
            user: user.into(),
            message: text.into(),
            woher: "seite".into(),
            ..Default::default()
        };
        self.spende(&b, betrag, waehrung, "test");
    }

    /// Wie lange bis zur nächsten Nachfrage: anfangs oft, damit der Alert gleich kommt
    fn abstand(b: &Bestellung) -> Duration {
        Duration::from_secs(match jetzt() - b.erstellt {
            _ if b.haengt => 600,
            ..900 => 4,
            900..3600 => 20,
            _ => 60,
        })
    }

    async fn laufen(self: Arc<Self>) {
        let mut gefragt: HashMap<String, Instant> = HashMap::new();
        let mut fehler = 0u32;
        loop {
            let alle = self.offen.lock().clone();
            gefragt.retain(|id, _| alle.iter().any(|b| b.id == *id));
            if alle.is_empty() || !self.einst().bereit() {
                self.wecken.notified().await;
                continue;
            }
            for b in alle {
                // andere Zugangsdaten: PayPal kennt die Bestellung dort nicht
                if b.sandbox != self.einst().sandbox && jetzt() - b.erstellt <= GUELTIG {
                    continue;
                }
                let max = if b.haengt { HAENGT_MAX } else { GUELTIG };
                if jetzt() - b.erstellt > max {
                    self.entfernen(&b.id);
                    (self.melden)();
                    continue;
                }
                if gefragt
                    .get(&b.id)
                    .is_some_and(|t| t.elapsed() < Self::abstand(&b))
                {
                    continue;
                }
                gefragt.insert(b.id.clone(), Instant::now());
                match self.nachsehen(&b.id).await {
                    Ok(_) => fehler = 0,
                    Err(e) => {
                        fehler += 1;
                        tracing::warn!("PayPal: {e:#}");
                        break;
                    }
                }
            }
            // bei Störungen immer seltener, höchstens alle zwei Minuten
            let pause = if fehler == 0 {
                1
            } else {
                (2u64 << fehler.min(6)).min(120)
            };
            tokio::time::sleep(Duration::from_secs(pause)).await;
        }
    }

    // ---------- Chat ----------
    fn chat(self: &Arc<Self>, ev: &Event) {
        if ev.is_echo() || !ev.darf(Was::Befehle) {
            return;
        }
        let feld = |k: &str| ev.args.get(k).and_then(Value::as_str).unwrap_or("");
        let text = feld("message").trim();
        if !text.starts_with('!') {
            return;
        }
        let e = self.einst();
        let (wort, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        if !e.bereit() || !e.chat || wort.to_lowercase() != e.befehl.to_lowercase() {
            return;
        }
        let user = Some(feld("user"))
            .filter(|u| !u.is_empty())
            .unwrap_or(feld("userName"))
            .to_string();
        let plattform = ev.source.to_lowercase();
        {
            let mut z = self.zuletzt.lock();
            z.retain(|_, t| t.elapsed() < CHAT_ABSTAND);
            if z.contains_key(&format!("{plattform}:{user}")) {
                return;
            }
            z.insert(format!("{plattform}:{user}"), Instant::now());
        }
        let rest = rest.trim().to_string();
        let me = self.clone();
        self.core.spawn_task(async move {
            let antwort = me.antwort(&e, &user, &rest, &plattform).await;
            let r = me
                .core
                .call_op(
                    &format!("{plattform}.sendMessage"),
                    json!({ "message": format!("@{user} {antwort}"), "__von": { "action": "PayPal" } }),
                )
                .await;
            if let Err(e) = r {
                tracing::warn!("PayPal: Antwort im Chat nicht möglich: {e:#}");
            }
        });
    }

    async fn antwort(&self, e: &Einst, user: &str, rest: &str, plattform: &str) -> String {
        let (zahl, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let Some(betrag) = cent(zahl) else {
            let beispiel = format!(
                "{} {} Weiter so!",
                e.befehl,
                (e.minimum.ceil() as i64).max(5)
            );
            return match sb_core::netz::oeffentliche_adresse().filter(|_| e.seite) {
                Some(a) => format!(
                    "Spenden kannst du hier: {a}/spende/{} oder im Chat, z. B. {beispiel}",
                    e.schluessel
                ),
                None => format!("Schreib den Betrag dazu, z. B. {beispiel}"),
            };
        };
        // „5 € Weiter so“
        let text = text.trim();
        let text = match text.split_once(char::is_whitespace).unwrap_or((text, "")) {
            (w, r) if ["€", "$", "£", "euro", "eur"].contains(&w.to_lowercase().as_str()) => r,
            _ => text,
        };
        match self.link(user, betrag, text, plattform).await {
            Ok(url) => format!(
                "Danke! Hier kannst du {} über PayPal spenden: {url}",
                format_amount(betrag as f64 / 100.0, &e.waehrung)
            ),
            Err(f) => f.to_string(),
        }
    }

    pub fn starten(self: &Arc<Self>) {
        self.pruefen();
        self.core.spawn_task(self.clone().laufen());
        let me = self.clone();
        let mut rx = self.core.bus.subscribe();
        self.core.spawn_task(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) if ev.is_chat() => me.chat(&ev),
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => break,
                }
            }
        });
    }

    /// Von der Spendenseite: Name, Betrag und Nachricht so, wie sie eingegeben wurden
    pub async fn von_seite(&self, v: &Value) -> Result<Value> {
        if !self.einst().seite {
            bail!("Spenden über PayPal sind gerade ausgeschaltet.");
        }
        let betrag = cent(&p(v, "betrag"))
            .ok_or_else(|| anyhow!("Bitte einen Betrag wie 5 oder 5,50 eingeben."))?;
        let url = self
            .link(&p(v, "name"), betrag, &p(v, "text"), "seite")
            .await?;
        Ok(json!({ "url": url }))
    }
}

/// Fehlergrund von PayPal, z. B. `CURRENCY_NOT_SUPPORTED`; ohne Freitext
fn grund(v: &Value) -> String {
    let g = p(&v["details"][0], "issue");
    let g = if g.is_empty() { p(v, "name") } else { g };
    if g.is_empty() {
        "unbekannter Fehler".into()
    } else {
        sauber(&g, 80)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use sb_core::{Config, Core, Store, args};

    /// Nachgestelltes PayPal: eine Bestellung `O1`, `O2` … je Aufruf
    #[derive(Default)]
    struct Falsch {
        bestellungen: Vec<(Value, &'static str)>,
        eingezogen: Vec<String>,
        /// Status der Zahlung nach dem Einziehen
        zahlung: &'static str,
    }
    type Pp = Arc<Mutex<Falsch>>;

    fn antwort(f: &Falsch, id: &str) -> Value {
        let (b, status) = &f.bestellungen[id[1..].parse::<usize>().unwrap() - 1];
        let mut v = json!({ "id": id, "status": status,
            "links": [{ "rel": "payer-action", "href": format!("https://www.paypal.com/checkoutnow?token={id}") }],
            "purchase_units": [{}] });
        if *status == "COMPLETED" {
            v["purchase_units"][0]["payments"]["captures"] = json!([{ "id": "C1", "status": f.zahlung,
                "amount": b["purchase_units"][0]["amount"], "status_details": { "reason": "PENDING_REVIEW" } }]);
        }
        v
    }

    async fn paypal() -> (Pp, String) {
        let pp = Pp::new(Mutex::new(Falsch {
            zahlung: "COMPLETED",
            ..Default::default()
        }));
        let app = Router::new()
            .route(
                "/v1/oauth2/token",
                post(|k: HeaderMap| async move {
                    // id:geheim
                    if k["authorization"] == "Basic aWQ6Z2VoZWlt" {
                        (
                            StatusCode::OK,
                            Json(json!({ "access_token": "T", "expires_in": 3600 })),
                        )
                    } else {
                        (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({ "error": "invalid_client" })),
                        )
                    }
                }),
            )
            .route(
                "/v2/checkout/orders",
                post(
                    |State(s): State<Pp>, k: HeaderMap, Json(b): Json<Value>| async move {
                        assert_eq!(k["authorization"], "Bearer T");
                        let mut s = s.lock();
                        s.bestellungen.push((b, "PAYER_ACTION_REQUIRED"));
                        Json(antwort(&s, &format!("O{}", s.bestellungen.len())))
                    },
                ),
            )
            .route(
                "/v2/checkout/orders/{id}",
                get(|State(s): State<Pp>, Path(id): Path<String>| async move {
                    Json(antwort(&s.lock(), &id))
                }),
            )
            .route(
                "/v2/checkout/orders/{id}/capture",
                post(
                    |State(s): State<Pp>, Path(id): Path<String>, k: HeaderMap| async move {
                        let mut s = s.lock();
                        s.eingezogen
                            .push(k["paypal-request-id"].to_str().unwrap().into());
                        let i = id[1..].parse::<usize>().unwrap() - 1;
                        assert_eq!(s.bestellungen[i].1, "APPROVED");
                        s.bestellungen[i].1 = "COMPLETED";
                        Json(antwort(&s, &id))
                    },
                ),
            )
            .with_state(pp.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        (pp, url)
    }

    fn core() -> CoreRef {
        Core::new(Config::from_env(), Store::in_memory().unwrap())
    }

    fn an(core: &CoreRef, url: &str) -> Arc<Paypal> {
        let p = Paypal::neu(core, Some(url.into()), || {});
        p.einstellen(&json!({ "enabled": true, "clientId": "id", "secret": "geheim", "seite": true, "minimum": 2 }))
            .unwrap();
        p
    }

    async fn spende(rx: &mut tokio::sync::broadcast::Receiver<Arc<Event>>) -> Option<Arc<Event>> {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let ev = rx.recv().await.unwrap();
                if ev.source == "PayPal" {
                    return ev;
                }
            }
        })
        .await
        .ok()
    }

    #[test]
    fn betraege_lesen() {
        for (s, c) in [
            ("5", 500),
            ("5,5", 550),
            ("5.50€", 550),
            ("€12", 1200),
            ("0,01", 1),
            ("7EUR", 700),
        ] {
            assert_eq!(cent(s), Some(c), "{s}");
        }
        for s in [
            "", "abc", "-5", "1.000", "1e3", "5,5,5", "+5", "99999999", "NaN",
        ] {
            assert_eq!(cent(s), None, "{s}");
        }
    }

    #[tokio::test]
    async fn chat_bis_zum_ereignis() {
        let (pp, url) = paypal().await;
        let core = core();
        let (tx, mut gesagt) = tokio::sync::mpsc::unbounded_channel();
        core.register_op("twitch.sendMessage", "", move |_, v| {
            let _ = tx.send(p(&v, "message"));
            async { Ok(Value::Null) }
        });
        let pay = an(&core, &url);
        pay.starten();
        let mut rx = core.bus.subscribe();
        let sagt = |wer: &str, text: &str| {
            core.bus.publish(Event::new(
                "Twitch",
                "ChatMessage",
                args! { "user" => wer, "userName" => wer.to_lowercase(), "message" => text },
            ))
        };
        sagt("Ben", "!spende");
        assert!(
            gesagt
                .recv()
                .await
                .unwrap()
                .contains("!spende 5 Weiter so!")
        );
        sagt("Cem", "!spende 1");
        assert!(gesagt.recv().await.unwrap().contains("2,00 €"));
        sagt("Anna", "!Spende 5,50 € Weiter  so!");
        let t = gesagt.recv().await.unwrap();
        assert!(t.starts_with("@Anna ") && t.contains("5,50 €"), "{t}");
        assert!(t.ends_with("https://www.paypal.com/checkoutnow?token=O1"));
        {
            let mut s = pp.lock();
            let b = &s.bestellungen[0].0;
            assert_eq!(
                b["purchase_units"][0]["amount"],
                json!({ "currency_code": "EUR", "value": "5.50" })
            );
            assert!(s.eingezogen.is_empty());
            s.bestellungen[0].1 = "APPROVED";
        }
        // die Hintergrundabfrage käme auch, hier wie nach der Rückkehr von PayPal
        pay.nachsehen("O1").await.unwrap();
        let ev = spende(&mut rx).await.expect("Spende fehlt");
        assert_eq!(ev.name(), "PayPal.Donation");
        assert_eq!(
            (&ev.args["user"], &ev.args["amount"], &ev.args["message"]),
            (&json!("Anna"), &json!(5.5), &json!("Weiter so!"))
        );
        assert_eq!(ev.args["formattedAmount"], json!("5,50 €"));
        assert_eq!(pp.lock().eingezogen, ["O1-einziehen"]);
        assert!(!pay.nachsehen("O1").await.unwrap());
        assert_eq!(pay.status()["offen"], json!(0));
        assert!(!pay.status().to_string().contains("geheim"));
    }

    /// Nach einem Neustart geht es mit den offenen Bestellungen weiter, von selbst und nur einmal
    #[tokio::test]
    async fn neustart_und_abfrage() {
        let (pp, url) = paypal().await;
        let core = core();
        let v = json!({ "name": "Dora\n", "betrag": "3", "text": "x" });
        assert_eq!(
            an(&core, &url).von_seite(&v).await.unwrap()["url"],
            json!("https://www.paypal.com/checkoutnow?token=O1")
        );
        // eingezogen, aber der Server ging vor der Meldung aus
        pp.lock().bestellungen[0].1 = "COMPLETED";
        let mut rx = core.bus.subscribe();
        let neu = Paypal::neu(&core, Some(url), || {});
        neu.starten();
        let ev = spende(&mut rx).await.expect("Spende fehlt");
        assert_eq!(ev.args["user"], json!("Dora"));
        assert!(pp.lock().eingezogen.is_empty());
        assert!(spende(&mut rx).await.is_none());
    }

    #[tokio::test]
    async fn zurueckgehalten_ist_keine_spende() {
        let (pp, url) = paypal().await;
        let core = core();
        let pay = an(&core, &url);
        pay.link("Eva", 500, "", "seite").await.unwrap();
        {
            let mut s = pp.lock();
            s.zahlung = "PENDING";
            s.bestellungen[0].1 = "APPROVED";
        }
        assert!(!pay.nachsehen("O1").await.unwrap());
        assert_eq!(pay.status()["haengt"], json!(1));
        // PayPal gibt sie später frei
        let mut rx = core.bus.subscribe();
        pp.lock().zahlung = "COMPLETED";
        assert!(pay.nachsehen("O1").await.unwrap());
        assert_eq!(spende(&mut rx).await.unwrap().args["user"], json!("Eva"));
    }

    #[tokio::test]
    async fn falsche_zugangsdaten_und_grenzen() {
        let (_pp, url) = paypal().await;
        let core = core();
        let pay = an(&core, &url);
        for _ in 0..PRO_MINUTE {
            pay.link("a", 500, "", "seite").await.unwrap();
        }
        assert!(pay.link("a", 500, "", "seite").await.is_err());
        // der Chat hat sein eigenes Kontingent
        pay.link("a", 500, "", "twitch").await.unwrap();

        pay.einstellen(&json!({ "secret": "falsch" })).unwrap();
        let e = pay.link("a", 500, "", "twitch").await.unwrap_err();
        assert!(!e.to_string().contains("HTTP"), "{e}");
        assert_eq!(pay.status()["connected"], json!(false));
        assert!(pay.status()["info"].as_str().unwrap().contains("Secret"));
        // leeres Secret heißt unverändert
        pay.einstellen(&json!({ "secret": "", "waehrung": "USD" }))
            .unwrap();
        assert_eq!(pay.einst().secret, "falsch");
        assert!(pay.einstellen(&json!({ "waehrung": "XXX" })).is_err());
        assert!(pay.einstellen(&json!({ "befehl": " " })).is_err());
    }
}
