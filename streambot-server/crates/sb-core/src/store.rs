//! Speicher: SQLite für alles Dauerhafte, dazu ein Zwischenspeicher im RAM.

use crate::model::{Action, Command, Timer};
use crate::tresor::{EINSTELLUNGEN, Tresor};
use anyhow::{Context, Result};
use parking_lot::{Mutex, RwLock};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::watch;
use uuid::Uuid;

const KIND_ACTION: &str = "action";
const KIND_COMMAND: &str = "command";
const KIND_TIMER: &str = "timer";

#[derive(Default)]
struct Cache {
    actions: Arc<Vec<Action>>,
    commands: Arc<Vec<Command>>,
    timers: Arc<Vec<Timer>>,
    globals: BTreeMap<String, Value>,
    temp_globals: BTreeMap<String, Value>,
}

pub struct Store {
    pub(crate) db: Mutex<Connection>,
    tresor: Arc<Tresor>,
    cache: RwLock<Cache>,
    /// Zählt bei jeder Änderung an Actions, Befehlen oder Timern hoch.
    changed: watch::Sender<u64>,
}

impl Store {
    pub fn open(path: &Path, tresor: Arc<Tresor>) -> Result<Self> {
        let conn = Connection::open(path).with_context(|| format!("Datenbank {path:?}"))?;
        Self::init(conn, tresor)
    }

    /// Konsistente Kopie der Datenbank (auch während des Betriebs).
    pub fn backup_to(&self, path: &Path) -> Result<()> {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        let p = path.to_string_lossy().to_string();
        self.db.lock().execute("VACUUM INTO ?1", [p])?;
        Ok(())
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, Arc::new(Tresor::neu()))
    }

    /// Gibt die Datei frei, sonst ließe sich ihr Ordner unter Windows nicht verschieben. Was danach noch
    /// geschrieben wird, landet nur im Arbeitsspeicher.
    pub fn schliessen(&self) -> Result<()> {
        let leer = Self::in_memory()?.db.into_inner();
        *self.db.lock() = leer;
        Ok(())
    }

    fn init(conn: Connection, tresor: Arc<Tresor>) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             -- Nicht jede Chatnachricht einzeln auf die Platte zwingen: Bei einem Stromausfall fehlen
             -- höchstens die letzten Punkte, beschädigt wird nichts. Zugänge: siehe `set_setting`.
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS documents (
                kind TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL,
                PRIMARY KEY (kind, id));
             CREATE TABLE IF NOT EXISTS globals (name TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS viewers (
                login TEXT PRIMARY KEY, user_id TEXT NOT NULL DEFAULT '', display TEXT NOT NULL DEFAULT '',
                points INTEGER NOT NULL DEFAULT 0, minutes INTEGER NOT NULL DEFAULT 0, messages INTEGER NOT NULL DEFAULT 0,
                first_seen TEXT NOT NULL, last_seen TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS quotes (
                id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL, author TEXT NOT NULL DEFAULT '',
                game TEXT NOT NULL DEFAULT '', added_by TEXT NOT NULL DEFAULT '', created TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS user_groups (
                name TEXT NOT NULL, login TEXT NOT NULL, PRIMARY KEY (name, login));
             CREATE TABLE IF NOT EXISTS auswertung (
                start INTEGER PRIMARY KEY, kopf TEXT NOT NULL, daten TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS follower (
                id TEXT PRIMARY KEY, name TEXT NOT NULL, seit INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS entfolgt (
                nr INTEGER PRIMARY KEY AUTOINCREMENT, t INTEGER NOT NULL, id TEXT NOT NULL,
                name TEXT NOT NULL, seit INTEGER NOT NULL, konto INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS aktivitaeten (
                nr INTEGER PRIMARY KEY AUTOINCREMENT, t INTEGER NOT NULL, quelle TEXT NOT NULL,
                art TEXT NOT NULL, name TEXT NOT NULL, wert REAL NOT NULL, waehrung TEXT NOT NULL,
                titel TEXT NOT NULL, text TEXT NOT NULL, test INTEGER NOT NULL, suche TEXT NOT NULL);",
        )?;
        let store = Store {
            db: Mutex::new(conn),
            tresor,
            cache: RwLock::new(Cache::default()),
            changed: watch::channel(0).0,
        };
        store.reload()?;
        Ok(store)
    }

    fn load_kind<T: DeserializeOwned>(conn: &Connection, kind: &str) -> Result<Vec<T>> {
        let mut stmt = conn.prepare("SELECT id, data FROM documents WHERE kind = ?1")?;
        let rows = stmt.query_map([kind], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, data) = row?;
            match serde_json::from_str(&data) {
                Ok(v) => out.push(v),
                Err(e) => tracing::warn!("{kind} {id} kann nicht gelesen werden: {e}"),
            }
        }
        Ok(out)
    }

    fn reload(&self) -> Result<()> {
        let conn = self.db.lock();
        let mut actions: Vec<Action> = Self::load_kind(&conn, KIND_ACTION)?;
        actions.sort_by_key(|a| (a.group.to_lowercase(), a.name.to_lowercase()));
        let mut commands: Vec<Command> = Self::load_kind(&conn, KIND_COMMAND)?;
        commands.sort_by_key(|c| c.name.to_lowercase());
        let mut timers: Vec<Timer> = Self::load_kind(&conn, KIND_TIMER)?;
        timers.sort_by_key(|t| t.name.to_lowercase());
        let mut globals = BTreeMap::new();
        {
            let mut stmt = conn.prepare("SELECT name, value FROM globals")?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (name, value) = row?;
                globals.insert(
                    name,
                    serde_json::from_str(&value).unwrap_or(Value::String(value)),
                );
            }
        }
        let mut cache = self.cache.write();
        cache.actions = Arc::new(actions);
        cache.commands = Arc::new(commands);
        cache.timers = Arc::new(timers);
        cache.globals = globals;
        drop(cache);
        self.changed.send_modify(|n| *n += 1);
        Ok(())
    }

    fn put_doc<T: Serialize>(&self, kind: &str, id: Uuid, doc: &T) -> Result<()> {
        let data = serde_json::to_string(doc)?;
        self.db.lock().execute(
            "INSERT INTO documents (kind, id, data) VALUES (?1, ?2, ?3)
             ON CONFLICT(kind, id) DO UPDATE SET data = excluded.data",
            params![kind, id.to_string(), data],
        )?;
        self.reload()
    }

    fn delete_doc(&self, kind: &str, id: Uuid) -> Result<bool> {
        let n = self.db.lock().execute(
            "DELETE FROM documents WHERE kind = ?1 AND id = ?2",
            params![kind, id.to_string()],
        )?;
        self.reload()?;
        Ok(n > 0)
    }

    /// Wird bei jeder Änderung an Actions, Befehlen oder Timern ausgelöst.
    pub fn watch_changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    // ---------- Actions ----------
    pub fn actions(&self) -> Arc<Vec<Action>> {
        self.cache.read().actions.clone()
    }
    /// Sucht eine Action nach ID oder Name (Name ohne Beachtung der Groß-/Kleinschreibung).
    pub fn find_action(&self, id_or_name: &str) -> Option<Action> {
        let actions = self.actions();
        if let Ok(id) = Uuid::parse_str(id_or_name)
            && let Some(a) = actions.iter().find(|a| a.id == id)
        {
            return Some(a.clone());
        }
        actions
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(id_or_name))
            .cloned()
    }
    pub fn put_action(&self, a: &Action) -> Result<()> {
        self.put_doc(KIND_ACTION, a.id, a)
    }
    pub fn delete_action(&self, id: Uuid) -> Result<bool> {
        self.delete_doc(KIND_ACTION, id)
    }

    // ---------- Befehle ----------
    pub fn commands(&self) -> Arc<Vec<Command>> {
        self.cache.read().commands.clone()
    }
    pub fn put_command(&self, c: &Command) -> Result<()> {
        self.put_doc(KIND_COMMAND, c.id, c)
    }
    pub fn delete_command(&self, id: Uuid) -> Result<bool> {
        self.delete_doc(KIND_COMMAND, id)
    }

    // ---------- Timer ----------
    pub fn timers(&self) -> Arc<Vec<Timer>> {
        self.cache.read().timers.clone()
    }
    pub fn put_timer(&self, t: &Timer) -> Result<()> {
        self.put_doc(KIND_TIMER, t.id, t)
    }
    pub fn delete_timer(&self, id: Uuid) -> Result<bool> {
        self.delete_doc(KIND_TIMER, id)
    }

    // ---------- Globale Variablen ----------
    pub fn get_global(&self, name: &str, persisted: bool) -> Option<Value> {
        let c = self.cache.read();
        if persisted {
            c.globals.get(name).cloned()
        } else {
            c.temp_globals.get(name).cloned()
        }
    }

    pub fn set_global(&self, name: &str, value: Value, persisted: bool) -> Result<()> {
        if persisted {
            self.db.lock().execute(
                "INSERT INTO globals (name, value) VALUES (?1, ?2)
                 ON CONFLICT(name) DO UPDATE SET value = excluded.value",
                params![name, serde_json::to_string(&value)?],
            )?;
            self.cache.write().globals.insert(name.to_string(), value);
        } else {
            self.cache
                .write()
                .temp_globals
                .insert(name.to_string(), value);
        }
        Ok(())
    }

    pub fn unset_global(&self, name: &str, persisted: bool) -> Result<()> {
        if persisted {
            self.db
                .lock()
                .execute("DELETE FROM globals WHERE name = ?1", [name])?;
            self.cache.write().globals.remove(name);
        } else {
            self.cache.write().temp_globals.remove(name);
        }
        Ok(())
    }

    pub fn globals(&self, persisted: bool) -> BTreeMap<String, Value> {
        let c = self.cache.read();
        if persisted {
            c.globals.clone()
        } else {
            c.temp_globals.clone()
        }
    }

    // ---------- Auswertung vergangener Streams ----------
    /// Speichert einen Stream (Start in Unix-Sekunden) und behält nur die letzten `behalten`.
    pub fn auswertung_speichern(
        &self,
        start: i64,
        kopf: &Value,
        daten: &str,
        behalten: usize,
    ) -> Result<()> {
        let db = self.db.lock();
        db.execute(
            "INSERT INTO auswertung (start, kopf, daten) VALUES (?1, ?2, ?3)
             ON CONFLICT(start) DO UPDATE SET kopf = excluded.kopf, daten = excluded.daten",
            params![start, kopf.to_string(), daten],
        )?;
        db.execute(
            "DELETE FROM auswertung WHERE start NOT IN
                (SELECT start FROM auswertung ORDER BY start DESC LIMIT ?1)",
            [behalten as i64],
        )?;
        Ok(())
    }

    /// Kurzfassungen aller gespeicherten Streams, der neueste zuerst.
    pub fn auswertungen(&self) -> Result<Vec<Value>> {
        let db = self.db.lock();
        let mut stmt = db.prepare("SELECT kopf FROM auswertung ORDER BY start DESC")?;
        let koepfe = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(koepfe
            .iter()
            .filter_map(|k| serde_json::from_str(k).ok())
            .collect())
    }

    /// Alle Daten eines Streams; ohne Start die des letzten.
    pub fn auswertung(&self, start: Option<i64>) -> Result<Option<String>> {
        Ok(self
            .db
            .lock()
            .query_row(
                "SELECT daten FROM auswertung WHERE ?1 IS NULL OR start = ?1
                 ORDER BY start DESC LIMIT 1",
                [start],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Start des laufenden oder letzten Streams in Unix-Sekunden.
    pub fn letzter_streamstart(&self) -> Result<Option<i64>> {
        Ok(self
            .db
            .lock()
            .query_row("SELECT MAX(start) FROM auswertung", [], |r| r.get(0))?)
    }

    pub fn auswertung_loeschen(&self, start: i64) -> Result<bool> {
        let n = self
            .db
            .lock()
            .execute("DELETE FROM auswertung WHERE start = ?1", [start])?;
        Ok(n > 0)
    }

    // ---------- Einstellungen (Tokens, OBS-Verbindung …), verschlüsselt ----------
    pub fn setting<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let conn = self.db.lock();
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten();
        let klar = self
            .tresor
            .auf(&EINSTELLUNGEN.zweck(key), &raw?)
            .inspect_err(|e| tracing::warn!("Einstellung {key} nicht lesbar: {e:#}"))
            .ok()?;
        serde_json::from_str(&klar).ok()
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let geheim = self
            .tresor
            .zu(&EINSTELLUNGEN.zweck(key), &serde_json::to_string(value)?)?;
        let db = self.db.lock();
        // sofort auf die Platte: Neue Anmelde-Token ersetzen die alten, sie dürfen nie verloren gehen
        db.execute_batch("PRAGMA synchronous=FULL")?;
        let r = db.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, geheim],
        );
        db.execute_batch("PRAGMA synchronous=NORMAL")?;
        r?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<()> {
        self.db
            .lock()
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }
}
