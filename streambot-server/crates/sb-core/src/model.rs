//! Datenmodell: Actions, Sub-Actions, Trigger, Befehle, Timer.
//!
//! Alles wird als JSON in SQLite gespeichert und ist so auch über die
//! Weboberfläche und die HTTP-API bearbeitbar.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

fn yes() -> bool {
    true
}

fn new_id() -> Uuid {
    Uuid::new_v4()
}

/// Eine Action: Liste von Sub-Actions, die durch Trigger gestartet wird.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    #[serde(default = "new_id")]
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub group: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Name einer Warteschlange. Actions in derselben Warteschlange laufen
    /// nacheinander. Ohne Warteschlange laufen Actions parallel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    #[serde(default)]
    pub triggers: Vec<Trigger>,
    #[serde(default)]
    pub sub_actions: Vec<SubActionEntry>,
}

/// Auslöser einer Action.
///
/// `type` ist `Quelle.Ereignis` wie bei Streamer.bot, z. B. `Twitch.Follow`,
/// `Twitch.ChatMessage`, `Command.Triggered`, `Timer.Elapsed`, `General.Custom`.
/// Jeder Eintrag in `filter` muss mit dem gleichnamigen Argument des Ereignisses
/// übereinstimmen (Groß-/Kleinschreibung egal), z. B. `{"commandName": "Shoutout"}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    #[serde(default = "new_id")]
    pub id: Uuid,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub filter: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubActionEntry {
    #[serde(default = "new_id")]
    pub id: Uuid,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(flatten)]
    pub action: SubAction,
}

/// Vergleich für If/While.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CompareOp {
    Equals,
    NotEquals,
    Contains,
    NotContains,
    StartsWith,
    EndsWith,
    GreaterThan,
    GreaterOrEqual,
    LessThan,
    LessOrEqual,
    IsEmpty,
    IsNotEmpty,
    Regex,
    /// Argument (Name ohne %) gibt es
    Exists,
    /// Argument gibt es nicht
    NotExists,
}

/// Die einzelnen Schritte einer Action.
///
/// In allen Texten werden Platzhalter ersetzt: `%argument%` durch Argumente der
/// Action und `~name~` durch dauerhafte globale Variablen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SubAction {
    /// Warten in Millisekunden.
    Delay { ms: u64 },
    /// Kommentar ohne Wirkung.
    Comment {
        #[serde(default)]
        text: String,
    },
    /// Ins Log schreiben.
    Log { message: String },
    /// Argument für die folgenden Schritte setzen.
    SetArgument { name: String, value: String },
    /// Globale Variable setzen.
    SetGlobal {
        name: String,
        value: String,
        #[serde(default = "yes")]
        persisted: bool,
    },
    /// Globale Variable in ein Argument laden.
    GetGlobal {
        name: String,
        #[serde(default)]
        into: Option<String>,
        #[serde(default = "yes")]
        persisted: bool,
        #[serde(default)]
        default: Option<String>,
    },
    /// Andere Action starten.
    RunAction {
        action: String,
        /// true = warten, bis sie fertig ist, und ihre Argumente übernehmen
        #[serde(default)]
        wait: bool,
    },
    /// Bedingung.
    If {
        left: String,
        op: CompareOp,
        #[serde(default)]
        right: String,
        #[serde(default)]
        then: Vec<SubActionEntry>,
        #[serde(default, rename = "else")]
        otherwise: Vec<SubActionEntry>,
    },
    /// Schleife, solange die Bedingung stimmt (höchstens `maxIterations`).
    While {
        left: String,
        op: CompareOp,
        #[serde(default)]
        right: String,
        #[serde(default)]
        body: Vec<SubActionEntry>,
        #[serde(default = "default_max_iter")]
        max_iterations: u32,
    },
    /// Action hier beenden.
    Break,
    /// Schleife verlassen.
    LoopBreak,
    /// Zufallszahl (inklusive Grenzen) in ein Argument.
    RandomNumber {
        min: i64,
        max: i64,
        #[serde(default = "default_random_into")]
        into: String,
    },
    /// URL abrufen, Antwort in ein Argument.
    FetchUrl {
        url: String,
        #[serde(default = "default_fetch_into")]
        into: String,
        #[serde(default)]
        parse_json: bool,
    },
    /// Datei (relativ zum Dateiordner) lesen.
    ReadFile {
        path: String,
        #[serde(default = "default_file_into")]
        into: String,
        #[serde(default)]
        random_line: bool,
    },
    /// In Datei (relativ zum Dateiordner) schreiben.
    WriteFile {
        path: String,
        text: String,
        #[serde(default)]
        append: bool,
    },
    /// JSON an alle WebSocket-Clients schicken, die `General.Custom` abonniert haben.
    BroadcastJson { json: String },
    /// Sound über das Sound-Overlay abspielen (Dateiname aus `sound-overlay/sounds`,
    /// Pfad im Dateiordner oder URL). Mit `wait` geht es erst nach dem Sound weiter.
    PlaySound {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        volume: Option<f64>,
        #[serde(default)]
        wait: bool,
    },
    /// Skript (JavaScript) mit `CPH`-Objekt ausführen.
    Script {
        code: String,
        #[serde(default)]
        name: String,
    },
    /// Einen der enthaltenen Schritte zufällig ausführen.
    Random {
        #[serde(default)]
        body: Vec<SubActionEntry>,
    },
    /// Beliebige Funktion eines Moduls aufrufen, z. B. `twitch.sendMessage`
    /// mit `{"message": "Hallo %user%"}` oder `obs.setScene` mit `{"scene": "Pause"}`.
    Call {
        op: String,
        #[serde(default)]
        params: Value,
        /// Ergebnis in dieses Argument schreiben
        #[serde(default, skip_serializing_if = "Option::is_none")]
        into: Option<String>,
    },
}

fn default_max_iter() -> u32 {
    1000
}
fn default_random_into() -> String {
    "randomNumber".into()
}
fn default_fetch_into() -> String {
    "fetchResult".into()
}
fn default_file_into() -> String {
    "fileContent".into()
}

/// Rechte für Chatbefehle.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    #[default]
    Everyone,
    Subscriber,
    Vip,
    Moderator,
    Broadcaster,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum CommandMode {
    /// Erstes Wort der Nachricht muss passen (`!so name`).
    #[default]
    StartsWith,
    /// Ganze Nachricht muss passen.
    Exact,
    /// Befehl darf irgendwo in der Nachricht stehen.
    Anywhere,
}

/// Chatbefehl. Löst `Command.Triggered` mit `commandName` aus.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    #[serde(default = "new_id")]
    pub id: Uuid,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Auslösende Texte, z. B. `["!so", "!shoutout"]`.
    pub commands: Vec<String>,
    #[serde(default)]
    pub mode: CommandMode,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub permission: Permission,
    /// Sekunden zwischen zwei Auslösungen insgesamt.
    #[serde(default)]
    pub global_cooldown: u64,
    /// Sekunden zwischen zwei Auslösungen pro Nutzer.
    #[serde(default)]
    pub user_cooldown: u64,
    /// Broadcaster darf Cooldowns ignorieren.
    #[serde(default = "yes")]
    pub broadcaster_ignores_cooldown: bool,
    /// Nur auf diesen Plattformen (`twitch`, `youtube`, `kick`); leer = überall.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plattformen: Vec<String>,
}

impl Command {
    pub fn on_platform(&self, plattform: &str) -> bool {
        self.plattformen.is_empty() || self.plattformen.iter().any(|p| p == plattform)
    }
}

/// Timer. Löst `Timer.Elapsed` mit `timerName` aus.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    #[serde(default = "new_id")]
    pub id: Uuid,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Abstand in Sekunden (wenn kein `cron` gesetzt ist).
    #[serde(default)]
    pub interval: u64,
    /// Optional: Cron-Ausdruck mit Sekunden, z. B. `0 */15 * * * *`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<String>,
}
