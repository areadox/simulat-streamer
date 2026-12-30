//! Spenden: StreamElements (Tips), Streamlabs (Donations), Ko-fi (Webhook) und PayPal ([`paypal`]).
//!
//! StreamElements und Streamlabs verbinden sich von hier aus nach draußen (WebSocket), das geht
//! also auch im Heimnetz. Ko-fi schickt Webhooks; die kommen über den eigenen Webhook-Port
//! (`STREAMBOT_WEBHOOK_PORT`) an und werden mit `donations.kofiWebhook` verarbeitet.
//!
//! Ereignisse und Argumente heißen wie bei Streamer.bot (`StreamElements.Tip` mit `tipUsername`,
//! `Streamlabs.Donation` mit `donationFrom`, `Kofi.Donation` mit `from`, `PayPal.Donation` …). Zusätzlich haben alle
//! dieselben Argumente `user`, `amount`, `currency`, `formattedAmount`, `message` und `provider`.

mod paypal;

use anyhow::{Result, anyhow, bail};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use sb_core::op;
use sb_core::util::p;
use sb_core::{Args, CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::Message;

const SETTINGS_KEY: &str = "donations";
const SE_URL: &str = "wss://astro.streamelements.com";
const SL_URL: &str = "wss://sockets.streamlabs.com/socket.io/?EIO=3&transport=websocket&token=";

/// Adressen lassen sich für Tests umbiegen (STREAMBOT_SE_URL, STREAMBOT_SL_URL).
fn url(env: &str, std: &str) -> String {
    std::env::var(env).unwrap_or_else(|_| std.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct DonationsConfig {
    pub streamelements: TokenConfig,
    pub streamlabs: TokenConfig,
    pub kofi: KofiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TokenConfig {
    pub enabled: bool,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct KofiConfig {
    pub enabled: bool,
    /// „Verification Token“ aus Ko-fi (Einstellungen → API)
    pub verification_token: String,
    /// geheimer Teil der Webhook-Adresse, damit niemand fremde Benutzer erraten kann
    pub hook_key: String,
}

#[derive(Default)]
struct Conn {
    connected: bool,
    info: String,
}

pub struct Donations {
    core: CoreRef,
    se: Mutex<Conn>,
    sl: Mutex<Conn>,
    se_restart: Notify,
    sl_restart: Notify,
    /// zuletzt gesehene IDs (gegen doppelte Meldungen nach Neuverbindung oder Ko-fi-Wiederholung)
    seen: Mutex<VecDeque<String>>,
    /// Letzter Aufruf der Ko-fi-Adresse seit dem Serverstart: {zeit, ok, info}
    kofi_zuletzt: Mutex<Option<Value>>,
    paypal: Arc<paypal::Paypal>,
}

fn amount_of(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().replace(',', ".").parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// „5,00 €“, „12,50 $“ …
pub fn format_amount(amount: f64, currency: &str) -> String {
    let n = format!("{amount:.2}").replace('.', ",");
    let sym = match currency.to_uppercase().as_str() {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "" => "",
        c => return format!("{n} {c}"),
    };
    if sym.is_empty() {
        n
    } else {
        format!("{n} {sym}")
    }
}

/// Gemeinsame Argumente aller Spenden-Ereignisse.
fn common(args: &mut Args, provider: &str, user: &str, amount: f64, currency: &str, message: &str) {
    for (k, v) in [
        ("provider", json!(provider)),
        ("user", json!(user)),
        ("userName", json!(user.to_lowercase())),
        ("amount", json!(amount)),
        ("currency", json!(currency.to_uppercase())),
        ("formattedAmount", json!(format_amount(amount, currency))),
        ("message", json!(message)),
    ] {
        args.entry(k.to_string()).or_insert(v);
    }
}

fn ausloesen(core: &CoreRef, source: &str, kind: &str, args: Args) {
    let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
    tracing::info!(
        "Spende {source}.{kind}: {} {}",
        text("user"),
        text("formattedAmount")
    );
    core.bus.publish(Event::new(source, kind, args));
}

impl Donations {
    pub fn config(&self) -> DonationsConfig {
        let mut c: DonationsConfig = self.core.store.setting(SETTINGS_KEY).unwrap_or_default();
        if c.kofi.hook_key.is_empty() {
            c.kofi.hook_key = new_key();
            let _ = self.core.store.set_setting(SETTINGS_KEY, &c);
        }
        c
    }

    fn publish_status(&self) {
        let c = self.config();
        let (se, sl) = (self.se.lock(), self.sl.lock());
        self.core.set_status(
            "donations",
            json!({
                "streamelements": { "enabled": c.streamelements.enabled, "hasToken": !c.streamelements.token.is_empty(), "connected": se.connected, "info": se.info },
                "streamlabs": { "enabled": c.streamlabs.enabled, "hasToken": !c.streamlabs.token.is_empty(), "connected": sl.connected, "info": sl.info },
                "kofi": { "enabled": c.kofi.enabled, "hasToken": !c.kofi.verification_token.is_empty(), "hookPath": format!("/kofi/{}", c.kofi.hook_key), "webhookPort": self.core.config.webhook_port, "zuletzt": *self.kofi_zuletzt.lock() },
                "paypal": self.paypal.status(),
            }),
        );
    }

    fn set_conn(&self, which: &str, connected: bool, info: &str) {
        let m = if which == "se" { &self.se } else { &self.sl };
        *m.lock() = Conn {
            connected,
            info: info.to_string(),
        };
        self.publish_status();
    }

    /// true, wenn die ID neu ist
    fn first_time(&self, id: &str) -> bool {
        if id.is_empty() {
            return true;
        }
        let mut s = self.seen.lock();
        if s.iter().any(|x| x == id) {
            return false;
        }
        s.push_back(id.to_string());
        if s.len() > 200 {
            s.pop_front();
        }
        true
    }

    fn emit(&self, source: &str, kind: &str, mut args: Args) {
        // Kennung aus `donations.testEvent`
        let test = ["tipId", "donationId", "messageId"].iter().any(|k| {
            args.get(*k)
                .and_then(Value::as_str)
                .is_some_and(|id| id.starts_with("test-"))
        });
        if test {
            args.insert("isTest".into(), json!(true));
        }
        ausloesen(&self.core, source, kind, args);
    }

    // ---------- StreamElements ----------
    fn se_tip(&self, d: &Value) {
        let id = p(d, "_id");
        if !self.first_time(&format!("se:{id}")) {
            return;
        }
        let don = &d["donation"];
        let user = p(&don["user"], "username");
        let amount = amount_of(&don["amount"]);
        let currency = p(don, "currency");
        let message = p(don, "message");
        let mut a = Args::new();
        a.insert("tipId".into(), json!(id));
        a.insert("tipUsername".into(), json!(user));
        a.insert("tipAmount".into(), json!(amount));
        a.insert("tipCurrency".into(), json!(currency));
        a.insert("tipMessage".into(), json!(message));
        a.insert("tipAvatar".into(), json!(p(&don["user"], "avatar")));
        common(&mut a, "StreamElements", &user, amount, &currency, &message);
        self.emit("StreamElements", "Tip", a);
    }

    async fn se_run(&self, token: &str, reconnect: &mut Option<String>) -> Result<()> {
        let url = match reconnect.take() {
            Some(t) => format!("{}/?reconnect_token={t}", url("STREAMBOT_SE_URL", SE_URL)),
            None => url("STREAMBOT_SE_URL", SE_URL),
        };
        let (ws, _) = tokio::time::timeout(
            Duration::from_secs(15),
            tokio_tungstenite::connect_async(&url),
        )
        .await
        .map_err(|_| anyhow!("Zeitüberschreitung"))??;
        let (mut sink, mut stream) = ws.split();
        let token_type = if token.matches('.').count() == 2 {
            "jwt"
        } else {
            "apikey"
        };
        while let Some(msg) = tokio::time::timeout(Duration::from_secs(120), stream.next())
            .await
            .map_err(|_| anyhow!("keine Daten von StreamElements"))?
        {
            let text = match msg? {
                Message::Text(t) => t.to_string(),
                Message::Ping(d) => {
                    sink.send(Message::Pong(d)).await?;
                    continue;
                }
                Message::Close(_) => bail!("Verbindung von StreamElements geschlossen"),
                _ => continue,
            };
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            match v["type"].as_str().unwrap_or("") {
                "welcome" => {
                    let sub = json!({ "type": "subscribe", "nonce": "tips", "data": { "topic": "channel.tips", "token": token, "token_type": token_type } });
                    sink.send(Message::Text(sub.to_string().into())).await?;
                }
                "response" => {
                    if let Some(e) = v["error"].as_str() {
                        let m = p(&v["data"], "message");
                        if e == "err_unauthorized" || e == "err_bad_request" {
                            bail!(
                                "StreamElements lehnt den Token ab ({m}). Bitte den JWT-Token aus dem Dashboard neu kopieren."
                            );
                        }
                        bail!("StreamElements: {e} {m}");
                    }
                    self.set_conn("se", true, "verbunden, wartet auf Tips");
                    tracing::info!("StreamElements verbunden");
                }
                "message" if v["topic"] == "channel.tips" => self.se_tip(&v["data"]),
                "reconnect" => {
                    *reconnect = v["data"]["reconnect_token"].as_str().map(String::from);
                    bail!("StreamElements bittet um Neuverbindung");
                }
                _ => {}
            }
        }
        bail!("Verbindung zu StreamElements beendet")
    }

    // ---------- Streamlabs ----------
    fn sl_event(&self, v: &Value) {
        if v["type"] != "donation" {
            return;
        }
        let list = match &v["message"] {
            Value::Array(a) => a.clone(),
            x => vec![x.clone()],
        };
        for m in list {
            let id = p(&m, "_id");
            let id = if id.is_empty() { p(&m, "id") } else { id };
            if !self.first_time(&format!("sl:{id}")) {
                continue;
            }
            let user = p(&m, "name");
            let amount = amount_of(&m["amount"]);
            let currency = p(&m, "currency");
            let message = p(&m, "message");
            let formatted = Some(p(&m, "formatted_amount"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format_amount(amount, &currency));
            let mut a = Args::new();
            a.insert("donationId".into(), json!(id));
            a.insert("donationFrom".into(), json!(user));
            a.insert("donationAmount".into(), json!(amount));
            a.insert("donationCurrency".into(), json!(currency));
            a.insert("donationFormattedAmount".into(), json!(formatted));
            a.insert("donationMessage".into(), json!(message));
            common(&mut a, "Streamlabs", &user, amount, &currency, &message);
            self.emit("Streamlabs", "Donation", a);
        }
    }

    /// Socket.IO 2 (Engine.IO 3) über WebSocket, ohne eigene Bibliothek
    async fn sl_run(&self, token: &str) -> Result<()> {
        let url = format!("{}{token}", url("STREAMBOT_SL_URL", SL_URL));
        let (ws, _) = tokio::time::timeout(
            Duration::from_secs(15),
            tokio_tungstenite::connect_async(&url),
        )
        .await
        .map_err(|_| anyhow!("Zeitüberschreitung"))??;
        let (mut sink, mut stream) = ws.split();
        let mut ping = tokio::time::interval(Duration::from_secs(25));
        ping.tick().await;
        loop {
            tokio::select! {
                _ = ping.tick() => sink.send(Message::Text("2".into())).await?,
                msg = tokio::time::timeout(Duration::from_secs(90), stream.next()) => {
                    let msg = msg.map_err(|_| anyhow!("keine Daten von Streamlabs"))?;
                    let Some(msg) = msg else { bail!("Verbindung zu Streamlabs beendet") };
                    let text = match msg? {
                        Message::Text(t) => t.to_string(),
                        Message::Ping(d) => { sink.send(Message::Pong(d)).await?; continue; }
                        Message::Close(_) => bail!("Verbindung von Streamlabs geschlossen (Socket-Token prüfen)"),
                        _ => continue,
                    };
                    if let Some(open) = text.strip_prefix('0') {
                        let v: Value = serde_json::from_str(open).unwrap_or(Value::Null);
                        let ms = v["pingInterval"].as_u64().unwrap_or(25000).clamp(5000, 60000);
                        ping = tokio::time::interval(Duration::from_millis(ms));
                        ping.tick().await;
                    } else if text == "40" {
                        self.set_conn("sl", true, "verbunden, wartet auf Spenden");
                        tracing::info!("Streamlabs verbunden");
                    } else if let Some(err) = text.strip_prefix("44") {
                        bail!("Streamlabs lehnt die Verbindung ab: {err} (Socket-Token prüfen)");
                    } else if let Some(ev) = text.strip_prefix("42") {
                        let v: Value = serde_json::from_str(ev).unwrap_or(Value::Null);
                        if v[0] == "event" {
                            self.sl_event(&v[1]);
                        }
                    }
                }
            }
        }
    }

    // ---------- Ko-fi ----------
    /// Verarbeitet den Inhalt des Ko-fi-Formularfelds `data`.
    /// `webhook`: echter Aufruf von außen (dann muss Ko-fi an sein und der Token stimmen).
    /// Aufruf von Ko-fi verarbeiten und das Ergebnis für die Weboberfläche merken. Was kein
    /// Spenden-Ereignis auslöst, steht mit dem Grund als `Webhook.Kofi` im Live-Log.
    fn kofi_webhook(&self, data: &Value) -> Result<Value> {
        let res = match data {
            Value::String(s) => serde_json::from_str(s)
                .map_err(|_| anyhow!("Daten von Ko-fi nicht lesbar"))
                .and_then(|d| self.kofi(&d, true)),
            d => self.kofi(d, true),
        };
        let (ok, info) = match &res {
            Ok(v) if v["duplicate"] == true => (true, "schon verarbeitet (gleiche ID)".into()),
            Ok(v) => (true, p(v, "event")),
            Err(e) => (false, format!("{e:#}")),
        };
        if !matches!(&res, Ok(v) if v["ok"] == true) {
            let mut a = Args::new();
            a.insert("ergebnis".into(), json!(info));
            self.core
                .bus
                .publish(Event::new("Webhook", "Kofi", a).internal());
        }
        *self.kofi_zuletzt.lock() =
            Some(json!({ "zeit": chrono::Utc::now().to_rfc3339(), "ok": ok, "info": info }));
        self.publish_status();
        res
    }

    pub fn kofi(&self, data: &Value, webhook: bool) -> Result<Value> {
        let cfg = self.config().kofi;
        if webhook && !cfg.enabled {
            bail!("Ko-fi ist ausgeschaltet");
        }
        if webhook
            && (cfg.verification_token.is_empty()
                || p(data, "verification_token") != cfg.verification_token)
        {
            bail!("Ko-fi: Verification Token stimmt nicht");
        }
        let id = p(data, "message_id");
        if !self.first_time(&format!("kofi:{id}")) {
            return Ok(json!({ "duplicate": true }));
        }
        let typ = p(data, "type");
        let sub = data["is_subscription_payment"].as_bool().unwrap_or(false);
        let first = data["is_first_subscription_payment"]
            .as_bool()
            .unwrap_or(false);
        let kind = match typ.as_str() {
            "Subscription" if sub && !first => "Resubscription",
            "Subscription" => "Subscription",
            "Shop Order" => "ShopOrder",
            "Commission" => "Commission",
            _ => "Donation",
        };
        let user = p(data, "from_name");
        let amount = amount_of(&data["amount"]);
        let currency = p(data, "currency");
        let public = data["is_public"].as_bool().unwrap_or(true);
        // private Nachrichten nicht ins Overlay oder in den Chat bringen
        let message = if public {
            p(data, "message")
        } else {
            String::new()
        };
        let mut a = Args::new();
        a.insert("messageId".into(), json!(id));
        a.insert("timestamp".into(), json!(p(data, "timestamp")));
        a.insert("from".into(), json!(user));
        a.insert("isPublic".into(), json!(public));
        a.insert("message".into(), json!(message));
        a.insert("amount".into(), json!(amount));
        // unter diesem Namen steht der Betrag in den Trigger-Bedingungen
        a.insert("donationAmount".into(), json!(amount));
        a.insert("currency".into(), json!(currency));
        a.insert("url".into(), json!(p(data, "url")));
        a.insert(
            "transactionId".into(),
            json!(p(data, "kofi_transaction_id")),
        );
        if kind == "Subscription" || kind == "Resubscription" {
            a.insert("tier".into(), json!(p(data, "tier_name")));
        }
        if let Some(items) = data["shop_items"].as_array() {
            a.insert(
                "itemCount".into(),
                json!(
                    items
                        .iter()
                        .map(|i| i["quantity"].as_i64().unwrap_or(1))
                        .sum::<i64>()
                ),
            );
            a.insert("items".into(), json!(items));
        }
        common(&mut a, "Ko-fi", &user, amount, &currency, &message);
        self.emit("Kofi", kind, a);
        Ok(json!({ "ok": true, "event": format!("Kofi.{kind}") }))
    }

    // ---------- Verbindungen ----------
    fn spawn(self: &Arc<Self>, which: &'static str) {
        let me = self.clone();
        self.core.spawn_task(async move {
            let mut backoff = 2u64;
            let mut reconnect: Option<String> = None;
            loop {
                let cfg = me.config();
                let (tc, restart) = if which == "se" { (cfg.streamelements, &me.se_restart) } else { (cfg.streamlabs, &me.sl_restart) };
                if !tc.enabled || tc.token.trim().is_empty() {
                    me.set_conn(which, false, if tc.enabled { "Token fehlt" } else { "ausgeschaltet" });
                    restart.notified().await;
                    continue;
                }
                me.set_conn(which, false, "verbinde …");
                let started = std::time::Instant::now();
                let res = tokio::select! {
                    r = async { if which == "se" { me.se_run(tc.token.trim(), &mut reconnect).await } else { me.sl_run(tc.token.trim()).await } } => r,
                    _ = restart.notified() => { backoff = 0; Ok(()) }
                };
                if let Err(e) = &res {
                    let name = if which == "se" { "StreamElements" } else { "Streamlabs" };
                    tracing::warn!("{name}: {e:#}");
                    me.set_conn(which, false, &format!("{e:#}"));
                }
                if started.elapsed() > Duration::from_secs(60) || reconnect.is_some() {
                    backoff = 0;
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(backoff.max(1))) => {}
                    _ = restart.notified() => { backoff = 0; }
                }
                backoff = (backoff * 2).clamp(2, 120);
            }
        });
    }
}

fn new_key() -> String {
    use rand::Rng;
    const ZEICHEN: &[u8] = b"abcdefghijkmnopqrstuvwxyz23456789";
    let mut r = rand::rng();
    (0..20)
        .map(|_| ZEICHEN[r.random_range(0..ZEICHEN.len())] as char)
        .collect()
}

pub fn start(core: &CoreRef) -> Arc<Donations> {
    let d = Arc::new_cyclic(|ich: &std::sync::Weak<Donations>| Donations {
        core: core.clone(),
        se: Mutex::new(Conn::default()),
        sl: Mutex::new(Conn::default()),
        se_restart: Notify::new(),
        sl_restart: Notify::new(),
        seen: Mutex::new(VecDeque::new()),
        kofi_zuletzt: Mutex::new(None),
        paypal: {
            let ich = ich.clone();
            paypal::Paypal::neu(
                core,
                std::env::var("STREAMBOT_PAYPAL_URL").ok(),
                move || {
                    if let Some(d) = ich.upgrade() {
                        d.publish_status();
                    }
                },
            )
        },
    });
    d.publish_status();
    register_ops(core, &d);
    d.spawn("se");
    d.spawn("sl");
    d.paypal.starten();
    d
}

fn register_ops(core: &CoreRef, d: &Arc<Donations>) {
    op!(
        core,
        d,
        "donations.status",
        "Verbindungsstatus der Spenden-Dienste.",
        |m, _v| {
            m.publish_status();
            Ok(m.core
                .status()
                .get("donations")
                .cloned()
                .unwrap_or(Value::Null))
        }
    );
    op!(
        core,
        d,
        "donations.configure",
        "Spenden-Dienste einstellen. {streamelements?: {enabled, token?}, streamlabs?: {enabled, token?}, kofi?: {enabled, verificationToken?, newKey?}, paypal?: {enabled?, clientId?, secret?, sandbox?, waehrung?, minimum?, chat?, befehl?, seite?, newKey?}}",
        |m, v| {
            let mut c = m.config();
            let (mut se, mut sl) = (false, false);
            if let Some(x) = v.get("streamelements") {
                if let Some(e) = x["enabled"].as_bool() {
                    c.streamelements.enabled = e;
                }
                if let Some(t) = x["token"].as_str() {
                    c.streamelements.token = t.trim().to_string();
                }
                se = true;
            }
            if let Some(x) = v.get("streamlabs") {
                if let Some(e) = x["enabled"].as_bool() {
                    c.streamlabs.enabled = e;
                }
                if let Some(t) = x["token"].as_str() {
                    c.streamlabs.token = t.trim().to_string();
                }
                sl = true;
            }
            if let Some(x) = v.get("kofi") {
                if let Some(e) = x["enabled"].as_bool() {
                    c.kofi.enabled = e;
                }
                if let Some(t) = x["verificationToken"].as_str() {
                    c.kofi.verification_token = t.trim().to_string();
                }
                if x["newKey"].as_bool() == Some(true) {
                    c.kofi.hook_key = new_key();
                }
            }
            if let Some(x) = v.get("paypal") {
                m.paypal.einstellen(x)?;
            }
            m.core.store.set_setting(SETTINGS_KEY, &c)?;
            if se {
                m.se_restart.notify_one();
            }
            if sl {
                m.sl_restart.notify_one();
            }
            m.publish_status();
            Ok(m.core
                .status()
                .get("donations")
                .cloned()
                .unwrap_or(Value::Null))
        }
    );
    op!(
        core,
        d,
        "donations.testEvent",
        "Test-Spende auslösen. {type: StreamElements|Streamlabs|Kofi|KofiSubscription|KofiShopOrder|PayPal, user?, amount?, currency?, message?}",
        |m, v| {
            let user = Some(p(&v, "user"))
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| "TestSpender".into());
            let amount = Some(amount_of(&v["amount"]))
                .filter(|a| *a > 0.0)
                .unwrap_or(5.0);
            let currency = Some(p(&v, "currency"))
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| "EUR".into());
            let message = Some(p(&v, "message"))
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| "Test-Spende 💜".into());
            let id = format!("test-{}", new_key());
            match p(&v, "type").to_lowercase().as_str() {
                "streamelements" | "tip" => m.se_tip(&json!({ "_id": id, "donation": { "user": { "username": user }, "amount": amount, "currency": currency, "message": message } })),
                "streamlabs" | "donation" => m.sl_event(&json!({ "type": "donation", "message": [{ "_id": id, "name": user, "amount": format!("{amount:.2}"), "currency": currency, "message": message }] })),
                t @ ("kofi" | "kofisubscription" | "kofishoporder") => {
                    let typ = match t { "kofisubscription" => "Subscription", "kofishoporder" => "Shop Order", _ => "Donation" };
                    let data = json!({ "message_id": id, "type": typ, "from_name": user, "amount": format!("{amount:.2}"), "currency": currency, "message": message,
                        "is_public": true, "is_subscription_payment": typ == "Subscription", "is_first_subscription_payment": true, "tier_name": "Unterstützer",
                        "shop_items": if typ == "Shop Order" { json!([{ "direct_link_code": "test", "variation_name": "T-Shirt", "quantity": 1 }]) } else { Value::Null } });
                    m.kofi(&data, false)?;
                }
                "paypal" => m.paypal.test(&user, amount, &currency, &message),
                other => bail!("Unbekannter Test-Typ „{other}“"),
            }
            Ok(Value::Null)
        }
    );
    op!(
        core,
        d,
        "donations.kofiWebhook",
        "Intern: Ko-fi-Webhook verarbeiten. {data}",
        |m, v| m.kofi_webhook(&v["data"])
    );
    // Die folgenden ruft nur die öffentliche Spendenseite auf
    op!(
        core,
        d,
        "donations.paypalSeite",
        "Intern: PayPal-Spende von der Spendenseite. {name, betrag, text}",
        |m, v| m.paypal.von_seite(&v).await
    );
    op!(
        core,
        d,
        "donations.paypalZurueck",
        "Intern: Zuschauer kommt von PayPal zurück. {id}",
        |m, v| Ok(json!({ "bezahlt": m.paypal.nachsehen(&p(&v, "id")).await? }))
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn betraege() {
        assert_eq!(format_amount(5.0, "EUR"), "5,00 €");
        assert_eq!(format_amount(12.5, "usd"), "12,50 $");
        assert_eq!(format_amount(3.0, "CHF"), "3,00 CHF");
        assert_eq!(amount_of(&json!("13.37")), 13.37);
        assert_eq!(amount_of(&json!(4)), 4.0);
    }
}
