//! Ereignisse und der interne Event-Bus.

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use std::sync::Arc;
use tokio::sync::broadcast;

pub type Args = Map<String, Value>;

/// Ein Ereignis, z. B. `Twitch.Follow` oder `General.Custom`.
#[derive(Debug, Clone)]
pub struct Event {
    /// Quelle wie bei Streamer.bot: `Twitch`, `General`, `Obs`, `Command` …
    pub source: String,
    /// Ereignis innerhalb der Quelle: `Follow`, `ChatMessage`, `Custom` …
    pub kind: String,
    /// Daten, wie sie an WebSocket-Clients gehen.
    pub data: Value,
    /// Argumente für ausgelöste Actions.
    pub args: Args,
    pub timestamp: DateTime<Utc>,
    /// false = nur intern (z. B. `Command.Triggered`), nicht an WebSocket-Clients.
    pub public: bool,
}

impl Event {
    pub fn new(source: &str, kind: &str, args: Args) -> Self {
        Event {
            source: source.into(),
            kind: kind.into(),
            data: Value::Object(args.clone()),
            args,
            timestamp: Utc::now(),
            public: true,
        }
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = data;
        self
    }

    pub fn internal(mut self) -> Self {
        self.public = false;
        self
    }

    /// `Quelle.Ereignis`
    pub fn name(&self) -> String {
        format!("{}.{}", self.source, self.kind)
    }

    /// Nachricht im Streamer.bot-WebSocket-Format.
    pub fn to_ws_json(&self) -> Value {
        serde_json::json!({
            "timeStamp": self.timestamp.to_rfc3339(),
            "event": { "source": self.source, "type": self.kind },
            "data": self.data,
        })
    }
}

#[derive(Clone)]
pub struct Bus {
    tx: broadcast::Sender<Arc<Event>>,
}

impl Default for Bus {
    fn default() -> Self {
        let (tx, _) = broadcast::channel(1024);
        Bus { tx }
    }
}

impl Bus {
    pub fn publish(&self, event: Event) {
        tracing::debug!(event = %event.name(), "Ereignis");
        let _ = self.tx.send(Arc::new(event));
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Event>> {
        self.tx.subscribe()
    }
}

/// Bequemes Anlegen von Argumenten: `args! { "user" => name, "bits" => 100 }`.
#[macro_export]
macro_rules! args {
    ($($k:expr => $v:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut m = $crate::event::Args::new();
        $( m.insert($k.to_string(), serde_json::json!($v)); )*
        m
    }};
}
