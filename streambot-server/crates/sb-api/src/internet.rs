//! Zugang aus dem Internet: Standort des Servers und der Tailscale-Container.
//!
//! Der Container (`tailscale/dienst.sh`) und der Server teilen sich nur den Ordner
//! `data/tailscale/`. Der Server legt dort leere Dateien ab (`an`, `funnel`, `abmelden`), der
//! Container schreibt `status.json`, `funnel.json`, `funnel.txt` und `lebt` zurück. So braucht
//! der Server keinen Zugriff auf Docker.

use crate::http::{ApiError, ApiResult, require_admin};
use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use sb_host::{Host, Instance};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn ordner(host: &Host) -> PathBuf {
    host.config.data_dir.join("tailscale")
}

fn lese_json(p: PathBuf) -> Value {
    std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

/// Zustand für die Oberfläche aus den Dateien des Containers.
fn tailscale(dir: &Path) -> Value {
    let an = dir.join("an").exists();
    let laeuft = std::fs::metadata(dir.join("lebt"))
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(60));
    let st = lese_json(dir.join("status.json"));
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let name = text(&st["Self"]["DNSName"])
        .trim_end_matches('.')
        .to_string();
    let backend = text(&st["BackendState"]);
    // nur Adressen von Tailscale selbst werden zu Links in der Oberfläche
    let echt = |u: &str| u.starts_with("https://login.tailscale.com/");
    let anmelden = Some(text(&st["AuthURL"])).filter(|u| echt(u));
    let funnel = dir.join("funnel").exists();
    let offen = lese_json(dir.join("funnel.json"))["AllowFunnel"]
        .as_object()
        .is_some_and(|m| m.values().any(|v| v == true));
    let ausgabe = std::fs::read_to_string(dir.join("funnel.txt")).unwrap_or_default();
    let freigeben = ausgabe
        .split_whitespace()
        .find(|w| echt(w))
        .map(String::from);
    let online = st["Self"]["Online"] == true;
    let zustand = match () {
        _ if !an => "aus",
        _ if !laeuft => "keinContainer",
        // meldet das Programm: Tailscale ist auf dem PC nicht installiert
        _ if dir.join("fehlt").exists() => "nichtInstalliert",
        // unter Linux: Tailscale nimmt Befehle nur von root an, bis man es einmal erlaubt
        _ if dir.join("rechte").exists() => "rechte",
        _ if backend == "NeedsMachineAuth" => "bestaetigen",
        _ if backend != "Running" && anmelden.is_some() => "anmelden",
        _ if backend != "Running" => "startet",
        _ if funnel && !offen && freigeben.is_some() => "freigeben",
        _ if funnel && !offen && !ausgabe.trim().is_empty() => "fehler",
        _ if funnel && !offen => "startet",
        _ if !online => "getrennt",
        _ => "an",
    };
    json!({
        "an": an,
        "zustand": zustand,
        "anmelden": anmelden.filter(|_| zustand == "anmelden"),
        "freigeben": freigeben.filter(|_| zustand == "freigeben"),
        "fehler": (zustand == "fehler").then(|| ausgabe.trim().chars().take(300).collect::<String>()),
        "name": (an && backend == "Running").then_some(name),
        "funnel": an && funnel && offen,
        "angemeldet": backend == "Running",
    })
}

/// Hält [`sb_core::netz::oeffentliche_adresse`] aktuell, auch wenn die Weboberfläche zu ist.
pub(crate) fn adresse_verfolgen(host: Arc<Host>) {
    tokio::spawn(async move {
        loop {
            let a = adresse(&host, &tailscale(&ordner(&host)));
            sb_core::netz::oeffentliche_adresse_setzen(a);
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
}

/// Öffentliche Adresse für Kick, Ko-fi und die Spendenseite, falls es eine gibt.
fn adresse(host: &Host, ts: &Value) -> Option<String> {
    if host.config.internet {
        return Some(format!("https://{}", host.config.domain));
    }
    let name = ts["name"].as_str().filter(|n| !n.is_empty())?;
    (ts["funnel"] == true).then(|| format!("https://{name}"))
}

pub async fn status(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
) -> Json<Value> {
    let ts = tailscale(&ordner(&host));
    let mut v = json!({
        "standort": if host.config.internet { "internet" } else { "heimnetz" },
        "adresse": adresse(&host, &ts),
        "programm": host.config.programm,
        // windows, macos oder linux
        "system": std::env::consts::OS,
    });
    // Anmelde-Links und Schalter gehen nur den Admin etwas an
    if inst.user.read().admin {
        v["tailscale"] = ts;
    }
    Json(v)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Auftrag {
    /// Tailscale ein- oder ausschalten
    an: Option<bool>,
    /// Gerät aus dem Tailscale-Konto abmelden
    #[serde(default)]
    abmelden: bool,
}

pub async fn schalten(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(b): Json<Auftrag>,
) -> ApiResult<Json<Value>> {
    require_admin(&inst)?;
    let dir = ordner(&host);
    let fehler = |e: std::io::Error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    let setze = |name: &str, da: bool| -> std::io::Result<()> {
        let p = dir.join(name);
        match da {
            true => std::fs::write(p, b""),
            false if p.exists() => std::fs::remove_file(p),
            false => Ok(()),
        }
    };
    std::fs::create_dir_all(&dir).map_err(fehler)?;
    if let Some(an) = b.an {
        // Im Internet hat der Server schon eine Adresse, Tailscale verbindet dann nur mit OBS zu Hause
        setze("funnel", an && !host.config.internet).map_err(fehler)?;
        setze("an", an).map_err(fehler)?;
    }
    if b.abmelden {
        setze("an", false).map_err(fehler)?;
        setze("abmelden", true).map_err(fehler)?;
    }
    tracing::info!("Tailscale geschaltet von {}", inst.name());
    Ok(Json(tailscale(&dir)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zustaende() {
        let d = std::env::temp_dir().join(format!("sb-ts-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        let w = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        let z = || tailscale(&d)["zustand"].as_str().unwrap().to_string();
        assert_eq!(z(), "aus");
        w("an", "");
        w("funnel", "");
        assert_eq!(z(), "keinContainer");
        w("lebt", "");
        assert_eq!(z(), "startet");
        w(
            "status.json",
            r#"{"BackendState":"NeedsLogin","AuthURL":"https://boese.example/a"}"#,
        );
        assert_eq!(z(), "startet");
        w(
            "status.json",
            r#"{"BackendState":"NeedsLogin","AuthURL":"https://login.tailscale.com/a/1"}"#,
        );
        assert_eq!(z(), "anmelden");
        w(
            "status.json",
            r#"{"BackendState":"Running","Self":{"DNSName":"streambot.x.ts.net.","Online":true}}"#,
        );
        w(
            "funnel.txt",
            "Funnel is not enabled on your tailnet.\nTo enable, visit:\n\n  https://login.tailscale.com/f/funnel?node=n1\n",
        );
        let v = tailscale(&d);
        assert_eq!(v["zustand"], "freigeben");
        assert_eq!(
            v["freigeben"],
            "https://login.tailscale.com/f/funnel?node=n1"
        );
        w(
            "funnel.json",
            r#"{"AllowFunnel":{"streambot.x.ts.net:443":true}}"#,
        );
        let v = tailscale(&d);
        assert_eq!(
            (v["zustand"].as_str(), v["name"].as_str()),
            (Some("an"), Some("streambot.x.ts.net"))
        );
        assert_eq!(v["funnel"], true);
    }
}
