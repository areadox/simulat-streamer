//! Mehrere Benutzer auf einem Server: jeder Benutzer bekommt eine eigene Instanz
//! mit eigener Datenbank, eigenem Dateiordner, eigenen Twitch- und OBS-Verbindungen
//! und eigenen Actions.
//!
//! Aufbau auf der Platte:
//! - `<data>/users.db` – Benutzerliste
//! - `<data>/users/<name>/streambot.db` – Daten eines Benutzers
//! - `<files>/<name>/` – Dateiordner eines Benutzers (änderbar)

use anyhow::{Context, Result, anyhow, bail};
use parking_lot::{Mutex, RwLock};
use rusqlite::{Connection, OptionalExtension, params};
use sb_core::util::{random_b64, sha256_b64};
use sb_core::{Config, Core, CoreRef, Store};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

const HASH_ROUNDS: usize = 20_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub name: String,
    pub display: String,
    #[serde(skip)]
    pw_salt: String,
    #[serde(skip)]
    pw_hash: String,
    /// WebSocket-Passwort für die Overlays dieses Benutzers (leer = nur über `/u/<name>` erreichbar)
    #[serde(skip)]
    pub ws_password: String,
    pub admin: bool,
    /// Dateiordner relativ zum globalen Dateiordner (leer = der globale Ordner selbst)
    pub files_dir: String,
    pub created: String,
}

impl User {
    pub fn has_password(&self) -> bool {
        !self.pw_hash.is_empty()
    }
}

/// Laufende Instanz eines Benutzers.
pub struct Instance {
    pub user: RwLock<User>,
    pub core: CoreRef,
    /// verbundene WebSocket-Clients
    pub clients: AtomicUsize,
}

impl Instance {
    pub fn name(&self) -> String {
        self.user.read().name.clone()
    }

    /// Geheimer Ordnername für die Overlay-Adressen (`/o/<schlüssel>/…`).
    ///
    /// Er hängt vom WebSocket-Passwort ab: wer die Overlay-Adresse kennt, kennt ohnehin das
    /// Passwort (es steht darin), aber allein aus dem Benutzernamen lässt es sich nicht erraten.
    /// Ohne WebSocket-Passwort ist der Schlüssel einfach der Benutzername.
    pub fn overlay_key(&self) -> String {
        let u = self.user.read();
        if u.ws_password.is_empty() {
            return u.name.clone();
        }
        let h: String = sha256_b64(&format!("overlay:{}:{}", u.name, u.ws_password))
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(16)
            .collect();
        format!("{}-{h}", u.name)
    }
}

pub struct Host {
    pub config: Config,
    db: Mutex<Connection>,
    instances: RwLock<BTreeMap<String, Arc<Instance>>>,
}

fn hash_password(salt: &str, pw: &str) -> String {
    let mut h = sha256_b64(&format!("{salt}:{pw}"));
    for _ in 0..HASH_ROUNDS {
        h = sha256_b64(&format!("{salt}{h}"));
    }
    h
}

/// Erlaubte Benutzernamen: a–z, 0–9, - und _, 2 bis 32 Zeichen.
pub fn valid_name(name: &str) -> bool {
    (2..=32).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Änderungen an einem Benutzer (nur gesetzte Felder werden übernommen).
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserUpdate {
    pub display: Option<String>,
    pub password: Option<String>,
    pub ws_password: Option<String>,
    pub admin: Option<bool>,
    pub files_dir: Option<String>,
}

impl Host {
    /// Öffnet die Benutzerliste, übernimmt bei Bedarf eine alte Einzelbenutzer-Installation
    /// und startet alle Instanzen.
    pub fn open(config: Config) -> Result<Arc<Host>> {
        std::fs::create_dir_all(&config.data_dir)?;
        std::fs::create_dir_all(&config.files_dir)?;
        let conn = Connection::open(config.data_dir.join("users.db"))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS users (
                name TEXT PRIMARY KEY, display TEXT NOT NULL, pw_salt TEXT NOT NULL, pw_hash TEXT NOT NULL,
                ws_password TEXT NOT NULL, admin INTEGER NOT NULL, files_dir TEXT NOT NULL, created TEXT NOT NULL);",
        )?;
        let host = Arc::new(Host {
            config,
            db: Mutex::new(conn),
            instances: RwLock::new(BTreeMap::new()),
        });
        if host.load_users()?.is_empty() {
            host.first_start()?;
        }
        for user in host.load_users()? {
            host.start_instance(user)?;
        }
        Ok(host)
    }

    /// Erster Start: Admin aus den Umgebungsvariablen anlegen und alte Daten übernehmen.
    fn first_start(&self) -> Result<()> {
        let name = std::env::var("STREAMBOT_ADMIN_USER")
            .unwrap_or_else(|_| "admin".into())
            .to_lowercase();
        if !valid_name(&name) {
            bail!("STREAMBOT_ADMIN_USER „{name}“ ist ungültig (a–z, 0–9, - und _)");
        }
        let old_db = self.config.data_dir.join("streambot.db");
        let migrate = old_db.exists();
        // Wer schon Daten hat, behält seinen Dateiordner wie bisher (der globale Ordner selbst).
        let files_dir = if migrate { String::new() } else { name.clone() };
        let pw = self.config.admin_password.clone();
        self.insert_user(
            &name,
            &name,
            &pw,
            &self.config.ws_password,
            true,
            &files_dir,
        )?;
        if migrate {
            let dir = self.user_data_dir(&name);
            std::fs::create_dir_all(&dir)?;
            for ext in ["", "-wal", "-shm"] {
                let from = self.config.data_dir.join(format!("streambot.db{ext}"));
                if from.exists() {
                    std::fs::rename(&from, dir.join(format!("streambot.db{ext}")))?;
                }
            }
            tracing::info!("Bisherige Daten wurden dem Benutzer „{name}“ zugeordnet");
        }
        tracing::info!("Benutzer „{name}“ (Admin) angelegt");
        Ok(())
    }

    fn user_data_dir(&self, name: &str) -> PathBuf {
        self.config.data_dir.join("users").join(name)
    }

    fn load_users(&self) -> Result<Vec<User>> {
        let conn = self.db.lock();
        let mut stmt = conn.prepare("SELECT name, display, pw_salt, pw_hash, ws_password, admin, files_dir, created FROM users ORDER BY name")?;
        let rows = stmt.query_map([], row_to_user)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn load_user(&self, name: &str) -> Result<Option<User>> {
        let conn = self.db.lock();
        Ok(conn
            .query_row(
                "SELECT name, display, pw_salt, pw_hash, ws_password, admin, files_dir, created FROM users WHERE name = ?1",
                [name],
                row_to_user,
            )
            .optional()?)
    }

    fn insert_user(
        &self,
        name: &str,
        display: &str,
        pw: &str,
        ws_pw: &str,
        admin: bool,
        files_dir: &str,
    ) -> Result<()> {
        let salt = random_b64(16);
        let hash = if pw.is_empty() {
            String::new()
        } else {
            hash_password(&salt, pw)
        };
        self.db.lock().execute(
            "INSERT INTO users (name, display, pw_salt, pw_hash, ws_password, admin, files_dir, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![name, display, salt, hash, ws_pw, admin, files_dir, chrono::Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    fn start_instance(&self, user: User) -> Result<Arc<Instance>> {
        let mut cfg = self.config.clone();
        cfg.data_dir = self.user_data_dir(&user.name);
        cfg.files_dir = sb_core::util::safe_path(&self.config.files_dir, &user.files_dir)?;
        cfg.ws_password = user.ws_password.clone();
        cfg.instance_name = format!("{} ({})", self.config.instance_name, user.display);
        std::fs::create_dir_all(&cfg.data_dir)?;
        std::fs::create_dir_all(&cfg.files_dir)?;
        let store = Store::open(&cfg.data_dir.join("streambot.db"))
            .with_context(|| format!("Daten von {}", user.name))?;
        let core = Core::new(cfg, store);
        core.set_script_runner(Arc::new(sb_script::JsRunner::default()));
        sb_core::engine::spawn(core.clone());
        sb_core::timers::spawn(core.clone());
        core.spawn_backups();
        sb_twitch::start(&core);
        sb_obs::start(&core);
        sb_community::start(&core);
        sb_donations::start(&core);
        sb_discord::start(&core);
        sb_medien::start(&core);
        sb_multistream::start(&core);
        let name = user.name.clone();
        tracing::info!(
            "Instanz für „{name}“ gestartet (Dateien: {:?})",
            core.config.files_dir
        );
        let inst = Arc::new(Instance {
            user: RwLock::new(user),
            core,
            clients: AtomicUsize::new(0),
        });
        if let Some(old) = self.instances.write().insert(name, inst.clone()) {
            old.core.stop();
        }
        Ok(inst)
    }

    pub fn instances(&self) -> Vec<Arc<Instance>> {
        self.instances.read().values().cloned().collect()
    }

    pub fn get(&self, name: &str) -> Option<Arc<Instance>> {
        self.instances.read().get(&name.to_lowercase()).cloned()
    }

    /// Nur ein Benutzer ohne Passwort: Weboberfläche ohne Login (wie früher ohne Admin-Passwort).
    pub fn open_mode(&self) -> Option<Arc<Instance>> {
        let all = self.instances();
        match all.as_slice() {
            [only] if !only.user.read().has_password() => Some(only.clone()),
            _ => None,
        }
    }

    pub fn verify_login(&self, name: &str, pw: &str) -> Option<Arc<Instance>> {
        let inst = self.get(name)?;
        let ok = {
            let u = inst.user.read();
            u.has_password() && hash_password(&u.pw_salt, pw) == u.pw_hash
        };
        ok.then_some(inst)
    }

    /// Sucht die Instanz zu einem Overlay-Schlüssel (siehe [`Instance::overlay_key`]).
    pub fn find_by_overlay_key(&self, key: &str) -> Option<Arc<Instance>> {
        self.instances()
            .into_iter()
            .find(|i| i.overlay_key() == key)
    }

    /// Sucht den Benutzer, dessen WebSocket-Passwort zur Antwort auf die Challenge passt.
    pub fn find_by_ws_auth(
        &self,
        salt: &str,
        challenge: &str,
        given: &str,
    ) -> Option<Arc<Instance>> {
        self.instances().into_iter().find(|i| {
            let pw = i.user.read().ws_password.clone();
            !pw.is_empty() && sha256_b64(&(sha256_b64(&(pw + salt)) + challenge)) == given
        })
    }

    pub fn create_user(
        &self,
        name: &str,
        display: &str,
        pw: &str,
        admin: bool,
    ) -> Result<Arc<Instance>> {
        let name = name.trim().to_lowercase();
        if !valid_name(&name) {
            bail!("Ungültiger Name (2–32 Zeichen: a–z, 0–9, - und _)");
        }
        if self.load_user(&name)?.is_some() {
            bail!("Benutzer „{name}“ gibt es schon");
        }
        if pw.len() < 6 {
            bail!("Passwort zu kurz (mindestens 6 Zeichen)");
        }
        let display = if display.trim().is_empty() {
            name.clone()
        } else {
            display.trim().to_string()
        };
        self.insert_user(&name, &display, pw, "", admin, &name)?;
        let user = self
            .load_user(&name)?
            .ok_or_else(|| anyhow!("Benutzer fehlt"))?;
        self.start_instance(user)
    }

    pub fn update_user(&self, name: &str, upd: UserUpdate) -> Result<()> {
        let mut user = self
            .load_user(name)?
            .ok_or_else(|| anyhow!("Benutzer {name} nicht gefunden"))?;
        let mut restart = false;
        if let Some(d) = upd.display.filter(|d| !d.trim().is_empty()) {
            user.display = d.trim().to_string();
        }
        if let Some(pw) = upd.password {
            if pw.len() < 6 {
                bail!("Passwort zu kurz (mindestens 6 Zeichen)");
            }
            user.pw_salt = random_b64(16);
            user.pw_hash = hash_password(&user.pw_salt, &pw);
        }
        if let Some(ws) = upd.ws_password {
            let ws = ws.trim().to_string();
            if !ws.is_empty()
                && self
                    .instances()
                    .iter()
                    .any(|i| i.name() != user.name && i.user.read().ws_password == ws)
            {
                bail!("Dieses WebSocket-Passwort benutzt schon jemand anderes");
            }
            user.ws_password = ws;
        }
        if let Some(a) = upd.admin {
            if !a && user.admin && self.load_users()?.iter().filter(|u| u.admin).count() <= 1 {
                bail!("Mindestens ein Admin muss bleiben");
            }
            user.admin = a;
        }
        if let Some(f) = upd.files_dir {
            let f = f.trim().trim_matches('/').to_string();
            sb_core::util::safe_path(&self.config.files_dir, &f)?;
            if f != user.files_dir {
                user.files_dir = f;
                restart = true;
            }
        }
        self.db.lock().execute(
            "UPDATE users SET display = ?2, pw_salt = ?3, pw_hash = ?4, ws_password = ?5, admin = ?6, files_dir = ?7 WHERE name = ?1",
            params![user.name, user.display, user.pw_salt, user.pw_hash, user.ws_password, user.admin, user.files_dir],
        )?;
        if restart {
            self.start_instance(user)?;
        } else if let Some(inst) = self.get(&user.name) {
            *inst.user.write() = user;
        }
        Ok(())
    }

    /// Entfernt den Benutzer und hält seine Instanz an. Seine Daten bleiben auf der Platte.
    pub fn delete_user(&self, name: &str) -> Result<()> {
        let user = self
            .load_user(name)?
            .ok_or_else(|| anyhow!("Benutzer {name} nicht gefunden"))?;
        if user.admin && self.load_users()?.iter().filter(|u| u.admin).count() <= 1 {
            bail!("Der letzte Admin kann nicht gelöscht werden");
        }
        self.db
            .lock()
            .execute("DELETE FROM users WHERE name = ?1", [&user.name])?;
        if let Some(inst) = self.instances.write().remove(&user.name) {
            inst.core.stop();
        }
        tracing::info!(
            "Benutzer „{}“ entfernt (Daten bleiben in {:?})",
            user.name,
            self.user_data_dir(&user.name)
        );
        Ok(())
    }
}

fn row_to_user(r: &rusqlite::Row) -> rusqlite::Result<User> {
    Ok(User {
        name: r.get(0)?,
        display: r.get(1)?,
        pw_salt: r.get(2)?,
        pw_hash: r.get(3)?,
        ws_password: r.get(4)?,
        admin: r.get(5)?,
        files_dir: r.get(6)?,
        created: r.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        let base = std::env::temp_dir().join(format!("sbhost-{}", uuid::Uuid::new_v4()));
        let mut c = Config::from_env();
        c.data_dir = base.join("data");
        c.files_dir = base.join("files");
        c.admin_password = "start123".into();
        c.ws_password = "wsadmin".into();
        c
    }

    #[tokio::test]
    async fn users_and_migration() {
        let c = cfg();
        // alte Einzelbenutzer-Datenbank mit einer globalen Variable
        std::fs::create_dir_all(&c.data_dir).unwrap();
        Store::open(&c.data_dir.join("streambot.db"))
            .unwrap()
            .set_global("alt", serde_json::json!(1), true)
            .unwrap();

        let host = Host::open(c.clone()).unwrap();
        let admin = host.verify_login("admin", "start123").expect("Admin-Login");
        assert_eq!(
            admin.core.store.get_global("alt", true),
            Some(serde_json::json!(1)),
            "alte Daten übernommen"
        );
        assert_eq!(
            admin.core.config.files_dir, c.files_dir,
            "alter Dateiordner bleibt"
        );
        assert!(host.verify_login("admin", "falsch").is_none());

        let anna = host.create_user("anna", "Anna", "geheim1", false).unwrap();
        assert_eq!(anna.core.config.files_dir, c.files_dir.join("anna"));
        host.update_user(
            "anna",
            UserUpdate {
                ws_password: Some("annaws".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            host.update_user(
                "anna",
                UserUpdate {
                    ws_password: Some("wsadmin".into()),
                    ..Default::default()
                }
            )
            .is_err()
        );

        let (salt, ch) = ("c2FsdA==", "Y2g=");
        let auth = |pw: &str| sha256_b64(&(sha256_b64(&format!("{pw}{salt}")) + ch));
        assert_eq!(
            host.find_by_ws_auth(salt, ch, &auth("annaws"))
                .unwrap()
                .name(),
            "anna"
        );
        assert_eq!(
            host.find_by_ws_auth(salt, ch, &auth("wsadmin"))
                .unwrap()
                .name(),
            "admin"
        );
        assert!(host.find_by_ws_auth(salt, ch, &auth("nix")).is_none());

        // getrennte Daten
        host.get("anna")
            .unwrap()
            .core
            .store
            .set_global("nur_anna", serde_json::json!(true), true)
            .unwrap();
        assert!(
            host.get("admin")
                .unwrap()
                .core
                .store
                .get_global("nur_anna", true)
                .is_none()
        );

        assert!(host.delete_user("admin").is_err(), "letzter Admin bleibt");
        host.delete_user("anna").unwrap();
        assert!(host.get("anna").is_none());
        drop(host);

        // Neustart: Benutzer und Passwörter bleiben
        let host = Host::open(c).unwrap();
        assert!(host.verify_login("admin", "start123").is_some());
        assert_eq!(host.instances().len(), 1);
    }
}
