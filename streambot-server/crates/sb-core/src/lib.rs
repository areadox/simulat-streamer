//! Kern des Simulat-Streamers: Datenmodell, Speicher, Event-Bus, Action-Engine,
//! Befehle und Timer.

pub mod commands;
pub mod community;
pub mod config;
pub mod dashboard;
pub mod doppelt;
pub mod einstellungen;
pub mod engine;
pub mod event;
mod fernsteuerung;
pub mod files;
pub mod gemeinsam;
mod giveawaypreise;
mod grenzen;
mod kanalwache;
pub mod model;
pub mod module_ops;
pub mod netz;
pub mod offline;
pub mod overlay_ops;
pub mod overlay_rechte;
pub mod rechte;
pub mod sb_codes;
pub mod sbimport;
mod sicherungsort;
pub mod sound;
pub mod store;
pub mod timers;
mod tooleinstellungen;
pub mod tools;
pub mod tresor;
pub mod util;
pub mod vars;

/// Versionsnummer wie auf der Release-Seite. In `streambot-server/VERSION` steht dahinter noch die
/// Nummer der Vorabversion (`1.0.0-2`). Sie fehlt hier, weil dieselben Dateien später stabil werden.
pub const VERSION: &str = {
    let datei = include_str!("../../../VERSION");
    let mut i = 0;
    while datei.as_bytes()[i] != b'-' {
        i += 1;
    }
    datei.split_at(i).0
};

pub use config::Config;
pub use event::{Args, Bus, Event};
pub use store::Store;
pub use tresor::Tresor;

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

    /// C#-Skript aus Streamer.bot übersetzen (falls die Skriptsprache das kann).
    fn translate_csharp(&self, _cs: &str) -> Option<sbimport::CsTranslation> {
        None
    }
}

/// Beschreibung einer Modul-Funktion für Oberfläche und Doku.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OpInfo {
    pub name: String,
    pub description: String,
    /// nicht in Actions und Skripten, siehe `rechte.rs`
    #[serde(rename = "nurOberflaeche")]
    pub nur_oberflaeche: bool,
}

/// Code-Trigger der eigenen Tools (Giveaway-Tool, Chat-Collection), damit sie im Editor gleich auswählbar sind
pub const BEKANNTE_CODE_TRIGGER: &[&str] = &[
    "giveaway_open",
    "giveaway_join",
    "giveaway_cancel",
    "giveaway_draw",
    "giveaway_winner",
    "giveaway_claimed",
    "giveaway_claim_expired",
    "giveaway_redraw",
    "giveaway_prize_expired",
    "giveaway_reset",
    "chatcollection_draw",
    "chatcollection_new",
    "chatcollection_shiny",
    "chatcollection_complete",
];

pub struct Core {
    pub config: Config,
    pub store: Store,
    pub bus: Bus,
    pub http: reqwest::Client,
    netz: netz::Sperre,
    grenzen: grenzen::Grenzen,
    ops: RwLock<HashMap<String, (OpFn, String)>>,
    /// Spiele-Module der Offline-Tools
    offline: RwLock<Vec<&'static offline::Modul>>,
    script: OnceLock<Arc<dyn ScriptRunner>>,
    queues: Mutex<HashMap<String, engine::QueueHandle>>,
    /// letzte Action-Läufe (für den Verlauf in der Oberfläche)
    history: Mutex<std::collections::VecDeque<engine::RunRecord>>,
    /// gesendete Chatnachrichten und Schutz vor doppelten Meldungen
    pub doppelt: doppelt::Doppelt,
    /// von Kanalwache gemeldete Kanäle
    kanalwache: kanalwache::Gemeldet,
    /// was Giveaway-Tool und Chat-Collection gemeldet haben
    fernsteuerung: fernsteuerung::Stand,
    giveaway_preise: giveawaypreise::Preise,
    tool_einstellungen: tooleinstellungen::ToolEinstellungen,
    cooldowns: Mutex<HashMap<(uuid::Uuid, Option<String>), std::time::Instant>>,
    status: RwLock<BTreeMap<String, Value>>,
    /// begonnene Anmeldung an einer Nextcloud (zweiter Ort der Sicherungen)
    nextcloud: Mutex<Option<sicherungsort::Anmeldung>>,
    stop: tokio::sync::watch::Sender<bool>,
}

impl Core {
    pub fn new(config: Config, store: Store) -> CoreRef {
        let netz = netz::Sperre::neu(config.internet);
        let http = netz::schuetzen(
            reqwest::Client::builder()
                .user_agent(format!("streambot-server/{VERSION}"))
                .timeout(std::time::Duration::from_secs(30)),
            netz.clone(),
        )
        .build()
        .expect("HTTP-Client");
        let core = Arc::new(Core {
            config,
            store,
            bus: Bus::default(),
            http,
            netz,
            grenzen: Default::default(),
            ops: RwLock::new(HashMap::new()),
            offline: RwLock::default(),
            script: OnceLock::new(),
            queues: Mutex::new(HashMap::new()),
            history: Mutex::new(std::collections::VecDeque::new()),
            doppelt: Default::default(),
            kanalwache: Default::default(),
            fernsteuerung: Default::default(),
            giveaway_preise: Default::default(),
            tool_einstellungen: Default::default(),
            cooldowns: Mutex::new(HashMap::new()),
            status: RwLock::new(BTreeMap::new()),
            nextcloud: Mutex::new(None),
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

    /// Wartet auf `stop()`: offene Verbindungen eines gelöschten Benutzers enden damit.
    pub fn gestoppt(&self) -> impl Future<Output = ()> + Send + use<> {
        let mut rx = self.stop.subscribe();
        async move {
            let _ = rx.wait_for(|s| *s).await;
        }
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

    pub async fn call_op(self: &Arc<Self>, name: &str, mut params: Value) -> Result<Value> {
        let f = self
            .ops
            .read()
            .get(name)
            .map(|(f, _)| f.clone())
            .ok_or_else(|| anyhow!("Unbekannte Funktion: {name}"))?;
        // Chatnachrichten mitschreiben, um doppelte zu finden (`__von` = welche Action schreibt)
        let von = params
            .as_object_mut()
            .filter(|_| name != "chat.sendMessage")
            .and_then(|m| m.remove("__von"))
            .unwrap_or(Value::Null);
        let gesendet = match name {
            "twitch.sendMessage" | "twitch.announce" => "twitch",
            "youtube.sendMessage" => "youtube",
            "kick.sendMessage" => "kick",
            _ => return f(self.clone(), params).await,
        };
        let text = params["message"].clone();
        let r = f(self.clone(), params).await?;
        self.doppelt
            .gesendet(gesendet, &util::value_to_text(&text), &von);
        Ok(r)
    }

    pub fn list_ops(&self) -> Vec<OpInfo> {
        let mut v: Vec<OpInfo> = self
            .ops
            .read()
            .iter()
            .map(|(n, (_, d))| OpInfo {
                name: n.clone(),
                description: d.clone(),
                nur_oberflaeche: rechte::NUR_OBERFLAECHE.contains(&n.as_str()),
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

    fn backup_dir(&self) -> std::path::PathBuf {
        self.config.data_dir.join("backups")
    }

    /// Sicherung der Datenbank als `backups/streambot-JJJJ-MM-TT.db` (eine pro Tag, 7 Tage).
    pub async fn backup_now(self: &Arc<Self>) -> Result<String> {
        let dir = self.backup_dir();
        std::fs::create_dir_all(&dir)?;
        let name = format!("streambot-{}.db", chrono::Local::now().format("%Y-%m-%d"));
        let core = self.clone();
        let path = dir.join(&name);
        tokio::task::spawn_blocking(move || core.store.backup_to(&path)).await??;
        // alte Sicherungen aufräumen
        let mut alle = self.list_backups();
        alle.sort_by(|a, b| b["name"].as_str().cmp(&a["name"].as_str()));
        let mut weg = Vec::new();
        for alt in alle.iter().skip(7) {
            if let Some(n) = alt["name"].as_str() {
                let _ = std::fs::remove_file(dir.join(n));
                weg.push(n.to_string());
            }
        }
        tracing::info!("Sicherung {name} angelegt");
        self.an_zweiten_ort(&dir.join(&name), &name, &weg).await;
        Ok(name)
    }

    pub fn list_backups(&self) -> Vec<Value> {
        let mut v: Vec<Value> = std::fs::read_dir(self.backup_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                if !(name.starts_with("streambot-") && name.ends_with(".db")) {
                    return None;
                }
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                Some(serde_json::json!({ "name": name, "size": size }))
            })
            .collect();
        v.sort_by(|a, b| b["name"].as_str().cmp(&a["name"].as_str()));
        v
    }

    /// Pfad einer Sicherung (nur Dateinamen aus `list_backups`).
    pub fn backup_path(&self, name: &str) -> Option<std::path::PathBuf> {
        if name.contains('/')
            || name.contains('\\')
            || !name.starts_with("streambot-")
            || !name.ends_with(".db")
        {
            return None;
        }
        let p = self.backup_dir().join(name);
        p.is_file().then_some(p)
    }

    /// Tägliche Sicherung im Hintergrund (beim Start und dann alle 24 Stunden).
    pub fn spawn_backups(self: &Arc<Self>) {
        let core = self.clone();
        self.spawn_task(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            loop {
                if let Err(e) = core.backup_now().await {
                    tracing::warn!("Sicherung fehlgeschlagen: {e:#}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(24 * 3600)).await;
            }
        });
    }

    /// Name eines Code-Triggers merken (nur neue, die bekannten stehen schon in der Liste) (für die Auswahl im Editor), z. B. `giveaway_winner`.
    pub fn merke_code_trigger(&self, name: &str) {
        let name = name.trim();
        if name.is_empty() || name.len() > 100 {
            return;
        }
        let mut l: Vec<String> = self.store.setting("codeTrigger").unwrap_or_default();
        if l.iter().any(|n| n == name) || BEKANNTE_CODE_TRIGGER.contains(&name) {
            return;
        }
        l.push(name.to_string());
        l.sort();
        l.truncate(300);
        let _ = self.store.set_setting("codeTrigger", &l);
    }

    /// Bisher gesehene Code-Trigger-Namen plus die bekannten der eigenen Tools
    pub fn code_trigger(&self) -> Vec<String> {
        let mut l: Vec<String> = self.store.setting("codeTrigger").unwrap_or_default();
        for n in BEKANNTE_CODE_TRIGGER {
            if !l.iter().any(|x| x == n) {
                l.push(n.to_string());
            }
        }
        l.sort();
        l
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
