//! Aktivitäten: Wer hat gefolgt, abonniert, gespendet, Kanalpunkte eingelöst …? Der Server schreibt
//! jedes dieser Ereignisse von Twitch, YouTube, Kick und den Spendendiensten in eine Liste, die auch
//! nach einem Neustart noch da ist. Gefiltert wird in der Datenbank, damit auch ältere Einträge
//! gefunden werden.

use anyhow::Result;
use sb_core::community::{Aktivitaet, AktivitaetenFilter};
use sb_core::util::value_to_text;
use sb_core::{CoreRef, Event};
use serde_json::{Value, json};

/// Höchstens so viele Einträge auf einmal
const MAX_SEITE: usize = 500;

/// Übersetzt ein Ereignis in einen Eintrag; `None` = gehört nicht in die Liste.
pub(crate) fn eintrag(ev: &Event) -> Option<Aktivitaet> {
    let a = &ev.args;
    let text = |k: &str| a.get(k).map(value_to_text).unwrap_or_default();
    let zahl = |k: &str| text(k).trim().parse::<f64>().unwrap_or(0.0);
    let ja = |k: &str| a.get(k).and_then(Value::as_bool) == Some(true);
    let kind = ev.kind.as_str();
    // (Art, Wert, Titel): Der Titel ist je nach Art Belohnung, Stufe, Beschenkter oder Geschenk
    let (art, wert, titel) = match (ev.source.as_str(), kind) {
        ("Twitch" | "Kick", "Follow") => ("follow", 0.0, String::new()),
        ("Twitch", "Sub") => ("sub", 0.0, text("tier")),
        ("Twitch", "PrimePaidUpgrade" | "GiftPaidUpgrade") | ("Kick", "Subscription") => {
            ("sub", 0.0, String::new())
        }
        ("YouTube", "NewSponsor") => ("sub", 0.0, text("levelName")),
        ("Twitch", "ReSub") => ("resub", zahl("cumulative"), text("tier")),
        ("YouTube", "MemberMileStone") => ("resub", zahl("cumulative"), text("levelName")),
        ("Kick", "Resubscription") => ("resub", zahl("cumulative"), String::new()),
        // Viele Subs auf einmal sind ein Eintrag; die einzelnen Subs daraus kommen zusätzlich
        ("Twitch", "GiftBomb")
        | ("YouTube", "MembershipGift")
        | ("Kick", "MassGiftSubscription") => ("geschenkt", zahl("gifts"), String::new()),
        ("Twitch", "GiftSub") | ("Kick", "GiftSubscription") if !ja("fromSubBomb") => {
            ("geschenkt", 1.0, text("recipientUser"))
        }
        ("Twitch", "Cheer") => ("bits", zahl("bits"), String::new()),
        ("Kick", "KicksGifted") => ("bits", zahl("kicks"), text("giftName")),
        ("YouTube", "JewelsGifted") => ("bits", zahl("jewels"), text("giftName")),
        ("Twitch", "Raid") => ("raid", zahl("viewers"), String::new()),
        ("Twitch" | "Kick", "RewardRedemption") => {
            ("punkte", zahl("rewardCost"), text("rewardName"))
        }
        ("StreamElements", "Tip")
        | ("Streamlabs", "Donation")
        | ("PayPal", "Donation")
        | ("YouTube", "SuperChat" | "SuperSticker") => ("spende", zahl("amount"), String::new()),
        ("Kofi", "Donation" | "ShopOrder" | "Commission") => {
            ("spende", zahl("amount"), String::new())
        }
        ("Kofi", "Subscription" | "Resubscription") => ("spende", zahl("amount"), text("tier")),
        _ => return None,
    };
    let anonym = ja("anonymous") || ja("isAnonymous");
    Some(Aktivitaet {
        nr: 0,
        t: ev.timestamp.timestamp(),
        quelle: ev.source.clone(),
        art: art.into(),
        name: if anonym {
            String::new()
        } else {
            Some(text("user"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| text("userName"))
        },
        wert,
        waehrung: if art == "spende" {
            text("currency").to_uppercase()
        } else {
            String::new()
        },
        titel,
        text: if art == "punkte" {
            text("rawInput")
        } else {
            text("message")
        },
        test: ja("isTest"),
    })
}

fn filter(v: &Value) -> AktivitaetenFilter {
    let liste = |k: &str| {
        v[k].as_array().map(|l| {
            l.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
    };
    AktivitaetenFilter {
        arten: liste("arten"),
        quellen: liste("quellen"),
        suche: v["suche"].as_str().unwrap_or_default().trim().to_string(),
        seit: crate::num(v, "seit").unwrap_or(0),
        ohne_tests: v["ohneTests"] == json!(true),
        vor: crate::num(v, "vor"),
        anzahl: crate::num(v, "anzahl")
            .map_or(100, |n| n.max(1) as usize)
            .min(MAX_SEITE),
    }
}

fn liste(core: &CoreRef, v: &Value) -> Result<Value> {
    let mut f = filter(v);
    if v["seit"] == json!("stream") {
        f.seit = core.store.letzter_streamstart()?.unwrap_or(0);
    }
    let (liste, mehr) = core.store.aktivitaeten(&f)?;
    Ok(json!({ "liste": liste, "mehr": mehr, "anzahl": core.store.aktivitaeten_je_art(&f)? }))
}

pub fn start(core: &CoreRef) {
    let c = core.clone();
    let mut rx = core.bus.subscribe();
    core.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if let Some(a) = eintrag(&ev)
                        && let Err(e) = c.store.aktivitaet_merken(&a)
                    {
                        tracing::warn!("Aktivität speichern: {e:#}");
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
    let c = core.clone();
    core.register_op(
        "aktivitaeten.liste",
        "Was Zuschauer getan haben, das Neueste zuerst. {arten? (Liste: follow, sub, resub, geschenkt, bits, raid, punkte, spende), quellen? (Liste, z. B. Twitch), suche?, seit? (Unix-Sekunden oder \"stream\"), ohneTests?, vor? (nr, zum Blättern), anzahl?}",
        move |_, v| {
            let c = c.clone();
            async move { liste(&c, &v) }
        },
    );
    let c = core.clone();
    core.register_op(
        "aktivitaeten.leeren",
        "Aktivitäten löschen. {nurTests? (true = nur die Test-Ereignisse)}",
        move |_, v| {
            let c = c.clone();
            async move {
                Ok(json!(
                    c.store.aktivitaeten_leeren(v["nurTests"] == json!(true))?
                ))
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Args, Config, Core, Store, args};

    fn core_mit(ereignisse: Vec<(&str, &str, Args)>) -> CoreRef {
        let core = Core::new(Config::from_env(), Store::in_memory().unwrap());
        for (quelle, art, a) in ereignisse {
            if let Some(e) = eintrag(&Event::new(quelle, art, a)) {
                core.store.aktivitaet_merken(&e).unwrap();
            }
        }
        core
    }

    fn namen(v: &Value) -> Vec<&str> {
        v["liste"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn gift_bombe_ist_ein_eintrag() {
        let einzeln =
            || args! { "user" => "Anna", "recipientUser" => "Ben", "fromSubBomb" => true };
        let core = core_mit(vec![
            (
                "Twitch",
                "GiftBomb",
                args! { "user" => "Anna", "gifts" => 2 },
            ),
            ("Twitch", "GiftSub", einzeln()),
            ("Twitch", "GiftSub", einzeln()),
            (
                "Kick",
                "GiftSubscription",
                args! { "user" => "Anonym", "anonymous" => true, "recipientUser" => "Cem", "fromSubBomb" => false },
            ),
            ("Twitch", "ChatMessage", args! { "user" => "Dora" }),
        ]);
        let v = liste(&core, &json!({})).unwrap();
        assert_eq!(namen(&v), ["", "Anna"]);
        assert_eq!(v["liste"][0]["titel"], json!("Cem"));
        assert_eq!(v["liste"][1]["wert"], json!(2.0));
        assert_eq!(v["anzahl"], json!({ "geschenkt": 2 }));
    }

    #[test]
    fn filtern_und_blaettern() {
        let core = core_mit(vec![
            ("Twitch", "Follow", args! { "user" => "Ärzte_Fan" }),
            ("Kick", "Follow", args! { "user" => "Ben" }),
            (
                "Twitch",
                "RewardRedemption",
                args! { "user" => "Cem", "rewardName" => "100% Hydrate", "rewardCost" => 300, "rawInput" => "Prost" },
            ),
            (
                "Kofi",
                "Donation",
                args! { "user" => "Dora", "amount" => 5.5, "currency" => "eur", "isTest" => true },
            ),
        ]);
        let l = |v: Value| liste(&core, &v).unwrap();
        assert_eq!(
            namen(&l(json!({ "arten": ["follow"] }))),
            ["Ben", "Ärzte_Fan"]
        );
        // die Anzahl je Art zählt auch, was gerade ausgeblendet ist
        assert_eq!(
            l(json!({ "arten": ["follow"], "ohneTests": true }))["anzahl"],
            json!({ "follow": 2, "punkte": 1 })
        );
        assert!(namen(&l(json!({ "arten": [] }))).is_empty());
        assert_eq!(namen(&l(json!({ "quellen": ["Kick"] }))), ["Ben"]);
        assert_eq!(namen(&l(json!({ "suche": "ÄRZTE" }))), ["Ärzte_Fan"]);
        assert_eq!(namen(&l(json!({ "suche": "0% hyd" }))), ["Cem"]);
        assert_eq!(namen(&l(json!({ "suche": "prost" }))), ["Cem"]);
        let spende = &l(json!({ "arten": ["spende"] }))["liste"][0];
        assert_eq!(
            (&spende["wert"], &spende["waehrung"], &spende["test"]),
            (&json!(5.5), &json!("EUR"), &json!(true))
        );

        let seite = l(json!({ "anzahl": 3 }));
        assert_eq!(
            (namen(&seite), &seite["mehr"]),
            (vec!["Dora", "Cem", "Ben"], &json!(true))
        );
        let weiter = l(json!({ "anzahl": 3, "vor": seite["liste"][2]["nr"] }));
        assert_eq!(
            (namen(&weiter), &weiter["mehr"]),
            (vec!["Ärzte_Fan"], &json!(false))
        );

        let morgen = chrono::Utc::now().timestamp() + 86400;
        assert!(namen(&l(json!({ "seit": morgen }))).is_empty());
        core.store
            .auswertung_speichern(morgen, &json!({}), "{}", 5)
            .unwrap();
        assert!(namen(&l(json!({ "seit": "stream" }))).is_empty());

        assert_eq!(core.store.aktivitaeten_leeren(true).unwrap(), 1);
        assert_eq!(core.store.aktivitaeten_leeren(false).unwrap(), 3);
    }
}
