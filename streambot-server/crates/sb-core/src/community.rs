//! Speicher für Zuschauer (Punkte, Zuschauzeit), Zitate und Nutzergruppen.

use crate::store::Store;
use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Viewer {
    pub login: String,
    pub user_id: String,
    pub display: String,
    pub points: i64,
    pub minutes: i64,
    pub messages: i64,
    pub first_seen: String,
    pub last_seen: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub id: i64,
    pub text: String,
    pub author: String,
    pub game: String,
    pub added_by: String,
    pub created: String,
}

/// Änderung an einem Zuschauer (alles relativ, außer `set_points`).
#[derive(Debug, Default, Clone)]
pub struct ViewerDelta<'a> {
    pub user_id: &'a str,
    pub display: &'a str,
    pub points: i64,
    pub minutes: i64,
    pub messages: i64,
    pub set_points: Option<i64>,
}

const VIEWER_COLS: &str =
    "login, user_id, display, points, minutes, messages, first_seen, last_seen";

fn viewer(r: &Row) -> rusqlite::Result<Viewer> {
    Ok(Viewer {
        login: r.get(0)?,
        user_id: r.get(1)?,
        display: r.get(2)?,
        points: r.get(3)?,
        minutes: r.get(4)?,
        messages: r.get(5)?,
        first_seen: r.get(6)?,
        last_seen: r.get(7)?,
    })
}

fn quote(r: &Row) -> rusqlite::Result<Quote> {
    Ok(Quote {
        id: r.get(0)?,
        text: r.get(1)?,
        author: r.get(2)?,
        game: r.get(3)?,
        added_by: r.get(4)?,
        created: r.get(5)?,
    })
}

/// Login-Namen vereinheitlichen: klein, ohne @ und Leerzeichen.
pub fn norm_login(s: &str) -> String {
    s.trim()
        .trim_start_matches('@')
        .to_lowercase()
        .replace(' ', "")
}

/// Follower bei Twitch
#[derive(Debug, Clone, PartialEq)]
pub struct Follower {
    pub id: String,
    pub name: String,
    /// folgt seit (Unix-Sekunden)
    pub seit: i64,
}

/// Ein Eintrag der Aktivitäten: Follow, Sub, eingelöste Kanalpunkte …
#[derive(Debug, Clone, Default, Serialize)]
pub struct Aktivitaet {
    pub nr: i64,
    /// Unix-Sekunden
    pub t: i64,
    /// `Twitch`, `YouTube`, `Kick`, `Kofi` …
    pub quelle: String,
    pub art: String,
    /// leer = anonym
    pub name: String,
    pub wert: f64,
    pub waehrung: String,
    pub titel: String,
    pub text: String,
    pub test: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AktivitaetenFilter {
    /// `None` = alle
    pub arten: Option<Vec<String>>,
    /// `None` = alle
    pub quellen: Option<Vec<String>>,
    pub suche: String,
    /// ab hier (Unix-Sekunden)
    pub seit: i64,
    pub ohne_tests: bool,
    /// nur Einträge vor dieser Nummer
    pub vor: Option<i64>,
    pub anzahl: usize,
}

/// So viele Aktivitäten bleiben gespeichert
const MAX_AKTIVITAETEN: i64 = 20_000;
const AKTIVITAETEN_WO: &str = "t >= ?1 AND (?2 = '' OR instr(suche, ?2) > 0)
    AND (?3 IS NULL OR quelle IN (SELECT value FROM json_each(?3))) AND NOT (?4 AND test)";

const FOLLOWER_KANAL: &str = "follower.kanal";
/// So viele Einträge bleiben in der Liste der Entfolgten
const MAX_ENTFOLGT: i64 = 500;

impl Store {
    // ---------- Follower ----------
    /// Zuletzt gespeicherte Follower eines Kanals; `None` = für diesen Kanal noch keine Liste.
    pub fn follower(&self, kanal: &str) -> Result<Option<Vec<Follower>>> {
        if self.setting::<String>(FOLLOWER_KANAL).as_deref() != Some(kanal) {
            return Ok(None);
        }
        let db = self.db.lock();
        let mut stmt = db.prepare("SELECT id, name, seit FROM follower")?;
        let l = stmt
            .query_map([], |r| {
                Ok(Follower {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    seit: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(l))
    }

    /// Ersetzt die Followerliste und merkt, wer seit dem letzten Mal weg ist
    /// (`true` = das Konto gibt es noch, die Person hat also entfolgt).
    pub fn follower_speichern(
        &self,
        kanal: &str,
        jetzt: &HashMap<String, Follower>,
        weg: &[(Follower, bool)],
        t: i64,
    ) -> Result<()> {
        let neuer_kanal = self.setting::<String>(FOLLOWER_KANAL).as_deref() != Some(kanal);
        {
            let mut db = self.db.lock();
            let tx = db.transaction()?;
            if neuer_kanal {
                tx.execute("DELETE FROM entfolgt", [])?;
            }
            tx.execute("DELETE FROM follower", [])?;
            {
                let mut neu =
                    tx.prepare("INSERT INTO follower (id, name, seit) VALUES (?1, ?2, ?3)")?;
                for f in jetzt.values() {
                    neu.execute(params![f.id, f.name, f.seit])?;
                }
            }
            for (f, konto) in weg {
                tx.execute(
                    "INSERT INTO entfolgt (t, id, name, seit, konto) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![t, f.id, f.name, f.seit, konto],
                )?;
            }
            tx.execute(
                "DELETE FROM entfolgt WHERE nr NOT IN
                    (SELECT nr FROM entfolgt ORDER BY nr DESC LIMIT ?1)",
                [MAX_ENTFOLGT],
            )?;
            tx.commit()?;
        }
        if neuer_kanal {
            self.set_setting(FOLLOWER_KANAL, &kanal)?;
        }
        Ok(())
    }

    /// Wer entfolgt hat, das Neueste zuerst: `{t, name, seit, konto}`
    pub fn entfolgt(&self) -> Result<Vec<serde_json::Value>> {
        let db = self.db.lock();
        let mut stmt = db.prepare("SELECT t, name, seit, konto FROM entfolgt ORDER BY nr DESC")?;
        let l = stmt
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "t": r.get::<_, i64>(0)?,
                    "name": r.get::<_, String>(1)?,
                    "seit": r.get::<_, i64>(2)?,
                    "konto": r.get::<_, bool>(3)?,
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(l)
    }

    // ---------- Aktivitäten ----------
    pub fn aktivitaet_merken(&self, a: &Aktivitaet) -> Result<()> {
        let db = self.db.lock();
        // SQLite kennt Groß und Klein nur ohne Umlaute, darum klein geschrieben daneben ablegen
        let suche = format!("{}\n{}\n{}", a.name, a.titel, a.text).to_lowercase();
        db.execute(
            "INSERT INTO aktivitaeten (t, quelle, art, name, wert, waehrung, titel, text, test, suche)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                a.t, a.quelle, a.art, a.name, a.wert, a.waehrung, a.titel, a.text, a.test, suche
            ],
        )?;
        db.execute(
            "DELETE FROM aktivitaeten WHERE nr <= ?1",
            [db.last_insert_rowid() - MAX_AKTIVITAETEN],
        )?;
        Ok(())
    }

    /// Das Neueste zuerst; `true` = es gibt noch ältere.
    pub fn aktivitaeten(&self, f: &AktivitaetenFilter) -> Result<(Vec<Aktivitaet>, bool)> {
        let db = self.db.lock();
        let mut stmt = db.prepare(&format!(
            "SELECT nr, t, quelle, art, name, wert, waehrung, titel, text, test FROM aktivitaeten
             WHERE {AKTIVITAETEN_WO} AND (?5 IS NULL OR art IN (SELECT value FROM json_each(?5)))
                AND (?6 IS NULL OR nr < ?6) ORDER BY nr DESC LIMIT ?7"
        ))?;
        let json = |l: &Option<Vec<String>>| l.as_ref().map(serde_json::to_string).transpose();
        let mut l = stmt
            .query_map(
                params![
                    f.seit,
                    f.suche.to_lowercase(),
                    json(&f.quellen)?,
                    f.ohne_tests,
                    json(&f.arten)?,
                    f.vor,
                    f.anzahl as i64 + 1
                ],
                |r| {
                    Ok(Aktivitaet {
                        nr: r.get(0)?,
                        t: r.get(1)?,
                        quelle: r.get(2)?,
                        art: r.get(3)?,
                        name: r.get(4)?,
                        wert: r.get(5)?,
                        waehrung: r.get(6)?,
                        titel: r.get(7)?,
                        text: r.get(8)?,
                        test: r.get(9)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mehr = l.len() > f.anzahl;
        l.truncate(f.anzahl);
        Ok((l, mehr))
    }

    /// Wie viele Einträge es je Art gibt, ohne den Filter nach Art.
    pub fn aktivitaeten_je_art(&self, f: &AktivitaetenFilter) -> Result<HashMap<String, i64>> {
        let quellen = f.quellen.as_ref().map(serde_json::to_string).transpose()?;
        let db = self.db.lock();
        let mut stmt = db.prepare(&format!(
            "SELECT art, COUNT(*) FROM aktivitaeten WHERE {AKTIVITAETEN_WO} GROUP BY art"
        ))?;
        Ok(stmt
            .query_map(
                params![f.seit, f.suche.to_lowercase(), quellen, f.ohne_tests],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn aktivitaeten_leeren(&self, nur_tests: bool) -> Result<usize> {
        Ok(self
            .db
            .lock()
            .execute("DELETE FROM aktivitaeten WHERE test OR NOT ?1", [nur_tests])?)
    }

    // ---------- Zuschauer ----------
    pub fn viewer(&self, login: &str) -> Result<Option<Viewer>> {
        let login = norm_login(login);
        Ok(self
            .db
            .lock()
            .query_row(
                &format!("SELECT {VIEWER_COLS} FROM viewers WHERE login = ?1"),
                [login],
                viewer,
            )
            .optional()?)
    }

    /// Legt den Zuschauer bei Bedarf an und ändert Punkte/Zeit/Nachrichten in einem Schritt.
    pub fn viewer_change(&self, login: &str, d: ViewerDelta) -> Result<Viewer> {
        let login = norm_login(login);
        if login.is_empty() {
            anyhow::bail!("Kein Nutzer angegeben");
        }
        let now = chrono::Utc::now().to_rfc3339();
        let display = if d.display.is_empty() {
            login.clone()
        } else {
            d.display.to_string()
        };
        let conn = self.db.lock();
        let set = d.set_points.is_some();
        Ok(conn.query_row(
            &format!(
                "INSERT INTO viewers ({VIEWER_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                 ON CONFLICT(login) DO UPDATE SET
                   user_id = CASE WHEN excluded.user_id <> '' THEN excluded.user_id ELSE user_id END,
                   display = CASE WHEN ?8 <> '' THEN excluded.display ELSE display END,
                   points = CASE WHEN ?9 THEN ?4 ELSE MAX(0, points + ?4) END,
                   minutes = minutes + ?5, messages = messages + ?6, last_seen = ?7
                 RETURNING {VIEWER_COLS}"
            ),
            params![
                login,
                d.user_id,
                display,
                d.set_points.unwrap_or(d.points).max(if set { 0 } else { i64::MIN }),
                d.minutes,
                d.messages,
                now,
                d.display,
                set
            ],
            viewer,
        )?)
    }

    /// Zieht Punkte nur ab, wenn genug da sind. `None` = zu wenig.
    pub fn viewer_spend(&self, login: &str, points: i64) -> Result<Option<i64>> {
        if points < 0 {
            anyhow::bail!("Der Betrag darf nicht negativ sein");
        }
        Ok(self
            .db
            .lock()
            .query_row(
                "UPDATE viewers SET points = points - ?2 WHERE login = ?1 AND points >= ?2 RETURNING points",
                params![norm_login(login), points],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn viewer_rank(&self, login: &str) -> Result<i64> {
        let login = norm_login(login);
        Ok(self.db.lock().query_row(
            "SELECT COUNT(*) + 1 FROM viewers WHERE points > COALESCE((SELECT points FROM viewers WHERE login = ?1), 0)",
            [login],
            |r| r.get(0),
        )?)
    }

    /// Bestenliste bzw. Suche. `sort`: points | minutes | messages | last_seen
    pub fn viewers(&self, search: &str, sort: &str, limit: usize) -> Result<Vec<Viewer>> {
        let col = match sort {
            "minutes" => "minutes",
            "messages" => "messages",
            "last_seen" | "lastSeen" => "last_seen",
            _ => "points",
        };
        let conn = self.db.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {VIEWER_COLS} FROM viewers WHERE login LIKE ?1 OR display LIKE ?1 ORDER BY {col} DESC, login LIMIT ?2"
        ))?;
        let rows = stmt.query_map(
            params![format!("%{}%", search.trim().to_lowercase()), limit as i64],
            viewer,
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn viewers_count(&self) -> Result<i64> {
        Ok(self
            .db
            .lock()
            .query_row("SELECT COUNT(*) FROM viewers", [], |r| r.get(0))?)
    }

    pub fn viewer_delete(&self, login: &str) -> Result<bool> {
        Ok(self
            .db
            .lock()
            .execute("DELETE FROM viewers WHERE login = ?1", [norm_login(login)])?
            > 0)
    }

    /// Setzt die Punkte aller Zuschauer auf 0 (Zeit und Nachrichten bleiben).
    pub fn viewers_reset_points(&self) -> Result<usize> {
        Ok(self
            .db
            .lock()
            .execute("UPDATE viewers SET points = 0", [])?)
    }

    // ---------- Zitate ----------
    pub fn quote_add(&self, text: &str, author: &str, game: &str, added_by: &str) -> Result<Quote> {
        let now = chrono::Utc::now().to_rfc3339();
        Ok(self.db.lock().query_row(
            "INSERT INTO quotes (text, author, game, added_by, created) VALUES (?1, ?2, ?3, ?4, ?5)
             RETURNING id, text, author, game, added_by, created",
            params![text.trim(), author.trim(), game.trim(), added_by, now],
            quote,
        )?)
    }

    pub fn quote(&self, id: i64) -> Result<Option<Quote>> {
        Ok(self
            .db
            .lock()
            .query_row(
                "SELECT id, text, author, game, added_by, created FROM quotes WHERE id = ?1",
                [id],
                quote,
            )
            .optional()?)
    }

    pub fn quote_random(&self, search: &str) -> Result<Option<Quote>> {
        Ok(self
            .db
            .lock()
            .query_row(
                "SELECT id, text, author, game, added_by, created FROM quotes
                 WHERE text LIKE ?1 OR author LIKE ?1 ORDER BY RANDOM() LIMIT 1",
                [format!("%{}%", search.trim())],
                quote,
            )
            .optional()?)
    }

    pub fn quotes(&self) -> Result<Vec<Quote>> {
        let conn = self.db.lock();
        let mut stmt = conn
            .prepare("SELECT id, text, author, game, added_by, created FROM quotes ORDER BY id")?;
        let rows = stmt.query_map([], quote)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn quote_update(&self, id: i64, text: &str, author: &str, game: &str) -> Result<bool> {
        Ok(self.db.lock().execute(
            "UPDATE quotes SET text = ?2, author = ?3, game = ?4 WHERE id = ?1",
            params![id, text.trim(), author.trim(), game.trim()],
        )? > 0)
    }

    pub fn quote_delete(&self, id: i64) -> Result<bool> {
        Ok(self
            .db
            .lock()
            .execute("DELETE FROM quotes WHERE id = ?1", [id])?
            > 0)
    }

    // ---------- Nutzergruppen ----------
    pub fn group_add(&self, group: &str, login: &str) -> Result<bool> {
        let (g, l) = (group.trim(), norm_login(login));
        if g.is_empty() || l.is_empty() {
            anyhow::bail!("Gruppe und Nutzer angeben");
        }
        Ok(self.db.lock().execute(
            "INSERT OR IGNORE INTO user_groups (name, login) VALUES (?1, ?2)",
            params![g, l],
        )? > 0)
    }

    pub fn group_remove(&self, group: &str, login: &str) -> Result<bool> {
        Ok(self.db.lock().execute(
            "DELETE FROM user_groups WHERE name = ?1 COLLATE NOCASE AND login = ?2",
            params![group.trim(), norm_login(login)],
        )? > 0)
    }

    pub fn group_has(&self, group: &str, login: &str) -> Result<bool> {
        Ok(self
            .db
            .lock()
            .query_row(
                "SELECT 1 FROM user_groups WHERE name = ?1 COLLATE NOCASE AND login = ?2",
                params![group.trim(), norm_login(login)],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn group_members(&self, group: &str) -> Result<Vec<String>> {
        let conn = self.db.lock();
        let mut stmt = conn.prepare(
            "SELECT login FROM user_groups WHERE name = ?1 COLLATE NOCASE ORDER BY login",
        )?;
        let rows = stmt.query_map([group.trim()], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Alle Gruppen mit Anzahl der Mitglieder.
    pub fn groups(&self) -> Result<Vec<(String, i64)>> {
        let conn = self.db.lock();
        let mut stmt = conn.prepare(
            "SELECT name, COUNT(*) FROM user_groups GROUP BY name ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn group_delete(&self, group: &str) -> Result<usize> {
        Ok(self.db.lock().execute(
            "DELETE FROM user_groups WHERE name = ?1 COLLATE NOCASE",
            [group.trim()],
        )?)
    }

    // ---------- Sichern / Einspielen ----------
    /// Zuschauer, Zitate, Gruppen und Community-Einstellungen (ohne Geheimnisse) für den Export.
    pub fn community_export(&self) -> Result<serde_json::Value> {
        let viewers = self.viewers("", "points", usize::MAX)?;
        let quotes = self.quotes()?;
        let groups: Vec<(String, String)> = {
            let db = self.db.lock();
            let mut st = db.prepare("SELECT name, login FROM user_groups ORDER BY name, login")?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        let mut settings = self
            .setting::<serde_json::Value>("community")
            .unwrap_or(serde_json::Value::Null);
        strip_secrets(&mut settings);
        Ok(serde_json::json!({
            "viewers": viewers,
            "quotes": quotes,
            "groups": groups.into_iter().map(|(g, l)| serde_json::json!({"group": g, "login": l})).collect::<Vec<_>>(),
            "settings": settings,
        }))
    }

    /// Gegenstück zu `community_export`. Vorhandene Einträge werden überschrieben,
    /// geheime Felder der Einstellungen bleiben wie sie sind.
    pub fn community_import(&self, v: &serde_json::Value) -> Result<serde_json::Value> {
        let mut n_viewers = 0;
        let mut n_quotes = 0;
        let mut n_groups = 0;
        if let Some(list) = v.get("viewers").and_then(|x| x.as_array()) {
            let db = self.db.lock();
            for item in list {
                let Ok(w) = serde_json::from_value::<Viewer>(item.clone()) else {
                    continue;
                };
                let login = norm_login(&w.login);
                if login.is_empty() {
                    continue;
                }
                db.execute(
                    &format!(
                        "INSERT OR REPLACE INTO viewers ({VIEWER_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
                    ),
                    params![login, w.user_id, w.display, w.points, w.minutes, w.messages, w.first_seen, w.last_seen],
                )?;
                n_viewers += 1;
            }
        }
        if let Some(list) = v.get("quotes").and_then(|x| x.as_array()) {
            let db = self.db.lock();
            for item in list {
                let Ok(q) = serde_json::from_value::<Quote>(item.clone()) else {
                    continue;
                };
                db.execute(
                    "INSERT OR REPLACE INTO quotes (id, text, author, game, added_by, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![q.id, q.text, q.author, q.game, q.added_by, q.created],
                )?;
                n_quotes += 1;
            }
        }
        if let Some(list) = v.get("groups").and_then(|x| x.as_array()) {
            for item in list {
                let g = item
                    .get("group")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default();
                let l = item
                    .get("login")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default();
                if !g.trim().is_empty() && !l.trim().is_empty() {
                    self.group_add(g, l)?;
                    n_groups += 1;
                }
            }
        }
        if let Some(neu) = v.get("settings").filter(|x| x.is_object()) {
            let mut cfg = self
                .setting::<serde_json::Value>("community")
                .unwrap_or_else(|| serde_json::json!({}));
            merge_json(&mut cfg, neu);
            self.set_setting("community", &cfg)?;
        }
        Ok(serde_json::json!({ "viewers": n_viewers, "quotes": n_quotes, "groups": n_groups }))
    }
}

fn is_secret_key(k: &str) -> bool {
    let k = k.to_lowercase();
    ["token", "secret", "password", "webhook"]
        .iter()
        .any(|s| k.contains(s))
}

/// Entfernt Felder wie Tokens oder Webhook-Adressen.
pub fn strip_secrets(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(m) => {
            m.retain(|k, _| !is_secret_key(k));
            m.values_mut().for_each(strip_secrets);
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(strip_secrets),
        _ => {}
    }
}

/// Überträgt `src` in `dst`, ohne geheime Felder anzufassen.
fn merge_json(dst: &mut serde_json::Value, src: &serde_json::Value) {
    match (dst, src) {
        (serde_json::Value::Object(d), serde_json::Value::Object(s)) => {
            for (k, v) in s {
                if is_secret_key(k) {
                    continue;
                }
                match d.get_mut(k) {
                    Some(old) if old.is_object() && v.is_object() => merge_json(old, v),
                    _ => {
                        d.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (d, s) => *d = s.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ausgeben_nur_mit_genug_punkten() {
        let s = Store::in_memory().unwrap();
        let d = ViewerDelta {
            points: 100,
            ..Default::default()
        };
        s.viewer_change("Anna", d).unwrap();
        assert_eq!(s.viewer_spend("@anna", 60).unwrap(), Some(40));
        assert_eq!(s.viewer_spend("anna", 41).unwrap(), None);
        assert_eq!(s.viewer_spend("anna", 40).unwrap(), Some(0));
        assert_eq!(s.viewer_spend("niemand", 1).unwrap(), None);
        assert!(s.viewer_spend("anna", -5).is_err());
    }

    #[test]
    fn viewers_quotes_groups() {
        let s = Store::in_memory().unwrap();
        let v = s
            .viewer_change(
                "@Anna",
                ViewerDelta {
                    display: "Anna",
                    points: 10,
                    messages: 1,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!((v.login.as_str(), v.points, v.messages), ("anna", 10, 1));
        let v = s
            .viewer_change(
                "anna",
                ViewerDelta {
                    points: -25,
                    minutes: 5,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!((v.points, v.minutes, v.display.as_str()), (0, 5, "Anna"));
        s.viewer_change(
            "bob",
            ViewerDelta {
                set_points: Some(50),
                ..Default::default()
            },
        )
        .unwrap();
        let v = s
            .viewer_change(
                "anna",
                ViewerDelta {
                    set_points: Some(7),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(v.points, 7);
        assert_eq!(s.viewer_rank("anna").unwrap(), 2);
        assert_eq!(s.viewers("", "points", 10).unwrap()[0].login, "bob");

        let q = s
            .quote_add("Das war Absicht!", "Thomas", "Minecraft", "mod")
            .unwrap();
        assert_eq!(q.id, 1);
        assert!(s.quote_random("").unwrap().is_some());
        assert!(s.quote_delete(1).unwrap());
        assert!(s.quote_random("").unwrap().is_none());

        assert!(s.group_add("Freunde", "@Kumpel").unwrap());
        assert!(!s.group_add("Freunde", "kumpel").unwrap());
        assert!(s.group_has("freunde", "KUMPEL").unwrap());
        assert_eq!(s.groups().unwrap(), vec![("Freunde".to_string(), 1)]);
        assert!(s.group_remove("Freunde", "kumpel").unwrap());
        assert!(!s.group_has("Freunde", "kumpel").unwrap());
    }
}
