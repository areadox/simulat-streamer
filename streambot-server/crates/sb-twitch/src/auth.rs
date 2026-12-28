//! Anmeldung bei Twitch über den Device-Code-Flow (ohne Browser auf dem Server)
//! und automatisches Erneuern der Tokens.

use crate::Twitch;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

pub const BROADCASTER_SCOPES: &[&str] = &[
    "user:read:chat",
    "user:write:chat",
    "user:bot",
    "channel:bot",
    "moderator:read:followers",
    "moderator:read:chatters",
    "moderator:manage:shoutouts",
    "moderator:manage:announcements",
    "bits:read",
    "channel:read:subscriptions",
    "channel:read:redemptions",
    "channel:manage:redemptions",
    "channel:manage:broadcast",
    "channel:read:polls",
    "channel:manage:polls",
    "channel:read:predictions",
    "channel:manage:predictions",
    "channel:read:hype_train",
    "channel:read:ads",
    "channel:edit:commercial",
    "channel:read:goals",
    "channel:moderate",
    "moderation:read",
    "moderator:manage:banned_users",
    "moderator:manage:chat_messages",
    "moderator:manage:chat_settings",
    "channel:manage:vips",
    "channel:manage:moderators",
    "channel:manage:raids",
    "channel:manage:schedule",
    "clips:edit",
];

pub const BOT_SCOPES: &[&str] = &["user:read:chat", "user:write:chat", "user:bot"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Broadcaster,
    Bot,
}

impl Role {
    pub fn key(self) -> &'static str {
        match self {
            Role::Broadcaster => "twitch.account.broadcaster",
            Role::Bot => "twitch.account.bot",
        }
    }
    pub fn scopes(self) -> &'static [&'static str] {
        match self {
            Role::Broadcaster => BROADCASTER_SCOPES,
            Role::Bot => BOT_SCOPES,
        }
    }
    pub fn parse(s: &str) -> Result<Role> {
        match s.to_lowercase().as_str() {
            "" | "broadcaster" => Ok(Role::Broadcaster),
            "bot" => Ok(Role::Bot),
            other => bail!("Unbekannte Rolle {other} (broadcaster oder bot)"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub access_token: String,
    pub refresh_token: String,
    /// Unix-Zeit in Sekunden
    pub expires_at: i64,
    pub user_id: String,
    pub login: String,
    pub display_name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
}

impl Account {
    pub fn public(&self) -> Value {
        json!({ "id": self.user_id, "login": self.login, "name": self.display_name, "displayName": self.display_name, "scopes": self.scopes })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingLogin {
    pub role: Role,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_at: i64,
}

#[derive(Deserialize)]
struct DeviceResp {
    device_code: String,
    expires_in: i64,
    interval: u64,
    user_code: String,
    verification_uri: String,
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
    #[serde(default)]
    scope: Vec<String>,
}

impl Twitch {
    fn base_form(&self) -> Vec<(&'static str, String)> {
        let mut f = vec![("client_id", self.client_id.clone())];
        if !self.client_secret.is_empty() {
            f.push(("client_secret", self.client_secret.clone()));
        }
        f
    }

    /// Startet die Anmeldung: liefert den Code, den man unter twitch.tv/activate eingibt.
    pub async fn start_login(self: &Arc<Self>, role: Role) -> Result<PendingLogin> {
        if self.client_id.is_empty() {
            bail!("TWITCH_CLIENT_ID ist nicht gesetzt (siehe Anleitung)");
        }
        let mut form = vec![
            ("client_id", self.client_id.clone()),
            ("scopes", role.scopes().join(" ")),
        ];
        if !self.client_secret.is_empty() {
            form.push(("client_secret", self.client_secret.clone()));
        }
        let resp = self
            .core
            .http
            .post("https://id.twitch.tv/oauth2/device")
            .form(&form)
            .send()
            .await?;
        if !resp.status().is_success() {
            bail!(
                "Twitch lehnt die Anmeldung ab: {}",
                resp.text().await.unwrap_or_default()
            );
        }
        let d: DeviceResp = resp.json().await?;
        let pending = PendingLogin {
            role,
            user_code: d.user_code.clone(),
            verification_uri: d.verification_uri.clone(),
            expires_at: chrono::Utc::now().timestamp() + d.expires_in,
        };
        *self.pending.lock() = Some(pending.clone());
        self.publish_status();

        let me = self.clone();
        tokio::spawn(async move {
            let res = me.poll_device(role, d).await;
            *me.pending.lock() = None;
            match res {
                Ok(acc) => {
                    tracing::info!("Twitch: als {} ({:?}) angemeldet", acc.display_name, role)
                }
                Err(e) => tracing::warn!("Twitch-Anmeldung abgebrochen: {e:#}"),
            }
            me.publish_status();
        });
        Ok(pending)
    }

    async fn poll_device(self: &Arc<Self>, role: Role, d: DeviceResp) -> Result<Account> {
        let deadline = chrono::Utc::now().timestamp() + d.expires_in;
        let mut interval = d.interval.max(1);
        let scopes = role.scopes().join(" ");
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
            if chrono::Utc::now().timestamp() > deadline {
                bail!("Code abgelaufen");
            }
            let mut form = self.base_form();
            form.push(("scopes", scopes.clone()));
            form.push(("device_code", d.device_code.clone()));
            form.push((
                "grant_type",
                "urn:ietf:params:oauth:grant-type:device_code".into(),
            ));
            let resp = self
                .core
                .http
                .post("https://id.twitch.tv/oauth2/token")
                .form(&form)
                .send()
                .await?;
            if resp.status().is_success() {
                let t: TokenResp = resp.json().await?;
                return self.finish_login(role, t).await;
            }
            let body: Value = resp.json().await.unwrap_or_default();
            match body["message"].as_str().unwrap_or("") {
                "authorization_pending" => continue,
                "slow_down" => interval += 5,
                other => bail!("Twitch: {other}"),
            }
        }
    }

    async fn finish_login(self: &Arc<Self>, role: Role, t: TokenResp) -> Result<Account> {
        let me: Value = self
            .core
            .http
            .get("https://api.twitch.tv/helix/users")
            .header("Client-Id", &self.client_id)
            .bearer_auth(&t.access_token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let u = &me["data"][0];
        let acc = Account {
            access_token: t.access_token,
            refresh_token: t.refresh_token.unwrap_or_default(),
            expires_at: chrono::Utc::now().timestamp() + t.expires_in,
            user_id: u["id"].as_str().unwrap_or_default().into(),
            login: u["login"].as_str().unwrap_or_default().into(),
            display_name: u["display_name"].as_str().unwrap_or_default().into(),
            scopes: t.scope,
        };
        self.save_account(role, Some(acc.clone()))?;
        if role == Role::Broadcaster {
            self.restart_eventsub.notify_one();
        }
        Ok(acc)
    }

    pub fn save_account(&self, role: Role, acc: Option<Account>) -> Result<()> {
        match &acc {
            Some(a) => self.core.store.set_setting(role.key(), a)?,
            None => self.core.store.delete_setting(role.key())?,
        }
        self.accounts.write().insert(role, acc);
        self.publish_status();
        Ok(())
    }

    pub fn account(&self, role: Role) -> Option<Account> {
        self.accounts.read().get(&role).cloned().flatten()
    }

    /// Gültiges Token holen und bei Bedarf erneuern.
    pub async fn token(&self, role: Role, force_refresh: bool) -> Result<Account> {
        let _guard = self.refresh_lock.lock().await;
        let acc = self
            .account(role)
            .ok_or_else(|| anyhow!("Twitch-Konto ({role:?}) ist nicht verbunden"))?;
        if !force_refresh && acc.expires_at - chrono::Utc::now().timestamp() > 300 {
            return Ok(acc);
        }
        if acc.refresh_token.is_empty() {
            bail!("Kein Refresh-Token – bitte neu anmelden");
        }
        let mut form = self.base_form();
        form.push(("grant_type", "refresh_token".into()));
        form.push(("refresh_token", acc.refresh_token.clone()));
        let resp = self
            .core
            .http
            .post("https://id.twitch.tv/oauth2/token")
            .form(&form)
            .send()
            .await?;
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            tracing::warn!("Twitch-Token ({role:?}) konnte nicht erneuert werden: {text}");
            bail!("Token abgelaufen – bitte in der Weboberfläche neu anmelden");
        }
        let t: TokenResp = resp.json().await.context("Token-Antwort")?;
        let mut acc = acc;
        acc.access_token = t.access_token;
        if let Some(r) = t.refresh_token {
            acc.refresh_token = r;
        }
        acc.expires_at = chrono::Utc::now().timestamp() + t.expires_in;
        if !t.scope.is_empty() {
            acc.scopes = t.scope;
        }
        self.save_account(role, Some(acc.clone()))?;
        tracing::debug!("Twitch-Token ({role:?}) erneuert");
        Ok(acc)
    }

    /// Twitch verlangt, Tokens stündlich zu prüfen.
    pub fn spawn_validator(self: &Arc<Self>) {
        let me = self.clone();
        self.core.spawn_task(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(45 * 60));
            loop {
                tick.tick().await;
                for role in [Role::Broadcaster, Role::Bot] {
                    let Some(acc) = me.account(role) else {
                        continue;
                    };
                    let resp = me
                        .core
                        .http
                        .get("https://id.twitch.tv/oauth2/validate")
                        .header("Authorization", format!("OAuth {}", acc.access_token))
                        .send()
                        .await;
                    if let Ok(r) = resp
                        && r.status() == reqwest::StatusCode::UNAUTHORIZED
                    {
                        let _ = me.token(role, true).await;
                    }
                }
            }
        });
    }
}
