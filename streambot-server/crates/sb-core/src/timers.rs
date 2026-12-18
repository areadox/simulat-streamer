//! Timer: lösen `Timer.Elapsed` mit `timerName` aus.

use crate::event::Event;
use crate::{CoreRef, args};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::str::FromStr;
use uuid::Uuid;

fn next_due(t: &crate::model::Timer, from: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if let Some(expr) = t.cron.as_deref().filter(|c| !c.trim().is_empty()) {
        match cron::Schedule::from_str(expr) {
            // Cron in Ortszeit (Umgebungsvariable TZ), damit „jeden Tag um 20 Uhr“ stimmt
            Ok(s) => {
                return s
                    .after(&from.with_timezone(&chrono::Local))
                    .next()
                    .map(|d| d.with_timezone(&Utc));
            }
            Err(e) => {
                tracing::warn!("Timer „{}“: ungültiger Cron-Ausdruck {expr}: {e}", t.name);
                return None;
            }
        }
    }
    (t.interval > 0).then(|| from + chrono::Duration::seconds(t.interval as i64))
}

pub fn spawn(core: CoreRef) {
    let c = core.clone();
    c.spawn_task(async move {
        // Timer-ID -> (Einstellung als Text, nächster Zeitpunkt)
        let mut due: HashMap<Uuid, (String, DateTime<Utc>)> = HashMap::new();
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(500));
        loop {
            tick.tick().await;
            let now = Utc::now();
            let timers = core.store.timers();
            due.retain(|id, _| timers.iter().any(|t| t.id == *id && t.enabled));
            for t in timers.iter().filter(|t| t.enabled) {
                let sig = format!("{}|{:?}", t.interval, t.cron);
                let entry = due.get(&t.id);
                if entry.is_none_or(|(s, _)| *s != sig) {
                    match next_due(t, now) {
                        Some(n) => {
                            due.insert(t.id, (sig, n));
                        }
                        None => {
                            due.remove(&t.id);
                        }
                    }
                    continue;
                }
                let (_, when) = entry.unwrap();
                if *when <= now {
                    core.bus.publish(
                        Event::new("Timer", "Elapsed", args! {
                            "timerName" => t.name, "timerId" => t.id, "timerInterval" => t.interval
                        })
                        .internal(),
                    );
                    match next_due(t, now) {
                        Some(n) => {
                            due.insert(t.id, (sig, n));
                        }
                        None => {
                            due.remove(&t.id);
                        }
                    }
                }
            }
        }
    });
}
