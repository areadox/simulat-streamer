//! Automatik für Updates: sieht regelmäßig nach Neuerungen und installiert sie auf Wunsch von selbst.
//!
//! Auf dem Server und im Programm gleich: Die Automatik legt nur dieselben leeren Auftragsdateien ab
//! wie die Knöpfe in der Weboberfläche. Die Einstellung liest allein dieser Prozess.

use crate::http::{update_dir, update_stand};
use anyhow::{Result, bail};
use chrono::{DateTime, Local, NaiveTime, Utc};
use sb_core::CoreRef;
use sb_host::Host;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So oft wird nach Neuerungen gesehen.
const NACHSEHEN: Duration = Duration::from_secs(6 * 3600);
/// Ein gescheitertes Update derselben Version erst am nächsten Tag wieder versuchen.
const NOCHMAL_NACH: chrono::Duration = chrono::Duration::hours(20);
/// Danach gilt ein laufendes Update als abgebrochen (z. B. Neustart der VM mittendrin).
const LAEUFT_HOECHSTENS: chrono::Duration = chrono::Duration::hours(2);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modus {
    /// nur auf Knopfdruck nachsehen
    Aus,
    /// nachsehen und Bescheid sagen
    Melden,
    /// nachsehen und installieren
    Automatisch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Automatik {
    modus: Modus,
    /// zu jeder Uhrzeit installieren statt nur zwischen `von` und `bis`
    jederzeit: bool,
    /// Ortszeit, `HH:MM`
    von: String,
    bis: String,
}

fn uhrzeit(t: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(t, "%H:%M").ok()
}

impl Automatik {
    /// Ein PC ist nachts meist aus, deshalb gilt beim Programm ohne Einstellung jede Uhrzeit.
    fn vorgabe(programm: bool) -> Self {
        Automatik {
            modus: Modus::Melden,
            jederzeit: programm,
            von: "04:00".into(),
            bis: "06:00".into(),
        }
    }

    pub fn lesen(host: &Host) -> Self {
        std::fs::read_to_string(update_dir(host).join("automatik.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| Self::vorgabe(host.config.programm))
    }

    pub fn pruefen(&self) -> Result<()> {
        let (Some(von), Some(bis)) = (uhrzeit(&self.von), uhrzeit(&self.bis)) else {
            bail!("Uhrzeit bitte als HH:MM angeben");
        };
        if von == bis && !self.jederzeit {
            bail!("„von“ und „bis“ müssen verschieden sein");
        }
        Ok(())
    }

    pub fn speichern(&self, host: &Host) -> Result<()> {
        let dir = update_dir(host);
        std::fs::create_dir_all(&dir)?;
        schreiben(&dir.join("automatik.json"), &json!(self))
    }

    /// Darf um diese Uhrzeit installiert werden? Das Fenster kann über Mitternacht gehen.
    fn passt(&self, t: NaiveTime) -> bool {
        if self.jederzeit {
            return true;
        }
        match (uhrzeit(&self.von), uhrzeit(&self.bis)) {
            (Some(von), Some(bis)) if von <= bis => von <= t && t < bis,
            (Some(von), Some(bis)) => von <= t || t < bis,
            _ => false,
        }
    }
}

/// Leere Datei im Auftragsordner: Gibt es sie, kommen auch Vorabversionen in Frage. `update.sh` und
/// das Programm achten wie bei den Aufträgen nur darauf, ob sie da ist.
const VORABVERSIONEN: &str = "vorabversionen";

/// Nur stabile Versionen annehmen oder alle?
pub fn setze_vorab(host: &Host, an: bool) -> Result<()> {
    let dir = update_dir(host);
    std::fs::create_dir_all(&dir)?;
    let p = dir.join(VORABVERSIONEN);
    if an {
        std::fs::write(&p, b"")?;
    } else if p.exists() {
        std::fs::remove_file(&p)?;
    }
    sb_core::tools::setze_vorab(an);
    // die Liste der Neuerungen gehört noch zur anderen Auswahl
    std::fs::write(dir.join("pruefen"), b"")?;
    Ok(())
}

fn schreiben(p: &Path, v: &Value) -> Result<()> {
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, v.to_string())?;
    std::fs::rename(&tmp, p)?;
    Ok(())
}

fn zeit(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|t| t.to_utc())
}

/// Neueste Version, die jetzt installiert werden soll. `versuch` ist der letzte eigene Versuch.
fn faellig(
    a: &Automatik,
    stand: &Value,
    versuch: &Value,
    uhr: NaiveTime,
    jetzt: DateTime<Utc>,
) -> Option<String> {
    if a.modus != Modus::Automatisch || !a.passt(uhr) {
        return None;
    }
    let neu = stand["neu"][0]["hash"].as_str()?;
    let letztes = &stand["update"];
    if letztes["zustand"] == "laeuft"
        && zeit(&letztes["zeit"]).is_some_and(|t| jetzt - t < LAEUFT_HOECHSTENS)
    {
        return None;
    }
    if versuch["version"] == neu && zeit(&versuch["zeit"]).is_some_and(|t| jetzt - t < NOCHMAL_NACH)
    {
        return None;
    }
    Some(neu.to_string())
}

/// Streamt dieser Benutzer oder nimmt er auf? Fragt Multistream, OBS und die Plattformen.
async fn auf_sendung(core: &CoreRef) -> bool {
    if core
        .status()
        .get("multistream")
        .is_some_and(|m| matches!(m["eingang"].as_str(), Some("live" | "test")))
    {
        return true;
    }
    for anfrage in ["GetStreamStatus", "GetRecordStatus"] {
        let r = core
            .call_op("obs.request", json!({ "requestType": anfrage }))
            .await;
        if r.is_ok_and(|s| s["outputActive"] == true) {
            return true;
        }
    }
    core.call_op("zaehler.get", json!({}))
        .await
        .is_ok_and(|z| z["live"] == true)
}

async fn schritt(host: &Host, nachgesehen: &mut Option<Instant>) -> Result<()> {
    let a = Automatik::lesen(host);
    if a.modus == Modus::Aus {
        // beim Wiedereinschalten gleich nachsehen
        *nachgesehen = None;
        return Ok(());
    }
    let dir = update_dir(host);
    let stand = update_stand(host);
    // auf der VM noch nicht eingerichtet, oder es wartet schon ein Auftrag
    if stand.get("dienst").is_none() || dir.join("starten").exists() || dir.join("pruefen").exists()
    {
        return Ok(());
    }
    if nachgesehen.is_none_or(|t| t.elapsed() > NACHSEHEN) {
        std::fs::write(dir.join("pruefen"), b"")?;
        *nachgesehen = Some(Instant::now());
        return Ok(());
    }
    let p = dir.join("automatik-versuch.json");
    let versuch = std::fs::read_to_string(&p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let Some(neu) = faellig(&a, &stand, &versuch, Local::now().time(), Utc::now()) else {
        return Ok(());
    };
    for inst in host.instances() {
        if auf_sendung(&inst.core).await {
            return Ok(());
        }
    }
    schreiben(
        &p,
        &json!({ "version": neu, "zeit": Utc::now().to_rfc3339() }),
    )?;
    std::fs::write(dir.join("starten"), b"")?;
    tracing::info!("Automatisches Update auf {neu}");
    Ok(())
}

pub fn start(host: Arc<Host>) {
    sb_core::tools::setze_vorab(update_dir(&host).join(VORABVERSIONEN).exists());
    tokio::spawn(async move {
        let mut nachgesehen = None;
        tokio::time::sleep(Duration::from_secs(10)).await;
        loop {
            if let Err(e) = schritt(&host, &mut nachgesehen).await {
                tracing::warn!("Automatische Updates: {e:#}");
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn um(t: &str) -> NaiveTime {
        uhrzeit(t).unwrap()
    }

    fn auto(von: &str, bis: &str) -> Automatik {
        Automatik {
            modus: Modus::Automatisch,
            jederzeit: false,
            von: von.into(),
            bis: bis.into(),
        }
    }

    #[test]
    fn zeitfenster() {
        let a = auto("04:00", "06:00");
        assert!(a.passt(um("04:00")) && a.passt(um("05:59")));
        assert!(!a.passt(um("06:00")) && !a.passt(um("20:00")));
        let a = auto("23:00", "05:00");
        assert!(a.passt(um("23:30")) && a.passt(um("04:59")));
        assert!(!a.passt(um("05:00")) && !a.passt(um("12:00")));
        assert!(auto("04:00", "04:00").pruefen().is_err());
        assert!(auto("4 Uhr", "06:00").pruefen().is_err());
        let immer = Automatik::vorgabe(true);
        assert!(immer.pruefen().is_ok() && immer.passt(um("12:00")));
        assert_eq!(immer.modus, Modus::Melden);
    }

    #[test]
    fn wann_installiert_wird() {
        let a = auto("04:00", "06:00");
        let jetzt = Utc::now();
        let vor = |h: i64| json!((jetzt - chrono::Duration::hours(h)).to_rfc3339());
        let stand = json!({ "neu": [{ "hash": "bbb" }, { "hash": "aaa" }], "update": null });
        let f = |a: &Automatik, s: &Value, v: &Value| faellig(a, s, v, um("04:30"), jetzt);
        let null = Value::Null;
        assert_eq!(f(&a, &stand, &null).as_deref(), Some("bbb"));
        assert_eq!(faellig(&a, &stand, &null, um("12:00"), jetzt), None);
        assert_eq!(f(&a, &json!({ "neu": [] }), &null), None);
        for modus in [Modus::Aus, Modus::Melden] {
            let a = Automatik { modus, ..a.clone() };
            assert_eq!(f(&a, &stand, &null), None);
        }
        // gescheitert: dieselbe Version erst am nächsten Tag, eine neuere gleich
        assert_eq!(
            f(&a, &stand, &json!({ "version": "bbb", "zeit": vor(1) })),
            None
        );
        assert!(f(&a, &stand, &json!({ "version": "bbb", "zeit": vor(23) })).is_some());
        assert!(f(&a, &stand, &json!({ "version": "aaa", "zeit": vor(1) })).is_some());
        // läuft gerade eines, abwarten; ein hängengebliebenes zählt nicht
        let mut s = stand.clone();
        s["update"] = json!({ "zustand": "laeuft", "zeit": vor(1) });
        assert_eq!(f(&a, &s, &null), None);
        s["update"]["zeit"] = vor(5);
        assert!(f(&a, &s, &null).is_some());
    }

    #[tokio::test]
    async fn wartet_auf_streams() {
        let core = sb_core::Core::new(
            sb_core::Config::from_env(),
            sb_core::Store::in_memory().unwrap(),
        );
        // ohne OBS und Plattformen gibt es nichts abzuwarten
        assert!(!auf_sendung(&core).await);

        core.set_status("multistream", json!({ "eingang": "live" }));
        assert!(auf_sendung(&core).await);
        core.set_status("multistream", json!({ "eingang": "wartet" }));
        assert!(!auf_sendung(&core).await);

        for aktiv in ["GetStreamStatus", "GetRecordStatus"] {
            core.register_op("obs.request", "", move |_, v| async move {
                Ok(json!({ "outputActive": v["requestType"] == aktiv }))
            });
            assert!(auf_sendung(&core).await, "{aktiv}");
        }
        core.register_op("obs.request", "", |_, _| async {
            Ok(json!({ "outputActive": false }))
        });
        assert!(!auf_sendung(&core).await);
        core.register_op("zaehler.get", "", |_, _| async {
            Ok(json!({ "live": true }))
        });
        assert!(auf_sendung(&core).await);
    }
}
