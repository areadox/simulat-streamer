//! Spendenseite `/spende/<schlüssel>` auf dem Webhook-Port: Name, Betrag und Nachricht eingeben,
//! dann geht es weiter zu PayPal. Ausgeschaltet, bis der Streamer sie einschaltet.
//!
//! Bezahlt wird nur bei PayPal, hier werden keine Zahlungsdaten eingegeben.

use crate::http::will_englisch;
use crate::webhook::find;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use sb_host::{Host, Instance};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Eingabe {
    name: String,
    betrag: String,
    text: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Zurueck {
    /// Kennung der Bestellung, hängt PayPal an
    token: String,
}

/// Benutzer und PayPal-Stand, wenn die Seite eingeschaltet ist
async fn offen(host: &Host, key: &str) -> Option<(Arc<Instance>, Value)> {
    let inst = find(host, "paypal", "/schluessel", key)?;
    let s = inst
        .core
        .call_op("donations.status", Value::Null)
        .await
        .ok()?["paypal"]
        .take();
    (s["seite"] == true && s["enabled"] == true && s["hasToken"] == true).then_some((inst, s))
}

/// Ausgeschaltet und unbekannt sehen von außen gleich aus
fn weg() -> Response {
    (StatusCode::NOT_FOUND, "404").into_response()
}

pub async fn zeigen(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    kopf: HeaderMap,
) -> Response {
    match offen(&host, &key).await {
        Some((inst, s)) => formular(&inst, &s, &key, &Eingabe::default(), "", &kopf),
        None => weg(),
    }
}

pub async fn spenden(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    kopf: HeaderMap,
    Form(e): Form<Eingabe>,
) -> Response {
    let Some((inst, s)) = offen(&host, &key).await else {
        return weg();
    };
    let daten = json!({ "name": e.name, "betrag": e.betrag, "text": e.text });
    match inst.core.call_op("donations.paypalSeite", daten).await {
        Ok(v) => (
            StatusCode::SEE_OTHER,
            [(
                header::LOCATION,
                v["url"].as_str().unwrap_or_default().to_string(),
            )],
        )
            .into_response(),
        Err(f) => formular(&inst, &s, &key, &e, &f.to_string(), &kopf),
    }
}

pub async fn danke(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    Query(z): Query<Zurueck>,
    kopf: HeaderMap,
) -> Response {
    let Some((inst, _)) = offen(&host, &key).await else {
        return weg();
    };
    // gleich nachsehen, damit der Alert nicht auf die nächste Runde warten muss
    if let Err(e) = inst
        .core
        .call_op("donations.paypalZurueck", json!({ "id": z.token }))
        .await
    {
        tracing::warn!("PayPal: {e:#}");
    }
    let t = texte(&kopf);
    let inhalt = format!(
        "<p class=\"danke\">{}</p><p>{}</p>",
        t("Danke für deine Spende!"),
        t("Sobald PayPal sie bestätigt, erscheint sie im Stream. Du kannst diese Seite schließen.")
    );
    seite(&inst, &inhalt, &kopf)
}

fn texte(kopf: &HeaderMap) -> impl Fn(&str) -> String {
    let en = will_englisch(kopf);
    move |s| {
        esc(&if en {
            sb_sprache::uebersetzen(s)
        } else {
            s.to_string()
        })
    }
}

fn esc(s: &str) -> String {
    crate::befehlsliste::esc(s)
}

fn formular(
    inst: &Instance,
    s: &Value,
    key: &str,
    e: &Eingabe,
    fehler: &str,
    kopf: &HeaderMap,
) -> Response {
    let t = texte(kopf);
    let fehler = if fehler.is_empty() {
        String::new()
    } else {
        format!("<p class=\"fehler\" role=\"alert\">{}</p>", t(fehler))
    };
    let test = if s["sandbox"] == true {
        format!(
            "<p class=\"fehler\">{}</p>",
            t("Testmodus: Hier wird kein echtes Geld bezahlt.")
        )
    } else {
        String::new()
    };
    let inhalt = format!(
        r#"{test}{fehler}<form method="post" action="/spende/{key}">
<label>{betrag} ({waehrung})<input name="betrag" inputmode="decimal" required maxlength="10" placeholder="5" value="{v_betrag}"></label>
<label>{name}<input name="name" maxlength="50" autocomplete="nickname" value="{v_name}"></label>
<label>{text}<textarea name="text" rows="3" maxlength="250">{v_text}</textarea></label>
<p>{hinweis}</p>
<button>{weiter}</button></form>"#,
        key = esc(key),
        betrag = t("Betrag"),
        waehrung = esc(s["waehrung"].as_str().unwrap_or_default()),
        name = t("Dein Name im Stream (leer = anonym)"),
        text = t("Nachricht (freiwillig)"),
        hinweis =
            t("Name, Betrag und Nachricht können im Stream erscheinen. Bezahlt wird bei PayPal."),
        weiter = t("Weiter zu PayPal"),
        v_betrag = esc(&e.betrag),
        v_name = esc(&e.name),
        v_text = esc(&e.text),
    );
    seite(inst, &inhalt, kopf)
}

fn seite(inst: &Instance, inhalt: &str, kopf: &HeaderMap) -> Response {
    let t = texte(kopf);
    let status = inst.core.status();
    let kanal = status
        .get("twitch")
        .and_then(|t| t["broadcaster"]["name"].as_str())
        .unwrap_or_default();
    let titel = if kanal.is_empty() {
        t("Spenden")
    } else {
        format!("{} · {}", t("Spenden"), esc(kanal))
    };
    // Eingaben zuletzt einsetzen, damit darin keine Platzhalter ersetzt werden
    let html = include_str!("spendenseite.html")
        .replace("{sprache}", if will_englisch(kopf) { "en" } else { "de" })
        .replace("{titel}", &titel)
        .replace("{inhalt}", inhalt);
    (
        [
            (
                header::CONTENT_SECURITY_POLICY,
                // form-action gilt auch für die Weiterleitung nach dem Absenden
                "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'self' https://www.paypal.com https://www.sandbox.paypal.com; frame-ancestors 'none'",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Html(html),
    )
        .into_response()
}
