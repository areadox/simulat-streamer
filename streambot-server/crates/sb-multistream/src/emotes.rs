//! Emotes für den Chat-Reiter im Dock: Bilder von Twitch und Kick, dazu die Zusatz-Emotes von
//! 7TV, BetterTTV und FrankerFaceZ, die nur als Wort im Text stehen.
//!
//! Der Server lädt die Bilder und rechnet sie in PNG um, denn Qt in OBS kann kein WebP.
//! Animierte Emotes werden zu einem PNG mit allen Einzelbildern untereinander.
//!
//! Ein Emote heißt überall `<Dienst>/<Kennung>`, z. B. `t/25` (Twitch), `k/37226` (Kick).

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use image::{
    AnimationDecoder, ImageDecoder, ImageFormat, RgbaImage,
    codecs::{gif::GifDecoder, webp::WebPDecoder},
    imageops::{FilterType, resize},
};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Notify, Semaphore};

/// Höhe der Bilder für das Dock, reicht auch für Bildschirme mit doppelter Auflösung
const HOEHE: u32 = 48;
const MAX_BREITE: u32 = 192;
const MAX_BILDER: usize = 60;
const MAX_BYTES: usize = 3_000_000;
const MAX_KANTE: u32 = 1024;
/// So viele Bilder bleiben im Speicher
const MERKEN: usize = 600;
const LISTEN_ALTER: Duration = Duration::from_secs(3600);
const NOCHMAL: Duration = Duration::from_secs(600);

#[derive(Clone)]
enum Bild {
    Laedt,
    Fehlt(Instant),
    Da(Arc<Value>),
}

#[derive(Default)]
struct Zustand {
    /// Zusatz-Emotes: Wort → Emote
    worte: HashMap<String, String>,
    geladen: Option<(Instant, String)>,
    bilder: HashMap<String, Bild>,
}

pub struct Emotes {
    http: reqwest::Client,
    /// Nur für Tests: alle Adressen auf einen eigenen Server umleiten
    umleitung: Option<String>,
    z: Mutex<Zustand>,
    zugleich: Semaphore,
}

impl Default for Emotes {
    fn default() -> Self {
        Emotes {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .build()
                .expect("http"),
            umleitung: std::env::var("STREAMBOT_EMOTE_TEST")
                .ok()
                .filter(|x| !x.is_empty()),
            z: Default::default(),
            zugleich: Semaphore::new(6),
        }
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

/// Kennung nur annehmen, wenn sie gefahrlos in eine Adresse passt
fn schluessel(dienst: &str, id: &Value) -> Option<String> {
    let id = text(id);
    let ok = !id.is_empty()
        && id.len() <= 100
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then(|| format!("{dienst}/{id}"))
}

fn bild_adresse(schluessel: &str) -> Option<String> {
    let (dienst, id) = schluessel.split_once('/')?;
    Some(match dienst {
        "t" => format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/2.0"),
        "k" => format!("https://files.kick.com/emotes/{id}/fullsize"),
        "7" => format!("https://cdn.7tv.app/emote/{id}/2x.webp"),
        "b" => format!("https://cdn.betterttv.net/emote/{id}/2x"),
        "f" => format!("https://cdn.frankerfacez.com/emote/{id}/2"),
        // FrankerFaceZ hat nicht jedes Emote in doppelter Größe
        "g" => format!("https://cdn.frankerfacez.com/emote/{id}/1"),
        _ => return None,
    })
}

fn siebentv(liste: &Value, worte: &mut HashMap<String, String>) {
    for e in liste.as_array().into_iter().flatten() {
        if let Some(k) = schluessel("7", &e["id"]) {
            worte.insert(text(&e["name"]), k);
        }
    }
}

fn bttv(liste: &Value, worte: &mut HashMap<String, String>) {
    for e in liste.as_array().into_iter().flatten() {
        if let Some(k) = schluessel("b", &e["id"]) {
            worte.insert(text(&e["code"]), k);
        }
    }
}

fn ffz(v: &Value, worte: &mut HashMap<String, String>) {
    for satz in v["sets"].as_object().into_iter().flat_map(|s| s.values()) {
        for e in satz["emoticons"].as_array().into_iter().flatten() {
            let dienst = if e["urls"]["2"].is_string() { "f" } else { "g" };
            if let Some(k) = schluessel(dienst, &e["id"]) {
                worte.insert(text(&e["name"]), k);
            }
        }
    }
}

impl Emotes {
    async fn holen(&self, url: &str) -> Result<Vec<u8>> {
        let url = match &self.umleitung {
            Some(u) => url.replacen("https:/", u, 1),
            None => url.to_string(),
        };
        let mut r = self.http.get(&url).send().await?.error_for_status()?;
        let mut daten = Vec::new();
        while let Some(teil) = r.chunk().await? {
            daten.extend_from_slice(&teil);
            if daten.len() > MAX_BYTES {
                bail!("zu groß");
            }
        }
        Ok(daten)
    }

    async fn holen_json(&self, url: String) -> Result<Value> {
        // solange wartet das Dock auf seine ersten Nachrichten
        let daten = tokio::time::timeout(Duration::from_secs(4), self.holen(&url)).await??;
        Ok(serde_json::from_slice(&daten)?)
    }

    /// Listen der Zusatz-Emotes laden, falls sie fehlen oder alt sind
    pub async fn listen_laden(&self, twitch_id: &str) {
        if self
            .z
            .lock()
            .geladen
            .as_ref()
            .is_some_and(|(wann, fuer)| fuer == twitch_id && wann.elapsed() < LISTEN_ALTER)
        {
            return;
        }
        let id = schluessel("", &json!(twitch_id)).unwrap_or_default();
        let kanal = |url: &str| {
            let url = format!("{url}{}", id.trim_start_matches('/'));
            let hat = !id.is_empty();
            async move {
                if !hat {
                    return Ok(Value::Null);
                }
                self.holen_json(url).await
            }
        };
        let (g7, gb, k7, kb, kf) = tokio::join!(
            self.holen_json("https://7tv.io/v3/emote-sets/global".into()),
            self.holen_json("https://api.betterttv.net/3/cached/emotes/global".into()),
            kanal("https://7tv.io/v3/users/twitch/"),
            kanal("https://api.betterttv.net/3/cached/users/twitch/"),
            kanal("https://api.frankerfacez.com/v1/room/id/"),
        );
        // Wer dort kein Konto hat, bekommt 404: ein Dienst weniger ist kein Problem
        let da = |r: Result<Value>| r.unwrap_or_default();
        let mut worte = HashMap::new();
        siebentv(&da(g7)["emotes"], &mut worte);
        bttv(&da(gb), &mut worte);
        siebentv(&da(k7)["emote_set"]["emotes"], &mut worte);
        let kb = da(kb);
        bttv(&kb["channelEmotes"], &mut worte);
        bttv(&kb["sharedEmotes"], &mut worte);
        ffz(&da(kf), &mut worte);
        let mut z = self.z.lock();
        // beim Auffrischen gerade nichts erreichbar: die alten behalten
        if !worte.is_empty() || z.geladen.as_ref().is_none_or(|(_, f)| f != twitch_id) {
            z.worte = worte;
        }
        z.geladen = Some((Instant::now(), twitch_id.into()));
    }

    /// Zerlegt eine Nachricht in `{t: Text}` und `{t: Name, k: Emote}`; None ohne Emotes
    pub fn teile(&self, plattform: &str, nachricht: &str, fragmente: &Value) -> Option<Value> {
        let z = self.z.lock();
        let ganz = [json!({ "type": "text", "text": nachricht })];
        let fragmente = fragmente
            .as_array()
            .filter(|f| !f.is_empty())
            .map_or(&ganz[..], |f| &f[..]);
        let mut raus: Vec<Value> = Vec::new();
        let mut offen = String::new();
        let mut emote = |offen: &mut String, name: &str, k: &str| {
            if !offen.is_empty() {
                raus.push(json!({ "t": std::mem::take(offen) }));
            }
            raus.push(json!({ "t": name, "k": k }));
        };
        let dienst = if plattform == "kick" { "k" } else { "t" };
        for f in fragmente {
            let t = text(&f["text"]);
            if f["type"] == "emote"
                && let Some(k) = schluessel(dienst, &f["emote"]["id"])
            {
                emote(&mut offen, &t, &k);
                continue;
            }
            for stueck in t.split_inclusive(char::is_whitespace) {
                let wort = stueck.trim_end();
                match z.worte.get(wort) {
                    Some(k) => {
                        emote(&mut offen, wort, k);
                        offen.push_str(&stueck[wort.len()..]);
                    }
                    None => offen.push_str(stueck),
                }
            }
        }
        if raus.is_empty() {
            return None;
        }
        if !offen.is_empty() {
            raus.push(json!({ "t": offen }));
        }
        Some(Value::Array(raus))
    }

    /// Fertiges Bild `{k, png, ms}`. Fehlt es noch, wird es geladen und `wecken` meldet sich.
    pub fn bild(self: &Arc<Self>, schluessel: &str, wecken: &Arc<Notify>) -> Option<Arc<Value>> {
        let mut z = self.z.lock();
        match z.bilder.get(schluessel) {
            Some(Bild::Da(b)) => return Some(b.clone()),
            Some(Bild::Laedt) => return None,
            Some(Bild::Fehlt(wann)) if wann.elapsed() < NOCHMAL => return None,
            _ => {}
        }
        z.bilder.insert(schluessel.into(), Bild::Laedt);
        drop(z);
        let (me, k, wecken) = (self.clone(), schluessel.to_string(), wecken.clone());
        tokio::spawn(async move {
            let b = match me.bild_laden(&k).await {
                Ok(v) => Bild::Da(Arc::new(v)),
                Err(e) => {
                    tracing::debug!("Emote {k}: {e:#}");
                    Bild::Fehlt(Instant::now())
                }
            };
            let da = matches!(b, Bild::Da(_));
            me.z.lock().bilder.insert(k, b);
            if da {
                wecken.notify_one();
            }
        });
        None
    }

    async fn bild_laden(&self, k: &str) -> Result<Value> {
        let _platz = self.zugleich.acquire().await?;
        let url = bild_adresse(k).ok_or_else(|| anyhow!("unbekannter Dienst"))?;
        let daten = self.holen(&url).await?;
        let (png, ms) = tokio::task::spawn_blocking(move || umrechnen(&daten)).await??;
        Ok(json!({
            "k": k, "ms": ms.iter().map(|m| json!({ "ms": m })).collect::<Vec<_>>(),
            "png": base64::engine::general_purpose::STANDARD.encode(png),
        }))
    }

    /// Alte Bilder vergessen, außer sie stehen noch im Verlauf
    pub fn aufraeumen(&self, gebraucht: &HashSet<String>) {
        let mut z = self.z.lock();
        if z.bilder.len() > MERKEN {
            z.bilder
                .retain(|k, b| gebraucht.contains(k) || matches!(b, Bild::Laedt));
        }
    }
}

/// Macht aus PNG, GIF, WebP oder JPEG ein PNG mit allen Einzelbildern untereinander.
/// Zurück kommen das PNG und die Dauer jedes Bilds in Millisekunden (ein Eintrag = unbewegt).
fn umrechnen(daten: &[u8]) -> Result<(Vec<u8>, Vec<u32>)> {
    let format = image::guess_format(daten)?;
    let (b, h) = image::ImageReader::with_format(Cursor::new(daten), format).into_dimensions()?;
    if b == 0 || h == 0 || b > MAX_KANTE || h > MAX_KANTE {
        bail!("Bildgröße {b}×{h}");
    }
    let mut hoehe = h.min(HOEHE);
    let mut breite = (b * hoehe).div_ceil(h).max(1);
    if breite > MAX_BREITE {
        breite = MAX_BREITE;
        hoehe = (h * MAX_BREITE / b).max(1);
    }
    let klein = |i: &RgbaImage| resize(i, breite, hoehe, FilterType::Triangle);

    let frames = match format {
        ImageFormat::Gif => Some(GifDecoder::new(Cursor::new(daten))?.into_frames()),
        ImageFormat::WebP => {
            let d = WebPDecoder::new(Cursor::new(daten))?;
            debug_assert_eq!(d.dimensions(), (b, h));
            d.has_animation().then(|| d.into_frames())
        }
        _ => None,
    };
    let mut bilder: Vec<(RgbaImage, u32)> = Vec::new();
    match frames {
        Some(frames) => {
            // Lange Animationen: beim Erreichen der Grenze jedes zweite Bild weglassen
            let mut schritt = 1;
            for (nr, f) in frames.take(MAX_BILDER * 16).enumerate() {
                // ein kaputtes Ende soll nicht das ganze Emote kosten
                let Ok(f) = f else { break };
                let (z, n) = f.delay().numer_denom_ms();
                // wie im Browser: ohne sinnvolle Angabe 100 ms
                let ms = match z / n.max(1) {
                    x if x <= 10 => 100,
                    x => x,
                };
                if nr % schritt != 0 {
                    if let Some(l) = bilder.last_mut() {
                        l.1 += ms;
                    }
                    continue;
                }
                if bilder.len() == MAX_BILDER {
                    schritt *= 2;
                    let alt = std::mem::take(&mut bilder);
                    for (i, (bild, ms)) in alt.into_iter().enumerate() {
                        match bilder.last_mut() {
                            Some(l) if i % 2 == 1 => l.1 += ms,
                            _ => bilder.push((bild, ms)),
                        }
                    }
                }
                bilder.push((klein(f.buffer()), ms));
            }
        }
        None => {
            let i = image::load_from_memory_with_format(daten, format)?.into_rgba8();
            bilder.push((klein(&i), 0));
        }
    }
    if bilder.is_empty() {
        bail!("kein Bild enthalten");
    }
    let mut streifen = RgbaImage::new(breite, hoehe * bilder.len() as u32);
    for (nr, (i, _)) in bilder.iter().enumerate() {
        image::imageops::replace(&mut streifen, i, 0, nr as i64 * i64::from(hoehe));
    }
    let mut png = Cursor::new(Vec::new());
    streifen
        .write_to(&mut png, ImageFormat::Png)
        .context("PNG")?;
    Ok((
        png.into_inner(),
        bilder.into_iter().map(|(_, ms)| ms).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, Frame, Rgba, codecs::gif::GifEncoder};

    fn gif(anzahl: usize) -> Vec<u8> {
        let mut raus = Vec::new();
        let mut e = GifEncoder::new(&mut raus);
        for i in 0..anzahl {
            let farbe = Rgba([(i * 2) as u8, 0, 200, 255]);
            e.encode_frame(Frame::from_parts(
                RgbaImage::from_pixel(112, 56, farbe),
                0,
                0,
                Delay::from_numer_denom_ms(50, 1),
            ))
            .unwrap();
        }
        drop(e);
        raus
    }

    #[test]
    fn worte_und_fragmente() {
        let e = Emotes::default();
        assert!(e.teile("twitch", "hallo Welt", &Value::Null).is_none());
        e.z.lock().worte.insert("KEKW".into(), "7/abc".into());
        assert_eq!(
            e.teile("youtube", "na KEKW  KEKWx", &Value::Null).unwrap(),
            json!([{ "t": "na " }, { "t": "KEKW", "k": "7/abc" }, { "t": "  KEKWx" }])
        );
        let f = json!([{ "type": "emote", "text": "Kappa", "emote": { "id": "25" } }, { "type": "text", "text": " KEKW" },
            { "type": "emote", "text": "böse", "emote": { "id": "../x" } }]);
        assert_eq!(
            e.teile("twitch", "", &f).unwrap(),
            json!([{ "t": "Kappa", "k": "t/25" }, { "t": " " }, { "t": "KEKW", "k": "7/abc" }, { "t": "böse" }])
        );
        assert_eq!(e.teile("kick", "", &f).unwrap()[0]["k"], "k/25");
    }

    #[test]
    fn listen_lesen() {
        let mut w = HashMap::new();
        siebentv(&json!([{ "id": "01A", "name": "Sieben" }]), &mut w);
        bttv(
            &json!([{ "id": "5f", "code": "Better" }, { "id": "a/b", "code": "Schlecht" }]),
            &mut w,
        );
        ffz(
            &json!({ "sets": { "1": { "emoticons": [{ "id": 9, "name": "Franker", "urls": { "1": "x", "2": "y" } },
                { "id": 8, "name": "Klein", "urls": { "1": "x" } }] } } }),
            &mut w,
        );
        assert_eq!(w["Sieben"], "7/01A");
        assert_eq!(w["Better"], "b/5f");
        assert_eq!(w["Franker"], "f/9");
        assert_eq!(w["Klein"], "g/8");
        assert!(!w.contains_key("Schlecht"));
        assert!(w.values().all(|k| bild_adresse(k).is_some()));
    }

    #[test]
    fn animiert_wird_streifen() {
        let (png, ms) = umrechnen(&gif(3)).unwrap();
        let i = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(i.dimensions(), (96, 48 * 3));
        assert_eq!(ms, [50, 50, 50]);
        assert_eq!(i.get_pixel(5, 48 * 2 + 5)[0], 4);
        // lange Animation: weniger Bilder, gleiche Gesamtdauer
        let (_, ms) = umrechnen(&gif(125)).unwrap();
        assert!(ms.len() <= MAX_BILDER && ms.len() > 20, "{}", ms.len());
        assert_eq!(ms.iter().sum::<u32>(), 125 * 50);
    }

    #[test]
    fn stehendes_bild() {
        for f in [ImageFormat::Png, ImageFormat::WebP] {
            let mut d = Cursor::new(Vec::new());
            RgbaImage::from_pixel(28, 28, Rgba([1, 2, 3, 0]))
                .write_to(&mut d, f)
                .unwrap();
            let (png, ms) = umrechnen(&d.into_inner()).unwrap();
            assert_eq!(ms, [0]);
            let i = image::load_from_memory(&png).unwrap().into_rgba8();
            assert_eq!(i.dimensions(), (28, 28));
            assert_eq!(i.get_pixel(1, 1)[3], 0);
        }
        assert!(umrechnen(b"<html>").is_err());
    }
}
