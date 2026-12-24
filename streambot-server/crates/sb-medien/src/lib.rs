//! Suche nach freien Sounds (Freesound, nur CC0) und GIFs (KLIPY) für das Soundboard.
//!
//! Die API-Schlüssel trägt jeder Streamer im Tab „Dienste“ ein. Heruntergeladen
//! werden nur Adressen, die eine Suche vorher geliefert hat (kein Abruf beliebiger Adressen
//! aus dem Heimnetz heraus). Bilder aus EVE Online stehen in [`eve`], Spiel und Erfolge aus Steam in [`steam`].

mod eve;
mod eve_konto;
mod steam;

use anyhow::{Result, anyhow, bail};
use parking_lot::Mutex;
use sb_core::CoreRef;
use sb_core::util::value_to_text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

const SETTINGS_KEY: &str = "medien.zugaenge";
const MAX_DOWNLOAD: usize = 25 * 1024 * 1024;
const MERKEN: usize = 2000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Zugaenge {
    #[serde(default)]
    pub freesound: String,
    #[serde(default)]
    pub klipy: String,
}

pub struct Medien {
    core: CoreRef,
    /// Adressen aus Suchergebnissen, die heruntergeladen werden dürfen
    erlaubt: Mutex<VecDeque<String>>,
}

fn p(v: &Value, k: &str) -> String {
    v.get(k).map(value_to_text).unwrap_or_default()
}

fn freesound_base() -> String {
    std::env::var("FREESOUND_API_URL").unwrap_or_else(|_| "https://freesound.org/apiv2".into())
}
fn klipy_base() -> String {
    std::env::var("KLIPY_API_URL").unwrap_or_else(|_| "https://api.klipy.com/api/v1".into())
}

/// Erstes vorhandenes `file.<größe>.<format>.url` aus einem KLIPY-Eintrag.
fn klipy_url<'a>(item: &'a Value, groessen: &[&str], formate: &[&str]) -> Option<&'a Value> {
    let file = if item["file"].is_object() {
        &item["file"]
    } else {
        &item["files"]
    };
    for g in groessen {
        for f in formate {
            let x = &file[*g][*f];
            if x["url"].as_str().is_some_and(|u| !u.is_empty()) {
                return Some(x);
            }
        }
    }
    None
}

/// Regeln wie im Browser: `frame-ancestors` hat Vorrang vor `X-Frame-Options`.
/// Unser Rahmen liegt auf einer http-Adresse im Heimnetz, erlaubt ist er also nur bei `*` oder `http:`.
fn rahmen_erlaubt(xfo: &[String], csp: &[String]) -> bool {
    let regeln: Vec<&str> = csp
        .iter()
        .flat_map(|c| c.split([';', ',']))
        .filter_map(|d| d.trim().strip_prefix("frame-ancestors"))
        .collect();
    if !regeln.is_empty() {
        return regeln
            .iter()
            .all(|r| r.split_whitespace().any(|q| q == "*" || q == "http:"));
    }
    !xfo.iter()
        .any(|x| x.contains("deny") || x.contains("sameorigin"))
}

impl Medien {
    pub fn zugaenge(&self) -> Zugaenge {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    fn publish_status(&self) {
        let z = self.zugaenge();
        self.core.set_status(
            "medien",
            json!({ "freesound": !z.freesound.is_empty(), "klipy": !z.klipy.is_empty() }),
        );
    }

    fn merke(&self, url: &str) {
        let mut e = self.erlaubt.lock();
        if !e.iter().any(|x| x == url) {
            e.push_back(url.to_string());
            while e.len() > MERKEN {
                e.pop_front();
            }
        }
    }

    async fn get_json(&self, url: &str, query: &[(&str, String)]) -> Result<Value> {
        let r = self.core.http.get(url).query(query).send().await?;
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        if !status.is_success() {
            let msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v["detail"]
                        .as_str()
                        .or(v["message"].as_str())
                        .or(v["error"].as_str())
                        .map(String::from)
                })
                .unwrap_or_else(|| text.chars().take(200).collect());
            if status.as_u16() == 401 || status.as_u16() == 403 {
                bail!("Schlüssel abgelehnt ({status}): {msg}");
            }
            bail!("{status}: {msg}");
        }
        Ok(serde_json::from_str(&text)?)
    }

    /// Darf die Seite in einem fremden Rahmen laufen? Liest nur die Antwort-Kopfzeilen.
    /// Nur https, damit niemand darüber Geräte im Heimnetz abklopft.
    pub async fn einbettbar(&self, url: &str) -> Result<Value> {
        if !url.starts_with("https://") {
            return Ok(json!({ "einbettbar": null }));
        }
        self.core.url_erlaubt(url)?;
        let anfrage = self.core.http.get(url).timeout(Duration::from_secs(10));
        let r = match anfrage.send().await {
            Ok(r) => r,
            Err(_) => {
                return Ok(json!({ "einbettbar": null,
                    "hinweis": "Der Link ist vom Server aus nicht erreichbar, bitte noch einmal prüfen." }));
            }
        };
        let kopf = |k: &str| {
            r.headers()
                .get_all(k)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
        };
        let ja = rahmen_erlaubt(&kopf("x-frame-options"), &kopf("content-security-policy"));
        let mut v = json!({ "einbettbar": ja });
        if !r.status().is_success() {
            v["hinweis"] = json!(format!(
                "Der Dienst antwortet auf den Link mit „{}“, bitte noch einmal prüfen.",
                r.status()
            ));
        }
        Ok(v)
    }

    /// Freesound-Suche, nur Sounds mit CC0-Lizenz (frei ohne Namensnennung).
    pub async fn sounds(&self, q: &str, page: i64) -> Result<Value> {
        let key = self.zugaenge().freesound;
        if key.is_empty() {
            bail!("Kein Freesound-Schlüssel. In der Übersicht unter „Zugänge“ eintragen.");
        }
        let r = self
            .get_json(
                &format!("{}/search/text/", freesound_base()),
                &[
                    ("query", q.to_string()),
                    ("filter", "license:\"Creative Commons 0\"".into()),
                    (
                        "fields",
                        "id,name,duration,username,previews,url,license".into(),
                    ),
                    ("page_size", "20".into()),
                    ("page", page.max(1).to_string()),
                    ("token", key),
                ],
            )
            .await?;
        let mut out = Vec::new();
        for s in r["results"].as_array().into_iter().flatten() {
            let preview = s["previews"]["preview-hq-mp3"]
                .as_str()
                .or(s["previews"]["preview-lq-mp3"].as_str())
                .unwrap_or_default();
            if preview.is_empty() {
                continue;
            }
            self.merke(preview);
            out.push(json!({
                "id": s["id"], "name": s["name"], "dauer": s["duration"], "von": s["username"],
                "url": preview, "seite": s["url"], "lizenz": "CC0",
            }));
        }
        Ok(json!({ "treffer": out, "anzahl": r["count"], "weiter": !r["next"].is_null() }))
    }

    /// KLIPY-GIF-Suche.
    pub async fn gifs(&self, q: &str, page: i64) -> Result<Value> {
        let key = self.zugaenge().klipy;
        if key.is_empty() {
            bail!("Kein KLIPY-Schlüssel. In der Übersicht unter „Zugänge“ eintragen.");
        }
        let pfad = if q.trim().is_empty() {
            "trending"
        } else {
            "search"
        };
        let r = self
            .get_json(
                &format!("{}/{}/gifs/{pfad}", klipy_base(), key),
                &[
                    ("q", q.to_string()),
                    ("customer_id", "streambot".into()),
                    ("per_page", "24".into()),
                    ("page", page.max(1).to_string()),
                    ("rating", "pg-13".into()),
                    ("locale", "de_DE".into()),
                ],
            )
            .await?;
        let d = if r["data"]["data"].is_array() {
            &r["data"]
        } else {
            &r
        };
        let mut out = Vec::new();
        for g in d["data"].as_array().into_iter().flatten() {
            let vorschau = klipy_url(g, &["sm", "xs", "md"], &["webp", "gif"]);
            let gif = klipy_url(g, &["md", "hd", "sm"], &["gif"]);
            let (Some(vorschau), Some(gif)) = (vorschau, gif) else {
                continue;
            };
            let gif_url = gif["url"].as_str().unwrap_or_default();
            self.merke(gif_url);
            out.push(json!({
                "id": g["id"], "titel": g["title"], "vorschau": vorschau["url"], "url": gif_url,
                "breite": gif["width"], "hoehe": gif["height"],
            }));
        }
        Ok(json!({ "treffer": out, "weiter": d["has_next"].as_bool().unwrap_or(false) }))
    }

    /// Eine Adresse aus einem Suchergebnis in den Dateiordner laden.
    pub async fn laden(&self, url: &str, ziel: &str) -> Result<Value> {
        if !self.erlaubt.lock().iter().any(|x| x == url) {
            bail!("Diese Adresse stammt nicht aus einer Suche");
        }
        if ziel.trim().is_empty() || ziel.ends_with('/') {
            bail!("Zieldatei fehlt");
        }
        let r = self.core.http.get(url).send().await?;
        if !r.status().is_success() {
            bail!("Download fehlgeschlagen: {}", r.status());
        }
        if r.content_length()
            .is_some_and(|n| n as usize > MAX_DOWNLOAD)
        {
            bail!("Datei zu groß (max. 25 MB)");
        }
        let bytes = r.bytes().await?;
        if bytes.len() > MAX_DOWNLOAD {
            bail!("Datei zu groß (max. 25 MB)");
        }
        self.core.write_bytes(ziel, &bytes, false).await?;
        Ok(json!({ "path": ziel, "size": bytes.len() }))
    }
}

pub fn start(core: &CoreRef) -> Arc<Medien> {
    let m = Arc::new(Medien {
        core: core.clone(),
        erlaubt: Mutex::new(VecDeque::new()),
    });
    m.publish_status();
    eve::start(core);
    eve_konto::start(core);
    steam::start(core);

    let me = m.clone();
    core.register_op(
        "medien.zugaenge",
        "Welche Such-Zugänge eingetragen sind. Ergebnis: {freesound: bool, klipy: bool}",
        move |_, _| {
            let me = me.clone();
            async move {
                let z = me.zugaenge();
                Ok(json!({ "freesound": !z.freesound.is_empty(), "klipy": !z.klipy.is_empty() }))
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "medien.setZugang",
        "API-Schlüssel speichern und prüfen. {dienst: freesound|klipy, schluessel (leer = entfernen)}",
        move |_, v| {
            let me = me.clone();
            async move {
                let dienst = p(&v, "dienst");
                let key = p(&v, "schluessel").trim().to_string();
                let mut z = me.zugaenge();
                let alt = z.clone();
                match dienst.as_str() {
                    "freesound" => z.freesound = key.clone(),
                    "klipy" => z.klipy = key.clone(),
                    _ => bail!("Unbekannter Dienst {dienst}"),
                }
                me.core.store.set_setting(SETTINGS_KEY, &z)?;
                if !key.is_empty() {
                    // gleich ausprobieren, damit Tippfehler sofort auffallen
                    let probe = if dienst == "freesound" {
                        me.sounds("test", 1).await
                    } else {
                        me.gifs("hello", 1).await
                    };
                    if let Err(e) = probe {
                        me.core.store.set_setting(SETTINGS_KEY, &alt)?;
                        me.publish_status();
                        return Err(anyhow!("Schlüssel funktioniert nicht: {e}"));
                    }
                }
                me.publish_status();
                Ok(Value::Null)
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "medien.sounds",
        "Freie Sounds suchen (Freesound, nur CC0). {q, page?}",
        move |_, v| {
            let me = me.clone();
            async move {
                let page = v["page"].as_i64().unwrap_or(1);
                me.sounds(&p(&v, "q"), page).await
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "medien.gifs",
        "GIFs suchen (KLIPY). {q (leer = Trends), page?}",
        move |_, v| {
            let me = me.clone();
            async move {
                let page = v["page"].as_i64().unwrap_or(1);
                me.gifs(&p(&v, "q"), page).await
            }
        },
    );
    let me = m.clone();
    core.register_op(
        "medien.laden",
        "Treffer einer Suche in den Dateiordner laden. {url, path}",
        move |_, v| {
            let me = me.clone();
            async move { me.laden(&p(&v, "url"), &p(&v, "path")).await }
        },
    );
    let me = m.clone();
    core.register_op(
        "dienste.pruefen",
        "Prüfen, ob sich ein fremdes Overlay einbetten lässt. {url}. Ergebnis: {einbettbar: bool oder null, hinweis?}",
        move |_, v| {
            let me = me.clone();
            async move { me.einbettbar(p(&v, "url").trim()).await }
        },
    );
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rahmen() {
        let s = |x: &str| vec![x.to_string()];
        assert!(rahmen_erlaubt(&[], &[]));
        assert!(!rahmen_erlaubt(&s("sameorigin"), &[]));
        assert!(!rahmen_erlaubt(
            &[],
            &s("default-src *; frame-ancestors 'self' https://a.de")
        ));
        assert!(rahmen_erlaubt(&s("deny"), &s("frame-ancestors *")));
        assert!(rahmen_erlaubt(&[], &s("default-src 'self'")));
    }

    #[test]
    fn klipy_url_waehlt_groesse() {
        let g = json!({ "file": { "hd": { "gif": { "url": "hd.gif" } }, "sm": { "webp": { "url": "sm.webp" }, "gif": { "url": "sm.gif" } } } });
        assert_eq!(
            klipy_url(&g, &["md", "hd"], &["gif"]).unwrap()["url"],
            "hd.gif"
        );
        assert_eq!(
            klipy_url(&g, &["sm"], &["webp", "gif"]).unwrap()["url"],
            "sm.webp"
        );
        assert!(klipy_url(&g, &["xs"], &["gif"]).is_none());
    }
}
