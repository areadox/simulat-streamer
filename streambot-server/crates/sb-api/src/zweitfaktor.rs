//! Zweiter Faktor in der Weboberfläche: Abfrage nach dem Passwort und Ein- und Ausschalten.

use crate::http::{ApiError, ApiResult};
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use sb_host::zweitfaktor::{GEMERKT_TAGE, neues_geheimnis};
use sb_host::{Host, Instance};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub const ANMELDEN: &str = "/api/zweitfaktor/anmelden";

/// Cookie je Benutzer, damit sich mehrere im selben Browser nicht gegenseitig abmelden.
fn cookie_name(inst: &Instance) -> String {
    format!("zweitfaktor-{}", inst.name())
}

/// Darf diese Anfrage nach richtigem Passwort ohne Code durch?
pub fn bekannt(inst: &Instance, kopf: &HeaderMap) -> bool {
    if !inst.zweitfaktor_an() {
        return true;
    }
    let name = cookie_name(inst);
    kopf.get_all(header::COOKIE)
        .iter()
        .filter_map(|c| c.to_str().ok())
        .flat_map(|c| c.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .any(|(k, v)| k == name && inst.browser_bekannt(v))
}

/// Was ein App-Passwort darf: das, was das Stream-Deck-Plugin braucht.
pub fn fuer_apps(methode: &Method, pfad: &str) -> bool {
    pfad.starts_with("/api/ops/")
        || pfad == "/api/actions" && methode == Method::GET
        || pfad.starts_with("/api/actions/") && pfad.ends_with("/run")
        || matches!(pfad, "/api/me" | "/api/status") && methode == Method::GET
}

#[derive(Deserialize)]
pub struct Eingabe {
    #[serde(default)]
    code: String,
    #[serde(default)]
    geheim: String,
}

fn falscher_code(host: &Host, ip: std::net::IpAddr, inst: &Instance, code: &str) -> ApiError {
    tracing::warn!("Falscher Einmalcode für „{}“ von {ip}", inst.name());
    host.code_sperre
        .falsch(ip, &format!("{}:{code}", inst.name()));
    ApiError(StatusCode::FORBIDDEN, "Der Code stimmt nicht".into())
}

fn gesperrt(host: &Host, ip: std::net::IpAddr) -> ApiResult<()> {
    match host.code_sperre.gesperrt(ip) {
        Some(rest) => Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            format!(
                "Zu viele falsche Codes. Bitte in {} Minuten noch einmal versuchen.",
                rest.as_secs().div_ceil(60)
            ),
        )),
        None => Ok(()),
    }
}

/// Code nach dem Passwort. Setzt das Cookie, mit dem dieser Browser bekannt ist.
pub async fn anmelden(
    Extension(inst): Extension<Arc<Instance>>,
    Extension(crate::http::Besucher(ip)): Extension<crate::http::Besucher>,
    State(host): State<Arc<Host>>,
    Json(b): Json<Eingabe>,
) -> ApiResult<Response> {
    gesperrt(&host, ip)?;
    if !inst.zweitfaktor_code(&b.code) {
        return Err(falscher_code(&host, ip, &inst, &b.code));
    }
    host.code_sperre.richtig(ip);
    Ok((
        [(header::SET_COOKIE, cookie(&host, &inst))],
        StatusCode::NO_CONTENT,
    )
        .into_response())
}

fn cookie(host: &Host, inst: &Instance) -> String {
    format!(
        "{}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
        cookie_name(inst),
        inst.browser_merken().unwrap_or_default(),
        GEMERKT_TAGE * 86400,
        if host.config.internet { "; Secure" } else { "" }
    )
}

/// Neues Geheimnis zum Einrichten, als Text und QR-Code. Gespeichert wird es erst mit dem ersten Code.
pub async fn neu(Extension(inst): Extension<Arc<Instance>>) -> ApiResult<Json<Value>> {
    let geheim = neues_geheimnis();
    let adresse = format!(
        "otpauth://totp/Simulat-Streamer:{}?secret={geheim}&issuer=Simulat-Streamer",
        inst.name()
    );
    let bild = qrcode::QrCode::new(&adresse)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(220, 220)
        .build();
    Ok(Json(json!({ "geheim": geheim, "bild": bild })))
}

pub async fn einschalten(
    Extension(inst): Extension<Arc<Instance>>,
    State(host): State<Arc<Host>>,
    Json(b): Json<Eingabe>,
) -> ApiResult<Response> {
    if !inst.user.read().has_password() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Bitte zuerst ein Login-Passwort setzen".into(),
        ));
    }
    if inst.zweitfaktor_an() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Der zweite Faktor ist schon eingeschaltet".into(),
        ));
    }
    let app = inst.zweitfaktor_einschalten(&b.geheim, &b.code)?;
    tracing::info!("Zweiter Faktor für „{}“ eingeschaltet", inst.name());
    Ok((
        [(header::SET_COOKIE, cookie(&host, &inst))],
        Json(json!({ "appPasswort": app })),
    )
        .into_response())
}

pub async fn ausschalten(
    Extension(inst): Extension<Arc<Instance>>,
    Extension(crate::http::Besucher(ip)): Extension<crate::http::Besucher>,
    State(host): State<Arc<Host>>,
    Json(b): Json<Eingabe>,
) -> ApiResult<StatusCode> {
    gesperrt(&host, ip)?;
    if !inst.zweitfaktor_code(&b.code) {
        return Err(falscher_code(&host, ip, &inst, &b.code));
    }
    inst.zweitfaktor_ausschalten()?;
    tracing::info!("Zweiter Faktor für „{}“ ausgeschaltet", inst.name());
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_passwort_darf_wenig() {
        let (g, p) = (Method::GET, Method::POST);
        for (m, pfad) in [
            (&p, "/api/ops/twitch.sendMessage"),
            (&g, "/api/actions"),
            (&p, "/api/actions/abc/run"),
            (&g, "/api/me"),
        ] {
            assert!(fuer_apps(m, pfad), "{pfad}");
        }
        for (m, pfad) in [
            (&g, "/"),
            (&Method::PUT, "/api/me"),
            (&p, "/api/actions"),
            (&p, "/api/users"),
            (&g, "/api/export"),
            (&p, "/api/zweitfaktor/neu"),
        ] {
            assert!(!fuer_apps(m, pfad), "{pfad}");
        }
    }
}
