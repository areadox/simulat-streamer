//! Mikrofon je Szene: in welchen OBS-Szenen die Zuschauer das Mikrofon hören.
//!
//! Beim Szenenwechsel schaltet der Server um. Ohne Regel für die neue Szene macht er nur rückgängig,
//! was er selbst stummgeschaltet hat. Wer von Hand umschaltet, hat bis zum nächsten Wechsel recht.
//! Der Abspann (ende.rs) schaltet über denselben Weg stumm, damit sich beide nicht in die Quere kommen.

use super::Multistream;
use crate::ende::Cfg;
use anyhow::{Result, bail};
use sb_core::Event;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

const KEY: &str = "obs.mikrofon";
/// Szene, für die zuletzt umgeschaltet wurde. Kommt nur die Verbindung zu OBS wieder, ändert sich
/// dadurch nichts an dem, was der Streamer inzwischen von Hand eingestellt hat.
const SZENE: &str = "obs.mikrofonSzene";
/// Gemerkt, welche Mikrofone der Server stummgeschaltet hat. Bleibt über einen Neustart
/// erhalten, sonst wäre das Mikrofon im nächsten Stream unbemerkt stumm.
const STUMM: &str = "ende.mikroStumm";
/// Quellenarten in OBS, die ein Mikrofon aufnehmen (Windows, macOS, Linux)
const MIKRO_ARTEN: [&str; 5] = [
    "wasapi_input_capture",
    "coreaudio_input_capture",
    "pulse_input_capture",
    "alsa_input_capture",
    "asio_input_capture",
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Regel {
    An,
    Stumm,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Einstellung {
    /// Audioquelle in OBS; leer = alle Mikrofone
    mikro: String,
    /// Szenen ohne Eintrag bleiben, wie sie sind
    szenen: BTreeMap<String, Regel>,
}

impl Multistream {
    fn mikro_einstellung(&self) -> Einstellung {
        self.core.store.setting(KEY).unwrap_or_default()
    }

    pub(crate) fn mikro_regel(&self, szene: &str) -> Option<Regel> {
        self.mikro_einstellung().szenen.get(szene).copied()
    }

    pub(crate) async fn aktuelle_szene(&self) -> Result<String> {
        let r = self.obs("GetCurrentProgramScene", json!({})).await?;
        match r["currentProgramSceneName"].as_str() {
            Some(s) => Ok(s.to_string()),
            None => bail!("OBS meldet keine Szene"),
        }
    }

    /// Namen aller Mikrofone in OBS: die festen aus Einstellungen → Audio und eigene Quellen.
    pub(crate) async fn mikrofone(&self) -> Result<Vec<String>> {
        let fest = self.obs("GetSpecialInputs", json!({})).await?;
        let mut namen: Vec<String> = ["mic1", "mic2", "mic3", "mic4"]
            .iter()
            .filter_map(|k| fest[*k].as_str())
            .map(String::from)
            .collect();
        let quellen = self.obs("GetInputList", json!({})).await?;
        for q in quellen["inputs"].as_array().into_iter().flatten() {
            let art = q["unversionedInputKind"].as_str().unwrap_or("");
            if let Some(n) = q["inputName"].as_str()
                && MIKRO_ARTEN.contains(&art)
                && !namen.iter().any(|x| x == n)
            {
                namen.push(n.to_string());
            }
        }
        Ok(namen)
    }

    async fn mikro_wahl(&self, mikro: &str) -> Result<Vec<String>> {
        if !mikro.is_empty() {
            return Ok(vec![mikro.to_string()]);
        }
        let namen = self.mikrofone().await?;
        if namen.is_empty() {
            tracing::warn!("Kein Mikrofon in OBS gefunden");
        }
        Ok(namen)
    }

    async fn ist_stumm(&self, name: &str) -> Result<bool> {
        let v = self
            .obs("GetInputMute", json!({ "inputName": name }))
            .await?;
        Ok(v["inputMuted"] == json!(true))
    }

    async fn stumm_setzen(&self, name: &str, stumm: bool) -> Result<()> {
        if self.ist_stumm(name).await? != stumm {
            self.obs(
                "SetInputMute",
                json!({ "inputName": name, "inputMuted": stumm }),
            )
            .await?;
            tracing::info!(
                "Mikrofon „{name}“ {}",
                if stumm {
                    "stummgeschaltet"
                } else {
                    "wieder an"
                }
            );
        }
        Ok(())
    }

    /// Mikrofone so schalten, wie es für diese Szene eingestellt ist.
    pub(crate) async fn mikro_schalten(&self, szene: &str, abspann: &Cfg) -> Result<()> {
        let _nur_einer = self.mikro_sperre.lock().await;
        let e = self.mikro_einstellung();
        let regel = e.szenen.get(szene).copied();
        let mut gemerkt: Vec<String> = self.core.store.setting(STUMM).unwrap_or_default();

        let mut stumm = vec![];
        if regel == Some(Regel::Stumm) {
            stumm = self.mikro_wahl(&e.mikro).await?;
        }
        if abspann.mikro_stumm && abspann.ist_szene(szene) {
            stumm.extend(self.mikro_wahl(&abspann.mikro).await?);
        }
        let mut an = gemerkt.clone();
        if regel == Some(Regel::An) {
            an.extend(self.mikro_wahl(&e.mikro).await?);
        }
        an.retain(|n| !stumm.contains(n));

        // Ist OBS gar nicht erreichbar, bleibt alles gemerkt bis zur nächsten Verbindung
        if !(stumm.is_empty() && an.is_empty()) {
            self.obs("GetVersion", json!({})).await?;
        }
        for n in stumm {
            let r = async {
                // erst merken, dann stummschalten. Was vorher schon stumm war, gehört dem Streamer.
                if !gemerkt.contains(&n) && !self.ist_stumm(&n).await? {
                    gemerkt.push(n.clone());
                    self.core.store.set_setting(STUMM, &gemerkt)?;
                }
                self.stumm_setzen(&n, true).await
            };
            if let Err(f) = r.await {
                tracing::warn!("Mikrofon „{n}“ stummschalten: {f}");
                // Verbindung weg? Dann gilt die Szene nicht als erledigt
                self.obs("GetVersion", json!({})).await?;
            }
        }
        for n in an {
            if let Err(f) = self.stumm_setzen(&n, false).await {
                tracing::warn!("Mikrofon „{n}“ wieder anschalten: {f}");
                self.obs("GetVersion", json!({})).await?;
            }
            gemerkt.retain(|x| *x != n);
        }
        self.core.store.set_setting(STUMM, &gemerkt)?;
        self.core.store.set_setting(SZENE, &szene)?;
        Ok(())
    }

    /// OBS oder Server neu gestartet oder Meldungen verpasst: nur schalten, wenn inzwischen eine
    /// andere Szene läuft.
    pub(crate) async fn mikro_nachholen(&self, abspann: &Cfg) -> Result<()> {
        let szene = self.aktuelle_szene().await?;
        if self.core.store.setting::<String>(SZENE).as_ref() == Some(&szene) {
            return Ok(());
        }
        self.mikro_schalten(&szene, abspann).await
    }

    /// Von Hand umgeschaltet, Szene oder Quelle umbenannt
    pub(crate) async fn mikro_ereignis(&self, ev: &Event) -> Result<()> {
        let text = |k: &str| ev.args.get(k).and_then(Value::as_str).unwrap_or("");
        match text("eventType") {
            // Wieder angeschaltet: Ab jetzt hat der Server es nicht mehr stummgeschaltet. Nachfragen,
            // weil die Meldung auch von einem eigenen, inzwischen überholten Umschalten kommen kann.
            "InputMuteStateChanged" if ev.args.get("inputMuted") == Some(&json!(false)) => {
                let _nur_einer = self.mikro_sperre.lock().await;
                let name = text("inputName");
                let mut gemerkt: Vec<String> = self.core.store.setting(STUMM).unwrap_or_default();
                if gemerkt.iter().any(|n| n == name) && !self.ist_stumm(name).await? {
                    gemerkt.retain(|n| n != name);
                    self.core.store.set_setting(STUMM, &gemerkt)?;
                }
            }
            "SceneNameChanged" => {
                let (alt, neu) = (text("oldSceneName"), text("sceneName"));
                let mut e = self.mikro_einstellung();
                if let Some(r) = e.szenen.remove(alt) {
                    e.szenen.insert(neu.to_string(), r);
                    self.core.store.set_setting(KEY, &e)?;
                }
                if self.core.store.setting::<String>(SZENE).as_deref() == Some(alt) {
                    self.core.store.set_setting(SZENE, &neu)?;
                }
            }
            "InputNameChanged" => {
                let (alt, neu) = (text("oldInputName"), text("inputName"));
                let mut e = self.mikro_einstellung();
                if !alt.is_empty() && e.mikro == alt {
                    e.mikro = neu.to_string();
                    self.core.store.set_setting(KEY, &e)?;
                }
                let mut gemerkt: Vec<String> = self.core.store.setting(STUMM).unwrap_or_default();
                if let Some(n) = gemerkt.iter_mut().find(|n| *n == alt) {
                    *n = neu.to_string();
                    self.core.store.set_setting(STUMM, &gemerkt)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn mikro_speichern(&self, v: &Value) -> Result<()> {
        let alt = self.mikro_einstellung();
        let mut neu = alt.clone();
        if let Some(m) = v["mikro"].as_str() {
            neu.mikro = m.to_string();
        }
        // einzeln je Szene, damit zwei offene Fenster sich nicht überschreiben
        for (szene, r) in v["szenen"].as_object().into_iter().flatten() {
            match r.as_str() {
                Some("an") => neu.szenen.insert(szene.clone(), Regel::An),
                Some("stumm") => neu.szenen.insert(szene.clone(), Regel::Stumm),
                Some("") | None => neu.szenen.remove(szene),
                Some(x) => bail!("Unbekannte Einstellung „{x}“ (an, stumm oder leer)"),
            };
        }
        self.core.store.set_setting(KEY, &neu)?;
        // Betrifft es die laufende Szene, gilt es sofort. Ohne OBS gilt es beim Verbinden.
        if let Ok(s) = self.aktuelle_szene().await
            && (alt.szenen.get(&s) != neu.szenen.get(&s)
                || alt.mikro != neu.mikro && neu.szenen.contains_key(&s))
        {
            self.mikro_schalten(&s, &self.ende_cfg().await).await?;
        }
        Ok(())
    }

    async fn mikro_json(&self) -> Value {
        let e = self.mikro_einstellung();
        let abspann = self.ende_cfg().await;
        let mut v = json!({
            "mikro": e.mikro,
            "szenen": e.szenen,
            // hier schaltet schon der Abspann stumm (klein geschrieben, leer = nirgends)
            "abspann": if abspann.mikro_stumm { abspann.szene.as_str() } else { "" },
        });
        let stand = async {
            let szene = self.aktuelle_szene().await?;
            let alle = self.obs("GetSceneList", json!({})).await?;
            // OBS liefert sie von unten nach oben
            let namen: Vec<&str> = alle["scenes"]
                .as_array()
                .into_iter()
                .flatten()
                .rev()
                .filter_map(|s| s["sceneName"].as_str())
                .collect();
            let mut mikros = vec![];
            for n in self.mikrofone().await? {
                mikros.push(json!({ "stumm": self.ist_stumm(&n).await?, "name": n }));
            }
            anyhow::Ok(json!({ "szene": szene, "alle": namen, "mikrofone": mikros }))
        };
        match stand.await {
            Ok(s) => v["obs"] = s,
            Err(f) => v["fehler"] = json!(f.to_string()),
        }
        v
    }
}

pub(crate) fn start(m: &Arc<Multistream>) {
    let me = m.clone();
    m.core.register_op(
        "obs.mikrofon",
        "In welchen Szenen das Mikrofon zu hören ist. {mikro? (Audioquelle, leer = alle), szenen? ({Szene: an | stumm | leer = nicht ändern})}",
        move |_, v| {
            let me = me.clone();
            async move {
                if ["mikro", "szenen"].iter().any(|k| !v[*k].is_null()) {
                    me.mikro_speichern(&v).await?;
                }
                Ok(me.mikro_json().await)
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use crate::ende::tests::{ereignis, nachbau, stumm};
    use sb_core::{Event, args};
    use serde_json::json;

    #[tokio::test]
    async fn je_szene_an_stumm_oder_unveraendert() {
        let (core, q, _, dir) = nachbau(json!({ "szene": "Abspann", "mikroStumm": true })).await;
        let v = core
            .call_op(
                "obs.mikrofon",
                json!({ "mikro": "Headset", "szenen": { "Pause": "stumm", "Ende": "stumm", "Gespräch": "an" } }),
            )
            .await
            .unwrap();
        assert_eq!(v["obs"]["szene"], "Start");
        assert_eq!(v["abspann"], "abspann");
        assert_eq!(stumm(&q), ["Gast"], "die laufende Szene hat keine Regel");

        ereignis(&core, "SceneChanged", "Pause").await;
        assert_eq!(stumm(&q), ["Gast", "Headset"]);
        ereignis(&core, "SceneChanged", "Ende").await;
        assert_eq!(stumm(&q), ["Gast", "Headset"]);
        ereignis(&core, "SceneChanged", "Spiel").await;
        assert_eq!(stumm(&q), ["Gast"], "ohne Regel wieder wie vorher");

        // vorher von Hand stumm: bleibt so, bis eine Szene „an“ verlangt
        q.lock().insert("Headset".into(), true);
        ereignis(&core, "SceneChanged", "Pause").await;
        ereignis(&core, "SceneChanged", "Spiel").await;
        assert_eq!(stumm(&q), ["Gast", "Headset"]);
        ereignis(&core, "SceneChanged", "Gespräch").await;
        assert_eq!(stumm(&q), ["Gast"]);

        // aus dem Abspann in eine stumme Szene: nur die anderen gehen wieder an
        ereignis(&core, "SceneChanged", "Abspann").await;
        assert_eq!(stumm(&q), ["Gast", "Headset", "Mikrofon/AUX"]);
        ereignis(&core, "SceneChanged", "Pause").await;
        assert_eq!(stumm(&q), ["Gast", "Headset"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn von_hand_gilt_bis_zum_naechsten_wechsel() {
        let (core, q, _, dir) = nachbau(json!({})).await;
        core.call_op(
            "obs.mikrofon",
            json!({ "mikro": "Headset", "szenen": { "Pause": "stumm" } }),
        )
        .await
        .unwrap();
        let von_hand = async |an: bool| {
            q.lock().insert("Headset".into(), !an);
            core.bus.publish(Event::new(
                "Obs",
                "Event",
                args! { "eventType" => "InputMuteStateChanged", "inputName" => "Headset", "inputMuted" => !an },
            ));
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        };
        ereignis(&core, "SceneChanged", "Pause").await;
        von_hand(true).await;
        // nur die Verbindung war kurz weg
        ereignis(&core, "Connected", "Pause").await;
        assert_eq!(stumm(&q), ["Gast"]);
        // wieder stumm, diesmal vom Streamer: das nimmt der Server nicht zurück
        von_hand(false).await;
        ereignis(&core, "SceneChanged", "Spiel").await;
        assert_eq!(stumm(&q), ["Gast", "Headset"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn gilt_sofort_und_folgt_neuen_namen() {
        let (core, q, _, dir) = nachbau(json!({})).await;
        let op = |v| core.call_op("obs.mikrofon", v);
        op(json!({ "szenen": { "Start": "stumm" } })).await.unwrap();
        assert_eq!(stumm(&q), ["Gast", "Headset", "Mikrofon/AUX"]);
        op(json!({ "szenen": { "Start": "" } })).await.unwrap();
        assert_eq!(stumm(&q), ["Gast"]);

        op(json!({ "mikro": "Headset", "szenen": { "Pause": "stumm" } }))
            .await
            .unwrap();
        for a in [
            args! { "eventType" => "SceneNameChanged", "oldSceneName" => "Pause", "sceneName" => "Gleich zurück" },
            args! { "eventType" => "InputNameChanged", "oldInputName" => "Headset", "inputName" => "Mikro neu" },
        ] {
            core.bus.publish(Event::new("Obs", "Event", a));
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let v = op(json!({})).await.unwrap();
        assert_eq!(v["mikro"], "Mikro neu");
        assert_eq!(v["szenen"], json!({ "Gleich zurück": "stumm" }));
        assert!(op(json!({ "szenen": { "Start": "laut" } })).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
