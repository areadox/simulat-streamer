//! Eigenes Dashboard der Weboberfläche: Seiten mit frei angeordneten Kacheln. Der Server speichert
//! nur die Anordnung, was in den Kacheln steht, holt sich die Seite selbst (web/dashboard.js).

use crate::{CoreRef, Store};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const SETTINGS_KEY: &str = "dashboard";
const MAX_BYTES: usize = 500_000;

/// `stand` zählt mit jedem Speichern hoch, damit ein altes Fenster keine neuere Anordnung überschreibt.
#[derive(Default, Serialize, Deserialize)]
struct Dashboard {
    stand: u64,
    /// `null` = noch nie eingerichtet, dann zeigt die Seite ihre Vorgabe
    seiten: Value,
}

pub fn lesen(store: &Store) -> Value {
    json!(store.setting::<Dashboard>(SETTINGS_KEY).unwrap_or_default())
}

/// Speichern. Ohne `stand` (Import) wird immer überschrieben.
pub fn speichern(store: &Store, seiten: &Value, stand: Option<u64>) -> Result<u64> {
    let alt: Dashboard = store.setting(SETTINGS_KEY).unwrap_or_default();
    if stand.is_some_and(|s| s != alt.stand) {
        bail!("Das Dashboard wurde in einem anderen Fenster geändert");
    }
    let gueltig = seiten
        .as_array()
        .is_some_and(|l| !l.is_empty() && l.iter().all(|s| s["kacheln"].is_array()));
    if !gueltig {
        bail!("Ungültiges Dashboard");
    }
    if seiten.to_string().len() > MAX_BYTES {
        bail!("Das Dashboard ist zu groß");
    }
    let neu = Dashboard {
        stand: alt.stand + 1,
        seiten: seiten.clone(),
    };
    store.set_setting(SETTINGS_KEY, &neu)?;
    Ok(neu.stand)
}

pub fn register(core: &CoreRef) {
    core.register_op(
        "dashboard.get",
        "Seiten und Kacheln des Dashboards.",
        |c, _| async move { Ok(lesen(&c.store)) },
    );
    core.register_op(
        "dashboard.setzen",
        "Dashboard speichern. {seiten, stand (aus dashboard.get)}",
        |c, v| async move {
            let stand = v["stand"].as_u64().unwrap_or(0);
            Ok(json!({ "stand": speichern(&c.store, &v["seiten"], Some(stand))? }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altes_fenster_ueberschreibt_nichts() {
        let s = Store::in_memory().unwrap();
        assert_eq!(lesen(&s), json!({ "stand": 0, "seiten": null }));
        let a = json!([{ "id": "a", "kacheln": [{ "typ": "chat" }] }]);
        assert_eq!(speichern(&s, &a, Some(0)).unwrap(), 1);
        assert!(speichern(&s, &json!([{ "kacheln": [] }]), Some(0)).is_err());
        assert_eq!(lesen(&s), json!({ "stand": 1, "seiten": a }));
        assert_eq!(speichern(&s, &a, None).unwrap(), 2);
        for falsch in [json!(null), json!([]), json!([{ "id": "a" }])] {
            assert!(speichern(&s, &falsch, None).is_err());
        }
    }
}
