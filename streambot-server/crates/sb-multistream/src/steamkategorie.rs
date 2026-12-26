//! Spiel-Kategorie von selbst setzen, sobald in Steam ein anderes Spiel läuft.
//!
//! Auslöser sind `Steam.GameStarted` und `Steam.GameStopped` (sb-medien). In ausgewählten
//! OBS-Szenen gilt eine feste Kategorie („Just Chatting“), auch wenn nebenbei ein Spiel läuft.
//! Geändert wird nur die Kategorie, Titel und Tags bleiben. Anders als beim Setzen von Hand zählt nur ein genauer
//! Treffer: lieber die alte Kategorie behalten als eine falsche nehmen.

use crate::streaminfo::{StreamInfo, jetzt, p};
use anyhow::Result;
use sb_core::CoreRef;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

const KEY: &str = "steamKategorie";

/// Spiele, die bei Twitch anders heißen als bei Steam
const BEKANNT: &[(&str, &str)] = &[("Counter-Strike 2", "Counter-Strike")];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Paar {
    spiel: String,
    /// leer = bei diesem Spiel nichts ändern
    kategorie: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Einstellung {
    an: bool,
    /// In diesen OBS-Szenen gilt `szenen_kategorie`
    szenen: Vec<String>,
    szenen_kategorie: String,
    /// Kategorie, wenn das Spiel beendet ist (leer = nichts ändern)
    danach: String,
    zuordnung: Vec<Paar>,
    /// Die zuletzt von hier gesetzte Kategorie. Steht inzwischen etwas anderes da, hat sie
    /// jemand von Hand geändert, und das Spielende lässt sie in Ruhe.
    gesetzt: String,
}

impl Default for Einstellung {
    fn default() -> Self {
        Self {
            an: false,
            szenen: Vec::new(),
            szenen_kategorie: "Just Chatting".into(),
            danach: String::new(),
            zuordnung: Vec::new(),
            gesetzt: String::new(),
        }
    }
}

impl Einstellung {
    fn in_szene(&self, szene: &str) -> bool {
        !self.szenen_kategorie.is_empty() && self.szenen.iter().any(|s| s == szene)
    }
}

/// Was beim Betreten einer ausgewählten Szene galt
pub(crate) struct Szene {
    /// laufendes Steam-Spiel
    spiel: Option<String>,
    /// Kategorie, die beim Verlassen zurückkommt
    vorher: String,
}

/// Name ohne ™, ® und ©
fn sauber(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if "™®©".contains(c) { ' ' } else { c })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.replace(" :", ":")
}

/// Zum Vergleichen: nur Buchstaben und Ziffern, alles klein
fn schluessel(name: &str) -> String {
    sauber(name)
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Gleicher Name, egal wie er geschrieben ist
pub(crate) fn gleich(a: &str, b: &str) -> bool {
    let a = schluessel(a);
    !a.is_empty() && a == schluessel(b)
}

/// Eine Zeile je Spiel: „Name bei Steam = Kategorie“
fn zuordnung_lesen(text: &str) -> Vec<Paar> {
    text.lines()
        .filter_map(|z| {
            let (spiel, kategorie) = z.rsplit_once('=')?;
            let (spiel, kategorie) = (spiel.trim(), kategorie.trim());
            (!schluessel(spiel).is_empty()).then(|| Paar {
                spiel: spiel.into(),
                kategorie: kategorie.into(),
            })
        })
        .collect()
}

/// Namen, unter denen das Spiel gesucht wird, der beste zuerst. Leer = nichts ändern.
fn namen(e: &Einstellung, spiel: &str) -> Vec<String> {
    if let Some(z) = e.zuordnung.iter().find(|z| gleich(&z.spiel, spiel)) {
        return if z.kategorie.is_empty() {
            vec![]
        } else {
            vec![z.kategorie.clone()]
        };
    }
    let mut l: Vec<String> = BEKANNT
        .iter()
        .filter(|(s, _)| gleich(s, spiel))
        .map(|(_, k)| k.to_string())
        .collect();
    l.push(sauber(spiel));
    l
}

impl StreamInfo {
    fn steam_einstellung(&self) -> Einstellung {
        self.core.store.setting(KEY).unwrap_or_default()
    }

    /// Genaue Schreibweise der Kategorie bei Twitch
    async fn twitch_kategorie(&self, namen: &[String]) -> Result<Option<String>> {
        for name in namen {
            for (pfad, query) in [
                ("/games", json!({ "name": name })),
                ("/search/categories", json!({ "query": name, "first": 50 })),
            ] {
                let v = self
                    .core
                    .call_op(
                        "twitch.helix",
                        json!({ "method": "GET", "path": pfad, "query": query }),
                    )
                    .await?;
                let treffer = v["data"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x["name"].as_str())
                    .find(|n| gleich(n, name));
                if let Some(n) = treffer {
                    return Ok(Some(n.to_string()));
                }
            }
        }
        Ok(None)
    }

    /// Nur die Kategorie setzen, auf Twitch und den verbundenen, eingeschalteten Zielen
    async fn kategorie_setzen(&self, spiel: &str, namen: &[String]) -> Value {
        let fehlt = || format!("Kategorie „{spiel}“ nicht gefunden");
        let mut out = json!({});
        let mut kategorie = None;
        out["twitch"] = json!(match self.twitch_kategorie(namen).await {
            Ok(None) => fehlt(),
            Ok(Some(n)) => {
                let r = self
                    .core
                    .call_op("twitch.updateChannel", json!({ "game": n }))
                    .await;
                match r {
                    Ok(_) => {
                        kategorie = Some(n);
                        "ok".into()
                    }
                    Err(e) => e.to_string(),
                }
            }
            Err(e) => e.to_string(),
        });
        let (yt_ziel, kick_ziel) = (self.ist_ziel("youtube"), self.ist_ziel("kick"));
        if kick_ziel && self.kick_verbunden() {
            out["kick"] = json!(match self.kick_kategorie_setzen(namen).await {
                Ok(Some(n)) => {
                    kategorie.get_or_insert(n);
                    "ok".into()
                }
                Ok(None) => fehlt(),
                Err(e) => e.to_string(),
            });
        }
        if yt_ziel && self.yt_verbunden() {
            let name = kategorie.as_deref().or(namen.first().map(String::as_str));
            out["youtube"] = json!(
                match self.yt_kategorie_setzen(name.unwrap_or(spiel)).await {
                    Ok(t) => t,
                    Err(e) => e.to_string(),
                }
            );
        }
        if let Some(k) = &kategorie {
            // damit Formular und OBS-Dock dasselbe zeigen und es nicht zurücksetzen
            let _ = self.aendern(|d| {
                d.spiel = k.clone();
                // kein Ziel: nachholen, sobald dorthin gesendet wird
                d.youtube_offen_spiel |= !yt_ziel;
                d.kick_offen_spiel |= !kick_ziel;
            });
            let mut e = self.steam_einstellung();
            e.gesetzt = k.clone();
            let _ = self.core.store.set_setting(KEY, &e);
        }
        tracing::info!("Kategorie nach Steam-Spiel „{spiel}“: {out}");
        json!({ "spiel": spiel, "kategorie": kategorie, "zeit": jetzt(), "ergebnis": out })
    }

    async fn steam_spiel(&self, spiel: &str) {
        let namen = namen(&self.steam_einstellung(), spiel);
        if namen.is_empty() {
            return;
        }
        let r = self.kategorie_setzen(spiel, &namen).await;
        *self.steam_ergebnis.lock() = Some(r);
    }

    async fn laufendes_spiel(&self) -> Option<String> {
        let v = self.core.call_op("steam.stand", json!({})).await.ok()?;
        v["spiel"]["name"].as_str().map(String::from)
    }

    /// Eine Kategorie setzen, die nicht vom laufenden Spiel kommt
    async fn feste_kategorie(&self, name: &str) {
        let r = self
            .kategorie_setzen(name, std::slice::from_ref(&name.to_string()))
            .await;
        *self.steam_ergebnis.lock() = Some(r);
    }

    /// Aktuelle OBS-Szene; `None` ohne Verbindung zu OBS
    async fn obs_szene(&self) -> Option<String> {
        let v = self.core.call_op("obs.getCurrentScene", json!({})).await;
        v.ok()?.as_str().map(String::from)
    }

    async fn szene_wechsel(&self, szene: &str) {
        let e = self.steam_einstellung();
        let drin = self.szene.lock().is_some();
        if e.an && e.in_szene(szene) {
            if !drin {
                let spiel = self.laufendes_spiel().await;
                let mut vorher = self.daten().spiel;
                if vorher.is_empty() {
                    // noch nie von hier gesetzt
                    let v = self.core.call_op("twitch.getChannel", json!({})).await;
                    vorher = v.map(|v| p(&v, "game")).unwrap_or_default();
                } else if spiel.is_none() && vorher == e.gesetzt && !e.danach.is_empty() {
                    // Kategorie von einem Spiel, das gar nicht mehr läuft
                    vorher = e.danach.clone();
                }
                *self.szene.lock() = Some(Szene { spiel, vorher });
                self.feste_kategorie(&e.szenen_kategorie).await;
            }
            return;
        }
        let Some(davor) = self.szene.lock().take() else {
            return;
        };
        if !e.an {
            return;
        }
        // Inzwischen läuft ein anderes Spiel?
        let spiel = self.laufendes_spiel().await;
        if let Some(spiel) = &spiel
            && davor.spiel.as_ref() != Some(spiel)
            && !namen(&e, spiel).is_empty()
        {
            self.steam_spiel(spiel).await;
        } else if self.daten().spiel == e.gesetzt && !davor.vorher.is_empty() {
            self.feste_kategorie(&davor.vorher).await;
        }
    }

    async fn steam_ereignis(&self, art: &str, spiel: &str) {
        let e = self.steam_einstellung();
        if !e.an {
            return;
        }
        // In der Szene bleibt ihre Kategorie, das Spiel kommt beim Verlassen dran
        if self.szene.lock().is_some() {
            if self.obs_szene().await.is_some_and(|s| e.in_szene(&s)) {
                if art == "GameStopped"
                    && !e.danach.is_empty()
                    && let Some(s) = self.szene.lock().as_mut()
                {
                    s.vorher = e.danach;
                }
                return;
            }
            *self.szene.lock() = None; // OBS ist zu
        }
        match art {
            "GameStarted" => self.steam_spiel(spiel).await,
            // Beim Wechsel läuft schon das nächste Spiel
            "GameStopped"
                if !e.danach.is_empty()
                    && !e.gesetzt.is_empty()
                    && self.daten().spiel == e.gesetzt
                    && self.laufendes_spiel().await.is_none() =>
            {
                self.feste_kategorie(&e.danach).await;
            }
            _ => {}
        }
    }

    pub(crate) fn steam_json(&self) -> Value {
        let e = self.steam_einstellung();
        let zeilen: Vec<String> = e
            .zuordnung
            .iter()
            .map(|z| format!("{} = {}", z.spiel, z.kategorie))
            .collect();
        json!({
            "an": e.an,
            "szenen": e.szenen,
            "szenenKategorie": e.szenen_kategorie,
            "danach": e.danach,
            "zuordnung": zeilen.join("\n"),
            "letzte": self.steam_ergebnis.lock().clone(),
        })
    }
}

pub fn start(core: &CoreRef, info: &Arc<StreamInfo>) {
    let me = info.clone();
    let mut rx = core.bus.subscribe();
    core.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) if ev.source == "Steam" => {
                    let spiel = ev.args.get("game").and_then(|v| v.as_str()).unwrap_or("");
                    me.steam_ereignis(&ev.kind, spiel).await;
                }
                Ok(ev) if ev.source == "Obs" && ev.kind == "SceneChanged" => {
                    let szene = ev.args.get("sceneName").and_then(|v| v.as_str());
                    me.szene_wechsel(szene.unwrap_or("")).await;
                }
                Ok(ev) if ev.source == "Obs" && ev.kind == "Connected" => {
                    if let Some(s) = me.obs_szene().await {
                        me.szene_wechsel(&s).await;
                    }
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });

    let me = info.clone();
    core.register_op(
        "streaminfo.steam",
        "Kategorie automatisch nach dem Steam-Spiel setzen. {an, szenen (Liste der OBS-Szenen mit fester Kategorie), szenenKategorie, danach (Kategorie nach dem Spiel, leer = lassen), zuordnung (eine Zeile je Spiel: Steam-Name = Kategorie)}",
        move |_, v| {
            let me = me.clone();
            async move {
                let mut e = me.steam_einstellung();
                if let Some(an) = v["an"].as_bool() {
                    e.an = an;
                }
                if v["danach"].is_string() {
                    e.danach = p(&v, "danach");
                }
                if let Some(z) = v["zuordnung"].as_str() {
                    e.zuordnung = zuordnung_lesen(z);
                }
                if let Some(l) = v["szenen"].as_array() {
                    e.szenen = l.iter().filter_map(|s| s.as_str().map(String::from)).collect();
                }
                if v["szenenKategorie"].is_string() {
                    e.szenen_kategorie = p(&v, "szenenKategorie");
                }
                me.core.store.set_setting(KEY, &e)?;
                // Die neue Einstellung gilt sofort, für die Szene und ein laufendes Spiel
                let war_drin = me.szene.lock().is_some();
                if let Some(s) = me.obs_szene().await {
                    me.szene_wechsel(&s).await;
                }
                let drin = me.szene.lock().is_some();
                if e.an
                    && !drin
                    && !war_drin
                    && let Some(spiel) = me.laufendes_spiel().await
                {
                    me.steam_spiel(&spiel).await;
                }
                Ok(me.steam_json())
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use sb_core::{Config, Core, Event, Store, args};
    use std::time::Duration;

    #[test]
    fn namen_vergleichen() {
        assert!(gleich("ELDEN RING™", "Elden Ring"));
        assert!(gleich("Baldur’s Gate 3", "Baldur's Gate 3"));
        assert!(!gleich("Portal", "Portal 2"));
        assert!(!gleich("™", "®"));
        assert_eq!(
            sauber("Tom Clancy's Rainbow Six® Siege"),
            "Tom Clancy's Rainbow Six Siege"
        );
    }

    #[test]
    fn eigene_zuordnung_geht_vor() {
        let e = Einstellung {
            zuordnung: zuordnung_lesen(
                "Wallpaper Engine =\nCounter-Strike 2 = CS\nkaputt\n= nichts\n",
            ),
            ..Default::default()
        };
        assert_eq!(e.zuordnung.len(), 2);
        assert!(namen(&e, "Wallpaper Engine").is_empty());
        assert_eq!(namen(&e, "Counter-Strike 2"), ["CS"]);
        assert_eq!(
            namen(&Einstellung::default(), "Counter-Strike 2"),
            ["Counter-Strike", "Counter-Strike 2"]
        );
    }

    /// Twitch und Steam als Nachbau: gibt die gesetzten Kategorien und das laufende Spiel zurück
    #[allow(clippy::type_complexity)]
    fn nachbau() -> (CoreRef, Arc<Mutex<Vec<Value>>>, Arc<Mutex<Option<String>>>) {
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        core.register_op("twitch.helix", "", |_, v| async move {
            let q = &v["query"];
            let alle = ["Portal", "Portal 2", "ELDEN RING", "Just Chatting"];
            let l: Vec<Value> = alle
                .iter()
                .filter(|n| match v["path"].as_str() {
                    Some("/games") => q["name"] == json!(n),
                    _ => n
                        .to_lowercase()
                        .contains(&q["query"].as_str().unwrap().to_lowercase()),
                })
                .map(|n| json!({ "name": n }))
                .collect();
            Ok(json!({ "data": l }))
        });
        let gesetzt = Arc::new(Mutex::new(Vec::new()));
        let g = gesetzt.clone();
        core.register_op("twitch.updateChannel", "", move |_, v| {
            g.lock().push(v);
            async { Ok(Value::Null) }
        });
        let laeuft = Arc::new(Mutex::new(None::<String>));
        let l = laeuft.clone();
        core.register_op("steam.stand", "", move |_, _| {
            let n = l.lock().clone();
            async move { Ok(json!({ "spiel": n.map(|n| json!({ "name": n })) })) }
        });
        (core, gesetzt, laeuft)
    }

    #[tokio::test]
    async fn szene_mit_fester_kategorie() {
        let (core, gesetzt, laeuft) = nachbau();
        let info = crate::streaminfo::start(&core);
        let szene = Arc::new(Mutex::new("Spiel".to_string()));
        let s = szene.clone();
        core.register_op("obs.getCurrentScene", "", move |_, _| {
            let n = s.lock().clone();
            async move { Ok(json!(n)) }
        });
        let spiel = async |art: &str, name: &str| {
            *laeuft.lock() = (art == "GameStarted").then(|| name.to_string());
            core.bus
                .publish(Event::new("Steam", art, args! { "game" => name }));
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let wechsel = async |name: &str| {
            *szene.lock() = name.to_string();
            core.bus.publish(Event::new(
                "Obs",
                "SceneChanged",
                args! { "sceneName" => name },
            ));
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let holen = || {
            let l = std::mem::take(&mut *gesetzt.lock());
            l.iter().map(|v| p(v, "game")).collect::<Vec<_>>()
        };
        core.call_op(
            "streaminfo.steam",
            json!({ "an": true, "szenen": ["Reden", "Pause"] }),
        )
        .await
        .unwrap();
        spiel("GameStarted", "Portal").await;
        assert_eq!(holen(), ["Portal"]);

        // hinein, zwischen zwei ausgewählten Szenen, hinaus
        wechsel("Reden").await;
        wechsel("Pause").await;
        assert_eq!(holen(), ["Just Chatting"]);
        wechsel("Spiel").await;
        assert_eq!(holen(), ["Portal"]);

        // neues Spiel in der Szene: gilt erst beim Verlassen
        wechsel("Reden").await;
        spiel("GameStarted", "Portal 2").await;
        assert_eq!(holen(), ["Just Chatting"]);
        wechsel("Spiel").await;
        assert_eq!(holen(), ["Portal 2"]);

        // von Hand gesetzte Kategorie kommt zurück
        info.aendern(|d| d.spiel = "ELDEN RING".into()).unwrap();
        wechsel("Reden").await;
        wechsel("Spiel").await;
        assert_eq!(holen(), ["Just Chatting", "ELDEN RING"]);

        // in der Szene von Hand geändert: bleibt
        wechsel("Reden").await;
        info.aendern(|d| d.spiel = "ELDEN RING".into()).unwrap();
        holen();
        wechsel("Spiel").await;
        assert!(holen().is_empty());

        // Einschalten, während die Szene schon läuft
        wechsel("Startet gleich").await;
        core.call_op("streaminfo.steam", json!({ "szenen": ["Startet gleich"] }))
            .await
            .unwrap();
        assert_eq!(holen(), ["Just Chatting"]);
    }

    #[tokio::test]
    async fn folgt_dem_spiel() {
        let (core, gesetzt, laeuft) = nachbau();
        let info = crate::streaminfo::start(&core);
        info.aendern(|d| {
            d.titel = "Titel".into();
            d.tags = vec!["Deutsch".into()];
        })
        .unwrap();
        let melden = async |art: &str, spiel: &str| {
            core.bus
                .publish(Event::new("Steam", art, args! { "game" => spiel }));
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let holen = || std::mem::take(&mut *gesetzt.lock());

        // ausgeschaltet
        melden("GameStarted", "Portal 2").await;
        assert!(holen().is_empty());

        // Einschalten bei laufendem Spiel; andere Schreibweise; nur die Kategorie
        *laeuft.lock() = Some("Elden Ring™".into());
        core.call_op(
            "streaminfo.steam",
            json!({ "an": true, "danach": "Just Chatting" }),
        )
        .await
        .unwrap();
        assert_eq!(holen(), [json!({ "game": "ELDEN RING" })]);
        assert_eq!(info.daten().spiel, "ELDEN RING");
        assert_eq!(info.daten().titel, "Titel");
        assert_eq!(info.daten().tags, ["Deutsch"]);

        // Spielwechsel: kein Zwischenschritt über „Just Chatting“
        *laeuft.lock() = Some("Portal".into());
        melden("GameStopped", "Elden Ring™").await;
        melden("GameStarted", "Portal").await;
        assert_eq!(holen(), [json!({ "game": "Portal" })]);

        // unbekannt: nichts raten
        melden("GameStarted", "Port").await;
        assert!(holen().is_empty());
        assert_eq!(info.daten().spiel, "Portal");

        // Spielende
        *laeuft.lock() = None;
        melden("GameStopped", "Portal").await;
        assert_eq!(holen(), [json!({ "game": "Just Chatting" })]);

        // von Hand geändert: Spielende lässt es stehen
        melden("GameStarted", "Portal 2").await;
        info.aendern(|d| d.spiel = "Music".into()).unwrap();
        holen();
        melden("GameStopped", "Portal 2").await;
        assert!(holen().is_empty());
    }
}
