//! Was Actions und Skripte nicht dürfen: Zugangsdaten lesen und Verbindungen zu Diensten ändern.
//!
//! Skripte und Actions kommen oft von anderen (Import, Forum, KI). Diese Funktionen braucht nur die
//! Weboberfläche. Sie ruft [`Core::call_op`] auf, Actions und Skripte [`Core::call_op_action`].

use crate::{Core, CoreRef};
use anyhow::{Result, bail};
use serde_json::Value;

/// Funktionen, die Zugangsdaten herausgeben oder ändern. `multistream.setConfig` steht hier, weil
/// eine neue Adresse sonst den gespeicherten Stream-Key des Ziels bekäme.
pub const NUR_OBERFLAECHE: &[&str] = &[
    "community.config",
    "community.setConfig",
    "core.backupZiel",
    "core.backupZielSetzen",
    "core.nextcloudStart",
    "core.nextcloudTrennen",
    "core.nextcloudWarten",
    "discordBot.configure",
    "donations.configure",
    "donations.status",
    "eve.abmelden",
    "eve.anmelden",
    "eve.anmeldungAbschliessen",
    "eve.clientId",
    "medien.setZugang",
    "multistream.config",
    "multistream.rtmp",
    "multistream.setConfig",
    "multistream.srt",
    "obs.configure",
    "steam.trennen",
    "steam.verbinden",
    "streaminfo.abmelden",
    "streaminfo.kickAnmelden",
    "streaminfo.kickCode",
    "streaminfo.youtubeAnmelden",
    "streaminfo.zugang",
    "twitch.logout",
    "twitch.startLogin",
];

/// OBS gibt mit diesen Anfragen seinen Stream-Key heraus oder sendet danach woanders hin.
const OBS_GESPERRT: &[&str] = &["GetStreamServiceSettings", "SetStreamServiceSettings"];

pub(crate) fn gesperrt(op: &str, params: &Value) -> bool {
    if NUR_OBERFLAECHE.contains(&op) {
        return true;
    }
    if op != "obs.request" {
        return false;
    }
    let daten = &params["requestData"];
    let typ = crate::util::value_to_text(&params["requestType"]);
    OBS_GESPERRT.contains(&typ.as_str())
        // stellt im eigenen OBS-Plugin ein, wohin es sendet
        || typ == "CallVendorRequest"
            && daten["vendorName"] == "streambot"
            && daten["requestType"] == "einstellen"
}

impl Core {
    /// Wie [`Core::call_op`], aber für Actions und Skripte.
    pub async fn call_op_action(self: &CoreRef, name: &str, params: Value) -> Result<Value> {
        if gesperrt(name, &params) {
            bail!("Zum Schutz deiner Zugangsdaten geht das nur in der Weboberfläche");
        }
        self.call_op(name, params).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn obs_anfragen() {
        let g = |v: Value| gesperrt("obs.request", &v);
        assert!(g(json!({ "requestType": "GetStreamServiceSettings" })));
        assert!(g(
            json!({ "requestType": "SetStreamServiceSettings", "requestData": {} })
        ));
        let plugin = |r: &str| {
            json!({ "requestType": "CallVendorRequest",
                "requestData": { "vendorName": "streambot", "requestType": r } })
        };
        assert!(g(plugin("einstellen")));
        assert!(!g(plugin("start")));
        assert!(!g(json!({ "requestType": "GetStreamStatus" })));
        assert!(!g(Value::Null));
    }
}
