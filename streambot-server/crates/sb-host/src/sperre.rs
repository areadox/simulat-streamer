//! Login-Sperre: Nach zu vielen falschen Passwörtern ist eine Adresse eine Weile gesperrt.
//!
//! Gezählt werden nur *verschiedene* Fehlversuche. Ein Stream Deck oder Browser mit altem
//! Passwort schickt immer dasselbe und sperrt den Streamer deshalb nicht aus.

use parking_lot::Mutex;
use sb_core::util::{random_b64, sha256_b64};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv6Addr};
use std::time::{Duration, Instant};

const VERSUCHE: usize = 10;
const DAUER: Duration = Duration::from_secs(15 * 60);

struct Eintrag {
    falsch: HashSet<String>,
    zuletzt: Instant,
}

pub struct Sperre {
    liste: Mutex<HashMap<IpAddr, Eintrag>>,
    geheim: String,
}

impl Default for Sperre {
    fn default() -> Self {
        Sperre {
            liste: Mutex::default(),
            geheim: random_b64(32),
        }
    }
}

/// Bei IPv6 hat ein Anschluss meist ein ganzes /64, deshalb zählt das Netz.
fn netz(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(a) => {
            let s = a.segments();
            Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0).into()
        }
        v4 => v4,
    }
}

impl Sperre {
    /// Restzeit der Sperre, falls die Adresse gesperrt ist.
    pub fn gesperrt(&self, ip: IpAddr) -> Option<Duration> {
        let l = self.liste.lock();
        let e = l.get(&netz(ip))?;
        (e.falsch.len() >= VERSUCHE)
            .then(|| DAUER.checked_sub(e.zuletzt.elapsed()))
            .flatten()
    }

    /// Falsche Anmeldung merken. `true`, wenn die Adresse dadurch gerade gesperrt wurde.
    pub fn falsch(&self, ip: IpAddr, anmeldung: &str) -> bool {
        let mut l = self.liste.lock();
        if l.len() > 1000 {
            l.retain(|_, e| e.zuletzt.elapsed() < DAUER);
        }
        let e = l.entry(netz(ip)).or_insert_with(|| Eintrag {
            falsch: HashSet::new(),
            zuletzt: Instant::now(),
        });
        if e.zuletzt.elapsed() >= DAUER {
            e.falsch.clear();
        }
        let neu = e
            .falsch
            .insert(sha256_b64(&format!("{}{anmeldung}", self.geheim)));
        if neu {
            e.zuletzt = Instant::now();
        }
        neu && e.falsch.len() == VERSUCHE
    }

    pub fn richtig(&self, ip: IpAddr) {
        self.liste.lock().remove(&netz(ip));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sperrt_nur_beim_durchprobieren() {
        let s = Sperre::default();
        let ip: IpAddr = "203.0.113.7".parse().unwrap();
        for _ in 0..100 {
            assert!(!s.falsch(ip, "admin:altes"));
        }
        assert!(s.gesperrt(ip).is_none());
        for i in 1..VERSUCHE {
            assert_eq!(s.falsch(ip, &format!("admin:{i}")), i == VERSUCHE - 1);
        }
        assert!(s.gesperrt(ip).is_some());
        assert!(s.gesperrt("203.0.113.8".parse().unwrap()).is_none());
        // gleiches IPv6-Netz, andere Adresse
        for i in 0..VERSUCHE {
            s.falsch(
                format!("2001:db8:1:2::{i}").parse().unwrap(),
                &format!("{i}"),
            );
        }
        assert!(
            s.gesperrt("2001:db8:1:2:ffff::1".parse().unwrap())
                .is_some()
        );
    }
}
