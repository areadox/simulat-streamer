//! Meldungen von Kanalwache (areadox/kanalwache): Ein Kanal aus der Liste des Streamers ist live
//! gegangen. Daraus wird `Kanalwache.KanalLive`, an dem Actions hängen.

use crate::{Core, Event, args};
use anyhow::{Result, bail};
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Bricht ein Stream kurz ab und startet neu, soll er nicht noch einmal gemeldet werden.
const SPERRE: Duration = Duration::from_secs(15 * 60);

/// Zuletzt gemeldete Kanäle (`twitch:anna`)
#[derive(Default)]
pub struct Gemeldet(Mutex<HashMap<String, Instant>>);

impl Gemeldet {
    fn neu(&self, kanal: String, jetzt: Instant) -> bool {
        let mut l = self.0.lock();
        l.retain(|_, t| jetzt.duration_since(*t) < SPERRE);
        if l.contains_key(&kanal) {
            return false;
        }
        l.insert(kanal, jetzt);
        true
    }
}

fn text(v: &Value, max: usize) -> String {
    let t: String = v
        .as_str()
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect();
    t.trim().to_string()
}

impl Core {
    /// Request `KanalwacheLive` mit `{platform, login, displayName, title?, game?, viewers?}`.
    /// `false`, wenn der Kanal gerade erst gemeldet wurde.
    pub fn kanalwache_live(&self, req: &Value) -> Result<bool> {
        let login = text(&req["login"], 60).to_lowercase();
        if login.is_empty()
            || !login
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            bail!("Kanalname fehlt oder ist ungültig");
        }
        let (platform, seite) = match req["platform"].as_str() {
            Some("kick") => ("kick", "https://kick.com"),
            _ => ("twitch", "https://www.twitch.tv"),
        };
        if !self
            .kanalwache
            .neu(format!("{platform}:{login}"), Instant::now())
        {
            return Ok(false);
        }
        let name = Some(text(&req["displayName"], 60))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| login.clone());
        self.bus.publish(Event::new(
            "Kanalwache",
            "KanalLive",
            args! {
                "user" => name,
                "userName" => login,
                "platform" => platform,
                "title" => text(&req["title"], 300),
                "game" => text(&req["game"], 100),
                "viewers" => req["viewers"].as_u64().unwrap_or(0),
                "url" => format!("{seite}/{login}"),
            },
        ));
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neustart_wird_nicht_doppelt_gemeldet() {
        let g = Gemeldet::default();
        let t = Instant::now();
        assert!(g.neu("twitch:anna".into(), t));
        assert!(!g.neu("twitch:anna".into(), t + Duration::from_secs(60)));
        assert!(g.neu("kick:anna".into(), t + Duration::from_secs(60)));
        assert!(g.neu("twitch:anna".into(), t + SPERRE));
    }

    #[test]
    fn texte_werden_gekuerzt() {
        assert_eq!(text(&Value::from(" a\nb "), 10), "a b");
        assert_eq!(text(&Value::from("äöüß"), 2), "äö");
        assert_eq!(text(&Value::Null, 5), "");
    }
}
