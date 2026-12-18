//! Übersetzt EventSub-Benachrichtigungen in Ereignisse mit Streamer.bot-Namen.

use sb_core::{Args, Event};
use serde_json::{Map, Value, json};

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn tier_text(t: &str) -> String {
    match t {
        "1000" => "tier 1".into(),
        "2000" => "tier 2".into(),
        "3000" => "tier 3".into(),
        "prime" | "Prime" => "prime".into(),
        other => other.to_string(),
    }
}

fn user_obj(id: &Value, login: &Value, name: &Value) -> Value {
    json!({ "id": id, "login": login, "name": name, "display_name": name, "type": "twitch" })
}

fn base_user(e: &Value, prefix: &str) -> Args {
    let mut a = Args::new();
    let anon = e[format!("{prefix}is_anonymous")]
        .as_bool()
        .unwrap_or(false)
        || e["is_anonymous"].as_bool().unwrap_or(false);
    let name = e[format!("{prefix}user_name")].clone();
    a.insert(
        "user".into(),
        if anon || name.is_null() {
            json!("Anonymous")
        } else {
            name.clone()
        },
    );
    a.insert("userName".into(), e[format!("{prefix}user_login")].clone());
    a.insert("userId".into(), e[format!("{prefix}user_id")].clone());
    a.insert("anonymous".into(), json!(anon));
    a.insert("isAnonymous".into(), json!(anon));
    a
}

/// Ergebnis: Ereignisse für den Bus (meist eins).
pub fn map(sub_type: &str, e: &Value) -> Vec<Event> {
    match sub_type {
        "channel.chat.message" => vec![chat_message(e)],
        "channel.chat.notification" => chat_notification(e).into_iter().collect(),
        "channel.follow" => {
            let mut a = base_user(e, "");
            a.insert("followDate".into(), e["followed_at"].clone());
            vec![twitch("Follow", a, e)]
        }
        "channel.cheer" => {
            let mut a = base_user(e, "");
            a.insert("bits".into(), e["bits"].clone());
            a.insert("message".into(), e["message"].clone());
            a.insert("messageStripped".into(), e["message"].clone());
            vec![twitch("Cheer", a, e)]
        }
        "channel.channel_points_custom_reward_redemption.add" => {
            let mut a = base_user(e, "");
            a.insert("rewardId".into(), e["reward"]["id"].clone());
            a.insert("rewardName".into(), e["reward"]["title"].clone());
            a.insert("rewardCost".into(), e["reward"]["cost"].clone());
            a.insert("rewardPrompt".into(), e["reward"]["prompt"].clone());
            a.insert("redemptionId".into(), e["id"].clone());
            a.insert("rawInput".into(), e["user_input"].clone());
            a.insert(
                "rawInputEscaped".into(),
                json!(s(&e["user_input"]).replace('"', "\\\"")),
            );
            vec![twitch("RewardRedemption", a, e)]
        }
        "stream.online" => {
            let a = sb_core::args! { "streamType" => e["type"], "startedAt" => e["started_at"] };
            vec![twitch("StreamOnline", a, e)]
        }
        "stream.offline" => vec![twitch("StreamOffline", Args::new(), e)],
        other => {
            tracing::debug!("EventSub {other} wird noch nicht übersetzt");
            vec![]
        }
    }
}

fn twitch(kind: &str, args: Args, raw: &Value) -> Event {
    let mut data = args.clone();
    if let (Some(id), Some(login)) = (args.get("userId"), args.get("userName")) {
        data.insert(
            "user".into(),
            user_obj(id, login, args.get("user").unwrap_or(&Value::Null)),
        );
    }
    if let Value::Object(r) = raw {
        // Rohdaten zusätzlich mitgeben (Overlays suchen z. B. nach sub_tier, is_prime)
        for (k, v) in r {
            data.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    Event::new("Twitch", kind, args).with_data(Value::Object(data))
}

fn chat_message(e: &Value) -> Event {
    let badges: Vec<String> = e["badges"]
        .as_array()
        .map(|b| b.iter().map(|x| s(&x["set_id"])).collect())
        .unwrap_or_default();
    let has = |b: &str| badges.iter().any(|x| x == b);
    let is_broadcaster = has("broadcaster") || e["chatter_user_id"] == e["broadcaster_user_id"];
    let is_mod = has("moderator");
    let is_vip = has("vip");
    let is_sub = has("subscriber") || has("founder");
    let role = if is_broadcaster {
        4
    } else if is_mod {
        3
    } else if is_vip {
        2
    } else {
        1
    };
    let text = s(&e["message"]["text"]);
    let bits = e["cheer"]["bits"].as_i64().unwrap_or(0);

    let mut a = Args::new();
    a.insert("user".into(), e["chatter_user_name"].clone());
    a.insert("userName".into(), e["chatter_user_login"].clone());
    a.insert("userId".into(), e["chatter_user_id"].clone());
    a.insert("message".into(), json!(text));
    a.insert("rawInput".into(), json!(text));
    a.insert("msgId".into(), e["message_id"].clone());
    a.insert("color".into(), e["color"].clone());
    a.insert("role".into(), json!(role));
    a.insert("isBroadcaster".into(), json!(is_broadcaster));
    a.insert("isModerator".into(), json!(is_mod));
    a.insert("isVip".into(), json!(is_vip));
    a.insert("isSubscribed".into(), json!(is_sub));
    a.insert("bits".into(), json!(bits));
    a.insert("isReply".into(), json!(!e["reply"].is_null()));
    if !e["channel_points_custom_reward_id"].is_null() {
        a.insert(
            "rewardId".into(),
            e["channel_points_custom_reward_id"].clone(),
        );
    }

    let user = json!({
        "id": e["chatter_user_id"], "login": e["chatter_user_login"], "name": e["chatter_user_name"],
        "display_name": e["chatter_user_name"], "role": role, "subscribed": is_sub, "color": e["color"], "badges": e["badges"], "type": "twitch",
    });
    let data = json!({
        "message": {
            "msgId": e["message_id"], "userId": e["chatter_user_id"], "username": e["chatter_user_login"],
            "displayName": e["chatter_user_name"], "message": text, "role": role, "subscriber": is_sub,
            "color": e["color"], "badges": e["badges"], "bits": bits, "fragments": e["message"]["fragments"],
            "isReply": !e["reply"].is_null(),
        },
        "user": user,
        "text": text,
    });
    Event::new("Twitch", "ChatMessage", a).with_data(data)
}

fn chat_notification(e: &Value) -> Option<Event> {
    let notice = e["notice_type"].as_str().unwrap_or("");
    let mut a = base_user(e, "chatter_");
    if e["chatter_is_anonymous"].as_bool().unwrap_or(false) {
        a.insert("user".into(), json!("Anonymous"));
        a.insert("anonymous".into(), json!(true));
        a.insert("isAnonymous".into(), json!(true));
    }
    a.insert("message".into(), e["message"]["text"].clone());
    a.insert("systemMessage".into(), e["system_message"].clone());
    let mut extra = Map::new();

    let kind = match notice {
        "sub" => {
            let d = &e["sub"];
            put_tier(&mut a, &mut extra, d);
            a.insert("monthsSubscribed".into(), d["duration_months"].clone());
            a.insert(
                "isMultiMonth".into(),
                json!(d["duration_months"].as_i64().unwrap_or(1) > 1),
            );
            "Sub"
        }
        "resub" => {
            let d = &e["resub"];
            put_tier(&mut a, &mut extra, d);
            a.insert("cumulative".into(), d["cumulative_months"].clone());
            a.insert("cumulativeMonths".into(), d["cumulative_months"].clone());
            a.insert("monthStreak".into(), d["streak_months"].clone());
            a.insert("durationMonths".into(), d["duration_months"].clone());
            extra.insert("cumulative_months".into(), d["cumulative_months"].clone());
            "ReSub"
        }
        "sub_gift" => {
            let d = &e["sub_gift"];
            put_tier(&mut a, &mut extra, d);
            a.insert("recipientUser".into(), d["recipient_user_name"].clone());
            a.insert(
                "recipientDisplayName".into(),
                d["recipient_user_name"].clone(),
            );
            a.insert(
                "recipientUserName".into(),
                d["recipient_user_login"].clone(),
            );
            a.insert("recipientUserId".into(), d["recipient_user_id"].clone());
            a.insert("monthsGifted".into(), d["duration_months"].clone());
            a.insert("totalSubsGifted".into(), d["cumulative_total"].clone());
            a.insert(
                "fromSubBomb".into(),
                json!(!d["community_gift_id"].is_null()),
            );
            extra.insert(
                "recipient".into(),
                user_obj(
                    &d["recipient_user_id"],
                    &d["recipient_user_login"],
                    &d["recipient_user_name"],
                ),
            );
            "GiftSub"
        }
        "community_sub_gift" => {
            let d = &e["community_sub_gift"];
            put_tier(&mut a, &mut extra, d);
            a.insert("gifts".into(), d["total"].clone());
            a.insert("totalGifts".into(), d["cumulative_total"].clone());
            "GiftBomb"
        }
        "raid" => {
            let d = &e["raid"];
            a.insert("user".into(), d["user_name"].clone());
            a.insert("userName".into(), d["user_login"].clone());
            a.insert("userId".into(), d["user_id"].clone());
            a.insert("viewers".into(), d["viewer_count"].clone());
            a.insert("profileImageUrl".into(), d["profile_image_url"].clone());
            "Raid"
        }
        "announcement" => {
            a.insert("announceColor".into(), e["announcement"]["color"].clone());
            "Announcement"
        }
        "prime_paid_upgrade" => "PrimePaidUpgrade",
        "gift_paid_upgrade" => "GiftPaidUpgrade",
        "pay_it_forward" => "PayItForward",
        _ => return None,
    };
    let mut ev = twitch(kind, a, &Value::Null);
    if let Value::Object(d) = &mut ev.data {
        d.extend(extra);
    }
    Some(ev)
}

fn put_tier(a: &mut Args, extra: &mut Map<String, Value>, d: &Value) {
    let prime = d["is_prime"].as_bool().unwrap_or(false);
    let raw = s(&d["sub_tier"]);
    a.insert(
        "tier".into(),
        json!(if prime {
            "prime".to_string()
        } else {
            tier_text(&raw)
        }),
    );
    a.insert("subTier".into(), json!(raw));
    a.insert("isPrime".into(), json!(prime));
    extra.insert("sub_tier".into(), json!(raw));
    extra.insert("is_prime".into(), json!(prime));
}

/// Beispiel-Daten für Test-Ereignisse (Weboberfläche, `twitch.testEvent`).
pub fn sample(
    kind: &str,
    user: &str,
    amount: i64,
    recipient: &str,
    tier: &str,
) -> Option<(String, Value)> {
    let login = user.to_lowercase().replace(' ', "");
    let prime = tier.eq_ignore_ascii_case("prime");
    let tier = match tier {
        "2" | "2000" => "2000",
        "3" | "3000" => "3000",
        _ => "1000",
    };
    let chatter = json!({
        "broadcaster_user_id": "1", "chatter_user_id": "999", "chatter_user_login": login, "chatter_user_name": user,
        "chatter_is_anonymous": false, "message": { "text": "" }, "system_message": "Test",
    });
    let mut n = chatter;
    match kind.to_lowercase().as_str() {
        "follow" => {
            return Some((
                "channel.follow".into(),
                json!({ "user_id": "999", "user_login": login, "user_name": user, "followed_at": chrono::Utc::now().to_rfc3339() }),
            ));
        }
        "cheer" => {
            return Some((
                "channel.cheer".into(),
                json!({ "is_anonymous": false, "user_id": "999", "user_login": login, "user_name": user, "bits": amount.max(1), "message": format!("Cheer{} Test", amount.max(1)) }),
            ));
        }
        "chatmessage" | "chat" => {
            return Some((
                "channel.chat.message".into(),
                json!({
                    "broadcaster_user_id": "1", "chatter_user_id": "999", "chatter_user_login": login, "chatter_user_name": user,
                    "message_id": "test", "message": { "text": if recipient.is_empty() { "Hallo!" } else { recipient }, "fragments": [] }, "badges": [], "color": "#9147FF",
                }),
            ));
        }
        "reward" | "rewardredemption" => {
            return Some((
                "channel.channel_points_custom_reward_redemption.add".into(),
                json!({
                    "id": "test", "user_id": "999", "user_login": login, "user_name": user, "user_input": "",
                    "reward": { "id": "test", "title": if recipient.is_empty() { "Test-Belohnung" } else { recipient }, "cost": amount.max(1), "prompt": "" },
                }),
            ));
        }
        "sub" => {
            n["notice_type"] = json!("sub");
            n["sub"] = json!({ "sub_tier": tier, "is_prime": prime, "duration_months": 1 });
        }
        "resub" => {
            n["notice_type"] = json!("resub");
            n["resub"] = json!({ "sub_tier": tier, "is_prime": prime, "cumulative_months": amount.max(2), "streak_months": amount.max(2), "duration_months": 1 });
        }
        "giftsub" => {
            n["notice_type"] = json!("sub_gift");
            let r = if recipient.is_empty() {
                "Beschenkter"
            } else {
                recipient
            };
            n["sub_gift"] = json!({ "sub_tier": tier, "duration_months": 1, "cumulative_total": 1, "recipient_user_id": "998", "recipient_user_login": r.to_lowercase(), "recipient_user_name": r, "community_gift_id": null });
        }
        "giftbomb" => {
            n["notice_type"] = json!("community_sub_gift");
            n["community_sub_gift"] = json!({ "id": "test", "total": amount.max(1), "sub_tier": tier, "cumulative_total": amount.max(1) });
        }
        "raid" => {
            n["notice_type"] = json!("raid");
            n["raid"] = json!({ "user_id": "999", "user_login": login, "user_name": user, "viewer_count": amount.max(1), "profile_image_url": "" });
        }
        _ => return None,
    }
    Some(("channel.chat.notification".into(), n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_samples() {
        let (t, e) = sample("giftsub", "Gönner", 1, "Glückspilz", "1").unwrap();
        let ev = &map(&t, &e)[0];
        assert_eq!(ev.name(), "Twitch.GiftSub");
        assert_eq!(ev.args["recipientUser"], json!("Glückspilz"));
        assert_eq!(ev.args["tier"], json!("tier 1"));
        assert_eq!(ev.data["sub_tier"], json!("1000"));
        assert_eq!(ev.data["user"]["name"], json!("Gönner"));

        let (t, e) = sample("raid", "Raider", 42, "", "").unwrap();
        let ev = &map(&t, &e)[0];
        assert_eq!(ev.name(), "Twitch.Raid");
        assert_eq!(ev.args["viewers"], json!(42));
        assert_eq!(ev.args["userName"], json!("raider"));

        let (t, e) = sample("chat", "Thomas", 0, "!so areadox", "").unwrap();
        let ev = &map(&t, &e)[0];
        assert_eq!(ev.args["message"], json!("!so areadox"));
        assert_eq!(ev.data["message"]["message"], json!("!so areadox"));
        assert_eq!(ev.args["isModerator"], json!(false));
    }
}
