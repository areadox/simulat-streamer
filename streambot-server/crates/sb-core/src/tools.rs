//! Liste der eigenen Streamer-Tools mit Downloads (neueste GitHub-Releases).
//!
//! Die Liste steht in `streambot-server/tools.json` und wird ins Programm eingebaut.
//! Die Releases holt der Server bei GitHub (ohne Anmeldung, 60 Abfragen pro Stunde) und merkt
//! sie sich eine Stunde lang für alle Benutzer.
//!
//! Programme und Plugins mit `id` melden ihre Version (`ToolAnmelden`, OBS-Plugin, Op
//! `tools.melden`). Der Server merkt sie sich je Benutzer und weist auf neuere Releases hin.

use crate::Core;
use anyhow::{Result, bail};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const LISTE: &str = include_str!("../../../tools.json");
const MERKEN: Duration = Duration::from_secs(3600);

/// Einstellung: zuletzt gemeldete Version je Tool
const VERSIONEN: &str = "toolVersionen";

/// Auch Vorabversionen anbieten? Gilt für den ganzen Server, die Einstellung liegt bei den Updates
/// (`sb-api/src/autoupdate.rs`).
static VORAB: AtomicBool = AtomicBool::new(false);

pub fn vorab() -> bool {
    VORAB.load(Ordering::Relaxed)
}

pub fn setze_vorab(an: bool) {
    VORAB.store(an, Ordering::Relaxed);
}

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
/// Bei festem Tag liegen die Vorabversionen unter `<tag>-vorab`. Ohne `vorab` zählen Vorabversionen
/// nur, wenn es sonst nichts gibt.
pub fn passendes(l: &[Value], tag: &str, vorab: bool) -> Option<Value> {
    let suche = |ok: &dyn Fn(&str, &Value) -> bool| {
        l.iter()
            .filter(|r| r["draft"] != true)
            .find(|r| ok(r["tag_name"].as_str().unwrap_or(""), r))
    };
    let passt = |t: &str| tag.is_empty() || (tag.ends_with('-') && t.starts_with(tag)) || t == tag;
    let stabil = suche(&|t, r| passt(t) && r["prerelease"] != true);
    let neuestes = suche(&|t, _| passt(t));
    let eigene_vorab = suche(&|t, _| t.strip_suffix("-vorab") == Some(tag));
    let r = if vorab {
        match (eigene_vorab, neuestes) {
            // nach einer stabilen Ausgabe sind beide gleich
            (Some(v), Some(s)) if !matches!((release_version(v), release_version(s)), (Some(v), Some(s)) if ist_neuer(v, s)) => {
                Some(s)
            }
            (v, s) => v.or(s),
        }
    } else {
        stabil.or(neuestes)
    };
    r.cloned()
}

/// Letzte Versionsnummer in einem Text: „Chat-Collection-0.0.13“ → „0.0.13“
fn versionsnummer(text: &str) -> Option<&str> {
    text.split(|c: char| !c.is_ascii_digit() && c != '.')
        .map(|t| t.trim_matches('.'))
        .rfind(|t| t.contains('.'))
}

/// Zum Vergleichen; Nullen am Ende zählen nicht (Stream Deck verlangt vier Stellen).
fn zahlen(version: &str) -> Option<Vec<u64>> {
    let mut l = versionsnummer(version)?
        .split('.')
        .map(|t| t.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    while l.last() == Some(&0) {
        l.pop();
    }
    Some(l)
}

fn ist_neuer(neu: &str, alt: &str) -> bool {
    matches!((zahlen(neu), zahlen(alt)), (Some(n), Some(a)) if n > a)
}

/// Version eines Releases. Die Plugins haben einen festen Tag, dort steht sie im Titel.
fn release_version(r: &Value) -> Option<&str> {
    ["tag_name", "name"]
        .into_iter()
        .find_map(|k| versionsnummer(r[k].as_str()?))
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
        "version": release_version(r),
        "titel": r["name"],
        "datum": r["published_at"],
        "seite": r["html_url"],
        "vorabversion": r["prerelease"],
        "assets": assets,
    })
}

impl Core {
    /// Merkt sich, welche Version eines Tools dieser Benutzer hat.
    pub fn merke_tool_version(&self, id: &str, version: &str) {
        if version.len() > 30 || zahlen(version).is_none() || !LISTE.contains(&format!("\"{id}\""))
        {
            return;
        }
        let mut m: BTreeMap<String, String> = self.store.setting(VERSIONEN).unwrap_or_default();
        if m.get(id).is_some_and(|v| v == version) {
            return;
        }
        m.insert(id.into(), version.into());
        let _ = self.store.set_setting(VERSIONEN, &m);
    }

    /// Tools mit ihrem neuesten Release. `neu`: nicht aus dem Zwischenspeicher.
    /// `nur_gemeldete`: nur Tools, deren installierte Version bekannt ist.
    pub async fn tools_liste(&self, neu: bool, nur_gemeldete: bool) -> Result<Value> {
        let versionen: BTreeMap<String, String> = self.store.setting(VERSIONEN).unwrap_or_default();
        let liste: Vec<Value> = serde_json::from_str(LISTE)?;
        if liste.is_empty() {
            bail!("Keine Tools eingetragen");
        }
        let mut out = Vec::new();
        for t in liste {
            let installiert = t["id"].as_str().and_then(|id| versionen.get(id));
            if nur_gemeldete && installiert.is_none() {
                continue;
            }
            let repo = t["repo"].as_str().unwrap_or("").to_string();
            let tag = t["tag"].as_str().unwrap_or("");
            let mut e = t.clone();
            e["github"] = json!(format!("https://github.com/{repo}"));
            e["installiert"] = json!(installiert);
            match releases(self, &repo, neu).await {
                Ok(l) => match passendes(&l, tag, vorab()) {
                    Some(r) => {
                        e["update"] = json!(
                            (vorab() || r["prerelease"] != true)
                                && matches!((release_version(&r), installiert),
                                    (Some(n), Some(a)) if ist_neuer(n, a))
                        );
                        e["release"] = anzeige(&r);
                    }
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
    fn versionen_vergleichen() {
        assert!(ist_neuer("0.0.13", "0.0.9"));
        assert!(ist_neuer("1.3.4", "1.3.3.0"));
        assert!(!ist_neuer("1.3.3", "1.3.3.0"));
        assert!(!ist_neuer("0.0.12", "0.0.13"));
        assert!(!ist_neuer("0.0.12", "unbekannt"));
        let v = |tag: &str, name: &str| {
            release_version(&json!({ "tag_name": tag, "name": name })).map(str::to_string)
        };
        assert_eq!(v("Chat-Collection-0.0.13", "").as_deref(), Some("0.0.13"));
        assert_eq!(v("v0.0.48", "Kanalwache").as_deref(), Some("0.0.48"));
        assert_eq!(
            v("obs-plugin", "Multistream (OBS-Plugin) 1.15.0").as_deref(),
            Some("1.15.0")
        );
        assert_eq!(v("obs-plugin", "Multistream (OBS-Plugin)"), None);
    }

    #[tokio::test]
    async fn weist_auf_updates_hin() {
        let core = Core::new(
            crate::Config::from_env(),
            crate::Store::in_memory().unwrap(),
        );
        let release = |tag: &str, vorab: bool| {
            Ok(vec![
                json!({ "tag_name": tag, "prerelease": vorab, "assets": [] }),
            ])
        };
        for (repo, r) in [
            ("areadox/giveaway_tool", release("v0.0.19", false)),
            ("areadox/jellyfin_overlay", release("v0.0.6", false)),
            ("areadox/ChatGameOverlay", release("v0.0.13", true)),
            ("areadox/Kanalwache", Err("GitHub: 500".to_string())),
        ] {
            cache().lock().insert(repo.into(), (Instant::now(), r));
        }
        assert_eq!(core.tools_liste(false, true).await.unwrap(), json!([]));
        core.merke_tool_version("giveaway_tool", "0.0.18");
        core.merke_tool_version("jellyfin_overlay", "0.0.6");
        core.merke_tool_version("chatgameoverlay", "0.0.12");
        core.merke_tool_version("kanalwache", "0.0.47");
        core.merke_tool_version("fremdes_tool", "1.0");
        let l = core.tools_liste(false, true).await.unwrap();
        let updates: Vec<_> = l
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (t["id"].as_str().unwrap(), t["update"] == true))
            .collect();
        assert_eq!(
            updates,
            [
                ("giveaway_tool", true),
                ("jellyfin_overlay", false),
                ("chatgameoverlay", false),
                ("kanalwache", false),
            ]
        );
        assert_eq!(l[0]["installiert"], "0.0.18");
        assert_eq!(l[0]["release"]["version"], "0.0.19");
    }

    #[test]
    fn release_auswahl() {
        let l = vec![
            json!({"tag_name": "streamdeck-plugin", "draft": false}),
            json!({"tag_name": "Chat-Collection-0.0.12", "draft": false}),
            json!({"tag_name": "obs-plugin", "draft": false}),
        ];
        assert_eq!(
            passendes(&l, "obs-plugin", false).unwrap()["tag_name"],
            "obs-plugin"
        );
        assert_eq!(
            passendes(&l, "Chat-Collection-", false).unwrap()["tag_name"],
            "Chat-Collection-0.0.12"
        );
        assert_eq!(
            passendes(&l, "", false).unwrap()["tag_name"],
            "streamdeck-plugin"
        );
        assert!(passendes(&l, "fehlt", false).is_none());
    }

    #[test]
    fn vorabversionen() {
        let r = |tag: &str, name: &str, vorab: bool| json!({"tag_name": tag, "name": name, "prerelease": vorab});
        let l = vec![
            r("obs-plugin-vorab", "OBS-Plugin 1.17.0", true),
            r("streamdeck-plugin-vorab", "Stream Deck 1.3.4", true),
            r("obs-plugin", "OBS-Plugin 1.16.0", false),
            r("streamdeck-plugin", "Stream Deck 1.3.4", false),
        ];
        let t = |tag: &str, vorab: bool| passendes(&l, tag, vorab).unwrap()["tag_name"].clone();
        assert_eq!(t("obs-plugin", false), "obs-plugin");
        assert_eq!(t("obs-plugin", true), "obs-plugin-vorab");
        // gleiche Version: lieber die stabile Seite
        assert_eq!(t("streamdeck-plugin", true), "streamdeck-plugin");
        let l = vec![r("v2", "", true), r("v1", "", false)];
        assert_eq!(passendes(&l, "", false).unwrap()["tag_name"], "v1");
        assert_eq!(passendes(&l, "", true).unwrap()["tag_name"], "v2");
        // nur Vorabversionen: trotzdem zeigen
        assert!(passendes(&l[..1], "", false).is_some());
    }
}
