//! Kleiner RTMP-Sender (nur „publish“), damit wir Twitch die VOD-Spur so schicken können
//! wie OBS: als zusätzliche Datennachrichten („additionalMedia“), die FFmpeg nicht erzeugen kann.
//! Den Empfang (`Empfang`, AMF, Chunks) benutzt auch der Eingang mit Streamschlüssel (`eingang.rs`).

use anyhow::{Context, Result, anyhow, bail};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, WriteHalf};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub trait Strom: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Strom for T {}

pub(crate) const CHUNK: usize = 4096;
const CSID: u32 = 4;

// ---------------------------------------------------------------- AMF0

#[derive(Debug, Clone, PartialEq)]
pub enum Amf {
    Zahl(f64),
    Bool(bool),
    Text(String),
    Objekt(Vec<(String, Amf)>),
    Null,
    Liste(Vec<Amf>),
}

impl Amf {
    pub fn text(s: &str) -> Amf {
        Amf::Text(s.to_string())
    }
    pub fn obj(felder: &[(&str, Amf)]) -> Amf {
        Amf::Objekt(
            felder
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
        )
    }
    pub fn feld(&self, name: &str) -> Option<&Amf> {
        match self {
            Amf::Objekt(f) => f.iter().find(|(k, _)| k == name).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn als_text(&self) -> Option<&str> {
        match self {
            Amf::Text(s) => Some(s),
            _ => None,
        }
    }
}

fn amf_name(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

pub fn amf_schreiben(out: &mut Vec<u8>, v: &Amf) {
    match v {
        Amf::Zahl(n) => {
            out.push(0);
            out.extend_from_slice(&n.to_be_bytes());
        }
        Amf::Bool(b) => out.extend_from_slice(&[1, *b as u8]),
        Amf::Text(s) if s.len() > 0xFFFF => {
            out.push(0x0C);
            out.extend_from_slice(&(s.len() as u32).to_be_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        Amf::Text(s) => {
            out.push(2);
            amf_name(out, s);
        }
        Amf::Objekt(f) => {
            out.push(3);
            for (k, v) in f {
                amf_name(out, k);
                amf_schreiben(out, v);
            }
            out.extend_from_slice(&[0, 0, 9]);
        }
        Amf::Null => out.push(5),
        Amf::Liste(l) => {
            out.push(0x0A);
            out.extend_from_slice(&(l.len() as u32).to_be_bytes());
            for v in l {
                amf_schreiben(out, v);
            }
        }
    }
}

/// So tief dürfen Objekte und Listen ineinander stecken (die Daten können von Fremden kommen).
const AMF_TIEFE: usize = 16;

struct Leser<'a> {
    d: &'a [u8],
    p: usize,
    tiefe: usize,
}

impl Leser<'_> {
    fn nimm(&mut self, n: usize) -> Result<&[u8]> {
        if self.p + n > self.d.len() {
            bail!("AMF zu kurz");
        }
        let s = &self.d[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u16(&mut self) -> Result<usize> {
        let b = self.nimm(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]) as usize)
    }
    fn u32(&mut self) -> Result<usize> {
        let b = self.nimm(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }
    fn name(&mut self) -> Result<String> {
        let n = self.u16()?;
        Ok(String::from_utf8_lossy(self.nimm(n)?).into_owned())
    }
    fn felder(&mut self) -> Result<Vec<(String, Amf)>> {
        let mut f = Vec::new();
        loop {
            let k = self.name()?;
            if k.is_empty() && self.d.get(self.p) == Some(&9) {
                self.p += 1;
                return Ok(f);
            }
            f.push((k, self.wert()?));
        }
    }
    fn wert(&mut self) -> Result<Amf> {
        if self.tiefe >= AMF_TIEFE {
            bail!("AMF zu tief verschachtelt");
        }
        self.tiefe += 1;
        let v = self.wert_innen();
        self.tiefe -= 1;
        v
    }
    fn wert_innen(&mut self) -> Result<Amf> {
        let t = self.nimm(1)?[0];
        Ok(match t {
            0 => {
                let b = self.nimm(8)?;
                Amf::Zahl(f64::from_be_bytes(b.try_into().unwrap()))
            }
            1 => Amf::Bool(self.nimm(1)?[0] != 0),
            2 => Amf::Text(self.name()?),
            3 => Amf::Objekt(self.felder()?),
            5 | 6 => Amf::Null,
            8 => {
                self.nimm(4)?;
                Amf::Objekt(self.felder()?)
            }
            0x0A => {
                let n = self.u32()?;
                let mut l = Vec::new();
                for _ in 0..n {
                    l.push(self.wert()?);
                }
                Amf::Liste(l)
            }
            0x0B => {
                self.nimm(10)?;
                Amf::Null
            }
            0x0C => {
                let n = self.u32()?;
                Amf::Text(String::from_utf8_lossy(self.nimm(n)?).into_owned())
            }
            _ => bail!("AMF-Typ {t} unbekannt"),
        })
    }
}

pub fn amf_lesen(d: &[u8]) -> Vec<Amf> {
    let mut l = Leser { d, p: 0, tiefe: 0 };
    let mut out = Vec::new();
    while l.p < d.len() {
        match l.wert() {
            Ok(v) => out.push(v),
            Err(_) => break,
        }
    }
    out
}

// ---------------------------------------------------------------- Adresse

#[derive(Debug, PartialEq)]
pub struct Adresse {
    pub tls: bool,
    pub host: String,
    pub port: u16,
    pub app: String,
    pub key: String,
    pub tc_url: String,
}

/// `rtmp://host[:port]/app[/mehr]/KEY` zerlegen. Der letzte Pfadteil ist der Stream-Key.
pub fn adresse(url: &str) -> Result<Adresse> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("rtmps://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("rtmp://") {
        (false, r)
    } else {
        bail!("Für die VOD-Spur muss die Adresse mit rtmp:// oder rtmps:// beginnen");
    };
    let (hostport, pfad) = rest
        .split_once('/')
        .ok_or_else(|| anyhow!("Adresse ohne App"))?;
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().context("Port in der Adresse")?),
        None => (hostport.to_string(), if tls { 443 } else { 1935 }),
    };
    let pfad = pfad.trim_end_matches('/');
    let (app, key) = pfad
        .rsplit_once('/')
        .ok_or_else(|| anyhow!("Stream-Key fehlt"))?;
    if app.is_empty() || key.is_empty() {
        bail!("Stream-Key fehlt");
    }
    let schema = if tls { "rtmps" } else { "rtmp" };
    Ok(Adresse {
        tls,
        tc_url: format!("{schema}://{hostport}/{app}"),
        host,
        port,
        app: app.to_string(),
        key: key.to_string(),
    })
}

// ---------------------------------------------------------------- Chunks

#[derive(Default, Clone)]
struct Kopf {
    ts: u32,
    delta: u32,
    laenge: usize,
    typ: u8,
    sid: u32,
    erweitert: bool,
}

pub(crate) struct Empfang<R> {
    r: R,
    groesse: usize,
    koepfe: HashMap<u32, Kopf>,
    teile: HashMap<u32, Vec<u8>>,
    /// Längere Nachrichten beenden die Verbindung.
    pub max_laenge: usize,
    /// Empfangene Bytes, läuft über wie im Protokoll vorgesehen
    pub empfangen: u32,
}

/// So viele Nachrichten dürfen gleichzeitig angefangen sein. OBS und die Plattformen brauchen 2 bis 4.
const KANAELE: usize = 16;

pub struct Nachricht {
    pub typ: u8,
    pub ts: u32,
    pub daten: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Empfang<R> {
    pub fn neu(r: R) -> Self {
        Empfang {
            r,
            groesse: 128,
            koepfe: HashMap::new(),
            teile: HashMap::new(),
            max_laenge: 0xFF_FFFF,
            empfangen: 0,
        }
    }

    /// Der Datenstrom selbst, für den Handshake
    pub fn roh(&mut self) -> &mut R {
        &mut self.r
    }

    async fn u8(&mut self) -> Result<u8> {
        self.empfangen = self.empfangen.wrapping_add(1);
        Ok(self.r.read_u8().await?)
    }
    async fn be(&mut self, n: usize) -> Result<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 8) | self.u8().await? as u32;
        }
        Ok(v)
    }

    pub async fn naechste(&mut self) -> Result<Nachricht> {
        loop {
            let b = self.u8().await?;
            let fmt = b >> 6;
            let csid = match b & 0x3F {
                0 => 64 + self.u8().await? as u32,
                1 => {
                    let a = self.u8().await? as u32;
                    64 + a + 256 * self.u8().await? as u32
                }
                c => c as u32,
            };
            let mut k = self.koepfe.get(&csid).cloned().unwrap_or_default();
            let neu = !self.teile.contains_key(&csid);
            if neu && self.teile.len() >= KANAELE
                || self.koepfe.len() >= 4 * KANAELE && !self.koepfe.contains_key(&csid)
            {
                bail!("zu viele Kanäle");
            }
            if fmt <= 2 {
                let t = self.be(3).await?;
                k.erweitert = t == 0xFF_FFFF;
                if fmt <= 1 {
                    k.laenge = self.be(3).await? as usize;
                    k.typ = self.u8().await?;
                }
                if fmt == 0 {
                    k.sid = u32::from_le_bytes([
                        self.u8().await?,
                        self.u8().await?,
                        self.u8().await?,
                        self.u8().await?,
                    ]);
                }
                let t = if k.erweitert { self.be(4).await? } else { t };
                if fmt == 0 {
                    k.ts = t;
                    k.delta = 0;
                } else {
                    k.delta = t;
                    k.ts = k.ts.wrapping_add(t);
                }
            } else {
                if k.erweitert {
                    self.be(4).await?;
                }
                if neu {
                    k.ts = k.ts.wrapping_add(k.delta);
                }
            }
            if k.laenge > self.max_laenge {
                bail!("Nachricht zu lang");
            }
            let teil = self.teile.entry(csid).or_default();
            let n = k.laenge.saturating_sub(teil.len()).min(self.groesse);
            let mut buf = vec![0u8; n];
            self.r.read_exact(&mut buf).await?;
            self.empfangen = self.empfangen.wrapping_add(n as u32);
            teil.extend_from_slice(&buf);
            let fertig = teil.len() >= k.laenge;
            self.koepfe.insert(csid, k.clone());
            if fertig {
                let daten = self.teile.remove(&csid).unwrap_or_default();
                if k.typ == 1 && daten.len() >= 4 {
                    self.groesse = (u32::from_be_bytes([daten[0], daten[1], daten[2], daten[3]])
                        & 0x7FFF_FFFF) as usize;
                    if self.groesse == 0 {
                        bail!("ungültige Chunk-Größe");
                    }
                }
                return Ok(Nachricht {
                    typ: k.typ,
                    ts: k.ts,
                    daten,
                });
            }
        }
    }
}

pub(crate) fn chunks(typ: u8, ts: u32, sid: u32, daten: &[u8]) -> Vec<u8> {
    let erw = ts >= 0xFF_FFFF;
    let mut out = Vec::with_capacity(daten.len() + 16 + daten.len() / CHUNK * 5);
    out.push(CSID as u8);
    let t = if erw { 0xFF_FFFF } else { ts };
    out.extend_from_slice(&t.to_be_bytes()[1..]);
    out.extend_from_slice(&(daten.len() as u32).to_be_bytes()[1..]);
    out.push(typ);
    out.extend_from_slice(&sid.to_le_bytes());
    if erw {
        out.extend_from_slice(&ts.to_be_bytes());
    }
    for (i, teil) in daten.chunks(CHUNK).enumerate() {
        if i > 0 {
            out.push(0xC0 | CSID as u8);
            if erw {
                out.extend_from_slice(&ts.to_be_bytes());
            }
        }
        out.extend_from_slice(teil);
    }
    out
}

// ---------------------------------------------------------------- Sender

pub struct Sender {
    w: WriteHalf<Box<dyn Strom>>,
    sid: u32,
    key: String,
    fehler: tokio::sync::watch::Receiver<Option<String>>,
    leser: tokio::task::JoinHandle<()>,
}

impl Drop for Sender {
    fn drop(&mut self) {
        // Der Lese-Teil hält die Verbindung sonst offen.
        self.leser.abort();
    }
}

async fn oeffnen(a: &Adresse) -> Result<Box<dyn Strom>> {
    let tcp = timeout(
        Duration::from_secs(10),
        TcpStream::connect((a.host.as_str(), a.port)),
    )
    .await
    .context("Zeitüberschreitung beim Verbinden")??;
    tcp.set_nodelay(true)?;
    if !a.tls {
        return Ok(Box::new(tcp));
    }
    let mut wurzeln = tokio_rustls::rustls::RootCertStore::empty();
    for z in rustls_native_certs::load_native_certs().certs {
        let _ = wurzeln.add(z);
    }
    let anbieter = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let cfg = tokio_rustls::rustls::ClientConfig::builder_with_provider(anbieter)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(wurzeln)
        .with_no_client_auth();
    let name = tokio_rustls::rustls::pki_types::ServerName::try_from(a.host.clone())?;
    let s = tokio_rustls::TlsConnector::from(Arc::new(cfg))
        .connect(name, tcp)
        .await?;
    Ok(Box::new(s))
}

pub(crate) fn befehl(teile: &[Amf]) -> Vec<u8> {
    let mut d = Vec::new();
    for t in teile {
        amf_schreiben(&mut d, t);
    }
    d
}

impl Sender {
    /// Verbinden, Handshake, connect, createStream, publish.
    pub async fn verbinden(url: &str) -> Result<Sender> {
        let a = adresse(url)?;
        let strom = oeffnen(&a).await?;
        let (r, mut w) = tokio::io::split(strom);
        let mut r = r;

        // Handshake
        let mut c1 = vec![0u8; 1537];
        c1[0] = 3;
        for (i, b) in c1[9..].iter_mut().enumerate() {
            *b = (i * 7 + 13) as u8;
        }
        w.write_all(&c1).await?;
        let mut s = vec![0u8; 1 + 1536 + 1536];
        timeout(Duration::from_secs(10), r.read_exact(&mut s))
            .await
            .context("Server antwortet nicht (Handshake)")??;
        w.write_all(&s[1..1537]).await?;

        let mut e = Empfang::neu(r);

        // Chunk-Größe setzen
        w.write_all(&steuer(1, &(CHUNK as u32).to_be_bytes()))
            .await?;
        let connect = befehl(&[
            Amf::text("connect"),
            Amf::Zahl(1.0),
            Amf::obj(&[
                ("app", Amf::text(&a.app)),
                ("type", Amf::text("nonprivate")),
                ("flashVer", Amf::text("FMLE/3.0 (compatible; FMSc/1.0)")),
                ("swfUrl", Amf::text(&a.tc_url)),
                ("tcUrl", Amf::text(&a.tc_url)),
            ]),
        ]);
        w.write_all(&chunks(20, 0, 0, &connect)).await?;
        antwort(&mut e, &mut w, 1.0).await?;

        for (i, n) in ["releaseStream", "FCPublish"].iter().enumerate() {
            let b = befehl(&[
                Amf::text(n),
                Amf::Zahl(2.0 + i as f64),
                Amf::Null,
                Amf::text(&a.key),
            ]);
            w.write_all(&chunks(20, 0, 0, &b)).await?;
        }
        let b = befehl(&[Amf::text("createStream"), Amf::Zahl(4.0), Amf::Null]);
        w.write_all(&chunks(20, 0, 0, &b)).await?;
        let r = antwort(&mut e, &mut w, 4.0).await?;
        let sid = match r.get(3) {
            Some(Amf::Zahl(n)) => *n as u32,
            _ => 1,
        };
        let b = befehl(&[
            Amf::text("publish"),
            Amf::Zahl(5.0),
            Amf::Null,
            Amf::text(&a.key),
            Amf::text("live"),
        ]);
        w.write_all(&chunks(20, 0, sid, &b)).await?;
        // Auf NetStream.Publish.Start warten
        let start = async {
            loop {
                let n = e.naechste().await?;
                if let Some(code) = status_code(&n) {
                    if code == "NetStream.Publish.Start" {
                        return Ok(());
                    }
                    if code.contains("Fail") || code.contains("BadName") || code.contains("Reject")
                    {
                        bail!("Server lehnt ab: {code}");
                    }
                }
                pong(&n, &mut w).await?;
            }
        };
        timeout(Duration::from_secs(10), start)
            .await
            .context("Server bestätigt den Stream nicht")??;

        // Danach eingehende Nachrichten weiter lesen (Pings, Fehler).
        let (tx, rx) = tokio::sync::watch::channel(None);
        let leser = tokio::spawn(async move {
            let grund = loop {
                match e.naechste().await {
                    Ok(n) => {
                        if let Some(code) = status_code(&n)
                            && (code.contains("Fail") || code.contains("Error"))
                        {
                            break code;
                        }
                    }
                    Err(err) => break format!("Verbindung getrennt ({err})"),
                }
            };
            let _ = tx.send(Some(grund));
        });
        Ok(Sender {
            w,
            sid,
            key: a.key,
            fehler: rx,
            leser,
        })
    }

    pub async fn senden(&mut self, typ: u8, ts: u32, daten: &[u8]) -> Result<()> {
        if let Some(f) = self.fehler.borrow().clone() {
            bail!(f);
        }
        let c = chunks(typ, ts, self.sid, daten);
        timeout(Duration::from_secs(15), self.w.write_all(&c))
            .await
            .context("Senden hängt")??;
        Ok(())
    }

    /// Den Stream abmelden wie OBS. Ohne das hält Twitch das Ende für einen Verbindungsabbruch.
    pub async fn abmelden(mut self) -> Result<()> {
        let fc = befehl(&[
            Amf::text("FCUnpublish"),
            Amf::Zahl(6.0),
            Amf::Null,
            Amf::text(&self.key),
        ]);
        let loeschen = befehl(&[
            Amf::text("deleteStream"),
            Amf::Zahl(7.0),
            Amf::Null,
            Amf::Zahl(self.sid as f64),
        ]);
        let mut raus = chunks(20, 0, 0, &fc);
        raus.extend(chunks(20, 0, 0, &loeschen));
        timeout(Duration::from_secs(3), async {
            self.w.write_all(&raus).await?;
            self.w.flush().await?;
            self.w.shutdown().await
        })
        .await
        .context("Abmelden hängt")??;
        // Der Server soll zuerst schließen, sonst kann die Abmeldung unterwegs verloren gehen.
        let _ = timeout(Duration::from_secs(1), &mut self.leser).await;
        Ok(())
    }
}

pub(crate) fn steuer(typ: u8, daten: &[u8]) -> Vec<u8> {
    let mut out = vec![2u8];
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&(daten.len() as u32).to_be_bytes()[1..]);
    out.push(typ);
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(daten);
    out
}

fn status_code(n: &Nachricht) -> Option<String> {
    if n.typ != 20 {
        return None;
    }
    let v = amf_lesen(&n.daten);
    if v.first()?.als_text()? != "onStatus" {
        return None;
    }
    v.iter()
        .find_map(|x| x.feld("code").and_then(|c| c.als_text()).map(String::from))
}

/// Auf Ping-Anfragen antworten.
pub(crate) async fn pong<W: AsyncWrite + Unpin>(n: &Nachricht, w: &mut W) -> Result<()> {
    if n.typ == 4 && n.daten.len() >= 6 && n.daten[0] == 0 && n.daten[1] == 6 {
        let mut d = vec![0, 7];
        d.extend_from_slice(&n.daten[2..6]);
        w.write_all(&steuer(4, &d)).await?;
    }
    Ok(())
}

/// Auf `_result`/`_error` mit dieser Transaktionsnummer warten.
async fn antwort<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    e: &mut Empfang<R>,
    w: &mut W,
    tid: f64,
) -> Result<Vec<Amf>> {
    let f = async {
        loop {
            let n = e.naechste().await?;
            pong(&n, w).await?;
            if n.typ != 20 {
                continue;
            }
            let v = amf_lesen(&n.daten);
            let name = v.first().and_then(|x| x.als_text()).unwrap_or_default();
            if v.get(1) != Some(&Amf::Zahl(tid)) {
                continue;
            }
            match name {
                "_result" => return Ok(v),
                "_error" => {
                    let text = v
                        .iter()
                        .find_map(|x| {
                            x.feld("description")
                                .or_else(|| x.feld("code"))
                                .and_then(|c| c.als_text())
                        })
                        .unwrap_or("abgelehnt")
                        .to_string();
                    bail!("Server lehnt ab: {text}")
                }
                _ => {}
            }
        }
    };
    timeout(Duration::from_secs(10), f)
        .await
        .context("Server antwortet nicht")?
}

// ---------------------------------------------------------------- FLV

pub struct Tag {
    pub typ: u8,
    pub ts: u32,
    pub daten: Vec<u8>,
}

/// FLV-Datei-Kopf überspringen.
pub async fn flv_kopf<R: AsyncRead + Unpin>(r: &mut R) -> Result<()> {
    let mut k = [0u8; 9];
    r.read_exact(&mut k).await?;
    if &k[..3] != b"FLV" {
        bail!("kein FLV");
    }
    let rest = u32::from_be_bytes([k[5], k[6], k[7], k[8]]) as usize;
    let mut skip = vec![0u8; rest.saturating_sub(9) + 4];
    r.read_exact(&mut skip).await?;
    Ok(())
}

pub async fn flv_tag<R: AsyncRead + Unpin>(r: &mut R) -> Result<Tag> {
    let mut k = [0u8; 11];
    r.read_exact(&mut k).await?;
    let laenge = u32::from_be_bytes([0, k[1], k[2], k[3]]) as usize;
    let ts = u32::from_be_bytes([k[7], k[4], k[5], k[6]]);
    let mut daten = vec![0u8; laenge + 4];
    r.read_exact(&mut daten).await?;
    daten.truncate(laenge);
    Ok(Tag {
        typ: k[0] & 0x1F,
        ts,
        daten,
    })
}

// ---------------------------------------------------------------- Twitch-VOD-Spur (wie OBS)

/// Ankündigung der VOD-Spur, einmal am Anfang (OBS: flv_additional_meta_data).
pub fn vod_ankuendigung() -> Vec<u8> {
    let mut d = Vec::new();
    amf_schreiben(&mut d, &Amf::text("@setDataFrame"));
    amf_schreiben(&mut d, &Amf::text("onExpectAdditionalMedia"));
    amf_schreiben(
        &mut d,
        &Amf::obj(&[
            (
                "processingIntents",
                Amf::Liste(vec![Amf::text("ArchiveProgramNarrationAudio")]),
            ),
            (
                "additionalMedia",
                Amf::obj(&[(
                    "stream0",
                    Amf::obj(&[
                        ("type", Amf::Zahl(8.0)),
                        (
                            "mediaLabels",
                            Amf::obj(&[("contentType", Amf::text("PNAR"))]),
                        ),
                    ]),
                )]),
            ),
            (
                "defaultMedia",
                Amf::obj(&[(
                    "audio",
                    Amf::obj(&[(
                        "mediaLabels",
                        Amf::obj(&[("contentType", Amf::text("PRM"))]),
                    )]),
                )]),
            ),
        ]),
    );
    d
}

fn u29(out: &mut Vec<u8>, v: u32) {
    if v <= 0x7F {
        out.push(v as u8);
    } else if v <= 0x3FFF {
        out.extend_from_slice(&[0x80 | (v >> 7) as u8, (v & 0x7F) as u8]);
    } else if v <= 0x1F_FFFF {
        out.extend_from_slice(&[
            0x80 | (v >> 14) as u8,
            0x80 | ((v >> 7) & 0x7F) as u8,
            (v & 0x7F) as u8,
        ]);
    } else {
        out.extend_from_slice(&[
            0x80 | (v >> 22) as u8,
            0x80 | ((v >> 15) & 0x7F) as u8,
            0x80 | ((v >> 8) & 0x7F) as u8,
            (v & 0xFF) as u8,
        ]);
    }
}

/// Ein Stück der VOD-Spur (OBS: flv_build_additional_audio). `audio` ist der Inhalt eines
/// FLV-Audio-Tags (0xAF, AAC-Pakettyp, Daten) – genau das, was OBS hineinschreibt.
pub fn vod_audio(audio: &[u8]) -> Vec<u8> {
    let mut d = Vec::with_capacity(audio.len() + 48);
    amf_schreiben(&mut d, &Amf::text("additionalMedia"));
    d.push(3);
    amf_name(&mut d, "id");
    amf_schreiben(&mut d, &Amf::text("stream0"));
    amf_name(&mut d, "media");
    d.push(0x11); // AMF0 → AMF3
    d.push(0x0C); // AMF3 ByteArray
    u29(&mut d, 1 | (((audio.len() as u32) & 0x0FFF_FFFF) << 1));
    d.extend_from_slice(audio);
    d.extend_from_slice(&[0, 0, 9]);
    d
}

/// `onMetaData` aus FFmpegs FLV mit `@setDataFrame` davor, wie es RTMP-Server erwarten.
pub fn mit_set_data_frame(meta: &[u8]) -> Vec<u8> {
    let mut d = Vec::new();
    amf_schreiben(&mut d, &Amf::text("@setDataFrame"));
    d.extend_from_slice(meta);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adressen() {
        let a = adresse("rtmp://live.twitch.tv/app/live_123").unwrap();
        assert_eq!(a.host, "live.twitch.tv");
        assert_eq!(a.port, 1935);
        assert_eq!(a.app, "app");
        assert_eq!(a.key, "live_123");
        assert_eq!(a.tc_url, "rtmp://live.twitch.tv/app");
        let a = adresse("rtmps://x.example:4443/a/b/KEY?x").unwrap();
        assert!(a.tls);
        assert_eq!(a.port, 4443);
        assert_eq!(a.app, "a/b");
        assert!(adresse("rtmp://host/app/").is_err());
    }

    #[test]
    fn amf_hin_und_zurueck() {
        let v = vod_ankuendigung();
        let l = amf_lesen(&v);
        assert_eq!(l[1], Amf::text("onExpectAdditionalMedia"));
        let o = &l[2];
        assert_eq!(
            o.feld("additionalMedia")
                .and_then(|m| m.feld("stream0"))
                .and_then(|s| s.feld("type")),
            Some(&Amf::Zahl(8.0))
        );
    }

    #[test]
    fn vod_audio_wie_obs() {
        let d = vod_audio(&[0xAF, 1, 9, 9]);
        // "additionalMedia" string, object{id:"stream0", media: AMF3 bytearray}
        let ende = &d[d.len() - 10..];
        assert_eq!(ende, &[0x11, 0x0C, 9, 0xAF, 1, 9, 9, 0, 0, 9]);
        let mut x = Vec::new();
        u29(&mut x, 1 | (300 << 1));
        assert_eq!(x, vec![0x84, 0x59]);
    }

    #[test]
    fn verschachtelung_ist_begrenzt() {
        let mut tief = Vec::new();
        for _ in 0..200_000 {
            tief.extend_from_slice(&[0x0A, 0, 0, 0, 1]);
        }
        assert!(amf_lesen(&tief).is_empty());
    }

    #[test]
    fn grosse_zeitstempel() {
        let c = chunks(8, 0x0100_0000, 1, &vec![0u8; CHUNK + 1]);
        // fmt0-Kopf 12 + 4 erweitert, dann Daten, dann 1 Byte Kopf + 4 erweitert
        assert_eq!(c.len(), 12 + 4 + CHUNK + 1 + 4 + 1);
        assert_eq!(c[CHUNK + 16], 0xC4);
    }
}
