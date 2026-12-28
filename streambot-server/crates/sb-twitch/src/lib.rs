//! Twitch-Anbindung: Anmeldung, EventSub (Ereignisse), Helix (Aktionen).

pub mod auth;
pub mod eventsub;
pub mod helix;
pub mod manage;
pub mod mapping;
pub mod rewards;
mod streamplan;

use auth::{Account, PendingLogin, Role};
use parking_lot::{Mutex, RwLock};
use reqwest::Method;
use sb_core::CoreRef;
use sb_core::util::{p, value_to_text};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

pub struct Twitch {
    pub core: CoreRef,
    pub client_id: String,
    pub client_secret: String,
    accounts: RwLock<HashMap<Role, Option<Account>>>,
    pending: Mutex<Option<PendingLogin>>,
    refresh_lock: tokio::sync::Mutex<()>,
    restart_eventsub: tokio::sync::Notify,
    eventsub_connected: Mutex<bool>,
    /// EventSub-Abos, die Twitch abgelehnt hat (meist fehlende Berechtigung)
    eventsub_failed: Mutex<Vec<String>>,
    /// letzte bekannte Hype-Train-Stufe (für `HypeTrainLevelUp`)
    hype_level: Mutex<i64>,
    /// Nutzer, die seit Stream-Start schon geschrieben haben (für `FirstWord`)
    first_words: Mutex<HashSet<String>>,
    /// IDs der letzten EventSub-Nachrichten (gegen doppelte Zustellung)
    gesehen: Mutex<VecDeque<String>>,
    /// Stream Together: Namen der Mitstreamer, solange der Chat gemeinsam ist
    gemeinsam: Mutex<Option<Vec<String>>>,
}

impl Twitch {
    pub fn publish_status(&self) {
        let acc = |r| self.account(r).map(|a| a.public());
        let missing: Vec<&str> = self
            .account(Role::Broadcaster)
            .map(|a| {
                auth::BROADCASTER_SCOPES
                    .iter()
                    .copied()
                    .filter(|s| !a.scopes.iter().any(|x| x == s))
                    .collect()
            })
            .unwrap_or_default();
        self.core.set_status(
            "twitch",
            json!({
                "configured": !self.client_id.is_empty(),
                "broadcaster": acc(Role::Broadcaster),
                "bot": acc(Role::Bot),
                "eventsub": *self.eventsub_connected.lock(),
                "eventsubFailed": *self.eventsub_failed.lock(),
                "missingScopes": missing,
                "gemeinsam": *self.gemeinsam.lock(),
                "pendingLogin": *self.pending.lock(),
            }),
        );
    }
}

/// Twitch-Modul starten und seine Funktionen anmelden.
pub fn start(core: &CoreRef) -> Arc<Twitch> {
    let mut accounts = HashMap::new();
    for role in [Role::Broadcaster, Role::Bot] {
        accounts.insert(role, core.store.setting::<Account>(role.key()));
    }
    let tw = Arc::new(Twitch {
        core: core.clone(),
        client_id: core.config.twitch_client_id.clone(),
        client_secret: core.config.twitch_client_secret.clone(),
        accounts: RwLock::new(accounts),
        pending: Mutex::new(None),
        refresh_lock: tokio::sync::Mutex::new(()),
        restart_eventsub: tokio::sync::Notify::new(),
        eventsub_connected: Mutex::new(false),
        eventsub_failed: Mutex::new(Vec::new()),
        hype_level: Mutex::new(0),
        first_words: Mutex::new(HashSet::new()),
        gesehen: Default::default(),
        gemeinsam: Default::default(),
    });
    tw.publish_status();
    if tw.client_id.is_empty() {
        tracing::warn!("Twitch: TWITCH_CLIENT_ID fehlt – Twitch ist ausgeschaltet");
    }
    register_ops(core, &tw);
    manage::register_ops(core, &tw);
    rewards::register_ops(core, &tw);
    streamplan::register_ops(core, &tw);
    tw.spawn_eventsub();
    tw.spawn_validator();
    tw
}

fn register_ops(core: &CoreRef, tw: &Arc<Twitch>) {
    let t = tw.clone();
    core.register_op("twitch.status", "Verbindungsstatus", move |c, _| {
        let t = t.clone();
        async move {
            t.publish_status();
            Ok(c.status().get("twitch").cloned().unwrap_or(Value::Null))
        }
    });
    let t = tw.clone();
    core.register_op(
        "twitch.startLogin",
        "Anmeldung starten. {role: broadcaster|bot}",
        move |_, v| {
            let t = t.clone();
            async move { Ok(json!(t.start_login(Role::parse(&p(&v, "role"))?).await?)) }
        },
    );
    let t = tw.clone();
    core.register_op("twitch.logout", "Konto trennen. {role}", move |_, v| {
        let t = t.clone();
        async move {
            let role = Role::parse(&p(&v, "role"))?;
            t.save_account(role, None)?;
            if role == Role::Broadcaster {
                t.restart_eventsub.notify_one();
            }
            Ok(Value::Null)
        }
    });
    let t = tw.clone();
    core.register_op(
        "twitch.sendMessage",
        "Chatnachricht senden. {message, bot?}",
        move |_, v| {
            let t = t.clone();
            async move {
                let bot = v.get("bot").and_then(|b| b.as_bool()).unwrap_or(true);
                t.send_message(&p(&v, "message"), bot).await?;
                Ok(Value::Null)
            }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.shoutout",
        "Offiziellen Shoutout geben. {login}",
        move |_, v| {
            let t = t.clone();
            async move {
                t.shoutout(&p(&v, "login")).await?;
                Ok(Value::Null)
            }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.getUserInfoByLogin",
        "Nutzer- und Kanalinfo. {login}",
        move |_, v| {
            let t = t.clone();
            async move { t.extended_user_info(&p(&v, "login")).await }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.announce",
        "Ankündigung im Chat. {message, color?}",
        move |_, v| {
            let t = t.clone();
            async move {
                let color = p(&v, "color");
                t.announce(&p(&v, "message"), Some(&color)).await?;
                Ok(Value::Null)
            }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.updateChannel",
        "Titel/Spiel/Tags ändern. {title?, game?, tags? (Liste oder durch Komma getrennt)}",
        move |_, v| {
            let t = t.clone();
            async move {
                let (title, game) = (p(&v, "title"), p(&v, "game"));
                let tags: Option<Vec<String>> = match v.get("tags") {
                    Some(Value::Array(a)) => Some(a.iter().map(value_to_text).collect()),
                    Some(Value::String(s)) => {
                        Some(s.split(',').map(|x| x.trim().to_string()).collect())
                    }
                    _ => None,
                };
                t.update_channel(Some(&title), Some(&game), tags.as_deref())
                    .await?;
                Ok(Value::Null)
            }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.getChannel",
        "Titel, Spiel und Tags des eigenen Kanals.",
        move |_, _| {
            let t = t.clone();
            async move { t.channel_info().await }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.searchCategories",
        "Spiele/Kategorien suchen. {query}",
        move |_, v| {
            let t = t.clone();
            async move { t.search_categories(&p(&v, "query")).await }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.konten",
        "Welche dieser Twitch-Konten gibt es noch? {ids: [höchstens 100]}",
        move |_, v| {
            let t = t.clone();
            async move {
                let ids: Vec<(&str, String)> = v["ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|x| ("id", value_to_text(x)))
                    .collect();
                if ids.is_empty() {
                    return Ok(json!([]));
                }
                let r = t
                    .helix(Role::Broadcaster, Method::GET, "/users", &ids, None)
                    .await?;
                let da: Vec<&Value> = r["data"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|u| &u["id"])
                    .collect();
                Ok(json!(da))
            }
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.helix",
        "Beliebiger Helix-Aufruf. {method, path, query?, body?, bot?}",
        move |_, v| {
            let t = t.clone();
            async move {
                let method: Method = p(&v, "method")
                    .to_uppercase()
                    .parse()
                    .unwrap_or(Method::GET);
                let query: Vec<(String, String)> = v
                    .get("query")
                    .and_then(|q| q.as_object())
                    .map(|q| {
                        q.iter()
                            .map(|(k, x)| (k.clone(), value_to_text(x)))
                            .collect()
                    })
                    .unwrap_or_default();
                let q: Vec<(&str, String)> =
                    query.iter().map(|(k, x)| (k.as_str(), x.clone())).collect();
                let role = if v.get("bot").and_then(|b| b.as_bool()).unwrap_or(false) {
                    Role::Bot
                } else {
                    Role::Broadcaster
                };
                t.helix(role, method, &p(&v, "path"), &q, v.get("body"))
                    .await
            }
        },
    );
    core.register_op(
        "twitch.eventArgs",
        "Beispiel-Argumente der Twitch-Ereignisse (für die Hilfe).",
        |_, _v| async move {
            let mut out = serde_json::Map::new();
            for k in [
                "Chat",
                "Follow",
                "Sub",
                "ReSub",
                "GiftSub",
                "GiftBomb",
                "Cheer",
                "Raid",
                "Reward",
                "PollCreated",
                "Poll",
                "Prediction",
                "PredictionCompleted",
                "HypeTrain",
                "AdRun",
                "Timeout",
                "Ban",
                "ShoutoutReceived",
            ] {
                let Some((typ, ev)) = mapping::sample(k, "Beispiel", 5, "", "") else {
                    continue;
                };
                for e in mapping::map(&typ, &ev) {
                    out.entry(format!("{}.{}", e.source, e.kind))
                        .or_insert(Value::Object(e.args));
                }
            }
            Ok(Value::Object(out))
        },
    );
    let t = tw.clone();
    core.register_op(
        "twitch.testEvent",
        "Test-Ereignis auslösen. {type: Follow|Sub|ReSub|GiftSub|GiftBomb|Cheer|Raid|Chat|Reward|PollCreated|Poll|Prediction|PredictionCompleted|HypeTrain|AdRun|Timeout|Ban|ShoutoutReceived, user?, amount?, recipient?, tier?, chatVon? (nur Chat: Name eines Mitstreamers bei Stream Together)}",
        move |_, v| {
            let t = t.clone();
            async move {
                let user = Some(p(&v, "user")).filter(|u| !u.is_empty()).unwrap_or_else(|| "TestUser".into());
                let amount = v.get("amount").and_then(|a| a.as_i64().or_else(|| a.as_str()?.parse().ok())).unwrap_or(1);
                let (typ, mut ev) = mapping::sample(&p(&v, "type"), &user, amount, &p(&v, "recipient"), &p(&v, "tier"))
                    .ok_or_else(|| anyhow::anyhow!("Unbekannter Test-Typ {}", p(&v, "type")))?;
                ev["isTest"] = true.into();
                let kanal = p(&v, "chatVon");
                if typ == "channel.chat.message" && !kanal.is_empty() {
                    ev["source_broadcaster_user_id"] = json!("2");
                    ev["source_broadcaster_user_login"] = json!(kanal.to_lowercase().replace(' ', ""));
                    ev["source_broadcaster_user_name"] = json!(kanal);
                }
                t.handle_notification(&typ, &ev);
                Ok(Value::Null)
            }
        },
    );
}
