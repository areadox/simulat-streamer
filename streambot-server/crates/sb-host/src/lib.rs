//! Mehrere Benutzer auf einem Server: jeder Benutzer bekommt eine eigene Instanz
//! mit eigener Datenbank, eigenem Dateiordner, eigenen Twitch- und OBS-Verbindungen
//! und eigenen Actions.
//!
//! Aufbau auf der Platte:
//! - `<data>/users.db` – Benutzerliste
//! - `<data>/users/<name>/streambot.db` – Daten eines Benutzers
//! - `<data>/users/<name>/backups/` – tägliche Sicherungen
//! - `<schluessel>/streambot.key` – Schlüssel für die Zugänge in den Datenbanken (siehe `tresor`)
//! - `<files>/<name>/` – Dateiordner eines Benutzers (änderbar)

mod passwort;
mod sperre;
mod tresor;
pub mod zweitfaktor;

use anyhow::{Context, Result, anyhow, bail};
use parking_lot::{Mutex, RwLock};
use passwort::{hash_neu, passt};
use rusqlite::{Connection, OptionalExtension, params};
use sb_core::tresor::BENUTZER;
use sb_core::util::{random_b64, sha256_b64};
use sb_core::{Config, Core, CoreRef, Store, Tresor};
use serde::Serialize;
pub use sperre::Sperre;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
pub use tresor::schluessel_wiederherstellen;

/// Passwort aus `.env.example`; im Internetbetrieb nie erlaubt.
const BEISPIEL_PASSWORT: &str = "bitte-aendern";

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
    /// Dürfen seine Skripte Geräte im Heimnetz ansprechen? Admins dürfen es immer.
    pub heimnetz: bool,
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
    /// eigene Programme, die sich mit `ToolAnmelden` gemeldet haben: (Verbindung, Tool-ID, Angaben)
    pub tools: Mutex<Vec<(u64, String, serde_json::Value)>>,
    /// Beim letzten Login war das Passwort kürzer, als es der Internetbetrieb verlangt.
    pub passwort_schwach: AtomicBool,
    /// Zeitschritt des zuletzt benutzten Einmalcodes, siehe [`zweitfaktor`]
    letzter_code: Mutex<i64>,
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

    /// Hochgeladene Overlays, für die festgelegt ist, was sie dürfen
    pub fn anzeige_seiten(&self) -> Vec<AnzeigeSeite> {
        let pw = self.user.read().ws_password.clone();
        self.core
            .overlay_schluessel(&pw)
            .into_iter()
            .map(|(pfad, frei, passwort)| AnzeigeSeite {
                pfad,
                frei,
                passwort,
            })
            .collect()
    }

    /// Ordnername in der Adresse eines Overlays, das nur anzeigen darf. Aus ihm lässt sich der
    /// [`Instance::overlay_key`] nicht ableiten, die Seite kommt damit nur an ihre eigenen Dateien.
    pub fn anzeige_key(&self, seite: &AnzeigeSeite) -> String {
        format!("{}{ANZEIGE}{}", self.name(), seite.passwort)
    }

    /// Passt die Antwort auf die Challenge zu einem Overlay, das nur anzeigen darf?
    pub fn ist_anzeige(&self, salt: &str, challenge: &str, given: &str) -> bool {
        self.anzeige_seiten()
            .iter()
            .any(|s| !s.frei && ws_antwort(&s.passwort, salt, challenge) == given)
    }
}

/// Trennt Benutzername und Schlüssel in [`Instance::anzeige_key`]
const ANZEIGE: &str = "-nur-";

pub struct AnzeigeSeite {
    pub pfad: String,
    /// inzwischen freigegeben, sie darf alles
    pub frei: bool,
    pub passwort: String,
}

/// Antwort auf die Challenge beim `Authenticate` (Protokoll von Streamer.bot)
pub fn ws_antwort(passwort: &str, salt: &str, challenge: &str) -> String {
    sha256_b64(&(sha256_b64(&format!("{passwort}{salt}")) + challenge))
}

pub struct Host {
    pub config: Config,
    db: Mutex<Connection>,
    tresor: Arc<Tresor>,
    instances: RwLock<BTreeMap<String, Arc<Instance>>>,
    /// Bremse gegen das Durchprobieren von Passwörtern
    pub sperre: Sperre,
    /// eigene Bremse für die Passwortabfrage beim Schlüssel-Download
    pub schluessel_sperre: Sperre,
    /// Bremse gegen das Durchprobieren von Einmalcodes
    pub code_sperre: Sperre,
    /// schon geprüfte Anmeldungen, damit nicht jede Anfrage den langsamen Hash rechnet
    geprueft: Mutex<std::collections::HashSet<String>>,
    geheim: String,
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
    pub heimnetz: Option<bool>,
}

impl Host {
    /// Öffnet die Benutzerliste, übernimmt bei Bedarf eine alte Einzelbenutzer-Installation
    /// und startet alle Instanzen.
    pub fn open(config: Config) -> Result<Arc<Host>> {
        std::fs::create_dir_all(&config.data_dir)?;
        std::fs::create_dir_all(&config.files_dir)?;
        let mut conn = Connection::open(config.data_dir.join("users.db"))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS users (
                name TEXT PRIMARY KEY, display TEXT NOT NULL, pw_salt TEXT NOT NULL, pw_hash TEXT NOT NULL,
                ws_password TEXT NOT NULL, admin INTEGER NOT NULL, files_dir TEXT NOT NULL, created TEXT NOT NULL);",
        )?;
        if conn.prepare("SELECT heimnetz FROM users").is_err() {
            conn.execute_batch(
                "ALTER TABLE users ADD COLUMN heimnetz INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
        let tresor = Arc::new(tresor::oeffnen(&config, &mut conn)?);
        let host = Arc::new(Host {
            config,
            db: Mutex::new(conn),
            tresor,
            instances: RwLock::new(BTreeMap::new()),
            sperre: Sperre::default(),
            schluessel_sperre: Sperre::default(),
            code_sperre: Sperre::default(),
            geprueft: Mutex::default(),
            geheim: random_b64(32),
        });
        if host.load_users()?.is_empty() {
            host.first_start()?;
        }
        host.dateirechte();
        if host.config.internet {
            host.internet_absichern()?;
        }
        for user in host.load_users()? {
            host.start_instance(user)?;
        }
        host.zweitfaktor_notausgang()?;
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
        if !pw.is_empty() || self.config.internet {
            self.passwort_erlaubt(&pw)?;
        }
        // Ohne Passwort könnte jede Webseite im Browser den WebSocket-Server ansprechen. Bei
        // übernommenen Daten bleibt es, wie es war, sonst gingen die Overlays in OBS nicht mehr.
        let ws = if self.config.ws_password.is_empty() && !migrate {
            ws_passwort_neu()
        } else {
            self.config.ws_password.clone()
        };
        self.insert_user(&name, &name, &pw, &ws, true, &files_dir)?;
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
        let mut stmt = conn.prepare("SELECT name, display, pw_salt, pw_hash, ws_password, admin, files_dir, created, heimnetz FROM users ORDER BY name")?;
        let rows = stmt.query_map([], row_to_user)?;
        rows.map(|u| self.entschluesselt(u?)).collect()
    }

    fn load_user(&self, name: &str) -> Result<Option<User>> {
        let conn = self.db.lock();
        conn.query_row(
                "SELECT name, display, pw_salt, pw_hash, ws_password, admin, files_dir, created, heimnetz FROM users WHERE name = ?1",
                [name],
                row_to_user,
            )
            .optional()?
            .map(|u| self.entschluesselt(u))
            .transpose()
    }

    /// Das WebSocket-Passwort steht verschlüsselt in der Datenbank.
    fn entschluesselt(&self, mut u: User) -> Result<User> {
        u.ws_password = self.tresor.auf(&BENUTZER.zweck(&u.name), &u.ws_password)?;
        Ok(u)
    }

    fn ws_verschluesselt(&self, name: &str, ws: &str) -> Result<String> {
        if ws.is_empty() {
            return Ok(String::new());
        }
        self.tresor.zu(&BENUTZER.zweck(name), ws)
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
            hash_neu(&salt, pw)
        };
        self.db.lock().execute(
            "INSERT INTO users (name, display, pw_salt, pw_hash, ws_password, admin, files_dir, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![name, display, salt, hash, self.ws_verschluesselt(name, ws_pw)?, admin, files_dir, chrono::Utc::now().to_rfc3339()],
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
        let store = Store::open(&cfg.data_dir.join("streambot.db"), self.tresor.clone())
            .with_context(|| format!("Daten von {}", user.name))?;
        let core = Core::new(cfg, store);
        rechte_setzen(&core, &user);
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
            tools: Mutex::default(),
            passwort_schwach: AtomicBool::new(false),
            letzter_code: Mutex::new(0),
        });
        if let Some(old) = self.instances.write().insert(name, inst.clone()) {
            old.core.stop();
        }
        self.ordner_abgrenzen();
        Ok(inst)
    }

    /// Wer den Hauptordner benutzt (der erste Admin nach dem Umstieg von einem einzelnen Benutzer), hätte
    /// darin auch die Ordner der anderen. Deren Overlays liefen dann unter seiner Adresse und mit seinem
    /// WebSocket-Passwort. Das gilt auch für Ordner, die gelöschte Benutzer hinterlassen haben.
    fn ordner_abgrenzen(&self) {
        let alle = self.instances();
        let mut ordner: Vec<PathBuf> = alle
            .iter()
            .map(|i| i.core.config.files_dir.clone())
            .collect();
        let namen = std::fs::read_dir(self.config.data_dir.join("users"));
        for e in namen.into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let name = name.split(ALT).next().unwrap_or_default();
            if valid_name(name) && (self.get(name).is_none() || e.file_name() != name) {
                ordner.push(self.config.files_dir.join(name));
            }
        }
        for i in &alle {
            let eigener = &i.core.config.files_dir;
            let fremd = ordner
                .iter()
                .filter(|o| *o != eigener && o.starts_with(eigener))
                .cloned()
                .collect();
            i.core.fremde_ordner(fremd);
        }
    }

    /// Ordner für einen neuen Benutzer, den es noch nicht gibt. Er soll weder die Dateien eines früheren
    /// Benutzers mit demselben Namen noch einen eigenen Ordner des Admins bekommen.
    fn freier_ordner(&self, name: &str) -> String {
        (1..)
            .map(|n| match n {
                1 => name.to_string(),
                n => format!("{name}-{n}"),
            })
            .find(|o| {
                let p = self.config.files_dir.join(o);
                !p.exists()
                    && !self
                        .instances()
                        .iter()
                        .any(|i| i.core.config.files_dir == p)
            })
            .unwrap_or_default()
    }

    /// Daten eines gelöschten Benutzers mit demselben Namen beiseitelegen, sonst hätte der neue dessen
    /// Verbindungen zu Twitch, OBS und den Plattformen.
    fn alte_daten_beiseite(&self, name: &str) -> Result<()> {
        let dir = self.user_data_dir(name);
        if dir.exists() {
            let zeit = chrono::Local::now().format("%Y%m%d-%H%M%S%3f");
            let ziel = self.user_data_dir(&format!("{name}{ALT}{zeit}"));
            std::fs::rename(&dir, &ziel)
                .with_context(|| format!("Alte Daten von „{name}“ nicht verschoben"))?;
            tracing::info!("Daten des gelöschten Benutzers „{name}“ liegen jetzt in {ziel:?}");
        }
        Ok(())
    }

    /// Das WebSocket-Passwort trennt die Overlays der Benutzer. Sind es mehrere oder steht der Server im
    /// Internet, darf es deshalb nicht leer oder leicht zu erraten sein.
    fn ws_passwort_erlaubt(&self, ws: &str) -> Result<()> {
        if ws.chars().count() >= 12 {
            return Ok(());
        }
        if self.config.internet {
            bail!("Das WebSocket-Passwort braucht im Internet mindestens 12 Zeichen");
        }
        if self.instances().len() > 1 {
            bail!("Mit mehreren Benutzern braucht das WebSocket-Passwort mindestens 12 Zeichen");
        }
        Ok(())
    }

    /// Ohne Admin-Rechte bekommt niemand einen Ordner, in dem Dateien anderer liegen.
    fn ordner_erlaubt(&self, user: &User, ordner: &std::path::Path) -> Result<()> {
        let haupt = &self.config.files_dir;
        let belegt = self.instances().iter().any(|i| {
            let o = &i.core.config.files_dir;
            i.name() != user.name && o != haupt && (o.starts_with(ordner) || ordner.starts_with(o))
        });
        if ordner == haupt || belegt {
            bail!(
                "Dieser Ordner gehört schon jemand anderem. Ohne Admin-Rechte braucht jeder einen eigenen"
            );
        }
        Ok(())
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

    /// Lauschen nur auf diesem Rechner? Das Programm hat am Anfang kein Passwort und bleibt
    /// dann in jedem Fall lokal.
    pub fn nur_lokal(&self) -> bool {
        self.config.nur_lokal || (self.config.programm && self.open_mode().is_some())
    }

    /// Adresse, auf der die Server lauschen.
    pub fn lausch_adresse(&self, port: u16) -> std::net::SocketAddr {
        let ip = if self.nur_lokal() {
            std::net::Ipv4Addr::LOCALHOST
        } else {
            std::net::Ipv4Addr::UNSPECIFIED
        };
        (ip, port).into()
    }

    pub fn verify_login(&self, name: &str, pw: &str) -> Option<Arc<Instance>> {
        let Some(inst) = self.get(name) else {
            // gleich lange rechnen, damit die Antwortzeit nicht verrät, welche Namen es gibt
            let _ = hash_neu("unbekannt", pw);
            return None;
        };
        let (salt, hash) = {
            let u = inst.user.read();
            (u.pw_salt.clone(), u.pw_hash.clone())
        };
        if hash.is_empty() {
            return None;
        }
        // enthält den gespeicherten Hash: nach einer Passwortänderung gilt der Eintrag nicht mehr
        let merker = sha256_b64(&format!("{}\0{hash}\0{pw}", self.geheim));
        if self.geprueft.lock().contains(&merker) {
            return Some(inst);
        }
        if !passt(&salt, pw, &hash) {
            return None;
        }
        inst.passwort_schwach
            .store(pw.chars().count() < self.min_passwort(), Ordering::Relaxed);
        if passwort::veraltet(&hash) {
            if let Err(e) = self.passwort_setzen(&inst, pw) {
                tracing::warn!("Passwort-Hash nicht erneuert: {e:#}");
            }
        } else {
            let mut g = self.geprueft.lock();
            if g.len() >= 200 {
                g.clear();
            }
            g.insert(merker);
        }
        Some(inst)
    }

    /// Schlüssel für die gespeicherten Zugänge als Datei, mit `passwort` geschützt.
    pub fn schluessel_kopie(&self, passwort: &str) -> Result<String> {
        self.tresor.kopie(passwort)
    }

    /// Mindestlänge für Passwörter; im Internet strenger.
    pub fn min_passwort(&self) -> usize {
        if self.config.internet { 12 } else { 6 }
    }

    fn passwort_erlaubt(&self, pw: &str) -> Result<()> {
        // beim ersten Start im Heimnetz darf in der .env stehen, was will (wie bisher)
        if self.config.internet && pw == BEISPIEL_PASSWORT {
            bail!("Das Beispiel-Passwort ist im Internet nicht erlaubt, bitte ein eigenes setzen");
        }
        if self.config.internet && pw.chars().count() < self.min_passwort() {
            bail!(
                "Passwort zu kurz (im Internet mindestens {} Zeichen)",
                self.min_passwort()
            );
        }
        Ok(())
    }

    fn passwort_setzen(&self, inst: &Instance, pw: &str) -> Result<()> {
        let salt = random_b64(16);
        let hash = hash_neu(&salt, pw);
        self.db.lock().execute(
            "UPDATE users SET pw_salt = ?2, pw_hash = ?3 WHERE name = ?1",
            params![inst.name(), salt, hash],
        )?;
        let mut u = inst.user.write();
        u.pw_salt = salt;
        u.pw_hash = hash;
        Ok(())
    }

    /// In den Datenbanken stehen Zugänge (Twitch, OBS, Stream-Keys): nur für den Dienst lesbar.
    fn dateirechte(&self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::create_dir_all(self.config.data_dir.join("users"));
            for (name, modus) in [("users", 0o700), ("users.db", 0o600)] {
                let p = self.config.data_dir.join(name);
                if let Err(e) = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(modus))
                {
                    tracing::warn!("Rechte von {p:?} nicht gesetzt: {e}");
                }
            }
        }
    }

    /// Vor dem Start im Internet: kein Benutzer ohne oder mit bekanntem Passwort, und jeder
    /// braucht ein WebSocket-Passwort (sonst könnte jeder Overlays steuern und Actions starten).
    fn internet_absichern(&self) -> Result<()> {
        if self.config.domain.is_empty() {
            bail!("STREAMBOT_DOMAIN fehlt: Im Internet braucht der Server eine Domain für HTTPS");
        }
        for u in self.load_users()? {
            if !u.has_password() || passt(&u.pw_salt, BEISPIEL_PASSWORT, &u.pw_hash) {
                let pw = &self.config.admin_password;
                if !u.admin || pw.is_empty() || self.passwort_erlaubt(pw).is_err() {
                    bail!(
                        "Benutzer „{}“ hat kein sicheres Passwort. Für den Internetbetrieb STREAMBOT_ADMIN_PASSWORD (mindestens 12 Zeichen) in der .env setzen",
                        u.name
                    );
                }
                let salt = random_b64(16);
                let hash = hash_neu(&salt, pw);
                self.db.lock().execute(
                    "UPDATE users SET pw_salt = ?2, pw_hash = ?3 WHERE name = ?1",
                    params![u.name, salt, hash],
                )?;
                tracing::info!("Benutzer „{}“ hat jetzt das Passwort aus der .env", u.name);
            }
            if u.ws_password.chars().count() < self.min_passwort() {
                self.db.lock().execute(
                    "UPDATE users SET ws_password = ?2 WHERE name = ?1",
                    params![u.name, self.ws_verschluesselt(&u.name, &ws_passwort_neu())?],
                )?;
                tracing::info!(
                    "Benutzer „{}“ hat ein neues WebSocket-Passwort bekommen, Overlay-Adressen in OBS neu eintragen",
                    u.name
                );
            }
        }
        Ok(())
    }

    /// Sucht die Instanz zu einem Overlay-Schlüssel (siehe [`Instance::overlay_key`]).
    pub fn find_by_overlay_key(&self, key: &str) -> Option<Arc<Instance>> {
        self.instances()
            .into_iter()
            .find(|i| i.overlay_key() == key)
    }

    /// Sucht die Seite zu einem Schlüssel aus [`Instance::anzeige_key`].
    pub fn find_by_anzeige_key(&self, key: &str) -> Option<(Arc<Instance>, AnzeigeSeite)> {
        self.instances().into_iter().find_map(|i| {
            let k = key.strip_prefix(&format!("{}{ANZEIGE}", i.name()))?;
            let seite = i.anzeige_seiten().into_iter().find(|s| s.passwort == k)?;
            Some((i, seite))
        })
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
            !pw.is_empty() && ws_antwort(&pw, salt, challenge) == given
        })
    }

    /// Wie [`Host::find_by_ws_auth`] für Overlays, die nur anzeigen dürfen.
    pub fn find_by_anzeige_auth(
        &self,
        salt: &str,
        challenge: &str,
        given: &str,
    ) -> Option<Arc<Instance>> {
        self.instances()
            .into_iter()
            .find(|i| i.ist_anzeige(salt, challenge, given))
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
        if pw.chars().count() < self.min_passwort() {
            bail!(
                "Passwort zu kurz (mindestens {} Zeichen)",
                self.min_passwort()
            );
        }
        self.passwort_erlaubt(pw)?;
        let display = if display.trim().is_empty() {
            name.clone()
        } else {
            display.trim().to_string()
        };
        self.alte_daten_beiseite(&name)?;
        let ordner = self.freier_ordner(&name);
        self.insert_user(&name, &display, pw, &ws_passwort_neu(), admin, &ordner)?;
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
            if pw.chars().count() < self.min_passwort() {
                bail!(
                    "Passwort zu kurz (mindestens {} Zeichen)",
                    self.min_passwort()
                );
            }
            self.passwort_erlaubt(&pw)?;
            user.pw_salt = random_b64(16);
            user.pw_hash = hash_neu(&user.pw_salt, &pw);
            if let Some(i) = self.get(&user.name) {
                i.passwort_schwach.store(false, Ordering::Relaxed);
            }
        }
        if let Some(ws) = upd.ws_password {
            let ws = ws.trim().to_string();
            if ws != user.ws_password {
                self.ws_passwort_erlaubt(&ws)?;
            }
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
        if let Some(h) = upd.heimnetz {
            user.heimnetz = h;
        }
        if let Some(f) = upd.files_dir {
            let f = f.trim().trim_matches('/').to_string();
            let ordner = sb_core::util::safe_path(&self.config.files_dir, &f)?;
            if f != user.files_dir {
                if !user.admin {
                    self.ordner_erlaubt(&user, &ordner)?;
                }
                user.files_dir = f;
                restart = true;
            }
        }
        self.db.lock().execute(
            "UPDATE users SET display = ?2, pw_salt = ?3, pw_hash = ?4, ws_password = ?5, admin = ?6, files_dir = ?7, heimnetz = ?8 WHERE name = ?1",
            params![user.name, user.display, user.pw_salt, user.pw_hash, self.ws_verschluesselt(&user.name, &user.ws_password)?, user.admin, user.files_dir, user.heimnetz],
        )?;
        if restart {
            self.start_instance(user)?;
        } else if let Some(inst) = self.get(&user.name) {
            rechte_setzen(&inst.core, &user);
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
            if let Err(e) = inst.core.store.schliessen() {
                tracing::warn!("Datenbank von „{}“ nicht geschlossen: {e:#}", user.name);
            }
        }
        self.ordner_abgrenzen();
        tracing::info!(
            "Benutzer „{}“ entfernt (Daten bleiben in {:?})",
            user.name,
            self.user_data_dir(&user.name)
        );
        Ok(())
    }
}

/// Trennt im Namen eines beiseitegelegten Datenordners den Benutzer von der Zeit.
const ALT: &str = ".alt-";

fn rechte_setzen(core: &CoreRef, user: &User) {
    core.begrenzen(!user.admin);
    core.heimnetz_erlauben(user.admin || user.heimnetz);
}

fn ws_passwort_neu() -> String {
    // nur Buchstaben und Ziffern, weil es in Overlay-Adressen steht
    random_b64(48)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(32)
        .collect()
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
        heimnetz: r.get(8)?,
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
        c.ws_password = "wsadmin-wsadmin".into();
        c
    }

    /// Jede Funktion, die nach Zugangsdaten klingt, ist für Skripte gesperrt oder hier als harmlos
    /// eingetragen. Schlägt das bei einer neuen Funktion an: in `sb-core/src/rechte.rs` aufnehmen?
    #[tokio::test]
    async fn skripte_ohne_zugangsdaten() {
        const HARMLOS: &[&str] = &[
            "chat.einstellen",
            "chat.gemeinsamEinstellen",
            "chat.kickWebhook",
            "discord.send",
            "donations.kofiWebhook",
            "giveaway.stand",
            "giveaway.steuern",
            "multistream.dock",
            "musik.einstellungen",
            "offline.entfernen",
            "offline.liste",
            "offline.speichern",
            "offline.spielnamen",
            "offline.vergessen",
            "schutz.liste",
            "schutz.speichern",
            "spiele.einstellung",
            "tools.einstellungen",
            "tools.einstellungenAendern",
            "twitch.getUserInfoByLogin",
            "twitch.getVips",
            "twitch.liveStreams",
            "twitch.shoutout",
            "vorlesen.einstellen",
            "vorlesen.stand",
        ];
        let host = Host::open(cfg()).unwrap();
        let ops = host.instances()[0].core.list_ops();
        for name in sb_core::rechte::NUR_OBERFLAECHE {
            assert!(
                ops.iter().any(|o| o.name == *name),
                "{name} gibt es nicht mehr"
            );
        }
        let offen: Vec<_> = ops
            .iter()
            .filter(|o| !o.nur_oberflaeche && !HARMLOS.contains(&o.name.as_str()))
            .filter(|o| {
                let t = format!("{} {}", o.name, o.description).to_lowercase();
                [
                    "config",
                    "anmeld",
                    "zugang",
                    "login",
                    "token",
                    "schlüssel",
                    "schluessel",
                    "passwor",
                    "secret",
                    "key",
                    "einstell",
                    "verbinden",
                    "webhook",
                ]
                .iter()
                .any(|w| t.contains(w))
            })
            .map(|o| (&o.name, &o.description))
            .collect();
        assert!(offen.is_empty(), "{offen:#?}");
    }

    #[tokio::test]
    async fn internet_verlangt_passwoerter() {
        let mut c = cfg();
        c.admin_password = BEISPIEL_PASSWORT.into();
        c.ws_password = String::new();
        // im Heimnetz läuft es damit
        let host = Host::open(c.clone()).unwrap();
        assert!(host.verify_login("admin", BEISPIEL_PASSWORT).is_some());
        host.create_user("anna", "", "kurz12", false).unwrap();
        drop(host);

        c.internet = true;
        assert!(Host::open(c.clone()).is_err(), "Domain fehlt");
        c.domain = "bot.example.de".into();
        assert!(Host::open(c.clone()).is_err(), "Beispiel-Passwort");
        c.admin_password = "ein-langes-passwort".into();
        let host = Host::open(c).unwrap();
        assert!(host.verify_login("admin", BEISPIEL_PASSWORT).is_none());
        assert!(host.verify_login("admin", "ein-langes-passwort").is_some());
        for i in host.instances() {
            assert_eq!(i.user.read().ws_password.len(), 32);
        }
        // altes kurzes Passwort geht noch, wird aber gemeldet
        let anna = host.verify_login("anna", "kurz12").unwrap();
        assert!(anna.passwort_schwach.load(Ordering::Relaxed));
        assert!(host.create_user("berta", "", "kurz12", false).is_err());
        let leer = UserUpdate {
            ws_password: Some(String::new()),
            ..Default::default()
        };
        assert!(host.update_user("anna", leer).is_err());
    }

    #[tokio::test]
    async fn ws_passwort_bei_der_einrichtung() {
        let ws = |h: &Host, n: &str| h.get(n).unwrap().user.read().ws_password.clone();
        let mut c = cfg();
        c.ws_password = String::new();
        let host = Host::open(c.clone()).unwrap();
        host.create_user("anna", "", "geheim1", false).unwrap();
        let (admin, anna) = (ws(&host, "admin"), ws(&host, "anna"));
        assert_eq!((admin.len(), anna.len()), (32, 32));
        assert_ne!(admin, anna);
        // mit mehreren Benutzern nicht leer oder kurz
        for ws in ["", "kurz"] {
            let upd = UserUpdate {
                ws_password: Some(ws.into()),
                ..Default::default()
            };
            assert!(host.update_user("anna", upd).is_err(), "{ws}");
        }
        // lässt sich ändern, ein Neustart ändert daran nichts
        for (name, neu) in [
            ("admin", "meins-ist-laenger"),
            ("anna", "annas-ist-laenger"),
        ] {
            let upd = UserUpdate {
                ws_password: Some(neu.into()),
                ..Default::default()
            };
            host.update_user(name, upd).unwrap();
        }
        drop(host);
        let host = Host::open(c).unwrap();
        assert_eq!(
            (ws(&host, "admin"), ws(&host, "anna")),
            ("meins-ist-laenger".into(), "annas-ist-laenger".into())
        );

        // übernommene Daten: die Overlay-Adressen in OBS sollen weiter gehen
        let mut c = cfg();
        c.ws_password = String::new();
        std::fs::create_dir_all(&c.data_dir).unwrap();
        Store::open(&c.data_dir.join("streambot.db"), Arc::new(Tresor::neu())).unwrap();
        assert_eq!(ws(&Host::open(c).unwrap(), "admin"), "");
    }

    #[tokio::test]
    async fn alter_hash_wird_erneuert() {
        let host = Host::open(cfg()).unwrap();
        let alt = passwort::hash_alt("salz", "start123");
        host.db
            .lock()
            .execute("UPDATE users SET pw_salt = 'salz', pw_hash = ?1", [&alt])
            .unwrap();
        {
            let i = host.get("admin").unwrap();
            let mut u = i.user.write();
            u.pw_salt = "salz".into();
            u.pw_hash = alt;
        }
        assert!(host.verify_login("admin", "falsch").is_none());
        assert!(host.verify_login("admin", "start123").is_some());
        assert!(!passwort::veraltet(
            &host.load_user("admin").unwrap().unwrap().pw_hash
        ));
        assert!(host.verify_login("admin", "start123").is_some());
        // Passwortänderung macht gemerkte Anmeldungen ungültig
        let neu = UserUpdate {
            password: Some("anderes1".into()),
            ..Default::default()
        };
        host.update_user("admin", neu).unwrap();
        assert!(host.verify_login("admin", "start123").is_none());
        assert!(host.verify_login("admin", "anderes1").is_some());
    }

    #[tokio::test]
    async fn users_and_migration() {
        let c = cfg();
        // alte Einzelbenutzer-Datenbank mit einer globalen Variable
        std::fs::create_dir_all(&c.data_dir).unwrap();
        Store::open(&c.data_dir.join("streambot.db"), Arc::new(Tresor::neu()))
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
                ws_password: Some("annaws-annaws".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            host.update_user(
                "anna",
                UserUpdate {
                    ws_password: Some("wsadmin-wsadmin".into()),
                    ..Default::default()
                }
            )
            .is_err()
        );

        let (salt, ch) = ("c2FsdA==", "Y2g=");
        let auth = |pw: &str| sha256_b64(&(sha256_b64(&format!("{pw}{salt}")) + ch));
        assert_eq!(
            host.find_by_ws_auth(salt, ch, &auth("annaws-annaws"))
                .unwrap()
                .name(),
            "anna"
        );
        assert_eq!(
            host.find_by_ws_auth(salt, ch, &auth("wsadmin-wsadmin"))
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

    /// Alle Dateien unter `dir`, in denen der Text im Klartext vorkommt.
    fn klartext(dir: &std::path::Path, text: &str) -> Vec<PathBuf> {
        let mut funde = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                funde.extend(klartext(&p, text));
            } else {
                let inhalt = std::fs::read(&p).unwrap();
                if inhalt.windows(text.len()).any(|w| w == text.as_bytes()) {
                    funde.push(p);
                }
            }
        }
        funde
    }

    /// Ende des Dienstes nachstellen. Die Instanzen halten ihre Datenbank im selben Prozess weiter
    /// offen, deshalb geht es mit einer Kopie des Datenordners weiter.
    fn beenden(host: Arc<Host>, c: &mut Config) {
        fn kopieren(von: &std::path::Path, nach: &std::path::Path) {
            std::fs::create_dir_all(nach).unwrap();
            for e in std::fs::read_dir(von).unwrap().flatten() {
                let ziel = nach.join(e.file_name());
                if e.path().is_dir() {
                    kopieren(&e.path(), &ziel);
                } else {
                    std::fs::copy(e.path(), ziel).unwrap();
                }
            }
        }
        host.instances().iter().for_each(|i| i.core.stop());
        let neu = c
            .data_dir
            .with_file_name(format!("data-{}", uuid::Uuid::new_v4()));
        kopieren(&c.data_dir, &neu);
        c.data_dir = neu;
    }

    #[tokio::test]
    async fn zugaenge_werden_verschluesselt() {
        use serde_json::{Value, json};
        let mut c = cfg();
        let schluessel = c.data_dir.with_file_name("schluessel");
        c.schluessel_dir = Some(schluessel.clone());
        beenden(Host::open(c.clone()).unwrap(), &mut c);

        // Stand vor dem Update nachbauen: alles im Klartext, dazu eine Sicherung, eine
        // beschädigte Sicherung und die Daten eines gelöschten Benutzers
        std::fs::remove_dir_all(&schluessel).unwrap();
        let users = Connection::open(c.data_dir.join("users.db")).unwrap();
        users
            .execute("UPDATE users SET ws_password = 'wsadmin'", [])
            .unwrap();
        drop(users);
        let ordner = c.data_dir.join("users");
        std::fs::create_dir_all(ordner.join("admin/backups")).unwrap();
        std::fs::create_dir_all(ordner.join("weg")).unwrap();
        let sicherung = ordner.join("admin/backups/streambot-2026-12-23.db");
        let db = Connection::open(ordner.join("admin/streambot.db")).unwrap();
        db.execute_batch(
            r#"DELETE FROM settings; INSERT INTO settings VALUES ('test', '{"key":"live_geheim"}')"#,
        )
        .unwrap();
        for ziel in [&sicherung, &ordner.join("weg/streambot.db")] {
            db.execute("VACUUM INTO ?1", [ziel.to_str().unwrap()])
                .unwrap();
        }
        drop(db);
        std::fs::write(ordner.join("admin/backups/streambot-kaputt.db"), "kaputt").unwrap();
        assert!(klartext(&c.data_dir, "live_geheim").len() >= 3);

        let gelesen = |h: &Host| h.get("admin").unwrap().core.store.setting::<Value>("test");
        let host = Host::open(c.clone()).unwrap();
        assert_eq!(gelesen(&host), Some(json!({ "key": "live_geheim" })));
        assert_eq!(
            host.get("admin").unwrap().user.read().ws_password,
            "wsadmin"
        );
        assert_eq!(klartext(&c.data_dir, "live_geheim"), Vec::<PathBuf>::new());
        assert_eq!(klartext(&c.data_dir, "wsadmin"), Vec::<PathBuf>::new());
        beenden(host, &mut c);

        // Sicherung zurückspielen
        let ordner = c.data_dir.join("users");
        for ext in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(ordner.join(format!("admin/streambot.db{ext}")));
        }
        let sicherung = ordner.join("admin/backups/streambot-2026-12-23.db");
        std::fs::copy(&sicherung, ordner.join("admin/streambot.db")).unwrap();
        let host = Host::open(c.clone()).unwrap();
        assert_eq!(gelesen(&host), Some(json!({ "key": "live_geheim" })));
        beenden(host, &mut c);

        // Schlüssel weg: kein Start, kein neuer Schlüssel, nichts verloren
        let beiseite = c.data_dir.with_file_name("kopie");
        std::fs::rename(&schluessel, &beiseite).unwrap();
        assert!(Host::open(c.clone()).is_err());
        assert!(!schluessel.exists());
        std::fs::rename(&beiseite, &schluessel).unwrap();
        let host = Host::open(c.clone()).unwrap();
        assert_eq!(gelesen(&host), Some(json!({ "key": "live_geheim" })));
        beenden(host, &mut c);

        // Schlüssel endgültig verloren: bewusst neu anfangen
        std::fs::remove_dir_all(&schluessel).unwrap();
        std::fs::create_dir_all(&schluessel).unwrap();
        std::fs::write(schluessel.join("neu-anfangen"), "").unwrap();
        let host = Host::open(c.clone()).unwrap();
        assert_eq!(gelesen(&host), None);
        assert!(host.verify_login("admin", "start123").is_some());
        assert_eq!(host.get("admin").unwrap().user.read().ws_password.len(), 32);
        assert!(!schluessel.join("neu-anfangen").exists());
        beenden(host, &mut c);
        assert!(Host::open(c).is_ok());
    }

    #[tokio::test]
    async fn benutzer_getrennt() {
        let c = cfg();
        // wie nach dem Umstieg von einem einzelnen Benutzer: der Admin hat den Hauptordner
        std::fs::create_dir_all(&c.data_dir).unwrap();
        Store::open(&c.data_dir.join("streambot.db"), Arc::new(Tresor::neu())).unwrap();
        let host = Host::open(c.clone()).unwrap();
        let admin = host.get("admin").unwrap().core.clone();
        admin.write_bytes("musik/a.mp3", b"x", false).await.unwrap();

        let anna = host.create_user("anna", "", "geheim1", false).unwrap();
        anna.core
            .write_bytes("x.html", b"anna", false)
            .await
            .unwrap();
        anna.core
            .store
            .set_global("g", serde_json::json!(1), true)
            .unwrap();
        for p in ["anna/x.html", "anna", "./anna/x.html", "anna\\x.html"] {
            assert!(admin.file_path(p).is_err(), "{p}");
        }
        assert!(admin.file_path("musik/a.mp3").is_ok());
        assert!(anna.core.file_path("x.html").is_ok());
        let ordner = admin
            .call_op("files.listDirs", serde_json::json!({ "path": "" }))
            .await;
        assert_eq!(ordner.unwrap(), serde_json::json!(["musik"]));

        // ein neuer Benutzer bekommt keinen Ordner des Admins
        let musik = host.create_user("musik", "", "geheim1", false).unwrap();
        assert_eq!(musik.core.config.files_dir, c.files_dir.join("musik-2"));
        assert!(admin.file_path("musik/a.mp3").is_ok());
        for f in ["", "anna", "anna/tief"] {
            let upd = UserUpdate {
                files_dir: Some(f.into()),
                ..Default::default()
            };
            assert!(host.update_user("musik", upd).is_err(), "{f}");
        }

        // Heimnetz und Grenzen: ohne Admin-Rechte zu, der Admin kann es erlauben
        let intern = |k: &CoreRef| k.url_erlaubt("http://192.168.0.1/").is_ok();
        assert!(intern(&admin) && !admin.begrenzt());
        assert!(!intern(&anna.core) && anna.core.begrenzt());
        let upd = UserUpdate {
            heimnetz: Some(true),
            ..Default::default()
        };
        host.update_user("anna", upd).unwrap();
        assert!(intern(&anna.core));

        // gelöscht und neu angelegt: weder Daten noch Dateien des Vorgängers, und die bleiben zu
        let wal = host.user_data_dir("anna").join("streambot.db-wal");
        assert!(wal.exists());
        host.delete_user("anna").unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(1), anna.core.gestoppt())
            .await
            .unwrap();
        // die Datenbank ist zu, obwohl `anna` noch lebt: Windows verschiebt keine offenen Dateien
        assert!(!wal.exists());
        assert!(admin.file_path("anna/x.html").is_err());
        let neu = host.create_user("anna", "", "geheim2", false).unwrap();
        assert_eq!(neu.core.store.get_global("g", true), None);
        assert_eq!(neu.core.config.files_dir, c.files_dir.join("anna-2"));
        assert!(!intern(&neu.core));
        assert!(admin.file_path("anna/x.html").is_err());
        drop((host, admin, anna, musik, neu));
        let host = Host::open(c).unwrap();
        let admin = &host.get("admin").unwrap().core;
        for p in ["anna/x.html", "anna-2", "musik-2"] {
            assert!(admin.file_path(p).is_err(), "{p}");
        }
    }
}
