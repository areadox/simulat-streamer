//! Weboberfläche und HTTP-API (`/api/...`), geschützt mit dem Admin-Passwort.

use crate::autoupdate::Automatik;
use crate::{overlay_weg, overlays, zweitfaktor};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use base64::Engine as _;
use futures_util::Stream;
use sb_core::model::{Action, Command, Timer};
use sb_core::{Args, CoreRef};
use sb_host::{Host, Instance, UserUpdate};
use sb_sprache::web::{Tabelle, Uebersetzer};
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, LazyLock};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use uuid::Uuid;

/// Text der Weboberfläche mit Kennung und fertig gepackter Fassung, damit der Browser ihn nur bei
/// Änderungen neu lädt.
struct Fassung {
    text: std::borrow::Cow<'static, str>,
    gepackt: axum::body::Bytes,
    kennung: String,
}

impl Fassung {
    fn neu(text: impl Into<std::borrow::Cow<'static, str>>) -> Self {
        use std::io::Write;
        let text = text.into();
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(text.as_bytes()).expect("schreibt in den RAM");
        Fassung {
            gepackt: z.finish().expect("schreibt in den RAM").into(),
            // schwach: gepackt und ungepackt haben dieselbe Kennung
            kennung: format!("W/\"{}\"", sb_core::util::sha256_b64(&text)),
            text,
        }
    }

    fn antwort(&'static self, typ: &'static str, kopf: &HeaderMap) -> Response {
        let feld = |n| kopf.get(n).and_then(|v| v.to_str().ok()).unwrap_or("");
        let immer = [
            (header::ETAG, self.kennung.as_str()),
            (header::CACHE_CONTROL, "no-cache"),
            (header::VARY, "Cookie, Accept-Language, Accept-Encoding"),
        ];
        // Caddy hängt beim Packen etwas an die Kennung an, darum nur den Anfang vergleichen
        let kern = self.kennung.trim_start_matches("W/").trim_end_matches('"');
        if feld(header::IF_NONE_MATCH).contains(kern) {
            return (StatusCode::NOT_MODIFIED, immer).into_response();
        }
        let typ = [(header::CONTENT_TYPE, typ)];
        let gzip = feld(header::ACCEPT_ENCODING)
            .split(',')
            .any(|t| t.split(';').next().is_some_and(|n| n.trim() == "gzip") && !t.contains("q=0"));
        if gzip {
            let packung = [(header::CONTENT_ENCODING, "gzip")];
            return (immer, typ, packung, self.gepackt.clone()).into_response();
        }
        (immer, typ, &*self.text).into_response()
    }
}

/// Dateien der Weboberfläche, deutsch wie im Quelltext und englisch über `web/en.txt`.
struct Seite {
    de: LazyLock<Fassung>,
    en: LazyLock<Fassung>,
}

macro_rules! seite {
    ($name:literal) => {
        Seite {
            de: LazyLock::new(|| Fassung::neu(include_str!(concat!("../web/", $name)))),
            en: LazyLock::new(|| {
                Fassung::neu(englische_seite(
                    $name,
                    include_str!(concat!("../web/", $name)),
                ))
            }),
        }
    };
}

static WEB_TABELLE: LazyLock<Tabelle> =
    LazyLock::new(|| Tabelle::neu(include_str!("../web/en.txt")));
static INDEX_HTML: Seite = seite!("index.html");
static APP_JS: Seite = seite!("app.js");
static EDITOR_JS: Seite = seite!("editor.js");
static HILFE_JS: Seite = seite!("hilfe.js");
static DIENSTE_JS: Seite = seite!("dienste.js");
static EVE_JS: Seite = seite!("eve.js");
static MUSIK_JS: Seite = seite!("musik.js");
static SPIELAUTOMAT_JS: Seite = seite!("spielautomat.js");
static FERNSTEUERUNG_JS: Seite = seite!("fernsteuerung.js");
static BEFEHLEPANEL_JS: Seite = seite!("befehlepanel.js");
static AUSWERTUNG_JS: Seite = seite!("auswertung.js");
static AKTIVITAETEN_JS: Seite = seite!("aktivitaeten.js");
static STREAMPLAN_JS: Seite = seite!("streamplan.js");
static DASHBOARD_JS: Seite = seite!("dashboard.js");
static ASSISTENT_JS: Seite = seite!("assistent.js");
static SCHUTZ_JS: Seite = seite!("schutz.js");
static VORLESEN_JS: Seite = seite!("vorlesen.js");
static SPIELE_JS: Seite = seite!("spiele.js");
static OBS_JS: Seite = seite!("obs.js");
static OFFLINE_JS: Seite = seite!("offline.js");
static STARTCHECK_JS: Seite = seite!("startcheck.js");
static UEBER_JS: Seite = seite!("ueber.js");
static OBSADRESSEN_JS: Seite = seite!("obsadressen.js");
/// Abfrage des Einmalcodes nach dem Passwort
static CODE_HTML: Seite = seite!("code.html");
/// Startpunkt für eigene Overlays, zum Herunterladen in der Hilfe
static VORLAGE_OVERLAY: Seite = seite!("vorlage-overlay.html");

fn englische_seite(name: &str, de: &str) -> String {
    Uebersetzer::neu(&WEB_TABELLE).datei(name, de)
}

impl Seite {
    fn antwort(&'static self, typ: &'static str, kopf: &HeaderMap) -> Response {
        let sprache = if will_englisch(kopf) {
            &self.en
        } else {
            &self.de
        };
        sprache.antwort(typ, kopf)
    }
}

pub(crate) fn will_englisch(kopf: &HeaderMap) -> bool {
    let k = |n| kopf.get(n).and_then(|v| v.to_str().ok());
    sb_sprache::englisch(k(header::COOKIE), k(header::ACCEPT_LANGUAGE))
}

/// Meldungen und Beschreibungen in den Antworten der API in der Sprache des Browsers. Gespeicherte
/// Inhalte (Actions, Befehle, Dateien, Export) gehen unverändert durch.
async fn sprache(req: Request, next: Next) -> Response {
    let pfad = req.uri().path();
    let uebersetzbar = [
        "/api/status",
        "/api/ops/",
        "/api/import",
        "/api/script/",
        "/api/update",
        "/api/internet",
    ]
    .iter()
    .any(|p| pfad.starts_with(p));
    let zuletzt = will_englisch(req.headers()).then_some(uebersetzbar);
    let r = next.run(req).await;
    let Some(uebersetzbar) = zuletzt else {
        return r;
    };
    let schlecht = r.status().is_client_error() || r.status().is_server_error();
    let typ = r
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|t| t.to_str().ok())
        .unwrap_or("");
    let ist_json = typ.starts_with("application/json");
    if !(schlecht && (ist_json || typ.starts_with("text/plain")) || uebersetzbar && ist_json) {
        return r;
    }
    let (mut kopf, inhalt) = r.into_parts();
    let Ok(daten) = axum::body::to_bytes(inhalt, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let neu = if ist_json {
        serde_json::from_slice::<Value>(&daten).ok().map(|mut v| {
            sb_sprache::json_uebersetzen(&mut v);
            v.to_string()
        })
    } else {
        std::str::from_utf8(&daten)
            .ok()
            .map(sb_sprache::uebersetzen)
    };
    kopf.headers.remove(header::CONTENT_LENGTH);
    match neu {
        Some(t) => Response::from_parts(kopf, t.into()),
        None => Response::from_parts(kopf, daten.into()),
    }
}

static STYLE_CSS: LazyLock<Fassung> =
    LazyLock::new(|| Fassung::neu(include_str!("../web/style.css")));
/// Fremde Bestandteile mit Lizenztexten, erzeugt von `scripts/lizenzen.mjs`
static LIZENZEN: LazyLock<Fassung> =
    LazyLock::new(|| Fassung::neu(include_str!("../web/lizenzen.txt")));

pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        ApiError(StatusCode::BAD_REQUEST, format!("{e:#}"))
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

fn not_found(what: &str) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, format!("{what} nicht gefunden"))
}

/// Nur die Overlays, für den Port, auf dem sie getrennt von der Weboberfläche laufen.
pub(crate) fn overlay_router(host: Arc<Host>) -> Router {
    // Die Weboberfläche liest von hier Einstellungen; auch „gibt es nicht“ muss bei ihr ankommen
    let lesbar = |mut r: Response| async {
        r.headers_mut().insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            header::HeaderValue::from_static("*"),
        );
        r
    };
    Router::new()
        .route("/o/{key}/{*path}", get(overlays::serve))
        .layer(middleware::map_response(lesbar))
        .layer(middleware::from_fn_with_state(
            host.clone(),
            nur_eigener_name,
        ))
        .with_state(host)
}

pub fn router(host: Arc<Host>) -> Router {
    let overlays = if host.config.overlay_port.is_some() {
        get(overlays::umleiten)
    } else {
        get(overlays::serve)
    };
    Router::new()
        .route(
            "/",
            get(|h: HeaderMap| async move {
                INDEX_HTML.antwort("text/html; charset=utf-8", &h)
            }),
        )
        .route(
            "/app.js",
            get(|h: HeaderMap| async move {
                APP_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/dienste.js",
            get(|h: HeaderMap| async move {
                DIENSTE_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/eve.js",
            get(|h: HeaderMap| async move {
                EVE_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/befehlepanel.js",
            get(|h: HeaderMap| async move {
                BEFEHLEPANEL_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/auswertung.js",
            get(|h: HeaderMap| async move {
                AUSWERTUNG_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/schutz.js",
            get(|h: HeaderMap| async move {
                SCHUTZ_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/vorlesen.js",
            get(|h: HeaderMap| async move {
                VORLESEN_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/obs.js",
            get(|h: HeaderMap| async move {
                OBS_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/spiele.js",
            get(|h: HeaderMap| async move {
                SPIELE_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/offline.js",
            get(|h: HeaderMap| async move {
                OFFLINE_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/spielautomat.js",
            get(|h: HeaderMap| async move {
                SPIELAUTOMAT_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/musik.js",
            get(|h: HeaderMap| async move {
                MUSIK_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/fernsteuerung.js",
            get(|h: HeaderMap| async move {
                FERNSTEUERUNG_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/startcheck.js",
            get(|h: HeaderMap| async move {
                STARTCHECK_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/aktivitaeten.js",
            get(|h: HeaderMap| async move {
                AKTIVITAETEN_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/streamplan.js",
            get(|h: HeaderMap| async move {
                STREAMPLAN_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/dashboard.js",
            get(|h: HeaderMap| async move {
                DASHBOARD_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/assistent.js",
            get(|h: HeaderMap| async move {
                ASSISTENT_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/vorlage-overlay.html",
            get(|h: HeaderMap| async move {
                VORLAGE_OVERLAY.antwort("text/html; charset=utf-8", &h)
            }),
        )
        .route(
            "/hilfe.js",
            get(|h: HeaderMap| async move {
                HILFE_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/editor.js",
            get(|h: HeaderMap| async move {
                EDITOR_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/obsadressen.js",
            get(|h: HeaderMap| async move {
                OBSADRESSEN_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/ueber.js",
            get(|h: HeaderMap| async move {
                UEBER_JS.antwort("text/javascript; charset=utf-8", &h)
            }),
        )
        .route(
            "/lizenzen.txt",
            get(|h: HeaderMap| async move { LIZENZEN.antwort("text/plain; charset=utf-8", &h) }),
        )
        .route(
            "/style.css",
            get(|h: HeaderMap| async move { STYLE_CSS.antwort("text/css; charset=utf-8", &h) }),
        )
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .route("/api/status", get(status))
        .route("/api/actions", get(list_actions).post(save_action))
        .route(
            "/api/actions/{id}",
            get(get_action).put(save_action_id).delete(delete_action),
        )
        .route("/api/actions/{id}/run", post(run_action))
        .route("/api/commands", get(list_commands).post(save_command))
        .route(
            "/api/commands/{id}",
            axum::routing::put(save_command_id).delete(delete_command),
        )
        .route("/api/timers", get(list_timers).post(save_timer))
        .route(
            "/api/timers/{id}",
            axum::routing::put(save_timer_id).delete(delete_timer),
        )
        .route("/api/globals", get(list_globals))
        .route(
            "/api/globals/{name}",
            axum::routing::put(set_global).delete(delete_global),
        )
        .route("/api/ops/{name}", post(call_op))
        .route("/api/events", get(events))
        .route("/api/export", get(export))
        .route("/api/import", post(import))
        .route("/api/import/streamerbot", post(import_streamerbot))
        .route("/api/script/csharp", post(translate_csharp))
        .route("/api/backups/{name}", get(download_backup))
        .route("/api/schluessel", post(schluessel_kopie))
        .route("/api/me", get(me).put(update_me))
        .route("/api/zweitfaktor/neu", post(zweitfaktor::neu))
        .route(
            "/api/zweitfaktor",
            post(zweitfaktor::einschalten).delete(zweitfaktor::ausschalten),
        )
        .route(zweitfaktor::ANMELDEN, post(zweitfaktor::anmelden))
        .route("/api/users", get(list_users).post(create_user))
        .route(
            "/api/internet",
            get(crate::internet::status).post(crate::internet::schalten),
        )
        .route("/api/befehlsliste", get(crate::befehlsliste::liste))
        .route(
            "/api/befehlsseite",
            get(crate::befehlsliste::stand).put(crate::befehlsliste::schalten),
        )
        .route(
            "/api/befehlsseite/vorschau",
            get(crate::befehlsliste::vorschau),
        )
        .route("/api/programm", post(programm_einstellen))
        .route("/api/update", get(update_status).post(update_anfordern))
        .route("/api/update/automatik", axum::routing::put(update_automatik))
        .route("/api/update/versionen", axum::routing::put(update_versionen))
        .route(
            "/api/users/{name}",
            axum::routing::put(update_user).delete(delete_user),
        )
        .route(
            "/api/files",
            get(overlays::list_files)
                .post(overlays::upload_file)
                .delete(overlays::delete_file),
        )
        .route(
            "/api/files/freigabe",
            axum::routing::put(overlays::freigeben),
        )
        .route("/api/overlays", get(overlays::list_bundled))
        .route("/api/overlays/{name}", delete(overlay_weg::entfernen))
        .route(
            "/api/overlays/{name}/install",
            post(overlays::install_bundled),
        )
        .layer(DefaultBodyLimit::max(overlays::MAX_UPLOAD + 1024))
        .layer(middleware::from_fn_with_state(host.clone(), auth))
        .layer(middleware::from_fn(schutz))
        .layer(middleware::from_fn(sprache))
        // ohne Anmeldung: Overlays für OBS
        .route("/o/{key}/{*path}", overlays)
        .layer(middleware::from_fn_with_state(
            host.clone(),
            nur_eigener_name,
        ))
        .with_state(host)
}

pub async fn start(host: Arc<Host>) -> anyhow::Result<()> {
    let addr = host.lausch_adresse(host.config.http_port);
    let listener = crate::lauschen(addr).await?;
    if host.open_mode().is_some() && !host.nur_lokal() {
        tracing::warn!("Weboberfläche ohne Passwort! STREAMBOT_ADMIN_PASSWORD setzen.");
    }
    tracing::info!("Weboberfläche auf http://{addr}/");
    // auf dem WebSocket-Port liefert sie `ws::start` mit aus
    if let Some(port) = host
        .config
        .overlay_port
        .filter(|p| *p != host.config.ws_port)
    {
        let listener = crate::lauschen(host.lausch_adresse(port)).await?;
        tracing::info!("Overlays getrennt von der Weboberfläche auf Port {port}");
        let app = overlay_router(host.clone());
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::error!("HTTP-Server für Overlays beendet: {e}");
            }
        });
    }
    let app = router(host);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        {
            tracing::error!("HTTP-Server beendet: {e}");
        }
    });
    Ok(())
}

/// Schutz der Weboberfläche im Browser: Eine fremde Webseite darf mit der gespeicherten
/// Anmeldung keine Änderungen auslösen (CSRF) und die Oberfläche nicht in einen Rahmen setzen.
async fn schutz(req: Request, next: Next) -> Response {
    let fremd = {
        let kopf = |k| req.headers().get(k).and_then(|v| v.to_str().ok());
        !req.method().is_safe()
            && kopf(header::ORIGIN)
                .is_some_and(|o| o.split_once("://").map(|(_, h)| h) != kopf(header::HOST))
    };
    if fremd {
        return (StatusCode::FORBIDDEN, "Anfrage von einer fremden Seite").into_response();
    }
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    for (k, v) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "SAMEORIGIN"),
        (header::REFERRER_POLICY, "same-origin"),
    ] {
        h.insert(k, header::HeaderValue::from_static(v));
    }
    r
}

/// Ist der Server nur auf diesem PC erreichbar, braucht es keine Anmeldung. Dann darf ihn auch keine
/// Webseite ansprechen, deren Name auf 127.0.0.1 umgebogen wurde (DNS-Rebinding).
async fn nur_eigener_name(State(host): State<Arc<Host>>, req: Request, next: Next) -> Response {
    if host.nur_lokal() {
        let name = req
            .headers()
            .get(header::HOST)
            .and_then(|h| h.to_str().ok())
            .map(|h| h.rsplit_once(':').map_or(h, |(n, _)| n).to_lowercase());
        if !matches!(name.as_deref(), Some("127.0.0.1" | "localhost")) {
            return (StatusCode::FORBIDDEN, "Nur über 127.0.0.1 erreichbar").into_response();
        }
    }
    next.run(req).await
}

/// Adresse des Besuchers. Im Internetbetrieb ist der Port nur für Caddy offen, das die echte
/// Adresse als letzten Eintrag anhängt; sonst wird die Kopfzeile nicht geglaubt.
fn besucher(host: &Host, headers: &HeaderMap, verbindung: SocketAddr) -> IpAddr {
    host.config
        .internet
        .then(|| {
            let v = headers.get("x-forwarded-for")?.to_str().ok()?;
            v.rsplit(',').next()?.trim().parse().ok()
        })
        .flatten()
        .unwrap_or(verbindung.ip())
}

/// Adresse des Besuchers für die Bremsen, von `auth` eingetragen.
#[derive(Clone, Copy)]
pub struct Besucher(pub IpAddr);

/// Plätze für die langsamen Passwort-Hashes.
static PLAETZE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

async fn auth(
    State(host): State<Arc<Host>>,
    ConnectInfo(verbindung): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    mut req: Request,
    next: Next,
) -> Response {
    let creds = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Basic "))
        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        .and_then(|b| String::from_utf8(b).ok());
    let ip = besucher(&host, &headers, verbindung);
    let mut inst = host.open_mode();
    let mut app = false;
    if inst.is_none()
        && let Some(creds) = &creds
        && let Some((name, pw)) = creds.split_once(':')
        && host.sperre.gesperrt(ip).is_none()
        && let Some(i) = host.app_login(name.trim(), pw)
    {
        inst = Some(i);
        app = true;
    }
    if inst.is_none()
        && let Some(creds) = creds
        && let Some((name, pw)) = creds.split_once(':')
    {
        if let Some(rest) = host.sperre.gesperrt(ip) {
            return zu_viele_versuche(rest);
        }
        // der Passwort-Hash rechnet absichtlich lange: nicht im Server-Thread, höchstens zwei zugleich
        let platz = PLAETZE.acquire().await;
        // noch einmal: beim Warten können andere Versuche die Sperre ausgelöst haben
        if let Some(rest) = host.sperre.gesperrt(ip) {
            return zu_viele_versuche(rest);
        }
        let (h, n, p) = (host.clone(), name.trim().to_string(), pw.to_string());
        inst = tokio::task::spawn_blocking(move || h.verify_login(&n, &p))
            .await
            .ok()
            .flatten();
        // auch das Eintragen gehört noch zum Platz, sonst schlüpft der nächste Versuch durch
        if inst.is_some() {
            host.sperre.richtig(ip);
        } else {
            tracing::warn!("Falsche Anmeldung an der Weboberfläche von {ip}");
            if host.sperre.falsch(ip, &creds) {
                tracing::warn!("{ip} ist nach zu vielen Versuchen für 15 Minuten gesperrt");
            }
        }
        drop(platz);
    }
    match inst {
        Some(_) if app && !zweitfaktor::fuer_apps(req.method(), req.uri().path()) => ApiError(
            StatusCode::FORBIDDEN,
            "Das App-Passwort gilt nur für Programme wie das Stream-Deck-Plugin".into(),
        )
        .into_response(),
        Some(inst)
            if !app
                && req.uri().path() != zweitfaktor::ANMELDEN
                && !zweitfaktor::bekannt(&inst, &headers) =>
        {
            if req.uri().path() == "/" {
                return CODE_HTML.antwort("text/html; charset=utf-8", &headers);
            }
            ApiError(
                StatusCode::FORBIDDEN,
                "Einmalcode nötig, bitte die Seite neu laden".into(),
            )
            .into_response()
        }
        Some(inst) => {
            req.extensions_mut().insert(Besucher(ip));
            req.extensions_mut().insert(inst.core.clone());
            req.extensions_mut().insert(inst);
            next.run(req).await
        }
        None => (
            StatusCode::UNAUTHORIZED,
            [(
                header::WWW_AUTHENTICATE,
                "Basic realm=\"Streambot-Server\", charset=\"UTF-8\"",
            )],
            "Anmeldung nötig",
        )
            .into_response(),
    }
}

fn zu_viele_versuche(rest: std::time::Duration) -> Response {
    let min = rest.as_secs().div_ceil(60);
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, rest.as_secs().to_string())],
        format!("Zu viele falsche Passwörter. Bitte in {min} Minuten noch einmal versuchen."),
    )
        .into_response()
}

async fn status(Extension(core): Extension<CoreRef>) -> Json<Value> {
    Json(json!({
        "version": sb_core::VERSION,
        "vorab": sb_core::tools::vorab(),
        "name": core.config.instance_name,
        "modules": core.status(),
        "ops": core.list_ops(),
        "events": crate::ws::known_events(),
    }))
}

// ---------- Actions ----------
async fn list_actions(Extension(core): Extension<CoreRef>) -> Json<Value> {
    Json(json!(*core.store.actions()))
}

async fn get_action(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<String>,
) -> ApiResult<Json<Action>> {
    core.store
        .find_action(&id)
        .map(Json)
        .ok_or_else(|| not_found("Action"))
}

async fn save_action(
    Extension(core): Extension<CoreRef>,
    Json(a): Json<Action>,
) -> ApiResult<Json<Action>> {
    if a.name.trim().is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Name fehlt".into()));
    }
    if core
        .store
        .actions()
        .iter()
        .any(|x| x.id != a.id && x.name.eq_ignore_ascii_case(&a.name))
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("Es gibt schon eine Action „{}“", a.name),
        ));
    }
    core.store.put_action(&a)?;
    Ok(Json(a))
}

async fn save_action_id(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<Uuid>,
    Json(mut a): Json<Action>,
) -> ApiResult<Json<Action>> {
    a.id = id;
    save_action(Extension(core), Json(a)).await
}

async fn delete_action(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    if core.store.delete_action(id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found("Action"))
    }
}

#[derive(Deserialize, Default)]
struct RunBody {
    #[serde(default)]
    args: Args,
    #[serde(default)]
    wait: bool,
}

async fn run_action(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<String>,
    body: Option<Json<RunBody>>,
) -> ApiResult<Json<Value>> {
    let body = body.map(|b| b.0).unwrap_or_default();
    let mut args = body.args;
    args.insert("__source".into(), json!("WebUi"));
    let out = core.run_action(&id, args, body.wait).await?;
    Ok(Json(json!({ "ok": true, "args": out })))
}

// ---------- Befehle ----------
async fn list_commands(Extension(core): Extension<CoreRef>) -> Json<Value> {
    Json(json!(*core.store.commands()))
}

async fn save_command(
    Extension(core): Extension<CoreRef>,
    Json(c): Json<Command>,
) -> ApiResult<Json<Command>> {
    if c.name.trim().is_empty() || c.commands.iter().all(|x| x.trim().is_empty()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Name und mindestens ein Befehl nötig".into(),
        ));
    }
    core.store.put_command(&c)?;
    Ok(Json(c))
}

async fn save_command_id(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<Uuid>,
    Json(mut c): Json<Command>,
) -> ApiResult<Json<Command>> {
    c.id = id;
    save_command(Extension(core), Json(c)).await
}

async fn delete_command(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    if core.store.delete_command(id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found("Befehl"))
    }
}

// ---------- Timer ----------
async fn list_timers(Extension(core): Extension<CoreRef>) -> Json<Value> {
    Json(json!(*core.store.timers()))
}

async fn save_timer(
    Extension(core): Extension<CoreRef>,
    Json(t): Json<Timer>,
) -> ApiResult<Json<Timer>> {
    if t.name.trim().is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Name fehlt".into()));
    }
    core.store.put_timer(&t)?;
    Ok(Json(t))
}

async fn save_timer_id(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<Uuid>,
    Json(mut t): Json<Timer>,
) -> ApiResult<Json<Timer>> {
    t.id = id;
    save_timer(Extension(core), Json(t)).await
}

async fn delete_timer(
    Extension(core): Extension<CoreRef>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    if core.store.delete_timer(id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found("Timer"))
    }
}

// ---------- Globale Variablen ----------
#[derive(Deserialize)]
struct PersistedQuery {
    #[serde(default = "yes")]
    persisted: bool,
}
fn yes() -> bool {
    true
}

async fn list_globals(
    Extension(core): Extension<CoreRef>,
    Query(q): Query<PersistedQuery>,
) -> Json<Value> {
    Json(json!(core.store.globals(q.persisted)))
}

#[derive(Deserialize)]
struct GlobalBody {
    value: Value,
    #[serde(default = "yes")]
    persisted: bool,
}

async fn set_global(
    Extension(core): Extension<CoreRef>,
    Path(name): Path<String>,
    Json(b): Json<GlobalBody>,
) -> ApiResult<StatusCode> {
    core.store.set_global(&name, b.value, b.persisted)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_global(
    Extension(core): Extension<CoreRef>,
    Path(name): Path<String>,
    Query(q): Query<PersistedQuery>,
) -> ApiResult<StatusCode> {
    core.store.unset_global(&name, q.persisted)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- Modul-Funktionen ----------
async fn call_op(
    Extension(core): Extension<CoreRef>,
    Path(name): Path<String>,
    body: Option<Json<Value>>,
) -> ApiResult<Json<Value>> {
    let params = body.map(|b| b.0).unwrap_or(Value::Null);
    Ok(Json(core.call_op(&name, params).await?))
}

// ---------- Live-Ereignisse ----------
async fn events(
    Extension(core): Extension<CoreRef>,
) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
    let ende = core.gestoppt();
    let stream = BroadcastStream::new(core.bus.subscribe()).filter_map(|ev| {
        let ev = ev.ok()?;
        let data = json!({
            "time": ev.timestamp.to_rfc3339(),
            "event": ev.name(),
            "public": ev.public,
            "args": ev.args,
        });
        Some(Ok(SseEvent::default().data(data.to_string())))
    });
    Sse::new(futures_util::StreamExt::take_until(stream, Box::pin(ende)))
        .keep_alive(KeepAlive::default())
}

// ---------- Export / Import ----------
async fn export(Extension(core): Extension<CoreRef>) -> impl IntoResponse {
    let data = json!({
        "format": "streambot-server",
        "version": 1,
        "actions": *core.store.actions(),
        "commands": *core.store.commands(),
        "timers": *core.store.timers(),
        "globals": core.store.globals(true),
        "community": core.store.community_export().unwrap_or(Value::Null),
        "dashboard": sb_core::dashboard::lesen(&core.store)["seiten"],
    });
    (
        [(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"streambot-export.json\"",
        )],
        Json(data),
    )
}

#[derive(Deserialize)]
struct CsBody {
    code: String,
}

/// C#-Skript (aus Streamer.bot) nach JavaScript übersetzen – für den Skript-Editor.
async fn translate_csharp(
    Extension(core): Extension<CoreRef>,
    Json(b): Json<CsBody>,
) -> ApiResult<Json<Value>> {
    let t = core
        .script_runner()
        .and_then(|r| r.translate_csharp(&b.code))
        .ok_or_else(|| {
            ApiError(
                StatusCode::NOT_IMPLEMENTED,
                "Keine Skriptsprache geladen".into(),
            )
        })?;
    Ok(Json(json!(t)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SbImportBody {
    text: String,
    #[serde(default)]
    apply: bool,
    #[serde(default)]
    overwrite: bool,
    /// nur diese Actions (Namen); leer = alle
    #[serde(default)]
    only: Vec<String>,
}

/// Streamer.bot-Import: ohne `apply` nur Vorschau mit Bericht, sonst übernehmen.
async fn import_streamerbot(
    Extension(core): Extension<CoreRef>,
    Json(b): Json<SbImportBody>,
) -> ApiResult<Json<Value>> {
    use sb_core::sbimport;
    let bad = |e: anyhow::Error| ApiError(StatusCode::BAD_REQUEST, format!("{e:#}"));
    let root = sbimport::decode(&b.text).map_err(bad)?;
    let events = crate::ws::known_events();
    let known = |k: &str| {
        let (src, kind) = k.split_once('.').unwrap_or((k, ""));
        events
            .get(src)
            .and_then(|l| l.as_array())
            .is_some_and(|l| l.iter().any(|x| x.as_str() == Some(kind)))
    };
    let runner = core.script_runner();
    let translate = |cs: &str| runner.as_ref().and_then(|r| r.translate_csharp(cs));
    let mut imp = sbimport::convert(&root, &known, &translate).map_err(bad)?;
    let vorhanden = core.store.actions();
    let finde = |a: &Action| {
        vorhanden
            .iter()
            .find(|x| x.id == a.id || x.name.eq_ignore_ascii_case(&a.name))
            .map(|x| x.id)
    };
    for (a, r) in imp.actions.iter().zip(imp.report.iter_mut()) {
        r.exists = finde(a).is_some();
    }
    let cmds_da = core.store.commands();
    let timer_da = core.store.timers();
    if !b.apply {
        return Ok(Json(json!({
            "meta": imp.meta,
            "report": imp.report,
            "notes": imp.notes,
            "commands": imp.commands.iter().map(|c| json!({
                "name": c.name, "commands": c.commands,
                "exists": cmds_da.iter().any(|x| x.id == c.id || x.name.eq_ignore_ascii_case(&c.name)),
            })).collect::<Vec<_>>(),
            "timers": imp.timers.iter().map(|t| json!({
                "name": t.name, "interval": t.interval,
                "exists": timer_da.iter().any(|x| x.id == t.id || x.name.eq_ignore_ascii_case(&t.name)),
            })).collect::<Vec<_>>(),
        })));
    }
    let gewaehlt = |name: &str| b.only.is_empty() || b.only.iter().any(|n| n == name);
    let (mut na, mut nc, mut nt, mut skipped) = (0, 0, 0, 0);
    // Befehle und Timer zuerst: gibt es sie schon, zeigen die Trigger auf die vorhandenen
    let mut id_map: std::collections::HashMap<String, String> = Default::default();
    for mut c in imp.commands {
        if let Some(x) = cmds_da
            .iter()
            .find(|x| x.id == c.id || x.name.eq_ignore_ascii_case(&c.name))
        {
            id_map.insert(c.id.to_string(), x.id.to_string());
            if !b.overwrite {
                continue;
            }
            c.id = x.id;
        }
        core.store.put_command(&c)?;
        nc += 1;
    }
    for mut t in imp.timers {
        if let Some(x) = timer_da
            .iter()
            .find(|x| x.id == t.id || x.name.eq_ignore_ascii_case(&t.name))
        {
            id_map.insert(t.id.to_string(), x.id.to_string());
            if !b.overwrite {
                continue;
            }
            t.id = x.id;
        }
        core.store.put_timer(&t)?;
        nt += 1;
    }
    for mut a in imp.actions {
        if !gewaehlt(&a.name) {
            continue;
        }
        if let Some(id) = finde(&a) {
            if !b.overwrite {
                skipped += 1;
                continue;
            }
            a.id = id;
        }
        for t in &mut a.triggers {
            for key in ["commandId", "timerId"] {
                if let Some(neu) = t
                    .filter
                    .get(key)
                    .and_then(|v| v.as_str())
                    .and_then(|v| id_map.get(v))
                {
                    t.filter.insert(key.into(), json!(neu));
                }
            }
        }
        core.store.put_action(&a)?;
        na += 1;
    }
    Ok(Json(
        json!({ "actions": na, "commands": nc, "timers": nt, "skipped": skipped }),
    ))
}

async fn download_backup(
    Extension(core): Extension<CoreRef>,
    Path(name): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let path = core
        .backup_path(&name)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Sicherung nicht gefunden".into()))?;
    let data = tokio::fs::read(&path)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        data,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SchluesselBody {
    /// Login-Passwort des Admins, noch einmal eingegeben
    passwort: String,
    datei_passwort: String,
}

/// Schlüssel für die gespeicherten Zugänge herunterladen. Eine offene Anmeldung im Browser reicht
/// dafür nicht, und die Datei ist selbst verschlüsselt (im Heimnetz läuft die Seite über http).
async fn schluessel_kopie(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    ConnectInfo(verbindung): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(b): Json<SchluesselBody>,
) -> ApiResult<impl IntoResponse> {
    require_admin(&inst)?;
    let verboten = |t: &str| ApiError(StatusCode::FORBIDDEN, t.into());
    if !inst.user.read().has_password() {
        return Err(verboten(
            "Bitte erst ein Login-Passwort setzen (Mein Konto)",
        ));
    }
    let ip = besucher(&host, &headers, verbindung);
    let frei = || match host.schluessel_sperre.gesperrt(ip) {
        Some(_) => Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "Zu viele falsche Passwörter. Bitte in 15 Minuten noch einmal versuchen.".into(),
        )),
        None => Ok(()),
    };
    frei()?;
    let name = inst.name();
    let _platz = PLAETZE.acquire().await;
    // noch einmal: beim Warten können andere Versuche die Sperre ausgelöst haben
    frei()?;
    let (h, n) = (host.clone(), name.clone());
    let datei = tokio::task::spawn_blocking(move || {
        h.verify_login(&n, &b.passwort)
            .ok_or(b.passwort)
            .map(|_| h.schluessel_kopie(&b.datei_passwort))
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let datei = match datei {
        Ok(d) => d?,
        Err(falsch) => {
            tracing::warn!("Schlüssel-Download von {ip}: falsches Passwort für „{name}“");
            host.schluessel_sperre.falsch(ip, &falsch);
            return Err(verboten("Das Login-Passwort stimmt nicht"));
        }
    };
    host.schluessel_sperre.richtig(ip);
    tracing::warn!("Schlüssel für die Zugänge von „{name}“ heruntergeladen ({ip})");
    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        datei,
    ))
}

#[derive(Deserialize)]
struct ImportBody {
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    commands: Vec<Command>,
    #[serde(default)]
    timers: Vec<Timer>,
    #[serde(default)]
    globals: std::collections::BTreeMap<String, Value>,
    #[serde(default)]
    community: Option<Value>,
    #[serde(default)]
    dashboard: Option<Value>,
}

async fn import(
    Extension(core): Extension<CoreRef>,
    Json(b): Json<ImportBody>,
) -> ApiResult<Json<Value>> {
    for a in &b.actions {
        core.store.put_action(a)?;
    }
    for c in &b.commands {
        core.store.put_command(c)?;
    }
    for t in &b.timers {
        core.store.put_timer(t)?;
    }
    for (k, v) in &b.globals {
        core.store.set_global(k, v.clone(), true)?;
    }
    let community = match &b.community {
        Some(c) if c.is_object() => core.store.community_import(c)?,
        _ => Value::Null,
    };
    if let Some(d) = b.dashboard.as_ref().filter(|d| d.is_array()) {
        sb_core::dashboard::speichern(&core.store, d, None)?;
    }
    Ok(Json(json!({
        "actions": b.actions.len(),
        "commands": b.commands.len(),
        "timers": b.timers.len(),
        "globals": b.globals.len(),
        "community": community,
    })))
}

// ---------- Benutzer ----------
fn user_json(inst: &Instance, with_secret: bool) -> Value {
    let u = inst.user.read();
    let status = inst.core.status();
    let mut v = json!({
        "name": u.name,
        "display": u.display,
        "admin": u.admin,
        "filesDir": u.files_dir,
        "heimnetz": u.heimnetz,
        "created": u.created,
        "hasWsPassword": !u.ws_password.is_empty(),
        "wsPath": format!("/u/{}", u.name),
        "overlayPath": format!("/o/{}/", inst.overlay_key()),
        "twitch": status.get("twitch").and_then(|t| t.get("broadcaster")).and_then(|b| b.get("name")).cloned(),
        "obs": status.get("obs").and_then(|o| o.get("connected")).cloned(),
        "clients": inst.clients.load(std::sync::atomic::Ordering::Relaxed),
    });
    if with_secret {
        v["wsPassword"] = json!(u.ws_password);
    }
    v
}

pub(crate) fn require_admin(inst: &Instance) -> ApiResult<()> {
    if inst.user.read().admin {
        Ok(())
    } else {
        Err(ApiError(StatusCode::FORBIDDEN, "Nur für Admins".into()))
    }
}

// ---------- Update aus der Weboberfläche ----------
// Der Container legt nur leere Auftragsdateien in data/update/ ab. Ein Systemdienst auf dem Host
// (eingerichtet von update.sh) achtet darauf und führt update.sh aus; er liest keinen Inhalt.

pub(crate) fn update_dir(host: &Host) -> std::path::PathBuf {
    host.config.data_dir.join("update")
}

/// Wo das Ergebnis des letzten Updates liegt. Ein `update.sh` von früher schreibt noch nach
/// `data/update/`.
fn stand_dir(host: &Host) -> std::path::PathBuf {
    host.config
        .stand_dir
        .clone()
        .filter(|d| d.join("stand.json").exists())
        .unwrap_or_else(|| update_dir(host))
}

/// `stand.json` von update.sh bzw. vom Programm; `Null`, wenn es sie nicht gibt.
pub(crate) fn update_stand(host: &Host) -> Value {
    std::fs::read_to_string(stand_dir(host).join("stand.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

async fn update_status(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
) -> ApiResult<Json<Value>> {
    require_admin(&inst)?;
    let dir = update_dir(&host);
    let stand = update_stand(&host);
    let log = std::fs::read_to_string(stand_dir(&host).join("log.txt")).unwrap_or_default();
    let zeilen: Vec<&str> = log.lines().collect();
    // für die Schritt-Anzeige: Überschriften des Skripts und wie viele Pakete schon übersetzt sind
    let schritte: Vec<&str> = zeilen
        .iter()
        .filter_map(|z| z.strip_prefix("==> "))
        .collect();
    let kompiliert = zeilen.iter().filter(|z| z.contains(" Compiling ")).count();
    let log = zeilen[zeilen.len().saturating_sub(200)..].join("\n");
    Ok(Json(json!({
        "eingerichtet": stand.get("dienst").is_some(),
        "automatik": Automatik::lesen(&host),
        "vorab": sb_core::tools::vorab(),
        "stand": stand,
        "wartet": {
            "starten": dir.join("starten").exists(),
            "pruefen": dir.join("pruefen").exists(),
        },
        "log": log,
        "schritte": schritte,
        "kompiliert": kompiliert,
    })))
}

#[derive(Deserialize)]
struct UpdateAuftrag {
    aktion: String,
}

async fn update_anfordern(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(b): Json<UpdateAuftrag>,
) -> ApiResult<Json<Value>> {
    require_admin(&inst)?;
    let datei = match b.aktion.as_str() {
        "starten" => "starten",
        "pruefen" => "pruefen",
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "aktion: starten oder pruefen".into(),
            ));
        }
    };
    let dir = update_dir(&host);
    std::fs::create_dir_all(&dir)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    std::fs::write(dir.join(datei), b"")
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    tracing::info!("Update-Auftrag „{datei}“ von {}", inst.user.read().name);
    Ok(Json(json!({ "ok": true })))
}

async fn update_automatik(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(a): Json<Automatik>,
) -> ApiResult<StatusCode> {
    require_admin(&inst)?;
    a.pruefen()
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;
    a.speichern(&host)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct UpdateVersionen {
    vorab: bool,
}

/// Nur stabile Versionen oder auch Vorabversionen.
async fn update_versionen(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(b): Json<UpdateVersionen>,
) -> ApiResult<StatusCode> {
    require_admin(&inst)?;
    crate::autoupdate::setze_vorab(&host, b.vorab)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- Programm für Windows, Mac und Linux ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProgrammEinstellungen {
    twitch_client_id: String,
}

/// Beim Programm gibt es keine `.env` zum Bearbeiten auf einem Server: Client-ID in die
/// Einstellungsdatei schreiben und das Programm um einen Neustart bitten.
async fn programm_einstellen(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(b): Json<ProgrammEinstellungen>,
) -> ApiResult<StatusCode> {
    require_admin(&inst)?;
    if !host.config.programm {
        return Err(not_found("Programm"));
    }
    let id = b.twitch_client_id.trim();
    if !(20..=60).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Das ist keine Twitch-Client-ID (30 Buchstaben und Ziffern)".into(),
        ));
    }
    sb_core::einstellungen::setzen(&host.config.einstellungen_datei(), "TWITCH_CLIENT_ID", id)?;
    std::fs::write(host.config.data_dir.join("neustart"), b"")
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn me(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
) -> Json<Value> {
    let mut v = user_json(&inst, true);
    v["openMode"] = json!(host.open_mode().is_some());
    v["passwortSchwach"] = json!(
        inst.passwort_schwach
            .load(std::sync::atomic::Ordering::Relaxed)
    );
    v["overlayPort"] = json!(host.config.overlay_port_aussen());
    v["zweitfaktor"] = json!(inst.zweitfaktor_an());
    v["userCount"] = json!(host.instances().len());
    Json(v)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MeUpdate {
    display: Option<String>,
    password: Option<String>,
    ws_password: Option<String>,
}

async fn update_me(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(b): Json<MeUpdate>,
) -> ApiResult<StatusCode> {
    let upd = UserUpdate {
        display: b.display,
        password: b.password.filter(|p| !p.is_empty()),
        ws_password: b.ws_password,
        ..Default::default()
    };
    host.update_user(&inst.name(), upd)?;
    if let Some(i) = host.get(&inst.name()) {
        crate::ws::update_status(&i);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn list_users(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
) -> ApiResult<Json<Value>> {
    require_admin(&inst)?;
    Ok(Json(json!(
        host.instances()
            .iter()
            .map(|i| user_json(i, false))
            .collect::<Vec<_>>()
    )))
}

#[derive(Deserialize)]
struct NewUser {
    name: String,
    #[serde(default)]
    display: String,
    password: String,
    #[serde(default)]
    admin: bool,
}

async fn create_user(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(b): Json<NewUser>,
) -> ApiResult<Json<Value>> {
    require_admin(&inst)?;
    let created = host.create_user(&b.name, &b.display, &b.password, b.admin)?;
    crate::ws::update_status(&created);
    Ok(Json(user_json(&created, false)))
}

async fn update_user(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Path(name): Path<String>,
    Json(upd): Json<UserUpdate>,
) -> ApiResult<StatusCode> {
    require_admin(&inst)?;
    host.update_user(&name, upd)?;
    if let Some(i) = host.get(&name) {
        crate::ws::update_status(&i);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_user(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Path(name): Path<String>,
) -> ApiResult<StatusCode> {
    require_admin(&inst)?;
    if inst.name() == name {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Du kannst dich nicht selbst löschen".into(),
        ));
    }
    host.delete_user(&name)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jedes fremde Paket aus Cargo.lock muss in den Lizenzhinweisen stehen.
    #[test]
    fn lizenzen_vollstaendig() {
        let bekannt: std::collections::HashSet<&str> = LIZENZEN
            .text
            .lines()
            .map(|z| z.strip_prefix("- ").unwrap_or(z))
            .map(|z| z.split(" | ").next().unwrap_or(z))
            .collect();
        let fehlt: Vec<String> = include_str!("../../../Cargo.lock")
            .split("[[package]]")
            .filter(|p| p.contains("\nsource = "))
            .filter_map(|p| {
                let wert = |k: &str| {
                    p.lines()
                        .find_map(|z| z.strip_prefix(k)?.strip_prefix(" = \"")?.strip_suffix('"'))
                };
                Some(format!("{} {}", wert("name")?, wert("version")?))
            })
            .filter(|p| !bekannt.contains(p.as_str()))
            .collect();
        assert!(
            fehlt.is_empty(),
            "Cargo.lock hat sich geändert, bitte `node scripts/lizenzen.mjs` ausführen. Es fehlen: {fehlt:?}"
        );
    }

    /// Die englische Oberfläche muss sich bauen lassen und darf keine Texte auslassen. Meldet der
    /// Test etwas, fehlt eine Zeile in `web/en.txt`.
    #[test]
    fn oberflaeche_vollstaendig_englisch() {
        let mut fehlt = Vec::new();
        for (name, s) in [
            ("index.html", &INDEX_HTML),
            ("app.js", &APP_JS),
            ("editor.js", &EDITOR_JS),
            ("hilfe.js", &HILFE_JS),
            ("dienste.js", &DIENSTE_JS),
            ("eve.js", &EVE_JS),
            ("musik.js", &MUSIK_JS),
            ("spielautomat.js", &SPIELAUTOMAT_JS),
            ("fernsteuerung.js", &FERNSTEUERUNG_JS),
            ("befehlepanel.js", &BEFEHLEPANEL_JS),
            ("auswertung.js", &AUSWERTUNG_JS),
            ("aktivitaeten.js", &AKTIVITAETEN_JS),
            ("streamplan.js", &STREAMPLAN_JS),
            ("dashboard.js", &DASHBOARD_JS),
            ("assistent.js", &ASSISTENT_JS),
            ("schutz.js", &SCHUTZ_JS),
            ("vorlesen.js", &VORLESEN_JS),
            ("spiele.js", &SPIELE_JS),
            ("obs.js", &OBS_JS),
            ("offline.js", &OFFLINE_JS),
            ("startcheck.js", &STARTCHECK_JS),
            ("ueber.js", &UEBER_JS),
            ("obsadressen.js", &OBSADRESSEN_JS),
            ("code.html", &CODE_HTML),
            ("vorlage-overlay.html", &VORLAGE_OVERLAY),
        ] {
            let mut u = Uebersetzer::neu(&WEB_TABELLE);
            assert_ne!(u.datei(name, &s.de.text), s.de.text);
            // Kennungen, Code und Namen sehen auch wie Texte aus; hier zählt, was deutsch ist
            fehlt.extend(u.fehlt.into_iter().filter(|t| {
                t.contains(|c| "äöüßÄÖÜ„".contains(c))
                    || t.split(|c: char| !c.is_alphabetic()).any(|w| {
                        [
                            "und", "oder", "der", "das", "nicht", "ist", "mit", "für", "von",
                            "ein", "eine", "kein", "keine", "wird", "zum", "zur", "bei", "noch",
                            "bitte", "alle", "fehlt", "aus", "auf",
                        ]
                        .contains(&w)
                    })
            }));
        }
        assert!(fehlt.is_empty(), "ohne Übersetzung: {fehlt:#?}");
    }
}
