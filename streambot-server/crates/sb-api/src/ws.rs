//! WebSocket-Server, der sich wie der von Streamer.bot verhält.
//!
//! Unterstützt `Hello` mit Passwort-Challenge, `Authenticate`, `Subscribe`,
//! `UnSubscribe`, `GetEvents`, `GetActions`, `DoAction`, `GetInfo`,
//! `GetBroadcaster`, `GetCommands`, `GetGlobals`, `GetGlobal`, `SendMessage`,
//! `GetActiveViewers`, `GetCodeTriggers`, `ExecuteCodeTrigger` und die Credits-Anfragen. Eigene Erweiterungen
//! kommen dazu, z. B. `GetMusik`, `MusikStand`, `MusikAntwort`, `GiveawayPreise` und
//! `ToolEinstellungen`.

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::Uri;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use sb_core::gemeinsam::Was;
use sb_core::util::random_b64;
use sb_core::{Args, CoreRef, Event};
use sb_host::{Host, Instance};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::{Notify, mpsc};

/// So viel darf für eine Verbindung liegen bleiben. Wer mehr nicht abholt, hängt und wird getrennt;
/// Overlays verbinden sich danach von selbst neu.
const MAX_OFFEN: usize = 8 << 20;
/// Lebenszeichen: Jeder Browser und jede WebSocket-Bibliothek antwortet darauf von selbst.
const PING: Duration = Duration::from_secs(30);
/// So lange ohne irgendeine Nachricht (auch keine Antwort auf [`PING`]) gilt die Gegenseite als weg.
const STILLE: Duration = Duration::from_secs(90);

/// Ausgehende Nachrichten einer Verbindung mit begrenztem Rückstand.
#[derive(Clone)]
struct Ausgang {
    tx: mpsc::UnboundedSender<String>,
    /// Bytes, die noch nicht verschickt sind
    offen: Arc<AtomicUsize>,
    voll: Arc<Notify>,
}

impl Ausgang {
    fn neu() -> (Self, mpsc::UnboundedReceiver<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let a = Ausgang {
            tx,
            offen: Default::default(),
            voll: Default::default(),
        };
        (a, rx)
    }

    /// `false`, wenn die Verbindung beendet ist oder zu weit zurückliegt. Eine einzelne große
    /// Antwort geht immer, es zählt nur, was davor noch wartet.
    fn send(&self, text: String) -> bool {
        if self.offen.load(Ordering::Relaxed) > MAX_OFFEN {
            self.voll.notify_one();
            return false;
        }
        self.offen.fetch_add(text.len(), Ordering::Relaxed);
        self.tx.send(text).is_ok()
    }
}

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
                   "ChatMessageDeleted", "ChatCleared", "ChatUserCleared", "SubscriptionEnded",
                   "SharedChatSessionBegin", "SharedChatSessionUpdate", "SharedChatSessionEnd"],
        "YouTube": ["Message", "SuperChat", "SuperSticker", "NewSponsor", "MemberMileStone", "MembershipGift", "GiftMembershipReceived",
                    "JewelsGifted", "MessageDeleted", "UserBanned", "UserTimedOut", "BroadcastStarted", "BroadcastEnded"],
        "Kick": ["ChatMessage", "Follow", "Subscription", "Resubscription", "GiftSubscription", "MassGiftSubscription", "KicksGifted",
                 "RewardRedemption", "StreamOnline", "StreamOffline", "ChannelUpdate", "UserBanned", "UserTimedOut"],
        "Obs": ["Connected", "Disconnected", "SceneChanged", "StreamingStarted", "StreamingStopped", "RecordingStarted", "RecordingStopped", "Event"],
        "Custom": ["CodeTrigger"],
        "Dateien": ["Einstellungen"],
        "Offline": ["Spielnamen"],
        "StreamElements": ["Tip"],
        "Streamlabs": ["Donation"],
        "Kofi": ["Donation", "Subscription", "Resubscription", "ShopOrder", "Commission"],
        "PayPal": ["Donation"],
        "Kanalwache": ["KanalLive"],
        "Steam": ["GameStarted", "GameStopped", "Achievement"],
        "Musik": ["TitelGestartet"],
        "Discord": ["Message", "MemberJoin", "MemberLeave", "SlashCommand"]
    })
}

#[derive(Default)]
struct Client {
    authenticated: bool,
    /// Quelle -> Ereignistypen (`*` = alle)
    subs: BTreeMap<String, BTreeSet<String>>,
    /// Zeigt den Chat nur an und will auch Nachrichten aus den Chats der Mitstreamer
    /// (`"gemeinsamerChat": true` beim `Subscribe`, siehe `sb_core::gemeinsam`)
    gemeinsamer_chat: bool,
    /// Kennung, unter der diese Verbindung Musik meldet (Jellyfin Stream Music)
    musik: Option<String>,
    /// Hochgeladenes Overlay ohne Freigabe: darf nur lesen (`sb_core::overlay_rechte`)
    nur_anzeigen: bool,
}

/// Was ein Overlay ohne Freigabe anfragen darf
const NUR_LESEN: &[&str] = &[
    "Subscribe",
    "UnSubscribe",
    "GetEvents",
    "GetInfo",
    "GetBroadcaster",
    "GetActiveViewers",
    "GetCredits",
    "GetZaehler",
    "GetSteam",
    "GetMusik",
];

impl Client {
    fn wants(&self, ev: &Event) -> bool {
        let erlaubt = if self.gemeinsamer_chat && ev.is_chat() {
            ev.darf(Was::Anzeigen)
        } else {
            ev.darf_wirken()
        };
        erlaubt
            && self.subs.iter().any(|(src, kinds)| {
                (src == "*" || src.eq_ignore_ascii_case(&ev.source))
                    && (kinds.contains("*")
                        || kinds.iter().any(|k| k.eq_ignore_ascii_case(&ev.kind)))
            })
    }

    fn subs_json(&self) -> Value {
        json!(self.subs)
    }
}

pub async fn start(host: Arc<Host>) -> anyhow::Result<()> {
    let mut app = Router::new().fallback(upgrade).with_state(host.clone());
    // Die Overlays laufen hier statt auf dem Port der Weboberfläche: Für den Browser ist das eine andere
    // Herkunft, sie kommen damit nicht an deren Anmeldung. Diesen Port braucht jedes Overlay ohnehin.
    if host.config.overlay_port == Some(host.config.ws_port) {
        app = app.merge(crate::http::overlay_router(host.clone()));
    }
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

/// Ein eigenes Programm (Giveaway-Tool, Chat-Collection …) stellt sich vor:
/// `{"request": "ToolAnmelden", "tool", "name", "version", "stand"?, "fehler"?}`.
/// Wiederholt es das, gelten die neuen Angaben. Angezeigt wird es im Tab „Dienste“.
fn tool_anmelden(inst: &Instance, verbindung: u64, req: &Value) -> Result<(), &'static str> {
    let text = |k: &str, max: usize| -> String {
        let t = req[k].as_str().unwrap_or("").trim();
        t.chars().take(max).collect()
    };
    let tool = text("tool", 40).to_lowercase();
    if tool.is_empty() {
        return Err("Feld „tool“ fehlt");
    }
    let mut l = inst.tools.lock();
    let seit = l
        .iter()
        .find(|(v, t, _)| *v == verbindung && *t == tool)
        .map(|(_, _, x)| x["seit"].clone())
        .unwrap_or_else(|| json!(chrono::Utc::now().to_rfc3339()));
    // eine Verbindung ist genau ein Programm
    l.retain(|(v, _, _)| *v != verbindung);
    let angaben = json!({
        "name": text("name", 60), "version": text("version", 30),
        "stand": text("stand", 200), "fehler": text("fehler", 200), "seit": seit,
    });
    inst.core
        .merke_tool_version(&tool, angaben["version"].as_str().unwrap_or(""));
    l.push((verbindung, tool, angaben));
    tools_status(inst, &l);
    Ok(())
}

/// Einstellungen, die man im Reiter des Programms ändern kann (`sb_core`, `tooleinstellungen.rs`).
/// Änderungen gehen nur an diese Verbindung.
fn tool_einstellungen(
    inst: &Instance,
    verbindung: u64,
    req: &Value,
    tx: &Ausgang,
) -> anyhow::Result<()> {
    let tool = inst
        .tools
        .lock()
        .iter()
        .find_map(|(v, t, _)| (*v == verbindung).then(|| t.clone()));
    let tool = tool.ok_or_else(|| anyhow::anyhow!("Erst mit ToolAnmelden vorstellen"))?;
    let tx = tx.clone();
    inst.core
        .tool_einstellungen_empfangen(&tool, verbindung, req, Box::new(move |t| tx.send(t)))
}

fn tool_abmelden(inst: &Instance, verbindung: u64) {
    inst.core.tool_einstellungen_vergessen(verbindung);
    let mut l = inst.tools.lock();
    let vorher = l.len();
    l.retain(|(v, _, _)| *v != verbindung);
    if l.len() != vorher {
        tools_status(inst, &l);
    }
}

/// Läuft ein Tool mehrfach, zählt die Verbindung, die sich zuletzt gemeldet hat.
fn tools_status(inst: &Instance, l: &[(u64, String, Value)]) {
    let m: serde_json::Map<String, Value> =
        l.iter().map(|(_, t, x)| (t.clone(), x.clone())).collect();
    let giveaway_weg = !m.contains_key("giveaway_tool");
    inst.core.set_status("tools", Value::Object(m));
    if giveaway_weg {
        inst.core.giveaway_preise_vergessen();
    }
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

/// Reicht für die EVE-Assets des Giveaway-Tools, die größte Nachricht, die es gibt
const MAX_NACHRICHT: usize = 16 << 20;

async fn upgrade(State(host): State<Arc<Host>>, uri: Uri, ws: WebSocketUpgrade) -> Response {
    let path = uri.path().to_string();
    ws.max_message_size(MAX_NACHRICHT)
        .max_frame_size(MAX_NACHRICHT)
        .on_upgrade(move |socket| handle(host, path, socket))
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
    let (tx, mut rx) = Ausgang::neu();
    let (offen, voll) = (tx.offen.clone(), tx.voll.clone());
    let mut writer = tokio::spawn(async move {
        let senden = async {
            let mut ping = tokio::time::interval(PING);
            ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                let (msg, laenge) = tokio::select! {
                    text = rx.recv() => match text {
                        Some(t) => { let n = t.len(); (Message::Text(t.into()), n) }
                        None => break,
                    },
                    _ = ping.tick() => (Message::Ping(Default::default()), 0),
                };
                if sink.send(msg).await.is_err() {
                    break;
                }
                offen.fetch_sub(laenge, Ordering::Relaxed);
            }
        };
        tokio::select! {
            _ = senden => {}
            _ = voll.notified() => {
                tracing::warn!("WebSocket: Ein Overlay oder Programm holt seine Nachrichten nicht mehr ab, Verbindung getrennt");
            }
        }
    });

    let fixed: Option<Arc<Instance>> = match path.trim_end_matches('/').strip_prefix("/u/") {
        Some(name) => match host.get(name) {
            Some(i) => Some(i),
            None => {
                tx.send(json!({ "status": "error", "error": format!("Benutzer {name} nicht gefunden") }).to_string());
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

    static NUMMER: AtomicU64 = AtomicU64::new(0);
    let verbindung = NUMMER.fetch_add(1, Ordering::Relaxed);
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
                        if send && !tx.send(ev.to_ws_json().to_string()) {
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
    tx.send(hello.to_string());

    let mut writer_fertig = false;
    loop {
        let msg = tokio::select! {
            m = tokio::time::timeout(STILLE, stream.next()) => match m {
                Ok(Some(Ok(m))) => m,
                _ => break,
            },
            _ = &mut writer => {
                writer_fertig = true;
                break;
            }
            // Benutzer gelöscht oder neu gestartet: seine Overlays und Programme verbinden sich neu
            _ = async {
                match &bound {
                    Some(i) => i.core.gestoppt().await,
                    None => std::future::pending().await,
                }
            } => break,
        };
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => break,
            _ => continue,
        };
        let Ok(req) = serde_json::from_str::<Value>(&text) else {
            tx.send(json!({ "status": "error", "error": "Ungültiges JSON" }).to_string());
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
                    (pw.is_empty() || sb_host::ws_antwort(&pw, &salt, &challenge) == given)
                        .then(|| i.clone())
                }
                None => host.find_by_ws_auth(&salt, &challenge, given),
            };
            let nur_anzeigen = found.is_none();
            let found = found.or_else(|| match &bound {
                Some(i) => i.ist_anzeige(&salt, &challenge, given).then(|| i.clone()),
                None => host.find_by_anzeige_auth(&salt, &challenge, given),
            });
            let reply = match found {
                Some(i) => {
                    if bound.is_none() {
                        forward = Some(bind(&i));
                        bound = Some(i);
                    }
                    let mut c = client.lock();
                    c.authenticated = true;
                    c.nur_anzeigen = nur_anzeigen;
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
            tx.send(reply.to_string());
            continue;
        }

        let gesperrt = client.lock().nur_anzeigen && !NUR_LESEN.contains(&request);
        let reply = match &bound {
            _ if gesperrt => err(
                &id,
                "Dieses Overlay darf nur anzeigen. Freigeben kannst du es unter Overlays → Eigene Overlays",
            ),
            Some(inst) if request == "ToolAnmelden" && client.lock().authenticated => {
                match tool_anmelden(inst, verbindung, &req) {
                    Ok(()) => ok(&id, json!({})),
                    Err(e) => err(&id, e),
                }
            }
            Some(inst) if request == "ToolEinstellungen" && client.lock().authenticated => {
                match tool_einstellungen(inst, verbindung, &req, &tx) {
                    Ok(()) => ok(&id, json!({})),
                    Err(e) => err(&id, e),
                }
            }
            Some(inst) if client.lock().authenticated || request == "GetInfo" => {
                handle_request(&inst.core, &client, &req).await
            }
            _ if request == "GetInfo" => ok(&id, json!({ "info": hello["info"] })),
            _ => err(&id, "Authentication required"),
        };
        tx.send(reply.to_string());
    }

    if let Some(f) = forward {
        f.abort();
    }
    if let Some(i) = &bound {
        tool_abmelden(i, verbindung);
    }
    drop(tx);
    // den Rest noch verschicken, aber nicht auf eine tote Gegenseite warten
    if !writer_fertig
        && tokio::time::timeout(Duration::from_secs(5), &mut writer)
            .await
            .is_err()
    {
        writer.abort();
    }
    if let Some(i) = bound {
        let musik = client.lock().musik.take();
        if let Some(verbindung) = musik {
            let v = json!({ "verbindung": verbindung });
            let _ = i.core.call_op("musik.getrennt", v).await;
        }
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
            if let Some(an) = req["gemeinsamerChat"].as_bool() {
                c.gemeinsamer_chat = an;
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
        // Giveaway-Tool: Preisliste und EVE-Assets, die man hier bearbeiten kann
        "GiveawayPreise" => match core.giveaway_preise_empfangen(req) {
            Ok(()) => ok(&id, json!({})),
            Err(e) => err(&id, e),
        },
        "KanalwacheLive" => match core.kanalwache_live(req) {
            Ok(neu) => ok(&id, json!({ "neu": neu })),
            Err(e) => err(&id, e),
        },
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
        "GetSpielnamen" => {
            let p = json!({ "id": req["spiel"] });
            match core.call_op("offline.spielnamen", p).await {
                Ok(v) => ok(&id, v),
                Err(e) => err(&id, e),
            }
        }
        "GetSteam" => match core.call_op("steam.stand", json!({})).await {
            Ok(v) => ok(&id, json!({ "spiel": v["spiel"] })),
            Err(e) => err(&id, e),
        },
        "GetMusik" => match core.call_op("musik.stand", json!({ "bild": true })).await {
            Ok(v) => ok(&id, json!({ "musik": v })),
            Err(e) => err(&id, e),
        },
        // Jellyfin Stream Music: laufender Titel und Antwort auf einen Songwunsch
        "MusikStand" | "MusikAntwort" => {
            let mut v = req.clone();
            let op = if request == "MusikStand" {
                let mut c = client.lock();
                let verbindung = c
                    .musik
                    .get_or_insert_with(|| uuid::Uuid::new_v4().to_string());
                v["verbindung"] = json!(verbindung);
                "musik.empfangen"
            } else {
                "musik.antwort"
            };
            match core.call_op(op, v).await {
                Ok(_) => ok(&id, json!({})),
                Err(e) => err(&id, e),
            }
        }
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
        "SetStartcheck" => {
            let p = json!({ "id": req["punkt"], "ok": req["ok"] });
            match core.call_op("startcheck.haken", p).await {
                Ok(_) => ok(&id, json!({})),
                Err(e) => err(&id, e),
            }
        }
        "" => err(&id, "Feld „request“ fehlt"),
        other => err(&id, format!("Request {other} wird noch nicht unterstützt")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rueckstand_ist_begrenzt() {
        let (a, mut rx) = Ausgang::neu();
        // eine große Antwort geht, danach ist Schluss, bis sie abgeholt ist
        assert!(a.send("x".repeat(MAX_OFFEN + 1)));
        assert!(!a.send("y".into()));
        a.voll.notified().await;
        assert_eq!(rx.recv().await.unwrap().len(), MAX_OFFEN + 1);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn fremder_chat_nur_wenn_erlaubt() {
        let mut r = sb_core::gemeinsam::Regeln::default();
        let mut ev = Event::new(
            "Twitch",
            "ChatMessage",
            sb_core::args! { "message" => "!sa start", "isFromSharedChatGuest" => true },
        );
        r.eintragen(&mut ev);
        let mut c = Client::default();
        c.subs
            .insert("Twitch".into(), ["ChatMessage".to_string()].into());
        // Overlays, die selbst auf Befehle hören, bekommen nichts, das Chat-Overlay schon
        assert!(!c.wants(&ev));
        c.gemeinsamer_chat = true;
        assert!(c.wants(&ev));
        r.anzeigen = false;
        r.befehle = true;
        r.eintragen(&mut ev);
        assert!(!c.wants(&ev));
        c.gemeinsamer_chat = false;
        assert!(c.wants(&ev));
    }
}
