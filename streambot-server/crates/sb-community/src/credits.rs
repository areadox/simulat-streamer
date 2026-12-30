//! Abspann-Credits wie in Streamer.bot: sammelt ab Streamstart, wer gefolgt, abonniert,
//! verschenkt, gecheert, geraidet oder im Chat geschrieben hat. `GetCredits` über den
//! WebSocket liefert das im Streamer.bot-Format `{credits:{events:{…}, users:{…}}}`.

use sb_core::Event;
use sb_core::gemeinsam::Was;
use sb_core::util::value_to_text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) const SETTINGS_KEY: &str = "credits";

/// Ein Eintrag: Anzeigename und (falls sinnvoll) eine Zahl, z. B. Bits oder Raid-Zuschauer.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Eintrag {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Credits {
    /// Liste → Einträge in Reihenfolge des Auftretens (z. B. "follow", "cheer", "raided")
    #[serde(default)]
    pub events: BTreeMap<String, Vec<Eintrag>>,
    /// "chatters", "moderators", "vips", "subscribers"
    #[serde(default)]
    pub users: BTreeMap<String, Vec<Eintrag>>,
}

impl Credits {
    /// Fügt einen Namen hinzu; doppelte Namen werden zusammengefasst und Zahlen addiert.
    /// Gibt `true` zurück, wenn sich etwas geändert hat.
    fn add(list: &mut Vec<Eintrag>, name: &str, amount: Option<i64>) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        if let Some(e) = list.iter_mut().find(|e| e.name.eq_ignore_ascii_case(name)) {
            match amount {
                Some(n) if n != 0 => {
                    e.amount = Some(e.amount.unwrap_or(0) + n);
                    true
                }
                _ => false,
            }
        } else {
            list.push(Eintrag {
                name: name.to_string(),
                amount,
            });
            true
        }
    }

    fn event(&mut self, liste: &str, name: &str, amount: Option<i64>) -> bool {
        Self::add(self.events.entry(liste.into()).or_default(), name, amount)
    }

    fn user(&mut self, liste: &str, name: &str) -> bool {
        Self::add(self.users.entry(liste.into()).or_default(), name, None)
    }

    /// Verarbeitet ein Ereignis. `true` = Credits haben sich geändert.
    pub fn on_event(&mut self, ev: &Event) -> bool {
        let a = &ev.args;
        let t = |k: &str| a.get(k).map(value_to_text).unwrap_or_default();
        let n = |k: &str| {
            a.get(k).and_then(|x| {
                x.as_i64()
                    .or_else(|| x.as_f64().map(|f| f as i64))
                    .or_else(|| x.as_str()?.trim().parse().ok())
            })
        };
        let anonym = a
            .get("anonymous")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let wer = if anonym {
            "Anonym".to_string()
        } else {
            t("user")
        };
        match (ev.source.as_str(), ev.kind.as_str()) {
            ("Twitch" | "Kick", "Follow") => self.event("follow", &wer, None),
            ("Twitch", "Sub") | ("YouTube", "NewSponsor") | ("Kick", "Subscription") => {
                self.event("sub", &wer, None)
            }
            ("Twitch", "ReSub") | ("YouTube", "MemberMileStone") | ("Kick", "Resubscription") => {
                self.event("resub", &wer, n("cumulative").filter(|m| *m > 0))
            }
            ("Twitch", "GiftSub") | ("Kick", "GiftSubscription") => {
                // Gift-Subs aus einer Bombe zählen bei der Bombe
                if a.get("fromSubBomb")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false)
                {
                    return false;
                }
                self.event("giftsub", &wer, Some(1))
            }
            ("Twitch", "GiftBomb")
            | ("YouTube", "MembershipGift")
            | ("Kick", "MassGiftSubscription") => {
                self.event("giftbomb", &wer, Some(n("gifts").unwrap_or(1)))
            }
            ("Twitch", "Cheer") => self.event("cheer", &wer, Some(n("bits").unwrap_or(0))),
            ("Twitch", "Raid") => self.event("raided", &wer, Some(n("viewers").unwrap_or(0))),
            ("Twitch", "HypeTrainEnd") => {
                let mut geaendert = false;
                for i in 0..10 {
                    let name = t(&format!("top.{i}.user"));
                    if name.is_empty() {
                        break;
                    }
                    geaendert |= self.event("hypeTrain", &name, None);
                }
                geaendert
            }
            _ if ev.is_echo() || ev.is_chat() && !ev.darf(Was::Zaehlen) => false,
            _ if ev.is_chat() => {
                let name = t("user");
                let ja = |k: &str| a.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
                if ja("isBroadcaster") {
                    return false;
                }
                let mut g = self.user("chatters", &name);
                if ja("isModerator") {
                    g |= self.user("moderators", &name);
                }
                if ja("isVip") {
                    g |= self.user("vips", &name);
                }
                if ja("isSubscribed") {
                    g |= self.user("subscribers", &name);
                }
                g
            }
            ("StreamElements", "Tip")
            | ("Streamlabs", "Donation")
            | ("Kofi", "Donation")
            | ("PayPal", "Donation")
            | ("YouTube", "SuperChat" | "SuperSticker") => {
                let betrag = a.get("amount").and_then(|x| x.as_f64()).unwrap_or(0.0);
                self.event("donation", &t("user"), Some(betrag.round() as i64))
            }
            _ => false,
        }
    }

    /// Antwort für `GetCredits` (Streamer.bot-Format)
    pub fn to_sb(&self) -> Value {
        let liste = |m: &BTreeMap<String, Vec<Eintrag>>| -> Value {
            let mut o = serde_json::Map::new();
            for (k, v) in m {
                let werte: Vec<Value> = v
                    .iter()
                    .map(|e| match e.amount {
                        Some(n) => json!({ "name": e.name, "amount": n }),
                        None => json!(e.name),
                    })
                    .collect();
                o.insert(k.clone(), Value::Array(werte));
            }
            Value::Object(o)
        };
        json!({ "credits": { "events": liste(&self.events), "users": liste(&self.users), "custom": {} } })
    }

    pub fn demo() -> Self {
        let mut c = Credits::default();
        c.event("follow", "NightCityRunner", None);
        c.event("follow", "Panam_Fan", None);
        c.event("sub", "Chromefox", None);
        c.event("resub", "V_the_Merc", Some(14));
        c.event("giftbomb", "Arasaka_Exec", Some(10));
        c.event("cheer", "WortgewandtPro", Some(500));
        c.event("raided", "NetwatchAgent", Some(42));
        for n in ["NightCityRunner", "Chromefox", "Jackie_W", "Judy_Alvarez"] {
            c.user("chatters", n);
        }
        c.user("moderators", "Jackie_W");
        c.user("vips", "Judy_Alvarez");
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::args;

    #[test]
    fn sammelt_und_fasst_zusammen() {
        let mut c = Credits::default();
        assert!(c.on_event(&Event::new(
            "Twitch",
            "Cheer",
            args! { "user" => "Foo", "bits" => 100 }
        )));
        assert!(c.on_event(&Event::new(
            "Twitch",
            "Cheer",
            args! { "user" => "foo", "bits" => 50 }
        )));
        assert!(c.on_event(&Event::new("Twitch", "Follow", args! { "user" => "Bar" })));
        assert!(!c.on_event(&Event::new("Twitch", "Follow", args! { "user" => "bar" })));
        assert!(c.on_event(&Event::new(
            "Twitch",
            "ChatMessage",
            args! { "user" => "Mod1", "isModerator" => true, "isVip" => false, "isSubscribed" => true }
        )));
        assert!(!c.on_event(&Event::new(
            "Twitch",
            "GiftSub",
            args! { "user" => "X", "fromSubBomb" => true }
        )));
        let v = c.to_sb();
        assert_eq!(
            v["credits"]["events"]["cheer"][0],
            json!({ "name": "Foo", "amount": 150 })
        );
        assert_eq!(v["credits"]["events"]["follow"], json!(["Bar"]));
        assert_eq!(v["credits"]["users"]["moderators"], json!(["Mod1"]));
        assert_eq!(v["credits"]["users"]["subscribers"], json!(["Mod1"]));
        assert!(v["credits"]["events"].get("giftsub").is_none());
    }
}
