//! Weboberfläche und HTTP-API (`/api/...`), geschützt mit dem Admin-Passwort.

use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use futures_util::Stream;
use sb_core::model::{Action, Command, Timer};
use sb_core::{Args, CoreRef};
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use uuid::Uuid;

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLE_CSS: &str = include_str!("../web/style.css");

pub struct ApiError(StatusCode, String);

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

type ApiResult<T> = Result<T, ApiError>;

fn not_found(what: &str) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, format!("{what} nicht gefunden"))
}

pub fn router(core: CoreRef) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
                    INDEX_HTML,
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    APP_JS,
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    STYLE_CSS,
                )
            }),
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
        .layer(middleware::from_fn_with_state(core.clone(), auth))
        .with_state(core)
}

pub async fn start(core: CoreRef) -> anyhow::Result<()> {
    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], core.config.http_port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    if core.config.admin_password.is_empty() {
        tracing::warn!("Weboberfläche ohne Passwort! STREAMBOT_ADMIN_PASSWORD setzen.");
    }
    tracing::info!("Weboberfläche auf http://{addr}/");
    let app = router(core);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("HTTP-Server beendet: {e}");
        }
    });
    Ok(())
}

async fn auth(
    State(core): State<CoreRef>,
    headers: HeaderMap,
    req: Request,
    next: Next,
) -> Response {
    let pw = &core.config.admin_password;
    if pw.is_empty() {
        return next.run(req).await;
    }
    let ok = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Basic "))
        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .is_some_and(|s| s == format!("admin:{pw}"));
    if ok {
        next.run(req).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            [(
                header::WWW_AUTHENTICATE,
                "Basic realm=\"Streambot-Server\", charset=\"UTF-8\"",
            )],
            "Anmeldung nötig (Benutzer: admin)",
        )
            .into_response()
    }
}

async fn status(State(core): State<CoreRef>) -> Json<Value> {
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "name": core.config.instance_name,
        "modules": core.status(),
        "ops": core.list_ops(),
        "events": crate::ws::known_events(),
    }))
}

// ---------- Actions ----------
async fn list_actions(State(core): State<CoreRef>) -> Json<Value> {
    Json(json!(*core.store.actions()))
}

async fn get_action(
    State(core): State<CoreRef>,
    Path(id): Path<String>,
) -> ApiResult<Json<Action>> {
    core.store
        .find_action(&id)
        .map(Json)
        .ok_or_else(|| not_found("Action"))
}

async fn save_action(
    State(core): State<CoreRef>,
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
    State(core): State<CoreRef>,
    Path(id): Path<Uuid>,
    Json(mut a): Json<Action>,
) -> ApiResult<Json<Action>> {
    a.id = id;
    save_action(State(core), Json(a)).await
}

async fn delete_action(State(core): State<CoreRef>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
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
    State(core): State<CoreRef>,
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
async fn list_commands(State(core): State<CoreRef>) -> Json<Value> {
    Json(json!(*core.store.commands()))
}

async fn save_command(
    State(core): State<CoreRef>,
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
    State(core): State<CoreRef>,
    Path(id): Path<Uuid>,
    Json(mut c): Json<Command>,
) -> ApiResult<Json<Command>> {
    c.id = id;
    save_command(State(core), Json(c)).await
}

async fn delete_command(
    State(core): State<CoreRef>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    if core.store.delete_command(id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found("Befehl"))
    }
}

// ---------- Timer ----------
async fn list_timers(State(core): State<CoreRef>) -> Json<Value> {
    Json(json!(*core.store.timers()))
}

async fn save_timer(State(core): State<CoreRef>, Json(t): Json<Timer>) -> ApiResult<Json<Timer>> {
    if t.name.trim().is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Name fehlt".into()));
    }
    core.store.put_timer(&t)?;
    Ok(Json(t))
}

async fn save_timer_id(
    State(core): State<CoreRef>,
    Path(id): Path<Uuid>,
    Json(mut t): Json<Timer>,
) -> ApiResult<Json<Timer>> {
    t.id = id;
    save_timer(State(core), Json(t)).await
}

async fn delete_timer(State(core): State<CoreRef>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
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

async fn list_globals(State(core): State<CoreRef>, Query(q): Query<PersistedQuery>) -> Json<Value> {
    Json(json!(core.store.globals(q.persisted)))
}

#[derive(Deserialize)]
struct GlobalBody {
    value: Value,
    #[serde(default = "yes")]
    persisted: bool,
}

async fn set_global(
    State(core): State<CoreRef>,
    Path(name): Path<String>,
    Json(b): Json<GlobalBody>,
) -> ApiResult<StatusCode> {
    core.store.set_global(&name, b.value, b.persisted)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_global(
    State(core): State<CoreRef>,
    Path(name): Path<String>,
    Query(q): Query<PersistedQuery>,
) -> ApiResult<StatusCode> {
    core.store.unset_global(&name, q.persisted)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- Modul-Funktionen ----------
async fn call_op(
    State(core): State<CoreRef>,
    Path(name): Path<String>,
    body: Option<Json<Value>>,
) -> ApiResult<Json<Value>> {
    let params = body.map(|b| b.0).unwrap_or(Value::Null);
    Ok(Json(core.call_op(&name, params).await?))
}

// ---------- Live-Ereignisse ----------
async fn events(
    State(core): State<CoreRef>,
) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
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
    Sse::new(stream).keep_alive(KeepAlive::default())
}

// ---------- Export / Import ----------
async fn export(State(core): State<CoreRef>) -> impl IntoResponse {
    let data = json!({
        "format": "streambot-server",
        "version": 1,
        "actions": *core.store.actions(),
        "commands": *core.store.commands(),
        "timers": *core.store.timers(),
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
struct ImportBody {
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    commands: Vec<Command>,
    #[serde(default)]
    timers: Vec<Timer>,
}

async fn import(State(core): State<CoreRef>, Json(b): Json<ImportBody>) -> ApiResult<Json<Value>> {
    for a in &b.actions {
        core.store.put_action(a)?;
    }
    for c in &b.commands {
        core.store.put_command(c)?;
    }
    for t in &b.timers {
        core.store.put_timer(t)?;
    }
    Ok(Json(
        json!({ "actions": b.actions.len(), "commands": b.commands.len(), "timers": b.timers.len() }),
    ))
}
