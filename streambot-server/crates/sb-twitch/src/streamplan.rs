//! Streamplan des Kanals: Termine lesen, anlegen, ändern, absagen und löschen, dazu die Pause (Urlaub).

use crate::Twitch;
use crate::manage::{flag, num, p, reg};
use anyhow::{Result, anyhow, bail};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use reqwest::Method;
use sb_core::CoreRef;
use serde_json::{Value, json};
use std::sync::Arc;

/// Twitch liefert höchstens 25 Termine je Seite
const MAX_SEITEN: usize = 20;

fn zeit(text: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text.trim())
        .map(|t| t.to_utc())
        .map_err(|_| anyhow!("Ungültige Zeitangabe: {text}"))
}

fn iso(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Eine Serie beginnt für Twitch immer mit dem nächsten Termin in der Zukunft.
fn naechste_woche(mut t: DateTime<Utc>, jetzt: DateTime<Utc>) -> DateTime<Utc> {
    while t <= jetzt {
        t += Duration::weeks(1);
    }
    t
}

fn zeitzone(v: &Value) -> Result<String> {
    let z = p(v, "timezone");
    if z.is_empty() {
        bail!("Zeitzone fehlt, z. B. Europe/Berlin");
    }
    Ok(z)
}

/// Titel und Dauer prüfen und übernehmen, soweit angegeben.
fn titel_und_dauer(v: &Value, body: &mut Value) -> Result<()> {
    if v.get("title").is_some() {
        let t = p(v, "title").trim().to_string();
        if t.chars().count() > 140 {
            bail!("Der Titel darf höchstens 140 Zeichen haben");
        }
        body["title"] = json!(t);
    }
    if let Some(d) = num(v, "duration") {
        if !(30..=1380).contains(&d) {
            bail!("Ein Termin dauert mindestens 30 Minuten und höchstens 23 Stunden");
        }
        body["duration"] = json!(d);
    }
    Ok(())
}

/// Angaben, mit denen sich ein vorhandener Termin gleich wieder anlegen lässt.
fn als_neuer_termin(s: &Value, zone: &str, jetzt: DateTime<Utc>) -> Result<Value> {
    let (start, ende) = (zeit(&p(s, "start_time"))?, zeit(&p(s, "end_time"))?);
    let mut b = json!({
        "start_time": iso(naechste_woche(start, jetzt)),
        "timezone": zone,
        "duration": (ende - start).num_minutes(),
        "is_recurring": true,
        "title": p(s, "title"),
    });
    if let Some(id) = s["category"]["id"].as_str() {
        b["category_id"] = json!(id);
    }
    Ok(b)
}

impl Twitch {
    /// Alle Termine zwischen `von` und `bis`.
    async fn streamplan(&self, v: &Value) -> Result<Value> {
        let b = self.broadcaster_id()?;
        let von = match p(v, "from") {
            t if t.is_empty() => Utc::now(),
            t => zeit(&t)?,
        };
        let bis = match p(v, "to") {
            t if t.is_empty() => von + Duration::weeks(1),
            t => zeit(&t)?,
        };
        let mut termine = Vec::new();
        let mut urlaub = Value::Null;
        let mut nach = String::new();
        for _ in 0..MAX_SEITEN {
            let mut q = vec![
                ("broadcaster_id", b.clone()),
                ("start_time", iso(von)),
                ("first", "25".to_string()),
            ];
            if !nach.is_empty() {
                q.push(("after", nach.clone()));
            }
            let r = match self.call(Method::GET, "/schedule", &q, None).await {
                Ok(r) => r,
                // so antwortet Twitch, solange noch nichts eingetragen ist
                Err(e) if e.to_string().starts_with("Twitch /schedule: 404") => break,
                Err(e) => return Err(e),
            };
            urlaub = r["data"]["vacation"].clone();
            let mut fertig = true;
            for s in r["data"]["segments"].as_array().into_iter().flatten() {
                fertig = zeit(&p(s, "start_time")).is_ok_and(|t| t >= bis);
                if !fertig {
                    termine.push(s.clone());
                }
            }
            nach = p(&r["pagination"], "cursor");
            if fertig || nach.is_empty() {
                break;
            }
        }
        // einzelne Termine erlaubt Twitch nur Affiliates und Partnern
        let ich = self
            .call(Method::GET, "/users", &[("id", b)], None)
            .await
            .unwrap_or_default();
        Ok(json!({
            "segments": termine,
            "vacation": urlaub,
            "singleAllowed": ich["data"][0]["broadcaster_type"] != json!(""),
        }))
    }

    async fn segment(&self, methode: Method, id: &str, body: Option<&Value>) -> Result<Value> {
        let mut q = vec![("broadcaster_id", self.broadcaster_id()?)];
        if methode != Method::POST {
            if id.is_empty() {
                bail!("Termin fehlt (id)");
            }
            q.push(("id", id.to_string()));
        }
        let r = self.call(methode, "/schedule/segment", &q, body).await?;
        Ok(r["data"]["segments"][0].clone())
    }

    async fn termin_anlegen(&self, v: &Value) -> Result<Value> {
        let serie = flag(v, "recurring").unwrap_or(true);
        let mut body = json!({
            "start_time": iso(zeit(&p(v, "start"))?),
            "timezone": zeitzone(v)?,
            "duration": 240,
            "is_recurring": serie,
        });
        titel_und_dauer(v, &mut body)?;
        let spiel = p(v, "category");
        if !spiel.trim().is_empty() {
            body["category_id"] = json!(self.category_id(spiel.trim()).await?);
        }
        self.segment(Method::POST, "", Some(&body)).await
    }

    async fn termin_aendern(&self, v: &Value) -> Result<Value> {
        let id = p(v, "id");
        let mut body = json!({});
        titel_und_dauer(v, &mut body)?;
        if v.get("category").is_some() {
            let spiel = p(v, "category");
            // leer = Kategorie entfernen
            body["category_id"] = json!(match spiel.trim() {
                "" => String::new(),
                s => self.category_id(s).await?,
            });
        }
        if v.get("start").is_none() {
            return self.segment(Method::PATCH, &id, Some(&body)).await;
        }
        let start = zeit(&p(v, "start"))?;
        let zone = zeitzone(v)?;
        let q = [
            ("broadcaster_id", self.broadcaster_id()?),
            ("id", id.clone()),
        ];
        let r = self.call(Method::GET, "/schedule", &q, None).await?;
        let alt = &r["data"]["segments"][0];
        if alt["is_recurring"] != json!(true) {
            body["start_time"] = json!(iso(start));
            body["timezone"] = json!(zone);
            return self.segment(Method::PATCH, &id, Some(&body)).await;
        }
        // Den Beginn einer Serie lässt Twitch nicht ändern: alte löschen, neue anlegen. In dieser
        // Reihenfolge, weil sich Serien nicht überschneiden dürfen.
        let alter = als_neuer_termin(alt, &zone, Utc::now())?;
        let mut neu = alter.clone();
        if let (Some(n), Some(b)) = (neu.as_object_mut(), body.as_object()) {
            n.extend(b.clone());
        }
        neu["start_time"] = json!(iso(naechste_woche(start, Utc::now())));
        self.segment(Method::DELETE, &id, None).await?;
        match self.segment(Method::POST, "", Some(&neu)).await {
            Ok(s) => Ok(s),
            Err(e) => match self.segment(Method::POST, "", Some(&alter)).await {
                Ok(_) => Err(e),
                Err(_) => bail!(
                    "Der Termin ließ sich nicht verschieben und steht nicht mehr im Plan, bitte neu anlegen: {e}"
                ),
            },
        }
    }

    async fn urlaub(&self, v: &Value) -> Result<()> {
        let mut q = vec![("broadcaster_id", self.broadcaster_id()?)];
        let an = flag(v, "enabled").unwrap_or(true);
        q.push(("is_vacation_enabled", an.to_string()));
        if an {
            let (von, bis) = (zeit(&p(v, "from"))?, zeit(&p(v, "to"))?);
            if bis <= von {
                bail!("Das Ende muss nach dem Anfang liegen");
            }
            q.push(("vacation_start_time", iso(von)));
            q.push(("vacation_end_time", iso(bis)));
            q.push(("timezone", zeitzone(v)?));
        }
        self.call(Method::PATCH, "/schedule/settings", &q, None)
            .await?;
        Ok(())
    }
}

pub fn register_ops(core: &CoreRef, tw: &Arc<Twitch>) {
    reg(
        core,
        tw,
        "twitch.schedule",
        "Streamplan lesen. {from?, to? (RFC 3339, sonst die nächsten 7 Tage)}. Ergebnis: {segments, vacation, singleAllowed}",
        |t, v| async move { t.streamplan(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.scheduleAdd",
        "Termin in den Streamplan eintragen. {start (RFC 3339), timezone (z. B. Europe/Berlin), duration? (Min.), recurring? (jede Woche), title?, category?}",
        |t, v| async move { t.termin_anlegen(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.scheduleUpdate",
        "Termin im Streamplan ändern, bei einer Serie alle Wochen. {id, title?, category?, duration?, start? (dann auch timezone)}",
        |t, v| async move { t.termin_aendern(&v).await },
    );
    reg(
        core,
        tw,
        "twitch.scheduleCancel",
        "Termin absagen, bei einer Serie nur den nächsten. {id, canceled? (false = findet doch statt)}",
        |t, v| async move {
            let ab = flag(&v, "canceled").unwrap_or(true);
            t.segment(
                Method::PATCH,
                &p(&v, "id"),
                Some(&json!({ "is_canceled": ab })),
            )
            .await
        },
    );
    reg(
        core,
        tw,
        "twitch.scheduleDelete",
        "Termin aus dem Streamplan löschen, bei einer Serie alle Wochen. {id}",
        |t, v| async move { t.segment(Method::DELETE, &p(&v, "id"), None).await },
    );
    reg(
        core,
        tw,
        "twitch.scheduleVacation",
        "Pause im Streamplan. {from, to, timezone} oder {enabled: false} zum Beenden",
        |t, v| async move {
            t.urlaub(&v).await?;
            Ok(Value::Null)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serie_beginnt_in_der_zukunft() {
        let z = |t| zeit(t).unwrap();
        let jetzt = z("2026-12-28T12:00:00Z");
        assert_eq!(
            naechste_woche(z("2026-12-14T19:00:00Z"), jetzt),
            z("2026-12-28T19:00:00Z")
        );
        assert_eq!(
            naechste_woche(z("2026-12-28T12:00:00Z"), jetzt),
            z("2027-01-04T12:00:00Z")
        );
        assert_eq!(
            naechste_woche(z("2027-02-01T12:00:00Z"), jetzt),
            z("2027-02-01T12:00:00Z")
        );
    }

    #[test]
    fn alter_termin_bleibt_vollstaendig() {
        let s = json!({
            "id": "x", "start_time": "2026-12-29T19:00:00Z", "end_time": "2026-12-29T22:30:00Z",
            "title": "Abend", "category": { "id": "42", "name": "Spiel" }, "is_recurring": true,
        });
        let b = als_neuer_termin(&s, "Europe/Berlin", zeit("2026-12-28T00:00:00Z").unwrap());
        assert_eq!(
            b.unwrap(),
            json!({
                "start_time": "2026-12-29T19:00:00Z", "timezone": "Europe/Berlin", "duration": 210,
                "is_recurring": true, "title": "Abend", "category_id": "42",
            })
        );
    }

    #[test]
    fn grenzen_von_twitch() {
        let pruefe = |v: Value| titel_und_dauer(&v, &mut json!({}));
        assert!(pruefe(json!({ "duration": 30, "title": "ä".repeat(140) })).is_ok());
        assert!(pruefe(json!({ "duration": 1380 })).is_ok());
        assert!(pruefe(json!({ "duration": 29 })).is_err());
        assert!(pruefe(json!({ "duration": 1381 })).is_err());
        assert!(pruefe(json!({ "title": "ä".repeat(141) })).is_err());
    }
}
