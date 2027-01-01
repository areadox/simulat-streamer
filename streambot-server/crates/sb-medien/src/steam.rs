//! Steam: welches Spiel läuft, wie lange schon gespielt wurde und welche Erfolge dazukommen.
//!
//! Jeder Streamer trägt seinen eigenen Web-API-Schlüssel und sein Profil ein. Steam meldet sich
//! nicht von selbst, darum fragt der Server regelmäßig nach. Aus den Unterschieden entstehen die
//! Ereignisse `Steam.GameStarted`, `Steam.GameStopped` und `Steam.Achievement`.
//!
//! Der Schlüssel steht in den Adressen der Anfragen, Fehlertexte von `reqwest` dürfen deshalb
//! weder in die Oberfläche noch ins Log.

use crate::p;
use crate::spiele::gleich;
use anyhow::{Result, anyhow, bail};
use parking_lot::Mutex;
use sb_core::{Args, CoreRef, Event, args};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

const SETTINGS_KEY: &str = "steam";
/// Steam erlaubt 100.000 Anfragen am Tag, das hier sind höchstens etwa 9.000
const ABSTAND: Duration = Duration::from_secs(20);
const SPIELZEIT_ABSTAND: Duration = Duration::from_secs(600);

const NICHT_ERREICHBAR: &str = "Steam ist gerade nicht erreichbar";
const NICHT_OEFFENTLICH: &str =
    "Die Spieldetails sind nicht öffentlich, darum fehlen Erfolge und Spielzeit";

fn api_base() -> String {
    std::env::var("STEAM_API_URL").unwrap_or_else(|_| "https://api.steampowered.com".into())
}
fn laden_base() -> String {
    std::env::var("STEAM_LADEN_URL").unwrap_or_else(|_| "https://store.steampowered.com".into())
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Zugang {
    schluessel: String,
    id: String,
    name: String,
    /// Namen der Erfolge auf Englisch statt Deutsch
    englisch: bool,
}

#[derive(Clone, Default)]
struct Erfolg {
    name: String,
    text: String,
    bild: String,
    /// so viel Prozent aller Spieler haben ihn
    prozent: Option<f64>,
}

#[derive(Clone)]
struct Spiel {
    /// leer bei Spielen, die nicht von Steam kommen
    appid: Option<u32>,
    name: String,
    bild: String,
    minuten: Option<i64>,
    minuten_zeit: Option<Instant>,
    /// Kennungen der erreichten Erfolge; `None` = noch nicht gelesen
    erreicht: Option<HashSet<String>>,
    alle: usize,
    ohne_erfolge: bool,
    /// selbst eingetragen und am offenen Fenster erkannt (spiele.rs)
    eigen: bool,
}

#[derive(Default)]
struct Stand {
    spiel: Option<Spiel>,
    /// einmal ohne Spiel gemeldet; erst beim zweiten Mal gilt es als beendet
    pause: bool,
    fehler: Option<&'static str>,
    /// Seit Serverstart oder Anmeldung schon einmal nachgesehen. Vorher ist ein laufendes Spiel
    /// nicht neu, sondern nur neu für den Server.
    bekannt: bool,
}

pub struct Steam {
    core: CoreRef,
    stand: Mutex<Stand>,
    /// Beschreibungen der Erfolge je Spiel
    erfolge: Mutex<HashMap<u32, Arc<HashMap<String, Erfolg>>>>,
    wecken: Notify,
    /// offenes Spiel, das der Streamer selbst eingetragen hat (spiele.rs)
    eigenes: Mutex<Option<String>>,
    /// nur eine Abfrage gleichzeitig
    laeuft: tokio::sync::Mutex<()>,
}

/// Steam-ID oder Kurzname aus dem, was jemand einfügt (Profil-Adresse, ID oder Name)
fn profil_lesen(s: &str) -> Option<(bool, String)> {
    let s = s.trim().trim_end_matches('/');
    let ist_id =
        |x: &str| x.len() == 17 && x.starts_with("7656") && x.bytes().all(|b| b.is_ascii_digit());
    let teil = |nach: &str| {
        let (_, rest) = s.split_once(nach)?;
        Some(rest.split(['/', '?', '#']).next()?.to_string())
    };
    if let Some(id) = teil("/profiles/") {
        return ist_id(&id).then_some((true, id));
    }
    let name = teil("/id/").unwrap_or_else(|| s.to_string());
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
    {
        return None;
    }
    Some((ist_id(&name), name))
}

/// Erreichte Erfolge mit Zeitpunkt und Anzahl aller Erfolge
fn erfolge_lesen(v: &Value) -> Option<(Vec<(i64, String)>, usize)> {
    let l = v["playerstats"]["achievements"].as_array()?;
    let da = l
        .iter()
        .filter(|a| a["achieved"].as_i64() == Some(1))
        .filter_map(|a| {
            Some((
                a["unlocktime"].as_i64().unwrap_or(0),
                a["apiname"].as_str()?.to_string(),
            ))
        })
        .collect();
    Some((da, l.len()))
}

/// Zahl, auch wenn sie als Text kommt
fn kommazahl(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}

/// Das laufende Spiel und ob es am offenen Fenster erkannt wurde. Das Fenster hat Vorrang vor Steam.
/// Meinen beide dasselbe Spiel, zählt Steam, denn von dort kommen Spielzeit und Erfolge.
fn waehlen(steam: String, eigenes: Option<String>) -> (String, bool) {
    match eigenes {
        Some(e) if !gleich(&e, &steam) => (e, true),
        _ => (steam, false),
    }
}

impl Steam {
    fn zugang(&self) -> Zugang {
        self.core.store.setting(SETTINGS_KEY).unwrap_or_default()
    }

    /// Anfrage an die Web-API. Fehler ist der HTTP-Status, 0 = keine Antwort.
    async fn api(&self, pfad: &str, query: &[(&str, &str)]) -> Result<Value, u16> {
        let r = self
            .core
            .http
            .get(format!("{}/{pfad}", api_base()))
            .query(query)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|_| 0u16)?;
        if !r.status().is_success() {
            return Err(r.status().as_u16());
        }
        r.json().await.map_err(|_| 0)
    }

    async fn profil(&self, schluessel: &str, id: &str) -> Result<Value, u16> {
        let v = self
            .api(
                "ISteamUser/GetPlayerSummaries/v2/",
                &[("key", schluessel), ("steamids", id)],
            )
            .await?;
        Ok(v["response"]["players"][0].clone())
    }

    async fn verbinden(&self, schluessel: String, profil: &str, englisch: bool) -> Result<Value> {
        let alt = self.zugang();
        let schluessel = if schluessel.is_empty() {
            alt.schluessel
        } else {
            schluessel
        };
        if schluessel.is_empty() {
            bail!("Bitte den Steam-Schlüssel eintragen");
        }
        let (ist_id, name) = profil_lesen(profil)
            .ok_or_else(|| anyhow!("Das ist keine Adresse eines Steam-Profils"))?;
        let fehler = |s: u16| match s {
            401 | 403 => anyhow!("Steam lehnt den Schlüssel ab"),
            _ => anyhow!(NICHT_ERREICHBAR),
        };
        let id = if ist_id {
            name
        } else {
            let v = self
                .api(
                    "ISteamUser/ResolveVanityURL/v1/",
                    &[("key", &schluessel), ("vanityurl", &name)],
                )
                .await
                .map_err(fehler)?;
            p(&v["response"], "steamid")
        };
        let v = if id.is_empty() {
            Value::Null
        } else {
            self.profil(&schluessel, &id).await.map_err(fehler)?
        };
        if v.is_null() {
            bail!("Dieses Steam-Profil gibt es nicht");
        }
        let name = p(&v, "personaname");
        self.core.store.set_setting(
            SETTINGS_KEY,
            &Zugang {
                schluessel,
                id,
                name: name.clone(),
                englisch,
            },
        )?;
        *self.stand.lock() = Stand::default();
        self.erfolge.lock().clear();
        self.wecken.notify_one();
        self.melden();
        Ok(json!({ "name": name, "oeffentlich": v["communityvisibilitystate"] == json!(3) }))
    }

    fn json(&self) -> Value {
        let z = self.zugang();
        let s = self.stand.lock();
        json!({
            "verbunden": !z.id.is_empty(),
            "id": z.id,
            "name": z.name,
            "englisch": z.englisch,
            "fehler": s.fehler,
            "spiel": s.spiel.as_ref().map(|g| json!({
                "appid": g.appid, "name": g.name, "bild": g.bild, "minuten": g.minuten,
                "erreicht": g.erreicht.as_ref().map(HashSet::len),
                "alle": g.alle, "eigen": g.eigen,
            })),
        })
    }

    /// Name des laufenden Spiels
    pub(crate) fn laufend(&self) -> Option<String> {
        self.stand.lock().spiel.as_ref().map(|g| g.name.clone())
    }

    pub(crate) fn eigenes_setzen(&self, name: Option<String>) {
        if std::mem::replace(&mut *self.eigenes.lock(), name.clone()) != name {
            self.wecken.notify_one();
        }
    }

    fn melden(&self) {
        self.core.set_status("steam", self.json());
    }

    /// Bild und Name im Laden. Neuere Spiele haben Bildadressen, die man nicht erraten kann.
    async fn bild(&self, appid: u32) -> String {
        let id = appid.to_string();
        let r = self
            .core
            .http
            .get(format!("{}/api/appdetails", laden_base()))
            .query(&[("appids", id.as_str()), ("filters", "basic")])
            .timeout(Duration::from_secs(10))
            .send()
            .await;
        if let Ok(r) = r
            && let Ok(v) = r.json::<Value>().await
            && let Some(b) = v[&id]["data"]["header_image"].as_str()
            && b.starts_with("https://")
        {
            return b.to_string();
        }
        format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/header.jpg")
    }

    /// Namen, Texte und Bilder der Erfolge, dazu wie selten sie sind. Pro Spiel nur einmal.
    async fn beschreibungen(&self, z: &Zugang, appid: u32) -> Arc<HashMap<String, Erfolg>> {
        if let Some(e) = self.erfolge.lock().get(&appid) {
            return e.clone();
        }
        let id = appid.to_string();
        let sprache = if z.englisch { "english" } else { "german" };
        let q_schema = [
            ("key", z.schluessel.as_str()),
            ("appid", &id),
            ("l", sprache),
        ];
        let q_prozent = [("gameid", id.as_str())];
        let (schema, prozent) = tokio::join!(
            self.api("ISteamUserStats/GetSchemaForGame/v2/", &q_schema),
            self.api(
                "ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/",
                &q_prozent,
            )
        );
        let Ok(schema) = schema else {
            return Arc::default(); // beim nächsten Erfolg neu versuchen
        };
        let mut m: HashMap<String, Erfolg> = HashMap::new();
        for a in schema["game"]["availableGameStats"]["achievements"]
            .as_array()
            .into_iter()
            .flatten()
        {
            m.insert(
                p(a, "name"),
                Erfolg {
                    name: p(a, "displayName"),
                    text: p(a, "description"),
                    bild: p(a, "icon"),
                    prozent: None,
                },
            );
        }
        if let Ok(v) = prozent {
            for a in v["achievementpercentages"]["achievements"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some(e) = m.get_mut(&p(a, "name")) {
                    e.prozent = kommazahl(&a["percent"]);
                }
            }
        }
        let m = Arc::new(m);
        self.erfolge.lock().insert(appid, m.clone());
        m
    }

    fn ereignis(&self, art: &str, z: &Zugang, spiel: &Spiel, mehr: Args) {
        let mut a = args! { "user" => z.name, "game" => spiel.name, "gameId" => spiel.appid, "gameImage" => spiel.bild };
        a.extend(mehr);
        self.core.bus.publish(Event::new("Steam", art, a));
    }

    pub(crate) async fn abfragen(&self) {
        let _nur_einer = self.laeuft.lock().await;
        let z = self.zugang();
        let vorher = self.json();
        let fehler = self.abfrage(&z).await.err();
        // währenddessen abgemeldet oder ein anderes Profil eingetragen?
        if self.zugang().id != z.id {
            *self.stand.lock() = Stand::default();
        } else {
            self.stand.lock().fehler = fehler;
        }
        if self.json() != vorher {
            self.melden();
        }
    }

    async fn abfrage(&self, z: &Zugang) -> Result<(), &'static str> {
        let eigenes = self.eigenes.lock().clone();
        let r = if z.id.is_empty() {
            Ok(Value::Null) // kein Steam eingerichtet, eigene Spiele gehen trotzdem
        } else {
            self.profil(&z.schluessel, &z.id).await
        };
        let fehler = r.as_ref().err().map(|s| match s {
            401 | 403 => "Steam lehnt den Schlüssel ab",
            _ => NICHT_ERREICHBAR,
        });
        if let Some(f) = fehler {
            // Ohne Antwort bleibt ein Steam-Spiel, wie es ist
            let eigen = self.stand.lock().spiel.as_ref().is_some_and(|s| s.eigen);
            if eigenes.is_none() && !eigen {
                return Err(f);
            }
        }
        let v = r.unwrap_or_default();
        let (name, eigen) = waehlen(p(&v, "gameextrainfo"), eigenes);
        let (alt, bekannt) = {
            let mut s = self.stand.lock();
            (s.spiel.clone(), std::mem::replace(&mut s.bekannt, true))
        };
        if name.is_empty() {
            if let Some(spiel) = &alt {
                // ein letztes Mal nach Erfolgen sehen, danach gilt das Spiel als beendet
                let _ = self.erfolge_pruefen(z, spiel).await;
                let beendet = {
                    let mut s = self.stand.lock();
                    let beendet = s.pause;
                    s.pause = !beendet;
                    if beendet {
                        s.spiel = None;
                    }
                    beendet
                };
                if beendet {
                    self.ereignis("GameStopped", z, spiel, args! {});
                }
            }
            return fehler.map_or(Ok(()), Err);
        }
        self.stand.lock().pause = false;
        // Spiele, die nicht von Steam kommen, haben eine viel größere Nummer
        let appid = p(&v, "gameid")
            .parse::<u32>()
            .ok()
            .filter(|i| *i > 0 && !eigen);
        let spiel = match alt {
            Some(s) if s.appid == appid && s.name == name && s.eigen == eigen => s,
            // Steam meldet es nicht mehr, das Fenster ist aber noch offen
            Some(s) if eigen && gleich(&s.name, &name) => s,
            alt => {
                // Steam meldet dasselbe Spiel nur später als das offene Fenster
                let dasselbe = alt
                    .as_ref()
                    .is_some_and(|s| s.eigen && gleich(&s.name, &name));
                let neu = Spiel {
                    appid,
                    name,
                    bild: match appid {
                        Some(i) => self.bild(i).await,
                        None => String::new(),
                    },
                    minuten: None,
                    minuten_zeit: None,
                    erreicht: None,
                    alle: 0,
                    ohne_erfolge: false,
                    eigen,
                };
                self.stand.lock().spiel = Some(neu.clone());
                if let Some(alt) = &alt
                    && !dasselbe
                {
                    self.ereignis("GameStopped", z, alt, args! {});
                }
                if bekannt && !dasselbe {
                    self.ereignis("GameStarted", z, &neu, args! {});
                }
                neu
            }
        };
        if eigen {
            return fehler.map_or(Ok(()), Err);
        }
        let r = self.erfolge_pruefen(z, &spiel).await;
        if let Some(appid) = appid
            && spiel
                .minuten_zeit
                .is_none_or(|t| t.elapsed() > SPIELZEIT_ABSTAND)
        {
            self.spielzeit(z, appid).await;
        }
        r
    }

    /// Namen der Spiele, die der Streamer bei Steam hat. Leer ohne Zugang oder wenn er sie verbirgt.
    pub(crate) async fn bibliothek(&self) -> Vec<String> {
        let z = self.zugang();
        if z.id.is_empty() {
            return vec![];
        }
        let r = self
            .api(
                "IPlayerService/GetOwnedGames/v1/",
                &[
                    ("key", &z.schluessel),
                    ("steamid", &z.id),
                    ("include_appinfo", "1"),
                    ("include_played_free_games", "1"),
                ],
            )
            .await;
        let mut l: Vec<String> = r.unwrap_or_default()["response"]["games"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g["name"].as_str().map(String::from))
            .collect();
        l.sort_by_key(|n| n.to_lowercase());
        l
    }

    async fn spielzeit(&self, z: &Zugang, appid: u32) {
        let id = appid.to_string();
        let r = self
            .api(
                "IPlayerService/GetOwnedGames/v1/",
                &[
                    ("key", &z.schluessel),
                    ("steamid", &z.id),
                    ("include_played_free_games", "1"),
                    ("appids_filter[0]", &id),
                ],
            )
            .await;
        let mut s = self.stand.lock();
        if let Ok(v) = r
            && let Some(g) = s.spiel.as_mut().filter(|g| g.appid == Some(appid))
        {
            g.minuten_zeit = Some(Instant::now());
            g.minuten = v["response"]["games"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|x| x["appid"].as_u64() == Some(appid.into()))
                .and_then(|x| x["playtime_forever"].as_i64());
        }
    }

    async fn erfolge_pruefen(&self, z: &Zugang, spiel: &Spiel) -> Result<(), &'static str> {
        let Some(appid) = spiel.appid.filter(|_| !spiel.ohne_erfolge) else {
            return Ok(());
        };
        let id = appid.to_string();
        let r = self
            .api(
                "ISteamUserStats/GetPlayerAchievements/v1/",
                &[("key", &z.schluessel), ("steamid", &z.id), ("appid", &id)],
            )
            .await;
        let v = match r {
            Ok(v) => v,
            Err(403) => return Err(NICHT_OEFFENTLICH),
            Err(400) => Value::Null, // Spiel ohne Erfolge
            Err(_) => return Err(NICHT_ERREICHBAR),
        };
        let gelesen = erfolge_lesen(&v);
        let (mut neu, erreicht, alle) = {
            let mut s = self.stand.lock();
            let Some(g) = s.spiel.as_mut().filter(|g| g.appid == Some(appid)) else {
                return Ok(());
            };
            let Some((da, alle)) = gelesen else {
                g.ohne_erfolge = true;
                return Ok(());
            };
            // beim ersten Lesen gibt es nichts zu feiern, das sind die alten Erfolge
            let neu: Vec<_> = match &g.erreicht {
                Some(alt) => da.iter().filter(|e| !alt.contains(&e.1)).cloned().collect(),
                None => Vec::new(),
            };
            let erreicht = da.len();
            g.erreicht = Some(da.into_iter().map(|e| e.1).collect());
            g.alle = alle;
            (neu, erreicht, alle)
        };
        if neu.is_empty() {
            return Ok(());
        }
        neu.sort();
        let texte = self.beschreibungen(z, appid).await;
        let davor = erreicht - neu.len();
        for (i, (_, kennung)) in neu.iter().enumerate() {
            let e = texte.get(kennung).cloned().unwrap_or_default();
            let a = args! {
                "achievement" => if e.name.is_empty() { kennung.clone() } else { e.name },
                "achievementText" => e.text,
                "achievementImage" => e.bild,
                "achievementPercent" => e.prozent,
                "achievementsUnlocked" => davor + i + 1,
                "achievementsTotal" => alle,
            };
            self.ereignis("Achievement", z, spiel, a);
        }
        Ok(())
    }
}

pub(crate) fn neu(core: &CoreRef) -> Arc<Steam> {
    Arc::new(Steam {
        core: core.clone(),
        stand: Mutex::default(),
        erfolge: Mutex::default(),
        wecken: Notify::new(),
        eigenes: Mutex::default(),
        laeuft: tokio::sync::Mutex::new(()),
    })
}

pub fn start(core: &CoreRef) -> Arc<Steam> {
    let me = neu(core);
    me.melden();
    let m = me.clone();
    core.spawn_task(async move {
        loop {
            m.abfragen().await;
            let _ = tokio::time::timeout(ABSTAND, m.wecken.notified()).await;
        }
    });
    let m = me.clone();
    core.register_op(
        "steam.stand",
        "Aktuelles Steam-Spiel mit Spielzeit und Erfolgen.",
        move |_, _| {
            let m = m.clone();
            async move { Ok(m.json()) }
        },
    );
    let m = me.clone();
    core.register_op(
        "steam.verbinden",
        "Steam-Profil verbinden. {schluessel (leer = gespeicherten behalten), profil (Adresse, Name oder Steam-ID), englisch (Namen der Erfolge)}",
        move |_, v| {
            let m = m.clone();
            async move {
                m.verbinden(p(&v, "schluessel").trim().to_string(), &p(&v, "profil"), v["englisch"] == json!(true))
                    .await
            }
        },
    );
    let m = me.clone();
    core.register_op(
        "steam.trennen",
        "Steam-Profil und Schlüssel entfernen.",
        move |_, _| {
            let m = m.clone();
            async move {
                m.core.store.set_setting(SETTINGS_KEY, &Zugang::default())?;
                *m.stand.lock() = Stand::default();
                m.melden();
                Ok(m.json())
            }
        },
    );
    me
}

#[cfg(test)]
impl Steam {
    pub(crate) fn test_spiel(&self, name: Option<&str>) {
        self.stand.lock().spiel = name.map(|n| Spiel {
            appid: Some(1),
            name: n.into(),
            bild: String::new(),
            minuten: None,
            minuten_zeit: None,
            erreicht: None,
            alle: 0,
            ohne_erfolge: false,
            eigen: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profil_aus_adresse() {
        let id = "76561197960287930";
        for (rein, raus) in [
            (id, Some((true, id))),
            (
                "https://steamcommunity.com/profiles/76561197960287930/",
                Some((true, id)),
            ),
            (
                "https://steamcommunity.com/id/gabelogannewell/games?tab=all",
                Some((false, "gabelogannewell")),
            ),
            (" gabelogannewell ", Some((false, "gabelogannewell"))),
            ("https://steamcommunity.com/profiles/abc", None),
            ("https://example.com/x", None),
            ("", None),
        ] {
            assert_eq!(
                profil_lesen(rein),
                raus.map(|(a, b)| (a, b.to_string())),
                "{rein}"
            );
        }
    }

    #[test]
    fn fenster_vor_steam() {
        let e = |s: &str| Some(s.to_string());
        for (steam, eigenes, name, eigen) in [
            ("Portal 2", None, "Portal 2", false),
            ("Portal 2", e("Fortnite"), "Fortnite", true),
            ("", e("Fortnite"), "Fortnite", true),
            ("Portal 2™", e("portal 2"), "Portal 2™", false),
            ("", None, "", false),
        ] {
            assert_eq!(waehlen(steam.into(), eigenes), (name.into(), eigen));
        }
    }

    #[test]
    fn erfolge() {
        let v = json!({ "playerstats": { "success": true, "achievements": [
            { "apiname": "A", "achieved": 1, "unlocktime": 5 }, { "apiname": "B", "achieved": 0, "unlocktime": 0 } ] } });
        assert_eq!(erfolge_lesen(&v), Some((vec![(5, "A".into())], 2)));
        // Spiel ohne Erfolge
        assert_eq!(
            erfolge_lesen(&json!({ "playerstats": { "success": true } })),
            None
        );
        assert_eq!(kommazahl(&json!("3.2")), Some(3.2));
    }
}
