//! Bilder aus EVE Online: Porträts, Logos, Schiffe und Gegenstände.
//!
//! Namen löst die öffentliche EVE-Schnittstelle (ESI) auf, die Bilder kommen vom Bilder-Server
//! von CCP. Beides braucht weder Schlüssel noch Anmeldung.
//!
//! Spieler, Corporations und Allianzen findet ESI ohne Anmeldung nur über den genauen Namen. Für
//! Schiffe und Gegenstände lädt der Server einmal die Namensliste, damit auch Teile reichen.

use crate::p;
use anyhow::{Result, anyhow, bail};
use base64::Engine as _;
use parking_lot::Mutex;
use sb_core::CoreRef;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime};

/// Stand der Schnittstelle, gegen den dieser Code geschrieben ist (`X-Compatibility-Date`)
const ESI_STAND: &str = "2026-08-18";
const LISTE_DATEI: &str = "eve-gegenstaende.json";
const LISTE_ALTER: Duration = Duration::from_secs(30 * 24 * 3600);
/// Nach einem Fehler erst nach dieser Pause wieder versuchen
const LISTE_PAUSE: Duration = Duration::from_secs(5 * 60);
const PRO_SEITE: usize = 24;
const MAX_BILD: usize = 10 * 1024 * 1024;

type Liste = Arc<Vec<(i64, String)>>;

/// Die Namensliste ist für alle Streamer auf dem Server dieselbe.
#[derive(Default)]
struct Gegenstaende {
    liste: Option<Liste>,
    geladen: Option<SystemTime>,
    laedt: bool,
    fehler: Option<(Instant, String)>,
}

static GEGENSTAENDE: LazyLock<Mutex<Gegenstaende>> = LazyLock::new(Mutex::default);
static FORTSCHRITT: AtomicU8 = AtomicU8::new(0);
/// Welche Bilder es zu einem Gegenstand gibt (`render`, `icon`, `bp` …)
static BILDARTEN: LazyLock<Mutex<HashMap<i64, Vec<String>>>> = LazyLock::new(Mutex::default);

fn esi_base() -> String {
    std::env::var("EVE_ESI_URL").unwrap_or_else(|_| "https://esi.evetech.net".into())
}
fn bilder_base() -> String {
    std::env::var("EVE_BILDER_URL").unwrap_or_else(|_| "https://images.evetech.net".into())
}

fn kopfzahl(r: &reqwest::Response, name: &str) -> Option<u64> {
    r.headers().get(name)?.to_str().ok()?.trim().parse().ok()
}

/// Eine ESI-Anfrage. Ergebnis: Antwort und Anzahl der Seiten.
async fn esi(
    core: &CoreRef,
    pfad: &str,
    inhalt: Option<&Value>,
) -> Result<(Value, u64), EsiFehler> {
    esi_mit(core, pfad, inhalt, None).await
}

/// Wie `esi`, auf Wunsch mit dem Token eines angemeldeten Charakters.
pub(crate) async fn esi_mit(
    core: &CoreRef,
    pfad: &str,
    inhalt: Option<&Value>,
    token: Option<&str>,
) -> Result<(Value, u64), EsiFehler> {
    let url = format!("{}{pfad}", esi_base());
    let mut anfrage = match inhalt {
        Some(v) => core.http.post(url).json(v),
        None => core.http.get(url),
    };
    if let Some(t) = token {
        anfrage = anfrage.bearer_auth(t);
    }
    let r = anfrage
        .header("X-Compatibility-Date", ESI_STAND)
        .send()
        .await
        .map_err(|_| EsiFehler {
            warten: Some(5),
            text: "EVE Online ist gerade nicht erreichbar".into(),
        })?;
    let status = r.status();
    let seiten = kopfzahl(&r, "x-pages").unwrap_or(1);
    if !status.is_success() {
        let warten = match status.as_u16() {
            420 | 429 => Some(
                kopfzahl(&r, "retry-after")
                    .or(kopfzahl(&r, "x-esi-error-limit-reset"))
                    .unwrap_or(60),
            ),
            s if s >= 500 => Some(5),
            _ => None,
        };
        return Err(EsiFehler {
            warten,
            text: format!("EVE Online antwortet mit „{status}“"),
        });
    }
    let v = r.json().await.map_err(|_| EsiFehler {
        warten: Some(5),
        text: "Antwort von EVE Online nicht lesbar".into(),
    })?;
    Ok((v, seiten))
}

pub(crate) struct EsiFehler {
    /// Sekunden, nach denen ein neuer Versuch sinnvoll ist
    warten: Option<u64>,
    pub(crate) text: String,
}

impl From<EsiFehler> for anyhow::Error {
    fn from(f: EsiFehler) -> Self {
        anyhow!(f.text)
    }
}

/// Wie `esi`, wartet aber bei Überlastung so lange, wie ESI es verlangt.
async fn esi_geduldig(
    core: &CoreRef,
    pfad: &str,
    inhalt: Option<&Value>,
) -> Result<(Value, u64), EsiFehler> {
    let mut versuch = 0;
    loop {
        match esi(core, pfad, inhalt).await {
            Err(EsiFehler {
                warten: Some(s), ..
            }) if versuch < 4 => {
                versuch += 1;
                tokio::time::sleep(Duration::from_secs(s.clamp(1, 900))).await;
            }
            r => return r,
        }
    }
}

/// Trefferliste zu einem Teil des Namens: genaue Treffer zuerst, dann Wortanfänge, dann der Rest.
fn passende<'a>(liste: &'a [(i64, String)], q: &str) -> Vec<&'a (i64, String)> {
    let q = q.to_lowercase();
    let worte: Vec<&str> = q.split_whitespace().collect();
    if worte.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(u8, usize, &(i64, String))> = liste
        .iter()
        .filter_map(|e| {
            let n = e.1.to_lowercase();
            if !worte.iter().all(|w| n.contains(w)) {
                return None;
            }
            let rang = if n == q {
                0
            } else if n.starts_with(&q) {
                1
            } else if n.split_whitespace().any(|w| w.starts_with(worte[0])) {
                2
            } else {
                3
            };
            Some((rang, n.len(), e))
        })
        .collect();
    out.sort_by(|a, b| (a.0, a.1, &a.2.1).cmp(&(b.0, b.1, &b.2.1)));
    out.into_iter().map(|x| x.2).collect()
}

/// Setzt `laedt` auch dann zurück, wenn der Server mitten im Laden beendet wird.
struct Laden;
impl Drop for Laden {
    fn drop(&mut self) {
        GEGENSTAENDE.lock().laedt = false;
    }
}

async fn liste_holen(core: &CoreRef) -> Result<Vec<(i64, String)>, EsiFehler> {
    let (erste, seiten) = esi_geduldig(core, "/universe/types?page=1", None).await?;
    let schritte = (seiten * 2).max(1);
    let mut ids: Vec<i64> = Vec::new();
    let nimm = |ids: &mut Vec<i64>, v: Value| {
        ids.extend(v.as_array().into_iter().flatten().filter_map(Value::as_i64));
    };
    nimm(&mut ids, erste);
    for s in 2..=seiten {
        let (v, _) = esi_geduldig(core, &format!("/universe/types?page={s}"), None).await?;
        nimm(&mut ids, v);
        FORTSCHRITT.store((s * 100 / schritte) as u8, Ordering::Relaxed);
    }
    ids.sort_unstable();
    ids.dedup();
    let mut liste = Vec::with_capacity(ids.len());
    let teile = ids.chunks(1000).len();
    for (i, teil) in ids.chunks(1000).enumerate() {
        let (v, _) = esi_geduldig(core, "/universe/names", Some(&json!(teil))).await?;
        for x in v.as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (x["id"].as_i64(), x["name"].as_str()) {
                liste.push((id, name.to_string()));
            }
        }
        FORTSCHRITT.store((50 + (i + 1) * 50 / teile) as u8, Ordering::Relaxed);
    }
    if liste.is_empty() {
        return Err(EsiFehler {
            warten: None,
            text: "Die Liste der EVE-Gegenstände ist leer".into(),
        });
    }
    Ok(liste)
}

/// Namensliste, falls schon da. Fehlt sie oder ist sie alt, wird sie im Hintergrund geladen.
async fn liste(core: &CoreRef) -> Option<Liste> {
    let datei = core.config.data_dir.join(LISTE_DATEI);
    if GEGENSTAENDE.lock().liste.is_none()
        && let Ok(text) = tokio::fs::read(&datei).await
        && let Ok(l) = serde_json::from_slice::<Vec<(i64, String)>>(&text)
    {
        let zeit = tokio::fs::metadata(&datei)
            .await
            .and_then(|m| m.modified())
            .ok();
        let mut g = GEGENSTAENDE.lock();
        g.liste = Some(Arc::new(l));
        g.geladen = zeit;
    }
    let mut g = GEGENSTAENDE.lock();
    let frisch = g.liste.is_some()
        && g.geladen
            .is_some_and(|z| z.elapsed().is_ok_and(|a| a < LISTE_ALTER));
    let pause = g
        .fehler
        .as_ref()
        .is_some_and(|f| f.0.elapsed() < LISTE_PAUSE);
    if !frisch && !g.laedt && !pause {
        g.laedt = true;
        g.fehler = None;
        FORTSCHRITT.store(0, Ordering::Relaxed);
        let waechter = Laden;
        let c = core.clone();
        core.spawn_task(async move {
            let _waechter = waechter;
            match liste_holen(&c).await {
                Ok(l) => {
                    if let Ok(text) = serde_json::to_vec(&l)
                        && let Err(e) = tokio::fs::write(&datei, text).await
                    {
                        tracing::warn!("{LISTE_DATEI} speichern: {e}");
                    }
                    let mut g = GEGENSTAENDE.lock();
                    g.liste = Some(Arc::new(l));
                    g.geladen = Some(SystemTime::now());
                }
                Err(e) => {
                    tracing::warn!("EVE-Gegenstände laden: {}", e.text);
                    GEGENSTAENDE.lock().fehler = Some((Instant::now(), e.text));
                }
            }
        });
    }
    g.liste.clone()
}

/// Welche Bilder gibt es zu dem Gegenstand? Leer, wenn der Bilder-Server ihn nicht kennt.
async fn bildarten(core: CoreRef, id: i64) -> Vec<String> {
    if let Some(a) = BILDARTEN.lock().get(&id) {
        return a.clone();
    }
    let url = format!("{}/types/{id}", bilder_base());
    let Ok(r) = core
        .http
        .get(url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    else {
        return Vec::new();
    };
    let status = r.status();
    if !status.is_success() && status.as_u16() != 404 {
        return Vec::new(); // vorübergehend: nicht merken
    }
    let arten: Vec<String> = r.json().await.unwrap_or_default();
    BILDARTEN.lock().insert(id, arten.clone());
    arten
}

fn bild_url(art: &str, id: i64, bild: &str, groesse: u32) -> String {
    format!("{}/{art}/{id}/{bild}?size={groesse}", bilder_base())
}

/// {q, seite?, nur?: characters|types}
async fn suche(core: &CoreRef, v: &Value) -> Result<Value> {
    let q = p(v, "q").trim().to_string();
    let nur = p(v, "nur");
    let seite = v["seite"].as_u64().unwrap_or(1).max(1) as usize;
    if q.chars().count() < 2 {
        bail!("Bitte mindestens zwei Zeichen eingeben");
    }
    let mut treffer = Vec::new();
    let mut fehler = None;
    let mut genau: Vec<(i64, String)> = Vec::new();
    if seite == 1 {
        match esi(core, "/universe/ids", Some(&json!([q]))).await {
            Ok((r, _)) => {
                let lies = |k: &str| {
                    r[k].as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| Some((x["id"].as_i64()?, x["name"].as_str()?.to_string())))
                        .collect::<Vec<_>>()
                };
                for (art, bild) in [
                    ("characters", "portrait"),
                    ("corporations", "logo"),
                    ("alliances", "logo"),
                ] {
                    if !nur.is_empty() && nur != art {
                        continue;
                    }
                    for (id, name) in lies(art) {
                        treffer.push(json!({ "art": art, "id": id, "name": name, "bild": bild,
                            "vorschau": bild_url(art, id, bild, 128) }));
                    }
                }
                genau = lies("inventory_types");
            }
            Err(e) => fehler = Some(e.text),
        }
    }
    let mut antwort = json!({ "weiter": false, "laedt": false });
    if nur.is_empty() || nur == "types" {
        let liste = liste(core).await;
        let gefunden: Vec<(i64, String)> = match &liste {
            Some(l) => {
                let alle = passende(l, &q);
                antwort["weiter"] = json!(alle.len() > seite * PRO_SEITE);
                alle.into_iter()
                    .skip((seite - 1) * PRO_SEITE)
                    .take(PRO_SEITE)
                    .cloned()
                    .collect()
            }
            None => genau,
        };
        if liste.is_none() {
            let g = GEGENSTAENDE.lock();
            antwort["laedt"] = json!(g.laedt);
            antwort["fortschritt"] = json!(FORTSCHRITT.load(Ordering::Relaxed));
            if let Some((_, text)) = &g.fehler {
                antwort["listeFehlt"] = json!(text);
            }
        }
        let arten = futures_util::future::join_all(
            gefunden.iter().map(|(id, _)| bildarten(core.clone(), *id)),
        )
        .await;
        for ((id, name), arten) in gefunden.into_iter().zip(arten) {
            for bild in arten {
                let groesse = if bild == "render" { 128 } else { 64 };
                treffer.push(
                    json!({ "art": "types", "id": id, "name": name, "bild": bild,
                    "vorschau": bild_url("types", id, &bild, groesse) }),
                );
            }
        }
    }
    if treffer.is_empty()
        && let Some(f) = fehler
    {
        bail!(f);
    }
    antwort["treffer"] = json!(treffer);
    Ok(antwort)
}

/// Dateiendung nach dem Inhalt, nicht nach der Adresse
fn bildtyp(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if b.starts_with(b"\xff\xd8\xff") {
        Some(("jpg", "image/jpeg"))
    } else if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

/// Ein Bild in voller Größe holen. Die Adresse baut der Server selbst.
async fn bild(core: &CoreRef, v: &Value) -> Result<Value> {
    let (art, bild) = (p(v, "art"), p(v, "bild"));
    let id = v["id"].as_i64().unwrap_or(0);
    let erlaubt = match art.as_str() {
        "characters" => bild == "portrait",
        "corporations" | "alliances" => bild == "logo",
        "types" => !bild.is_empty() && bild.chars().all(|c| c.is_ascii_lowercase()),
        _ => false,
    };
    if !erlaubt || id <= 0 {
        bail!("Unbekanntes EVE-Bild");
    }
    // Symbole gibt es nur klein, größer angefordert würden sie bloß unscharf
    let url = match bild.as_str() {
        "portrait" | "logo" | "render" => bild_url(&art, id, &bild, 512),
        _ => format!("{}/{art}/{id}/{bild}", bilder_base()),
    };
    let r = core.http.get(url).send().await?;
    if !r.status().is_success() {
        bail!("Download fehlgeschlagen: {}", r.status());
    }
    if r.content_length().is_some_and(|n| n as usize > MAX_BILD) {
        bail!("Das Bild ist zu groß");
    }
    let daten = r.bytes().await?;
    if daten.len() > MAX_BILD {
        bail!("Das Bild ist zu groß");
    }
    let (endung, typ) =
        bildtyp(&daten).ok_or_else(|| anyhow!("EVE Online hat kein Bild geliefert"))?;
    Ok(json!({ "endung": endung, "typ": typ,
        "daten": base64::engine::general_purpose::STANDARD.encode(&daten) }))
}

/// Angaben zu einem Charakter für die Charakter-Anzeige.
async fn charakter(core: &CoreRef, v: &Value) -> Result<Value> {
    let id = v["id"].as_i64().filter(|i| *i > 0);
    let id = id.ok_or_else(|| anyhow!("Charakter fehlt"))?;
    let (c, _) = esi(core, &format!("/characters/{id}"), None).await?;
    let gruppe = async |art: &str, id: &Value| -> Result<Value> {
        let Some(id) = id.as_i64() else {
            return Ok(Value::Null);
        };
        let (g, _) = esi(core, &format!("/{art}/{id}"), None).await?;
        Ok(json!({ "id": id, "name": g["name"], "kuerzel": g["ticker"] }))
    };
    Ok(json!({
        "id": id, "name": c["name"], "sicherheit": c["security_status"],
        "corp": gruppe("corporations", &c["corporation_id"]).await?,
        "allianz": gruppe("alliances", &c["alliance_id"]).await?,
    }))
}

pub fn start(core: &CoreRef) {
    let c = core.clone();
    core.register_op(
        "eve.suche",
        "Bilder aus EVE Online suchen. {q, seite?, nur?: characters|types}",
        move |_, v| {
            let c = c.clone();
            async move { suche(&c, &v).await }
        },
    );
    let c = core.clone();
    core.register_op(
        "eve.bild",
        "Ein Bild aus EVE Online laden. {art, id, bild}. Ergebnis: {daten (Base64), typ, endung}",
        move |_, v| {
            let c = c.clone();
            async move { bild(&c, &v).await }
        },
    );
    let c = core.clone();
    core.register_op(
        "eve.charakter",
        "Corporation, Allianz und Sicherheitsstatus eines EVE-Charakters. {id}",
        move |_, v| {
            let c = c.clone();
            async move { charakter(&c, &v).await }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reihenfolge() {
        let l: Vec<(i64, String)> = [
            "Republic Fleet Rifter",
            "Rifter Blueprint",
            "Drifter Hull",
            "Rifter",
            "Merlin",
        ]
        .iter()
        .enumerate()
        .map(|(i, n)| (i as i64, n.to_string()))
        .collect();
        let namen =
            |q: &str| -> Vec<&str> { passende(&l, q).into_iter().map(|x| x.1.as_str()).collect() };
        assert_eq!(
            namen("rifter"),
            [
                "Rifter",
                "Rifter Blueprint",
                "Republic Fleet Rifter",
                "Drifter Hull"
            ]
        );
        assert_eq!(namen("fleet rif"), ["Republic Fleet Rifter"]);
        assert!(namen("  ").is_empty());
    }

    #[test]
    fn typ_nach_inhalt() {
        assert_eq!(bildtyp(b"\xff\xd8\xff\xe0").unwrap().0, "jpg");
        assert_eq!(bildtyp(b"\x89PNG\r\n\x1a\n").unwrap().0, "png");
        assert!(bildtyp(b"<html>").is_none());
    }
}
