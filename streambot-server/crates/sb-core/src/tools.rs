//! Liste der eigenen Streamer-Tools mit Downloads (neueste GitHub-Releases).
//!
//! Die Liste steht in `streambot-server/tools.json` und wird ins Programm eingebaut.
//! Die Releases holt der Server bei GitHub (ohne Anmeldung, 60 Abfragen pro Stunde) und merkt
//! sie sich eine Stunde lang für alle Benutzer.

use crate::Core;
use anyhow::{Result, bail};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const LISTE: &str = include_str!("../../../tools.json");
const MERKEN: Duration = Duration::from_secs(3600);

type Cache = Mutex<HashMap<String, (Instant, Result<Vec<Value>, String>)>>;
fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn api_basis() -> String {
    std::env::var("STREAMBOT_GITHUB_API").unwrap_or_else(|_| "https://api.github.com".into())
}

/// Releases eines Repos (gemerkt)
async fn releases(core: &Core, repo: &str, neu: bool) -> Result<Vec<Value>, String> {
    if !neu
        && let Some((t, r)) = cache().lock().get(repo)
        && t.elapsed() < MERKEN
    {
        return r.clone();
    }
    let r = async {
        let resp = core
            .http
            .get(format!("{}/repos/{repo}/releases?per_page=30", api_basis()))
            .header("User-Agent", "streambot-server")
            .header("Accept", "application/vnd.github+json")
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| format!("GitHub nicht erreichbar: {e}"))?;
        let status = resp.status();
        if status.as_u16() == 403 || status.as_u16() == 429 {
            return Err(
                "GitHub-Abfragelimit erreicht, in einer Stunde nochmal versuchen".to_string(),
            );
        }
        if !status.is_success() {
            return Err(format!("GitHub: {status}"));
        }
        resp.json::<Vec<Value>>()
            .await
            .map_err(|e| format!("GitHub-Antwort unlesbar: {e}"))
    }
    .await;
    cache()
        .lock()
        .insert(repo.to_string(), (Instant::now(), r.clone()));
    r
}

/// Neuestes passendes Release: `tag` leer = irgendeins, mit `-` am Ende = Anfang des Tags, sonst genau.
pub fn passendes(l: &[Value], tag: &str) -> Option<Value> {
    l.iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .find(|r| {
            let t = r["tag_name"].as_str().unwrap_or("");
            tag.is_empty() || (tag.ends_with('-') && t.starts_with(tag)) || t == tag
        })
        .cloned()
}

fn anzeige(r: &Value) -> Value {
    let mut assets: Vec<Value> = r["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            json!({
                "name": a["name"],
                "url": a["browser_download_url"],
                "groesse": a["size"],
                "downloads": a["download_count"],
            })
        })
        .collect();
    // Installer zuerst, dann ZIPs, Rest danach
    let rang = |a: &Value| {
        let n = a["name"].as_str().unwrap_or("").to_lowercase();
        if n.contains("setup") || n.ends_with(".msi") || n.ends_with(".streamdeckplugin") {
            0
        } else if n.ends_with(".exe") {
            1
        } else if n.ends_with(".zip") {
            2
        } else {
            3
        }
    };
    assets.sort_by_key(rang);
    json!({
        "tag": r["tag_name"],
        "titel": r["name"],
        "datum": r["published_at"],
        "seite": r["html_url"],
        "vorabversion": r["prerelease"],
        "assets": assets,
    })
}

impl Core {
    /// Tools mit ihrem neuesten Release. `neu`: nicht aus dem Zwischenspeicher.
    pub async fn tools_liste(&self, neu: bool) -> Result<Value> {
        let liste: Vec<Value> = serde_json::from_str(LISTE)?;
        if liste.is_empty() {
            bail!("Keine Tools eingetragen");
        }
        let mut out = Vec::new();
        for t in liste {
            let repo = t["repo"].as_str().unwrap_or("").to_string();
            let tag = t["tag"].as_str().unwrap_or("");
            let mut e = t.clone();
            e["github"] = json!(format!("https://github.com/{repo}"));
            match releases(self, &repo, neu).await {
                Ok(l) => match passendes(&l, tag) {
                    Some(r) => e["release"] = anzeige(&r),
                    None => e["fehler"] = json!("noch kein Download veröffentlicht"),
                },
                Err(f) => e["fehler"] = json!(f),
            }
            out.push(e);
        }
        Ok(json!(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_ist_gueltig() {
        let l: Vec<Value> = serde_json::from_str(LISTE).unwrap();
        assert!(
            l.iter()
                .all(|t| t["name"].is_string()
                    && t["repo"].as_str().is_some_and(|r| r.contains('/')))
        );
    }

    #[test]
    fn release_auswahl() {
        let l = vec![
            json!({"tag_name": "streamdeck-plugin", "draft": false}),
            json!({"tag_name": "Chat-Collection-0.0.12", "draft": false}),
            json!({"tag_name": "obs-plugin", "draft": false}),
        ];
        assert_eq!(
            passendes(&l, "obs-plugin").unwrap()["tag_name"],
            "obs-plugin"
        );
        assert_eq!(
            passendes(&l, "Chat-Collection-").unwrap()["tag_name"],
            "Chat-Collection-0.0.12"
        );
        assert_eq!(passendes(&l, "").unwrap()["tag_name"], "streamdeck-plugin");
        assert!(passendes(&l, "fehlt").is_none());
    }
}
