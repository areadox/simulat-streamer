//! Schutz für Abrufe, deren Adresse ein Benutzer bestimmt (URL abrufen, Skripte, Dienste prüfen).
//!
//! Steht der Server im Internet, sind interne Ziele gesperrt: der eigene Rechner, private Netze
//! und die Metadaten-Adresse vieler Hoster (169.254.169.254). Im Heimnetz steuern Skripte z. B. Lampen
//! oder Hue-Bridges, dort gilt die Sperre nur für Benutzer, denen der Admin das nicht erlaubt hat.

use crate::Core;
use anyhow::{Result, bail};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Adresse des Webhook-Ports im Internet (Tailscale oder eigene Domain), gilt für den ganzen Server
static ADRESSE: parking_lot::RwLock<Option<String>> = parking_lot::RwLock::new(None);

/// `https://…` ohne Schrägstrich am Ende, falls der Server von außen erreichbar ist
pub fn oeffentliche_adresse() -> Option<String> {
    ADRESSE.read().clone()
}

pub fn oeffentliche_adresse_setzen(a: Option<String>) {
    *ADRESSE.write() = a;
}

const GESPERRT: &str = "Interne Adressen sind gesperrt, weil der Server im Internet steht";
const NICHT_ERLAUBT: &str =
    "Geräte im Heimnetz sind für dich gesperrt. Der Admin kann sie unter „Benutzer“ freigeben";

/// Ist die Adresse öffentlich erreichbar (also nicht privat, lokal oder reserviert)?
pub fn oeffentlich(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => v4_oeffentlich(a),
        IpAddr::V6(a) => {
            let s = a.segments();
            // IPv4 in IPv6 (::ffff:a.b.c.d, NAT64 64:ff9b::/96, 6to4 2002::/16): die innere Adresse zählt
            if let Some(v4) = a.to_ipv4_mapped() {
                return v4_oeffentlich(v4);
            }
            let v4 = |hi: u16, lo: u16| {
                let [a, b] = hi.to_be_bytes();
                let [c, d] = lo.to_be_bytes();
                v4_oeffentlich(Ipv4Addr::new(a, b, c, d))
            };
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return v4(s[6], s[7]);
            }
            if s[0] == 0x2002 {
                return v4(s[1], s[2]);
            }
            // nur 2000::/3 ist öffentliches Unicast; ohne Dokumentationsbereich 2001:db8::/32
            s[0] & 0xe000 == 0x2000 && !(s[0] == 0x2001 && s[1] == 0xdb8)
        }
    }
}

fn v4_oeffentlich(a: Ipv4Addr) -> bool {
    let o = a.octets();
    !(o[0] == 0
        || a.is_private()
        || a.is_loopback()
        || a.is_link_local()
        || a.is_documentation()
        || a.is_multicast()
        || o[0] >= 240
        || (o[0] == 100 && (64..128).contains(&o[1])) // CGNAT, auch Tailscale
        || (o[0] == 198 && (18..20).contains(&o[1])) // Messnetze
        || (o[0] == 192 && o[1] == 0 && o[2] == 0))
}

/// Steht in der Adresse direkt eine interne IP? (Namen prüft der Resolver unten.)
fn interne_ip(url: &reqwest::Url) -> bool {
    url.host_str()
        .and_then(|h| h.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        .is_some_and(|ip| !oeffentlich(ip))
}

/// Welche Ziele gerade erlaubt sind. Der Admin kann das ändern, während der Benutzer angemeldet ist.
#[derive(Clone)]
pub(crate) struct Sperre {
    internet: bool,
    heimnetz: Arc<AtomicBool>,
}

impl Sperre {
    pub fn neu(internet: bool) -> Self {
        Sperre {
            internet,
            heimnetz: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Warum interne Ziele gesperrt sind; `None`, wenn alles erlaubt ist.
    fn grund(&self) -> Option<&'static str> {
        if self.internet {
            Some(GESPERRT)
        } else if !self.heimnetz.load(Ordering::Relaxed) {
            Some(NICHT_ERLAUBT)
        } else {
            None
        }
    }
}

struct Aufloeser(Sperre);

impl Resolve for Aufloeser {
    fn resolve(&self, name: Name) -> Resolving {
        let grund = self.0.grund();
        Box::pin(async move {
            let alle = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let Some(grund) = grund else {
                return Ok(Box::new(alle.collect::<Vec<_>>().into_iter()) as Addrs);
            };
            let gut: Vec<SocketAddr> = alle.filter(|a| oeffentlich(a.ip())).collect();
            if gut.is_empty() {
                return Err(grund.into());
            }
            Ok(Box::new(gut.into_iter()) as Addrs)
        })
    }
}

/// HTTP-Client absichern. Die Prüfung sitzt im Resolver, damit zwischen Prüfen und Verbinden
/// keine andere Adresse untergeschoben werden kann.
pub(crate) fn schuetzen(b: reqwest::ClientBuilder, sperre: Sperre) -> reqwest::ClientBuilder {
    b.dns_resolver(Arc::new(Aufloeser(sperre.clone())))
        .redirect(reqwest::redirect::Policy::custom(move |a| {
            if a.previous().len() >= 10 {
                a.error("zu viele Weiterleitungen")
            } else if let Some(grund) = sperre.grund().filter(|_| interne_ip(a.url())) {
                a.error(grund)
            } else {
                a.follow()
            }
        }))
}

impl Core {
    /// Vor jedem Abruf einer Adresse, die ein Benutzer oder Skript vorgibt.
    pub fn url_erlaubt(&self, url: &str) -> Result<()> {
        if let Some(grund) = self.netz.grund()
            && reqwest::Url::parse(url).is_ok_and(|u| interne_ip(&u))
        {
            bail!(grund);
        }
        Ok(())
    }

    /// Darf dieser Benutzer Geräte im Heimnetz ansprechen?
    pub fn heimnetz_erlauben(&self, ja: bool) {
        self.netz.heimnetz.store(ja, Ordering::Relaxed);
    }

    /// Wie [`Core::url_erlaubt`] für Ziele, zu denen FFmpeg oder der RTMP-Sender selbst verbindet.
    pub async fn ziel_erlaubt(&self, url: &str) -> Result<()> {
        let Some(grund) = self.netz.grund() else {
            return Ok(());
        };
        let u = reqwest::Url::parse(url)?;
        let name = u.host_str().unwrap_or("").trim_matches(['[', ']']);
        // SRT könnte sonst selbst auf einem Port lauschen, etwa dem eines anderen Benutzers
        let lauscht = u.query_pairs().any(|(k, v)| k == "mode" && v != "caller");
        if name.is_empty() || lauscht {
            bail!("Die Server-Adresse ist ungültig");
        }
        let mut alle = tokio::net::lookup_host((name, 0)).await?;
        if alle.any(|a| !oeffentlich(a.ip())) {
            bail!(grund);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Store};
    use serde_json::json;

    #[test]
    fn nur_oeffentliche_adressen() {
        for ip in [
            "1.1.1.1",
            "142.250.1.1",
            "2a00:1450::1",
            "::ffff:8.8.8.8",
            "100.128.0.1",
        ] {
            assert!(oeffentlich(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "10.1.2.3",
            "172.17.0.1",
            "192.168.0.65",
            "169.254.169.254",
            "100.100.1.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fd7a:115c:a1e0::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
        ] {
            assert!(!oeffentlich(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn abruf_interner_ziele() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            while let Ok((mut s, _)) = l.accept().await {
                let _ = s.read(&mut [0; 1024]).await;
                let _ = s
                    .write_all(
                        b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok",
                    )
                    .await;
            }
        });
        let core = |internet| {
            let mut c = Config::from_env();
            c.internet = internet;
            Core::new(c, Store::in_memory().unwrap())
        };
        // Zahlenschreibweisen wie 2130706433 macht der URL-Parser zu 127.0.0.1
        for host in ["127.0.0.1", "2130706433", "localhost", "[::ffff:127.0.0.1]"] {
            let p = json!({ "url": format!("http://{host}:{port}/") });
            assert!(
                core(true).call_op("core.fetchUrl", p).await.is_err(),
                "{host}"
            );
        }
        let p = json!({ "url": format!("http://127.0.0.1:{port}/") });
        let c = core(false);
        let r = c.call_op("core.fetchUrl", p.clone()).await.unwrap();
        assert_eq!(r["body"], "ok");

        // Benutzer, dem der Admin das Heimnetz nicht erlaubt hat
        c.heimnetz_erlauben(false);
        for host in ["127.0.0.1", "localhost"] {
            let p = json!({ "url": format!("http://{host}:{port}/") });
            assert!(c.call_op("core.fetchUrl", p).await.is_err(), "{host}");
        }
        for ziel in [
            "rtmp://127.0.0.1/live/x",
            "rtmp://localhost:1935/live",
            "srt://2130706433:9000",
            "srt://:9001?mode=listener",
            "srt://1.1.1.1:9001?mode=listener",
        ] {
            assert!(c.ziel_erlaubt(ziel).await.is_err(), "{ziel}");
        }
        c.ziel_erlaubt("rtmp://1.1.1.1/app/key").await.unwrap();
        c.heimnetz_erlauben(true);
        assert!(c.call_op("core.fetchUrl", p).await.is_ok());
        c.ziel_erlaubt("rtmp://127.0.0.1/live/x").await.unwrap();
    }
}
