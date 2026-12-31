//! Community-Funktionen: Zuschauerpunkte, Zitate, Discord-Webhooks und Nutzergruppen.

pub mod aktivitaeten;
pub mod auswertung;
mod config;
mod credits;
pub mod follower;
pub mod meldungen;
mod offline;
mod schutz;
mod stimme;
mod vorlesen;
pub mod zaehler;

use anyhow::{Result, anyhow, bail};
pub use config::*;
pub use credits::Credits;
use parking_lot::Mutex;
use sb_core::community::{ViewerDelta, norm_login};
use sb_core::gemeinsam::Was;
use sb_core::util::{p, value_to_text};
use sb_core::{CoreRef, Event};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) const SETTINGS_KEY: &str = "community";

/// mitgelieferte Action „Spielautomat“ (scripts/import-bauen.mjs)
const SPIELAUTOMAT: &str = "11111111-0000-4000-8000-000000000010";

pub struct Community {
    core: CoreRef,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    live: bool,
    /// letzte Punkte für eine Nachricht je Nutzer
    message_points: HashMap<String, Instant>,
    /// zuletzt im Chat aktiv: Login -> (Zeit, ID, Anzeigename)
    active: HashMap<String, (Instant, String, String)>,
    /// Abklingzeit der eingebauten Befehle je Befehl
    command_used: HashMap<String, Instant>,
    minutes_since_payout: u32,
    /// Abspann-Credits seit Streamstart (None = noch nicht aus der Datenbank geladen)
    credits: Option<Credits>,
    offline: offline::Stand,
}

fn num(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(|x| {
        x.as_i64()
            .or_else(|| x.as_f64().map(|f| f as i64))
            .or_else(|| x.as_str()?.trim().parse().ok())
    })
}

/// Ersetzt `{name}`-Platzhalter in Antworttexten.
const LIVE_NACHRICHT: &str = "community.liveNachricht";
/// Sekunden nach StreamOffline, bevor die Meldung geändert wird
const LIVE_ENDE_WARTEN: u64 = 180;

/// zuletzt gesendete Live-Meldung (zum späteren Ändern)
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct LiveNachricht {
    webhook: String,
    id: String,
    start: i64,
    beendet: bool,
    vars: Vec<(String, String)>,
    live: Value,
}

fn fill(template: &str, vars: &[(&str, String)]) -> String {
    let mut s = template.to_string();
    for (k, v) in vars {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

impl Community {
    pub fn config(&self) -> CommunityConfig {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn set_config(&self, c: &CommunityConfig) -> Result<()> {
        self.core.store.set_setting(SETTINGS_KEY, c)
    }

    /// Schreibt in den Chat, aus dem der Befehl kam (`twitch`, `youtube` oder `kick`).
    async fn say(&self, plattform: &str, msg: &str) {
        self.say_von("Community-Befehle", plattform, msg).await;
    }

    async fn say_von(&self, von: &str, plattform: &str, msg: &str) {
        if msg.trim().is_empty() {
            return;
        }
        if let Err(e) = self
            .core
            .call_op(
                &format!("{plattform}.sendMessage"),
                json!({ "message": msg, "__von": { "action": von } }),
            )
            .await
        {
            tracing::warn!("Antwort im Chat nicht möglich ({msg}): {e:#}");
        }
    }

    /// Solange der Spielautomat eingeschaltet ist, gibt es keine Punkte für Abos, Bits und Spenden:
    /// Was man dort setzt, darf man nicht mit Geld kaufen können.
    fn geld_boni_aus(&self) -> bool {
        self.core
            .store
            .find_action(SPIELAUTOMAT)
            .is_some_and(|a| a.enabled)
    }

    /// Einstellungen für die Weboberfläche; `geldBoniAus` blendet dort die Boni aus.
    fn config_json(&self) -> Value {
        let mut v = json!(self.config());
        v["geldBoniAus"] = json!(self.geld_boni_aus());
        v
    }

    fn points_allowed(&self, cfg: &PointsConfig) -> bool {
        cfg.enabled && (!cfg.only_live || self.state.lock().live)
    }

    fn add_points(&self, login: &str, user_id: &str, display: &str, points: i64, messages: i64) {
        if login.is_empty() || (points == 0 && messages == 0) {
            return;
        }
        let d = ViewerDelta {
            user_id,
            display,
            points,
            messages,
            ..Default::default()
        };
        if let Err(e) = self.core.store.viewer_change(login, d) {
            tracing::warn!("Punkte für {login}: {e:#}");
        }
    }

    // ---------- Credits ----------
    fn with_credits<R>(&self, f: impl FnOnce(&mut Credits) -> (R, bool)) -> R {
        let mut st = self.state.lock();
        let c = st.credits.get_or_insert_with(|| {
            self.core
                .store
                .setting(credits::SETTINGS_KEY)
                .unwrap_or_default()
        });
        let (r, geaendert) = f(c);
        if geaendert && let Err(e) = self.core.store.set_setting(credits::SETTINGS_KEY, &*c) {
            tracing::warn!("Credits speichern: {e:#}");
        }
        r
    }

    // ---------- Ereignisse ----------
    async fn on_event(self: &Arc<Self>, ev: &Event) {
        if ev.source == "Twitch" && ev.kind == "StreamOnline" {
            // neuer Stream = neuer Abspann
            self.with_credits(|c| {
                *c = Credits::default();
                ((), true)
            });
        } else {
            self.with_credits(|c| ((), c.on_event(ev)));
        }
        self.state.lock().offline.ereignis(ev);
        let cfg = self.config();
        let a = &ev.args;
        let arg = |k: &str| a.get(k).map(value_to_text).unwrap_or_default();
        match (ev.source.as_str(), ev.kind.as_str()) {
            ("Twitch", "StreamOnline") => {
                self.state.lock().live = true;
                let me = self.clone();
                self.core.spawn_task(async move {
                    let _ = me.live_notification(false).await;
                });
            }
            ("Twitch", "StreamOffline") => {
                self.state.lock().live = false;
                let me = self.clone();
                self.core.spawn_task(async move {
                    // kurze Aussetzer abwarten
                    tokio::time::sleep(Duration::from_secs(LIVE_ENDE_WARTEN)).await;
                    if !me.state.lock().live
                        && let Err(e) = me.live_ende(false).await
                    {
                        tracing::warn!("Discord-Live-Meldung ändern: {e:#}");
                    }
                });
            }
            _ if ev.is_echo() => {}
            _ if ev.is_chat() => {
                let (login, id, display) =
                    (norm_login(&arg("userName")), arg("userId"), arg("user"));
                if login.is_empty() {
                    return;
                }
                let punkte = ev.darf(Was::Punkte);
                let give = punkte && {
                    let mut st = self.state.lock();
                    let cd = Duration::from_secs(cfg.points.message_cooldown.max(0) as u64);
                    // Abgelaufenes wegräumen, sonst wachsen die Listen mit jedem Zuschauer
                    if st.message_points.len() > 1000 {
                        st.message_points.retain(|_, t| t.elapsed() < cd);
                    }
                    if st.active.len() > 1000 {
                        let da = Duration::from_secs(cfg.points.active_minutes.max(1) as u64 * 60);
                        st.active.retain(|_, (t, _, _)| t.elapsed() < da);
                    }
                    st.active
                        .insert(login.clone(), (Instant::now(), id.clone(), display.clone()));
                    let ok = st
                        .message_points
                        .get(&login)
                        .is_none_or(|t| t.elapsed() >= cd);
                    if ok {
                        st.message_points.insert(login.clone(), Instant::now());
                    }
                    ok
                };
                let pts = if give && self.points_allowed(&cfg.points) {
                    cfg.points.per_message
                } else {
                    0
                };
                // Nachrichten zählen immer (auch offline), Punkte nur nach Einstellung
                if punkte {
                    self.add_points(&login, &id, &display, pts, 1);
                }
                if !ev.darf(Was::Befehle) {
                    return;
                }
                let role = a.get("role").and_then(|r| r.as_i64()).unwrap_or(1);
                self.chat_command(
                    &cfg,
                    &ev.source.to_lowercase(),
                    &arg("message"),
                    &login,
                    &display,
                    role,
                )
                .await;
                self.offline_chat(ev, &login, &display);
            }
            ("Twitch" | "YouTube" | "Kick", kind) => {
                let pc = &cfg.points;
                if !self.points_allowed(pc) {
                    return;
                }
                let bonus = match kind {
                    "Follow" => pc.bonus_follow,
                    "Sub" | "ReSub" | "NewSponsor" | "MemberMileStone" | "Subscription"
                    | "Resubscription" => pc.bonus_sub,
                    "GiftSub" | "GiftSubscription" => pc.bonus_gift_sub,
                    "GiftBomb" | "MassGiftSubscription" | "MembershipGift" => {
                        pc.bonus_gift_sub * a.get("gifts").and_then(|g| g.as_i64()).unwrap_or(1)
                    }
                    "Cheer" => {
                        pc.bonus_cheer_per_100 * a.get("bits").and_then(|b| b.as_i64()).unwrap_or(0)
                            / 100
                    }
                    "Raid" => pc.bonus_raid,
                    _ => 0,
                };
                if !matches!(kind, "Follow" | "Raid") && self.geld_boni_aus() {
                    return;
                }
                if bonus != 0
                    && !a
                        .get("anonymous")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false)
                {
                    self.add_points(
                        &norm_login(&arg("userName")),
                        &arg("userId"),
                        &arg("user"),
                        bonus,
                        0,
                    );
                }
            }
            ("StreamElements", "Tip")
            | ("Streamlabs", "Donation")
            | ("Kofi", _)
            | ("PayPal", "Donation") => {
                // Spenden: Punkte pro ganzem Betrag (der Name muss zum Twitch-Namen passen)
                let pc = &cfg.points;
                let betrag = a.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let bonus = (pc.bonus_donation_per_unit as f64 * betrag).floor() as i64;
                if bonus > 0 && pc.enabled && !self.geld_boni_aus() {
                    self.add_points(&norm_login(&arg("user")), "", &arg("user"), bonus, 0);
                }
            }
            _ => {}
        }
    }

    // ---------- Eingebaute Chatbefehle ----------
    fn cooldown_ok(&self, cmd: &str, secs: i64) -> bool {
        let mut st = self.state.lock();
        let ok = st
            .command_used
            .get(cmd)
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(secs.max(0) as u64));
        if ok {
            if st.command_used.len() > 1000 {
                let tag = Duration::from_secs(24 * 3600);
                st.command_used.retain(|_, t| t.elapsed() < tag);
            }
            st.command_used.insert(cmd.to_string(), Instant::now());
        }
        ok
    }

    async fn chat_command(
        &self,
        cfg: &CommunityConfig,
        plattform: &str,
        message: &str,
        login: &str,
        display: &str,
        role: i64,
    ) {
        let mut words = message.split_whitespace();
        let Some(first) = words.next() else { return };
        let first = first.to_lowercase();
        let rest: Vec<&str> = words.collect();
        let is = |c: &str| !c.trim().is_empty() && c.trim().eq_ignore_ascii_case(&first);
        let pc = &cfg.points;
        if pc.enabled && is(&pc.command_points) {
            let target = rest
                .first()
                .map(|t| norm_login(t))
                .unwrap_or_else(|| login.to_string());
            if !self.cooldown_ok(&format!("p:{target}"), 10) {
                return;
            }
            let v = self.core.store.viewer(&target).ok().flatten();
            let rank = self.core.store.viewer_rank(&target).unwrap_or(0);
            let name = v.as_ref().map(|v| v.display.clone()).unwrap_or_else(|| {
                if target == login {
                    display.to_string()
                } else {
                    target.clone()
                }
            });
            let msg = fill(
                &pc.reply_points,
                &[
                    ("user", name),
                    (
                        "punkte",
                        v.as_ref().map(|v| v.points).unwrap_or(0).to_string(),
                    ),
                    ("name", pc.name.clone()),
                    ("platz", rank.to_string()),
                    (
                        "minuten",
                        v.as_ref().map(|v| v.minutes).unwrap_or(0).to_string(),
                    ),
                    (
                        "stunden",
                        format!(
                            "{:.1}",
                            v.as_ref().map(|v| v.minutes).unwrap_or(0) as f64 / 60.0
                        ),
                    ),
                ],
            );
            self.say(plattform, &msg).await;
        } else if pc.enabled && is(&pc.command_top) {
            if !self.cooldown_ok("top", 30) {
                return;
            }
            let n = pc.top_count.clamp(1, 10) as usize;
            let list = self.core.store.viewers("", "points", n).unwrap_or_default();
            let text = list
                .iter()
                .enumerate()
                .map(|(i, v)| format!("{}. {} ({})", i + 1, v.display, v.points))
                .collect::<Vec<_>>()
                .join(", ");
            self.say(
                plattform,
                &fill(
                    &pc.reply_top,
                    &[
                        ("anzahl", n.to_string()),
                        ("liste", text),
                        ("name", pc.name.clone()),
                    ],
                ),
            )
            .await;
        } else if cfg.quotes.enabled && is(&cfg.quotes.command) {
            let qc = &cfg.quotes;
            let sub = rest.first().map(|s| s.to_lowercase()).unwrap_or_default();
            let may_edit = role >= qc.edit_role;
            if matches!(sub.as_str(), "add" | "neu" | "+") && rest.len() > 1 {
                if !may_edit {
                    return;
                }
                let text = rest[1..].join(" ");
                // „Text“ - Autor  →  Autor abtrennen
                let (text, author) = match text
                    .rsplit_once(" - ")
                    .or_else(|| text.rsplit_once(" – "))
                {
                    Some((t, a)) if !a.trim().is_empty() && a.split_whitespace().count() <= 3 => {
                        (t.to_string(), a.trim().to_string())
                    }
                    _ => (text.clone(), self.broadcaster_name()),
                };
                let text = text.trim().trim_matches(['"', '„', '“', '”']).to_string();
                let game = self.current_game().await;
                match self.core.store.quote_add(&text, &author, &game, login) {
                    Ok(q) => {
                        self.say(
                            plattform,
                            &fill(
                                &qc.reply_added,
                                &[("id", q.id.to_string()), ("text", q.text)],
                            ),
                        )
                        .await
                    }
                    Err(e) => tracing::warn!("Zitat speichern: {e:#}"),
                }
            } else if matches!(sub.as_str(), "del" | "delete" | "löschen" | "-") && rest.len() > 1
            {
                if !may_edit {
                    return;
                }
                if let Ok(id) = rest[1].trim_start_matches('#').parse::<i64>()
                    && self.core.store.quote_delete(id).unwrap_or(false)
                {
                    self.say(plattform, &format!("Zitat #{id} gelöscht.")).await;
                }
            } else {
                if !self.cooldown_ok("zitat", qc.cooldown) {
                    return;
                }
                let q = match rest.first().map(|s| s.trim_start_matches('#')) {
                    Some(n) if n.parse::<i64>().is_ok() => {
                        self.core.store.quote(n.parse().unwrap()).ok().flatten()
                    }
                    Some(_) => self.core.store.quote_random(&rest.join(" ")).ok().flatten(),
                    None => self.core.store.quote_random("").ok().flatten(),
                };
                match q {
                    Some(q) => self.say(plattform, &quote_text(&qc.reply_quote, &q)).await,
                    None => self.say(plattform, "Kein Zitat gefunden.").await,
                }
            }
        }
    }

    fn broadcaster_name(&self) -> String {
        self.core
            .status()
            .get("twitch")
            .and_then(|t| t.get("broadcaster"))
            .and_then(|b| b.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or_default()
            .to_string()
    }

    async fn broadcaster_id(&self) -> Option<String> {
        let st = self.core.call_op("twitch.status", json!({})).await.ok()?;
        st["broadcaster"]["id"].as_str().map(String::from)
    }

    async fn helix(&self, path: &str, query: Value) -> Result<Value> {
        self.core
            .call_op(
                "twitch.helix",
                json!({ "method": "GET", "path": path, "query": query }),
            )
            .await
    }

    /// Angaben zum laufenden Stream, `None` = offline. Fehler = nicht zu ermitteln.
    async fn stream_abfragen(&self) -> Result<Option<Value>> {
        let id = self
            .broadcaster_id()
            .await
            .ok_or_else(|| anyhow!("Twitch ist nicht verbunden"))?;
        let r = self.helix("/streams", json!({ "user_id": id })).await?;
        Ok(r["data"].get(0).cloned())
    }

    async fn stream_info(&self) -> Option<Value> {
        self.stream_abfragen().await.ok().flatten()
    }

    async fn current_game(&self) -> String {
        let Some(id) = self.broadcaster_id().await else {
            return String::new();
        };
        self.helix("/channels", json!({ "broadcaster_id": id }))
            .await
            .ok()
            .and_then(|r| r["data"][0]["game_name"].as_str().map(String::from))
            .unwrap_or_default()
    }

    // ---------- Zuschauzeit und Punkte im Takt ----------
    async fn minute_tick(&self) {
        let cfg = self.config();
        let pc = &cfg.points;
        let live = self.state.lock().live;
        if pc.only_live && !live {
            return;
        }
        // Wer ist da? Am besten die Chatterliste von Twitch, sonst wer zuletzt geschrieben hat.
        let mut present: Vec<(String, String, String)> = Vec::new();
        if live && let Some(id) = self.broadcaster_id().await {
            let r = self
                .helix(
                    "/chat/chatters",
                    json!({ "broadcaster_id": id, "moderator_id": id, "first": 1000 }),
                )
                .await;
            if let Ok(r) = r {
                for c in r["data"].as_array().into_iter().flatten() {
                    present.push((p(c, "user_login"), p(c, "user_id"), p(c, "user_name")));
                }
            }
        }
        if present.is_empty() {
            let limit = Duration::from_secs(pc.active_minutes.max(1) as u64 * 60);
            let mut st = self.state.lock();
            st.active.retain(|_, (t, _, _)| t.elapsed() < limit);
            present = st
                .active
                .iter()
                .map(|(l, (_, id, d))| (l.clone(), id.clone(), d.clone()))
                .collect();
        }
        let payout = {
            let mut st = self.state.lock();
            st.minutes_since_payout += 1;
            if st.minutes_since_payout >= pc.interval_minutes.max(1) as u32 {
                st.minutes_since_payout = 0;
                true
            } else {
                false
            }
        };
        let pts = if payout && pc.enabled {
            pc.per_interval
        } else {
            0
        };
        for (login, id, display) in present {
            let d = ViewerDelta {
                user_id: &id,
                display: &display,
                points: pts,
                minutes: 1,
                ..Default::default()
            };
            if let Err(e) = self.core.store.viewer_change(&login, d) {
                tracing::warn!("Zuschauzeit {login}: {e:#}");
            }
        }
    }

    // ---------- Discord ----------
    fn webhook_url(&self, cfg: &DiscordConfig, name_or_url: &str) -> Result<String> {
        let n = name_or_url.trim();
        // direkt angegebene URL (http nur für lokale Tests)
        if n.starts_with("https://")
            || n.starts_with("http://127.0.0.1")
            || n.starts_with("http://localhost")
        {
            self.core.url_erlaubt(n)?;
            return Ok(n.to_string());
        }
        let url = cfg
            .webhooks
            .iter()
            .find(|w| w.name.eq_ignore_ascii_case(n) || (n.is_empty() && !w.url.is_empty()))
            .map(|w| w.url.clone())
            .ok_or_else(|| anyhow!("Discord-Webhook „{n}“ ist nicht eingerichtet"))?;
        self.core.url_erlaubt(&url)?;
        Ok(url)
    }

    pub async fn discord_send(&self, v: &Value) -> Result<Value> {
        let cfg = self.config().discord;
        let url = self.webhook_url(&cfg, &p(v, "webhook"))?;
        // @everyone und @here nur, wenn der Streamer das selbst so geschrieben hat, nicht aus
        // eingesetztem Zuschauertext
        let mut parse = vec!["users", "roles"];
        if v["everyone"] == true {
            parse.push("everyone");
        }
        let mut body = json!({ "allowed_mentions": { "parse": parse } });
        for (k, key) in [
            ("content", "content"),
            ("username", "username"),
            ("avatarUrl", "avatar_url"),
        ] {
            let x = p(v, k);
            if !x.is_empty() {
                body[key] = json!(x.chars().take(2000).collect::<String>());
            }
        }
        let (title, desc, link, image) = (
            p(v, "title"),
            p(v, "description"),
            p(v, "url"),
            p(v, "image"),
        );
        if !(title.is_empty() && desc.is_empty() && image.is_empty()) {
            let mut e = json!({});
            if !title.is_empty() {
                e["title"] = json!(title);
            }
            if !desc.is_empty() {
                e["description"] = json!(desc);
            }
            if !link.is_empty() {
                e["url"] = json!(link);
            }
            if !image.is_empty() {
                e["image"] = json!({ "url": image });
            }
            let thumb = p(v, "thumbnail");
            if !thumb.is_empty() {
                e["thumbnail"] = json!({ "url": thumb });
            }
            let color = p(v, "color").trim_start_matches('#').to_string();
            if let Ok(c) = u32::from_str_radix(&color, 16) {
                e["color"] = json!(c);
            }
            body["embeds"] = json!([e]);
        }
        let datei = p(v, "file");
        if body.get("content").is_none() && body.get("embeds").is_none() && datei.is_empty() {
            bail!("Nichts zu senden (content, title/description oder file angeben)");
        }
        let rq = self.core.http.post(&url).query(&[("wait", "true")]);
        let rq = if datei.is_empty() {
            rq.json(&body)
        } else {
            rq.multipart(self.core.discord_anhang(&datei).await?.formular(body))
        };
        let resp = rq.send().await?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            bail!(
                "Discord: {status} {}",
                text.chars().take(300).collect::<String>()
            );
        }
        Ok(serde_json::from_str::<Value>(&text)
            .map(|m| json!({ "id": m["id"] }))
            .unwrap_or(Value::Null))
    }

    /// Live-Meldung an Discord. `test`: auch wenn ausgeschaltet bzw. gerade schon gemeldet.
    pub async fn live_notification(&self, test: bool) -> Result<Value> {
        let cfg = self.config();
        let live = &cfg.discord.live;
        if !test {
            if !live.enabled {
                return Ok(Value::Null);
            }
            // nicht doppelt melden, wenn der Stream kurz weg war
            let last: Option<i64> = self.core.store.setting("community.lastLiveNotify");
            let now = chrono::Utc::now().timestamp();
            if last.is_some_and(|l| now - l < 30 * 60) {
                // Stream war nur kurz weg: schon geänderte Meldung wieder auf „live“
                if let Some(mut m) = self.core.store.setting::<LiveNachricht>(LIVE_NACHRICHT)
                    && m.beendet
                {
                    m.beendet = false;
                    let _ = self.webhook_bearbeiten(&m, &m.live.clone()).await;
                    let _ = self.core.store.set_setting(LIVE_NACHRICHT, &m);
                }
                return Ok(Value::Null);
            }
            self.core
                .store
                .set_setting("community.lastLiveNotify", &now)?;
            // Twitch braucht nach „online“ einen Moment, bis Titel und Vorschaubild da sind
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
        let info = self.stream_info().await.unwrap_or(Value::Null);
        let login = info["user_login"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| {
                self.core
                    .status()
                    .get("twitch")
                    .and_then(|t| t["broadcaster"]["login"].as_str().map(String::from))
                    .unwrap_or_default()
            });
        let name = info["user_name"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| self.broadcaster_name());
        let title = info["title"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| "Test-Meldung".into());
        let game = info["game_name"].as_str().unwrap_or("").to_string();
        let url = format!("https://twitch.tv/{login}");
        let vars = [
            ("name", name.clone()),
            ("titel", title.clone()),
            ("spiel", game.clone()),
            ("url", url.clone()),
            ("login", login.clone()),
        ];
        let mut msg = json!({ "webhook": live.webhook, "content": fill(&live.message, &vars), "everyone": true });
        if live.embed {
            let thumb = info["thumbnail_url"]
                .as_str()
                .unwrap_or("")
                .replace("{width}", "1280")
                .replace("{height}", "720");
            msg["title"] = json!(title);
            msg["url"] = json!(url);
            msg["description"] = json!(if game.is_empty() {
                format!("{name} ist live")
            } else {
                format!("{name} spielt {game}")
            });
            msg["color"] = json!("9146FF");
            if !thumb.is_empty() {
                msg["image"] = json!(format!("{thumb}?t={}", chrono::Utc::now().timestamp()));
            }
        }
        let r = self.discord_send(&msg).await;
        match &r {
            Err(e) => tracing::warn!("Discord-Live-Meldung: {e:#}"),
            Ok(v) => {
                let id = v["id"].as_str().unwrap_or("").to_string();
                if !id.is_empty() {
                    let m = LiveNachricht {
                        webhook: live.webhook.clone(),
                        id,
                        start: chrono::Utc::now().timestamp(),
                        beendet: false,
                        vars: vars
                            .iter()
                            .map(|(k, v)| (k.to_string(), v.clone()))
                            .collect(),
                        live: msg.clone(),
                    };
                    let _ = self.core.store.set_setting(LIVE_NACHRICHT, &m);
                }
            }
        }
        r
    }

    async fn webhook_bearbeiten(&self, m: &LiveNachricht, v: &Value) -> Result<()> {
        let url = self.webhook_url(&self.config().discord, &m.webhook)?;
        let mut body = json!({ "content": p(v, "content") });
        let (title, desc, image) = (p(v, "title"), p(v, "description"), p(v, "image"));
        if title.is_empty() && desc.is_empty() {
            body["embeds"] = json!([]);
        } else {
            let mut e = json!({ "title": title, "description": desc, "url": p(v, "url") });
            if !image.is_empty() {
                e["image"] = json!({ "url": image });
            }
            if let Ok(c) = u32::from_str_radix(p(v, "color").trim_start_matches('#'), 16) {
                e["color"] = json!(c);
            }
            body["embeds"] = json!([e]);
        }
        let resp = self
            .core
            .http
            .patch(format!("{url}/messages/{}", m.id))
            .json(&body)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let t = resp.text().await.unwrap_or_default();
            bail!(
                "Discord: {status} {}",
                t.chars().take(300).collect::<String>()
            );
        }
        Ok(())
    }

    /// Live-Meldung nach dem Stream auf „vorbei“ ändern. `test`: auch wenn ausgeschaltet.
    pub async fn live_ende(&self, test: bool) -> Result<Value> {
        let cfg = self.config();
        let live = &cfg.discord.live;
        if !test && !live.ende_aendern {
            return Ok(Value::Null);
        }
        let Some(mut m) = self.core.store.setting::<LiveNachricht>(LIVE_NACHRICHT) else {
            if test {
                bail!("Es gibt noch keine Live-Meldung (erst „Test senden“)");
            }
            return Ok(Value::Null);
        };
        if m.beendet && !test {
            return Ok(Value::Null);
        }
        let sek = (chrono::Utc::now().timestamp() - m.start).max(0);
        let dauer = format!("{}:{:02} h", sek / 3600, sek / 60 % 60);
        let mut vars: Vec<(&str, String)> = m
            .vars
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        vars.push(("dauer", dauer.clone()));
        let get = |k: &str| {
            vars.iter()
                .find(|x| x.0 == k)
                .map(|x| x.1.clone())
                .unwrap_or_default()
        };
        let mut neu = json!({ "content": fill(&live.ende_text, &vars) });
        if m.live.get("title").is_some() {
            neu["title"] = json!(get("titel"));
            neu["url"] = json!(get("url"));
            neu["description"] = json!(format!("Stream vorbei · Dauer {dauer}"));
            neu["color"] = json!("747F8D");
        }
        self.webhook_bearbeiten(&m, &neu).await?;
        m.beendet = true;
        self.core.store.set_setting(LIVE_NACHRICHT, &m)?;
        Ok(json!({ "ok": true }))
    }
}

fn quote_text(template: &str, q: &sb_core::community::Quote) -> String {
    let date = chrono::DateTime::parse_from_rfc3339(&q.created)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%d.%m.%Y")
                .to_string()
        })
        .unwrap_or_default();
    let mut s = fill(
        template,
        &[
            ("id", q.id.to_string()),
            ("text", q.text.clone()),
            ("autor", q.author.clone()),
            ("datum", date),
            ("spiel", q.game.clone()),
        ],
    );
    // leere Angaben wie „ – “ oder „()“ aufräumen
    s = s.replace(" – ()", "").replace(" ()", "").replace("()", "");
    s.trim().trim_end_matches(['–', '-']).trim().to_string()
}

/// Startet das Modul für eine Instanz.
pub fn start(core: &CoreRef) -> Arc<Community> {
    let c = Arc::new(Community {
        core: core.clone(),
        state: Mutex::new(State::default()),
    });
    // Ereignisse
    let me = c.clone();
    core.spawn_task(async move {
        let mut rx = me.core.bus.subscribe();
        loop {
            match rx.recv().await {
                Ok(ev) => me.on_event(&ev).await,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
    // Takt: jede Minute Zuschauzeit, alle 5 Minuten nachsehen, ob live
    let me = c.clone();
    core.spawn_task(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        let mut n = 0u32;
        loop {
            tick.tick().await;
            let unbekannt = !me.state.lock().offline.bekannt();
            // Ist Twitch kurz nicht erreichbar, gilt der letzte Stand weiter
            if (n.is_multiple_of(5) || unbekannt)
                && let Ok(stream) = me.stream_abfragen().await
            {
                let live = stream.is_some();
                let was = {
                    let mut st = me.state.lock();
                    st.offline.twitch(live);
                    std::mem::replace(&mut st.live, live)
                };
                if live != was {
                    tracing::info!("Stream ist {}", if live { "live" } else { "offline" });
                }
            }
            n = n.wrapping_add(1);
            me.minute_tick().await;
            me.chat_aufraeumen(Instant::now()).await;
        }
    });
    register_ops(core, &c);
    meldungen::start(core);
    let zaehler = zaehler::start(core);
    follower::start(core, zaehler.clone());
    auswertung::start(core, zaehler);
    aktivitaeten::start(core);
    offline::start(core, &c);
    schutz::start(core, &c);
    vorlesen::start(core);
    c
}

fn register_ops(core: &CoreRef, c: &Arc<Community>) {
    macro_rules! op {
        ($name:expr, $desc:expr, |$m:ident, $v:ident| $body:expr) => {{
            let me = c.clone();
            core.register_op($name, $desc, move |_, $v| {
                let $m = me.clone();
                async move { $body }
            });
        }};
    }
    // Abspann
    op!(
        "credits.get",
        "Abspann-Credits seit Streamstart (Streamer.bot-Format).",
        |m, _v| Ok(m.with_credits(|c| (c.to_sb(), false)))
    );
    op!("credits.clear", "Abspann-Credits leeren.", |m, _v| {
        m.with_credits(|c| {
            *c = Credits::default();
            ((), true)
        });
        Ok(json!({}))
    });
    op!(
        "credits.test",
        "Beispiel-Credits zum Testen des Abspanns.",
        |_m, _v| Ok(Credits::demo().to_sb())
    );
    // Einstellungen
    op!(
        "community.config",
        "Einstellungen für Punkte, Zitate und Discord.",
        |m, _v| Ok(m.config_json())
    );
    op!(
        "community.setConfig",
        "Einstellungen ändern. {points?, quotes?, discord?}",
        |m, v| {
            let mut cur = serde_json::to_value(m.config())?;
            if let (Some(c), Some(n)) = (cur.as_object_mut(), v.as_object()) {
                for (k, x) in n {
                    if let (Some(Value::Object(old)), Value::Object(new)) = (c.get_mut(k), x) {
                        for (kk, xx) in new {
                            old.insert(kk.clone(), xx.clone());
                        }
                    }
                }
            }
            let cfg: CommunityConfig = serde_json::from_value(cur)?;
            m.set_config(&cfg)?;
            Ok(m.config_json())
        }
    );
    // Punkte
    op!(
        "points.get",
        "Punkte und Zuschauzeit eines Nutzers. {user}",
        |m, v| {
            let user = p(&v, "user");
            let viewer = m.core.store.viewer(&user)?;
            let rank = m.core.store.viewer_rank(&user)?;
            Ok(match viewer {
                Some(x) => json!({ "rank": rank }).into_value(&x),
                None => {
                    json!({ "login": norm_login(&user), "points": 0, "minutes": 0, "messages": 0, "rank": rank })
                }
            })
        }
    );
    op!(
        "points.add",
        "Punkte geben (negativ = abziehen). {user, amount}",
        |m, v| {
            let x = m.core.store.viewer_change(
                &p(&v, "user"),
                ViewerDelta {
                    points: num(&v, "amount").unwrap_or(0),
                    ..Default::default()
                },
            )?;
            Ok(json!(x))
        }
    );
    op!(
        "points.spend",
        "Punkte abziehen, nur wenn genug da sind. {user, amount}. Ergebnis: {ok, points, name, enabled}",
        |m, v| {
            let user = p(&v, "user");
            let rest = m
                .core
                .store
                .viewer_spend(&user, num(&v, "amount").unwrap_or(0))?;
            let points = match rest {
                Some(n) => n,
                None => m.core.store.viewer(&user)?.map_or(0, |x| x.points),
            };
            let cfg = m.config().points;
            Ok(
                json!({ "ok": rest.is_some(), "points": points, "name": cfg.name, "enabled": cfg.enabled }),
            )
        }
    );
    op!("points.set", "Punkte festsetzen. {user, amount}", |m, v| {
        let x = m.core.store.viewer_change(
            &p(&v, "user"),
            ViewerDelta {
                set_points: Some(num(&v, "amount").unwrap_or(0)),
                ..Default::default()
            },
        )?;
        Ok(json!(x))
    });
    op!(
        "points.top",
        "Bestenliste. {count?, sort?: points|minutes|messages|last_seen, search?}",
        |m, v| {
            let n = num(&v, "count").unwrap_or(10).clamp(1, 1000) as usize;
            let sort = p(&v, "sort");
            Ok(json!(m.core.store.viewers(&p(&v, "search"), &sort, n)?))
        }
    );
    op!(
        "points.delete",
        "Zuschauer aus der Liste löschen. {user}",
        |m, v| Ok(json!(m.core.store.viewer_delete(&p(&v, "user"))?))
    );
    op!(
        "points.reset",
        "Punkte aller Zuschauer auf 0 setzen.",
        |m, _v| Ok(json!(m.core.store.viewers_reset_points()?))
    );
    // Zitate
    op!(
        "quotes.add",
        "Zitat speichern. {text, author?, game?}",
        |m, v| {
            let text = p(&v, "text");
            if text.trim().is_empty() {
                bail!("Text fehlt");
            }
            let author = Some(p(&v, "author"))
                .filter(|a| !a.is_empty())
                .unwrap_or_else(|| m.broadcaster_name());
            Ok(json!(m.core.store.quote_add(
                &text,
                &author,
                &p(&v, "game"),
                "web"
            )?))
        }
    );
    op!("quotes.get", "Zitat nach Nummer. {id}", |m, v| Ok(json!(
        m.core.store.quote(num(&v, "id").unwrap_or(0))?
    )));
    op!("quotes.random", "Zufälliges Zitat. {search?}", |m, v| Ok(
        json!(m.core.store.quote_random(&p(&v, "search"))?)
    ));
    op!("quotes.list", "Alle Zitate.", |m, _v| Ok(json!(
        m.core.store.quotes()?
    )));
    op!(
        "quotes.update",
        "Zitat ändern. {id, text, author?, game?}",
        |m, v| {
            Ok(json!(m.core.store.quote_update(
                num(&v, "id").unwrap_or(0),
                &p(&v, "text"),
                &p(&v, "author"),
                &p(&v, "game")
            )?))
        }
    );
    op!("quotes.delete", "Zitat löschen. {id}", |m, v| Ok(json!(
        m.core.store.quote_delete(num(&v, "id").unwrap_or(0))?
    )));
    op!(
        "quotes.format",
        "Zitat als Chattext wie bei !zitat. {id? (leer = zufällig)}",
        |m, v| {
            let q = match num(&v, "id") {
                Some(id) => m.core.store.quote(id)?,
                None => m.core.store.quote_random("")?,
            };
            Ok(json!(
                q.map(|q| quote_text(&m.config().quotes.reply_quote, &q))
            ))
        }
    );
    // Discord
    op!(
        "discord.send",
        "Nachricht an einen Discord-Webhook. {webhook (Name oder URL), content?, username?, avatarUrl?, title?, description?, url?, color?, image?, thumbnail?, file? (Bild aus dem Dateiordner), everyone? (true = @everyone und @here pingen; Actions und Skripte setzen das selbst, wenn es fest im Text steht)}",
        |m, v| m.discord_send(&v).await
    );
    op!(
        "discord.testLiveEnde",
        "Letzte Live-Meldung testweise auf „vorbei“ ändern.",
        |m, _v| m.live_ende(true).await
    );
    op!(
        "discord.testLive",
        "Live-Meldung testweise an Discord schicken.",
        |m, _v| m.live_notification(true).await
    );
    // Nutzergruppen
    op!(
        "groups.add",
        "Nutzer in Gruppe aufnehmen. {group, user}",
        |m, v| Ok(json!(
            m.core.store.group_add(&p(&v, "group"), &p(&v, "user"))?
        ))
    );
    op!(
        "groups.remove",
        "Nutzer aus Gruppe entfernen. {group, user}",
        |m, v| Ok(json!(
            m.core.store.group_remove(&p(&v, "group"), &p(&v, "user"))?
        ))
    );
    op!(
        "groups.has",
        "Ist der Nutzer in der Gruppe? {group, user}",
        |m, v| Ok(json!(
            m.core.store.group_has(&p(&v, "group"), &p(&v, "user"))?
        ))
    );
    op!(
        "groups.members",
        "Mitglieder einer Gruppe. {group}",
        |m, v| Ok(json!(m.core.store.group_members(&p(&v, "group"))?))
    );
    op!("groups.list", "Alle Gruppen mit Anzahl.", |m, _v| {
        Ok(json!(
            m.core
                .store
                .groups()?
                .into_iter()
                .map(|(n, c)| json!({ "name": n, "count": c }))
                .collect::<Vec<_>>()
        ))
    });
    op!("groups.delete", "Ganze Gruppe löschen. {group}", |m, v| Ok(
        json!(m.core.store.group_delete(&p(&v, "group"))?)
    ));
}

/// Hilfe für `points.get`: Zuschauer + Platz als ein Objekt.
trait IntoValue {
    fn into_value(self, v: &sb_core::community::Viewer) -> Value;
}
impl IntoValue for Value {
    fn into_value(self, v: &sb_core::community::Viewer) -> Value {
        let mut x = serde_json::to_value(v).unwrap_or(Value::Null);
        if let (Some(o), Some(extra)) = (x.as_object_mut(), self.as_object()) {
            for (k, val) in extra {
                o.insert(k.clone(), val.clone());
            }
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{args, config::Config, store::Store};

    /// Solange der Spielautomat eingeschaltet ist, darf Geld keine Punkte bringen.
    #[tokio::test]
    async fn spielautomat_schaltet_geld_boni_aus() {
        let core = sb_core::Core::new(Config::from_env(), Store::in_memory().unwrap());
        let c = Arc::new(Community {
            core: core.clone(),
            state: Mutex::default(),
        });
        let mut cfg = CommunityConfig::default();
        cfg.points.only_live = false;
        cfg.points.bonus_donation_per_unit = 10;
        c.set_config(&cfg).unwrap();
        let punkte = |n: &str| core.store.viewer(n).unwrap().map_or(0, |v| v.points);
        let alles = async |c: &Arc<Community>| {
            for (quelle, art) in [
                ("Twitch", "Sub"),
                ("Twitch", "GiftSub"),
                ("Twitch", "Cheer"),
                ("YouTube", "NewSponsor"),
                ("Kofi", "Donation"),
            ] {
                let a = args! { "userName" => "anna", "user" => "Anna", "bits" => 100, "amount" => 5.0 };
                c.on_event(&Event::new(quelle, art, a)).await;
            }
        };
        alles(&c).await;
        assert_eq!(punkte("anna"), 200 + 100 + 10 + 200 + 50);
        assert_eq!(c.config_json()["geldBoniAus"], json!(false));

        let mut a: sb_core::model::Action =
            serde_json::from_value(json!({ "id": SPIELAUTOMAT, "name": "Umbenannt" })).unwrap();
        core.store.put_action(&a).unwrap();
        alles(&c).await;
        assert_eq!(punkte("anna"), 560);
        assert_eq!(c.config_json()["geldBoniAus"], json!(true));
        let folge = args! { "userName" => "anna", "user" => "Anna" };
        c.on_event(&Event::new("Twitch", "Follow", folge)).await;
        assert_eq!(punkte("anna"), 610);

        // ausgeschaltet gelten die alten Werte wieder
        a.enabled = false;
        core.store.put_action(&a).unwrap();
        alles(&c).await;
        assert_eq!(punkte("anna"), 1170);
    }
}
