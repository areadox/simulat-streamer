//! WebSocket-Server, der sich wie der von Streamer.bot verhält.
//!
//! Unterstützt `Hello` mit Passwort-Challenge, `Authenticate`, `Subscribe`,
//! `UnSubscribe`, `GetEvents`, `GetActions`, `DoAction`, `GetInfo`,
//! `GetBroadcaster`, `GetCommands`, `GetGlobals`, `GetGlobal`, `SendMessage`,
//! `GetActiveViewers`, `GetCodeTriggers`, `ExecuteCodeTrigger` und die Credits-Anfragen.

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use sb_core::util::{random_b64, sha256_b64};
use sb_core::{Args, CoreRef, Event};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::mpsc;

/// Ereignisse, die `GetEvents` meldet (Auswahl, wächst mit den Modulen).
pub fn known_events() -> Value {
    json!({
        "General": ["Custom"],
        "Twitch": ["ChatMessage", "FirstWord", "Follow", "Sub", "ReSub", "GiftSub", "GiftBomb", "Cheer", "Raid",
                   "RewardRedemption", "StreamOnline", "StreamOffline", "Announcement", "PrimePaidUpgrade", "GiftPaidUpgrade", "PayItForward"],
        "Obs": ["Connected", "Disconnected", "SceneChanged", "StreamingStarted", "StreamingStopped", "RecordingStarted", "RecordingStopped", "Event"],
        "Custom": ["CodeTrigger"]
    })
}

static CLIENTS: AtomicUsize = AtomicUsize::new(0);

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

pub async fn start(core: CoreRef) -> anyhow::Result<()> {
    let app = Router::new().fallback(upgrade).with_state(core.clone());
    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], core.config.ws_port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("WebSocket-Server (Streamer.bot-kompatibel) auf ws://{addr}/");
    update_status(&core);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("WebSocket-Server beendet: {e}");
        }
    });
    Ok(())
}

fn update_status(core: &CoreRef) {
    core.set_status(
        "websocket",
        json!({ "port": core.config.ws_port, "clients": CLIENTS.load(Ordering::Relaxed), "password": !core.config.ws_password.is_empty() }),
    );
}

async fn upgrade(State(core): State<CoreRef>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| handle(core, socket))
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

async fn handle(core: CoreRef, socket: WebSocket) {
    CLIENTS.fetch_add(1, Ordering::Relaxed);
    update_status(&core);
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    let client = Arc::new(Mutex::new(Client {
        authenticated: core.config.ws_password.is_empty(),
        ..Default::default()
    }));
    let session = uuid::Uuid::new_v4().to_string();
    let salt = random_b64(32);
    let challenge = random_b64(32);

    let mut hello = json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "session": session,
        "request": "Hello",
        "info": info(&core),
    });
    if !core.config.ws_password.is_empty() {
        hello["authentication"] = json!({ "salt": salt, "challenge": challenge });
    }
    let _ = tx.send(hello.to_string());

    // Ereignisse an diesen Client weiterleiten
    let forward = {
        let client = client.clone();
        let tx = tx.clone();
        let mut bus = core.bus.subscribe();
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

    let expected_auth = if core.config.ws_password.is_empty() {
        String::new()
    } else {
        sha256_b64(&(sha256_b64(&(core.config.ws_password.clone() + &salt)) + &challenge))
    };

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
        let reply = handle_request(&core, &client, &req, &expected_auth).await;
        let _ = tx.send(reply.to_string());
    }

    forward.abort();
    drop(tx);
    let _ = writer.await;
    CLIENTS.fetch_sub(1, Ordering::Relaxed);
    update_status(&core);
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

async fn handle_request(
    core: &CoreRef,
    client: &Arc<Mutex<Client>>,
    req: &Value,
    expected_auth: &str,
) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let request = req.get("request").and_then(|r| r.as_str()).unwrap_or("");

    if request == "Authenticate" {
        let given = req
            .get("authentication")
            .and_then(|a| a.as_str())
            .unwrap_or("");
        if expected_auth.is_empty() || given == expected_auth {
            client.lock().authenticated = true;
            return ok(&id, json!({}));
        }
        tracing::warn!("WebSocket-Anmeldung mit falschem Passwort");
        return err(&id, "Authentication failed");
    }
    if !client.lock().authenticated && request != "GetInfo" {
        return err(&id, "Authentication required");
    }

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
        "GetCodeTriggers" => ok(&id, json!({ "count": 0, "triggers": [] })),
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
            core.bus
                .publish(Event::new("Custom", "CodeTrigger", args).internal());
            ok(&id, json!({}))
        }
        "GetCredits" | "TestCredits" => ok(&id, json!({ "credits": {} })),
        "ClearCredits" => ok(&id, json!({})),
        "" => err(&id, "Feld „request“ fehlt"),
        other => err(&id, format!("Request {other} wird noch nicht unterstützt")),
    }
}
