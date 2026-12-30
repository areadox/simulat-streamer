//! Einstellungen (gespeichert unter `community` in den Einstellungen der Instanz).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CommunityConfig {
    pub points: PointsConfig,
    pub quotes: QuotesConfig,
    pub discord: DiscordConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PointsConfig {
    pub enabled: bool,
    /// Name der Punkte im Chat, z. B. „Punkte“ oder „Kekse“
    pub name: String,
    /// nur während des Streams sammeln
    pub only_live: bool,
    pub per_message: i64,
    /// Sekunden, bis eine Nachricht wieder Punkte gibt
    pub message_cooldown: i64,
    /// Punkte fürs Dabeisein, alle `interval_minutes`
    pub per_interval: i64,
    pub interval_minutes: i64,
    /// ohne Chatterliste von Twitch: als anwesend gilt, wer in den letzten X Minuten geschrieben hat
    pub active_minutes: i64,
    pub bonus_follow: i64,
    pub bonus_sub: i64,
    pub bonus_gift_sub: i64,
    pub bonus_cheer_per_100: i64,
    pub bonus_raid: i64,
    /// Punkte pro 1 €/$ bei Spenden (StreamElements, Streamlabs, Ko-fi, PayPal), 0 = aus
    pub bonus_donation_per_unit: i64,
    pub command_points: String,
    pub command_top: String,
    pub top_count: i64,
    pub reply_points: String,
    pub reply_top: String,
}

impl Default for PointsConfig {
    fn default() -> Self {
        PointsConfig {
            enabled: true,
            name: "Punkte".into(),
            only_live: true,
            per_message: 1,
            message_cooldown: 60,
            per_interval: 5,
            interval_minutes: 5,
            active_minutes: 15,
            bonus_follow: 50,
            bonus_sub: 200,
            bonus_gift_sub: 100,
            bonus_cheer_per_100: 10,
            bonus_raid: 100,
            bonus_donation_per_unit: 0,
            command_points: "!punkte".into(),
            command_top: "!top".into(),
            top_count: 5,
            reply_points: "@{user} hat {punkte} {name} (Platz {platz}, {stunden} Std. dabei)"
                .into(),
            reply_top: "Top {anzahl}: {liste}".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuotesConfig {
    pub enabled: bool,
    pub command: String,
    /// ab welcher Rolle Zitate hinzufügen/löschen: 1 alle, 2 VIP, 3 Mod, 4 nur Kanal
    pub edit_role: i64,
    pub cooldown: i64,
    pub reply_quote: String,
    pub reply_added: String,
}

impl Default for QuotesConfig {
    fn default() -> Self {
        QuotesConfig {
            enabled: true,
            command: "!zitat".into(),
            edit_role: 3,
            cooldown: 10,
            reply_quote: "Zitat #{id}: „{text}“ – {autor} ({datum})".into(),
            reply_added: "Zitat #{id} gespeichert: „{text}“".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct DiscordConfig {
    pub webhooks: Vec<Webhook>,
    pub live: LiveNotify,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Webhook {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LiveNotify {
    pub enabled: bool,
    /// Name des Webhooks (leer = erster)
    pub webhook: String,
    pub message: String,
    /// Karte mit Titel, Spiel und Vorschaubild
    pub embed: bool,
    /// Meldung beim Streamende auf „vorbei“ ändern
    pub ende_aendern: bool,
    /// Text nach dem Stream ({name} {titel} {spiel} {url} {login} {dauer})
    pub ende_text: String,
}

impl Default for LiveNotify {
    fn default() -> Self {
        LiveNotify {
            enabled: false,
            webhook: String::new(),
            message: "{name} ist jetzt live: {titel} {url}".into(),
            embed: true,
            ende_aendern: true,
            ende_text: "{name} war live: {titel} ({dauer}). Danke fürs Zuschauen!".into(),
        }
    }
}
