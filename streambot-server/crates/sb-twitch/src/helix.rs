//! Aufrufe der Twitch-API (Helix) mit automatischem Token-Erneuern.

use crate::Twitch;
use crate::auth::Role;
use anyhow::{Result, anyhow, bail};
use reqwest::Method;
use serde_json::{Value, json};

/// Basis-Adresse der Helix-API. `TWITCH_HELIX_URL` nur für Tests mit einem Nachbau.
fn helix_base() -> String {
    std::env::var("TWITCH_HELIX_URL").unwrap_or_else(|_| "https://api.twitch.tv/helix".into())
}

impl Twitch {
    /// Helix-Aufruf. `path` ohne `/helix`, z. B. `/users`.
    pub async fn helix(
        &self,
        role: Role,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<Value> {
        for attempt in 0..2 {
            let acc = self.token(role, attempt > 0).await?;
            let mut req = self
                .core
                .http
                .request(method.clone(), format!("{}{path}", helix_base()))
                .header("Client-Id", &self.client_id)
                .bearer_auth(&acc.access_token)
                .query(query);
            if let Some(b) = body {
                req = req.json(b);
            }
            let resp = req.send().await?;
            let status = resp.status();
            if status == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
                continue;
            }
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v["message"].as_str().map(String::from))
                    .unwrap_or(text);
                bail!("Twitch {path}: {status} {msg}");
            }
            return Ok(if text.is_empty() {
                Value::Null
            } else {
                serde_json::from_str(&text).unwrap_or(Value::String(text))
            });
        }
        unreachable!()
    }

    pub fn broadcaster_id(&self) -> Result<String> {
        self.account(Role::Broadcaster)
            .map(|a| a.user_id)
            .ok_or_else(|| anyhow!("Twitch-Broadcaster ist nicht verbunden"))
    }

    pub async fn send_message(&self, message: &str, as_bot: bool) -> Result<()> {
        let b = self.broadcaster_id()?;
        let role = if as_bot && self.account(Role::Bot).is_some() {
            Role::Bot
        } else {
            Role::Broadcaster
        };
        let sender = self.account(role).map(|a| a.user_id).unwrap_or_default();
        // Twitch erlaubt maximal 500 Zeichen
        let msg: String = message.chars().take(500).collect();
        if msg.trim().is_empty() {
            return Ok(());
        }
        let res = self
            .helix(
                role,
                Method::POST,
                "/chat/messages",
                &[],
                Some(&json!({ "broadcaster_id": b, "sender_id": sender, "message": msg })),
            )
            .await?;
        if let Some(d) = res["data"].get(0)
            && d["is_sent"] == json!(false)
        {
            bail!(
                "Nachricht nicht gesendet: {}",
                d["drop_reason"]["message"].as_str().unwrap_or("unbekannt")
            );
        }
        Ok(())
    }

    pub async fn user_by_login(&self, login: &str) -> Result<Option<Value>> {
        let login = login.trim().trim_start_matches('@').to_lowercase();
        if login.is_empty() {
            return Ok(None);
        }
        let res = self
            .helix(
                Role::Broadcaster,
                Method::GET,
                "/users",
                &[("login", login)],
                None,
            )
            .await?;
        Ok(res["data"].get(0).cloned())
    }

    /// Nutzerinfo im Stil von `TwitchGetExtendedUserInfoByLogin` (Streamer.bot).
    pub async fn extended_user_info(&self, login: &str) -> Result<Value> {
        let Some(u) = self.user_by_login(login).await? else {
            return Ok(Value::Null);
        };
        let id = u["id"].as_str().unwrap_or_default().to_string();
        let ch = self
            .helix(
                Role::Broadcaster,
                Method::GET,
                "/channels",
                &[("broadcaster_id", id.clone())],
                None,
            )
            .await
            .ok()
            .and_then(|v| v["data"].get(0).cloned())
            .unwrap_or_default();
        Ok(json!({
            "UserId": id,
            "UserLogin": u["login"],
            "UserName": u["display_name"],
            "ProfileImageUrl": u["profile_image_url"],
            "OfflineImageUrl": u["offline_image_url"],
            "Description": u["description"],
            "CreatedAt": u["created_at"],
            "UserType": u["type"],
            "BroadcasterType": u["broadcaster_type"],
            "Game": ch["game_name"],
            "GameId": ch["game_id"],
            "ChannelTitle": ch["title"],
            "Tags": ch["tags"],
        }))
    }

    pub async fn shoutout(&self, login: &str) -> Result<()> {
        let b = self.broadcaster_id()?;
        let u = self
            .user_by_login(login)
            .await?
            .ok_or_else(|| anyhow!("Kanal {login} nicht gefunden"))?;
        let to = u["id"].as_str().unwrap_or_default().to_string();
        self.helix(
            Role::Broadcaster,
            Method::POST,
            "/chat/shoutouts",
            &[
                ("from_broadcaster_id", b.clone()),
                ("to_broadcaster_id", to),
                ("moderator_id", b),
            ],
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn announce(&self, message: &str, color: Option<&str>) -> Result<()> {
        let b = self.broadcaster_id()?;
        let mut body = json!({ "message": message });
        if let Some(c) = color.filter(|c| !c.is_empty()) {
            body["color"] = json!(c.to_lowercase());
        }
        self.helix(
            Role::Broadcaster,
            Method::POST,
            "/chat/announcements",
            &[("broadcaster_id", b.clone()), ("moderator_id", b)],
            Some(&body),
        )
        .await?;
        Ok(())
    }

    pub async fn update_channel(
        &self,
        title: Option<&str>,
        game: Option<&str>,
        tags: Option<&[String]>,
    ) -> Result<()> {
        let b = self.broadcaster_id()?;
        let mut body = json!({});
        if let Some(t) = tags {
            // Twitch: höchstens 10 Tags, je bis 25 Zeichen, nur Buchstaben und Ziffern
            let t: Vec<String> = t
                .iter()
                .map(|x| {
                    x.chars()
                        .filter(|c| c.is_alphanumeric())
                        .take(25)
                        .collect::<String>()
                })
                .filter(|x| !x.is_empty())
                .take(10)
                .collect();
            body["tags"] = json!(t);
        }
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            body["title"] = json!(t);
        }
        if let Some(g) = game.filter(|g| !g.is_empty()) {
            let res = self
                .helix(
                    Role::Broadcaster,
                    Method::GET,
                    "/games",
                    &[("name", g.to_string())],
                    None,
                )
                .await?;
            let id = match res["data"][0]["id"].as_str() {
                Some(id) => id.to_string(),
                None => {
                    // nicht exakt gefunden: Suche nehmen (z. B. andere Schreibweise)
                    let s = self
                        .helix(
                            Role::Broadcaster,
                            Method::GET,
                            "/search/categories",
                            &[("query", g.to_string()), ("first", "1".into())],
                            None,
                        )
                        .await?;
                    s["data"][0]["id"]
                        .as_str()
                        .ok_or_else(|| anyhow!("Spiel „{g}“ nicht gefunden"))?
                        .to_string()
                }
            };
            body["game_id"] = json!(id);
        }
        self.helix(
            Role::Broadcaster,
            Method::PATCH,
            "/channels",
            &[("broadcaster_id", b)],
            Some(&body),
        )
        .await?;
        Ok(())
    }

    /// Titel, Spiel und Tags des eigenen Kanals.
    pub async fn channel_info(&self) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let r = self
            .helix(
                Role::Broadcaster,
                Method::GET,
                "/channels",
                &[("broadcaster_id", b)],
                None,
            )
            .await?;
        let d = &r["data"][0];
        Ok(json!({
            "title": d["title"],
            "game": d["game_name"],
            "tags": d["tags"],
        }))
    }

    /// Kategorien/Spiele suchen (für Vorschläge).
    pub async fn search_categories(&self, query: &str) -> Result<Value> {
        let r = self
            .helix(
                Role::Broadcaster,
                Method::GET,
                "/search/categories",
                &[("query", query.to_string()), ("first", "10".into())],
                None,
            )
            .await?;
        let namen: Vec<Value> = r["data"]
            .as_array()
            .map(|a| a.iter().map(|x| x["name"].clone()).collect())
            .unwrap_or_default();
        Ok(json!(namen))
    }
}
