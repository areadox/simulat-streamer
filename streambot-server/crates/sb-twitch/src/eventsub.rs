//! EventSub über WebSocket: Twitch schickt Ereignisse, ohne dass ein Port offen sein muss.

use crate::Twitch;
use crate::auth::Role;
use anyhow::{Result, anyhow, bail};
use futures_util::StreamExt;
use reqwest::Method;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

const DEFAULT_URL: &str = "wss://eventsub.wss.twitch.tv/ws?keepalive_timeout_seconds=30";

/// (Typ, Version, Bedingung mit `{b}` = Broadcaster-ID)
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
                        }
                        self.set_eventsub(true);
                        tracing::info!("Twitch EventSub verbunden");
                    }
                    "session_keepalive" => {}
                    "notification" => {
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

    async fn create_subscriptions(&self, session_id: &str) -> Result<()> {
        let b = self.broadcaster_id()?;
        let mut ok = 0;
        for (typ, version, cond) in SUBSCRIPTIONS {
            let condition: Value = serde_json::from_str(&cond.replace("{b}", &b))?;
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
                Ok(_) => ok += 1,
                Err(e) => tracing::warn!("EventSub {typ} nicht möglich: {e:#}"),
            }
        }
        tracing::info!("Twitch EventSub: {ok}/{} Abos aktiv", SUBSCRIPTIONS.len());
        Ok(())
    }

    /// Übersetzt eine Benachrichtigung und schickt sie auf den Bus.
    pub fn handle_notification(&self, typ: &str, event: &Value) {
        if typ == "stream.online" {
            self.first_words.lock().clear();
        }
        for ev in crate::mapping::map(typ, event) {
            let first = ev.kind == "ChatMessage"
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
            self.core.bus.publish(ev);
            if let Some(f) = first_ev {
                self.core.bus.publish(f);
            }
        }
    }
}
