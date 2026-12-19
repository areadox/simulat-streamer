//! Eigener Port nur für eingehende Webhooks (Ko-fi).
//!
//! Dieser Port darf ins Internet freigegeben werden (z. B. über eine Portweiterleitung oder einen
//! Cloudflare-Tunnel): Er kennt nur `POST /kofi/<schlüssel>`, die Weboberfläche ist hier nicht
//! erreichbar. Der Schlüssel ist pro Benutzer zufällig; zusätzlich prüft Ko-fi seinen
//! „Verification Token“.

use axum::Router;
use axum::extract::{Form, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use sb_host::{Host, Instance};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

fn find(host: &Host, key: &str) -> Option<Arc<Instance>> {
    if key.len() < 10 {
        return None;
    }
    host.instances().into_iter().find(|i| {
        i.core
            .store
            .setting::<Value>("donations")
            .is_some_and(|c| c["kofi"]["hookKey"].as_str() == Some(key))
    })
}

async fn kofi(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    Form(form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let Some(inst) = find(&host, &key) else {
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

pub fn router(host: Arc<Host>) -> Router {
    Router::new()
        .route("/", get(|| async { "Streambot-Server: Webhooks" }))
        .route("/kofi/{key}", post(kofi))
        .with_state(host)
}

pub async fn start(host: Arc<Host>) -> anyhow::Result<()> {
    let port = host.config.webhook_port;
    if port == 0 {
        return Ok(());
    }
    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("Webhooks (Ko-fi) auf http://{addr}/");
    let app = router(host);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("Webhook-Server beendet: {e}");
        }
    });
    Ok(())
}
