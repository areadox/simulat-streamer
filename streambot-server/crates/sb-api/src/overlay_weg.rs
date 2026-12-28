//! Mitgelieferte Overlays wieder entfernen.
//!
//! - Einstellungen behalten: Nur die Programmdateien gehen, Einstellungen und Medien bleiben im
//!   Ordner. Actions und Befehle werden ausgeschaltet. Beim nächsten Installieren ist alles wie vorher.
//! - Alles löschen: Ordner, Actions, Befehle und Roulette-Timer sind weg.
//!
//! In beiden Fällen verschwinden die Ebenen aus overlay-szene.json, sonst zeigt die gemeinsame
//! OBS-Seite dort eine Fehlermeldung.

use crate::http::ApiResult;
use crate::overlays::{actions_for, bundled, bundled_actions, err, installiert, ist_programmdatei};
use anyhow::Result;
use axum::Extension;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use sb_core::CoreRef;
use sb_host::{Host, Instance};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path as FsPath;
use std::sync::Arc;
use uuid::Uuid;

const SZENE: &str = "overlay-szene.json";

/// Was beim Entfernen ausgeschaltet wurde, damit Installieren genau das zurückholt
#[derive(Serialize, Deserialize, Default)]
struct Gemerkt {
    actions: Vec<Uuid>,
    befehle: Vec<Uuid>,
    /// (Platz in der Liste, Ebene)
    ebenen: Vec<(usize, Value)>,
}

fn merker(name: &str) -> String {
    format!("overlayEntfernt.{name}")
}

#[derive(Deserialize)]
pub struct Wie {
    /// auch Einstellungen, Medien und Actions löschen
    #[serde(default)]
    alles: bool,
}

pub async fn entfernen(
    State(host): State<Arc<Host>>,
    Extension(inst): Extension<Arc<Instance>>,
    Path(name): Path<String>,
    Query(q): Query<Wie>,
) -> ApiResult<StatusCode> {
    let (_, paket) = bundled(&host)
        .into_iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "Overlay nicht gefunden"))?;
    if !installiert(&paket, &inst.core.file_path(&name)?) {
        return Err(err(StatusCode::NOT_FOUND, "Overlay nicht gefunden"));
    }
    weg(&inst.core, &paket, &name, q.alles).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// IDs unserer Actions und Befehle zu einem Overlay. Eigene mit gleichem Namen gehören nicht dazu.
fn unsere(name: &str, art: &str) -> Vec<Uuid> {
    let namen = actions_for(name);
    bundled_actions()[art]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["name"].as_str().is_some_and(|n| namen.contains(&n)))
        .filter_map(|a| a["id"].as_str()?.parse().ok())
        .collect()
}

/// Namen der eingeschalteten Actions, die mit dem Overlay weggehen (für die Rückfrage)
pub fn betroffene_actions(core: &CoreRef, name: &str) -> Vec<String> {
    let ids = unsere(name, "actions");
    core.store
        .actions()
        .iter()
        .filter(|a| a.enabled && ids.contains(&a.id))
        .map(|a| a.name.clone())
        .collect()
}

async fn weg(core: &CoreRef, paket: &FsPath, name: &str, alles: bool) -> Result<()> {
    let ordner = core.file_path(name)?;
    // Zuerst die Actions: ab hier schreibt das Overlay nichts mehr in den Chat
    let mut g = Gemerkt::default();
    let ids = unsere(name, "actions");
    for a in core.store.actions().iter().filter(|a| ids.contains(&a.id)) {
        if alles {
            core.store.delete_action(a.id)?;
        } else if a.enabled {
            g.actions.push(a.id);
            let mut a = a.clone();
            a.enabled = false;
            core.store.put_action(&a)?;
        }
    }
    let ids = unsere(name, "commands");
    for c in core.store.commands().iter().filter(|c| ids.contains(&c.id)) {
        if alles {
            core.store.delete_command(c.id)?;
        } else if c.enabled {
            g.befehle.push(c.id);
            let mut c = c.clone();
            c.enabled = false;
            core.store.put_command(&c)?;
        }
    }
    if alles && name == "roulette-overlay" {
        for id in roulette_timer(core).await {
            core.store.delete_timer(id)?;
        }
    }
    g.ebenen = ebenen_raus(core, name).await?;
    if alles {
        core.store.delete_setting(&merker(name))?;
        tokio::fs::remove_dir_all(&ordner).await?;
        core.overlay_rechte_vergessen(name)?;
    } else {
        core.store.set_setting(&merker(name), &g)?;
        programm_loeschen(paket, &ordner)?;
    }
    tracing::info!("Overlay {name} entfernt");
    Ok(())
}

/// Nach dem Installieren: wieder einschalten, was beim Entfernen ausgeschaltet wurde.
pub async fn wiederherstellen(core: &CoreRef, name: &str) -> Result<()> {
    let Some(g) = core.store.setting::<Gemerkt>(&merker(name)) else {
        return Ok(());
    };
    for a in core.store.actions().iter() {
        if g.actions.contains(&a.id) && !a.enabled {
            let mut a = a.clone();
            a.enabled = true;
            core.store.put_action(&a)?;
        }
    }
    for c in core.store.commands().iter() {
        if g.befehle.contains(&c.id) && !c.enabled {
            let mut c = c.clone();
            c.enabled = true;
            core.store.put_command(&c)?;
        }
    }
    if !g.ebenen.is_empty() {
        let mut d = szene_lesen(core)
            .await?
            .unwrap_or_else(|| json!({ "ebenen": [] }));
        if let Some(l) = d["ebenen"].as_array_mut() {
            for (i, e) in g.ebenen {
                if !l.iter().any(|x| x["pfad"] == e["pfad"]) {
                    l.insert(i.min(l.len()), e);
                }
            }
            szene_schreiben(core, &d).await?;
        }
    }
    core.store.delete_setting(&merker(name))
}

async fn szene_lesen(core: &CoreRef) -> Result<Option<Value>> {
    Ok(core
        .read_text(SZENE)
        .await?
        .and_then(|t| serde_json::from_str(&t).ok()))
}

async fn szene_schreiben(core: &CoreRef, d: &Value) -> Result<()> {
    let text = serde_json::to_string_pretty(d)? + "\n";
    core.write_bytes(SZENE, text.as_bytes(), false).await
}

/// Alle Ebenen des Overlays aus „Alle Overlays zusammen“ nehmen (auch `zaehler.html?gruppe=…`)
async fn ebenen_raus(core: &CoreRef, name: &str) -> Result<Vec<(usize, Value)>> {
    let Some(mut d) = szene_lesen(core).await? else {
        return Ok(vec![]);
    };
    let Some(l) = d["ebenen"].as_array_mut() else {
        return Ok(vec![]);
    };
    let ordner = format!("{name}/");
    let (raus, bleibt): (Vec<_>, Vec<_>) = std::mem::take(l)
        .into_iter()
        .enumerate()
        .partition(|(_, e)| e["pfad"].as_str().is_some_and(|p| p.starts_with(&ordner)));
    *l = bleibt.into_iter().map(|(_, e)| e).collect();
    if !raus.is_empty() {
        szene_schreiben(core, &d).await?;
    }
    Ok(raus)
}

/// Timer „Roulette: <Rad>“, die der Einstellungsdialog angelegt hat
async fn roulette_timer(core: &CoreRef) -> Vec<Uuid> {
    let text = core.read_text("roulette-overlay/einstellungen.json").await;
    let d: Value = text
        .ok()
        .flatten()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    d["raeder"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["timerId"].as_str()?.parse().ok())
        .collect()
}

/// Löscht die Programmdateien (HTML/JS/CSS), die das Paket mitbringt; alles andere bleibt liegen.
fn programm_loeschen(paket: &FsPath, ziel: &FsPath) -> std::io::Result<()> {
    for e in std::fs::read_dir(paket)?.flatten() {
        let dst = ziel.join(e.file_name());
        if e.path().is_dir() {
            if dst.is_dir() {
                programm_loeschen(&e.path(), &dst)?;
            }
        } else if ist_programmdatei(&e.file_name().to_string_lossy()) && dst.exists() {
            std::fs::remove_file(&dst)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlays::{add_actions, copy_dir};
    use sb_core::{Config, Core, Store};
    use std::path::PathBuf;

    const NAME: &str = "shoutout-overlay";
    const LISTE: &str = "shoutout-overlay/bekannte.json";

    fn paket(name: &str) -> PathBuf {
        FsPath::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join(name)
    }

    fn installieren(core: &CoreRef) {
        let ziel = core.file_path(NAME).unwrap();
        copy_dir(&paket(NAME), &ziel, true, &mut 0).unwrap();
        assert!(add_actions(core, NAME).is_ok());
    }

    async fn aufbau() -> CoreRef {
        let mut c = Config::from_env();
        c.files_dir = std::env::temp_dir().join(format!("weg-{}", Uuid::new_v4()));
        let core = Core::new(c, Store::in_memory().unwrap());
        installieren(&core);
        core.write_bytes(LISTE, b"{\"anna\":\"Hallo\"}", false)
            .await
            .unwrap();
        let szene = json!({ "ebenen": [
            { "pfad": "chat-overlay/chat.html" },
            { "pfad": "shoutout-overlay/shoutout.html", "x": 40 },
            { "pfad": "vip-overlay/vip.html" }] });
        szene_schreiben(&core, &szene).await.unwrap();
        core
    }

    async fn pfade(core: &CoreRef) -> Vec<String> {
        let d = szene_lesen(core).await.unwrap().unwrap();
        d["ebenen"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["pfad"].as_str().unwrap().to_string())
            .collect()
    }

    #[tokio::test]
    async fn behalten_und_wieder_installieren() {
        let core = aufbau().await;
        let ziel = core.file_path(NAME).unwrap();
        assert_eq!(betroffene_actions(&core, NAME), ["Shoutout"]);

        weg(&core, &paket(NAME), NAME, false).await.unwrap();
        assert!(!installiert(&paket(NAME), &ziel));
        assert!(!core.store.find_action("Shoutout").unwrap().enabled);
        assert!(!core.store.commands()[0].enabled);
        assert_eq!(
            pfade(&core).await,
            ["chat-overlay/chat.html", "vip-overlay/vip.html"]
        );

        installieren(&core);
        wiederherstellen(&core, NAME).await.unwrap();
        assert!(installiert(&paket(NAME), &ziel));
        assert!(core.store.find_action("Shoutout").unwrap().enabled);
        assert!(core.store.commands()[0].enabled);
        assert!(
            core.read_text(LISTE)
                .await
                .unwrap()
                .unwrap()
                .contains("anna")
        );
        let d = szene_lesen(&core).await.unwrap().unwrap();
        assert_eq!(d["ebenen"][1]["x"], 40);
        assert_eq!(pfade(&core).await.len(), 3);
        std::fs::remove_dir_all(&core.config.files_dir).unwrap();
    }

    /// Was schon vorher ausgeschaltet war, bleibt auch nach dem Wieder-Installieren aus
    #[tokio::test]
    async fn ausgeschaltete_action_bleibt_aus() {
        let core = aufbau().await;
        let mut a = core.store.find_action("Shoutout").unwrap();
        a.enabled = false;
        core.store.put_action(&a).unwrap();
        weg(&core, &paket(NAME), NAME, false).await.unwrap();
        installieren(&core);
        wiederherstellen(&core, NAME).await.unwrap();
        assert!(!core.store.find_action("Shoutout").unwrap().enabled);
        std::fs::remove_dir_all(&core.config.files_dir).unwrap();
    }

    #[tokio::test]
    async fn alles_loeschen_laesst_eigene_action_stehen() {
        let core = aufbau().await;
        let mut eigene = core.store.find_action("Shoutout").unwrap();
        eigene.id = Uuid::new_v4();
        core.store.put_action(&eigene).unwrap();

        weg(&core, &paket(NAME), NAME, true).await.unwrap();
        assert!(!core.file_path(NAME).unwrap().exists());
        assert!(core.store.commands().is_empty());
        let rest = core.store.actions();
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].id, eigene.id);
        assert!(rest[0].enabled);
        assert_eq!(pfade(&core).await.len(), 2);
        std::fs::remove_dir_all(&core.config.files_dir).unwrap();
    }
}
