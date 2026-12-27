//! Discord-Bot: eigener Bot mit Token (Discord Developer Portal).
//!
//! Der Bot verbindet sich von hier aus nach draußen mit dem Discord-Gateway (WebSocket), das geht
//! also auch im Heimnetz ohne offenen Port. Er meldet Ereignisse als Auslöser für Actions
//! (`Discord.Message`, `Discord.MemberJoin`, `Discord.MemberLeave`, `Discord.SlashCommand`) und
//! bietet Funktionen zum Schreiben, Bearbeiten und Rollen vergeben.
//!
//! Webhooks und die Live-Meldung (ohne Bot) liegen weiter in sb-community.

use anyhow::{Result, anyhow, bail};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use sb_core::op;
use sb_core::util::p;
use sb_core::{Args, CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::Message;

const SETTINGS_KEY: &str = "discordBot";
const API: &str = "https://discord.com/api/v10";
const GATEWAY: &str = "wss://gateway.discord.gg/?v=10&encoding=json";

// GUILDS | GUILD_MEMBERS | GUILD_MESSAGES | MESSAGE_CONTENT
const INTENTS_ALLE: u64 = 1 | 2 | 512 | 32768;
// ohne die „privilegierten“ (Mitglieder, Nachrichteninhalt)
const INTENTS_EINFACH: u64 = 1 | 512;

/// Adressen lassen sich für Tests umbiegen (STREAMBOT_DISCORD_API, STREAMBOT_DISCORD_GATEWAY).
fn url(env: &str, std: &str) -> String {
    std::env::var(env).unwrap_or_else(|_| std.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct BotConfig {
    pub enabled: bool,
    pub token: String,
    /// Server (Guild), leer = der erste, auf dem der Bot ist
    pub guild_id: String,
    /// Nachrichten von Bots (auch dem eigenen) ignorieren
    pub ohne_bots: bool,
    /// eigene Slash-Befehle, z. B. /clip
    pub befehle: Vec<SlashBefehl>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SlashBefehl {
    pub name: String,
    pub beschreibung: String,
    /// Text, den nur der Aufrufer sieht ({user}, {eingabe}); leer = „✓“
    pub antwort: String,
    /// true: optionales Textfeld „eingabe“
    pub eingabe: bool,
}

#[derive(Default, Clone)]
struct Zustand {
    connected: bool,
    info: String,
    bot_name: String,
    bot_id: String,
    app_id: String,
    guilds: Vec<(String, String)>,
    /// Kanäle aus GUILD_CREATE: (id, name, typ)
    kanaele: Vec<(String, String, u64)>,
    rollen: Vec<(String, String)>,
    ohne_inhalt: bool,
}

pub struct Discord {
    core: CoreRef,
    z: Mutex<Zustand>,
    restart: Notify,
}

/// Nutzer-ID zu genau diesem Namen. Die Suche von Discord liefert auch ähnliche Namen, eine Rolle darf
/// aber nie an die falsche Person gehen. Anzeigenamen können mehrere haben, der Nutzername ist eindeutig.
fn genauer_nutzer(l: &[Value], name: &str) -> Result<String> {
    let gleich = |a: String| a.to_lowercase() == name.to_lowercase();
    if let Some(m) = l.iter().find(|m| gleich(p(&m["user"], "username"))) {
        return Ok(p(&m["user"], "id"));
    }
    let mut treffer = l
        .iter()
        .filter(|m| gleich(p(&m["user"], "global_name")) || gleich(p(m, "nick")));
    match (treffer.next(), treffer.next()) {
        (Some(m), None) => Ok(p(&m["user"], "id")),
        (None, _) => bail!("Discord-Nutzer „{name}“ nicht gefunden"),
        _ => bail!(
            "Mehrere Discord-Nutzer heißen „{name}“, bitte den Nutzernamen oder die ID angeben"
        ),
    }
}

fn fill(t: &str, vars: &[(&str, String)]) -> String {
    let mut s = t.to_string();
    for (k, v) in vars {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

/// Slash-Befehlsnamen: klein, ohne Leerzeichen, 1–32 Zeichen
pub fn befehl_name(n: &str) -> String {
    n.trim()
        .trim_start_matches('/')
        .to_lowercase()
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect()
}

fn avatar_url(user: &Value) -> String {
    let (id, av) = (p(user, "id"), p(user, "avatar"));
    if av.is_empty() {
        String::new()
    } else {
        format!("https://cdn.discordapp.com/avatars/{id}/{av}.png?size=256")
    }
}

fn user_args(a: &mut Args, user: &Value, member: &Value) {
    let name = user["global_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(user["username"].as_str().unwrap_or(""))
        .to_string();
    let anzeige = member["nick"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| name.clone());
    a.insert("user".into(), json!(anzeige));
    a.insert("userName".into(), json!(p(user, "username")));
    a.insert("userId".into(), json!(p(user, "id")));
    a.insert("userAvatar".into(), json!(avatar_url(user)));
    a.insert(
        "isBot".into(),
        json!(user["bot"].as_bool().unwrap_or(false)),
    );
    if let Some(r) = member["roles"].as_array() {
        a.insert("roleIds".into(), json!(r));
    }
}

/// Embed aus einfachen Feldern wie bei discord.send
fn embed_aus(v: &Value) -> Option<Value> {
    let (title, desc, image) = (p(v, "title"), p(v, "description"), p(v, "image"));
    if title.is_empty() && desc.is_empty() && image.is_empty() {
        return None;
    }
    let mut e = json!({});
    for (k, key) in [
        ("title", "title"),
        ("description", "description"),
        ("url", "url"),
    ] {
        let x = p(v, k);
        if !x.is_empty() {
            e[key] = json!(x);
        }
    }
    if !image.is_empty() {
        e["image"] = json!({ "url": image });
    }
    let thumb = p(v, "thumbnail");
    if !thumb.is_empty() {
        e["thumbnail"] = json!({ "url": thumb });
    }
    if let Ok(c) = u32::from_str_radix(p(v, "color").trim_start_matches('#'), 16) {
        e["color"] = json!(c);
    }
    Some(e)
}

impl Discord {
    pub fn config(&self) -> BotConfig {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn publish_status(&self) {
        let c = self.config();
        let z = self.z.lock().clone();
        self.core.set_status(
            "discord",
            json!({
                "enabled": c.enabled,
                "hasToken": !c.token.is_empty(),
                "connected": z.connected,
                "info": z.info,
                "botName": z.bot_name,
                "appId": z.app_id,
                "guildId": self.guild().unwrap_or_default(),
                "guilds": z.guilds.iter().map(|(id, n)| json!({"id": id, "name": n})).collect::<Vec<_>>(),
                "ohneInhalt": z.ohne_inhalt,
            }),
        );
    }

    fn set_info(&self, connected: bool, info: &str) {
        {
            let mut z = self.z.lock();
            z.connected = connected;
            z.info = info.to_string();
        }
        self.publish_status();
    }

    /// eingestellter oder erster Server
    fn guild(&self) -> Option<String> {
        let c = self.config();
        if !c.guild_id.trim().is_empty() {
            return Some(c.guild_id.trim().to_string());
        }
        let z = self.z.lock();
        z.guilds.first().map(|g| g.0.clone())
    }

    fn need_guild(&self) -> Result<String> {
        self.guild().ok_or_else(|| {
            anyhow!("Der Bot ist noch auf keinem Discord-Server (Einladungslink im Tab Community)")
        })
    }

    // ---------- REST ----------
    async fn api(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        self.api_anhang(method, path, body, None).await
    }

    /// wie api(), optional mit Dateianhang (dann ohne Wiederholung bei 429)
    async fn api_anhang(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
        mut anhang: Option<sb_core::files::DiscordAnhang>,
    ) -> Result<Value> {
        let token = self.config().token;
        if token.trim().is_empty() {
            bail!("Discord-Bot-Token fehlt (Tab Community → Discord-Bot)");
        }
        let full = format!("{}{path}", url("STREAMBOT_DISCORD_API", API));
        let anhang_war = anhang.as_ref().map(|_| ());
        for versuch in 0..3 {
            let mut rq = self
                .core
                .http
                .request(method.clone(), &full)
                .header("Authorization", format!("Bot {}", token.trim()))
                .header("User-Agent", "DiscordBot (streambot, 1.0)");
            if let Some(a) = anhang.take() {
                rq = rq.multipart(a.formular(body.clone().unwrap_or_else(|| json!({}))));
            } else if let Some(b) = &body {
                rq = rq.json(b);
            }
            let resp = rq.send().await?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if status.as_u16() == 429 && versuch < 2 && anhang_war.is_none() {
                let warte = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v["retry_after"].as_f64())
                    .unwrap_or(1.0)
                    .clamp(0.1, 10.0);
                tokio::time::sleep(Duration::from_secs_f64(warte)).await;
                continue;
            }
            if !status.is_success() {
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v["message"].as_str().map(String::from))
                    .unwrap_or_else(|| text.chars().take(300).collect());
                let tipp = match status.as_u16() {
                    401 => " (Token ungültig)",
                    403 => {
                        " (dem Bot fehlt die Berechtigung; bei Rollen muss die Bot-Rolle über der Rolle stehen)"
                    }
                    404 => " (nicht gefunden)",
                    _ => "",
                };
                bail!("Discord: {status} {msg}{tipp}");
            }
            return Ok(serde_json::from_str(&text).unwrap_or(Value::Null));
        }
        bail!("Discord: zu viele Anfragen")
    }

    /// Kanal-ID aus ID, „#name“ oder „name“
    async fn kanal_id(&self, k: &str) -> Result<String> {
        let k = k.trim().trim_start_matches('#');
        if k.is_empty() {
            bail!("Kanal fehlt");
        }
        if k.chars().all(|c| c.is_ascii_digit()) {
            return Ok(k.to_string());
        }
        let kanaele = self.kanaele().await?;
        kanaele
            .iter()
            .find(|(_, n, _)| n.eq_ignore_ascii_case(k))
            .map(|x| x.0.clone())
            .ok_or_else(|| anyhow!("Discord-Kanal „{k}“ nicht gefunden"))
    }

    async fn kanaele(&self) -> Result<Vec<(String, String, u64)>> {
        let g = self.need_guild()?;
        let v = self
            .api(reqwest::Method::GET, &format!("/guilds/{g}/channels"), None)
            .await?;
        let l: Vec<(String, String, u64)> = v
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| (p(c, "id"), p(c, "name"), c["type"].as_u64().unwrap_or(0)))
            .collect();
        self.z.lock().kanaele = l.clone();
        Ok(l)
    }

    async fn rollen(&self) -> Result<Vec<(String, String)>> {
        let g = self.need_guild()?;
        let v = self
            .api(reqwest::Method::GET, &format!("/guilds/{g}/roles"), None)
            .await?;
        let mut l: Vec<(String, String, i64)> = v
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| p(r, "name") != "@everyone" && !r["managed"].as_bool().unwrap_or(false))
            .map(|r| {
                (
                    p(r, "id"),
                    p(r, "name"),
                    r["position"].as_i64().unwrap_or(0),
                )
            })
            .collect();
        l.sort_by_key(|r| -r.2);
        let l: Vec<(String, String)> = l.into_iter().map(|r| (r.0, r.1)).collect();
        self.z.lock().rollen = l.clone();
        Ok(l)
    }

    async fn rolle_id(&self, r: &str) -> Result<String> {
        let r = r.trim().trim_start_matches('@');
        if r.chars().all(|c| c.is_ascii_digit()) && !r.is_empty() {
            return Ok(r.to_string());
        }
        self.rollen()
            .await?
            .into_iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(r))
            .map(|x| x.0)
            .ok_or_else(|| anyhow!("Discord-Rolle „{r}“ nicht gefunden"))
    }

    /// Nutzer-ID aus ID oder Name (Suche im Server)
    async fn nutzer_id(&self, u: &str) -> Result<String> {
        let u = u.trim().trim_start_matches('@');
        if u.is_empty() {
            bail!("Nutzer fehlt");
        }
        if u.chars().all(|c| c.is_ascii_digit()) {
            return Ok(u.to_string());
        }
        let g = self.need_guild()?;
        let q: String = u
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        let v = self
            .api(
                reqwest::Method::GET,
                &format!("/guilds/{g}/members/search?limit=100&query={q}"),
                None,
            )
            .await?;
        genauer_nutzer(v.as_array().map_or(&[], Vec::as_slice), u)
    }

    fn nachricht_body(v: &Value) -> Result<Value> {
        let mut body = json!({ "allowed_mentions": { "parse": ["users", "roles"] } });
        let content = p(v, "content");
        if !content.is_empty() {
            body["content"] = json!(content.chars().take(2000).collect::<String>());
        }
        if let Some(e) = embed_aus(v) {
            body["embeds"] = json!([e]);
        }
        if body.get("content").is_none() && body.get("embeds").is_none() && p(v, "file").is_empty()
        {
            bail!("Nichts zu senden (content, title/description oder file angeben)");
        }
        Ok(body)
    }

    pub async fn senden(&self, v: &Value) -> Result<Value> {
        let k = self.kanal_id(&p(v, "channel")).await?;
        let mut body = Self::nachricht_body(v)?;
        let antwort = p(v, "replyTo");
        if !antwort.is_empty() {
            body["message_reference"] =
                json!({ "message_id": antwort, "fail_if_not_exists": false });
        }
        let datei = p(v, "file");
        let anhang = if datei.is_empty() {
            None
        } else {
            Some(self.core.discord_anhang(&datei).await?)
        };
        let m = self
            .api_anhang(
                reqwest::Method::POST,
                &format!("/channels/{k}/messages"),
                Some(body),
                anhang,
            )
            .await?;
        Ok(json!({ "messageId": m["id"], "channelId": k }))
    }

    async fn rolle(&self, v: &Value, add: bool) -> Result<Value> {
        let g = self.need_guild()?;
        let u = self.nutzer_id(&p(v, "user")).await?;
        let r = self.rolle_id(&p(v, "role")).await?;
        let m = if add {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        self.api(m, &format!("/guilds/{g}/members/{u}/roles/{r}"), None)
            .await?;
        Ok(json!({ "userId": u, "roleId": r }))
    }

    // ---------- Slash-Befehle ----------
    async fn befehle_anmelden(&self) -> Result<usize> {
        let g = self.need_guild()?;
        let app = {
            let z = self.z.lock();
            z.app_id.clone()
        };
        if app.is_empty() {
            bail!("Bot ist nicht verbunden");
        }
        let l: Vec<Value> = self
            .config()
            .befehle
            .iter()
            .filter(|b| !befehl_name(&b.name).is_empty())
            .map(|b| {
                let mut c = json!({
                    "name": befehl_name(&b.name),
                    "type": 1,
                    "description": if b.beschreibung.trim().is_empty() { "Simulat-Streamer".to_string() } else { b.beschreibung.chars().take(100).collect() },
                });
                if b.eingabe {
                    c["options"] = json!([{ "type": 3, "name": "eingabe", "description": "Text", "required": false }]);
                }
                c
            })
            .collect();
        let n = l.len();
        self.api(
            reqwest::Method::PUT,
            &format!("/applications/{app}/guilds/{g}/commands"),
            Some(json!(l)),
        )
        .await?;
        Ok(n)
    }

    async fn interaktion(&self, d: &Value) {
        if d["type"].as_u64() != Some(2) {
            return;
        }
        let name = p(&d["data"], "name");
        let eingabe = d["data"]["options"]
            .as_array()
            .and_then(|o| o.iter().find(|x| x["name"] == "eingabe"))
            .map(|x| p(x, "value"))
            .unwrap_or_default();
        let member = &d["member"];
        let user = if member["user"].is_object() {
            &member["user"]
        } else {
            &d["user"]
        };
        let mut a = Args::new();
        user_args(&mut a, user, member);
        a.insert("command".into(), json!(name));
        a.insert("input".into(), json!(eingabe));
        a.insert("channelId".into(), json!(p(d, "channel_id")));
        a.insert("channelName".into(), json!(p(&d["channel"], "name")));
        let user_name = a
            .get("user")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let cfg = self.config();
        let antwort = cfg
            .befehle
            .iter()
            .find(|b| befehl_name(&b.name) == name)
            .map(|b| b.antwort.clone())
            .unwrap_or_default();
        let text = if antwort.trim().is_empty() {
            "✓".to_string()
        } else {
            fill(&antwort, &[("user", user_name), ("eingabe", eingabe)])
        };
        // Discord will die Antwort innerhalb von 3 s
        let r = self
            .core
            .http
            .post(format!(
                "{}/interactions/{}/{}/callback",
                url("STREAMBOT_DISCORD_API", API),
                p(d, "id"),
                p(d, "token")
            ))
            .json(&json!({ "type": 4, "data": { "content": text, "flags": 64 } }))
            .send()
            .await;
        if let Err(e) = r {
            tracing::warn!("Discord-Befehl /{name}: Antwort ging nicht raus: {e}");
        }
        self.emit("SlashCommand", a);
    }

    fn emit(&self, kind: &str, args: Args) {
        self.core.bus.publish(Event::new("Discord", kind, args));
    }

    fn kanal_name(&self, id: &str) -> String {
        self.z
            .lock()
            .kanaele
            .iter()
            .find(|k| k.0 == id)
            .map(|k| k.1.clone())
            .unwrap_or_default()
    }

    async fn ereignis(&self, t: &str, d: &Value) {
        let mine = self.guild();
        let fremd = |d: &Value| {
            let g = p(d, "guild_id");
            mine.as_deref().is_some_and(|m| !g.is_empty() && g != m)
        };
        match t {
            "READY" => {
                {
                    let mut z = self.z.lock();
                    z.bot_name = p(&d["user"], "username");
                    z.bot_id = p(&d["user"], "id");
                    z.app_id = p(&d["application"], "id");
                    z.guilds = d["guilds"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|g| (p(g, "id"), String::new()))
                        .collect();
                }
                let n = self.z.lock().bot_name.clone();
                tracing::info!("Discord-Bot verbunden als {n}");
                self.set_info(true, &format!("verbunden als {n}"));
            }
            "GUILD_CREATE" => {
                let (id, name) = (p(d, "id"), p(d, "name"));
                {
                    let mut z = self.z.lock();
                    match z.guilds.iter_mut().find(|g| g.0 == id) {
                        Some(g) => g.1 = name,
                        None => z.guilds.push((id.clone(), name)),
                    }
                }
                if self.guild().as_deref() == Some(id.as_str()) {
                    let kanaele: Vec<(String, String, u64)> = d["channels"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|c| (p(c, "id"), p(c, "name"), c["type"].as_u64().unwrap_or(0)))
                        .collect();
                    self.z.lock().kanaele = kanaele;
                    if !self.config().befehle.is_empty()
                        && let Err(e) = self.befehle_anmelden().await
                    {
                        tracing::warn!("Discord-Befehle anmelden: {e:#}");
                    }
                }
                self.publish_status();
            }
            "GUILD_DELETE" => {
                let id = p(d, "id");
                self.z.lock().guilds.retain(|g| g.0 != id);
                self.publish_status();
            }
            "MESSAGE_CREATE" => {
                if fremd(d) || p(d, "guild_id").is_empty() {
                    return;
                }
                let author = &d["author"];
                let ist_bot = author["bot"].as_bool().unwrap_or(false);
                if p(author, "id") == self.z.lock().bot_id || (ist_bot && self.config().ohne_bots) {
                    return;
                }
                let mut a = Args::new();
                user_args(&mut a, author, &d["member"]);
                let kanal = p(d, "channel_id");
                a.insert("message".into(), json!(p(d, "content")));
                a.insert("messageId".into(), json!(p(d, "id")));
                a.insert("channelId".into(), json!(kanal));
                a.insert("channelName".into(), json!(self.kanal_name(&kanal)));
                a.insert(
                    "attachments".into(),
                    json!(
                        d["attachments"]
                            .as_array()
                            .map(|l| l.iter().map(|x| p(x, "url")).collect::<Vec<_>>())
                            .unwrap_or_default()
                    ),
                );
                self.emit("Message", a);
            }
            "GUILD_MEMBER_ADD" | "GUILD_MEMBER_REMOVE" => {
                if fremd(d) {
                    return;
                }
                let mut a = Args::new();
                user_args(&mut a, &d["user"], d);
                self.emit(
                    if t == "GUILD_MEMBER_ADD" {
                        "MemberJoin"
                    } else {
                        "MemberLeave"
                    },
                    a,
                );
            }
            "INTERACTION_CREATE" => {
                if !fremd(d) {
                    self.interaktion(d).await;
                }
            }
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "CHANNEL_DELETE" => {
                let id = p(d, "id");
                let mut z = self.z.lock();
                z.kanaele.retain(|k| k.0 != id);
                if t != "CHANNEL_DELETE" {
                    z.kanaele
                        .push((id, p(d, "name"), d["type"].as_u64().unwrap_or(0)));
                }
            }
            _ => {}
        }
    }

    // ---------- Gateway ----------
    async fn run(&self, token: &str, intents: u64) -> Result<()> {
        let (ws, _) = tokio::time::timeout(
            Duration::from_secs(15),
            tokio_tungstenite::connect_async(url("STREAMBOT_DISCORD_GATEWAY", GATEWAY)),
        )
        .await
        .map_err(|_| anyhow!("Zeitüberschreitung beim Verbinden"))??;
        let (mut sink, mut stream) = ws.split();
        let mut seq: Option<u64> = None;
        let mut intervall = Duration::from_secs(40);
        let mut takt = tokio::time::interval(intervall);
        let mut ack = true;
        let mut hallo = false;
        loop {
            tokio::select! {
                _ = takt.tick(), if hallo => {
                    if !ack {
                        bail!("Discord antwortet nicht mehr");
                    }
                    ack = false;
                    sink.send(Message::Text(json!({"op": 1, "d": seq}).to_string().into())).await?;
                }
                msg = tokio::time::timeout(intervall * 2, stream.next()) => {
                    let msg = msg.map_err(|_| anyhow!("keine Daten von Discord"))?;
                    let Some(msg) = msg else { bail!("Verbindung zu Discord beendet") };
                    let text = match msg? {
                        Message::Text(t) => t.to_string(),
                        Message::Close(c) => {
                            let code = c.as_ref().map(|c| u16::from(c.code)).unwrap_or(0);
                            match code {
                                4004 => bail!("Discord lehnt den Token ab. Bitte den Bot-Token neu kopieren."),
                                4014 => return Err(anyhow!(ABSICHTEN)),
                                4013 => bail!("Discord: ungültige Intents"),
                                _ => bail!("Discord hat die Verbindung geschlossen ({code})"),
                            }
                        }
                        _ => continue,
                    };
                    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    if let Some(s) = v["s"].as_u64() {
                        seq = Some(s);
                    }
                    match v["op"].as_u64().unwrap_or(99) {
                        10 => {
                            let ms = v["d"]["heartbeat_interval"].as_u64().unwrap_or(41250);
                            intervall = Duration::from_millis(ms);
                            takt = tokio::time::interval_at(
                                tokio::time::Instant::now() + intervall.mul_f64(0.5),
                                intervall,
                            );
                            hallo = true;
                            let ident = json!({"op": 2, "d": {
                                "token": token,
                                "intents": intents,
                                "properties": {"os": "linux", "browser": "streambot", "device": "streambot"},
                            }});
                            sink.send(Message::Text(ident.to_string().into())).await?;
                        }
                        11 => ack = true,
                        1 => {
                            sink.send(Message::Text(json!({"op": 1, "d": seq}).to_string().into())).await?;
                        }
                        7 => bail!("Discord bittet um Neuverbindung"),
                        9 => bail!("Discord-Sitzung ungültig, verbinde neu"),
                        0 => {
                            let t = v["t"].as_str().unwrap_or("").to_string();
                            self.ereignis(&t, &v["d"]).await;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn spawn(self: &Arc<Self>) {
        let me = self.clone();
        self.core.spawn_task(async move {
            let mut backoff = 2u64;
            let mut intents = INTENTS_ALLE;
            loop {
                let cfg = me.config();
                if !cfg.enabled || cfg.token.trim().is_empty() {
                    me.set_info(
                        false,
                        if cfg.enabled {
                            "Token fehlt"
                        } else {
                            "ausgeschaltet"
                        },
                    );
                    me.restart.notified().await;
                    intents = INTENTS_ALLE;
                    continue;
                }
                me.set_info(false, "verbinde …");
                let started = std::time::Instant::now();
                let res = tokio::select! {
                    r = me.run(cfg.token.trim(), intents) => r,
                    _ = me.restart.notified() => { backoff = 0; intents = INTENTS_ALLE; Ok(()) }
                };
                if let Err(e) = &res {
                    let msg = format!("{e:#}");
                    if msg == ABSICHTEN && intents == INTENTS_ALLE {
                        // ohne die zwei Schalter weiter, nur eben ohne Nachrichtentext und Beitritte
                        tracing::warn!("Discord: {msg}");
                        intents = INTENTS_EINFACH;
                        me.z.lock().ohne_inhalt = true;
                        backoff = 0;
                    } else {
                        tracing::warn!("Discord: {msg}");
                        me.set_info(false, &msg);
                    }
                }
                if intents == INTENTS_ALLE {
                    me.z.lock().ohne_inhalt = false;
                }
                if started.elapsed() > Duration::from_secs(60) {
                    backoff = 0;
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(backoff.max(1))) => {}
                    _ = me.restart.notified() => { backoff = 0; intents = INTENTS_ALLE; }
                }
                backoff = (backoff * 2).clamp(2, 120);
            }
        });
    }
}

const ABSICHTEN: &str = "Im Discord Developer Portal sind beim Bot „Server Members Intent“ und „Message Content Intent“ nicht eingeschaltet. Der Bot läuft ohne sie weiter, sieht dann aber keinen Nachrichtentext und keine neuen Mitglieder.";

pub fn start(core: &CoreRef) -> Arc<Discord> {
    let d = Arc::new(Discord {
        core: core.clone(),
        z: Mutex::new(Zustand::default()),
        restart: Notify::new(),
    });
    d.publish_status();
    register_ops(core, &d);
    d.spawn();
    d
}

fn register_ops(core: &CoreRef, d: &Arc<Discord>) {
    op!(
        core,
        d,
        "discordBot.status",
        "Status des Discord-Bots.",
        |m, _v| {
            m.publish_status();
            let mut s = m
                .core
                .status()
                .get("discord")
                .cloned()
                .unwrap_or(Value::Null);
            let c = m.config();
            s["guildIdSetting"] = json!(c.guild_id);
            s["ohneBots"] = json!(c.ohne_bots);
            s["befehle"] = json!(c.befehle);
            Ok(s)
        }
    );
    op!(
        core,
        d,
        "discordBot.configure",
        "Discord-Bot einstellen. {enabled?, token?, guildId?, ohneBots?, befehle?}",
        |m, v| {
            let mut c = m.config();
            let alt = (c.enabled, c.token.clone());
            if let Some(e) = v["enabled"].as_bool() {
                c.enabled = e;
            }
            if let Some(t) = v["token"].as_str() {
                c.token = t.trim().trim_start_matches("Bot ").trim().to_string();
            }
            if let Some(g) = v["guildId"].as_str() {
                c.guild_id = g.trim().to_string();
            }
            if let Some(b) = v["ohneBots"].as_bool() {
                c.ohne_bots = b;
            }
            let neue_befehle = v.get("befehle").is_some();
            if let Some(b) = v.get("befehle") {
                c.befehle = serde_json::from_value(b.clone())?;
                for x in &mut c.befehle {
                    x.name = befehl_name(&x.name);
                }
                c.befehle.retain(|x| !x.name.is_empty());
            }
            m.core.store.set_setting(SETTINGS_KEY, &c)?;
            if alt != (c.enabled, c.token.clone()) {
                m.restart.notify_waiters();
                m.restart.notify_one();
            }
            let mut hinweis = Value::Null;
            if neue_befehle && m.z.lock().connected {
                hinweis = match m.befehle_anmelden().await {
                    Ok(n) => json!(format!("{n} Befehl(e) bei Discord angemeldet")),
                    Err(e) => json!(format!("Befehle: {e:#}")),
                };
            }
            m.publish_status();
            Ok(json!({ "ok": true, "hinweis": hinweis }))
        }
    );
    op!(
        core,
        d,
        "discordBot.invite",
        "Einladungslink für den Bot.",
        |m, _v| {
            let app = m.z.lock().app_id.clone();
            if app.is_empty() {
                bail!("Erst den Bot verbinden, dann gibt es den Link");
            }
            // Kanäle ansehen, Nachrichten senden/verwalten, Links einbetten, Verlauf lesen, Reaktionen, Rollen verwalten, Slash-Befehle
            Ok(
                json!({ "url": format!("https://discord.com/oauth2/authorize?client_id={app}&scope=bot%20applications.commands&permissions=268528704") }),
            )
        }
    );
    op!(
        core,
        d,
        "discordBot.channels",
        "Textkanäle des Discord-Servers.",
        |m, _v| {
            let l = m.kanaele().await?;
            Ok(json!(
                l.into_iter()
                    .filter(|k| matches!(k.2, 0 | 5))
                    .map(|k| json!({"id": k.0, "name": k.1}))
                    .collect::<Vec<_>>()
            ))
        }
    );
    op!(
        core,
        d,
        "discordBot.roles",
        "Rollen des Discord-Servers.",
        |m, _v| {
            Ok(json!(
                m.rollen()
                    .await?
                    .into_iter()
                    .map(|r| json!({"id": r.0, "name": r.1}))
                    .collect::<Vec<_>>()
            ))
        }
    );
    op!(
        core,
        d,
        "discord.botSend",
        "Nachricht als Bot in einen Kanal. {channel (Name oder ID), content?, title?, description?, url?, color?, image?, thumbnail?, file? (Bild aus dem Dateiordner), replyTo?} Ergebnis: messageId",
        |m, v| m.senden(&v).await
    );
    op!(
        core,
        d,
        "discord.botEdit",
        "Nachricht des Bots ändern. {channel, messageId, content?, title?, description?, url?, color?, image?}",
        |m, v| {
            let k = m.kanal_id(&p(&v, "channel")).await?;
            let id = p(&v, "messageId");
            if id.is_empty() {
                bail!("messageId fehlt");
            }
            let body = Discord::nachricht_body(&v)?;
            m.api(
                reqwest::Method::PATCH,
                &format!("/channels/{k}/messages/{id}"),
                Some(body),
            )
            .await?;
            Ok(json!({ "messageId": id }))
        }
    );
    op!(
        core,
        d,
        "discord.botDelete",
        "Nachricht im Kanal löschen. {channel, messageId}",
        |m, v| {
            let k = m.kanal_id(&p(&v, "channel")).await?;
            m.api(
                reqwest::Method::DELETE,
                &format!("/channels/{k}/messages/{}", p(&v, "messageId")),
                None,
            )
            .await?;
            Ok(Value::Null)
        }
    );
    op!(
        core,
        d,
        "discord.addRole",
        "Discord-Rolle vergeben. {user (Name oder ID), role (Name oder ID)}",
        |m, v| m.rolle(&v, true).await
    );
    op!(
        core,
        d,
        "discord.removeRole",
        "Discord-Rolle wegnehmen. {user (Name oder ID), role (Name oder ID)}",
        |m, v| m.rolle(&v, false).await
    );
    op!(
        core,
        d,
        "discord.react",
        "Reaktion an eine Nachricht hängen. {channel, messageId, emoji}",
        |m, v| {
            let k = m.kanal_id(&p(&v, "channel")).await?;
            let e: String = p(&v, "emoji")
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || b == b':' || b == b'_' {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect();
            m.api(
                reqwest::Method::PUT,
                &format!(
                    "/channels/{k}/messages/{}/reactions/{e}/@me",
                    p(&v, "messageId")
                ),
                None,
            )
            .await?;
            Ok(Value::Null)
        }
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nutzer_nur_genau() {
        let m = |id: &str, name: &str, anzeige: &str| json!({ "user": { "id": id, "username": name, "global_name": anzeige } });
        let l = [
            m("1", "maxi", "Max"),
            m("2", "anna", "Zoë"),
            m("3", "ben", "Zwilling"),
            m("4", "tom", "Zwilling"),
        ];
        assert_eq!(genauer_nutzer(&l, "Maxi").unwrap(), "1");
        assert_eq!(genauer_nutzer(&l, "ZOË").unwrap(), "2");
        assert!(genauer_nutzer(&l, "ma").is_err());
        assert!(genauer_nutzer(&l, "Zwilling").is_err());
    }

    #[test]
    fn befehlsnamen() {
        assert_eq!(befehl_name("/Clip"), "clip");
        assert_eq!(befehl_name("mein befehl!"), "mein-befehl");
    }

    #[test]
    fn embed() {
        assert!(embed_aus(&json!({"content": "x"})).is_none());
        let e = embed_aus(&json!({"title": "T", "color": "#ff0000"})).unwrap();
        assert_eq!(e["color"], 0xff0000);
    }
}
