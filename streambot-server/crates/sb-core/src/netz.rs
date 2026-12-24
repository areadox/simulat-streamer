//! Schutz für Abrufe, deren Adresse ein Benutzer bestimmt (URL abrufen, Skripte, Dienste prüfen).
//!
//! Steht der Server im Internet, sind interne Ziele gesperrt: der eigene Rechner, private Netze
//! und die Metadaten-Adresse vieler Hoster (169.254.169.254). Im Heimnetz bleibt alles erlaubt,
//! dort steuern Skripte z. B. Lampen oder Hue-Bridges.

use crate::Core;
use anyhow::{Result, bail};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

const GESPERRT: &str = "Interne Adressen sind gesperrt, weil der Server im Internet steht";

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

struct NurOeffentlich;

impl Resolve for NurOeffentlich {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let alle: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let gut: Vec<SocketAddr> = alle.into_iter().filter(|a| oeffentlich(a.ip())).collect();
            if gut.is_empty() {
                return Err(GESPERRT.into());
            }
            Ok(Box::new(gut.into_iter()) as Addrs)
        })
    }
}

/// HTTP-Client absichern. Die Prüfung sitzt im Resolver, damit zwischen Prüfen und Verbinden
/// keine andere Adresse untergeschoben werden kann.
pub(crate) fn schuetzen(b: reqwest::ClientBuilder, internet: bool) -> reqwest::ClientBuilder {
    if !internet {
        return b;
    }
    b.dns_resolver(Arc::new(NurOeffentlich))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 10 {
                a.error("zu viele Weiterleitungen")
            } else if interne_ip(a.url()) {
                a.error(GESPERRT)
            } else {
                a.follow()
            }
        }))
}

impl Core {
    /// Vor jedem Abruf einer Adresse, die ein Benutzer oder Skript vorgibt.
    pub fn url_erlaubt(&self, url: &str) -> Result<()> {
        if self.config.internet && reqwest::Url::parse(url).is_ok_and(|u| interne_ip(&u)) {
            bail!(GESPERRT);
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
        let r = core(false).call_op("core.fetchUrl", p).await.unwrap();
        assert_eq!(r["body"], "ok");
    }
}
