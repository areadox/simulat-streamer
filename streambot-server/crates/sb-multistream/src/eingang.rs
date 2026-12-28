//! Eingang mit Streamschlüssel: OBS sendet mit „Stream starten“ per RTMP an diesen Server wie an
//! eine Plattform (Einstellungen → Stream → Benutzerdefiniert).
//!
//! Ein Port für alle Benutzer, der Schlüssel entscheidet, zu wem der Stream gehört. FFmpeg könnte
//! RTMP zwar selbst annehmen, lässt aber jeden Schlüssel durch. Deshalb nimmt dieser Empfänger die
//! Verbindung an, prüft den Schlüssel und gibt Bild und Ton als FLV an den Multistream weiter.

use crate::Multistream;
use crate::rtmp::{Amf, CHUNK, Empfang, Nachricht, amf_lesen, befehl, chunks, pong, steuer};
use anyhow::{Context, Result, bail};
use parking_lot::Mutex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc};
use tokio::time::timeout;

/// So lange darf es bis zum geprüften Schlüssel dauern.
const ANMELDEN: Duration = Duration::from_secs(10);
/// Kommt so lange nichts, ist die Verbindung tot.
const STILLE: Duration = Duration::from_secs(10);
/// Verbindungen zugleich, auch solche ohne gültigen Schlüssel
const VERBINDUNGEN: usize = 32;
/// Vor der Schlüsselprüfung kommen nur kurze Befehle.
const MAX_VORHER: usize = 16 * 1024;
const STREAM_ID: u32 = 1;

/// Eine angenommene Verbindung: FLV-Daten, bis OBS aufhört.
pub(crate) struct Verbindung {
    pub daten: mpsc::Receiver<Vec<u8>>,
    /// OBS hat den Stream beendet. Sonst ist nur die Verbindung abgerissen.
    pub abgemeldet: Arc<AtomicBool>,
}

static BENUTZER: Mutex<Vec<Weak<Multistream>>> = Mutex::new(Vec::new());
/// Warum der Eingang nicht läuft; `None` = er läuft
static FEHLER: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn anmelden(m: &Arc<Multistream>) {
    let mut l = BENUTZER.lock();
    l.retain(|w| w.upgrade().is_some_and(|m| !m.core.is_stopped()));
    l.push(Arc::downgrade(m));
}

/// UDP-Ports, auf denen der Multistream anderer Benutzer Bild und Ton annimmt.
pub(crate) fn fremde_ports(ich: &sb_core::CoreRef) -> Vec<u16> {
    let alle: Vec<_> = BENUTZER.lock().iter().filter_map(Weak::upgrade).collect();
    alle.into_iter()
        .filter(|m| !m.core.is_stopped() && !Arc::ptr_eq(&m.core, ich))
        .map(|m| m.einstellungen())
        .filter(|e| e.an)
        .map(|e| e.port)
        .collect()
}

/// Port öffnen und Verbindungen annehmen. Ist er belegt, läuft der Server ohne diesen Eingang weiter.
pub async fn start(adresse: SocketAddr) {
    match TcpListener::bind(adresse).await {
        Ok(l) => {
            tracing::info!("Multistream: Eingang mit Streamschlüssel (RTMP) auf {adresse}");
            tokio::spawn(annehmen(l));
        }
        Err(e) => {
            let text = if e.kind() == std::io::ErrorKind::AddrInUse {
                format!(
                    "Port {} ist schon von einem anderen Programm belegt",
                    adresse.port()
                )
            } else {
                format!("Port {} lässt sich nicht öffnen: {e}", adresse.port())
            };
            tracing::warn!("Multistream: Eingang mit Streamschlüssel: {text}");
            *FEHLER.lock() = Some(text);
        }
    }
}

/// Für die Weboberfläche.
pub(crate) fn auskunft(c: &sb_core::Config, key: &str) -> Value {
    json!({
        "key": key,
        "port": c.rtmp_port,
        "internet": c.internet,
        "fehler": FEHLER.lock().clone().unwrap_or_default(),
    })
}

async fn annehmen(l: TcpListener) {
    let plaetze = Arc::new(Semaphore::new(VERBINDUNGEN));
    loop {
        let (tcp, von) = match l.accept().await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("Multistream: RTMP-Eingang: {e}");
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        let Ok(platz) = plaetze.clone().try_acquire_owned() else {
            continue;
        };
        tokio::spawn(async move {
            if let Err(e) = bedienen(tcp).await {
                tracing::warn!("Multistream: RTMP von {}: {e:#}", von.ip());
            }
            drop(platz);
        });
    }
}

fn zu_schluessel(key: &str) -> Option<Arc<Multistream>> {
    // Über die Hashes verglichen verrät die Dauer nichts über den richtigen Schlüssel
    let gesucht = Sha256::digest(key.as_bytes());
    let alle: Vec<_> = BENUTZER.lock().iter().filter_map(Weak::upgrade).collect();
    alle.into_iter().find(|m| {
        let k = m.einstellungen().rtmp_key;
        !m.core.is_stopped() && !k.is_empty() && Sha256::digest(k.as_bytes()) == gesucht
    })
}

fn status(stufe: &str, code: &str, text: &str) -> Vec<u8> {
    let d = befehl(&[
        Amf::text("onStatus"),
        Amf::Zahl(0.0),
        Amf::Null,
        Amf::obj(&[
            ("level", Amf::text(stufe)),
            ("code", Amf::text(code)),
            ("description", Amf::text(text)),
        ]),
    ]);
    chunks(20, 0, STREAM_ID, &d)
}

async fn bedienen(tcp: TcpStream) -> Result<()> {
    tcp.set_nodelay(true)?;
    let (r, mut w) = tcp.into_split();
    let mut e = Empfang::neu(BufReader::with_capacity(64 * 1024, r));
    e.max_laenge = MAX_VORHER;
    let key = timeout(ANMELDEN, async {
        handshake(&mut e, &mut w).await?;
        bis_publish(&mut e, &mut w).await
    })
    .await
    .context("Zeitüberschreitung beim Anmelden")??;

    let ablehnen = match zu_schluessel(&key) {
        None => {
            // bremst das Durchprobieren
            tokio::time::sleep(Duration::from_secs(1)).await;
            Err("Der Streamschlüssel ist falsch")
        }
        Some(m) if !m.einstellungen().an => Err("Multistream ist im Tab ausgeschaltet"),
        Some(m) if !m.frei() => Err("Es läuft schon ein Stream"),
        Some(m) => Ok(m),
    };
    let m = match ablehnen {
        Ok(m) => m,
        Err(grund) => {
            w.write_all(&status("error", "NetStream.Publish.BadName", grund))
                .await?;
            w.shutdown().await?;
            bail!("abgewiesen: {grund}");
        }
    };
    w.write_all(&status("status", "NetStream.Publish.Start", "Los geht's"))
        .await?;
    e.max_laenge = 0xFF_FFFF;

    let r = weitergeben(&m, &mut e, &mut w).await;
    let _ = w.shutdown().await;
    r
}

async fn handshake<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    e: &mut Empfang<R>,
    w: &mut W,
) -> Result<()> {
    let mut c = vec![0u8; 1537];
    e.roh().read_exact(&mut c).await?;
    if c[0] != 3 {
        bail!("kein RTMP");
    }
    // S0 und S1 (Zeit und Version 0, der Rest beliebig), S2 wiederholt C1
    let mut s = vec![0u8; 1537];
    s[0] = 3;
    for (i, b) in s[9..].iter_mut().enumerate() {
        *b = (i * 11 + 5) as u8;
    }
    s.extend_from_slice(&c[1..]);
    w.write_all(&s).await?;
    e.roh().read_exact(&mut c[1..]).await?;
    Ok(())
}

/// Befehl mit Name, Nummer und Werten. OBS schickt AMF0 (Typ 20), manche Programme Typ 17.
fn als_befehl(n: &Nachricht) -> Option<Vec<Amf>> {
    let d = match n.typ {
        20 => &n.daten[..],
        17 => n.daten.get(1..)?,
        _ => return None,
    };
    let v = amf_lesen(d);
    v.first()?.als_text()?;
    Some(v)
}

/// Beantwortet die Befehle bis `publish` und liefert den Streamschlüssel.
async fn bis_publish<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    e: &mut Empfang<R>,
    w: &mut W,
) -> Result<String> {
    loop {
        let n = e.naechste().await?;
        pong(&n, w).await?;
        let Some(v) = als_befehl(&n) else { continue };
        let nummer = v.get(1).cloned().unwrap_or(Amf::Zahl(0.0));
        match v[0].als_text().unwrap_or_default() {
            "connect" => {
                let fenster = 2_500_000u32.to_be_bytes();
                let mut raus = steuer(5, &fenster);
                raus.extend(steuer(
                    6,
                    &[fenster[0], fenster[1], fenster[2], fenster[3], 2],
                ));
                raus.extend(steuer(1, &(CHUNK as u32).to_be_bytes()));
                let d = befehl(&[
                    Amf::text("_result"),
                    nummer,
                    Amf::obj(&[
                        ("fmsVer", Amf::text("FMS/3,0,1,123")),
                        ("capabilities", Amf::Zahl(31.0)),
                    ]),
                    Amf::obj(&[
                        ("level", Amf::text("status")),
                        ("code", Amf::text("NetConnection.Connect.Success")),
                        ("description", Amf::text("Verbunden")),
                        ("objectEncoding", Amf::Zahl(0.0)),
                    ]),
                ]);
                raus.extend(chunks(20, 0, 0, &d));
                w.write_all(&raus).await?;
            }
            "createStream" => {
                let d = befehl(&[
                    Amf::text("_result"),
                    nummer,
                    Amf::Null,
                    Amf::Zahl(STREAM_ID as f64),
                ]);
                w.write_all(&chunks(20, 0, 0, &d)).await?;
            }
            "publish" => {
                let key = v.get(3).and_then(Amf::als_text).unwrap_or_default();
                return Ok(key.trim().to_string());
            }
            "play" => bail!("Abspielen geht hier nicht"),
            _ => {}
        }
    }
}

fn flv_tag(typ: u8, ts: u32, daten: &[u8]) -> Vec<u8> {
    let n = daten.len() as u32;
    let mut t = Vec::with_capacity(daten.len() + 15);
    t.push(typ);
    t.extend_from_slice(&n.to_be_bytes()[1..]);
    t.extend_from_slice(&ts.to_be_bytes()[1..]);
    t.push((ts >> 24) as u8);
    t.extend_from_slice(&[0, 0, 0]);
    t.extend_from_slice(daten);
    t.extend_from_slice(&(n + 11).to_be_bytes());
    t
}

/// FLV-Kopf mit Bild und Ton, danach die Länge des „vorigen“ Tags (0)
const FLV_KOPF: [u8; 13] = [b'F', b'L', b'V', 1, 5, 0, 0, 0, 9, 0, 0, 0, 0];

/// Was mit einer Bild- oder Tonnachricht passiert.
#[derive(Debug, PartialEq)]
enum Inhalt {
    Gut,
    /// überspringen, etwa weitere Tonspuren (Enhanced RTMP), die FFmpeg hier nicht versteht
    Weg,
    KeinH264,
}

fn inhalt(typ: u8, d: &[u8]) -> Inhalt {
    let Some(&b) = d.first() else {
        return Inhalt::Weg;
    };
    match typ {
        // oberstes Bit: Enhanced RTMP mit HEVC oder AV1; 7 = H.264; 5 = nur ein Hinweis ohne Bild
        9 if b & 0x80 != 0 => Inhalt::KeinH264,
        9 if b >> 4 == 5 => Inhalt::Weg,
        9 if b & 0x0F != 7 => Inhalt::KeinH264,
        9 => Inhalt::Gut,
        8 if b >> 4 == 10 => Inhalt::Gut,
        _ => Inhalt::Weg,
    }
}

/// `@setDataFrame` + `onMetaData` + Werte → so, wie es in einer FLV-Datei steht
fn metadaten(d: &[u8]) -> Option<&[u8]> {
    const VORNE: &[u8] = b"\x02\x00\x0d@setDataFrame";
    let d = d.strip_prefix(VORNE).unwrap_or(d);
    d.starts_with(b"\x02\x00\x0aonMetaData").then_some(d)
}

/// Bild und Ton an den Multistream geben, bis OBS aufhört oder der Multistream die Verbindung
/// nicht mehr will (etwa nach geänderten Einstellungen; OBS verbindet sich dann neu).
async fn weitergeben<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    m: &Multistream,
    e: &mut Empfang<R>,
    w: &mut W,
) -> Result<()> {
    let (tx, rx) = mpsc::channel(512);
    let abgemeldet = Arc::new(AtomicBool::new(false));
    let mut abgabe = Some(Verbindung {
        daten: rx,
        abgemeldet: abgemeldet.clone(),
    });
    tx.try_send(FLV_KOPF.to_vec())?;
    let mut bestaetigt = e.empfangen;
    loop {
        let n = timeout(STILLE, e.naechste())
            .await
            .context("OBS sendet nichts mehr")?
            .context("Verbindung abgerissen")?;
        if e.empfangen.wrapping_sub(bestaetigt) >= 1_000_000 {
            bestaetigt = e.empfangen;
            w.write_all(&steuer(3, &bestaetigt.to_be_bytes())).await?;
        }
        let tag = match n.typ {
            8 | 9 => match inhalt(n.typ, &n.daten) {
                Inhalt::Gut => flv_tag(n.typ, n.ts, &n.daten),
                Inhalt::Weg => continue,
                Inhalt::KeinH264 => {
                    let text = "OBS sendet kein H.264. Bitte in OBS unter Einstellungen → Ausgabe einen H.264-Encoder wählen.";
                    m.setze(|s| s.fehler = text.into());
                    w.write_all(&status("error", "NetStream.Publish.Rejected", text))
                        .await?;
                    bail!(text);
                }
            },
            18 => match metadaten(&n.daten) {
                Some(d) => flv_tag(18, n.ts, d),
                None => continue,
            },
            17 | 20 => {
                let v = als_befehl(&n);
                let name = v.as_ref().and_then(|v| v[0].als_text()).unwrap_or_default();
                if ["FCUnpublish", "deleteStream", "closeStream"].contains(&name) {
                    abgemeldet.store(true, Ordering::Release);
                    return Ok(());
                }
                continue;
            }
            _ => {
                pong(&n, w).await?;
                continue;
            }
        };
        if tx.is_closed() {
            return Ok(());
        }
        // Erst mit dem ersten Bild steht fest, dass der Server etwas damit anfangen kann. Bis dahin
        // (und solange der Multistream umschaltet) sammelt der Kanal.
        if abgabe.is_some() && tx.capacity() == 0 {
            bail!("OBS sendet kein Bild");
        }
        if tx.send(tag).await.is_err() {
            return Ok(());
        }
        if n.typ == 9
            && let Some(v) = abgabe.take()
            && m.rtmp_tx.try_send(v).is_err()
        {
            bail!("Es läuft schon ein Stream");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs() {
        assert_eq!(inhalt(9, &[0x17, 0]), Inhalt::Gut);
        assert_eq!(inhalt(9, &[0x27, 1]), Inhalt::Gut);
        assert_eq!(inhalt(9, &[0x90, b'h', b'v', b'c', b'1']), Inhalt::KeinH264);
        assert_eq!(inhalt(9, &[0x12]), Inhalt::KeinH264);
        assert_eq!(inhalt(8, &[0xAF, 1]), Inhalt::Gut);
        // zweite Tonspur mit Enhanced RTMP
        assert_eq!(inhalt(8, &[0x95, 0]), Inhalt::Weg);
        assert_eq!(inhalt(8, &[]), Inhalt::Weg);
    }

    #[test]
    fn metadaten_wie_in_der_datei() {
        let mut d = befehl(&[Amf::text("@setDataFrame"), Amf::text("onMetaData")]);
        assert_eq!(metadaten(&d), Some(&b"\x02\x00\x0aonMetaData"[..]));
        d = befehl(&[Amf::text("additionalMedia")]);
        assert_eq!(metadaten(&d), None);
    }

    #[tokio::test]
    async fn tag_lesbar() {
        let mut d = FLV_KOPF.to_vec();
        d.extend(flv_tag(9, 0x0102_0304, b"abc"));
        let mut r = &d[..];
        crate::rtmp::flv_kopf(&mut r).await.unwrap();
        let t = crate::rtmp::flv_tag(&mut r).await.unwrap();
        assert_eq!((t.typ, t.ts, &t.daten[..]), (9, 0x0102_0304, &b"abc"[..]));
        assert!(r.is_empty());
    }

    /// Der eigene Sender gegen den eigenen Empfänger, ohne Benutzer: jeder Schlüssel ist falsch.
    #[tokio::test]
    async fn falscher_schluessel() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(annehmen(l));
        let r =
            crate::rtmp::Sender::verbinden(&format!("rtmp://127.0.0.1:{port}/live/falsch")).await;
        assert!(r.err().unwrap().to_string().contains("BadName"));
    }
}
