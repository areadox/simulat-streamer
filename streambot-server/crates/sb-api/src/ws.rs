//! WebSocket-Server, der sich wie der von Streamer.bot verhält.
//!
//! Unterstützt `Hello` mit Passwort-Challenge, `Authenticate`, `Subscribe`,
//! `UnSubscribe`, `GetEvents`, `GetActions`, `DoAction`, `GetInfo`,
//! `GetBroadcaster`, `GetCommands`, `GetGlobals`, `GetGlobal`, `SendMessage`,
//! `GetActiveViewers`, `GetCodeTriggers`, `ExecuteCodeTrigger` und die Credits-Anfragen.

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::Uri;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use sb_core::util::{random_b64, sha256_b64};
use sb_core::{Args, CoreRef, Event};
use sb_host::{Host, Instance};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;

/// Ereignisse, die `GetEvents` meldet (Auswahl, wächst mit den Modulen).
pub fn known_events() -> Value {
    json!({
        "General": ["Custom"],
        "Twitch": ["ChatMessage", "FirstWord", "Follow", "Sub", "ReSub", "GiftSub", "GiftBomb", "Cheer", "Raid", "RaidSent",
                   "RewardRedemption", "StreamOnline", "StreamOffline", "StreamUpdate", "Announcement", "PrimePaidUpgrade", "GiftPaidUpgrade", "PayItForward",
                   "PollCreated", "PollUpdated", "PollCompleted", "PollTerminated", "PollArchived",
                   "PredictionCreated", "PredictionUpdated", "PredictionLocked", "PredictionCompleted", "PredictionCanceled",
                   "HypeTrainStart", "HypeTrainUpdate", "HypeTrainLevelUp", "HypeTrainEnd", "AdRun",
                   "GoalBegin", "GoalProgress", "GoalEnd", "UserBanned", "UserTimedOut", "UserUnbanned",
                   "ModeratorAdded", "ModeratorRemoved", "VipAdded", "VipRemoved", "ShoutoutCreated", "ShoutoutReceived",
                   "ChatMessageDeleted", "ChatCleared", "ChatUserCleared", "SubscriptionEnded"],
        "YouTube": ["Message", "SuperChat", "SuperSticker", "NewSponsor", "MemberMileStone", "MembershipGift", "GiftMembershipReceived",
                    "JewelsGifted", "MessageDeleted", "UserBanned", "UserTimedOut", "BroadcastStarted", "BroadcastEnded"],
        "Kick": ["ChatMessage", "Follow", "Subscription", "Resubscription", "GiftSubscription", "MassGiftSubscription", "KicksGifted",
                 "RewardRedemption", "StreamOnline", "StreamOffline", "ChannelUpdate", "UserBanned", "UserTimedOut"],
        "Obs": ["Connected", "Disconnected", "SceneChanged", "StreamingStarted", "StreamingStopped", "RecordingStarted", "RecordingStopped", "Event"],
        "Custom": ["CodeTrigger"],
        "StreamElements": ["Tip"],
        "Streamlabs": ["Donation"],
        "Kofi": ["Donation", "Subscription", "Resubscription", "ShopOrder", "Commission"],
        "Steam": ["GameStarted", "GameStopped", "Achievement"],
        "Discord": ["Message", "MemberJoin", "MemberLeave", "SlashCommand"]
    })
}

#[derive(Default)]
struct Client {
    authenticated: bool,
    /// Quelle -> Ereignistypen (`*` = alle)
    subs: BTreeMap<String, BTreeSet<String>>,
}

impl Client {
    fn wants(&self, ev: &Event) -> bool {
        self.subs.iter().any(|(src, kinds)| {
            (src == "*" || src.eq_ignore_ascii_case(&ev.source))
                && (kinds.contains("*") || kinds.iter().any(|k| k.eq_ignore_ascii_case(&ev.kind)))
        })
    }

    fn subs_json(&self) -> Value {
        json!(self.subs)
    }
}

pub async fn start(host: Arc<Host>) -> anyhow::Result<()> {
    let app = Router::new().fallback(upgrade).with_state(host.clone());
    let addr = host.lausch_adresse(host.config.ws_port);
    let listener = crate::lauschen(addr).await?;
    tracing::info!("WebSocket-Server (Streamer.bot-kompatibel) auf ws://{addr}/");
    for inst in host.instances() {
        update_status(&inst);
    }
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("WebSocket-Server beendet: {e}");
        }
    });
    Ok(())
}

pub fn update_status(inst: &Instance) {
    let u = inst.user.read();
    inst.core.set_status(
        "websocket",
        json!({
            // im Internet laufen WebSockets über HTTPS (Caddy)
            "port": if inst.core.config.internet { 443 } else { inst.core.config.ws_port },
            "clients": inst.clients.load(Ordering::Relaxed),
            "password": !u.ws_password.is_empty(),
            "path": format!("/u/{}", u.name),
        }),
    );
}

async fn upgrade(State(host): State<Arc<Host>>, uri: Uri, ws: WebSocketUpgrade) -> Response {
    let path = uri.path().to_string();
    ws.on_upgrade(move |socket| handle(host, path, socket))
}

pub fn info(core: &CoreRef) -> Value {
    json!({
        "instanceId": instance_id(core),
        "name": core.config.instance_name,
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "osVersion": "",
        "mode": "server",
        "darkMode": true,
        "source": "websocketServer",
    })
}

fn instance_id(core: &CoreRef) -> String {
    if let Some(id) = core.store.setting::<String>("instanceId") {
        return id;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let _ = core.store.set_setting("instanceId", &id);
    id
}

/// Verbindung eines Overlays. Zu welchem Benutzer sie gehört, ergibt sich aus dem Pfad
/// (`/u/<name>`), aus dem WebSocket-Passwort beim `Authenticate` oder – wenn es nur einen
/// Benutzer gibt – von selbst.
async fn handle(host: Arc<Host>, path: String, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    let fixed: Option<Arc<Instance>> = match path.trim_end_matches('/').strip_prefix("/u/") {
        Some(name) => match host.get(name) {
            Some(i) => Some(i),
            None => {
                let _ = tx.send(json!({ "status": "error", "error": format!("Benutzer {name} nicht gefunden") }).to_string());
                drop(tx);
                let _ = writer.await;
                return;
            }
        },
        None => {
            let all = host.instances();
            if all.len() == 1 {
                all.into_iter().next()
            } else {
                None
            }
        }
    };

    let client = Arc::new(Mutex::new(Client::default()));
    let salt = random_b64(32);
    let challenge = random_b64(32);
    let mut bound: Option<Arc<Instance>> = None;
    let mut fehlversuche = 0;
    let mut forward: Option<tokio::task::JoinHandle<()>> = None;

    let bind = |inst: &Arc<Instance>| -> tokio::task::JoinHandle<()> {
        inst.clients.fetch_add(1, Ordering::Relaxed);
        update_status(inst);
        let client = client.clone();
        let tx = tx.clone();
        let mut bus = inst.core.bus.subscribe();
        tokio::spawn(async move {
            loop {
                match bus.recv().await {
                    Ok(ev) => {
                        if !ev.public {
                            continue;
                        }
                        let send = {
                            let c = client.lock();
                            c.authenticated && c.wants(&ev)
                        };
                        if send && tx.send(ev.to_ws_json().to_string()).is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        })
    };

    let needs_auth = fixed
        .as_ref()
        .is_none_or(|i| !i.user.read().ws_password.is_empty());
    let hello_info = match &fixed {
        Some(i) => info(&i.core),
        None => {
            json!({ "name": host.config.instance_name, "version": env!("CARGO_PKG_VERSION"), "mode": "server", "source": "websocketServer" })
        }
    };
    let mut hello = json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "session": uuid::Uuid::new_v4().to_string(),
        "request": "Hello",
        "info": hello_info,
    });
    if needs_auth {
        hello["authentication"] = json!({ "salt": salt, "challenge": challenge });
    }
    if let Some(i) = &fixed {
        client.lock().authenticated = !needs_auth;
        forward = Some(bind(i));
        bound = Some(i.clone());
    }
    let _ = tx.send(hello.to_string());

    while let Some(Ok(msg)) = stream.next().await {
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => break,
            _ => continue,
        };
        let Ok(req) = serde_json::from_str::<Value>(&text) else {
            let _ = tx.send(json!({ "status": "error", "error": "Ungültiges JSON" }).to_string());
            continue;
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let request = req.get("request").and_then(|r| r.as_str()).unwrap_or("");

        if request == "Authenticate" {
            let given = req
                .get("authentication")
                .and_then(|a| a.as_str())
                .unwrap_or("");
            let found = match &bound {
                Some(i) => {
                    let pw = i.user.read().ws_password.clone();
                    (pw.is_empty()
                        || sha256_b64(&(sha256_b64(&(pw + &salt)) + &challenge)) == given)
                        .then(|| i.clone())
                }
                None => host.find_by_ws_auth(&salt, &challenge, given),
            };
            let reply = match found {
                Some(i) => {
                    if bound.is_none() {
                        forward = Some(bind(&i));
                        bound = Some(i);
                    }
                    client.lock().authenticated = true;
                    ok(&id, json!({}))
                }
                None => {
                    tracing::warn!("WebSocket-Anmeldung mit falschem Passwort");
                    // Durchprobieren ausbremsen
                    fehlversuche += 1;
                    if fehlversuche >= 5 {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    err(&id, "Authentication failed")
                }
            };
            let _ = tx.send(reply.to_string());
            continue;
        }

        let reply = match &bound {
            Some(inst) if client.lock().authenticated || request == "GetInfo" => {
                handle_request(&inst.core, &client, &req).await
            }
            _ if request == "GetInfo" => ok(&id, json!({ "info": hello["info"] })),
            _ => err(&id, "Authentication required"),
        };
        let _ = tx.send(reply.to_string());
    }

    if let Some(f) = forward {
        f.abort();
    }
    drop(tx);
    let _ = writer.await;
    if let Some(i) = bound {
        i.clients.fetch_sub(1, Ordering::Relaxed);
        update_status(&i);
    }
}

fn ok(id: &Value, extra: Value) -> Value {
    let mut v = json!({ "id": id, "status": "ok" });
    if let (Value::Object(m), Value::Object(e)) = (&mut v, extra) {
        m.extend(e);
    }
    v
}

fn err(id: &Value, msg: impl std::fmt::Display) -> Value {
    json!({ "id": id, "status": "error", "error": msg.to_string() })
}

fn parse_subs(events: &Value) -> Vec<(String, Vec<String>)> {
    events
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(src, kinds)| {
                    let kinds = kinds
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|k| k.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    (src.clone(), kinds)
                })
                .collect()
        })
        .unwrap_or_default()
}

async fn handle_request(core: &CoreRef, client: &Arc<Mutex<Client>>, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let request = req.get("request").and_then(|r| r.as_str()).unwrap_or("");

    match request {
        "Subscribe" => {
            let mut c = client.lock();
            for (src, kinds) in parse_subs(&req["events"]) {
                c.subs.entry(src).or_default().extend(kinds);
            }
            ok(&id, json!({ "events": c.subs_json() }))
        }
        "UnSubscribe" => {
            let mut c = client.lock();
            for (src, kinds) in parse_subs(&req["events"]) {
                if let Some(set) = c.subs.get_mut(&src) {
                    for k in kinds {
                        set.remove(&k);
                    }
                    if set.is_empty() {
                        c.subs.remove(&src);
                    }
                }
            }
            ok(&id, json!({ "events": c.subs_json() }))
        }
        "GetEvents" => ok(&id, json!({ "events": known_events() })),
        "GetInfo" => ok(&id, json!({ "info": info(core) })),
        "GetActions" => {
            let actions: Vec<Value> = core
                .store
                .actions()
                .iter()
                .map(|a| json!({ "id": a.id, "name": a.name, "group": a.group, "enabled": a.enabled, "subaction_count": a.sub_actions.len() }))
                .collect();
            ok(&id, json!({ "count": actions.len(), "actions": actions }))
        }
        "DoAction" => {
            let action = &req["action"];
            let key = action
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| action.get("name").and_then(|v| v.as_str()))
                .unwrap_or("");
            let mut args: Args = req
                .get("args")
                .and_then(|a| a.as_object())
                .cloned()
                .unwrap_or_default();
            if !core.doppelt.overlay_meldung(&args) {
                tracing::debug!("Meldung eines mehrfach offenen Overlays übersprungen");
                return ok(&id, json!({}));
            }
            args.insert("__source".into(), json!("WebsocketServer"));
            match core.run_action(key, args, false).await {
                Ok(_) => ok(&id, json!({})),
                Err(e) => err(&id, e),
            }
        }
        "GetBroadcaster" => {
            let status = core.status();
            let twitch = status
                .get("twitch")
                .and_then(|t| t.get("broadcaster"))
                .cloned();
            let mut platforms = serde_json::Map::new();
            let (mut connected, mut disconnected) = (vec![], vec![]);
            match twitch {
                Some(b) if !b.is_null() => {
                    platforms.insert("twitch".into(), b);
                    connected.push("twitch");
                }
                _ => disconnected.push("twitch"),
            }
            disconnected.extend(["youtube", "kick"]);
            ok(
                &id,
                json!({ "platforms": platforms, "connected": connected, "disconnected": disconnected }),
            )
        }
        "GetCommands" => {
            let cmds: Vec<Value> = core
                .store
                .commands()
                .iter()
                .map(|c| json!({ "id": c.id, "name": c.name, "enabled": c.enabled, "group": "", "commands": c.commands }))
                .collect();
            ok(&id, json!({ "count": cmds.len(), "commands": cmds }))
        }
        "GetGlobals" => {
            let persisted = req
                .get("persisted")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let vars: serde_json::Map<String, Value> = core
                .store
                .globals(persisted)
                .into_iter()
                .map(|(k, v)| (k.clone(), json!({ "name": k, "value": v })))
                .collect();
            ok(&id, json!({ "count": vars.len(), "variables": vars }))
        }
        "GetGlobal" => {
            let persisted = req
                .get("persisted")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let name = req.get("variable").and_then(|v| v.as_str()).unwrap_or("");
            match core.store.get_global(name, persisted) {
                Some(v) => ok(&id, json!({ "variable": { "name": name, "value": v } })),
                None => err(&id, format!("Variable {name} nicht gefunden")),
            }
        }
        "SendMessage" => {
            let platform = req
                .get("platform")
                .and_then(|v| v.as_str())
                .unwrap_or("twitch")
                .to_lowercase();
            let params = json!({
                "message": req.get("message").cloned().unwrap_or(Value::Null),
                "bot": req.get("bot").and_then(|v| v.as_bool()).unwrap_or(false),
                "__von": { "action": "Overlay oder Programm (WebSocket)" },
            });
            match core
                .call_op(&format!("{platform}.sendMessage"), params)
                .await
            {
                Ok(_) => ok(&id, json!({})),
                Err(e) => err(&id, e),
            }
        }
        "GetActiveViewers" => ok(&id, json!({ "count": 0, "viewers": [] })),
        "GetCodeTriggers" => {
            let l: Vec<Value> = core
                .code_trigger()
                .into_iter()
                .map(|n| json!({ "name": n }))
                .collect();
            ok(&id, json!({ "count": l.len(), "triggers": l }))
        }
        "ExecuteCodeTrigger" => {
            let name = req
                .get("triggerName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mut args: Args = req
                .get("args")
                .and_then(|a| a.as_object())
                .cloned()
                .unwrap_or_default();
            args.insert("triggerName".into(), json!(name));
            core.merke_code_trigger(name);
            core.bus
                .publish(Event::new("Custom", "CodeTrigger", args).internal());
            ok(&id, json!({}))
        }
        "GetCredits" | "TestCredits" | "ClearCredits" => {
            let op = match request {
                "GetCredits" => "credits.get",
                "TestCredits" => "credits.test",
                _ => "credits.clear",
            };
            match core.call_op(op, json!({})).await {
                Ok(v) => ok(&id, v),
                Err(e) => err(&id, e),
            }
        }
        "GetZaehler" => match core.call_op("zaehler.get", json!({})).await {
            Ok(v) => ok(&id, v),
            Err(e) => err(&id, e),
        },
        "GetSteam" => match core.call_op("steam.stand", json!({})).await {
            Ok(v) => ok(&id, json!({ "spiel": v["spiel"] })),
            Err(e) => err(&id, e),
        },
        "CreditsFertig" => match core.call_op("streamende.abspannFertig", json!({})).await {
            Ok(v) => ok(&id, v),
            Err(e) => err(&id, e),
        },
        "GetMultistream" | "StartMultistream" | "StopMultistream" => {
            let op = match request {
                "GetMultistream" => "multistream.dock",
                "StartMultistream" => "multistream.start",
                _ => "multistream.stop",
            };
            match core.call_op(op, json!({})).await {
                Ok(v) => ok(&id, v),
                Err(e) => err(&id, e),
            }
        }
        "" => err(&id, "Feld „request“ fehlt"),
        other => err(&id, format!("Request {other} wird noch nicht unterstützt")),
    }
}
