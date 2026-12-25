//! Wer hat entfolgt? Twitch meldet nur neue Follower. Der Server vergleicht darum regelmäßig die
//! ganze Followerliste mit der letzten. YouTube zeigt nur Abonnenten, die ihr Abo öffentlich
//! machen, und Kick gibt gar keine Liste heraus, darum geht das nur bei Twitch.
//!
//! Das Ergebnis steht nur in der Auswertung und löst bewusst kein Ereignis aus.

use crate::zaehler::{Zaehler, zeit};
use anyhow::{Result, anyhow, bail};
use chrono::Utc;
use parking_lot::Mutex;
use sb_core::CoreRef;
use sb_core::community::Follower;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// Abstand der Vergleiche während des Streams, sonst nur jedes sechste Mal
const TAKT: Duration = Duration::from_secs(600);
const OHNE_STREAM: u32 = 6;
/// 100 Follower je Seite; größere Kanäle werden nicht verglichen
const MAX_SEITEN: usize = 500;
/// So viele fehlende werden je Lauf einzeln nachgefragt, der Rest beim nächsten Mal
const MAX_PRUEFEN: usize = 100;

pub struct Abgleich {
    core: CoreRef,
    zaehler: Arc<Zaehler>,
    laeuft: tokio::sync::Mutex<()>,
    /// (Unix-Sekunden, Fehler) des letzten Vergleichs
    letzter: Mutex<Option<(i64, Option<String>)>>,
}

impl Abgleich {
    async fn helix(&self, path: &str, query: Value) -> Result<Value> {
        self.core
            .call_op(
                "twitch.helix",
                json!({ "method": "GET", "path": path, "query": query }),
            )
            .await
    }

    async fn alle(&self, kanal: &str) -> Result<HashMap<String, Follower>> {
        let mut m = HashMap::new();
        let mut nach = String::new();
        for _ in 0..MAX_SEITEN {
            let mut q = json!({ "broadcaster_id": kanal, "first": 100 });
            if !nach.is_empty() {
                q["after"] = json!(nach);
            }
            let v = self.helix("/channels/followers", q).await?;
            let seite = v["data"]
                .as_array()
                .ok_or_else(|| anyhow!("Unerwartete Antwort von Twitch"))?;
            for f in seite {
                let text = |k: &str| f[k].as_str().unwrap_or_default().to_string();
                m.insert(
                    text("user_id"),
                    Follower {
                        id: text("user_id"),
                        name: text("user_name"),
                        seit: zeit(&f["followed_at"]).map_or(0, |t| t.timestamp()),
                    },
                );
            }
            nach = v["pagination"]["cursor"]
                .as_str()
                .unwrap_or_default()
                .into();
            if nach.is_empty() || seite.is_empty() {
                // ohne Berechtigung liefert Twitch nur die Anzahl, aber keine Namen
                if m.is_empty() && v["total"].as_i64().unwrap_or(0) > 0 {
                    bail!(
                        "Twitch gibt die Followerliste nicht heraus. Bitte den Kanal neu anmelden."
                    );
                }
                return Ok(m);
            }
        }
        bail!("Der Kanal hat zu viele Follower für den Vergleich")
    }

    /// Vergleicht die Liste mit der letzten. Beim ersten Mal wird sie nur gemerkt.
    async fn vergleichen(&self) -> Result<()> {
        let st = self.core.call_op("twitch.status", json!({})).await?;
        let kanal = st["broadcaster"]["id"]
            .as_str()
            .ok_or_else(|| anyhow!("Twitch ist nicht verbunden"))?;
        let mut jetzt = self.alle(kanal).await?;
        let Some(vorher) = self.core.store.follower(kanal)? else {
            return self.core.store.follower_speichern(kanal, &jetzt, &[], 0);
        };
        let mut weg = Vec::new();
        for (i, f) in vorher
            .into_iter()
            .filter(|f| !jetzt.contains_key(&f.id))
            .collect::<Vec<_>>()
            .into_iter()
            .enumerate()
        {
            // Verschiebt sich die Liste beim Blättern, fehlt jemand nur scheinbar: einzeln nachfragen
            let noch_da = i >= MAX_PRUEFEN || {
                let q = json!({ "broadcaster_id": kanal, "user_id": f.id });
                let v = self.helix("/channels/followers", q).await?;
                !v["data"]
                    .as_array()
                    .ok_or_else(|| anyhow!("Unerwartete Antwort von Twitch"))?
                    .is_empty()
            };
            if noch_da {
                jetzt.insert(f.id.clone(), f);
            } else {
                weg.push(f);
            }
        }
        // Gelöschte und gesperrte Konten verschwinden auch, haben aber nicht entfolgt
        let mut konten = HashSet::new();
        if !weg.is_empty() {
            let ids: Vec<&str> = weg.iter().map(|f| f.id.as_str()).collect();
            let v = self
                .core
                .call_op("twitch.konten", json!({ "ids": ids }))
                .await?;
            konten.extend(
                v.as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str().map(String::from)),
            );
        }
        let weg: Vec<(Follower, bool)> = weg
            .into_iter()
            .map(|f| {
                let da = konten.contains(&f.id);
                (f, da)
            })
            .collect();
        self.core
            .store
            .follower_speichern(kanal, &jetzt, &weg, Utc::now().timestamp())
    }

    async fn pruefen(&self) -> Result<()> {
        let _nur_einer = self.laeuft.lock().await;
        let r = self.vergleichen().await;
        let fehler = r.as_ref().err().map(|e| format!("{e:#}"));
        *self.letzter.lock() = Some((Utc::now().timestamp(), fehler));
        r
    }

    fn stand(&self) -> Result<Value> {
        let l = self.letzter.lock().clone();
        Ok(json!({
            "liste": self.core.store.entfolgt()?,
            "geprueft": l.as_ref().map(|l| l.0),
            "fehler": l.and_then(|l| l.1),
        }))
    }
}

pub fn start(core: &CoreRef, zaehler: Arc<Zaehler>) {
    let me = Arc::new(Abgleich {
        core: core.clone(),
        zaehler,
        laeuft: Default::default(),
        letzter: Default::default(),
    });
    let m = me.clone();
    core.spawn_task(async move {
        // Anmeldungen beim Start abwarten
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut n = 0u32;
        loop {
            if (n.is_multiple_of(OHNE_STREAM) || m.zaehler.twitch_live())
                && let Err(e) = m.pruefen().await
            {
                tracing::debug!("Follower vergleichen: {e:#}");
            }
            n = n.wrapping_add(1);
            tokio::time::sleep(TAKT).await;
        }
    });
    let m = me.clone();
    core.register_op(
        "follower.entfolgt",
        "Wer bei Twitch entfolgt hat, das Neueste zuerst.",
        move |_, _| {
            let m = m.clone();
            async move { m.stand() }
        },
    );
    core.register_op(
        "follower.pruefen",
        "Followerliste von Twitch sofort mit der letzten vergleichen.",
        move |_, _| {
            let m = me.clone();
            async move {
                m.pruefen().await?;
                m.stand()
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Config, Core, Store};

    /// Twitch-Nachbau: `da` folgen, `liste` zeigt die Followerliste (evtl. mit Lücken)
    fn twitch(core: &CoreRef, da: &'static [&'static str], liste: &'static [&'static str]) {
        core.register_op("twitch.helix", "", move |_, v| async move {
            let f = |id: &str| json!({ "user_id": id, "user_name": format!("N{id}"), "followed_at": "2026-01-01T00:00:00Z" });
            let q = &v["query"];
            if let Some(id) = q["user_id"].as_str() {
                let l: Vec<Value> = da.iter().filter(|d| **d == id).map(|d| f(d)).collect();
                return Ok(json!({ "total": da.len(), "data": l }));
            }
            // zwei je Seite
            let ab: usize = q["after"].as_str().map_or(0, |a| a.parse().unwrap());
            let l: Vec<Value> = liste.iter().skip(ab).take(2).map(|d| f(d)).collect();
            let mut seite = json!({});
            if ab + 2 < liste.len() {
                seite["cursor"] = json!((ab + 2).to_string());
            }
            Ok(json!({ "total": da.len(), "data": l, "pagination": seite }))
        });
    }

    #[tokio::test]
    async fn findet_nur_wer_wirklich_weg_ist() {
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        core.register_op("twitch.status", "", |_, _| async {
            Ok(json!({ "broadcaster": { "id": "1" } }))
        });
        // Konto 4 gibt es nicht mehr
        core.register_op("twitch.konten", "", |_, v| async move {
            Ok(json!(
                v["ids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|i| **i != json!("4"))
                    .collect::<Vec<_>>()
            ))
        });
        let a = Abgleich {
            zaehler: crate::zaehler::start(&core),
            core: core.clone(),
            laeuft: Default::default(),
            letzter: Default::default(),
        };
        twitch(
            &core,
            &["2", "3", "4", "5", "6"],
            &["2", "3", "4", "5", "6"],
        );
        a.pruefen().await.unwrap();
        assert_eq!(a.stand().unwrap()["liste"], json!([]));

        // 3 und 4 sind weg, 6 fehlt nur in der Liste
        twitch(&core, &["2", "5", "6", "7"], &["7", "2", "5"]);
        a.pruefen().await.unwrap();
        a.pruefen().await.unwrap();
        let l = a.stand().unwrap()["liste"].clone();
        let mut l: Vec<(&str, bool)> = l
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["name"].as_str().unwrap(), e["konto"].as_bool().unwrap()))
            .collect();
        l.sort();
        assert_eq!(l, [("N3", true), ("N4", false)]);

        // ohne Berechtigung kommen keine Namen: niemand hat entfolgt
        twitch(&core, &["2", "5", "6", "7"], &[]);
        assert!(a.pruefen().await.is_err());
        assert_eq!(a.stand().unwrap()["liste"].as_array().unwrap().len(), 2);
    }
}
