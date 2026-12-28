//! Chat und Ereignisse von YouTube und Kick.
//!
//! - YouTube: der Server fragt selbst nach (`liveChatMessages.streamList`, als Ersatz `list`),
//!   sobald ein Livestream läuft. Ein Aufruf kostet 5 von 10.000 Einheiten am Tag, siehe [`pause`].
//! - Kick: schickt Ereignisse nur als Webhook an eine öffentliche https-Adresse
//!   (`/kick/<schlüssel>` auf dem Webhook-Port, wie Ko-fi). Jede Nachricht ist signiert.
//! - Schreiben geht bei beiden ohne öffentliche Adresse.
//!
//! Aus beidem werden Ereignisse wie bei Streamer.bot (`YouTube.Message`, `Kick.ChatMessage` …).
//! `userName` bekommt den Zusatz `@youtube` bzw. `@kick`: Namen sind nur pro Plattform eindeutig,
//! sonst könnte jemand mit dem Namen eines Twitch-Zuschauers dessen Punkte ausgeben.

use crate::streaminfo::{HttpFehler, KICK_LOESCHEN, KICK_TIMEOUT, StreamInfo};
use anyhow::{Result, anyhow, bail};
use base64::Engine as _;
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use sb_core::{Args, CoreRef, Event};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

pub const KEY: &str = "chatPlattformen";
/// YouTube erlaubt 10.000 Einheiten am Tag; etwas bleibt für Titel, Zähler und Antworten
const YT_BUDGET: i64 = 8_500;
const YT_KOSTEN: i64 = 5;
const YT_MAX_ZEICHEN: usize = 200;
const KICK_MAX_ZEICHEN: usize = 500;
/// Was der Server bei Kick abonniert
const KICK_EREIGNISSE: [&str; 10] = [
    "chat.message.sent",
    "channel.followed",
    "channel.subscription.new",
    "channel.subscription.renewal",
    "channel.subscription.gifts",
    "channel.reward.redemption.updated",
    "livestream.status.updated",
    "moderation.banned",
    "kicks.gifted",
    "livestream.metadata.updated",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Einstellungen {
    pub youtube: bool,
    pub kick: bool,
    /// Geheimer Teil der Webhook-Adresse
    pub kick_schluessel: String,
    /// Verbrauchte YouTube-Einheiten am Tag `yt_tag` (Pazifik-Zeit)
    pub yt_tag: String,
    pub yt_einheiten: i64,
}

impl Default for Einstellungen {
    fn default() -> Self {
        Einstellungen {
            youtube: true,
            kick: true,
            kick_schluessel: String::new(),
            yt_tag: String::new(),
            yt_einheiten: 0,
        }
    }
}

#[derive(Default)]
struct Zustand {
    yt: String,
    yt_fehler: String,
    yt_chat: Option<String>,
    kick_fehler: String,
    kick_abos: HashSet<String>,
    kick_zuletzt: Option<DateTime<Utc>>,
    /// zuletzt vom Server geschriebene Texte, um das eigene Echo zu erkennen
    gesendet: VecDeque<(Instant, &'static str, String)>,
    /// schon verarbeitete Webhook-IDs (Kick schickt bei Fehlern noch einmal)
    gesehen: VecDeque<String>,
    kick_pem: Option<(Instant, String)>,
    /// Die Kick-App hat keinen Bot: seit wann und mit welcher Benutzer-ID stattdessen geschrieben wird
    kick_ich: Option<(Instant, i64)>,
}

pub struct Chat {
    core: CoreRef,
    info: Arc<StreamInfo>,
    /// ohne Gesamt-Zeitlimit, denn der YouTube-Chat bleibt länger offen
    http: reqwest::Client,
    z: Mutex<Zustand>,
    yt_wecken: Notify,
    kick_wecken: Notify,
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

/// Tag, nach dem YouTube das Kontingent zählt (Mitternacht Pazifik-Zeit). Im Sommer eine Stunde
/// daneben, dann beginnt unser Zähler etwas später neu als der echte.
fn yt_tag() -> String {
    (Utc::now() - chrono::Duration::hours(8))
        .format("%Y-%m-%d")
        .to_string()
}

/// Zusätzliche Pause zwischen zwei Abfragen, damit das Tageskontingent für lange Streams reicht.
/// Eine Abfrage bleibt etwa 10 Sekunden offen, ohne Pause reicht das Kontingent rund 5 Stunden.
fn pause(verbraucht: i64) -> Duration {
    Duration::from_secs(match verbraucht {
        x if x < 4_500 => 0,
        x if x < 6_500 => 8,
        x if x < 7_800 => 20,
        _ => 45,
    })
}

/// Zerlegt die Antwort von YouTube (`[{…},\n{…}]`, Stück für Stück) in einzelne Objekte.
#[derive(Default)]
struct Zerleger {
    puffer: Vec<u8>,
    tiefe: usize,
    text: bool,
    escape: bool,
}

impl Zerleger {
    fn dazu(&mut self, daten: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        for &b in daten {
            if self.tiefe == 0 && b != b'{' {
                continue; // [ ] , und Leerraum zwischen den Objekten
            }
            self.puffer.push(b);
            if self.text {
                match b {
                    _ if self.escape => self.escape = false,
                    b'\\' => self.escape = true,
                    b'"' => self.text = false,
                    _ => {}
                }
                continue;
            }
            match b {
                b'"' => self.text = true,
                b'{' => self.tiefe += 1,
                b'}' => {
                    self.tiefe -= 1;
                    if self.tiefe == 0 {
                        if let Ok(v) = serde_json::from_slice(&self.puffer) {
                            out.push(v);
                        }
                        self.puffer.clear();
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Text in Stücke teilen, möglichst an Leerzeichen (höchstens drei Nachrichten).
fn teilen(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest: Vec<char> = text.trim().chars().collect();
    while !rest.is_empty() && out.len() < 3 {
        if rest.len() <= max {
            out.push(rest.iter().collect());
            break;
        }
        let schnitt = rest[..max]
            .iter()
            .rposition(|c| c.is_whitespace())
            .filter(|p| *p > max / 2)
            .unwrap_or(max);
        out.push(
            rest[..schnitt]
                .iter()
                .collect::<String>()
                .trim()
                .to_string(),
        );
        rest = rest[schnitt..]
            .iter()
            .skip_while(|c| c.is_whitespace())
            .copied()
            .collect();
    }
    out
}

/// Vergleichsform für das eigene Echo (Plattformen ändern gern Leerzeichen)
fn echo_form(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------- Übersetzen in Ereignisse ----------

struct Wer {
    name: String,
    /// eindeutiger Name auf der Plattform, ohne Zusatz
    login: String,
    id: String,
    bild: String,
    kanal: bool,
    mod_: bool,
    vip: bool,
    abo: bool,
    farbe: String,
}

impl Wer {
    fn rolle(&self) -> i64 {
        if self.kanal {
            4
        } else if self.mod_ {
            3
        } else if self.vip {
            2
        } else {
            1
        }
    }

    fn args(&self, plattform: &str) -> Args {
        let mut a = Args::new();
        let login = self
            .login
            .trim_start_matches('@')
            .to_lowercase()
            .replace(char::is_whitespace, "");
        a.insert("user".into(), json!(self.name));
        a.insert("userName".into(), json!(format!("{login}@{plattform}")));
        a.insert("userId".into(), json!(self.id));
        a.insert("userAvatar".into(), json!(self.bild));
        a.insert("chatPlattform".into(), json!(plattform));
        a
    }
}

fn mit(mut a: Args, dazu: Args) -> Args {
    a.extend(dazu);
    a
}

/// Chatnachricht im selben Aufbau wie `Twitch.ChatMessage`
fn nachricht(
    quelle: &str,
    kind: &str,
    w: &Wer,
    id: &str,
    text: &str,
    teile: Value,
    dazu: Args,
) -> Event {
    let plattform = quelle.to_lowercase();
    let mut a = mit(
        w.args(&plattform),
        sb_core::args! {
            "message" => text, "rawInput" => text, "msgId" => id, "color" => w.farbe,
            "role" => w.rolle(), "isBroadcaster" => w.kanal, "isModerator" => w.mod_,
            "isVip" => w.vip, "isSubscribed" => w.abo,
        },
    );
    a.extend(dazu.clone());
    let login = a["userName"].clone();
    let data = json!({
        "message": {
            "msgId": id, "userId": w.id, "username": login, "displayName": w.name, "message": text,
            "role": w.rolle(), "subscriber": w.abo, "color": w.farbe, "fragments": teile,
            "isModerator": w.mod_, "isVip": w.vip, "isBroadcaster": w.kanal,
        },
        "user": { "id": w.id, "login": login, "name": w.name, "display_name": w.name, "role": w.rolle(),
                  "subscribed": w.abo, "color": w.farbe, "profileImageUrl": w.bild, "type": plattform },
        "text": text,
    });
    let mut data = data;
    for (k, v) in dazu {
        data[k] = v;
    }
    Event::new(quelle, kind, a).with_data(data)
}

fn yt_wer(v: &Value) -> Wer {
    let a = &v["authorDetails"];
    let ja = |k: &str| a[k].as_bool().unwrap_or(false);
    let name = s(&a["displayName"]);
    Wer {
        login: name.clone(),
        name: name.trim_start_matches('@').to_string(),
        id: s(&a["channelId"]),
        bild: s(&a["profileImageUrl"]),
        kanal: ja("isChatOwner"),
        mod_: ja("isChatModerator"),
        vip: false,
        abo: ja("isChatSponsor"),
        farbe: String::new(),
    }
}

fn geld(d: &Value) -> Args {
    let betrag = d["amountMicros"]
        .as_str()
        .and_then(|x| x.parse::<f64>().ok())
        .or(d["amountMicros"].as_f64())
        .unwrap_or(0.0)
        / 1_000_000.0;
    sb_core::args! {
        "amount" => betrag, "currency" => d["currency"], "currencyCode" => d["currency"],
        "formattedAmount" => d["amountDisplayString"], "tier" => d["tier"],
    }
}

/// Ein Eintrag aus dem YouTube-Livechat
pub fn youtube_ereignisse(v: &Value) -> Vec<Event> {
    let sn = &v["snippet"];
    let id = s(&v["id"]);
    let w = yt_wer(v);
    let basis = || w.args("youtube");
    let text_teile = |t: &str| json!([{ "type": "text", "text": t }]);
    let ev = |kind: &str, a: Args| vec![Event::new("YouTube", kind, a)];
    match s(&sn["type"]).as_str() {
        "textMessageEvent" => {
            let t = sn["textMessageDetails"]["messageText"]
                .as_str()
                .or(sn["displayMessage"].as_str())
                .unwrap_or("");
            vec![nachricht(
                "YouTube",
                "Message",
                &w,
                &id,
                t,
                text_teile(t),
                Args::new(),
            )]
        }
        "superChatEvent" | "superStickerEvent" => {
            let sticker = s(&sn["type"]) == "superStickerEvent";
            let d = &sn[if sticker {
                "superStickerDetails"
            } else {
                "superChatDetails"
            }];
            let t = if sticker {
                s(&d["superStickerMetadata"]["altText"])
            } else {
                s(&d["userComment"])
            };
            let art = if sticker { "SuperSticker" } else { "SuperChat" };
            vec![nachricht(
                "YouTube",
                art,
                &w,
                &id,
                &t,
                text_teile(&t),
                geld(d),
            )]
        }
        "newSponsorEvent" => {
            let d = &sn["newSponsorDetails"];
            ev(
                "NewSponsor",
                mit(
                    basis(),
                    sb_core::args! { "levelName" => d["memberLevelName"], "isUpgrade" => d["isUpgrade"].as_bool().unwrap_or(false) },
                ),
            )
        }
        "memberMilestoneChatEvent" => {
            let d = &sn["memberMilestoneChatDetails"];
            ev(
                "MemberMileStone",
                mit(
                    basis(),
                    sb_core::args! { "months" => d["memberMonth"], "cumulative" => d["memberMonth"], "levelName" => d["memberLevelName"], "message" => s(&d["userComment"]) },
                ),
            )
        }
        "membershipGiftingEvent" => {
            let d = &sn["membershipGiftingDetails"];
            ev(
                "MembershipGift",
                mit(
                    basis(),
                    sb_core::args! { "gifts" => d["giftMembershipsCount"].as_i64().unwrap_or(1), "levelName" => d["giftMembershipsLevelName"] },
                ),
            )
        }
        "giftMembershipReceivedEvent" => {
            let d = &sn["giftMembershipReceivedDetails"];
            ev(
                "GiftMembershipReceived",
                mit(
                    basis(),
                    sb_core::args! { "levelName" => d["memberLevelName"], "gifterId" => d["gifterChannelId"] },
                ),
            )
        }
        "giftEvent" => {
            let d = &sn["giftDetails"];
            ev(
                "JewelsGifted",
                mit(
                    basis(),
                    sb_core::args! { "jewels" => d["jewelsAmount"], "giftName" => d["giftName"], "combo" => d["comboCount"] },
                ),
            )
        }
        "messageDeletedEvent" | "messageRetractedEvent" => {
            let weg = s(&sn["messageDeletedDetails"]["deletedMessageId"]);
            let weg = if weg.is_empty() {
                s(&sn["messageRetractedDetails"]["retractedMessageId"])
            } else {
                weg
            };
            ev(
                "MessageDeleted",
                sb_core::args! { "msgId" => weg, "messageId" => weg },
            )
        }
        "userBannedEvent" => {
            let d = &sn["userBannedDetails"];
            let u = &d["bannedUserDetails"];
            let g = Wer {
                name: s(&u["displayName"]).trim_start_matches('@').to_string(),
                login: s(&u["displayName"]),
                id: s(&u["channelId"]),
                bild: s(&u["profileImageUrl"]),
                kanal: false,
                mod_: false,
                vip: false,
                abo: false,
                farbe: String::new(),
            };
            let kurz = s(&d["banType"]) == "temporary";
            ev(
                if kurz { "UserTimedOut" } else { "UserBanned" },
                mit(
                    g.args("youtube"),
                    sb_core::args! { "duration" => d["banDurationSeconds"], "moderator" => w.name },
                ),
            )
        }
        _ => vec![],
    }
}

fn kick_wer(v: &Value, sender_id: &Value) -> Wer {
    let marken: Vec<String> = v["identity"]["badges"]
        .as_array()
        .map(|b| b.iter().map(|x| s(&x["type"]).to_lowercase()).collect())
        .unwrap_or_default();
    let hat = |m: &str| marken.iter().any(|x| x == m);
    let name = s(&v["username"]);
    let slug = s(&v["channel_slug"]);
    Wer {
        login: if slug.is_empty() { name.clone() } else { slug },
        name,
        id: s(&v["user_id"]),
        bild: s(&v["profile_picture"]),
        kanal: hat("broadcaster") || (!v["user_id"].is_null() && v["user_id"] == *sender_id),
        mod_: hat("moderator"),
        vip: hat("vip"),
        abo: hat("subscriber") || hat("founder") || hat("og"),
        farbe: s(&v["identity"]["username_color"]),
    }
}

/// `[emote:123:NAME]` in Text und Emotes zerlegen. Gibt den lesbaren Text und die Teile zurück.
fn kick_teile(roh: &str) -> (String, Value) {
    let mut klar = String::new();
    let mut teile: Vec<Value> = Vec::new();
    let text = |t: &str, klar: &mut String, teile: &mut Vec<Value>| {
        if !t.is_empty() {
            klar.push_str(t);
            teile.push(json!({ "type": "text", "text": t }));
        }
    };
    let mut rest = roh;
    while let Some(a) = rest.find("[emote:") {
        let Some(e) = rest[a..].find(']').map(|x| a + x) else {
            break;
        };
        let mut z = rest[a + 7..e].splitn(2, ':');
        let (id, name) = (z.next().unwrap_or(""), z.next().unwrap_or(""));
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            text(&rest[..=e], &mut klar, &mut teile);
        } else {
            text(&rest[..a], &mut klar, &mut teile);
            klar.push_str(name);
            teile.push(json!({ "type": "emote", "text": name, "emote": { "id": id } }));
        }
        rest = &rest[e + 1..];
    }
    text(rest, &mut klar, &mut teile);
    (klar, Value::Array(teile))
}

/// Ein Webhook von Kick
pub fn kick_ereignisse(typ: &str, v: &Value) -> Vec<Event> {
    let kanal = &v["broadcaster"]["user_id"];
    let wer = |k: &str| kick_wer(&v[k], kanal);
    let ev = |kind: &str, a: Args| vec![Event::new("Kick", kind, a)];
    match typ {
        "chat.message.sent" => {
            let (text, teile) = kick_teile(v["content"].as_str().unwrap_or(""));
            let dazu = sb_core::args! { "isReply" => !v["replies_to"].is_null() };
            vec![nachricht(
                "Kick",
                "ChatMessage",
                &wer("sender"),
                &s(&v["message_id"]),
                &text,
                teile,
                dazu,
            )]
        }
        "channel.followed" => ev("Follow", wer("follower").args("kick")),
        "channel.subscription.new" => ev(
            "Subscription",
            mit(
                wer("subscriber").args("kick"),
                sb_core::args! { "cumulative" => v["duration"], "months" => v["duration"] },
            ),
        ),
        "channel.subscription.renewal" => ev(
            "Resubscription",
            mit(
                wer("subscriber").args("kick"),
                sb_core::args! { "cumulative" => v["duration"], "months" => v["duration"] },
            ),
        ),
        "channel.subscription.gifts" => {
            let anonym = v["gifter"]["is_anonymous"].as_bool().unwrap_or(false);
            let von = || {
                let mut a = if anonym {
                    sb_core::args! { "user" => "Anonym", "userName" => "anonym@kick", "userId" => "", "chatPlattform" => "kick" }
                } else {
                    wer("gifter").args("kick")
                };
                a.insert("anonymous".into(), json!(anonym));
                a
            };
            let liste = v["giftees"].as_array().cloned().unwrap_or_default();
            let bombe = liste.len() > 1;
            let mut out = Vec::new();
            if bombe {
                out.push(Event::new(
                    "Kick",
                    "MassGiftSubscription",
                    mit(von(), sb_core::args! { "gifts" => liste.len() }),
                ));
            }
            for g in &liste {
                let e = kick_wer(g, kanal);
                out.push(Event::new(
                    "Kick",
                    "GiftSubscription",
                    mit(
                        von(),
                        sb_core::args! { "recipientUser" => e.name, "recipientUserId" => e.id, "fromSubBomb" => bombe },
                    ),
                ));
            }
            out
        }
        "channel.reward.redemption.updated" => {
            // jede Einlösung nur einmal melden: automatisch angenommene kommen gleich als „accepted“
            let r = &v["reward"];
            ev(
                "RewardRedemption",
                mit(
                    wer("redeemer").args("kick"),
                    sb_core::args! {
                        "rewardId" => r["id"], "rewardName" => r["title"], "rewardCost" => r["cost"],
                        "redemptionId" => v["id"], "redemptionStatus" => v["status"],
                        "rawInput" => s(&v["user_input"]), "message" => s(&v["user_input"]),
                    },
                ),
            )
        }
        "livestream.status.updated" => {
            let an = v["is_live"].as_bool().unwrap_or(false);
            ev(
                if an { "StreamOnline" } else { "StreamOffline" },
                sb_core::args! { "title" => v["title"], "startedAt" => v["started_at"], "endedAt" => v["ended_at"], "chatPlattform" => "kick" },
            )
        }
        "livestream.metadata.updated" => {
            let m = &v["metadata"];
            ev(
                "ChannelUpdate",
                sb_core::args! { "title" => m["title"], "game" => m["category"]["name"], "gameId" => m["category"]["id"], "chatPlattform" => "kick" },
            )
        }
        "moderation.banned" => {
            let m = &v["metadata"];
            let zeit = |k: &str| DateTime::parse_from_rfc3339(m[k].as_str()?).ok();
            let mut a = mit(
                wer("banned_user").args("kick"),
                sb_core::args! { "reason" => s(&m["reason"]), "moderator" => s(&v["moderator"]["username"]) },
            );
            match (zeit("created_at"), zeit("expires_at")) {
                (Some(von), Some(bis)) => {
                    a.insert("duration".into(), json!((bis - von).num_seconds().max(1)));
                    ev("UserTimedOut", a)
                }
                _ => ev("UserBanned", a),
            }
        }
        "kicks.gifted" => {
            let g = &v["gift"];
            ev(
                "KicksGifted",
                mit(
                    wer("sender").args("kick"),
                    sb_core::args! { "kicks" => g["amount"], "giftName" => g["name"], "message" => s(&g["message"]) },
                ),
            )
        }
        _ => vec![],
    }
}

/// Prüft die Signatur eines Kick-Webhooks (RSA PKCS#1 v1.5 mit SHA-256).
fn signatur_ok(pem: &str, id: &str, zeit: &str, body: &[u8], signatur: &str) -> bool {
    use rsa::pkcs8::DecodePublicKey;
    let Ok(key) = rsa::PublicKey::from_public_key_pem(pem.trim()) else {
        return false;
    };
    let Ok(sig) = base64::engine::general_purpose::STANDARD.decode(signatur.trim()) else {
        return false;
    };
    let mut h = Sha256::new();
    h.update(format!("{id}.{zeit}."));
    h.update(body);
    key.verify(
        rsa::Pkcs1v15Sign::new::<rsa::sha2::Sha256>(),
        &h.finalize(),
        &sig,
    )
    .is_ok()
}

enum Ende {
    /// Stream ist vorbei
    Vorbei,
    /// Tageskontingent aufgebraucht
    Kontingent,
}

impl Chat {
    fn einst(&self) -> Einstellungen {
        self.core.store.setting(KEY).unwrap_or_default()
    }

    fn aendern(&self, f: impl FnOnce(&mut Einstellungen)) -> Result<Einstellungen> {
        let mut e = self.einst();
        f(&mut e);
        self.core.store.set_setting(KEY, &e)?;
        Ok(e)
    }

    /// Merkt sich verbrauchte YouTube-Einheiten und gibt die Summe des Tages zurück.
    fn yt_verbrauch(&self, einheiten: i64) -> i64 {
        let tag = yt_tag();
        self.aendern(|e| {
            if e.yt_tag != tag {
                e.yt_tag = tag;
                e.yt_einheiten = 0;
            }
            e.yt_einheiten += einheiten;
        })
        .map(|e| e.yt_einheiten)
        .unwrap_or(0)
    }

    fn yt_zustand(&self, text: &str, fehler: &str) {
        let mut z = self.z.lock();
        z.yt = text.into();
        z.yt_fehler = fehler.into();
    }

    /// Hat der Server diesen Text gerade selbst geschrieben?
    fn eigenes_echo(&self, plattform: &str, text: &str) -> bool {
        let t = echo_form(text);
        let mut z = self.z.lock();
        z.gesendet
            .retain(|(w, _, _)| w.elapsed() < Duration::from_secs(60));
        match z
            .gesendet
            .iter()
            .position(|(_, p, x)| *p == plattform && *x == t)
        {
            Some(i) => {
                z.gesendet.remove(i);
                true
            }
            None => false,
        }
    }

    fn melden(&self, mut ev: Event) {
        let plattform = ev.source.to_lowercase();
        if matches!(ev.kind.as_str(), "Message" | "ChatMessage") {
            let text = ev.args.get("message").map(s).unwrap_or_default();
            // Antworten des Servers sollen keine Befehle auslösen und keine Punkte bringen
            if self.eigenes_echo(&plattform, &text) {
                ev.args.insert("vomServer".into(), json!(true));
                ev.data["vomServer"] = json!(true);
            }
        }
        self.core.bus.publish(ev);
    }

    // ---------- Schreiben ----------

    async fn senden(&self, plattform: &str, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            bail!("Die Nachricht ist leer");
        }
        let (name, max) = match plattform {
            "youtube" => ("youtube", YT_MAX_ZEICHEN),
            _ => ("kick", KICK_MAX_ZEICHEN),
        };
        for teil in teilen(text, max) {
            // vorher merken: das Echo kann schneller sein als die Antwort
            self.z
                .lock()
                .gesendet
                .push_back((Instant::now(), name, echo_form(&teil)));
            let r = if name == "youtube" {
                self.yt_senden(&teil).await
            } else {
                self.kick_senden(&teil).await
            };
            if let Err(e) = r {
                self.eigenes_echo(name, &teil);
                return Err(e);
            }
        }
        Ok(())
    }

    async fn yt_senden(&self, text: &str) -> Result<()> {
        let chat = self
            .z
            .lock()
            .yt_chat
            .clone()
            .ok_or_else(|| anyhow!("Auf YouTube läuft gerade kein Livestream mit Chat"))?;
        let token = self.info.yt_token().await?;
        self.yt_verbrauch(20);
        self.info
            .json(
                self.info
                    .http
                    .post(format!("{}/liveChat/messages", self.info.yt_api))
                    .query(&[("part", "snippet")])
                    .bearer_auth(token)
                    .json(
                        &json!({ "snippet": { "liveChatId": chat, "type": "textMessageEvent",
                        "textMessageDetails": { "messageText": text } } }),
                    ),
                "YouTube-Chat",
            )
            .await?;
        Ok(())
    }

    /// Schreibt als Bot der Kick-App. Hat die App keinen Bot, lehnt Kick mit 404 oder 500 ab,
    /// dann schreibt der Server mit dem angemeldeten Konto.
    async fn kick_senden(&self, text: &str) -> Result<()> {
        self.kick_recht("chat:write")?;
        let ich = {
            let z = self.z.lock();
            z.kick_ich
                .filter(|(seit, _)| seit.elapsed() < Duration::from_secs(3600))
        };
        if let Some((_, id)) = ich {
            return self.kick_post(text, Some(id)).await;
        }
        let Err(e) = self.kick_post(text, None).await else {
            self.z.lock().kick_ich = None;
            return Ok(());
        };
        if !e
            .downcast_ref::<HttpFehler>()
            .is_some_and(|h| matches!(h.status, 404 | 500))
        {
            return Err(e);
        }
        tracing::info!("{e:#}: Kick-App ohne Bot, schreibe mit dem eigenen Konto");
        let id = self.kick_kanal().await?.ok_or(e)?;
        self.kick_post(text, Some(id)).await?;
        self.z.lock().kick_ich = Some((Instant::now(), id));
        Ok(())
    }

    /// `ich`: mit dem eigenen Konto (dessen ID) statt als Bot schreiben
    async fn kick_post(&self, text: &str, ich: Option<i64>) -> Result<()> {
        let token = self.info.kick_token().await?;
        let body = match ich {
            Some(id) => json!({ "content": text, "type": "user", "broadcaster_user_id": id }),
            // der Kanal ergibt sich beim Bot aus der Anmeldung
            None => json!({ "content": text, "type": "bot" }),
        };
        let v = self
            .info
            .json(
                self.info
                    .http
                    .post(format!("{}/v1/chat", self.info.kick_api))
                    .bearer_auth(token)
                    .json(&body),
                "Kick-Chat",
            )
            .await?;
        if v["data"]["is_sent"].as_bool() == Some(false) {
            bail!("Kick-Chat: Kick hat die Nachricht nicht angenommen");
        }
        Ok(())
    }

    /// Benutzer-ID des angemeldeten Kick-Kontos
    async fn kick_kanal(&self) -> Result<Option<i64>> {
        let token = self.info.kick_token().await?;
        let v = self
            .info
            .json(
                self.info
                    .http
                    .get(format!("{}/v1/users", self.info.kick_api))
                    .bearer_auth(token),
                "Kick-Benutzer",
            )
            .await?;
        Ok(v["data"][0]["user_id"].as_i64())
    }

    // ---------- Moderation ----------

    async fn loeschen(&self, plattform: &str, id: &str) -> Result<()> {
        if id.is_empty() {
            bail!("msgId fehlt");
        }
        if plattform == "youtube" {
            let token = self.info.yt_token().await?;
            self.yt_verbrauch(20);
            let r = self
                .info
                .http
                .delete(format!("{}/liveChat/messages", self.info.yt_api))
                .query(&[("id", id)])
                .bearer_auth(token);
            self.info.json(r, "YouTube-Chat").await?;
        } else {
            self.kick_moderieren(KICK_LOESCHEN)?;
            let token = self.info.kick_token().await?;
            let mut url = reqwest::Url::parse(&format!("{}/v1/chat", self.info.kick_api))?;
            url.path_segments_mut()
                .map_err(|_| anyhow!("Ungültige Adresse"))?
                .push(id);
            let r = self.info.http.delete(url).bearer_auth(token);
            self.info.json(r, "Kick-Chat").await?;
        }
        Ok(())
    }

    async fn timeout(&self, plattform: &str, wer: &str, sekunden: i64, grund: &str) -> Result<()> {
        if wer.is_empty() {
            bail!("userId fehlt");
        }
        if plattform == "youtube" {
            let chat = self
                .z
                .lock()
                .yt_chat
                .clone()
                .ok_or_else(|| anyhow!("Auf YouTube läuft gerade kein Livestream mit Chat"))?;
            let token = self.info.yt_token().await?;
            // die Kosten nennt Google nicht, 50 ist der übliche Wert fürs Schreiben
            self.yt_verbrauch(50);
            let r = self
                .info
                .http
                .post(format!("{}/liveChat/bans", self.info.yt_api))
                .query(&[("part", "snippet")])
                .bearer_auth(token)
                .json(&json!({ "snippet": {
                    "liveChatId": chat, "type": "temporary",
                    "banDurationSeconds": sekunden.clamp(1, 86_400),
                    "bannedUserDetails": { "channelId": wer },
                } }));
            self.info.json(r, "YouTube-Chat").await?;
        } else {
            self.kick_moderieren(KICK_TIMEOUT)?;
            let kanal = self
                .kick_kanal()
                .await?
                .ok_or_else(|| anyhow!("Kick ist nicht verbunden"))?;
            let wer: i64 = wer.parse()?;
            let token = self.info.kick_token().await?;
            // Kick rechnet in Minuten
            let minuten = ((sekunden + 59) / 60).clamp(1, 10_080);
            let grund: String = grund.chars().take(100).collect();
            let r = self
                .info
                .http
                .post(format!("{}/v1/moderation/bans", self.info.kick_api))
                .bearer_auth(token)
                .json(&json!({ "broadcaster_user_id": kanal, "user_id": wer,
                               "duration": minuten, "reason": grund }));
            self.info.json(r, "Kick-Chat").await?;
        }
        Ok(())
    }

    fn kick_moderieren(&self, recht: &str) -> Result<()> {
        if !self.info.kick_hat_recht(recht) {
            bail!(
                "Kick: Zum Löschen und für Timeouts fehlt die Berechtigung, siehe Seite Chat-Schutz"
            );
        }
        Ok(())
    }

    fn kick_recht(&self, recht: &str) -> Result<()> {
        if !self.info.kick_hat_recht(recht) {
            bail!(
                "Kick: Für den Chat fehlt die Berechtigung, bitte Kick im Tab Multistream neu verbinden"
            );
        }
        Ok(())
    }

    // ---------- YouTube lesen ----------

    async fn yt_laufen(self: Arc<Self>) {
        // nach „Stream startet“ eine Weile öfter nachsehen
        let mut eilig_bis = Instant::now() + Duration::from_secs(60);
        loop {
            let warten = if !self.einst().youtube {
                self.yt_zustand("aus", "");
                Duration::from_secs(3600)
            } else if !self.info.yt_verbunden() {
                self.yt_zustand("nicht verbunden", "");
                Duration::from_secs(3600)
            } else {
                match self.yt_runde().await {
                    Ok(Some(Ende::Kontingent)) => {
                        self.yt_zustand(
                            "Pause",
                            "Das Tageskontingent von YouTube ist aufgebraucht. Es füllt sich morgens gegen 9 Uhr wieder auf.",
                        );
                        Duration::from_secs(1800)
                    }
                    Ok(Some(Ende::Vorbei)) => Duration::from_secs(60),
                    Ok(None) => {
                        self.yt_zustand("wartet auf den Stream", "");
                        Duration::from_secs(if Instant::now() < eilig_bis { 30 } else { 180 })
                    }
                    Err(e) => {
                        tracing::warn!("YouTube-Chat: {e:#}");
                        self.yt_zustand("Fehler", &format!("{e:#}"));
                        Duration::from_secs(120)
                    }
                }
            };
            self.z.lock().yt_chat = None;
            tokio::select! {
                _ = tokio::time::sleep(warten) => {}
                _ = self.yt_wecken.notified() => eilig_bis = Instant::now() + Duration::from_secs(900),
            }
        }
    }

    /// Laufenden Stream suchen und seinen Chat lesen, bis er endet. `None` = kein Stream.
    async fn yt_runde(&self) -> Result<Option<Ende>> {
        if self.yt_verbrauch(1) > YT_BUDGET {
            return Ok(Some(Ende::Kontingent));
        }
        let token = self.info.yt_token().await?;
        let v = self
            .info
            .json(
                self.info
                    .http
                    .get(format!("{}/liveBroadcasts", self.info.yt_api))
                    .query(&[
                        ("part", "snippet"),
                        ("broadcastStatus", "active"),
                        ("broadcastType", "all"),
                    ])
                    .bearer_auth(token),
                "YouTube-Livestreams",
            )
            .await;
        let v = match v {
            Err(e) if e.to_string().contains("quota") => return Ok(Some(Ende::Kontingent)),
            x => x?,
        };
        let Some(b) = v["items"].as_array().and_then(|a| {
            a.iter()
                .find(|b| b["snippet"]["liveChatId"].as_str().is_some())
        }) else {
            return Ok(None);
        };
        let chat = s(&b["snippet"]["liveChatId"]);
        let infos = || sb_core::args! { "broadcastId" => b["id"], "title" => b["snippet"]["title"], "chatPlattform" => "youtube" };
        self.z.lock().yt_chat = Some(chat.clone());
        self.core
            .bus
            .publish(Event::new("YouTube", "BroadcastStarted", infos()));
        tracing::info!("YouTube-Chat verbunden");
        let ende = self.yt_lesen(&chat).await;
        if !matches!(ende, Ok(Ende::Kontingent)) {
            self.core
                .bus
                .publish(Event::new("YouTube", "BroadcastEnded", infos()));
        }
        ende.map(Some)
    }

    async fn yt_lesen(&self, chat: &str) -> Result<Ende> {
        // beim ersten Aufruf kommt der bisherige Verlauf mit: Altes nicht noch einmal auslösen
        let ab = Utc::now() - chrono::Duration::seconds(30);
        let mut seite: Option<String> = None;
        let mut fehler = 0u32;
        let mut strom = true;
        loop {
            let start = Instant::now();
            let verbraucht = self.yt_verbrauch(YT_KOSTEN);
            if verbraucht > YT_BUDGET {
                return Ok(Ende::Kontingent);
            }
            let abstand = pause(verbraucht);
            self.yt_zustand("liest mit", "");
            match self.yt_abruf(chat, &mut seite, strom, ab).await {
                Ok((true, _)) => return Ok(Ende::Vorbei),
                Ok((false, millis)) => {
                    fehler = 0;
                    // Strom: gleich wieder verbinden, einzelne Abfrage: höchstens alle 10 Sekunden
                    let mindestens = if strom {
                        Duration::from_secs(5)
                    } else {
                        Duration::from_millis(millis.max(10_000))
                    };
                    tokio::time::sleep(mindestens.saturating_sub(start.elapsed()) + abstand).await;
                }
                Err(e) => {
                    let t = format!("{e:#}");
                    if t.contains("quota") {
                        return Ok(Ende::Kontingent);
                    }
                    if t.contains("no longer live") || t.contains("liveChatEnded") {
                        return Ok(Ende::Vorbei);
                    }
                    fehler += 1;
                    if fehler >= 6 {
                        return Err(e);
                    }
                    tracing::warn!("YouTube-Chat: {t}");
                    self.yt_zustand("verbindet neu", &t);
                    if strom && fehler >= 2 {
                        // der Strom geht nicht: auf einzelne Abfragen wechseln
                        strom = false;
                    }
                    if t.contains("page token") || t.contains("pageToken") {
                        seite = None;
                    }
                    tokio::time::sleep(Duration::from_secs(5 * fehler as u64)).await;
                }
            }
        }
    }

    /// Ein Aufruf. Gibt zurück, ob der Stream zu Ende ist, und wie lange YouTube warten lässt.
    async fn yt_abruf(
        &self,
        chat: &str,
        seite: &mut Option<String>,
        strom: bool,
        ab: DateTime<Utc>,
    ) -> Result<(bool, u64)> {
        let token = self.info.yt_token().await?;
        let mut q = vec![
            ("liveChatId", chat.to_string()),
            ("part", "id,snippet,authorDetails".into()),
            ("maxResults", "500".into()),
        ];
        if let Some(t) = seite.as_ref() {
            q.push(("pageToken", t.clone()));
        }
        let pfad = if strom {
            "liveChat/messages/stream"
        } else {
            "liveChat/messages"
        };
        let mut r = self
            .http
            .get(format!("{}/{pfad}", self.info.yt_api))
            .query(&q)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| anyhow!("keine Verbindung ({})", e.without_url()))?;
        let status = r.status();
        if !status.is_success() {
            let text = r.text().await.unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            let f = if v.is_array() {
                &v[0]["error"]
            } else {
                &v["error"]
            };
            bail!(
                "{} {} (HTTP {})",
                s(&f["errors"][0]["reason"]),
                f["message"].as_str().unwrap_or("unbekannter Fehler"),
                status.as_u16()
            );
        }
        let mut zerleger = Zerleger::default();
        let mut millis = 0;
        loop {
            let daten = match r.chunk().await {
                Ok(Some(d)) => d,
                Ok(None) => break,
                // mitten im Strom getrennt: mit dem letzten pageToken weitermachen
                Err(_) if seite.is_some() => break,
                Err(e) => return Err(anyhow!("Verbindung abgebrochen ({})", e.without_url())),
            };
            for v in zerleger.dazu(&daten) {
                if let Some(t) = v["nextPageToken"].as_str() {
                    *seite = Some(t.into());
                }
                millis = v["pollingIntervalMillis"].as_u64().unwrap_or(millis);
                for m in v["items"].as_array().into_iter().flatten() {
                    if m["snippet"]["type"] == "chatEndedEvent" {
                        return Ok((true, 0));
                    }
                    let alt = m["snippet"]["publishedAt"]
                        .as_str()
                        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                        .is_some_and(|t| t < ab);
                    if !alt {
                        for ev in youtube_ereignisse(m) {
                            self.melden(ev);
                        }
                    }
                }
                if v["offlineAt"].as_str().is_some() {
                    return Ok((true, 0));
                }
            }
        }
        Ok((false, millis))
    }

    // ---------- Kick ----------

    async fn kick_laufen(self: Arc<Self>) {
        loop {
            // Kick bestellt ab, wenn der Webhook einen Tag lang nicht erreichbar war
            let mut warten = 3 * 3600;
            if self.einst().kick && self.info.kick_verbunden() {
                let r = self.kick_abonnieren().await;
                if r.is_err() {
                    // Webhook in der Kick-App eingeschaltet: von selbst bemerken
                    warten = 120;
                }
                if let Err(e) = &r {
                    tracing::warn!("Kick-Chat: {e:#}");
                }
                self.z.lock().kick_fehler = r.err().map(|e| format!("{e:#}")).unwrap_or_default();
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(warten)) => {}
                _ = self.kick_wecken.notified() => {}
            }
        }
    }

    async fn kick_abonnieren(&self) -> Result<()> {
        self.kick_recht("events:subscribe")?;
        let token = self.info.kick_token().await?;
        let url = format!("{}/v1/events/subscriptions", self.info.kick_api);
        let v = self
            .info
            .json(
                self.info.http.get(&url).bearer_auth(&token),
                "Kick-Abos lesen",
            )
            .await?;
        let da: HashSet<String> = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| s(&x["event"]))
            .collect();
        let fehlt: Vec<Value> = KICK_EREIGNISSE
            .iter()
            .filter(|e| !da.contains(**e))
            .map(|e| json!({ "name": e, "version": 1 }))
            .collect();
        let mut abos = da;
        let mut grund = String::new();
        if !fehlt.is_empty() {
            match self.kick_bestellen(&url, &token, &fehlt).await {
                Ok(neu) => abos.extend(neu),
                // Lehnt Kick die ganze Liste ab, soll nicht ein einzelnes Ereignis den Chat verhindern
                Err(_) => {
                    for x in &fehlt {
                        match self
                            .kick_bestellen(&url, &token, std::slice::from_ref(x))
                            .await
                        {
                            Ok(neu) => abos.extend(neu),
                            Err(e) => {
                                tracing::warn!("Kick: {} nicht abonniert: {e:#}", x["name"]);
                                if x["name"] == "chat.message.sent" {
                                    grund = format!("{e:#}");
                                    // ohne Chat scheitert auch der Rest
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        let chat = abos.contains("chat.message.sent");
        self.z.lock().kick_abos = abos;
        if !chat && grund.is_empty() {
            bail!(
                "Kick hat den Chat nicht freigegeben. Sind in der Kick-App die Webhooks eingeschaltet?"
            );
        }
        if !chat {
            bail!(
                "Kick hat den Chat nicht freigegeben. Prüfe in der Kick-App, ob die Webhooks eingeschaltet sind und die hier angezeigte Webhook-Adresse eingetragen ist. Antwort von Kick: {grund}"
            );
        }
        Ok(())
    }

    /// Bestellt Ereignisse bei Kick und gibt die Namen zurück, die geklappt haben
    async fn kick_bestellen(&self, url: &str, token: &str, was: &[Value]) -> Result<Vec<String>> {
        let v = self
            .info
            .json(
                self.info
                    .http
                    .post(url)
                    .bearer_auth(token)
                    .json(&json!({ "events": was, "method": "webhook" })),
                "Kick-Ereignisse",
            )
            .await?;
        let mut da = Vec::new();
        for x in v["data"].as_array().into_iter().flatten() {
            let (name, fehler) = (s(&x["name"]), s(&x["error"]));
            if fehler.is_empty() {
                da.push(name);
            } else if name == "chat.message.sent" {
                bail!("{fehler}");
            } else {
                tracing::warn!("Kick: „{name}“ nicht abonniert: {fehler}");
            }
        }
        Ok(da)
    }

    async fn kick_pem(&self, neu: bool) -> Result<String> {
        if let Some((wann, pem)) = self.z.lock().kick_pem.clone()
            && (!neu || wann.elapsed() < Duration::from_secs(60))
        {
            return Ok(pem);
        }
        let v = self
            .info
            .json(
                self.info
                    .http
                    .get(format!("{}/v1/public-key", self.info.kick_api)),
                "Kick-Schlüssel",
            )
            .await?;
        let pem = s(&v["data"]["public_key"]);
        if pem.is_empty() {
            bail!("Kick-Schlüssel nicht lesbar");
        }
        self.z.lock().kick_pem = Some((Instant::now(), pem.clone()));
        Ok(pem)
    }

    /// Webhook von Kick: {id, zeit, typ, signatur, body (Base64)}
    async fn kick_webhook(&self, v: &Value) -> Result<()> {
        let (id, zeit, typ, signatur) =
            (s(&v["id"]), s(&v["zeit"]), s(&v["typ"]), s(&v["signatur"]));
        let body = base64::engine::general_purpose::STANDARD.decode(s(&v["body"]))?;
        if !signatur_ok(&self.kick_pem(false).await?, &id, &zeit, &body, &signatur)
            // Kick darf den Schlüssel jederzeit wechseln
            && !signatur_ok(&self.kick_pem(true).await?, &id, &zeit, &body, &signatur)
        {
            bail!("Signatur stimmt nicht");
        }
        let wann = DateTime::parse_from_rfc3339(&zeit)?;
        let e: Value = serde_json::from_slice(&body)?;
        {
            let mut z = self.z.lock();
            if z.gesehen.contains(&id) {
                return Ok(());
            }
            z.gesehen.push_back(id);
            if z.gesehen.len() > 2000 {
                z.gesehen.pop_front();
            }
            z.kick_zuletzt = Some(Utc::now());
            z.kick_fehler.clear();
        }
        // Nachzügler (Server war aus) nicht mehr auslösen
        if !self.einst().kick || (Utc::now() - wann.with_timezone(&Utc)).num_minutes() >= 5 {
            return Ok(());
        }
        // eine Einlösung meldet Kick bei jeder Statusänderung: nur beim ersten Mal auslösen
        if typ == "channel.reward.redemption.updated" {
            let nr = format!("einloesung:{}", s(&e["id"]));
            let mut z = self.z.lock();
            if z.gesehen.contains(&nr) || e["status"] == "rejected" {
                return Ok(());
            }
            z.gesehen.push_back(nr);
        }
        for ev in kick_ereignisse(&typ, &e) {
            self.melden(ev);
        }
        Ok(())
    }

    fn status(&self) -> Value {
        let e = self.einst();
        let z = self.z.lock();
        let heute = if e.yt_tag == yt_tag() {
            e.yt_einheiten
        } else {
            0
        };
        json!({
            "youtube": {
                "an": e.youtube, "verbunden": self.info.yt_verbunden(), "zustand": z.yt, "fehler": z.yt_fehler,
                "liest": z.yt_chat.is_some(), "kontingent": (heute * 100 / YT_BUDGET).min(100),
            },
            "kick": {
                "an": e.kick, "verbunden": self.info.kick_verbunden(), "fehler": z.kick_fehler,
                "neuAnmelden": self.info.kick_verbunden()
                    && !(self.info.kick_hat_recht("chat:write") && self.info.kick_hat_recht("events:subscribe")),
                "moderiert": self.info.kick_hat_recht(KICK_LOESCHEN) && self.info.kick_hat_recht(KICK_TIMEOUT),
                "abonniert": z.kick_abos.contains("chat.message.sent"),
                "zuletzt": z.kick_zuletzt, "pfad": format!("/kick/{}", e.kick_schluessel),
            },
        })
    }
}

pub fn start(core: &CoreRef, info: Arc<StreamInfo>) -> Arc<Chat> {
    let c = Arc::new(Chat {
        core: core.clone(),
        info,
        http: reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(45))
            .build()
            .expect("http"),
        z: Mutex::new(Zustand::default()),
        yt_wecken: Notify::new(),
        kick_wecken: Notify::new(),
    });
    if c.einst().kick_schluessel.is_empty() {
        let b: Vec<u8> = (0..18).map(|_| rand::random::<u8>()).collect();
        let k = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
        if let Err(e) = c.aendern(|x| x.kick_schluessel = k) {
            tracing::warn!("Chat-Einstellungen: {e:#}");
        }
    }
    core.spawn_task(c.clone().yt_laufen());
    core.spawn_task(c.clone().kick_laufen());

    // Stream startet: gleich nach dem YouTube-Chat sehen
    let me = c.clone();
    let mut rx = core.bus.subscribe();
    core.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if matches!(
                        (ev.source.as_str(), ev.kind.as_str()),
                        ("Twitch" | "Kick", "StreamOnline")
                            | ("Multistream", "Started")
                            | ("Obs", "StreamingStarted")
                    ) {
                        me.yt_wecken.notify_one();
                    }
                    // angemeldet oder getrennt (streaminfo.rs)
                    if ev.source == "Plattform" && ev.kind == "Konto" {
                        me.neu_verbunden();
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });

    let me = c.clone();
    core.register_op(
        "chat.status",
        "Zustand der Chats von YouTube und Kick.",
        move |_, _| {
            let me = me.clone();
            async move { Ok(me.status()) }
        },
    );
    let me = c.clone();
    core.register_op(
        "chat.einstellen",
        "Chat von YouTube und Kick mitlesen. {youtube?: bool, kick?: bool}",
        move |_, v| {
            let me = me.clone();
            async move {
                me.aendern(|e| {
                    e.youtube = v["youtube"].as_bool().unwrap_or(e.youtube);
                    e.kick = v["kick"].as_bool().unwrap_or(e.kick);
                })?;
                me.neu_verbunden();
                Ok(me.status())
            }
        },
    );
    let me = c.clone();
    core.register_op(
        "chat.kickWebhook",
        "Ereignis von Kick (ruft der Webhook-Port auf).",
        move |_, v| {
            let me = me.clone();
            async move {
                me.kick_webhook(&v).await?;
                Ok(Value::Null)
            }
        },
    );
    for (op, name) in [
        ("youtube.sendMessage", "youtube"),
        ("kick.sendMessage", "kick"),
    ] {
        let me = c.clone();
        let titel = if name == "youtube" { "YouTube" } else { "Kick" };
        core.register_op(
            op,
            &format!("{titel}-Chatnachricht senden. {{message}}"),
            move |_, v| {
                let me = me.clone();
                async move {
                    me.senden(name, &s(&v["message"])).await?;
                    Ok(Value::Null)
                }
            },
        );
    }
    for name in ["youtube", "kick"] {
        let titel = if name == "youtube" { "YouTube" } else { "Kick" };
        let me = c.clone();
        core.register_op(
            &format!("{name}.deleteMessage"),
            &format!("{titel}-Chatnachricht löschen. {{msgId}}"),
            move |_, v| {
                let me = me.clone();
                async move {
                    me.loeschen(name, &s(&v["msgId"])).await?;
                    Ok(Value::Null)
                }
            },
        );
        let me = c.clone();
        core.register_op(
            &format!("{name}.timeout"),
            &format!("{titel}-Timeout. {{userId, duration (Sek.), reason?}}"),
            move |_, v| {
                let me = me.clone();
                async move {
                    let sek = s(&v["duration"]).trim().parse().unwrap_or(600);
                    me.timeout(name, &s(&v["userId"]), sek, &s(&v["reason"]))
                        .await?;
                    Ok(Value::Null)
                }
            },
        );
    }
    let me = c.clone();
    core.register_op(
        "chat.sendMessage",
        "Nachricht in alle verbundenen Chats senden. {message}",
        move |core, v| {
            let me = me.clone();
            async move {
                let text = s(&v["message"]);
                let nachricht = json!({ "message": text, "__von": v["__von"] });
                let mut fehler = Vec::new();
                if let Err(e) = core.call_op("twitch.sendMessage", nachricht.clone()).await {
                    fehler.push(format!("Twitch: {e:#}"));
                }
                // YouTube nur, wenn dort gerade ein Chat offen ist
                if me.z.lock().yt_chat.is_some()
                    && let Err(e) = core.call_op("youtube.sendMessage", nachricht.clone()).await
                {
                    fehler.push(format!("{e:#}"));
                }
                if me.info.kick_verbunden()
                    && me.info.kick_hat_recht("chat:write")
                    && let Err(e) = core.call_op("kick.sendMessage", nachricht).await
                {
                    fehler.push(format!("{e:#}"));
                }
                if !fehler.is_empty() {
                    bail!("{}", fehler.join(" · "));
                }
                Ok(Value::Null)
            }
        },
    );
    c
}

impl Chat {
    /// Nach dem Anmelden, Trennen oder Umstellen gleich neu nachsehen
    fn neu_verbunden(&self) {
        self.yt_wecken.notify_one();
        self.z.lock().kick_ich = None;
        self.kick_wecken.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strom_zerlegen() {
        let mut z = Zerleger::default();
        let roh = "[{\"a\":\"}{\\\"ü\",\"b\":{\"c\":1}}\n,\r\n{\"a\":2}]".as_bytes();
        let mut alles = Vec::new();
        for stueck in roh.chunks(3) {
            alles.extend(z.dazu(stueck));
        }
        assert_eq!(
            alles,
            vec![json!({"a": "}{\"ü", "b": {"c": 1}}), json!({"a": 2})]
        );
    }

    #[test]
    fn text_teilen() {
        assert_eq!(teilen(" hallo ", 200), vec!["hallo"]);
        assert_eq!(
            teilen("eins zwei drei vier", 10),
            vec!["eins zwei", "drei vier"]
        );
        assert_eq!(teilen(&"ä".repeat(1000), 200).len(), 3);
        assert!(teilen("  ", 10).is_empty());
    }

    #[test]
    fn kontingent_reicht_laenger() {
        // 10 s offen + Pause, bis das Budget weg ist: mindestens 8 Stunden
        let (mut e, mut t) = (0, 0);
        while e < YT_BUDGET {
            e += YT_KOSTEN;
            t += 10 + pause(e).as_secs();
        }
        assert!(t > 8 * 3600, "{t}");
    }

    #[test]
    fn youtube() {
        let v = json!({ "id": "m1", "snippet": { "type": "textMessageEvent", "textMessageDetails": { "messageText": "!punkte" } },
            "authorDetails": { "displayName": "@Anna B", "channelId": "UC1", "isChatModerator": true } });
        let e = &youtube_ereignisse(&v)[0];
        assert_eq!(e.name(), "YouTube.Message");
        assert_eq!(e.args["user"], "Anna B");
        assert_eq!(e.args["userName"], "annab@youtube");
        assert_eq!(e.args["role"], 3);
        let v = json!({ "id": "m2", "snippet": { "type": "superChatEvent", "superChatDetails": { "amountMicros": "5000000", "currency": "EUR", "amountDisplayString": "5,00 €", "userComment": "Hi" } },
            "authorDetails": { "displayName": "@anna" } });
        let e = &youtube_ereignisse(&v)[0];
        assert_eq!(
            (e.name().as_str(), &e.args["amount"]),
            ("YouTube.SuperChat", &json!(5.0))
        );
        assert_eq!(e.args["message"], "Hi");
    }

    #[test]
    fn kick() {
        let v = json!({ "message_id": "k1", "broadcaster": { "user_id": 1 },
            "sender": { "user_id": 2, "username": "Bob_X", "channel_slug": "bob-x", "identity": { "username_color": "#FF5733", "badges": [{ "type": "subscriber" }] } },
            "content": "Hallo [emote:37226:KEKW] [emote:x:y] da" });
        let e = &kick_ereignisse("chat.message.sent", &v)[0];
        assert_eq!(e.args["message"], "Hallo KEKW [emote:x:y] da");
        assert_eq!(e.args["userName"], "bob-x@kick");
        assert_eq!(e.args["isSubscribed"], true);
        assert_eq!(e.args["isBroadcaster"], false);
        assert_eq!(e.data["message"]["fragments"][1]["emote"]["id"], "37226");
        let v = json!({ "broadcaster": { "user_id": 1 }, "gifter": { "is_anonymous": true, "user_id": null }, "giftees": [{ "username": "a" }, { "username": "b" }] });
        let l = kick_ereignisse("channel.subscription.gifts", &v);
        assert_eq!(
            l.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
            [
                "MassGiftSubscription",
                "GiftSubscription",
                "GiftSubscription"
            ]
        );
        assert_eq!(l[0].args["gifts"], 2);
        assert_eq!(l[0].args["user"], "Anonym");
        assert_eq!(l[1].args["fromSubBomb"], true);
    }

    #[test]
    fn signatur() {
        // mit openssl erzeugt: Schlüssel und Signatur für `id1.2026-01-01T00:00:00Z.{"a":1}`
        let pem = "-----BEGIN PUBLIC KEY-----\n\
            MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAowhq4OiBUhm79J8n657x\n\
            dzGBCxrROi798HyrbPDL8XVeuVvFXVDyZCfTtONQmXsm/JokScCjbZoPZelPWaU6\n\
            NOTqlnkPK1rv0aFOLMaAxezHF0XPRdUxozEhkJuqLjS5WS91jN8+yYRMNjuugnQ2\n\
            vDB/ndh/Osnc5ympbiB5GJ5rnUNwD/tKUJmGzoETSHUUdke9ucJy30pjRPMMkPrS\n\
            L8pGPZSVRADmEA6bTrlrTL4VC0t7qZBt/RiTdFQxmSs2GDaBiuiLsYD6mBkyw0tv\n\
            lnAcvvfGdkj9UjYENfwpr5oH3t+n+7e7aeun9H5ZLhKK+X5NLuduS/Qv2yCt/+s9\n\
            vwIDAQAB\n\
            -----END PUBLIC KEY-----";
        let sig = "XTFR8pI5XsZt/NdAcwE5kqvtE3JV/WkYyirmC9nDCRHyyxqWnn5Dq4PsBhjOuM+bLsTn8/3654F4tfeF0CeohwBl9LUGfRVTuF7ppKsN9+MEIfRjix5pRx8V07MYT8uDphOxcmkVKBODGFQBAyffZKLC+sWLEfudwWcKWX4ruxxfHKnxR3mD/+/XPUQJO46xMGT0e5Qhjs6CYp/xhg1lAzX9zcM+o/K6uxYvsoSytexRy+IyBR3qCZp4wsNCYeUH39Z22Kbu01RMT/c4sKlvHNJ2Zavn6GlW7P9Wjc/a/9URs3e3M+NVmFAGJAumz4kO6BLhyGSuU/eaRjs484WwHg==";
        let t = "2026-01-01T00:00:00Z";
        assert!(signatur_ok(pem, "id1", t, b"{\"a\":1}", sig));
        assert!(!signatur_ok(pem, "id1", t, b"{\"a\":2}", sig));
        assert!(!signatur_ok(pem, "id2", t, b"{\"a\":1}", sig));
        assert!(!signatur_ok("quatsch", "id1", t, b"{\"a\":1}", sig));
    }
}
