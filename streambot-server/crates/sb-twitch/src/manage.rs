//! Kanal steuern: Umfragen, Vorhersagen, Moderation, Werbung, Clips, Marker, VIPs, Raids,
//! Chat-Einstellungen. Alles als Modul-Funktionen (`twitch.…`) für Actions und Skripte.

use crate::Twitch;
use crate::auth::Role;
use anyhow::{Result, anyhow, bail};
use reqwest::Method;
use sb_core::CoreRef;
use sb_core::util::value_to_text;
use serde_json::{Value, json};
use std::future::Future;
use std::sync::Arc;

pub(crate) fn p(v: &Value, k: &str) -> String {
    v.get(k).map(value_to_text).unwrap_or_default()
}

pub(crate) fn num(v: &Value, k: &str) -> Option<i64> {
    v.get(k)
        .and_then(|x| x.as_i64().or_else(|| x.as_str()?.trim().parse().ok()))
}

pub(crate) fn flag(v: &Value, k: &str) -> Option<bool> {
    v.get(k).and_then(|x| {
        x.as_bool()
            .or_else(|| match x.as_str()?.to_lowercase().as_str() {
                "true" | "1" | "ja" | "an" | "on" => Some(true),
                "false" | "0" | "nein" | "aus" | "off" => Some(false),
                _ => None,
            })
    })
}

/// Liste aus Array oder Text mit `|` / Zeilenumbrüchen / Kommas.
fn list(v: &Value, k: &str) -> Vec<String> {
    match v.get(k) {
        Some(Value::Array(a)) => a.iter().map(value_to_text).collect(),
        Some(x) => {
            let t = value_to_text(x);
            let sep: &[char] = if t.contains('|') || t.contains('\n') {
                &['|', '\n']
            } else {
                &[',']
            };
            t.split(sep).map(|s| s.trim().to_string()).collect()
        }
        None => vec![],
    }
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect()
}

impl Twitch {
    async fn user_id(&self, login: &str) -> Result<String> {
        let u = self
            .user_by_login(login)
            .await?
            .ok_or_else(|| anyhow!("Twitch-Nutzer „{login}“ nicht gefunden"))?;
        Ok(u["id"].as_str().unwrap_or_default().to_string())
    }

    pub(crate) async fn call(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<Value> {
        self.helix(Role::Broadcaster, method, path, query, body)
            .await
    }

    // ---------- Umfragen ----------
    pub async fn create_poll(&self, v: &Value) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let choices = list(v, "choices");
        if !(2..=5).contains(&choices.len()) {
            bail!("Eine Umfrage braucht 2 bis 5 Antworten");
        }
        let mut body = json!({
            "broadcaster_id": b,
            "title": p(v, "title"),
            "choices": choices.iter().map(|c| json!({ "title": c })).collect::<Vec<_>>(),
            "duration": num(v, "duration").unwrap_or(60).clamp(15, 1800),
        });
        if let Some(pts) = num(v, "pointsPerVote").filter(|n| *n > 0) {
            body["channel_points_voting_enabled"] = json!(true);
            body["channel_points_per_vote"] = json!(pts);
        }
        let r = self.call(Method::POST, "/polls", &[], Some(&body)).await?;
        Ok(r["data"][0].clone())
    }

    async fn active(&self, path: &str) -> Result<Value> {
        let item = self.letzte(path).await?;
        let st = item["status"].as_str().unwrap_or("");
        if item.is_null() || !matches!(st, "ACTIVE" | "LOCKED") {
            bail!("Gerade läuft nichts");
        }
        Ok(item)
    }

    /// Laufende oder zuletzt beendete Umfrage bzw. Vorhersage, `null` wenn es noch keine gab.
    async fn letzte(&self, path: &str) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let q = [("broadcaster_id", b), ("first", "1".into())];
        let r = self.call(Method::GET, path, &q, None).await?;
        Ok(r["data"][0].clone())
    }

    /// Nächste geplante Werbung und wie lange noch keine Preroll-Werbung läuft.
    async fn werbeplan(&self) -> Result<Value> {
        let q = [("broadcaster_id", self.broadcaster_id()?)];
        let r = self.call(Method::GET, "/channels/ads", &q, None).await?;
        Ok(r["data"][0].clone())
    }

    pub async fn end_poll(&self, id: &str, archive: bool) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let id = if id.is_empty() {
            self.active("/polls").await?["id"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        } else {
            id.to_string()
        };
        let status = if archive { "ARCHIVED" } else { "TERMINATED" };
        let r = self
            .call(
                Method::PATCH,
                "/polls",
                &[],
                Some(&json!({ "broadcaster_id": b, "id": id, "status": status })),
            )
            .await?;
        Ok(r["data"][0].clone())
    }

    // ---------- Vorhersagen ----------
    pub async fn create_prediction(&self, v: &Value) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let outcomes = list(v, "outcomes");
        if !(2..=10).contains(&outcomes.len()) {
            bail!("Eine Vorhersage braucht 2 bis 10 Ausgänge");
        }
        let body = json!({
            "broadcaster_id": b,
            "title": p(v, "title"),
            "outcomes": outcomes.iter().map(|c| json!({ "title": c })).collect::<Vec<_>>(),
            "prediction_window": num(v, "duration").unwrap_or(120).clamp(30, 1800),
        });
        let r = self
            .call(Method::POST, "/predictions", &[], Some(&body))
            .await?;
        Ok(r["data"][0].clone())
    }

    /// Status setzen: RESOLVED (mit Gewinner), CANCELED oder LOCKED.
    pub async fn end_prediction(&self, id: &str, status: &str, outcome: &str) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let current = if id.is_empty() || !outcome.is_empty() {
            Some(self.active("/predictions").await?)
        } else {
            None
        };
        let id = if id.is_empty() {
            current
                .as_ref()
                .map(|c| c["id"].as_str().unwrap_or_default().to_string())
                .unwrap_or_default()
        } else {
            id.to_string()
        };
        let mut body = json!({ "broadcaster_id": b, "id": id, "status": status });
        if status == "RESOLVED" {
            let c = current.ok_or_else(|| anyhow!("Gewinner fehlt"))?;
            let outcomes = c["outcomes"].as_array().cloned().unwrap_or_default();
            // Gewinner per ID, Titel oder Nummer (1, 2, …)
            let win = outcomes
                .iter()
                .enumerate()
                .find(|(i, o)| {
                    o["id"] == outcome
                        || o["title"]
                            .as_str()
                            .is_some_and(|t| t.eq_ignore_ascii_case(outcome))
                        || outcome.parse::<usize>().ok() == Some(i + 1)
                })
                .map(|(_, o)| o["id"].clone())
                .ok_or_else(|| anyhow!("Ausgang „{outcome}“ gibt es nicht"))?;
            body["winning_outcome_id"] = win;
        }
        let r = self
            .call(Method::PATCH, "/predictions", &[], Some(&body))
            .await?;
        Ok(r["data"][0].clone())
    }

    // ---------- Moderation ----------
    fn mod_query(&self) -> Result<Vec<(&'static str, String)>> {
        let b = self.broadcaster_id()?;
        Ok(vec![("broadcaster_id", b.clone()), ("moderator_id", b)])
    }

    /// `duration` in Sekunden = Timeout, ohne = Bann.
    pub async fn ban(&self, wer: &Value, duration: Option<i64>, reason: &str) -> Result<()> {
        let mut id = p(wer, "userId");
        if id.is_empty() {
            id = self.user_id(&p(wer, "user")).await?;
        }
        let mut data = json!({ "user_id": id });
        if let Some(d) = duration {
            data["duration"] = json!(d.clamp(1, 1_209_600));
        }
        if !reason.is_empty() {
            data["reason"] = json!(reason);
        }
        self.call(
            Method::POST,
            "/moderation/bans",
            &self.mod_query()?,
            Some(&json!({ "data": data })),
        )
        .await?;
        Ok(())
    }

    pub async fn unban(&self, login: &str) -> Result<()> {
        let id = self.user_id(login).await?;
        let mut q = self.mod_query()?;
        q.push(("user_id", id));
        self.call(Method::DELETE, "/moderation/bans", &q, None)
            .await?;
        Ok(())
    }

    /// Eine Nachricht löschen, oder ohne ID den ganzen Chat leeren.
    pub async fn delete_messages(&self, message_id: &str) -> Result<()> {
        let mut q = self.mod_query()?;
        if !message_id.is_empty() {
            q.push(("message_id", message_id.to_string()));
        }
        self.call(Method::DELETE, "/moderation/chat", &q, None)
            .await?;
        Ok(())
    }

    pub async fn chat_settings(&self, v: &Value) -> Result<Value> {
        let mut body = json!({});
        if let Some(on) = flag(v, "emoteOnly") {
            body["emote_mode"] = json!(on);
        }
        if let Some(on) = flag(v, "subscriberOnly") {
            body["subscriber_mode"] = json!(on);
        }
        if let Some(on) = flag(v, "uniqueChat") {
            body["unique_chat_mode"] = json!(on);
        }
        // Zahl = an mit Sekunden/Minuten, 0 oder false = aus, true = an mit Standardwert
        if v.get("slowMode").is_some() {
            let secs = num(v, "slowMode").unwrap_or(match flag(v, "slowMode") {
                Some(true) => 30,
                _ => 0,
            });
            body["slow_mode"] = json!(secs > 0);
            if secs > 0 {
                body["slow_mode_wait_time"] = json!(secs.clamp(3, 120));
            }
        }
        if v.get("followerMode").is_some() {
            match (num(v, "followerMode"), flag(v, "followerMode")) {
                (Some(m), _) => {
                    body["follower_mode"] = json!(true);
                    body["follower_mode_duration"] = json!(m.clamp(0, 129_600));
                }
                (None, Some(on)) => body["follower_mode"] = json!(on),
                _ => {}
            }
        }
        if body.as_object().is_some_and(|o| o.is_empty()) {
            bail!(
                "Keine Einstellung angegeben (emoteOnly, subscriberOnly, uniqueChat, slowMode, followerMode)"
            );
        }
        let r = self
            .call(
                Method::PATCH,
                "/chat/settings",
                &self.mod_query()?,
                Some(&body),
            )
            .await?;
        Ok(r["data"][0].clone())
    }

    /// Welche Chat-Modi gerade an sind (emote_mode, subscriber_mode, slow_mode, follower_mode …).
    async fn chat_modi(&self) -> Result<Value> {
        let r = self
            .call(Method::GET, "/chat/settings", &self.mod_query()?, None)
            .await?;
        Ok(r["data"][0].clone())
    }

    async fn role_change(&self, path: &str, login: &str, add: bool) -> Result<()> {
        let login = login.trim().trim_start_matches('@');
        if login.is_empty() || login.contains('%') {
            bail!(
                "Kein Nutzer angegeben (Platzhalter leer). Beim Testen über „Ausführen“ einen Zuschauer wählen."
            );
        }
        let b = self.broadcaster_id()?;
        let id = self.user_id(login).await?;
        if id == b {
            bail!(
                "Das geht nicht für deinen eigenen Kanal – bitte mit einem anderen Zuschauer testen"
            );
        }
        let m = if add { Method::POST } else { Method::DELETE };
        self.call(m, path, &[("broadcaster_id", b), ("user_id", id)], None)
            .await?;
        Ok(())
    }

    /// Alle VIPs des Kanals: [{login, name, id}], nach Name sortiert.
    pub async fn vips(&self) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let mut out = Vec::new();
        let mut after = String::new();
        for _ in 0..20 {
            let mut q = vec![("broadcaster_id", b.clone()), ("first", "100".to_string())];
            if !after.is_empty() {
                q.push(("after", after.clone()));
            }
            let r = self.call(Method::GET, "/channels/vips", &q, None).await?;
            for u in r["data"].as_array().into_iter().flatten() {
                out.push(
                    json!({ "login": u["user_login"], "name": u["user_name"], "id": u["user_id"] }),
                );
            }
            after = r["pagination"]["cursor"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            if after.is_empty() {
                break;
            }
        }
        out.sort_by_key(|u| u["name"].as_str().unwrap_or_default().to_lowercase());
        Ok(Value::Array(out))
    }

    // ---------- Stream ----------
    pub async fn run_ad(&self, length: i64) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let r = self
            .call(
                Method::POST,
                "/channels/commercial",
                &[],
                Some(&json!({ "broadcaster_id": b, "length": length.clamp(30, 180) })),
            )
            .await?;
        Ok(r["data"][0].clone())
    }

    pub async fn create_clip(&self) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let r = self
            .call(Method::POST, "/clips", &[("broadcaster_id", b)], None)
            .await?;
        let d = r["data"][0].clone();
        let id = d["id"].as_str().unwrap_or_default();
        Ok(
            json!({ "id": id, "editUrl": d["edit_url"], "url": format!("https://clips.twitch.tv/{id}") }),
        )
    }

    pub async fn create_marker(&self, description: &str) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let mut body = json!({ "user_id": b });
        if !description.is_empty() {
            body["description"] = json!(description.chars().take(140).collect::<String>());
        }
        let r = self
            .call(Method::POST, "/streams/markers", &[], Some(&body))
            .await?;
        Ok(r["data"][0].clone())
    }

    pub async fn raid(&self, login: &str) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let to = self.user_id(login).await?;
        let r = self
            .call(
                Method::POST,
                "/raids",
                &[("from_broadcaster_id", b), ("to_broadcaster_id", to)],
                None,
            )
            .await?;
        Ok(r["data"][0].clone())
    }

    /// Wer von diesen Logins gerade live ist (höchstens 100).
    pub async fn live_streams(&self, logins: &[String]) -> Result<Value> {
        let q: Vec<(&str, String)> = logins
            .iter()
            .filter(|l| !l.trim().is_empty())
            .take(100)
            .map(|l| ("user_login", l.trim().to_lowercase()))
            .collect();
        if q.is_empty() {
            return Ok(json!([]));
        }
        let r = self.call(Method::GET, "/streams", &q, None).await?;
        Ok(r["data"].clone())
    }

    pub async fn cancel_raid(&self) -> Result<()> {
        let b = self.broadcaster_id()?;
        self.call(Method::DELETE, "/raids", &[("broadcaster_id", b)], None)
            .await?;
        Ok(())
    }
}

/// Meldet eine Funktion an, die das Twitch-Objekt und die Parameter bekommt.
pub(crate) fn reg<F, Fut>(core: &CoreRef, tw: &Arc<Twitch>, name: &str, desc: &str, f: F)
where
    F: Fn(Arc<Twitch>, Value) -> Fut + Send + Sync + Clone + 'static,
    Fut: Future<Output = Result<Value>> + Send + 'static,
{
    let t = tw.clone();
    core.register_op(name, desc, move |_, v| {
        let (t, f) = (t.clone(), f.clone());
        async move { f(t, v).await }
    });
}

pub fn register_ops(core: &CoreRef, tw: &Arc<Twitch>) {
    reg(
        core,
        tw,
        "twitch.createPoll",
        "Umfrage starten. {title, choices: [..] oder \"A|B|C\", duration? (Sek.), pointsPerVote?}",
        |t, v| async move { t.create_poll(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.getPoll",
        "Laufende oder letzte Umfrage mit Stimmen, null wenn es keine gab.",
        |t, _| async move { t.letzte("/polls").await },
    );
    reg(
        core,
        tw,
        "twitch.getPrediction",
        "Laufende oder letzte Vorhersage mit Einsätzen, null wenn es keine gab.",
        |t, _| async move { t.letzte("/predictions").await },
    );
    reg(
        core,
        tw,
        "twitch.adSchedule",
        "Werbeplan des Kanals: {next_ad_at, last_ad_at, duration, preroll_free_time, snooze_count}",
        |t, _| async move { t.werbeplan().await },
    );
    reg(
        core,
        tw,
        "twitch.endPoll",
        "Umfrage beenden. {id? (leer = laufende), archive?}",
        |t, v| async move {
            t.end_poll(&p(&v, "id"), flag(&v, "archive").unwrap_or(false))
                .await
        },
    );
    reg(
        core,
        tw,
        "twitch.createPrediction",
        "Vorhersage starten. {title, outcomes: [..] oder \"A|B\", duration? (Sek.)}",
        |t, v| async move { t.create_prediction(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.resolvePrediction",
        "Vorhersage auflösen. {outcome: Titel, Nummer (1, 2 …) oder ID, id?}",
        |t, v| async move {
            t.end_prediction(&p(&v, "id"), "RESOLVED", &p(&v, "outcome"))
                .await
        },
    );
    reg(
        core,
        tw,
        "twitch.lockPrediction",
        "Vorhersage sperren. {id?}",
        |t, v| async move { t.end_prediction(&p(&v, "id"), "LOCKED", "").await },
    );
    reg(
        core,
        tw,
        "twitch.cancelPrediction",
        "Vorhersage abbrechen, Punkte zurück. {id?}",
        |t, v| async move { t.end_prediction(&p(&v, "id"), "CANCELED", "").await },
    );
    reg(
        core,
        tw,
        "twitch.ban",
        "Nutzer bannen. {user oder userId, reason?}",
        |t, v| async move {
            t.ban(&v, None, &p(&v, "reason")).await?;
            Ok(Value::Null)
        },
    );
    reg(
        core,
        tw,
        "twitch.timeout",
        "Timeout. {user oder userId, duration (Sek.), reason?}",
        |t, v| async move {
            t.ban(
                &v,
                Some(num(&v, "duration").unwrap_or(600)),
                &p(&v, "reason"),
            )
            .await?;
            Ok(Value::Null)
        },
    );
    reg(
        core,
        tw,
        "twitch.unban",
        "Bann oder Timeout aufheben. {user}",
        |t, v| async move {
            t.unban(&p(&v, "user")).await?;
            Ok(Value::Null)
        },
    );
    reg(
        core,
        tw,
        "twitch.deleteMessage",
        "Chatnachricht löschen. {msgId}",
        |t, v| async move {
            let id = p(&v, "msgId");
            if id.is_empty() {
                bail!("msgId fehlt");
            }
            t.delete_messages(&id).await?;
            Ok(Value::Null)
        },
    );
    reg(
        core,
        tw,
        "twitch.clearChat",
        "Ganzen Chat leeren.",
        |t, _| async move {
            t.delete_messages("").await?;
            Ok(Value::Null)
        },
    );
    reg(
        core,
        tw,
        "twitch.chatSettings",
        "Chat-Modi. {emoteOnly?, subscriberOnly?, uniqueChat?, slowMode? (Sek., 0 = aus), followerMode? (Min., false = aus)}",
        |t, v| async move { t.chat_settings(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.getChatSettings",
        "Welche Chat-Modi gerade an sind.",
        |t, _| async move { t.chat_modi().await },
    );
    for (name, path, add, desc) in [
        (
            "twitch.addVip",
            "/channels/vips",
            true,
            "VIP vergeben. {user}",
        ),
        (
            "twitch.removeVip",
            "/channels/vips",
            false,
            "VIP entziehen. {user}",
        ),
        (
            "twitch.addModerator",
            "/moderation/moderators",
            true,
            "Moderator ernennen. {user}",
        ),
        (
            "twitch.removeModerator",
            "/moderation/moderators",
            false,
            "Moderator entfernen. {user}",
        ),
    ] {
        reg(core, tw, name, desc, move |t, v| async move {
            t.role_change(path, &p(&v, "user"), add).await?;
            Ok(Value::Null)
        });
    }
    reg(
        core,
        tw,
        "twitch.getVips",
        "Alle VIPs des Kanals. Ergebnis: [{login, name, id}]",
        |t, _| async move { t.vips().await },
    );
    reg(
        core,
        tw,
        "twitch.runAd",
        "Werbung schalten. {length: 30–180 Sek.}",
        |t, v| async move { t.run_ad(num(&v, "length").unwrap_or(60)).await },
    );
    reg(
        core,
        tw,
        "twitch.createClip",
        "Clip erstellen (Stream muss live sein). Ergebnis: {id, url, editUrl}",
        |t, _| async move { t.create_clip().await },
    );
    reg(
        core,
        tw,
        "twitch.createMarker",
        "Stream-Marker setzen. {description?}",
        |t, v| async move { t.create_marker(&p(&v, "description")).await },
    );
    reg(
        core,
        tw,
        "twitch.raid",
        "Raid starten. {user}",
        |t, v| async move { t.raid(&p(&v, "user")).await },
    );
    reg(
        core,
        tw,
        "twitch.liveStreams",
        "Wer von diesen Kanälen gerade live ist. {logins: [..]}",
        |t, v| async move {
            let logins: Vec<String> = v["logins"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            t.live_streams(&logins).await
        },
    );
    reg(
        core,
        tw,
        "twitch.cancelRaid",
        "Raid abbrechen.",
        |t, _| async move {
            t.cancel_raid().await?;
            Ok(Value::Null)
        },
    );
}
