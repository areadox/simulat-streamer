//! EventSub über WebSocket: Twitch schickt Ereignisse, ohne dass ein Port offen sein muss.

use crate::Twitch;
use crate::auth::Role;
use anyhow::{Result, anyhow, bail};
use futures_util::StreamExt;
use reqwest::Method;
use sb_core::gemeinsam::Was;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

const DEFAULT_URL: &str = "wss://eventsub.wss.twitch.tv/ws?keepalive_timeout_seconds=30";

const B: &str = r#"{"broadcaster_user_id":"{b}"}"#;
const BM: &str = r#"{"broadcaster_user_id":"{b}","moderator_user_id":"{b}"}"#;
const BU: &str = r#"{"broadcaster_user_id":"{b}","user_id":"{b}"}"#;

/// (Typ, Version(en), Bedingung mit `{b}` = Broadcaster-ID).
/// Mehrere Versionen mit Komma: die erste, die Twitch annimmt, gilt.
const SUBSCRIPTIONS: &[(&str, &str, &str)] = &[
    (
        "channel.chat.message",
        "1",
        r#"{"broadcaster_user_id":"{b}","user_id":"{b}"}"#,
    ),
    (
        "channel.chat.notification",
        "1",
        r#"{"broadcaster_user_id":"{b}","user_id":"{b}"}"#,
    ),
    (
        "channel.follow",
        "2",
        r#"{"broadcaster_user_id":"{b}","moderator_user_id":"{b}"}"#,
    ),
    ("channel.cheer", "1", r#"{"broadcaster_user_id":"{b}"}"#),
    (
        "channel.channel_points_custom_reward_redemption.add",
        "1",
        r#"{"broadcaster_user_id":"{b}"}"#,
    ),
    ("stream.online", "1", r#"{"broadcaster_user_id":"{b}"}"#),
    ("stream.offline", "1", r#"{"broadcaster_user_id":"{b}"}"#),
    // eigener ausgehender Raid (für „Stream nach dem Raid beenden“)
    ("channel.raid", "1", r#"{"from_broadcaster_user_id":"{b}"}"#),
    ("channel.update", "2", B),
    ("channel.poll.begin", "1", B),
    ("channel.poll.progress", "1", B),
    ("channel.poll.end", "1", B),
    ("channel.prediction.begin", "1", B),
    ("channel.prediction.progress", "1", B),
    ("channel.prediction.lock", "1", B),
    ("channel.prediction.end", "1", B),
    ("channel.hype_train.begin", "2,1", B),
    ("channel.hype_train.progress", "2,1", B),
    ("channel.hype_train.end", "2,1", B),
    ("channel.ad_break.begin", "1", B),
    ("channel.goal.begin", "1", B),
    ("channel.goal.progress", "1", B),
    ("channel.goal.end", "1", B),
    ("channel.ban", "1", B),
    ("channel.unban", "1", B),
    ("channel.moderator.add", "1", B),
    ("channel.moderator.remove", "1", B),
    ("channel.vip.add", "1", B),
    ("channel.vip.remove", "1", B),
    ("channel.shoutout.create", "1", BM),
    ("channel.shoutout.receive", "1", BM),
    ("channel.chat.message_delete", "1", BU),
    ("channel.chat.clear", "1", BU),
    ("channel.chat.clear_user_messages", "1", BU),
    ("channel.subscription.end", "1", B),
    ("channel.shared_chat.begin", "1", B),
    ("channel.shared_chat.update", "1", B),
    ("channel.shared_chat.end", "1", B),
];

impl Twitch {
    pub fn spawn_eventsub(self: &Arc<Self>) {
        let me = self.clone();
        self.core.spawn_task(async move {
            let mut backoff = 2u64;
            loop {
                if me.account(Role::Broadcaster).is_none() {
                    me.set_eventsub(false);
                    me.restart_eventsub.notified().await;
                    continue;
                }
                let started = std::time::Instant::now();
                tokio::select! {
                    res = me.run_eventsub() => {
                        if let Err(e) = res {
                            tracing::warn!("Twitch EventSub getrennt: {e:#}");
                        }
                    }
                    _ = me.restart_eventsub.notified() => {
                        tracing::info!("Twitch EventSub wird neu verbunden");
                        backoff = 1;
                    }
                }
                me.set_eventsub(false);
                if started.elapsed() > Duration::from_secs(60) {
                    backoff = 2;
                }
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).min(60);
            }
        });
    }

    fn set_eventsub(&self, connected: bool) {
        *self.eventsub_connected.lock() = connected;
        self.publish_status();
    }

    async fn run_eventsub(self: &Arc<Self>) -> Result<()> {
        let mut url = DEFAULT_URL.to_string();
        let mut subscribe = true;
        loop {
            let (ws, _) = tokio_tungstenite::connect_async(&url).await?;
            let (_sink, mut stream) = ws.split();
            let mut keepalive = Duration::from_secs(40);
            let next_url: Option<String> = loop {
                let msg = tokio::time::timeout(keepalive + Duration::from_secs(10), stream.next())
                    .await
                    .map_err(|_| anyhow!("keine Keepalive-Nachricht von Twitch"))?;
                let text = match msg {
                    Some(Ok(Message::Text(t))) => t.to_string(),
                    Some(Ok(Message::Close(c))) => {
                        bail!("Twitch hat die Verbindung geschlossen: {c:?}")
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return Err(e.into()),
                    None => bail!("Verbindung beendet"),
                };
                let v: Value = serde_json::from_str(&text)?;
                match v["metadata"]["message_type"].as_str().unwrap_or("") {
                    "session_welcome" => {
                        let session = &v["payload"]["session"];
                        if let Some(k) = session["keepalive_timeout_seconds"].as_u64() {
                            keepalive = Duration::from_secs(k);
                        }
                        if subscribe {
                            let id = session["id"].as_str().unwrap_or_default().to_string();
                            self.create_subscriptions(&id).await?;
                            let me = self.clone();
                            self.core
                                .spawn_task(async move { me.gemeinsam_nachsehen().await });
                        }
                        self.set_eventsub(true);
                        tracing::info!("Twitch EventSub verbunden");
                    }
                    "session_keepalive" => {}
                    "notification" => {
                        // Twitch darf dieselbe Benachrichtigung mehrmals schicken
                        if !self.neu(v["metadata"]["message_id"].as_str().unwrap_or("")) {
                            tracing::debug!("EventSub-Nachricht doppelt, übersprungen");
                            continue;
                        }
                        let typ = v["payload"]["subscription"]["type"].as_str().unwrap_or("");
                        self.handle_notification(typ, &v["payload"]["event"]);
                    }
                    "session_reconnect" => {
                        break v["payload"]["session"]["reconnect_url"]
                            .as_str()
                            .map(String::from);
                    }
                    "revocation" => {
                        tracing::warn!(
                            "Twitch hat ein Abo widerrufen: {}",
                            v["payload"]["subscription"]["type"]
                        );
                    }
                    other => tracing::debug!("EventSub-Nachricht {other}"),
                }
            };
            match next_url {
                Some(u) => {
                    tracing::info!("Twitch EventSub zieht um");
                    url = u;
                    subscribe = false;
                }
                None => return Ok(()),
            }
        }
    }

    /// `false`, wenn die Nachricht mit dieser ID schon da war
    fn neu(&self, id: &str) -> bool {
        if id.is_empty() {
            return true;
        }
        let mut g = self.gesehen.lock();
        if g.iter().any(|x| x == id) {
            return false;
        }
        g.push_back(id.to_string());
        if g.len() > 1000 {
            g.pop_front();
        }
        true
    }

    async fn create_subscriptions(&self, session_id: &str) -> Result<()> {
        let b = self.broadcaster_id()?;
        let mut ok = 0;
        let mut failed = Vec::new();
        for (typ, versions, cond) in SUBSCRIPTIONS {
            let condition: Value = serde_json::from_str(&cond.replace("{b}", &b))?;
            let mut last_err = None;
            for version in versions.split(',') {
                let body = json!({
                    "type": typ, "version": version, "condition": condition,
                    "transport": { "method": "websocket", "session_id": session_id },
                });
                match self
                    .helix(
                        Role::Broadcaster,
                        Method::POST,
                        "/eventsub/subscriptions",
                        &[],
                        Some(&body),
                    )
                    .await
                {
                    Ok(_) => {
                        last_err = None;
                        break;
                    }
                    Err(e) => last_err = Some(e),
                }
            }
            match last_err {
                None => ok += 1,
                Some(e) => {
                    tracing::warn!("EventSub {typ} nicht möglich: {e:#}");
                    failed.push(typ.to_string());
                }
            }
        }
        tracing::info!("Twitch EventSub: {ok}/{} Abos aktiv", SUBSCRIPTIONS.len());
        *self.eventsub_failed.lock() = failed;
        self.publish_status();
        Ok(())
    }

    fn gemeinsam_setzen(&self, mitstreamer: Option<Vec<String>>) {
        *self.gemeinsam.lock() = mitstreamer;
        self.publish_status();
    }

    /// Läuft Stream Together schon? EventSub meldet nur Änderungen ab jetzt.
    async fn gemeinsam_nachsehen(&self) {
        let laden = async {
            let b = self.broadcaster_id()?;
            let q = [("broadcaster_id", b.clone())];
            let r = self
                .helix(
                    Role::Broadcaster,
                    Method::GET,
                    "/shared_chat/session",
                    &q,
                    None,
                )
                .await?;
            let Some(sitzung) = r["data"].get(0) else {
                return Ok(None);
            };
            let ids: Vec<(&str, String)> = sitzung["participants"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p["broadcaster_id"].as_str())
                .filter(|id| *id != b)
                .map(|id| ("id", id.to_string()))
                .collect();
            if ids.is_empty() {
                return Ok(Some(Vec::new()));
            }
            let r = self
                .helix(Role::Broadcaster, Method::GET, "/users", &ids, None)
                .await?;
            let namen = r["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|u| u["display_name"].as_str().map(String::from))
                .collect();
            anyhow::Ok(Some(namen))
        };
        match laden.await {
            Ok(m) => self.gemeinsam_setzen(m),
            Err(e) => tracing::warn!("Stream Together nicht abfragbar: {e:#}"),
        }
    }

    /// Übersetzt eine Benachrichtigung und schickt sie auf den Bus.
    pub fn handle_notification(&self, typ: &str, event: &Value) {
        if typ == "stream.online" {
            self.first_words.lock().clear();
        }
        if let Some(art) = typ.strip_prefix("channel.shared_chat.") {
            self.gemeinsam_setzen((art != "end").then(|| crate::mapping::mitstreamer(event)));
        }
        let mut events = crate::mapping::map(typ, event);
        for ev in events.iter_mut().filter(|ev| ev.fremd()) {
            self.core.gemeinsam_regeln().eintragen(ev);
        }
        // nur bei `twitch.testEvent` gesetzt
        if event["isTest"] == true {
            for ev in &mut events {
                ev.args.insert("isTest".into(), json!(true));
            }
        }
        // Hype Train: eigenes Ereignis, wenn eine neue Stufe erreicht wird
        if typ.starts_with("channel.hype_train.") {
            let level = event["level"].as_i64().unwrap_or(0);
            let mut last = self.hype_level.lock();
            let up = typ == "channel.hype_train.progress" && level > *last && *last > 0;
            *last = if typ == "channel.hype_train.end" {
                0
            } else {
                level.max(1)
            };
            if up && let Some(first) = events.first() {
                let mut ev = first.clone();
                ev.kind = "HypeTrainLevelUp".into();
                ev.args.insert("prevLevel".into(), json!(level - 1));
                events.push(ev);
            }
        }
        for ev in events {
            // Fremde nicht vormerken: Kommen sie später in den eigenen Chat, sollen sie begrüßt werden
            let first = ev.kind == "ChatMessage"
                && ev.darf(Was::Begruessen)
                && ev
                    .args
                    .get("userId")
                    .and_then(|v| v.as_str())
                    .is_some_and(|id| self.first_words.lock().insert(id.to_string()));
            let first_ev = first.then(|| {
                let mut f = ev.clone();
                f.kind = "FirstWord".into();
                f
            });
            let durch = self.core.bus.publish(ev);
            if let Some(f) = first_ev {
                if durch {
                    self.core.bus.publish(f);
                } else if let Some(id) = f.args.get("userId").and_then(|v| v.as_str()) {
                    // abgefangene Nachrichten zählen nicht als erste
                    self.first_words.lock().remove(id);
                }
            }
        }
    }
}
