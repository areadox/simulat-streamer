//! Overlays direkt vom Server: ausliefern (`/o/<benutzer>/…`), mitgelieferte Overlays
//! installieren und eigene Dateien hochladen.

use crate::http::{ApiError, ApiResult};
use axum::body::Bytes;
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::{Extension, Json};
use sb_core::{CoreRef, overlay_rechte};
use sb_host::{AnzeigeSeite, Host, Instance};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

pub const MAX_UPLOAD: usize = 50 * 1024 * 1024;

fn mime(path: &FsPath) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

pub(crate) fn err(code: StatusCode, msg: impl Into<String>) -> ApiError {
    ApiError(code, msg.into())
}

/// Öffentliche Auslieferung für OBS: `/o/<overlay-schlüssel>/<pfad>`. Ohne Login, damit OBS sie laden kann.
///
/// HTML-Seiten ohne `host` in der Adresse werden einmal umgeleitet, damit sie Adresse, Port
/// und WebSocket-Passwort dieses Servers mitbekommen – so muss man in OBS nichts anhängen.
pub async fn serve(
    State(host): State<Arc<Host>>,
    Path((key, path)): Path<(String, String)>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    if let Some(inst) = host.find_by_overlay_key(&key) {
        return ausliefern(&host, inst, &key, path, query, &headers, None).await;
    }
    let Some((inst, seite)) = host.find_by_anzeige_key(&key) else {
        return (StatusCode::NOT_FOUND, "Unbekannte Overlay-Adresse").into_response();
    };
    let Some(path) =
        overlay_rechte::normal(&path).filter(|p| overlay_rechte::darf_laden(&seite.pfad, p))
    else {
        return (StatusCode::NOT_FOUND, "Datei nicht gefunden").into_response();
    };
    let mut r = ausliefern(&host, inst, &key, path, query, &headers, Some(&seite)).await;
    // Der Browser gibt der Seite eine eigene Herkunft: Sie kann weder andere Overlays noch, wenn beide
    // unter derselben Adresse laufen, die Weboberfläche ansprechen. Ihre eigenen Dateien braucht sie.
    for (k, v) in [
        (header::CONTENT_SECURITY_POLICY, "sandbox allow-scripts"),
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
    ] {
        r.headers_mut()
            .insert(k, header::HeaderValue::from_static(v));
    }
    r
}

/// Adresse, unter der die Seite nach einer geänderten Freigabe läuft. Verbindung und Passwort der
/// alten Adresse fallen weg, [`ausliefern`] hängt die passenden an.
fn umziehen(key: &str, path: &str, query: &str) -> Response {
    let rest: Vec<&str> = query
        .split('&')
        .filter(|kv| {
            let k = kv.split('=').next().unwrap_or("");
            !["", "host", "port", "endpoint", "passwort"].contains(&k)
        })
        .collect();
    let ziel = format!("/o/{}/{}", enc(key), enc_path(path));
    Redirect::temporary(&if rest.is_empty() {
        ziel
    } else {
        format!("{ziel}?{}", rest.join("&"))
    })
    .into_response()
}

/// `anzeige`: Die Seite, zu der der Schlüssel gehört, wenn sie nicht (oder erst seit Kurzem) alles darf.
async fn ausliefern(
    host: &Host,
    inst: Arc<Instance>,
    key: &str,
    path: String,
    query: Option<String>,
    headers: &HeaderMap,
    anzeige: Option<&AnzeigeSeite>,
) -> Response {
    // Aktuelle OBS-Szene für alle-overlays.html, leer = unbekannt
    if path == OBS_SZENE {
        let szene = inst.core.status()["obs"]["scene"].clone();
        return (
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({ "szene": szene })),
        )
            .into_response();
    }
    if anzeige.is_none() && [VORLESEN_NEU, VORLESEN_TON].contains(&path.as_str()) {
        return vorlesen(&inst.core, &path, query.as_deref().unwrap_or("")).await;
    }
    let file = match inst.core.file_path(&path) {
        Ok(f) => f,
        Err(_) => return (StatusCode::BAD_REQUEST, "Pfad nicht erlaubt").into_response(),
    };
    let is_html = overlay_rechte::ist_seite(&path);
    let q = query.unwrap_or_default();
    // Hat sich die Freigabe geändert, zieht die Seite auf die passende Adresse um
    let neuer_key = match anzeige {
        Some(s) if s.frei && s.pfad == path => Some(inst.overlay_key()),
        None if is_html => {
            let p = overlay_rechte::normal(&path);
            inst.anzeige_seiten()
                .into_iter()
                .find(|s| !s.frei && Some(&s.pfad) == p.as_ref())
                .map(|s| inst.anzeige_key(&s))
        }
        _ => None,
    };
    let eingeschraenkt = anzeige.is_some() != neuer_key.is_some();
    // Abfrage aus INJECT: Kennung des aktuellen Stands, damit sich offene Seiten selbst neu laden
    if is_html && q.split('&').any(|kv| kv == "stand=1") {
        return match seite_lesen(&file, &path).await {
            Ok(d) => (
                [(header::CACHE_CONTROL, "no-store")],
                stand_von(&d, eingeschraenkt),
            )
                .into_response(),
            Err(_) => (StatusCode::NOT_FOUND, "Datei nicht gefunden").into_response(),
        };
    }
    if let Some(k) = neuer_key {
        return umziehen(&k, &path, &q);
    }
    if is_html && !q.split('&').any(|kv| kv.starts_with("host=")) {
        // Im Internet ist nur HTTPS auf Port 443 offen; Caddy leitet WebSockets weiter
        let (req_host, ws_port) = if host.config.internet {
            (host.config.domain.clone(), 443)
        } else {
            (host_aus(headers), host.config.ws_port)
        };
        let mut extra = format!("host={}&port={ws_port}", enc(&req_host));
        let pw = match anzeige {
            Some(s) => s.passwort.clone(),
            None => inst.user.read().ws_password.clone(),
        };
        // Der Pfad /u/<name> ordnet die Verbindung dem Benutzer zu, auch ohne Passwort
        extra.push_str(&format!("&endpoint=/u/{}", enc(&inst.name())));
        if !pw.is_empty() {
            extra.push_str(&format!("&passwort={}", enc(&pw)));
        }
        let sep = if q.is_empty() {
            String::new()
        } else {
            format!("{q}&")
        };
        return Redirect::temporary(&format!("/o/{}/{}?{sep}{extra}", enc(key), enc_path(&path)))
            .into_response();
    }
    match seite_lesen(&file, &path).await {
        Ok(data) if is_html => (
            [
                (header::CONTENT_TYPE, mime(&file)),
                (header::CACHE_CONTROL, "no-store"),
            ],
            inject(
                &String::from_utf8_lossy(&data),
                &stand_von(&data, eingeschraenkt),
            ),
        )
            .into_response(),
        Ok(data) => (
            [
                (header::CONTENT_TYPE, mime(&file)),
                (header::CACHE_CONTROL, "no-store"),
                (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            ],
            data,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "Datei nicht gefunden").into_response(),
    }
}

/// Abfragen der Vorlese-Seite: welche Ansagen neu sind und der Ton dazu
async fn vorlesen(core: &CoreRef, path: &str, query: &str) -> Response {
    // nur Zahlen und Kennungen, darum ohne Entschlüsseln von %XX
    let v: serde_json::Map<String, Value> = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, w)| (k.to_string(), json!(w)))
        .collect();
    let fehler = |e: anyhow::Error| (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    let ohne_speicher = (header::CACHE_CONTROL, "no-store");
    if path == VORLESEN_NEU {
        return match core.call_op("vorlesen.naechste", v.into()).await {
            Ok(r) => ([ohne_speicher], Json(r)).into_response(),
            Err(e) => fehler(e).into_response(),
        };
    }
    use base64::Engine;
    match core.call_op("vorlesen.ton", v.into()).await {
        Ok(Value::String(t)) => {
            let wav = base64::engine::general_purpose::STANDARD.decode(t);
            (
                [(header::CONTENT_TYPE, "audio/wav"), ohne_speicher],
                wav.unwrap_or_default(),
            )
                .into_response()
        }
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => fehler(e).into_response(),
    }
}

/// Zwischenseite zum neuen Port. OBS merkt sich Daten der Overlays je Adresse, beim ersten Aufruf nimmt
/// sie deshalb mit, was dort noch fehlt, z. B. einen laufenden Subathon-Timer (Gegenstück in INJECT).
const UMZUG: &str = r##"<!DOCTYPE html><meta charset="utf-8"><title>Overlay</title><script>
var ziel = location.protocol + '//' + location.hostname + ':%PORT%' + location.pathname + location.search, daten = '';
if (window.obsstudio) try { if (localStorage.length) daten = '#umzug=' + encodeURIComponent(JSON.stringify(Object.assign({}, localStorage))); } catch (e) {}
location.replace(ziel + daten + location.hash);
</script>"##;

/// Laufen die Overlays auf einem anderen Port, führen die alten Adressen dorthin.
pub async fn umleiten(
    State(host): State<Arc<Host>>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    let (art, name) = if host.config.internet {
        ("https", host.config.domain.clone())
    } else {
        ("http", host_aus(&headers))
    };
    let name = if name.contains(':') {
        format!("[{name}]")
    } else {
        name
    };
    let port = host.config.overlay_port_aussen().unwrap_or_default();
    let abfrage = uri
        .query()
        .is_some_and(|q| q.split('&').any(|kv| kv == "stand=1"));
    if !abfrage && (uri.path().ends_with(".html") || uri.path().ends_with(".htm")) {
        return (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            UMZUG.replace("%PORT%", &port.to_string()),
        )
            .into_response();
    }
    let ziel = uri.path_and_query().map_or("/", |p| p.as_str());
    (
        [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
        Redirect::temporary(&format!("{art}://{name}:{port}{ziel}")),
    )
        .into_response()
}

fn host_aus(headers: &HeaderMap) -> String {
    headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(|h| {
            h.rsplit_once(':')
                .map(|(a, _)| a)
                .unwrap_or(h)
                .trim_matches(['[', ']'])
                .to_string()
        })
        .unwrap_or_else(|| "127.0.0.1".into())
}

async fn seite_lesen(file: &FsPath, path: &str) -> std::io::Result<Vec<u8>> {
    match tokio::fs::read(file).await {
        // die gemeinsame OBS-Seite liefert der Server selbst, solange es keine eigene gibt
        Err(_) if path == ALLE_SEITE => Ok(ALLE_HTML.as_bytes().to_vec()),
        Err(_) if path == MULTISTREAM_DOCK => Ok(MULTISTREAM_DOCK_HTML.as_bytes().to_vec()),
        Err(_) if path == VORLESEN_SEITE => Ok(VORLESEN_HTML.as_bytes().to_vec()),
        x => x,
    }
}

/// Kennung für den Inhalt einer Seite (samt eingefügtem Skript); ändert sich bei jeder neuen Version.
/// Eine geänderte Freigabe zählt mit, damit offene Seiten dann umziehen.
fn stand_von(data: &[u8], eingeschraenkt: bool) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    INJECT.hash(&mut h);
    if eingeschraenkt {
        1.hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

/// Kleines Skript für HTML-Seiten vom Server: In Overlays und Einstellseiten aus dem Repo
/// steht überall „Streamer.bot“ – hier verbinden sie sich aber mit diesem Server, also wird
/// der sichtbare Text angepasst. `window.STREAMBOT_SERVER` erlaubt Overlays, das zu erkennen.
/// Eine Browserquelle für alle Overlays: `/o/<schlüssel>/alle-overlays.html`
pub const ALLE_SEITE: &str = "alle-overlays.html";
const OBS_SZENE: &str = "obs-szene.json";
const ALLE_HTML: &str = include_str!("alle-overlays.html");
/// OBS-Dock für den Multistream (Zustand + Start/Stopp): `/o/<schlüssel>/multistream-dock.html`
pub const MULTISTREAM_DOCK: &str = "multistream-dock.html";
const MULTISTREAM_DOCK_HTML: &str = include_str!("multistream-dock.html");
/// Spielt ab, was das Vorlesen sagt: `/o/<schlüssel>/vorlesen.html`. Gehört nicht zu den Overlays,
/// damit es nicht über „Alle Overlays zusammen“ in den Stream gerät.
const VORLESEN_SEITE: &str = "vorlesen.html";
const VORLESEN_HTML: &str = include_str!("vorlesen.html");
const VORLESEN_NEU: &str = "vorlesen-neu.json";
const VORLESEN_TON: &str = "vorlesen-ton.wav";

const INJECT: &str = r#"<script>
window.STREAMBOT_SERVER = true;
// Overlays, die nur anzeigen dürfen, haben im Browser keinen Speicher. Ohne Ersatz brechen manche dort ab.
for (const name of ['localStorage', 'sessionStorage']) try { window[name]; } catch (e) {
  const m = new Map();
  Object.defineProperty(window, name, { value: {
    getItem: k => m.has(String(k)) ? m.get(String(k)) : null, setItem: (k, v) => { m.set(String(k), String(v)); },
    removeItem: k => { m.delete(String(k)); }, clear: () => m.clear(), key: i => [...m.keys()][i] ?? null, get length() { return m.size; }
  } });
}
// Kommt die Seite über eine alte Adresse (UMZUG), übernimmt sie die dort gemerkten Daten, falls hier noch keine sind
(function () {
  const m = /^#umzug=([^#]*)(#.*)?$/.exec(location.hash);
  if (!m) return;
  if (window.obsstudio) try {
    for (const [k, v] of Object.entries(JSON.parse(decodeURIComponent(m[1])))) if (localStorage.getItem(k) === null) localStorage.setItem(k, v);
  } catch (e) {}
  history.replaceState(null, '', location.pathname + location.search + (m[2] || ''));
})();
// Die Vorschau in der Weboberfläche fragt, wo im Bild etwas zu sehen ist; hineinsehen kann sie nicht
if (window.parent !== window) addEventListener('message', e => {
  if (e.data !== 'simulat-inhalt?' || !document.body) return;
  let l = Infinity, t = Infinity, r = -Infinity, b = -Infinity;
  for (const el of document.body.querySelectorAll('*')) {
    if (['SCRIPT', 'STYLE', 'AUDIO'].includes(el.tagName)) continue;
    const q = el.getBoundingClientRect();
    if (q.width < 2 || q.height < 2 || (q.width > 1900 && q.height > 1060)) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none' || Number(cs.opacity) === 0) continue;
    l = Math.min(l, q.left); t = Math.min(t, q.top); r = Math.max(r, q.right); b = Math.max(b, q.bottom);
  }
  e.source.postMessage({ typ: 'simulat-inhalt', box: isFinite(l) ? [l, t, r, b] : null }, '*');
});
// Über https verbietet der Browser ws://. Overlays bauen ihre Adresse selbst zusammen, darum hier auf wss:// umstellen.
if (location.protocol === 'https:') window.WebSocket = class extends WebSocket { constructor(u, p) { super(String(u).replace(/^ws:/i, 'wss:'), p); } };
// In der gemeinsamen Seite (alle-overlays.html) laufen die Overlays in iframes: OBS-Funktionen vom Elternfenster nehmen
if (!window.obsstudio && window.parent !== window) { try { if (window.parent.obsstudio) window.obsstudio = window.parent.obsstudio; } catch (e) {} }
// Ebene in der gemeinsamen Seite ausgeblendet (ausgeschaltet oder andere OBS-Szene): Töne stummschalten
(function () {
  let rahmen = null, stumm = false;
  try { rahmen = window.frameElement; } catch (e) {}
  if (!rahmen && window.parent === window) return;
  // Darf das Overlay nur anzeigen, sieht es sein Elternfenster nicht und bekommt alles als Nachricht
  if (!rahmen) {
    addEventListener('message', e => {
      const d = e.source === window.parent && e.data || {};
      if (d.typ === 'simulat-stumm') { stumm = d.an === true; window.stummStellen(); }
      if (d.typ === 'simulat-obs' && /^obs[A-Z]/.test(d.name)) window.dispatchEvent(new CustomEvent(d.name, { detail: d.detail }));
    });
    window.parent.postMessage('simulat-stumm?', '*');
  }
  const still = () => rahmen ? rahmen.dataset.stumm === '1' : stumm;
  const medien = new Set(), regler = new Set();
  const stellen = m => {
    if (still()) { if (!m.muted) { m.muted = true; m._stumm = true; } }
    else if (m._stumm) { m.muted = false; m._stumm = false; }
  };
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () {
    for (const m of medien) if (m.paused) medien.delete(m);
    medien.add(this);
    stellen(this);
    return play.call(this);
  };
  const verbinden = AudioNode.prototype.connect;
  AudioNode.prototype.connect = function (ziel, ...rest) {
    if (!(ziel instanceof AudioDestinationNode)) return verbinden.call(this, ziel, ...rest);
    const c = ziel.context;
    if (!c._regler) {
      c._regler = c.createGain();
      c._regler.gain.value = still() ? 0 : 1;
      regler.add(c._regler);
      verbinden.call(c._regler, ziel);
    }
    verbinden.call(this, c._regler, ...rest);
    return ziel;
  };
  // ruft alle-overlays.html auf, wenn sich data-stumm ändert
  window.stummStellen = () => {
    for (const m of new Set([...medien, ...document.querySelectorAll('audio, video')])) stellen(m);
    for (const r of regler) r.gain.value = still() ? 0 : 1;
  };
})();
(function () {
  const ersetze = t => t.replace(/Streamer\.bot-WebSocket/g, 'Simulat-Streamer').replace(/Streamer\.bot/g, 'Simulat-Streamer').replace(/STREAMER\.BOT/g, 'SIMULAT-STREAMER');
  const knoten = root => {
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n; (n = w.nextNode());) {
      const p = n.parentNode && n.parentNode.nodeName;
      if (p === 'SCRIPT' || p === 'STYLE') continue;
      if (/Streamer\.bot|STREAMER\.BOT/.test(n.nodeValue)) n.nodeValue = ersetze(n.nodeValue);
    }
    if (root.querySelectorAll) for (const el of root.querySelectorAll('[title],[placeholder]')) {
      for (const a of ['title', 'placeholder']) { const v = el.getAttribute(a); if (v && /Streamer\.bot/.test(v)) el.setAttribute(a, ersetze(v)); }
    }
  };
  const los = () => {
    // Einstellseiten: Ordnerzugriff braucht es hier nicht, Verbinden passiert von selbst
    const ordner = document.getElementById('btnOrdner');
    if (ordner) ordner.style.display = 'none';
    const sb = document.getElementById('btnSb');
    if (sb) sb.textContent = 'Neu verbinden';
    if (/Streamer\.bot/.test(document.title)) document.title = ersetze(document.title);
    knoten(document.body);
    new MutationObserver(ms => { for (const m of ms) {
      if (m.type === 'characterData') { if (/Streamer\.bot|STREAMER\.BOT/.test(m.target.nodeValue)) m.target.nodeValue = ersetze(m.target.nodeValue); }
      else { if (m.target.nodeType === 1) knoten(m.target); }
    } }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['title', 'placeholder'] });
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', los); else los();
  // Neue Version auf dem Server (nach einem Update): Overlay von selbst neu laden, denn OBS behält
  // sonst die alte Seite. Einstellseiten und Docks nicht, dort könnte gerade jemand etwas eintippen.
  // Ist die Seite gelöscht (Overlay entfernt), leeren, sonst liefe sie in OBS bis zum Neustart weiter.
  let fehlt = 0;
  if (!/einstellungen|dock/i.test(location.pathname)) setInterval(async () => {
    try {
      const r = await fetch(location.pathname + '?stand=1', { cache: 'no-store' });
      fehlt = r.status === 404 ? fehlt + 1 : 0;
      if (fehlt >= 2) return location.replace('about:blank');
      const s = r.ok ? (await r.text()).trim() : '';
      if (/^[0-9a-f]{16}$/.test(s) && s !== '%STAND%') location.reload();
    } catch (e) {}
  }, 20000);
})();
</script>"#;

fn inject(html: &str, stand: &str) -> String {
    let skript = INJECT.replace("%STAND%", stand);
    match html.find("</head>").or_else(|| html.find("<body")) {
        Some(i) => format!("{}{skript}{}", &html[..i], &html[i..]),
        None => format!("{skript}{html}"),
    }
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn enc_path(p: &str) -> String {
    p.split('/').map(enc).collect::<Vec<_>>().join("/")
}

// ---------- Dateien des Benutzers ----------

#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default)]
    path: String,
    #[serde(default)]
    overwrite: Option<bool>,
    /// Die Weboberfläche hat die Seite selbst erzeugt (Tab Dienste), sie ist nicht hochgeladen
    #[serde(default)]
    eigen: bool,
}

/// Alle Dateien (rekursiv, max. 2000) im Dateiordner bzw. Unterordner.
pub async fn list_files(
    Extension(core): Extension<CoreRef>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let root = core.file_path(&q.path)?;
    let base = core.file_path("")?;
    let rechte = core.overlay_rechte();
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(mut rd) = tokio::fs::read_dir(&dir).await else {
            continue;
        };
        while let Ok(Some(e)) = rd.next_entry().await {
            let p = e.path();
            let ft = match e.file_type().await {
                Ok(ft) => ft,
                Err(_) => continue,
            };
            if core.ist_fremd(&p) {
                continue;
            }
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                let rel = p
                    .strip_prefix(&base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                let size = e.metadata().await.map(|m| m.len()).unwrap_or(0);
                let mut d = json!({ "path": rel, "size": size });
                // Seiten ohne Eintrag gab es schon vorher, sie dürfen alles
                if let Some(frei) = overlay_rechte::normal(&rel).and_then(|p| rechte.get(&p)) {
                    d["frei"] = json!(frei);
                }
                out.push(d);
                if out.len() >= 2000 {
                    break;
                }
            }
        }
    }
    out.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(Json(json!(out)))
}

pub async fn upload_file(
    Extension(core): Extension<CoreRef>,
    Query(q): Query<PathQuery>,
    body: Bytes,
) -> ApiResult<StatusCode> {
    if q.path.trim().is_empty() || q.path.ends_with('/') {
        return Err(err(StatusCode::BAD_REQUEST, "Dateiname fehlt"));
    }
    if body.len() > MAX_UPLOAD {
        return Err(err(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Datei zu groß (max. 50 MB)",
        ));
    }
    // Neue Seiten dürfen nur anzeigen, bis der Streamer sie freigibt. Zuerst merken, dann schreiben:
    // sie soll nie, auch nicht kurz, mit allen Rechten erreichbar sein.
    let neu = !q.eigen
        && overlay_rechte::ist_seite(&q.path)
        && !tokio::fs::try_exists(core.file_path(&q.path)?)
            .await
            .unwrap_or(true);
    if neu {
        core.overlay_freigeben(&q.path, false)?;
    }
    core.write_bytes(&q.path, &body, false).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Freigabe {
    path: String,
    frei: bool,
}

/// Darf eine Seite nur anzeigen oder alles?
pub async fn freigeben(
    Extension(core): Extension<CoreRef>,
    Json(f): Json<Freigabe>,
) -> ApiResult<StatusCode> {
    if !overlay_rechte::ist_seite(&f.path) || !core.file_path(&f.path)?.is_file() {
        return Err(err(StatusCode::NOT_FOUND, "Datei nicht gefunden"));
    }
    core.overlay_freigeben(&f.path, f.frei)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_file(
    Extension(core): Extension<CoreRef>,
    Query(q): Query<PathQuery>,
) -> ApiResult<StatusCode> {
    let p = core.file_path(&q.path)?;
    if p == core.file_path("")? {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Der Hauptordner kann nicht gelöscht werden",
        ));
    }
    match tokio::fs::metadata(&p).await {
        Ok(m) if m.is_dir() => tokio::fs::remove_dir_all(&p)
            .await
            .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?,
        Ok(_) => tokio::fs::remove_file(&p)
            .await
            .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?,
        Err(_) => return Err(err(StatusCode::NOT_FOUND, "Nicht gefunden")),
    }
    core.overlay_rechte_vergessen(&q.path)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- Mitgelieferte Overlays ----------

pub(crate) fn bundled(host: &Host) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&host.config.bundled_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with("-overlay") && e.path().is_dir() {
                out.push((name, e.path()));
            }
        }
    }
    out.sort();
    out
}

fn html_files(dir: &FsPath) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(".html"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Installiert ist ein Overlay, wenn mindestens eine seiner Seiten da ist. Der Ordner allein genügt
/// nicht: Nach dem Entfernen können darin noch Einstellungen und Sounds liegen.
pub(crate) fn installiert(paket: &FsPath, ziel: &FsPath) -> bool {
    html_files(paket).iter().any(|f| ziel.join(f).is_file())
}

/// Titel (erste Zeile) und erster Satz der README eines Overlays.
fn readme_info(dir: &FsPath, englisch: bool) -> (String, String) {
    let lesen = |n: &str| std::fs::read_to_string(dir.join(n));
    let en = if englisch {
        lesen("README.en.md").ok()
    } else {
        None
    };
    let Some(t) = en.or_else(|| lesen("README.md").ok()) else {
        return (String::new(), String::new());
    };
    // Die Zeile mit dem Sprachumschalter (🇩🇪 Deutsch · 🇬🇧 English) ist keine Beschreibung.
    let mut lines = t
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.contains("🇬🇧"));
    let title = lines
        .next()
        .map(|l| l.trim_start_matches('#').trim().to_string())
        .unwrap_or_default();
    let desc = lines
        .next()
        .map(|l| first_sentence(&strip_markdown(l.trim())))
        .unwrap_or_default();
    (title, desc)
}

/// Erster Satz; Abkürzungen wie „z. B.“ oder „bzw.“ beenden ihn nicht.
fn first_sentence(t: &str) -> String {
    const ABK: &[&str] = &[
        "bzw", "ca", "usw", "evtl", "inkl", "ggf", "vgl", "bspw", "etc", "e.g", "i.e",
    ];
    for (i, _) in t.match_indices(". ") {
        let word = t[..i]
            .rsplit(|c: char| c.is_whitespace() || c == '(')
            .next()
            .unwrap_or("");
        let w = word.trim_end_matches('.');
        if w.chars().count() <= 1 || ABK.contains(&w.to_lowercase().as_str()) {
            continue;
        }
        return t[..=i].to_string();
    }
    t.to_string()
}

/// Entfernt `**fett**` und macht aus `[Text](url)` einfach `Text`.
fn strip_markdown(s: &str) -> String {
    let s = s.replace("**", "");
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(start) = rest.find('[') {
        let Some(mid) = rest[start..].find("](").map(|m| start + m) else {
            break;
        };
        let Some(end) = rest[mid..].find(')').map(|e| mid + e) else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str(&rest[start + 1..mid]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

pub async fn list_bundled(
    State(host): State<Arc<Host>>,
    Extension(inst): Extension<Arc<Instance>>,
    kopf: HeaderMap,
) -> Json<Value> {
    let en = crate::http::will_englisch(&kopf);
    let files_root = inst.core.config.files_dir.clone();
    // Overlays, die sich mit dem nächsten Server-Update ändern; updaten kann nur der Admin
    let stand = if inst.user.read().admin {
        crate::http::update_stand(&host)
    } else {
        Value::Null
    };
    let list: Vec<Value> = bundled(&host)
        .into_iter()
        .map(|(name, dir)| {
            let (title, description) = readme_info(&dir, en);
            let ziel = files_root.join(&name);
            let installed = installiert(&dir, &ziel);
            let actions = if installed {
                crate::overlay_weg::betroffene_actions(&inst.core, &name)
            } else {
                vec![]
            };
            let im_server_update = stand["overlays"]
                .as_array()
                .is_some_and(|l| l.iter().any(|o| *o == name.as_str()));
            // „overlay“: Aktualisieren genügt, „server“: neue Version kommt mit dem Server-Update
            let update = if !installed {
                None
            } else if veraltet(&dir, &ziel) {
                Some("overlay")
            } else if im_server_update {
                Some("server")
            } else {
                None
            };
            json!({
                "name": name,
                "title": title,
                "description": description,
                "pages": html_files(&dir),
                "installed": installed,
                "update": update,
                "actions": actions,
            })
        })
        .collect();
    Json(json!(list))
}

/// Beim Start: installierte mitgelieferte Overlays aller Benutzer auf den neuen Stand bringen
/// (wie „Aktualisieren“: nur HTML/JS/CSS werden ersetzt, Einstellungen und Sounds bleiben).
pub fn refresh_installed(host: &Host) {
    let pakete = bundled(host);
    for inst in host.instances() {
        for (name, dir) in &pakete {
            let Ok(target) = inst.core.file_path(name) else {
                continue;
            };
            if !installiert(dir, &target) {
                continue;
            }
            refresh_actions(&inst.core, name);
            let mut count = 0;
            match copy_dir(dir, &target, true, &mut count) {
                Ok(()) => tracing::debug!(
                    "{name} für {}: {count} Dateien aktualisiert",
                    inst.user.read().name
                ),
                Err(e) => tracing::warn!("{name} aktualisieren: {e}"),
            }
        }
    }
}

/// Würde „Aktualisieren“ etwas ändern? Vergleicht dieselben Dateien, die `copy_dir` ersetzt.
fn veraltet(von: &FsPath, nach: &FsPath) -> bool {
    let Ok(rd) = std::fs::read_dir(von) else {
        return false;
    };
    rd.flatten().any(|e| {
        let name = e.file_name();
        let n = name.to_string_lossy();
        let (src, dst) = (e.path(), nach.join(&name));
        if src.is_dir() {
            !n.starts_with('.') && veraltet(&src, &dst)
        } else {
            ist_programmdatei(&n) && std::fs::read(&src).ok() != std::fs::read(&dst).ok()
        }
    })
}

pub(crate) fn ist_programmdatei(name: &str) -> bool {
    [".html", ".js", ".css"].iter().any(|e| name.ends_with(e))
}

pub(crate) fn copy_dir(
    from: &FsPath,
    to: &FsPath,
    overwrite: bool,
    count: &mut usize,
) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let name = e.file_name();
        let n = name.to_string_lossy();
        if n.starts_with('.')
            || n == "README.md"
            || n == "README.en.md"
            || n.ends_with(".png") && n.starts_with("vorschau")
            || n == "einstellungen.png"
        {
            continue;
        }
        let (src, dst) = (e.path(), to.join(&name));
        if src.is_dir() {
            copy_dir(&src, &dst, overwrite, count)?;
        } else if overwrite_ok(&dst, overwrite, &n) {
            std::fs::copy(&src, &dst)?;
            *count += 1;
        }
    }
    Ok(())
}

/// Einstellungen (`*.json`) und vorhandene Medien bleiben beim Aktualisieren erhalten,
/// nur Programmdateien (HTML/JS/CSS) werden ersetzt.
fn overwrite_ok(dst: &FsPath, overwrite: bool, name: &str) -> bool {
    if !dst.exists() {
        return true;
    }
    overwrite && ist_programmdatei(name)
}

pub async fn install_bundled(
    State(host): State<Arc<Host>>,
    Extension(inst): Extension<Arc<Instance>>,
    Path(name): Path<String>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let (_, dir) = bundled(&host)
        .into_iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "Overlay nicht gefunden"))?;
    let target = inst.core.file_path(&name)?;
    let overwrite = q.overwrite.unwrap_or(true);
    // Einstellungsdateien, die es noch nicht gibt, werden nach dem Kopieren auf den Streamer angepasst
    let fresh: Vec<PathBuf> = ["alerts.json", "werbung.json"]
        .iter()
        .map(|f| target.join(f))
        .filter(|p| !p.exists())
        .collect();
    let (d2, t2) = (dir.clone(), target.clone());
    let copied = tokio::task::spawn_blocking(move || {
        let mut count = 0;
        copy_dir(&d2, &t2, overwrite, &mut count).map(|_| count)
    })
    .await
    .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| {
        err(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Kopieren fehlgeschlagen: {e}"),
        )
    })?;
    // War eine Seite davon hochgeladen und eingeschränkt, ist sie jetzt die mitgelieferte
    for f in html_files(&dir) {
        if std::fs::read(dir.join(&f)).ok() == std::fs::read(target.join(&f)).ok() {
            inst.core.overlay_rechte_vergessen(&format!("{name}/{f}"))?;
        }
    }
    let (display, login) = streamer_name(&inst);
    for f in fresh.iter().filter(|f| f.exists()) {
        if let Err(e) = personalize(f, &display, &login) {
            tracing::warn!("{} anpassen: {e:#}", f.display());
        }
    }
    let bekannte = target.join("bekannte.json");
    if name == "shoutout-overlay" && !bekannte.exists() {
        let _ = std::fs::write(&bekannte, "{}\n");
    }
    let added = add_actions(&inst.core, &name)?;
    // War es entfernt, können die Skripte in den Actions inzwischen veraltet sein
    refresh_actions(&inst.core, &name);
    crate::overlay_weg::wiederherstellen(&inst.core, &name).await?;
    Ok(Json(json!({ "copied": copied, "actions": added })))
}

/// Anzeigename und Login des Streamers: vom verbundenen Twitch-Konto, sonst vom Benutzer.
fn streamer_name(inst: &Instance) -> (String, String) {
    let st = inst.core.status();
    let b = st.get("twitch").and_then(|t| t.get("broadcaster"));
    let tw = |k: &str| {
        b.and_then(|b| b.get(k))
            .and_then(|v| v.as_str())
            .map(String::from)
    };
    let u = inst.user.read();
    let display = tw("name").unwrap_or_else(|| {
        if u.display.is_empty() {
            u.name.clone()
        } else {
            u.display.clone()
        }
    });
    let login = tw("login").unwrap_or_else(|| u.name.clone());
    (display, login)
}

/// Ersetzt die Beispielwerte (areadox) in frisch installierten Einstellungsdateien.
fn personalize(file: &FsPath, display: &str, login: &str) -> anyhow::Result<()> {
    if login.eq_ignore_ascii_case("areadox") {
        return Ok(());
    }
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(file)?)?;
    let upper = display.to_uppercase();
    fn walk(v: &mut Value, upper: &str) {
        match v {
            Value::String(s) if s.contains("AREADOX") => *s = s.replace("AREADOX", upper),
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, upper)),
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, upper)),
            _ => {}
        }
    }
    walk(&mut v, &upper);
    // Werbe-Overlay: GitHub-Eintrag gehört areadox – für andere erst einmal aus, mit ihrem Namen
    if let Some(list) = v.get_mut("werbungen").and_then(|w| w.as_array_mut()) {
        for w in list.iter_mut().filter(|w| w["id"] == "github") {
            w["github"] = json!(login);
            w["aktiv"] = json!(false);
        }
        list.push(json!({
            "id": "twitch", "aktiv": false, "farbe": "lila", "symbol": "herz",
            "kopf": "KANAL // LIVE", "system": "STREAM_LINK", "status": "SIGNAL GEFUNDEN", "kanji": "配信",
            "gross": format!("TWITCH.TV/{}", login.to_uppercase()), "text": "FOLLOW NICHT VERGESSEN",
        }));
    }
    std::fs::write(file, serde_json::to_string_pretty(&v)? + "\n")?;
    Ok(())
}

/// Unsere mitgelieferten Skripte in vorhandenen Actions auf den neuen Stand bringen.
/// Nur Skript-Schritte mit unserer ID, deren erste Zeile noch unsere ist; eigene Ordner-Angaben
/// (`const ORDNER = …`, `const SOUNDORDNER = …`) bleiben erhalten.
fn refresh_actions(core: &CoreRef, overlay: &str) {
    use sb_core::model::SubAction;
    let names = actions_for(overlay);
    let Ok(bundle) = serde_json::from_str::<Value>(BUNDLED_ACTIONS) else {
        return;
    };
    for a in bundle["actions"].as_array().into_iter().flatten() {
        let name = a["name"].as_str().unwrap_or_default();
        if !names.contains(&name) {
            continue;
        }
        let Ok(neu) = serde_json::from_value::<sb_core::model::Action>(a.clone()) else {
            continue;
        };
        let Some(mut alt) = core.store.find_action(&neu.id.to_string()) else {
            // Neu dazugekommene Action (z. B. „Alerts Eigene“) einmalig anlegen –
            // wer sie danach löscht, bekommt sie nicht wieder.
            let merker = format!("__mitgeliefert_{}", neu.id);
            if core.store.get_global(&merker, true).is_none() {
                match core.store.put_action(&neu) {
                    Ok(()) => tracing::info!("Action „{name}“ neu angelegt"),
                    Err(e) => tracing::warn!("Action „{name}“ anlegen: {e}"),
                }
                let _ = core.store.set_global(&merker, json!(true), true);
            }
            continue;
        };
        let merker = format!("__mitgeliefert_{}", neu.id);
        if core.store.get_global(&merker, true).is_none() {
            let _ = core.store.set_global(&merker, json!(true), true);
        }
        if alt.id != neu.id {
            continue;
        }
        let mut geaendert = false;
        for step in &mut alt.sub_actions {
            let Some(vorlage) = neu.sub_actions.iter().find(|x| x.id == step.id) else {
                continue;
            };
            if let (SubAction::Script { code, .. }, SubAction::Script { code: neu_code, .. }) =
                (&mut step.action, &vorlage.action)
            {
                let erste = |c: &str| c.lines().next().unwrap_or("").to_string();
                if erste(code) != erste(neu_code) {
                    continue;
                }
                let aktualisiert = behalte_ordner(code, neu_code);
                if *code != aktualisiert {
                    *code = aktualisiert;
                    geaendert = true;
                }
            }
        }
        // Neue Trigger für YouTube und Kick einmalig ergänzen; wer sie entfernt, behält das
        for t in &neu.triggers {
            if !(t.kind.starts_with("YouTube.") || t.kind.starts_with("Kick.")) {
                continue;
            }
            let merker = format!("__mitgeliefert_{}", t.id);
            if core.store.get_global(&merker, true).is_some() {
                continue;
            }
            let _ = core.store.set_global(&merker, json!(true), true);
            if !alt.triggers.iter().any(|x| x.kind == t.kind) {
                alt.triggers.push(t.clone());
                geaendert = true;
            }
        }
        if geaendert {
            match core.store.put_action(&alt) {
                Ok(()) => tracing::info!("Action „{name}“ auf den neuen Stand gebracht"),
                Err(e) => tracing::warn!("Action „{name}“ aktualisieren: {e}"),
            }
        }
    }
}

/// Neuer Code, aber mit den `const ORDNER…`-Zeilen aus dem alten.
fn behalte_ordner(alt: &str, neu: &str) -> String {
    let zeile = |c: &str, key: &str| {
        c.lines()
            .find(|l| l.trim_start().starts_with(&format!("const {key} =")))
            .map(str::to_string)
    };
    let mut out: Vec<String> = Vec::new();
    for l in neu.lines() {
        let t = l.trim_start();
        let ersetzt = ["ORDNER", "SOUNDORDNER"].iter().find_map(|k| {
            if t.starts_with(&format!("const {k} =")) {
                zeile(alt, k)
            } else {
                None
            }
        });
        out.push(ersetzt.unwrap_or_else(|| l.to_string()));
    }
    let mut s = out.join("\n");
    if neu.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Die zu den mitgelieferten Overlays passenden Actions (JavaScript-Fassung der C#-Skripte).
const BUNDLED_ACTIONS: &str = include_str!("../../../scripts/areadox-overlays.json");

pub(crate) fn bundled_actions() -> Value {
    serde_json::from_str(BUNDLED_ACTIONS).unwrap_or_default()
}

pub(crate) fn actions_for(overlay: &str) -> &'static [&'static str] {
    match overlay {
        "alert-overlay" => &["Alerts speichern", "Alerts Chat", "Alerts Eigene"],
        "shoutout-overlay" => &["Shoutout"],
        "werbe-overlay" => &["Werbung speichern"],
        "vip-overlay" => &["VIP Begrüßung"],
        "roulette-overlay" => &["Roulette"],
        "spielautomat-overlay" => &["Spielautomat", "Spielautomat Runde"],
        "subathon-overlay" => &["Subathon Bus"],
        "soundboard-overlay" => &["Soundboard"],
        _ => &[],
    }
}

/// Legt die zum Overlay gehörenden Actions (und Befehle) an, falls es noch keine mit dem
/// Namen gibt. Vorhandene, evtl. angepasste Actions bleiben unangetastet; nur bei unseren
/// eigenen (gleiche ID) kommen neue Trigger dazu.
pub(crate) fn add_actions(core: &CoreRef, overlay: &str) -> ApiResult<Vec<String>> {
    let names = actions_for(overlay);
    if names.is_empty() {
        return Ok(vec![]);
    }
    let bundle: Value = serde_json::from_str(BUNDLED_ACTIONS)
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let mut added = Vec::new();
    for a in bundle["actions"].as_array().into_iter().flatten() {
        let name = a["name"].as_str().unwrap_or_default();
        if !names.contains(&name) {
            continue;
        }
        let action: sb_core::model::Action = serde_json::from_value(a.clone())
            .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if let Some(mut vorhanden) = core.store.find_action(name) {
            // unsere eigene Action (gleiche ID): neue Trigger einer neueren Version ergänzen,
            // sonst nichts anfassen
            if vorhanden.id == action.id {
                let neu: Vec<_> = action
                    .triggers
                    .iter()
                    .filter(|t| {
                        !vorhanden
                            .triggers
                            .iter()
                            .any(|x| x.id == t.id || x.kind == t.kind)
                    })
                    .cloned()
                    .collect();
                if !neu.is_empty() {
                    let n = neu.len();
                    vorhanden.triggers.extend(neu);
                    core.store.put_action(&vorhanden)?;
                    added.push(format!("{name} (+{n} Trigger)"));
                }
            }
            continue;
        }
        if core.store.find_action(&action.id.to_string()).is_some() {
            continue;
        }
        core.store.put_action(&action)?;
        let _ = core
            .store
            .set_global(&format!("__mitgeliefert_{}", action.id), json!(true), true);
        added.push(name.to_string());
    }
    for c in bundle["commands"].as_array().into_iter().flatten() {
        let name = c["name"].as_str().unwrap_or_default();
        if !names.contains(&name) {
            continue;
        }
        let cmd: sb_core::model::Command = serde_json::from_value(c.clone())
            .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if core
            .store
            .commands()
            .iter()
            .any(|x| x.id == cmd.id || x.name == cmd.name)
        {
            continue;
        }
        core.store.put_command(&cmd)?;
        added.push(format!("Befehl {name}"));
    }
    Ok(added)
}

#[cfg(test)]
mod refresh_tests {
    use super::{behalte_ordner, readme_info};

    #[test]
    fn keeps_folder_lines() {
        let alt = "// A\nconst ORDNER = 'kanal/alert-overlay';\nconst SOUNDORDNER = ORDNER + '/s';\nalt();\n";
        let neu = "// A\nconst ORDNER = 'alert-overlay';\nconst SOUNDORDNER = ORDNER + '/sounds';\nneu();\n";
        assert_eq!(
            behalte_ordner(alt, neu),
            "// A\nconst ORDNER = 'kanal/alert-overlay';\nconst SOUNDORDNER = ORDNER + '/s';\nneu();\n"
        );
    }

    /// Der Sprachumschalter unter der Überschrift darf nicht als Beschreibung erscheinen.
    #[test]
    fn beschreibung_ohne_sprachumschalter() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../chat-overlay");
        let (titel, text) = readme_info(&dir, false);
        assert_eq!(titel, "Chat");
        assert!(text.starts_with("Zeigt den Chat"), "{text}");
        let (_, text) = readme_info(&dir, true);
        assert!(text.starts_with("Shows the chat"), "{text}");
    }
}

#[cfg(test)]
mod vorlagen_tests {
    use std::path::Path;

    /// Gemeinsamer Code steht in jedem Overlay-Ordner noch einmal, geändert wird er in `vorlagen/`.
    #[test]
    fn vorlagen_uebertragen() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        // Einrückung zählt nicht
        let zeilen = |t: &str| t.lines().map(|z| z.trim().to_string()).collect::<Vec<_>>();
        let (mut bloecke, mut alt) = (0, Vec::new());
        let ordner = std::fs::read_dir(&repo).unwrap().flatten();
        let dateien = ordner
            .filter(|o| o.file_name().to_string_lossy().ends_with("-overlay"))
            .flat_map(|o| std::fs::read_dir(o.path()).unwrap().flatten())
            .map(|d| d.path())
            .chain([repo.join("streambot-server/crates/sb-api/src/multistream-dock.html")]);
        for datei in dateien {
            let Ok(text) = std::fs::read_to_string(&datei) else {
                continue;
            };
            for teil in text.split(">>> vorlage ").skip(1) {
                let (vorlage, rest) = teil.split_once(':').unwrap();
                let (_, rest) = rest.split_once('\n').unwrap();
                let (ist, _) = rest.split_once("<<< vorlage ").unwrap();
                let soll = std::fs::read_to_string(repo.join("vorlagen").join(vorlage)).unwrap();
                let mut ist = zeilen(ist);
                // Kommentarzeichen vor der Endmarke
                ist.pop();
                bloecke += 1;
                if ist != zeilen(&soll) {
                    alt.push(format!("{}: {vorlage}", datei.display()));
                }
            }
        }
        assert!(bloecke > 20, "nur {bloecke} Blöcke gefunden");
        assert!(
            alt.is_empty(),
            "bitte `node scripts/vorlagen.mjs` ausführen: {alt:?}"
        );
    }
}
