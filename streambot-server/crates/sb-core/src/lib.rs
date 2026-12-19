//! Kern des Streambot-Servers: Datenmodell, Speicher, Event-Bus, Action-Engine,
//! Befehle und Timer.

pub mod commands;
pub mod community;
pub mod config;
pub mod engine;
pub mod event;
pub mod files;
pub mod model;
pub mod sound;
pub mod store;
pub mod timers;
pub mod util;
pub mod vars;

pub use config::Config;
pub use event::{Args, Bus, Event};
pub use store::Store;

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use parking_lot::{Mutex, RwLock};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

pub type CoreRef = Arc<Core>;
type OpFuture = Pin<Box<dyn Future<Output = Result<Value>> + Send>>;
type OpFn = Arc<dyn Fn(CoreRef, Value) -> OpFuture + Send + Sync>;

/// Führt Skripte aus (umgesetzt in `sb-script`).
#[async_trait]
pub trait ScriptRunner: Send + Sync {
    /// Gibt die (evtl. geänderten) Argumente zurück und ob die Action weiterlaufen soll.
    async fn run(&self, core: CoreRef, name: &str, code: &str, args: Args) -> Result<(bool, Args)>;
}

/// Beschreibung einer Modul-Funktion für Oberfläche und Doku.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OpInfo {
    pub name: String,
    pub description: String,
}

pub struct Core {
    pub config: Config,
    pub store: Store,
    pub bus: Bus,
    pub http: reqwest::Client,
    ops: RwLock<HashMap<String, (OpFn, String)>>,
    script: OnceLock<Arc<dyn ScriptRunner>>,
    queues: Mutex<HashMap<String, tokio::sync::mpsc::UnboundedSender<engine::Job>>>,
    cooldowns: Mutex<HashMap<(uuid::Uuid, Option<String>), std::time::Instant>>,
    status: RwLock<BTreeMap<String, Value>>,
    stop: tokio::sync::watch::Sender<bool>,
}

impl Core {
    pub fn new(config: Config, store: Store) -> CoreRef {
        let core = Arc::new(Core {
            config,
            store,
            bus: Bus::default(),
            http: reqwest::Client::builder()
                .user_agent(concat!("streambot-server/", env!("CARGO_PKG_VERSION")))
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("HTTP-Client"),
            ops: RwLock::new(HashMap::new()),
            script: OnceLock::new(),
            queues: Mutex::new(HashMap::new()),
            cooldowns: Mutex::new(HashMap::new()),
            status: RwLock::new(BTreeMap::new()),
            stop: tokio::sync::watch::channel(false).0,
        });
        engine::register_core_ops(&core);
        core
    }

    /// Hintergrundaufgabe starten, die mit `stop()` endet.
    pub fn spawn_task<F>(&self, f: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let mut rx = self.stop.subscribe();
        tokio::spawn(async move {
            tokio::select! {
                _ = rx.wait_for(|s| *s) => {}
                _ = f => {}
            }
        });
    }

    /// Hält alle Hintergrundaufgaben dieser Instanz an (z. B. wenn ein Benutzer gelöscht wird).
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }

    pub fn is_stopped(&self) -> bool {
        *self.stop.borrow()
    }

    /// Modul-Funktion anmelden, z. B. `twitch.sendMessage`.
    pub fn register_op<F, Fut>(&self, name: &str, description: &str, f: F)
    where
        F: Fn(CoreRef, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value>> + Send + 'static,
    {
        let f: OpFn = Arc::new(move |c, v| Box::pin(f(c, v)));
        self.ops
            .write()
            .insert(name.to_string(), (f, description.to_string()));
    }

    pub async fn call_op(self: &Arc<Self>, name: &str, params: Value) -> Result<Value> {
        let f = self
            .ops
            .read()
            .get(name)
            .map(|(f, _)| f.clone())
            .ok_or_else(|| anyhow!("Unbekannte Funktion: {name}"))?;
        f(self.clone(), params).await
    }

    pub fn list_ops(&self) -> Vec<OpInfo> {
        let mut v: Vec<OpInfo> = self
            .ops
            .read()
            .iter()
            .map(|(n, (_, d))| OpInfo {
                name: n.clone(),
                description: d.clone(),
            })
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub fn set_script_runner(&self, runner: Arc<dyn ScriptRunner>) {
        let _ = self.script.set(runner);
    }

    pub fn script_runner(&self) -> Option<Arc<dyn ScriptRunner>> {
        self.script.get().cloned()
    }

    /// Status eines Moduls für die Oberfläche (z. B. `twitch`, `obs`).
    pub fn set_status(&self, module: &str, status: Value) {
        self.status.write().insert(module.to_string(), status);
    }

    pub fn status(&self) -> BTreeMap<String, Value> {
        self.status.read().clone()
    }

    /// Wie `CPH.WebsocketBroadcastJson`: schickt `General.Custom` an alle Abonnenten.
    pub fn broadcast_json(&self, json: &str) {
        let data: Value =
            serde_json::from_str(json).unwrap_or_else(|_| Value::String(json.to_string()));
        let args = match &data {
            Value::Object(m) => m.clone(),
            other => args! { "data" => other },
        };
        self.bus
            .publish(Event::new("General", "Custom", args).with_data(data));
    }
}
