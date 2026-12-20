//! Kanalpunkte-Belohnungen: auflisten, anlegen, ändern, löschen und Einlösungen abschließen.
//!
//! Twitch erlaubt Ändern, Löschen und das Abschließen von Einlösungen nur bei Belohnungen,
//! die mit derselben App (Client-ID) angelegt wurden. Fremde Belohnungen (im Twitch-Dashboard
//! angelegt) lösen trotzdem den Trigger `Twitch.RewardRedemption` aus.

use crate::Twitch;
use crate::manage::{flag, num, p};
use anyhow::{Result, anyhow, bail};
use reqwest::Method;
use sb_core::CoreRef;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::sync::Arc;

const PFAD: &str = "/channel_points/custom_rewards";

/// Belohnung von Twitch in die einfache Form für Oberfläche und Skripte bringen.
fn kurz(r: &Value, eigene: &HashSet<String>) -> Value {
    let id = r["id"].as_str().unwrap_or_default();
    let bild = r["image"]["url_2x"]
        .as_str()
        .or_else(|| r["default_image"]["url_2x"].as_str())
        .unwrap_or_default();
    json!({
        "id": id,
        "title": r["title"],
        "cost": r["cost"],
        "prompt": r["prompt"],
        "enabled": r["is_enabled"],
        "paused": r["is_paused"],
        "inStock": r["is_in_stock"],
        "color": r["background_color"],
        "image": bild,
        "inputRequired": r["is_user_input_required"],
        "skipQueue": r["should_redemptions_skip_request_queue"],
        "cooldown": if r["global_cooldown_setting"]["is_enabled"].as_bool() == Some(true) { r["global_cooldown_setting"]["global_cooldown_seconds"].clone() } else { json!(0) },
        "maxPerStream": if r["max_per_stream_setting"]["is_enabled"].as_bool() == Some(true) { r["max_per_stream_setting"]["max_per_stream"].clone() } else { json!(0) },
        "maxPerUser": if r["max_per_user_per_stream_setting"]["is_enabled"].as_bool() == Some(true) { r["max_per_user_per_stream_setting"]["max_per_user_per_stream"].clone() } else { json!(0) },
        "manageable": eigene.contains(id),
    })
}

/// Felder aus der einfachen Form in den Twitch-Body übernehmen (nur die angegebenen).
fn body(v: &Value) -> Result<Map<String, Value>> {
    let mut b = Map::new();
    if v.get("title").is_some() {
        let t = p(v, "title");
        let t = t.trim();
        if t.is_empty() {
            bail!("Die Belohnung braucht einen Namen");
        }
        if t.chars().count() > 45 {
            bail!("Der Name darf höchstens 45 Zeichen haben");
        }
        b.insert("title".into(), json!(t));
    }
    if let Some(c) = num(v, "cost") {
        if c < 1 {
            bail!("Die Kosten müssen mindestens 1 Punkt sein");
        }
        b.insert("cost".into(), json!(c));
    }
    if v.get("prompt").is_some() {
        b.insert("prompt".into(), json!(p(v, "prompt")));
    }
    if let Some(x) = flag(v, "enabled") {
        b.insert("is_enabled".into(), json!(x));
    }
    if let Some(x) = flag(v, "paused") {
        b.insert("is_paused".into(), json!(x));
    }
    if v.get("color").is_some() {
        let c = p(v, "color");
        if !c.is_empty() {
            b.insert("background_color".into(), json!(c.to_uppercase()));
        }
    }
    if let Some(x) = flag(v, "inputRequired") {
        b.insert("is_user_input_required".into(), json!(x));
    }
    if let Some(x) = flag(v, "skipQueue") {
        b.insert("should_redemptions_skip_request_queue".into(), json!(x));
    }
    if let Some(n) = num(v, "cooldown") {
        b.insert("is_global_cooldown_enabled".into(), json!(n > 0));
        if n > 0 {
            b.insert("global_cooldown_seconds".into(), json!(n));
        }
    }
    if let Some(n) = num(v, "maxPerStream") {
        b.insert("is_max_per_stream_enabled".into(), json!(n > 0));
        if n > 0 {
            b.insert("max_per_stream".into(), json!(n));
        }
    }
    if let Some(n) = num(v, "maxPerUser") {
        b.insert("is_max_per_user_per_stream_enabled".into(), json!(n > 0));
        if n > 0 {
            b.insert("max_per_user_per_stream".into(), json!(n));
        }
    }
    Ok(b)
}

/// Twitch-Fehler in verständliche Hinweise übersetzen.
fn klar(e: anyhow::Error) -> anyhow::Error {
    let m = e.to_string();
    if m.contains("partner or affiliate") {
        anyhow!("Kanalpunkte gibt es bei Twitch nur für Affiliates und Partner")
    } else if m.contains("401") || m.contains("Missing scope") || m.contains("missing scope") {
        anyhow!("Twitch-Recht fehlt: Kanal in der Übersicht einmal neu anmelden")
    } else if m.contains("403") {
        anyhow!(
            "Diese Belohnung wurde im Twitch-Dashboard angelegt und lässt sich nur dort ändern. Lege sie hier neu an, dann geht es auch hier."
        )
    } else if m.contains("CREATE_CUSTOM_REWARD_DUPLICATE_REWARD") || m.contains("DUPLICATE") {
        anyhow!("Es gibt schon eine Belohnung mit diesem Namen")
    } else {
        e
    }
}

impl Twitch {
    async fn eigene_ids(&self, b: &str) -> Result<HashSet<String>> {
        let r = self
            .call(
                Method::GET,
                PFAD,
                &[
                    ("broadcaster_id", b.to_string()),
                    ("only_manageable_rewards", "true".into()),
                ],
                None,
            )
            .await?;
        Ok(r["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x["id"].as_str().map(String::from))
            .collect())
    }

    /// Alle Belohnungen des Kanals; `manageable` = hier änderbar.
    pub async fn rewards(&self) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let r = self
            .call(Method::GET, PFAD, &[("broadcaster_id", b.clone())], None)
            .await?;
        let eigene = self.eigene_ids(&b).await.unwrap_or_default();
        let mut liste: Vec<Value> = r["data"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| kurz(x, &eigene))
            .collect();
        liste.sort_by_key(|x| x["cost"].as_i64().unwrap_or(0));
        Ok(Value::Array(liste))
    }

    /// ID aus `id` oder (falls leer) aus dem Namen `title`/`reward` suchen.
    async fn reward_id(&self, v: &Value) -> Result<String> {
        let id = p(v, "id");
        if !id.is_empty() {
            return Ok(id);
        }
        let name = Some(p(v, "reward"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| p(v, "title"));
        if name.is_empty() {
            bail!("Welche Belohnung? id oder Name fehlt");
        }
        let liste = self.rewards().await?;
        liste
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| {
                r["id"].as_str() == Some(name.as_str())
                    || r["title"]
                        .as_str()
                        .is_some_and(|t| t.eq_ignore_ascii_case(name.trim()))
            })
            .and_then(|r| r["id"].as_str().map(String::from))
            .ok_or_else(|| anyhow!("Belohnung „{name}“ nicht gefunden"))
    }

    pub async fn create_reward(&self, v: &Value) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let mut body = body(v)?;
        if !body.contains_key("title") {
            bail!("Die Belohnung braucht einen Namen");
        }
        body.entry("cost").or_insert(json!(100));
        let r = self
            .call(
                Method::POST,
                PFAD,
                &[("broadcaster_id", b)],
                Some(&Value::Object(body)),
            )
            .await
            .map_err(klar)?;
        let mut eigene = HashSet::new();
        if let Some(id) = r["data"][0]["id"].as_str() {
            eigene.insert(id.to_string());
        }
        Ok(kurz(&r["data"][0], &eigene))
    }

    pub async fn update_reward(&self, v: &Value) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let id = self.reward_id(v).await?;
        let mut v = v.clone();
        // beim Suchen per Name ist `title` der alte Name, kein neuer
        if p(&v, "id").is_empty()
            && p(&v, "reward").is_empty()
            && let Some(o) = v.as_object_mut()
        {
            o.remove("title");
        }
        if let Some(t) = v.get("newTitle").cloned()
            && let Some(o) = v.as_object_mut()
        {
            o.insert("title".into(), t);
        }
        let body = body(&v)?;
        if body.is_empty() {
            bail!("Nichts zu ändern");
        }
        let r = self
            .call(
                Method::PATCH,
                PFAD,
                &[("broadcaster_id", b), ("id", id.clone())],
                Some(&Value::Object(body)),
            )
            .await
            .map_err(klar)?;
        Ok(kurz(&r["data"][0], &HashSet::from([id])))
    }

    pub async fn delete_reward(&self, v: &Value) -> Result<()> {
        let b = self.broadcaster_id()?;
        let id = self.reward_id(v).await?;
        self.call(
            Method::DELETE,
            PFAD,
            &[("broadcaster_id", b), ("id", id)],
            None,
        )
        .await
        .map_err(klar)?;
        Ok(())
    }

    /// Einlösung abschließen (`FULFILLED`) oder zurückgeben (`CANCELED`, Punkte zurück).
    pub async fn redemption_status(&self, v: &Value, status: &str) -> Result<()> {
        let b = self.broadcaster_id()?;
        let reward = Some(p(v, "rewardId"))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("rewardId fehlt"))?;
        let id = Some(p(v, "redemptionId"))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("redemptionId fehlt"))?;
        self.call(
            Method::PATCH,
            &format!("{PFAD}/redemptions"),
            &[("broadcaster_id", b), ("reward_id", reward), ("id", id)],
            Some(&json!({ "status": status })),
        )
        .await
        .map_err(klar)?;
        Ok(())
    }
}

fn reg<F, Fut>(core: &CoreRef, tw: &Arc<Twitch>, name: &str, desc: &str, f: F)
where
    F: Fn(Arc<Twitch>, Value) -> Fut + Send + Sync + Clone + 'static,
    Fut: std::future::Future<Output = Result<Value>> + Send + 'static,
{
    let t = tw.clone();
    core.register_op(name, desc, move |_, v| {
        let (t, f) = (t.clone(), f.clone());
        async move { f(t, v).await }
    });
}

const FELDER: &str = "title, cost, prompt?, enabled?, paused?, color? (#RRGGBB), inputRequired?, skipQueue?, cooldown? (Sek.), maxPerStream?, maxPerUser?";

pub fn register_ops(core: &CoreRef, tw: &Arc<Twitch>) {
    reg(
        core,
        tw,
        "twitch.rewards",
        "Alle Kanalpunkte-Belohnungen. Ergebnis: [{id, title, cost, enabled, paused, manageable, …}]",
        |t, _| async move { t.rewards().await },
    );
    reg(
        core,
        tw,
        "twitch.createReward",
        &format!("Kanalpunkte-Belohnung anlegen. {{{FELDER}}}"),
        |t, v| async move { t.create_reward(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.updateReward",
        &format!(
            "Belohnung ändern (nur hier angelegte). {{id oder reward (Name), newTitle?, {FELDER}}}"
        ),
        |t, v| async move { t.update_reward(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.deleteReward",
        "Belohnung löschen (nur hier angelegte). {id oder reward (Name)}",
        |t, v| async move {
            t.delete_reward(&v).await?;
            Ok(Value::Null)
        },
    );
    reg(
        core,
        tw,
        "twitch.fulfillRedemption",
        "Einlösung als erledigt markieren. {rewardId, redemptionId}",
        |t, v| async move {
            t.redemption_status(&v, "FULFILLED").await?;
            Ok(Value::Null)
        },
    );
    reg(
        core,
        tw,
        "twitch.cancelRedemption",
        "Einlösung ablehnen, Punkte gehen zurück. {rewardId, redemptionId}",
        |t, v| async move {
            t.redemption_status(&v, "CANCELED").await?;
            Ok(Value::Null)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_maps_fields() {
        let b = body(&json!({ "title": " Hydrate ", "cost": "500", "cooldown": 60, "maxPerStream": 0, "enabled": "ja", "color": "#9147ff" })).unwrap();
        assert_eq!(b["title"], "Hydrate");
        assert_eq!(b["cost"], 500);
        assert_eq!(b["is_global_cooldown_enabled"], true);
        assert_eq!(b["global_cooldown_seconds"], 60);
        assert_eq!(b["is_max_per_stream_enabled"], false);
        assert!(!b.contains_key("max_per_stream"));
        assert_eq!(b["is_enabled"], true);
        assert_eq!(b["background_color"], "#9147FF");
        assert!(body(&json!({ "cost": 0 })).is_err());
        assert!(body(&json!({ "title": "" })).is_err());
    }
}
