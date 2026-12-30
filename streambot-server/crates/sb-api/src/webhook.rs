//! Eigener Port für alles, was aus dem Internet erreichbar sein darf: eingehende Webhooks (Ko-fi und
//! Kick), die öffentliche Seite mit den Chatbefehlen und die Spendenseite für PayPal.
//!
//! Dieser Port darf ins Internet freigegeben werden (z. B. über eine Portweiterleitung oder einen
//! Cloudflare-Tunnel): Er kennt nur `/kofi/<schlüssel>`,
//! `POST /kick/<schlüssel>` `/befehle/<schlüssel>` und `/spende/<schlüssel>` (beide erst nach dem Einschalten), die Weboberfläche ist hier nicht
//! erreichbar. Der Schlüssel ist pro Benutzer zufällig; zusätzlich wird bei
//! Ko-fi der „Verification Token“ und bei Kick die Signatur geprüft.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use base64::Engine as _;
use sb_host::{Host, Instance};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Benutzer zum geheimen Schlüssel in der Adresse. `feld` = Pfad in der Einstellung `name`.
pub(crate) fn find(host: &Host, name: &str, feld: &str, key: &str) -> Option<Arc<Instance>> {
    if key.len() < 10 {
        return None;
    }
    host.instances().into_iter().find(|i| {
        i.core
            .store
            .setting::<Value>(name)
            .is_some_and(|c| c.pointer(feld).and_then(|k| k.as_str()) == Some(key))
    })
}

async fn kick(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let Some(inst) = find(&host, "chatPlattformen", "/kickSchluessel", &key) else {
        return (StatusCode::NOT_FOUND, "unbekannt").into_response();
    };
    let kopf = |k: &str| {
        headers
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    let daten = json!({
        "id": kopf("kick-event-message-id"),
        "zeit": kopf("kick-event-message-timestamp"),
        "typ": kopf("kick-event-type"),
        "signatur": kopf("kick-event-signature"),
        "body": base64::engine::general_purpose::STANDARD.encode(&body),
    });
    match inst.core.call_op("chat.kickWebhook", daten).await {
        Ok(_) => (StatusCode::OK, "ok").into_response(),
        Err(e) => {
            tracing::warn!("Kick-Webhook für {}: {e:#}", inst.name());
            // keine Einzelheiten nach außen
            (StatusCode::FORBIDDEN, "abgelehnt").into_response()
        }
    }
}

async fn kofi(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    Form(form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let Some(inst) = find(&host, "donations", "/kofi/hookKey", &key) else {
        tracing::warn!("Ko-fi-Webhook mit unbekannter Adresse (falsch kopiert oder veraltet)");
        return (StatusCode::NOT_FOUND, "unbekannt").into_response();
    };
    let Some(data) = form.get("data") else {
        return (StatusCode::BAD_REQUEST, "Feld „data“ fehlt").into_response();
    };
    match inst
        .core
        .call_op("donations.kofiWebhook", json!({ "data": data }))
        .await
    {
        Ok(_) => (StatusCode::OK, "ok").into_response(),
        Err(e) => {
            tracing::warn!("Ko-fi-Webhook für {}: {e:#}", inst.name());
            (StatusCode::FORBIDDEN, format!("{e:#}")).into_response()
        }
    }
}

/// Im Browser geöffnet: zeigt, ob die Adresse von außen erreichbar ist und stimmt.
async fn kofi_pruefen(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    kopf: HeaderMap,
) -> impl IntoResponse {
    let (status, text) = match find(&host, "donations", "/kofi/hookKey", &key) {
        Some(_) => (
            StatusCode::OK,
            "Simulat-Streamer: Diese Ko-fi-Adresse stimmt und ist erreichbar.",
        ),
        None => (
            StatusCode::NOT_FOUND,
            "Simulat-Streamer ist erreichbar, aber diese Ko-fi-Adresse gibt es nicht. Bitte neu kopieren.",
        ),
    };
    let text = if crate::http::will_englisch(&kopf) {
        sb_sprache::uebersetzen(text)
    } else {
        text.to_string()
    };
    (status, text)
}

pub fn router(host: Arc<Host>) -> Router {
    Router::new()
        .route("/", get(|| async { "Simulat-Streamer: Webhooks" }))
        .route("/kofi/{key}", post(kofi).get(kofi_pruefen))
        .route("/kick/{key}", post(kick))
        .route("/befehle/{key}", get(crate::befehlsliste::oeffentlich))
        .route(
            "/spende/{key}",
            get(crate::spendenseite::zeigen).post(crate::spendenseite::spenden),
        )
        .route("/spende/{key}/danke", get(crate::spendenseite::danke))
        .with_state(host)
}

pub async fn start(host: Arc<Host>) -> anyhow::Result<()> {
    let port = host.config.webhook_port;
    if port == 0 {
        return Ok(());
    }
    crate::internet::adresse_verfolgen(host.clone());
    let addr = host.lausch_adresse(port);
    let listener = crate::lauschen(addr).await?;
    tracing::info!("Webhooks (Ko-fi, Kick) und Spendenseite auf http://{addr}/");
    let app = router(host);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("Webhook-Server beendet: {e}");
        }
    });
    Ok(())
}
