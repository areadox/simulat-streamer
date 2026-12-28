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
        "channel.raid" => {
            let a = sb_core::args! {
                "toUserId" => e["to_broadcaster_user_id"], "toUserLogin" => e["to_broadcaster_user_login"],
                "toUserName" => e["to_broadcaster_user_name"], "viewers" => e["viewers"],
            };
            vec![twitch("RaidSent", a, e)]
        }
        "channel.update" => {
            let a = sb_core::args! {
                "status" => e["title"], "title" => e["title"], "gameId" => e["category_id"],
                "gameName" => e["category_name"], "game" => e["category_name"], "language" => e["language"],
                "contentLabels" => e["content_classification_labels"],
            };
            vec![twitch("StreamUpdate", a, e)]
        }
        t if t.starts_with("channel.poll.") => vec![poll(t, e)],
        t if t.starts_with("channel.prediction.") => vec![prediction(t, e)],
        t if t.starts_with("channel.hype_train.") => {
            let kind = match t {
                "channel.hype_train.begin" => "HypeTrainStart",
                "channel.hype_train.end" => "HypeTrainEnd",
                _ => "HypeTrainUpdate",
            };
            let goal = e["goal"].as_f64().unwrap_or(0.0);
            let progress = e["progress"].as_f64().unwrap_or(0.0);
            let mut a = sb_core::args! {
                "id" => e["id"], "level" => e["level"], "total" => e["total"],
                "progress" => e["progress"], "goal" => e["goal"],
                "percent" => (if goal > 0.0 { ((progress / goal) * 100.0).round() } else { 0.0 }),
                "percentDecimal" => (if goal > 0.0 { progress / goal } else { 0.0 }),
                "isGoldenKappaTrain" => (e["is_golden_kappa_train"].as_bool().unwrap_or(false) || e["type"] == "golden_kappa"),
                "trainType" => e["type"], "startedAt" => e["started_at"], "expiresAt" => e["expires_at"],
                "endedAt" => e["ended_at"], "cooldownEndsAt" => e["cooldown_ends_at"],
            };
            for (i, c) in e["top_contributions"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
            {
                a.insert(format!("top.{i}.user"), c["user_name"].clone());
                a.insert(format!("top.{i}.userName"), c["user_login"].clone());
                a.insert(format!("top.{i}.type"), c["type"].clone());
                a.insert(format!("top.{i}.total"), c["total"].clone());
            }
            vec![twitch(kind, a, e)]
        }
        "channel.ad_break.begin" => {
            let mut a = base_user(e, "requester_");
            a.insert("adLength".into(), e["duration_seconds"].clone());
            a.insert("adLengthSeconds".into(), e["duration_seconds"].clone());
            a.insert("adScheduled".into(), e["is_automatic"].clone());
            a.insert("startedAt".into(), e["started_at"].clone());
            vec![twitch("AdRun", a, e)]
        }
        t if t.starts_with("channel.goal.") => {
            let kind = match t {
                "channel.goal.begin" => "GoalBegin",
                "channel.goal.end" => "GoalEnd",
                _ => "GoalProgress",
            };
            let a = sb_core::args! {
                "goal.id" => e["id"], "goal.type" => e["type"], "goal.description" => e["description"],
                "goal.current" => e["current_amount"], "goal.target" => e["target_amount"],
                "goal.achieved" => e["is_achieved"], "goal.startedAt" => e["started_at"], "goal.endedAt" => e["ended_at"],
            };
            vec![twitch(kind, a, e)]
        }
        "channel.ban" => {
            let permanent = e["is_permanent"].as_bool().unwrap_or(true);
            let mut a = base_user(e, "");
            a.insert("reason".into(), e["reason"].clone());
            a.insert("createdBy".into(), e["moderator_user_name"].clone());
            a.insert(
                "createdByUserName".into(),
                e["moderator_user_login"].clone(),
            );
            a.insert("createdById".into(), e["moderator_user_id"].clone());
            a.insert("isPermanent".into(), json!(permanent));
            a.insert("endsAt".into(), e["ends_at"].clone());
            if !permanent {
                let dur = match (
                    chrono::DateTime::parse_from_rfc3339(&s(&e["banned_at"])),
                    chrono::DateTime::parse_from_rfc3339(&s(&e["ends_at"])),
                ) {
                    (Ok(b), Ok(en)) => (en - b).num_seconds(),
                    _ => 0,
                };
                a.insert("duration".into(), json!(dur));
            }
            vec![twitch(
                if permanent {
                    "UserBanned"
                } else {
                    "UserTimedOut"
                },
                a,
                e,
            )]
        }
        "channel.unban" => {
            let mut a = base_user(e, "");
            a.insert("createdBy".into(), e["moderator_user_name"].clone());
            vec![twitch("UserUnbanned", a, e)]
        }
        "channel.moderator.add" => vec![twitch("ModeratorAdded", base_user(e, ""), e)],
        "channel.moderator.remove" => vec![twitch("ModeratorRemoved", base_user(e, ""), e)],
        "channel.vip.add" => vec![twitch("VipAdded", base_user(e, ""), e)],
        "channel.vip.remove" => vec![twitch("VipRemoved", base_user(e, ""), e)],
        "channel.shoutout.create" => {
            let mut a = base_user(e, "to_broadcaster_");
            a.insert("viewerCount".into(), e["viewer_count"].clone());
            a.insert("createdBy".into(), e["moderator_user_name"].clone());
            vec![twitch("ShoutoutCreated", a, e)]
        }
        "channel.shoutout.receive" => {
            let mut a = base_user(e, "from_broadcaster_");
            a.insert("viewerCount".into(), e["viewer_count"].clone());
            a.insert("viewers".into(), e["viewer_count"].clone());
            vec![twitch("ShoutoutReceived", a, e)]
        }
        "channel.chat.message_delete" => {
            let mut a = base_user(e, "target_");
            a.insert("msgId".into(), e["message_id"].clone());
            a.insert("messageId".into(), e["message_id"].clone());
            vec![twitch("ChatMessageDeleted", a, e)]
        }
        "channel.chat.clear" => vec![twitch("ChatCleared", Args::new(), e)],
        "channel.chat.clear_user_messages" => {
            vec![twitch("ChatUserCleared", base_user(e, "target_"), e)]
        }
        "channel.shared_chat.begin" => vec![gemeinsamer_chat("SharedChatSessionBegin", e)],
        "channel.shared_chat.update" => vec![gemeinsamer_chat("SharedChatSessionUpdate", e)],
        "channel.shared_chat.end" => vec![gemeinsamer_chat("SharedChatSessionEnd", e)],
        "channel.subscription.end" => {
            let mut a = base_user(e, "");
            a.insert("tier".into(), json!(tier_text(&s(&e["tier"]))));
            a.insert("isGift".into(), e["is_gift"].clone());
            vec![twitch("SubscriptionEnded", a, e)]
        }
        other => {
            tracing::debug!("EventSub {other} wird noch nicht übersetzt");
            vec![]
        }
    }
}

/// Stream Together beginnt, ändert sich oder endet
fn gemeinsamer_chat(kind: &str, e: &Value) -> Event {
    let mitstreamer = mitstreamer(e);
    let a = sb_core::args! {
        "sessionId" => e["session_id"],
        "hostUser" => e["host_broadcaster_user_name"],
        "hostUserName" => e["host_broadcaster_user_login"],
        "hostUserId" => e["host_broadcaster_user_id"],
        "participants" => mitstreamer.join(", "),
        "participantCount" => mitstreamer.len(),
    };
    twitch(kind, a, e)
}

/// Namen der anderen Kanäle im gemeinsamen Chat
pub(crate) fn mitstreamer(e: &Value) -> Vec<String> {
    e["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["broadcaster_user_id"] != e["broadcaster_user_id"])
        .map(|p| s(&p["broadcaster_user_name"]))
        .filter(|n| !n.is_empty())
        .collect()
}

fn poll(t: &str, e: &Value) -> Event {
    let status = s(&e["status"]);
    let kind = match t {
        "channel.poll.begin" => "PollCreated",
        "channel.poll.progress" => "PollUpdated",
        _ => match status.as_str() {
            "terminated" => "PollTerminated",
            "archived" => "PollArchived",
            _ => "PollCompleted",
        },
    };
    let mut a = sb_core::args! {
        "poll.Id" => e["id"], "poll.Title" => e["title"], "poll.StartedAt" => e["started_at"],
        "poll.EndsAt" => e["ends_at"], "poll.EndedAt" => e["ended_at"], "poll.Status" => e["status"],
    };
    let choices = e["choices"].as_array().cloned().unwrap_or_default();
    let mut total = 0;
    let mut best: Option<&Value> = None;
    for (i, c) in choices.iter().enumerate() {
        let votes = c["votes"].as_i64().unwrap_or(0);
        total += votes;
        a.insert(format!("poll.choice{i}.id"), c["id"].clone());
        a.insert(format!("poll.choice{i}.title"), c["title"].clone());
        a.insert(format!("poll.choice{i}.votes"), json!(votes));
        a.insert(format!("poll.choice{i}.totalVotes"), json!(votes));
        a.insert(
            format!("poll.choice{i}.channelPointsVotes"),
            c["channel_points_votes"].clone(),
        );
        if best.is_none_or(|b| votes > b["votes"].as_i64().unwrap_or(0)) {
            best = Some(c);
        }
    }
    a.insert("poll.choices.count".into(), json!(choices.len()));
    a.insert("poll.votes".into(), json!(total));
    a.insert("poll.totalVotes".into(), json!(total));
    if let Some(b) = best.filter(|_| kind != "PollCreated") {
        a.insert("poll.winningChoice.id".into(), b["id"].clone());
        a.insert("poll.winningChoice.title".into(), b["title"].clone());
        a.insert("poll.winningChoice.votes".into(), b["votes"].clone());
    }
    twitch(kind, a, e)
}

fn prediction(t: &str, e: &Value) -> Event {
    let kind = match t {
        "channel.prediction.begin" => "PredictionCreated",
        "channel.prediction.progress" => "PredictionUpdated",
        "channel.prediction.lock" => "PredictionLocked",
        _ if e["status"] == "canceled" => "PredictionCanceled",
        _ => "PredictionCompleted",
    };
    let mut a = sb_core::args! {
        "prediction.Id" => e["id"], "prediction.Title" => e["title"], "prediction.StartedAt" => e["started_at"],
        "prediction.LocksAt" => e["locks_at"], "prediction.Status" => e["status"],
    };
    let winner = s(&e["winning_outcome_id"]);
    let outcomes = e["outcomes"].as_array().cloned().unwrap_or_default();
    for (i, o) in outcomes.iter().enumerate() {
        a.insert(format!("prediction.outcome{i}.id"), o["id"].clone());
        a.insert(format!("prediction.outcome{i}.title"), o["title"].clone());
        a.insert(format!("prediction.outcome{i}.color"), o["color"].clone());
        a.insert(
            format!("prediction.outcome{i}.users"),
            json!(o["users"].as_i64().unwrap_or(0)),
        );
        a.insert(
            format!("prediction.outcome{i}.points"),
            json!(o["channel_points"].as_i64().unwrap_or(0)),
        );
        if !winner.is_empty() && s(&o["id"]) == winner {
            a.insert("prediction.winningOutcome.id".into(), o["id"].clone());
            a.insert("prediction.winningOutcome.title".into(), o["title"].clone());
            a.insert("prediction.winningOutcome.users".into(), o["users"].clone());
            a.insert(
                "prediction.winningOutcome.points".into(),
                o["channel_points"].clone(),
            );
        }
    }
    a.insert("prediction.outcomes.count".into(), json!(outcomes.len()));
    twitch(kind, a, e)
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
    // Stream Together: Bei Nachrichten aus dem Chat eines Mitstreamers steht dabei, aus welchem.
    // `is_source_only` ist nur gesetzt, solange der gemeinsame Chat läuft.
    let fremd = e["source_broadcaster_user_id"]
        .as_str()
        .is_some_and(|id| !id.is_empty() && e["broadcaster_user_id"] != id);
    let gemeinsam = fremd || e["is_source_only"].is_boolean();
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
    if gemeinsam {
        a.insert("isInSharedChat".into(), json!(true));
    }
    if fremd {
        a.insert("isFromSharedChatGuest".into(), json!(true));
        a.insert(
            "sharedChatSource".into(),
            e["source_broadcaster_user_name"].clone(),
        );
        a.insert(
            "sharedChatSourceLogin".into(),
            e["source_broadcaster_user_login"].clone(),
        );
        a.insert(
            "sharedChatSourceId".into(),
            e["source_broadcaster_user_id"].clone(),
        );
        // Moderiert den Chat, aus dem die Nachricht kommt (nicht den eigenen)
        let mod_dort = e["source_badges"].as_array().is_some_and(|b| {
            b.iter()
                .any(|x| x["set_id"] == "moderator" || x["set_id"] == "broadcaster")
        });
        a.insert("sharedChatMod".into(), json!(mod_dort));
    }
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
    let mut data = json!({
        "message": {
            "msgId": e["message_id"], "userId": e["chatter_user_id"], "username": e["chatter_user_login"],
            "displayName": e["chatter_user_name"], "message": text, "role": role, "subscriber": is_sub,
            "color": e["color"], "badges": e["badges"], "bits": bits, "fragments": e["message"]["fragments"],
            "isReply": !e["reply"].is_null(),
            "isInSharedChat": gemeinsam, "isFromSharedChatGuest": fremd,
        },
        "user": user,
        "text": text,
    });
    if fremd {
        data["message"]["sharedChatSource"] = json!({
            "id": e["source_broadcaster_user_id"], "login": e["source_broadcaster_user_login"],
            "name": e["source_broadcaster_user_name"], "type": "twitch",
        });
    }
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
    let now = chrono::Utc::now().to_rfc3339();
    let title = if recipient.is_empty() {
        "Test"
    } else {
        recipient
    };
    let ev = |t: &str, v: Value| Some((t.to_string(), v));
    match kind.to_lowercase().as_str() {
        "poll" | "pollcompleted" => {
            return ev(
                "channel.poll.end",
                json!({
                    "id": "test", "title": title, "status": "completed", "started_at": now, "ended_at": now,
                    "choices": [ { "id": "a", "title": "Ja", "votes": amount.max(1) + 2 }, { "id": "b", "title": "Nein", "votes": 1 } ],
                }),
            );
        }
        "pollcreated" => {
            return ev(
                "channel.poll.begin",
                json!({
                    "id": "test", "title": title, "started_at": now, "ends_at": now,
                    "choices": [ { "id": "a", "title": "Ja" }, { "id": "b", "title": "Nein" } ],
                }),
            );
        }
        "prediction" | "predictioncreated" => {
            return ev(
                "channel.prediction.begin",
                json!({
                    "id": "test", "title": title, "started_at": now, "locks_at": now,
                    "outcomes": [ { "id": "a", "title": "Ja", "color": "blue" }, { "id": "b", "title": "Nein", "color": "pink" } ],
                }),
            );
        }
        "predictioncompleted" => {
            return ev(
                "channel.prediction.end",
                json!({
                    "id": "test", "title": title, "status": "resolved", "winning_outcome_id": "a",
                    "outcomes": [ { "id": "a", "title": "Ja", "color": "blue", "users": 3, "channel_points": 500 }, { "id": "b", "title": "Nein", "color": "pink", "users": 1, "channel_points": 100 } ],
                }),
            );
        }
        "hypetrain" | "hypetrainstart" => {
            return ev(
                "channel.hype_train.begin",
                json!({
                    "id": "test", "level": amount.max(1), "total": 500, "progress": 250, "goal": 1000, "started_at": now, "expires_at": now,
                    "top_contributions": [ { "user_id": "999", "user_login": login, "user_name": user, "type": "bits", "total": 250 } ],
                }),
            );
        }
        "adrun" | "ad" => {
            return ev(
                "channel.ad_break.begin",
                json!({
                    "duration_seconds": if amount > 1 { amount } else { 90 }, "started_at": now, "is_automatic": false,
                    "requester_user_id": "1", "requester_user_login": login, "requester_user_name": user,
                }),
            );
        }
        "timeout" | "ban" => {
            let permanent = kind.eq_ignore_ascii_case("ban");
            let ends =
                (chrono::Utc::now() + chrono::Duration::seconds(amount.max(60))).to_rfc3339();
            return ev(
                "channel.ban",
                json!({
                    "user_id": "999", "user_login": login, "user_name": user, "reason": title,
                    "moderator_user_id": "1", "moderator_user_login": "mod", "moderator_user_name": "Mod",
                    "banned_at": now, "ends_at": if permanent { Value::Null } else { json!(ends) }, "is_permanent": permanent,
                }),
            );
        }
        "shoutoutreceived" => {
            return ev(
                "channel.shoutout.receive",
                json!({
                    "from_broadcaster_user_id": "999", "from_broadcaster_user_login": login, "from_broadcaster_user_name": user,
                    "viewer_count": amount.max(1), "started_at": now,
                }),
            );
        }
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
    fn stream_together_erkennen() {
        let mut e = json!({
            "broadcaster_user_id": "1", "chatter_user_id": "9", "chatter_user_login": "gast", "chatter_user_name": "Gast",
            "message_id": "a", "message": { "text": "!so", "fragments": [] },
            "badges": [], "source_badges": null, "source_broadcaster_user_id": null, "is_source_only": null,
        });
        let ev = &map("channel.chat.message", &e)[0];
        assert!(!ev.fremd());
        assert!(!ev.args.contains_key("isInSharedChat"));

        // eigene Nachricht, während der gemeinsame Chat läuft
        e["is_source_only"] = json!(false);
        let ev = &map("channel.chat.message", &e)[0];
        assert!(!ev.fremd());
        assert_eq!(ev.args["isInSharedChat"], json!(true));

        // Kopie aus dem Chat eines Mitstreamers; Rechte dort gelten hier nicht
        e["source_broadcaster_user_id"] = json!("2");
        e["source_broadcaster_user_login"] = json!("anna");
        e["source_broadcaster_user_name"] = json!("Anna");
        e["source_badges"] = json!([{ "set_id": "moderator" }]);
        let ev = &map("channel.chat.message", &e)[0];
        assert!(ev.fremd());
        assert_eq!(ev.args["sharedChatSource"], json!("Anna"));
        assert_eq!(ev.args["sharedChatMod"], json!(true));
        assert_eq!(ev.args["isModerator"], json!(false));
        assert_eq!(
            ev.data["message"]["sharedChatSource"]["login"],
            json!("anna")
        );

        let ev = &map(
            "channel.shared_chat.begin",
            &json!({
                "session_id": "s", "broadcaster_user_id": "1", "host_broadcaster_user_name": "Anna",
                "participants": [
                    { "broadcaster_user_id": "1", "broadcaster_user_name": "Ich" },
                    { "broadcaster_user_id": "2", "broadcaster_user_name": "Anna" },
                ],
            }),
        )[0];
        assert_eq!(ev.name(), "Twitch.SharedChatSessionBegin");
        assert_eq!(ev.args["participants"], json!("Anna"));
    }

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

        let (t, e) = sample("poll", "X", 3, "Lieblingsspiel?", "").unwrap();
        let ev = &map(&t, &e)[0];
        assert_eq!(ev.name(), "Twitch.PollCompleted");
        assert_eq!(ev.args["poll.winningChoice.title"], json!("Ja"));
        assert_eq!(ev.args["poll.totalVotes"], json!(6));

        let (t, e) = sample("predictioncompleted", "X", 1, "", "").unwrap();
        let ev = &map(&t, &e)[0];
        assert_eq!(ev.name(), "Twitch.PredictionCompleted");
        assert_eq!(ev.args["prediction.winningOutcome.title"], json!("Ja"));

        let (t, e) = sample("timeout", "Troll", 300, "Spam", "").unwrap();
        let ev = &map(&t, &e)[0];
        assert_eq!(ev.name(), "Twitch.UserTimedOut");
        assert_eq!(ev.args["duration"], json!(300));
        assert_eq!(ev.args["reason"], json!("Spam"));

        let (t, e) = sample("hypetrain", "X", 2, "", "").unwrap();
        let ev = &map(&t, &e)[0];
        assert_eq!(ev.name(), "Twitch.HypeTrainStart");
        assert_eq!(ev.args["percent"], json!(25.0));
    }

    #[test]
    fn eigener_raid() {
        let e = serde_json::json!({ "to_broadcaster_user_id": "9", "to_broadcaster_user_login": "ziel", "to_broadcaster_user_name": "Ziel", "viewers": 12 });
        let ev = map("channel.raid", &e);
        assert_eq!(ev[0].kind, "RaidSent");
        assert_eq!(ev[0].args["toUserLogin"], serde_json::json!("ziel"));
    }
}
