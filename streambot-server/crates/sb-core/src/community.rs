//! Speicher für Zuschauer (Punkte, Zuschauzeit), Zitate und Nutzergruppen.

use crate::store::Store;
use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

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

impl Store {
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
