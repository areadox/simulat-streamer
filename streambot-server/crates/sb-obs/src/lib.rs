//! OBS-Studio-Anbindung über OBS WebSocket 5 (in OBS ab Version 28 eingebaut).
//!
//! `obs.request` gibt Zugriff auf alle Anfragen des Protokolls, dazu gibt es
//! bequeme Funktionen wie `obs.setScene`.

use anyhow::{Result, anyhow, bail};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use sb_core::util::{sha256_b64, value_to_text};
use sb_core::{CoreRef, Event, args};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

const SETTINGS_KEY: &str = "obs.config";
/// Alle Ereignisgruppen ohne die sehr häufigen (Lautstärke usw.)
const EVENT_SUBSCRIPTIONS: u32 = 0x7FF;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObsConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub password: String,
}

fn default_host() -> String {
    "127.0.0.1".into()
}
fn default_port() -> u16 {
    4455
}

impl Default for ObsConfig {
    fn default() -> Self {
        ObsConfig {
            enabled: false,
            host: default_host(),
            port: default_port(),
            password: String::new(),
        }
    }
}

pub struct Obs {
    core: CoreRef,
    tx: Mutex<Option<mpsc::UnboundedSender<String>>>,
    pending: Mutex<HashMap<String, oneshot::Sender<Value>>>,
    restart: tokio::sync::Notify,
    state: Mutex<(bool, String)>,
    /// Aktuelle Programmszene, `None` = unbekannt
    scene: Mutex<Option<String>>,
}

impl Obs {
    fn config(&self) -> ObsConfig {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn set_state(&self, connected: bool, info: &str) {
        *self.state.lock() = (connected, info.to_string());
        self.publish_status();
    }

    fn publish_status(&self) {
        let cfg = self.config();
        let (connected, info) = self.state.lock().clone();
        // aktuelle Szene für „Alle Overlays zusammen“ (Ebenen je Szene)
        let scene = self.scene.lock().clone().filter(|_| connected);
        self.core.set_status(
            "obs",
            json!({ "enabled": cfg.enabled, "host": cfg.host, "port": cfg.port, "hasPassword": !cfg.password.is_empty(), "connected": connected, "info": info, "scene": scene }),
        );
    }

    /// Beliebige OBS-Anfrage, z. B. `SetCurrentProgramScene` mit `{"sceneName": "Pause"}`.
    pub async fn request(&self, request_type: &str, data: Value) -> Result<Value> {
        let tx = self
            .tx
            .lock()
            .clone()
            .ok_or_else(|| anyhow!("OBS ist nicht verbunden"))?;
        let id = uuid::Uuid::new_v4().to_string();
        let (done_tx, done_rx) = oneshot::channel();
        self.pending.lock().insert(id.clone(), done_tx);
        let msg = json!({ "op": 6, "d": { "requestType": request_type, "requestId": id, "requestData": data } });
        if tx.send(msg.to_string()).is_err() {
            self.pending.lock().remove(&id);
            bail!("OBS ist nicht verbunden");
        }
        let resp = match tokio::time::timeout(Duration::from_secs(10), done_rx).await {
            Ok(Ok(r)) => r,
            _ => {
                self.pending.lock().remove(&id);
                bail!("OBS antwortet nicht ({request_type})");
            }
        };
        let status = &resp["requestStatus"];
        if status["result"].as_bool() != Some(true) {
            bail!(
                "OBS {request_type}: {} ({})",
                status["comment"].as_str().unwrap_or("Fehler"),
                status["code"]
            );
        }
        Ok(resp.get("responseData").cloned().unwrap_or(Value::Null))
    }

    fn spawn(self: &Arc<Self>) {
        let me = self.clone();
        self.core.spawn_task(async move {
            let mut backoff = 2u64;
            loop {
                let cfg = me.config();
                if !cfg.enabled {
                    me.set_state(false, "ausgeschaltet");
                    me.restart.notified().await;
                    continue;
                }
                let started = std::time::Instant::now();
                tokio::select! {
                    res = me.run(&cfg) => {
                        if let Err(e) = res {
                            tracing::warn!("OBS: {e:#}");
                            me.set_state(false, &format!("{e:#}"));
                        }
                    }
                    _ = me.restart.notified() => { backoff = 0; }
                }
                *me.tx.lock() = None;
                *me.scene.lock() = None;
                me.pending.lock().clear();
                me.core
                    .bus
                    .publish(Event::new("Obs", "Disconnected", args! {}));
                if started.elapsed() > Duration::from_secs(60) {
                    backoff = 2;
                }
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).clamp(2, 30);
            }
        });
    }

    async fn run(self: &Arc<Self>, cfg: &ObsConfig) -> Result<()> {
        let url = format!("ws://{}:{}", cfg.host, cfg.port);
        let (ws, _) = tokio::time::timeout(
            Duration::from_secs(10),
            verbinden(&self.core.config, cfg, &url),
        )
        .await
        .map_err(|_| anyhow!("Zeitüberschreitung bei {url}"))??;
        let (mut sink, mut stream) = ws.split();

        // Hello -> Identify -> Identified
        let hello = next_json(&mut stream).await?;
        if hello["op"] != 0 {
            bail!("Unerwartete Antwort von OBS");
        }
        let mut identify = json!({ "rpcVersion": 1, "eventSubscriptions": EVENT_SUBSCRIPTIONS });
        if let Some(auth) = hello["d"].get("authentication") {
            if cfg.password.is_empty() {
                bail!("OBS verlangt ein Passwort");
            }
            let secret = sha256_b64(&(cfg.password.clone() + auth["salt"].as_str().unwrap_or("")));
            identify["authentication"] = json!(sha256_b64(
                &(secret + auth["challenge"].as_str().unwrap_or(""))
            ));
        }
        sink.send(Message::Text(
            json!({ "op": 1, "d": identify }).to_string().into(),
        ))
        .await?;
        let identified = next_json(&mut stream).await?;
        if identified["op"] != 2 {
            bail!("Anmeldung bei OBS fehlgeschlagen (Passwort?)");
        }

        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        *self.tx.lock() = Some(tx);
        let version = hello["d"]["obsWebSocketVersion"]
            .as_str()
            .unwrap_or("?")
            .to_string();
        self.set_state(
            true,
            &format!("verbunden mit {url} (obs-websocket {version})"),
        );
        tracing::info!("OBS verbunden ({url})");
        self.core
            .bus
            .publish(Event::new("Obs", "Connected", args! { "host" => cfg.host }));
        let me = self.clone();
        tokio::spawn(async move {
            if let Ok(r) = me.request("GetCurrentProgramScene", json!({})).await {
                me.szene_merken(&r["currentProgramSceneName"]);
            }
        });

        loop {
            tokio::select! {
                out = rx.recv() => {
                    let Some(text) = out else { bail!("intern beendet") };
                    sink.send(Message::Text(text.into())).await?;
                }
                msg = stream.next() => {
                    let text = match msg {
                        Some(Ok(Message::Text(t))) => t.to_string(),
                        Some(Ok(Message::Close(c))) => bail!("OBS hat die Verbindung geschlossen {c:?}"),
                        Some(Ok(_)) => continue,
                        Some(Err(e)) => return Err(e.into()),
                        None => bail!("Verbindung zu OBS beendet"),
                    };
                    let v: Value = serde_json::from_str(&text)?;
                    match v["op"].as_u64() {
                        Some(7) => {
                            let id = v["d"]["requestId"].as_str().unwrap_or_default().to_string();
                            if let Some(done) = self.pending.lock().remove(&id) {
                                let _ = done.send(v["d"].clone());
                            }
                        }
                        Some(5) => self.handle_event(&v["d"]),
                        _ => {}
                    }
                }
            }
        }
    }

    fn szene_merken(&self, name: &Value) {
        if let Some(n) = name.as_str() {
            *self.scene.lock() = Some(n.to_string());
            self.publish_status();
        }
    }

    fn handle_event(&self, d: &Value) {
        let typ = d["eventType"].as_str().unwrap_or("").to_string();
        let data = d["eventData"].clone();
        let mut a = data.as_object().cloned().unwrap_or_default();
        a.insert("eventType".into(), json!(typ));
        let bus = &self.core.bus;
        match typ.as_str() {
            "SceneNameChanged" => {
                if self.scene.lock().as_deref() == data["oldSceneName"].as_str() {
                    self.szene_merken(&data["sceneName"]);
                }
            }
            "CurrentProgramSceneChanged" => {
                self.szene_merken(&data["sceneName"]);
                bus.publish(Event::new(
                    "Obs",
                    "SceneChanged",
                    args! { "sceneName" => data["sceneName"], "scene" => data["sceneName"] },
                ));
            }
            "StreamStateChanged" | "RecordStateChanged" => {
                let what = if typ.starts_with("Stream") {
                    "Streaming"
                } else {
                    "Recording"
                };
                match data["outputState"].as_str().unwrap_or("") {
                    "OBS_WEBSOCKET_OUTPUT_STARTED" => {
                        bus.publish(Event::new("Obs", &format!("{what}Started"), a.clone()))
                    }
                    "OBS_WEBSOCKET_OUTPUT_STOPPED" => {
                        bus.publish(Event::new("Obs", &format!("{what}Stopped"), a.clone()))
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        bus.publish(Event::new("Obs", "Event", a));
    }
}

/// Verbindung zu OBS. Adressen im Tailscale-Netz erreicht nur der Tailscale-Container, deshalb
/// laufen sie über dessen SOCKS5-Proxy (nur gesetzt, wenn der Server im Internet steht).
async fn verbinden(
    conf: &sb_core::Config,
    cfg: &ObsConfig,
    url: &str,
) -> Result<(
    tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
    tokio_tungstenite::tungstenite::handshake::client::Response,
)> {
    let tcp = if !conf.tailscale_proxy.is_empty() && im_tailnet(&cfg.host) {
        socks5(&conf.tailscale_proxy, &cfg.host, cfg.port).await?
    } else {
        tokio::net::TcpStream::connect((cfg.host.trim_matches(['[', ']']), cfg.port)).await?
    };
    tcp.set_nodelay(true)?;
    Ok(tokio_tungstenite::client_async(url, tcp).await?)
}

/// Tailscale-Adresse: 100.64.0.0/10, fd7a:115c:a1e0::/48 oder ein Name auf `.ts.net`.
fn im_tailnet(host: &str) -> bool {
    use std::net::IpAddr;
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) => a.octets()[0] == 100 && a.octets()[1] & 0xc0 == 64,
        Ok(IpAddr::V6(a)) => a.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
        Err(_) => host
            .trim_end_matches('.')
            .to_lowercase()
            .ends_with(".ts.net"),
    }
}

/// SOCKS5 ohne Anmeldung (RFC 1928); den Namen löst der Proxy auf.
async fn socks5(proxy: &str, host: &str, port: u16) -> Result<tokio::net::TcpStream> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(proxy)
        .await
        .map_err(|_| anyhow!("Tailscale läuft nicht (Tab Dienste)"))?;
    let host = host.trim_matches(['[', ']']);
    s.write_all(&[5, 1, 0]).await?;
    let mut r = [0u8; 2];
    s.read_exact(&mut r).await?;
    if r != [5, 0] {
        bail!("Tailscale-Proxy lehnt ab");
    }
    let mut anfrage = vec![5, 1, 0];
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => {
            anfrage.push(1);
            anfrage.extend(a.octets());
        }
        Ok(std::net::IpAddr::V6(a)) => {
            anfrage.push(4);
            anfrage.extend(a.octets());
        }
        Err(_) => {
            anfrage.extend([3, u8::try_from(host.len())?]);
            anfrage.extend(host.as_bytes());
        }
    }
    anfrage.extend(port.to_be_bytes());
    s.write_all(&anfrage).await?;
    let mut kopf = [0u8; 4];
    s.read_exact(&mut kopf).await?;
    if kopf[1] != 0 {
        bail!("OBS ist über Tailscale nicht erreichbar ({host}:{port})");
    }
    let rest = match kopf[3] {
        1 => 4,
        4 => 16,
        _ => s.read_u8().await? as usize,
    };
    s.read_exact(&mut vec![0; rest + 2]).await?;
    Ok(s)
}

async fn next_json<S>(stream: &mut S) -> Result<Value>
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(10), stream.next())
            .await
            .map_err(|_| anyhow!("OBS antwortet nicht"))?;
        match msg {
            Some(Ok(Message::Text(t))) => return Ok(serde_json::from_str(&t)?),
            Some(Ok(Message::Close(c))) => bail!("OBS hat die Verbindung geschlossen {c:?}"),
            Some(Ok(_)) => continue,
            Some(Err(e)) => return Err(e.into()),
            None => bail!("Verbindung zu OBS beendet"),
        }
    }
}

fn p(v: &Value, k: &str) -> String {
    v.get(k).map(value_to_text).unwrap_or_default()
}

pub fn start(core: &CoreRef) -> Arc<Obs> {
    let obs = Arc::new(Obs {
        core: core.clone(),
        tx: Mutex::new(None),
        pending: Mutex::new(HashMap::new()),
        restart: tokio::sync::Notify::new(),
        state: Mutex::new((false, String::new())),
        scene: Mutex::new(None),
    });
    obs.publish_status();
    register_ops(core, &obs);
    obs.spawn();
    obs
}

macro_rules! op {
    ($core:expr, $obs:expr, $name:expr, $desc:expr, |$o:ident, $v:ident| $body:expr) => {{
        let o2 = $obs.clone();
        $core.register_op($name, $desc, move |_, $v| {
            let $o = o2.clone();
            async move { $body }
        });
    }};
}

fn register_ops(core: &CoreRef, obs: &Arc<Obs>) {
    op!(core, obs, "obs.status", "Verbindungsstatus", |o, _v| {
        o.publish_status();
        Ok(o.core.status().get("obs").cloned().unwrap_or(Value::Null))
    });
    op!(
        core,
        obs,
        "obs.configure",
        "Verbindung einstellen. {enabled, host, port, password?}",
        |o, v| {
            let mut cfg = o.config();
            if let Some(e) = v.get("enabled").and_then(|x| x.as_bool()) {
                cfg.enabled = e;
            }
            if let Some(h) = v.get("host").and_then(|x| x.as_str()) {
                cfg.host = h.trim().to_string();
            }
            if let Some(port) = v
                .get("port")
                .and_then(|x| x.as_u64().or_else(|| x.as_str()?.parse().ok()))
            {
                cfg.port = port as u16;
            }
            if let Some(pw) = v.get("password").and_then(|x| x.as_str()) {
                cfg.password = pw.to_string();
            }
            o.core.store.set_setting(SETTINGS_KEY, &cfg)?;
            o.restart.notify_one();
            o.publish_status();
            Ok(Value::Null)
        }
    );
    op!(
        core,
        obs,
        "obs.request",
        "Beliebige OBS-Anfrage. {requestType, requestData?}",
        |o, v| {
            o.request(
                &p(&v, "requestType"),
                v.get("requestData").cloned().unwrap_or(json!({})),
            )
            .await
        }
    );
    op!(
        core,
        obs,
        "obs.setScene",
        "Szene wechseln. {scene}",
        |o, v| {
            o.request(
                "SetCurrentProgramScene",
                json!({ "sceneName": p(&v, "scene") }),
            )
            .await
        }
    );
    op!(
        core,
        obs,
        "obs.getCurrentScene",
        "Aktuelle Szene",
        |o, _v| {
            let r = o.request("GetCurrentProgramScene", json!({})).await?;
            Ok(r.get("currentProgramSceneName")
                .or(r.get("sceneName"))
                .cloned()
                .unwrap_or(Value::Null))
        }
    );
    op!(
        core,
        obs,
        "obs.setSourceVisibility",
        "Quelle ein-/ausblenden. {scene, source, visible}",
        |o, v| {
            let scene = p(&v, "scene");
            let item = o
                .request(
                    "GetSceneItemId",
                    json!({ "sceneName": scene, "sourceName": p(&v, "source") }),
                )
                .await?;
            let visible = v.get("visible").and_then(|x| x.as_bool()).unwrap_or(true);
            o.request("SetSceneItemEnabled", json!({ "sceneName": scene, "sceneItemId": item["sceneItemId"], "sceneItemEnabled": visible })).await
        }
    );
    op!(
        core,
        obs,
        "obs.setFilterState",
        "Filter an/aus. {source, filter, enabled}",
        |o, v| {
            let enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
            o.request("SetSourceFilterEnabled", json!({ "sourceName": p(&v, "source"), "filterName": p(&v, "filter"), "filterEnabled": enabled })).await
        }
    );
    op!(
        core,
        obs,
        "obs.setInputMute",
        "Audioquelle stumm. {input, muted}",
        |o, v| {
            let muted = v.get("muted").and_then(|x| x.as_bool()).unwrap_or(true);
            o.request(
                "SetInputMute",
                json!({ "inputName": p(&v, "input"), "inputMuted": muted }),
            )
            .await
        }
    );
    op!(core, obs, "obs.startStream", "Stream starten", |o, _v| o
        .request("StartStream", json!({}))
        .await);
    op!(core, obs, "obs.stopStream", "Stream beenden", |o, _v| o
        .request("StopStream", json!({}))
        .await);
    op!(
        core,
        obs,
        "obs.startRecording",
        "Aufnahme starten",
        |o, _v| o.request("StartRecord", json!({})).await
    );
    op!(
        core,
        obs,
        "obs.stopRecording",
        "Aufnahme beenden",
        |o, _v| o.request("StopRecord", json!({})).await
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Config, Core, Store};

    /// Mini-OBS-Server, der Hello/Identify mit Passwort und eine Anfrage beantwortet.
    #[tokio::test]
    async fn talks_obs_websocket_5() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(sock).await.unwrap();
            let (salt, challenge) = ("c2FsdA==", "Y2hhbGxlbmdl");
            ws.send(Message::Text(json!({ "op": 0, "d": { "obsWebSocketVersion": "5.5.0", "rpcVersion": 1, "authentication": { "salt": salt, "challenge": challenge } } }).to_string().into())).await.unwrap();
            let ident: Value =
                serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
            let expected = sha256_b64(&(sha256_b64(&format!("geheim{salt}")) + challenge));
            assert_eq!(ident["d"]["authentication"], json!(expected));
            ws.send(Message::Text(
                json!({ "op": 2, "d": { "negotiatedRpcVersion": 1 } })
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            while let Some(Ok(m)) = ws.next().await {
                let req: Value = serde_json::from_str(m.to_text().unwrap()).unwrap();
                if req["d"]["requestType"] == "GetCurrentProgramScene" {
                    let resp = json!({ "op": 7, "d": { "requestType": "GetCurrentProgramScene", "requestId": req["d"]["requestId"], "requestStatus": { "result": true, "code": 100 }, "responseData": { "currentProgramSceneName": "Start" } } });
                    ws.send(Message::Text(resp.to_string().into()))
                        .await
                        .unwrap();
                    continue;
                }
                assert_eq!(req["d"]["requestType"], json!("SetCurrentProgramScene"));
                let resp = json!({ "op": 7, "d": { "requestType": "SetCurrentProgramScene", "requestId": req["d"]["requestId"], "requestStatus": { "result": true, "code": 100 } } });
                ws.send(Message::Text(resp.to_string().into()))
                    .await
                    .unwrap();
                ws.send(Message::Text(json!({ "op": 5, "d": { "eventType": "CurrentProgramSceneChanged", "eventIntent": 4, "eventData": { "sceneName": "Pause" } } }).to_string().into())).await.unwrap();
            }
        });

        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        core.store
            .set_setting(
                SETTINGS_KEY,
                &ObsConfig {
                    enabled: true,
                    host: "127.0.0.1".into(),
                    port,
                    password: "geheim".into(),
                },
            )
            .unwrap();
        let mut rx = core.bus.subscribe();
        let _obs = start(&core);
        for _ in 0..100 {
            if core
                .call_op("obs.setScene", json!({ "scene": "Pause" }))
                .await
                .is_ok()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        loop {
            let ev = tokio::time::timeout(Duration::from_secs(5), rx.recv())
                .await
                .unwrap()
                .unwrap();
            if ev.name() == "Obs.SceneChanged" {
                assert_eq!(ev.args["sceneName"], json!("Pause"));
                assert_eq!(core.status()["obs"]["scene"], json!("Pause"));
                break;
            }
        }
    }
}
