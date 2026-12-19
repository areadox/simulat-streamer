//! Sounds über das Sound-Overlay (Browserquelle in OBS).
//!
//! Der Server schickt `{"streambot": "sound", "action": "play", …}` als `General.Custom` an die
//! Overlays. Das Overlay meldet Start und Ende per `ExecuteCodeTrigger`
//! (`streambot.soundStarted` / `streambot.soundEnded`), damit `wait` funktioniert.

use crate::util::value_to_text;
use crate::{Core, CoreRef};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::time::Duration;

/// Ordner für Sounds ohne Pfadangabe.
pub const SOUND_DIR: &str = "sound-overlay/sounds";

impl Core {
    /// Pfad relativ zum Dateiordner bzw. URL. Ein bloßer Dateiname liegt in [`SOUND_DIR`].
    fn sound_path(&self, file: &str) -> Result<String> {
        let file = file.trim().replace('\\', "/");
        if file.is_empty() {
            bail!("Kein Sound angegeben");
        }
        if file.starts_with("http://") || file.starts_with("https://") {
            return Ok(file);
        }
        let rel = if file.contains('/') {
            file.trim_start_matches('/').to_string()
        } else {
            format!("{SOUND_DIR}/{file}")
        };
        if !self.file_path(&rel)?.is_file() {
            bail!("Sound „{rel}“ nicht gefunden (Dateiordner)");
        }
        Ok(rel)
    }

    /// Spielt einen Sound ab. `volume` 0–1 (oder 0–100). Mit `wait` kehrt der Aufruf erst
    /// zurück, wenn das Overlay fertig ist (höchstens `timeout` Sekunden).
    pub async fn play_sound(
        &self,
        file: &str,
        volume: f64,
        wait: bool,
        timeout: f64,
    ) -> Result<Value> {
        let path = self.sound_path(file)?;
        let volume = if volume > 1.0 { volume / 100.0 } else { volume }.clamp(0.0, 1.0);
        let id = uuid::Uuid::new_v4().to_string();
        let mut rx = self.bus.subscribe();
        self.broadcast_json(
            &json!({ "streambot": "sound", "action": "play", "id": id, "file": path, "volume": volume })
                .to_string(),
        );
        if !wait {
            return Ok(json!({ "id": id, "file": path }));
        }
        let trigger_for = |ev: &crate::Event| -> Option<String> {
            (ev.source == "Custom"
                && ev.kind == "CodeTrigger"
                && ev.args.get("id").and_then(|v| v.as_str()) == Some(&id))
            .then(|| {
                ev.args
                    .get("triggerName")
                    .map(value_to_text)
                    .unwrap_or_default()
            })
        };
        // 1) Start abwarten – kommt keiner, ist kein Sound-Overlay offen
        let started = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                match rx.recv().await {
                    Ok(ev) => match trigger_for(&ev).as_deref() {
                        Some("streambot.soundStarted") => {
                            return Some(
                                ev.args
                                    .get("duration")
                                    .and_then(|d| d.as_f64())
                                    .unwrap_or(0.0),
                            );
                        }
                        Some("streambot.soundEnded") => return Some(-1.0),
                        _ => {}
                    },
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => return None,
                }
            }
        })
        .await
        .ok()
        .flatten();
        let Some(duration) = started else {
            tracing::warn!("Sound {path}: kein Sound-Overlay hat geantwortet");
            return Ok(json!({ "id": id, "file": path, "played": false }));
        };
        if duration < 0.0 {
            return Ok(json!({ "id": id, "file": path, "played": true }));
        }
        // 2) Ende abwarten
        let limit = if duration > 0.0 {
            duration + 3.0
        } else {
            timeout
        };
        let _ = tokio::time::timeout(
            Duration::from_secs_f64(limit.min(timeout).max(1.0)),
            async {
                loop {
                    match rx.recv().await {
                        Ok(ev) if trigger_for(&ev).as_deref() == Some("streambot.soundEnded") => {
                            return;
                        }
                        Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(_) => return,
                    }
                }
            },
        )
        .await;
        Ok(json!({ "id": id, "file": path, "played": true, "duration": duration }))
    }

    pub fn stop_sounds(&self) {
        self.broadcast_json(&json!({ "streambot": "sound", "action": "stop" }).to_string());
    }
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| {
        x.as_f64()
            .or_else(|| x.as_str()?.trim().replace(',', ".").parse().ok())
    })
}

pub(crate) fn register_sound_ops(core: &CoreRef) {
    core.register_op(
        "sound.play",
        "Sound über das Sound-Overlay abspielen. {file (Dateiname aus sound-overlay/sounds, Pfad im Dateiordner oder URL), volume? 0–1, wait?}",
        |c, p| async move {
            let file = p.get("file").map(value_to_text).unwrap_or_default();
            let wait = p.get("wait").and_then(|w| w.as_bool()).unwrap_or(false);
            c.play_sound(&file, f(&p, "volume").unwrap_or(1.0), wait, f(&p, "timeout").unwrap_or(120.0)).await
        },
    );
    core.register_op("sound.stop", "Alle Sounds anhalten.", |c, _| async move {
        c.stop_sounds();
        Ok(Value::Null)
    });
    core.register_op(
        "sound.list",
        "Sounds in sound-overlay/sounds auflisten.",
        |c, _| async move {
            let exts: Vec<String> = ["mp3", "wav", "ogg", "m4a", "webm", "flac"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            Ok(json!(
                c.list_files(SOUND_DIR, &exts).await.unwrap_or_default()
            ))
        },
    );
}
