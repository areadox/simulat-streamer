//! Dateizugriff für Skripte und Sub-Actions – nur innerhalb des Dateiordners.

use crate::Core;
use crate::util::safe_path;
use anyhow::{Context, Result};
use std::path::PathBuf;

impl Core {
    pub fn file_path(&self, rel: &str) -> Result<PathBuf> {
        let p = safe_path(&self.config.files_dir, rel)?;
        if self.ist_fremd(&p) {
            anyhow::bail!("Dieser Ordner gehört einem anderen Benutzer");
        }
        Ok(p)
    }

    pub async fn read_text(&self, rel: &str) -> Result<Option<String>> {
        let p = self.file_path(rel)?;
        match tokio::fs::read_to_string(&p).await {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("Datei {rel} lesen")),
        }
    }

    pub async fn write_bytes(&self, rel: &str, data: &[u8], append: bool) -> Result<()> {
        let p = self.file_path(rel)?;
        self.platz_pruefen(data.len()).await?;
        if let Some(dir) = p.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        if append {
            use tokio::io::AsyncWriteExt;
            let mut f = tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&p)
                .await?;
            f.write_all(data).await?;
        } else {
            // erst in eine Temp-Datei, dann umbenennen: nie halb geschriebene Dateien
            let tmp = p.with_extension(format!(
                "{}.tmp",
                p.extension().and_then(|e| e.to_str()).unwrap_or("")
            ));
            tokio::fs::write(&tmp, data)
                .await
                .with_context(|| format!("Datei {rel} schreiben"))?;
            tokio::fs::rename(&tmp, &p).await?;
        }
        // offene Overlays laden ihre Einstellungen darauf neu, statt ständig nachzufragen
        if p.file_name().is_some_and(|n| n == "einstellungen.json") {
            let pfad = rel.replace('\\', "/");
            self.bus.publish(crate::Event::new(
                "Dateien",
                "Einstellungen",
                crate::args! { "pfad" => pfad },
            ));
        }
        Ok(())
    }

    /// Dateinamen in einem Ordner, optional nur mit bestimmten Endungen (z. B. `["mp3", "wav"]`).
    pub async fn list_files(&self, rel: &str, extensions: &[String]) -> Result<Vec<String>> {
        let p = self.file_path(rel)?;
        let mut out = Vec::new();
        let mut rd = match tokio::fs::read_dir(&p).await {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(e.into()),
        };
        while let Some(entry) = rd.next_entry().await? {
            if !entry.file_type().await?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
            if extensions.is_empty()
                || extensions
                    .iter()
                    .any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&ext))
            {
                out.push(name);
            }
        }
        out.sort_by_key(|n| n.to_lowercase());
        Ok(out)
    }

    pub async fn path_exists(&self, rel: &str) -> Result<(bool, bool)> {
        let p = self.file_path(rel)?;
        match tokio::fs::metadata(&p).await {
            Ok(m) => Ok((m.is_file(), m.is_dir())),
            Err(_) => Ok((false, false)),
        }
    }
}

fn p_str(p: &serde_json::Value, key: &str) -> Result<String> {
    p.get(key)
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or_else(|| anyhow::anyhow!("Parameter „{key}“ fehlt"))
}

/// Datei-Funktionen für Skripte und die Sub-Action `call`.
pub(crate) fn register_file_ops(core: &crate::CoreRef) {
    use base64::Engine as _;
    use serde_json::{Value, json};
    core.register_op(
        "files.readText",
        "Textdatei lesen (null, wenn nicht vorhanden). {path}",
        |c, p| async move {
            Ok(c.read_text(&p_str(&p, "path")?)
                .await?
                .map(Value::String)
                .unwrap_or(Value::Null))
        },
    );
    core.register_op(
        "files.writeText",
        "Textdatei schreiben. {path, text, append?}",
        |c, p| async move {
            let append = p.get("append").and_then(|v| v.as_bool()).unwrap_or(false);
            c.write_bytes(&p_str(&p, "path")?, p_str(&p, "text")?.as_bytes(), append)
                .await?;
            Ok(Value::Null)
        },
    );
    core.register_op(
        "files.writeBase64",
        "Binärdatei aus Base64 schreiben. {path, data, maxBytes?}",
        |c, p| async move {
            let data = base64::engine::general_purpose::STANDARD
                .decode(p_str(&p, "data")?.trim())
                .map_err(|e| anyhow::anyhow!("Ungültige Base64-Daten: {e}"))?;
            let max = p
                .get("maxBytes")
                .and_then(|v| v.as_u64())
                .unwrap_or(50 * 1024 * 1024) as usize;
            if data.len() > max {
                anyhow::bail!("Datei zu groß (max. {} MB)", max / 1024 / 1024);
            }
            c.write_bytes(&p_str(&p, "path")?, &data, false).await?;
            Ok(json!(data.len()))
        },
    );
    core.register_op(
        "files.list",
        "Dateien in einem Ordner auflisten. {path, extensions?}",
        |c, p| async move {
            let exts: Vec<String> = p
                .get("extensions")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!(
                c.list_files(&p_str(&p, "path").unwrap_or_default(), &exts)
                    .await?
            ))
        },
    );
    core.register_op(
        "files.listDirs",
        "Unterordner auflisten. {path}",
        |c, p| async move {
            let dir = c.file_path(&p_str(&p, "path").unwrap_or_default())?;
            let mut out = Vec::new();
            if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
                while let Some(e) = rd.next_entry().await? {
                    if e.file_type().await?.is_dir() && !c.ist_fremd(&e.path()) {
                        out.push(e.file_name().to_string_lossy().to_string());
                    }
                }
            }
            out.sort_by_key(|n| n.to_lowercase());
            Ok(json!(out))
        },
    );
    core.register_op(
        "files.delete",
        "Einzelne Datei löschen (keine Ordner). {path}",
        |c, p| async move {
            let f = c.file_path(&p_str(&p, "path")?)?;
            match tokio::fs::metadata(&f).await {
                Ok(m) if m.is_file() => {
                    tokio::fs::remove_file(&f).await?;
                    c.overlay_rechte_vergessen(&p_str(&p, "path")?)?;
                    Ok(json!(true))
                }
                Ok(_) => anyhow::bail!("Nur Dateien können gelöscht werden"),
                Err(_) => Ok(json!(false)),
            }
        },
    );
    core.register_op(
        "files.move",
        "Datei oder Ordner umbenennen/verschieben. {from, to}",
        |c, p| async move {
            let (von, nach) = (p_str(&p, "from")?, p_str(&p, "to")?);
            let from = c.file_path(&von)?;
            let to = c.file_path(&nach)?;
            if tokio::fs::metadata(&to).await.is_ok() {
                anyhow::bail!("Ziel existiert schon");
            }
            if let Some(dir) = to.parent() {
                tokio::fs::create_dir_all(dir).await?;
            }
            tokio::fs::rename(&from, &to).await?;
            c.overlay_rechte_verschieben(&von, Some(&nach))?;
            Ok(Value::Null)
        },
    );
    core.register_op(
        "files.exists",
        "Prüfen, ob Datei/Ordner existiert. {path} -> {file, dir}",
        |c, p| async move {
            let (file, dir) = c.path_exists(&p_str(&p, "path")?).await?;
            Ok(json!({ "file": file, "dir": dir }))
        },
    );
}

/// Datei aus dem Dateiordner als Discord-Anhang (für Webhook und Bot gleich).
pub struct DiscordAnhang {
    pub name: String,
    pub daten: Vec<u8>,
}

impl Core {
    /// Liest `rel` aus dem Dateiordner. Discord nimmt ohne Boost höchstens 10 MB.
    pub async fn discord_anhang(&self, rel: &str) -> Result<DiscordAnhang> {
        let p = self.file_path(rel)?;
        let daten = tokio::fs::read(&p)
            .await
            .with_context(|| format!("Bild {rel} nicht gefunden"))?;
        if daten.len() > 10 * 1024 * 1024 {
            anyhow::bail!("Bild ist größer als 10 MB, so große Dateien nimmt Discord nicht an");
        }
        let roh = p.file_name().and_then(|n| n.to_str()).unwrap_or("bild.png");
        // Discord mag in attachment:// nur einfache Namen
        let name: String = roh
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        Ok(DiscordAnhang { name, daten })
    }
}

impl DiscordAnhang {
    /// Multipart-Formular: `body` als payload_json, Datei als files[0].
    /// Eine Karte ohne eigenes Bild zeigt den Anhang als Bild.
    pub fn formular(self, mut body: serde_json::Value) -> reqwest::multipart::Form {
        if let Some(e) = body["embeds"].get_mut(0)
            && e.get("image").is_none()
        {
            e["image"] = serde_json::json!({ "url": format!("attachment://{}", self.name) });
        }
        body["attachments"] = serde_json::json!([{ "id": 0, "filename": self.name }]);
        let mime = match self
            .name
            .rsplit('.')
            .next()
            .map(|e| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("webp") => "image/webp",
            _ => "application/octet-stream",
        };
        let teil = reqwest::multipart::Part::bytes(self.daten)
            .file_name(self.name)
            .mime_str(mime)
            .expect("gültiger MIME-Typ");
        reqwest::multipart::Form::new()
            .text("payload_json", body.to_string())
            .part("files[0]", teil)
    }
}
