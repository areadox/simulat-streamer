//! Alle Chatbefehle, die gerade etwas auslösen: für das Twitch-Panel (Tab Befehle) und als öffentliche
//! Seite `/befehle/<schlüssel>` auf dem Webhook-Port.
//!
//! Die Seite ist ausgeschaltet, bis der Streamer sie einschaltet. Sie zeigt nur, was für das Panel
//! angehakt ist, und nichts anderes: keine Konten, keine Adressen, keine Einstellungen.

use crate::http::{ApiResult, will_englisch};
use crate::webhook::find;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::{Extension, Json};
use sb_core::CoreRef;
use sb_core::model::Permission;
use sb_host::{Host, Instance};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// Auswahl aus der Weboberfläche: `{an: {id: bool}, text: {id: "…"}, …}`
const AUSWAHL: &str = "__befehlePanel";
const EINSTELLUNG: &str = "befehlsseite";
/// So lange liefert die öffentliche Seite denselben Stand, damit viele Aufrufe nichts kosten
const HALTBAR: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize)]
pub struct Eintrag {
    id: String,
    namen: Vec<String>,
    text: String,
    recht: Permission,
    quelle: String,
    /// Text kommt vom Server und nicht vom Streamer, lässt sich also übersetzen
    #[serde(skip)]
    vorgabe: bool,
    /// antwortet nur, solange kein Stream läuft
    offline: bool,
}

impl Eintrag {
    /// Platz und Name des Bereichs, in dem Zuschauer den Befehl suchen würden. Jedes Spiele-Modul der
    /// Offline-Tools bekommt seinen eigenen.
    fn bereich(&self) -> (u8, &str) {
        match self.quelle.as_str() {
            "Eigene Befehle" | "Werbung" | "Chat-Schutz" | "Musik" | "Spenden" => (0, "Allgemein"),
            "Punkte" | "Zitate" => (1, "Punkte und Zitate"),
            "Soundboard" | "Alerts" => (2, "Sounds und Alerts"),
            "Maskottchen" => (3, "Brummbyte"),
            "Subathon" => (4, "Subathon"),
            INFOBOT => (5, "Infos"),
            modul => (6, modul),
        }
    }

    /// Für die Weboberfläche: mit Bereich, und der Text sagt selbst, wann der Befehl gilt
    fn als_json(&self, en: bool) -> Value {
        let t = |s: &str| sprache(s, en);
        let mut v = json!(self);
        v["bereich"] = json!(t(self.bereich().1));
        v["quelle"] = json!(t(&self.quelle));
        if self.offline {
            v["text"] = json!(t(&if self.text.is_empty() {
                NUR_OFFLINE.to_string()
            } else {
                format!("{} (nur wenn kein Stream läuft)", self.text)
            }));
        } else if self.vorgabe {
            v["text"] = json!(t(&self.text));
        }
        v
    }
}

const INFOBOT: &str = "Info-Bot";
const NUR_OFFLINE: &str = "Nur wenn kein Stream läuft";

fn sprache(s: &str, en: bool) -> String {
    if en {
        sb_sprache::uebersetzen(s)
    } else {
        s.to_string()
    }
}

fn einzeln(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

/// `airhorn` und `!airhorn` meinen dasselbe
fn mit_ausrufe(s: &str) -> Vec<String> {
    let s = s.trim().trim_start_matches('!').trim();
    if s.is_empty() {
        vec![]
    } else {
        vec![format!("!{s}")]
    }
}

/// Einstellungen eines Overlays; `Null`, wenn es fehlt oder die Datei kaputt ist
async fn overlay_json(core: &CoreRef, pfad: &str) -> Value {
    match core.read_text(pfad).await {
        Ok(Some(t)) => serde_json::from_str(&t).unwrap_or_else(|e| {
            tracing::warn!("Befehlsliste: {pfad} ist kein gültiges JSON: {e}");
            Value::Null
        }),
        _ => Value::Null,
    }
}

/// `befehle: { "!winken": "winken", … }` aus maskottchen-overlay/reaktionen.js, in der Reihenfolge der Datei
fn maskottchen_befehle(js: &str) -> Vec<(String, String)> {
    let Some(block) = js
        .split_once("befehle:")
        .and_then(|(_, r)| r.split_once('{'))
        .and_then(|(_, r)| r.split_once('}'))
    else {
        return vec![];
    };
    block
        .0
        .split(',')
        .filter_map(|p| p.split_once(':'))
        .map(|(b, a)| {
            let glatt = |s: &str| s.trim().trim_matches(['"', '\'']).to_string();
            (glatt(b), glatt(a))
        })
        .filter(|(b, a)| !b.is_empty() && !a.is_empty())
        .collect()
}

pub async fn sammeln(core: &CoreRef) -> anyhow::Result<Vec<Eintrag>> {
    let mut l: Vec<Eintrag> = Vec::new();
    let mut dazu = |id: String, namen: Vec<String>, text: &str, vorgabe, recht, quelle: &str| {
        if !namen.is_empty() {
            l.push(Eintrag {
                id,
                namen,
                text: text.into(),
                recht,
                quelle: quelle.into(),
                vorgabe,
                offline: false,
            });
        }
    };
    use Permission::{Broadcaster, Everyone, Moderator, Subscriber, Vip};

    for c in core.store.commands().iter() {
        if !c.enabled || !c.on_platform("twitch") {
            continue;
        }
        let namen: Vec<String> = c.commands.iter().flat_map(|x| einzeln(x)).collect();
        let glatt = |s: &str| s.trim().trim_start_matches('!').to_lowercase();
        let text = if namen.iter().any(|n| glatt(n) == glatt(&c.name)) {
            ""
        } else {
            &c.name
        };
        dazu(
            format!("befehl:{}", c.id),
            namen,
            text,
            false,
            c.permission,
            "Eigene Befehle",
        );
    }

    let com = core.call_op("community.config", Value::Null).await?;
    let (p, q) = (&com["points"], &com["quotes"]);
    let wort = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
    if p["enabled"] == true {
        let text = format!("Zeigt deinen Stand: {}", wort(&p["name"]));
        let namen = |v| einzeln(&wort(v));
        dazu(
            "punkte".into(),
            namen(&p["commandPoints"]),
            &text,
            true,
            Everyone,
            "Punkte",
        );
        dazu(
            "top".into(),
            namen(&p["commandTop"]),
            "Zeigt die Bestenliste",
            true,
            Everyone,
            "Punkte",
        );
    }
    let z = wort(&q["command"]);
    if q["enabled"] == true && !z.is_empty() {
        let recht = match q["editRole"].as_i64() {
            Some(1) => Everyone,
            Some(2) => Vip,
            Some(4) => Broadcaster,
            _ => Moderator,
        };
        for (id, namen, text, recht) in [
            (
                "zitat",
                z.clone(),
                "Zufälliges Zitat, auch mit Nummer oder Suchwort",
                Everyone,
            ),
            (
                "zitat-neu",
                format!("{z} add"),
                "Zitat speichern: Text - Person",
                recht,
            ),
            (
                "zitat-weg",
                format!("{z} del"),
                "Zitat mit dieser Nummer löschen",
                recht,
            ),
        ] {
            dazu(id.into(), vec![namen], text, true, recht, "Zitate");
        }
    }

    let schutz = core.call_op("schutz.liste", Value::Null).await?["einst"].take();
    if schutz["an"] == true && schutz["filter"]["links"]["an"] == true {
        dazu(
            "schutz:erlauben".into(),
            einzeln(&wort(&schutz["erlauben"])),
            "Zuschauer darf kurz Links schreiben, mit Namen dahinter",
            true,
            Moderator,
            "Chat-Schutz",
        );
    }

    let musik = core.call_op("musik.einstellungen", Value::Null).await?;
    let recht = Permission::deserialize(&musik["wunschRecht"]).unwrap_or_default();
    for (an, befehl, text, recht) in [
        (
            "wunsch",
            "wunschBefehl",
            "Wünscht ein Lied, mit Titel und Interpret dahinter",
            recht,
        ),
        (
            "titel",
            "titelBefehl",
            "Zeigt, welches Lied gerade läuft",
            Everyone,
        ),
    ] {
        if musik[an] == true {
            dazu(
                format!("musik:{an}"),
                einzeln(&wort(&musik[befehl])),
                text,
                true,
                recht,
                "Musik",
            );
        }
    }

    let paypal = &core.call_op("donations.status", Value::Null).await?["paypal"];
    if paypal["enabled"] == true && paypal["hasToken"] == true && paypal["chat"] == true {
        dazu(
            "spende".into(),
            einzeln(&wort(&paypal["befehl"])),
            "Link zum Spenden über PayPal, mit Betrag und Nachricht dahinter",
            true,
            Everyone,
            "Spenden",
        );
    }

    let offline = core.call_op("offline.liste", Value::Null).await?;
    let leer = vec![];
    let liste = |v: &Value| v.as_array().cloned().unwrap_or_default();
    if offline["infobot"]["an"] == true {
        for e in liste(&offline["infobot"]["eintraege"])
            .iter()
            .filter(|e| e["an"] == true)
        {
            let frage = wort(&e["frage"]);
            let namen = einzeln(&frage)
                .into_iter()
                .filter(|f| f.starts_with('!'))
                .collect();
            dazu(format!("info:{frage}"), namen, "", true, Everyone, INFOBOT);
        }
    }
    for m in liste(&offline["module"])
        .iter()
        .filter(|m| m["einst"]["an"] == true)
    {
        let aus = m["einst"]["aus"].as_array().unwrap_or(&leer);
        for b in liste(&m["befehle"])
            .iter()
            .filter(|b| !aus.contains(&b["id"]))
        {
            let id = wort(&b["id"]);
            dazu(
                format!("{}:{id}", wort(&m["id"])),
                einzeln(&wort(&m["einst"]["befehle"][&id])),
                &wort(&b["description"]),
                true,
                Everyone,
                &wort(&m["name"]),
            );
        }
    }

    for e in liste(&overlay_json(core, "soundboard-overlay/soundboard.json").await["eintraege"]) {
        let da = |k: &str| e[k].as_str().is_some_and(|s| !s.is_empty());
        if e["an"] != false && (da("sound") || da("bild")) {
            let recht = match e["recht"].as_str() {
                Some("abo") => Subscriber,
                Some("vip") => Vip,
                Some("mod") => Moderator,
                _ => Everyone,
            };
            let namen = mit_ausrufe(&wort(&e["befehl"]));
            dazu(
                format!("sound:{}", wort(&e["id"])),
                namen,
                &wort(&e["name"]),
                false,
                recht,
                "Soundboard",
            );
        }
    }
    let alerts = overlay_json(core, "alert-overlay/alerts.json").await;
    for (k, a) in alerts["alerts"].as_object().unwrap_or(&Map::new()) {
        if k.starts_with("eigen_") && a["aktiv"] != false && a["ausloeser"]["art"] == "befehl" {
            let namen = mit_ausrufe(&wort(&a["ausloeser"]["wert"]));
            dazu(
                format!("alert:{k}"),
                namen,
                &wort(&a["name"]),
                false,
                Everyone,
                "Alerts",
            );
        }
    }
    let werbung = overlay_json(core, "werbe-overlay/werbung.json").await;
    for (i, w) in liste(&werbung["werbungen"]).iter().enumerate() {
        if w["aktiv"] != false {
            let id = Some(wort(&w["id"]))
                .filter(|x| !x.is_empty())
                .unwrap_or(i.to_string());
            dazu(
                format!("werbung:{id}"),
                einzeln(&wort(&w["befehl"])),
                &wort(&w["gross"]),
                false,
                Everyone,
                "Werbung",
            );
        }
    }
    let mk = overlay_json(core, "maskottchen-overlay/einstellungen.json").await;
    let js = core
        .read_text("maskottchen-overlay/reaktionen.js")
        .await
        .ok()
        .flatten();
    if let Some(js) = js.filter(|_| mk["an"] != false) {
        let alle = maskottchen_befehle(&js);
        let mut arten: Vec<&str> = Vec::new();
        for (_, a) in &alle {
            if !arten.contains(&a.as_str()) && !liste(&mk["aus"]).contains(&json!(a)) {
                arten.push(a);
            }
        }
        for art in arten {
            let text = match art {
                "winken" => "Brummbyte winkt dir zu",
                "tanzen" => "Brummbyte tanzt",
                "umarmen" => "Brummbyte umarmt dich",
                "brumm" => "Brummbyte brummt",
                _ => "",
            };
            let namen = alle
                .iter()
                .filter(|(_, a)| a == art)
                .map(|(b, _)| b.clone())
                .collect();
            dazu(
                format!("maskottchen:{art}"),
                namen,
                text,
                true,
                Everyone,
                "Maskottchen",
            );
        }
    }
    if core
        .file_path("subathon-overlay/subathon.html")
        .is_ok_and(|p| p.exists())
    {
        dazu(
            "subathon".into(),
            vec!["!sa".into(), "!subathon".into()],
            "Subathon steuern: start, pause, add 10m, minus 5m …",
            true,
            Moderator,
            "Subathon",
        );
    }
    for e in &mut l {
        e.offline = e.bereich().0 >= 5;
    }
    // innerhalb eines Bereichs zuerst, was alle dürfen; sonst bleibt die Reihenfolge
    l.sort_by_key(|e| (e.bereich().0, e.recht));
    Ok(l)
}

/// `GET /api/befehlsliste`
pub async fn liste(
    Extension(core): Extension<CoreRef>,
    kopf: HeaderMap,
) -> ApiResult<Json<Vec<Value>>> {
    let en = will_englisch(&kopf);
    let l = sammeln(&core).await?;
    Ok(Json(l.iter().map(|e| e.als_json(en)).collect()))
}

// ---------- Öffentliche Seite ----------
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Einst {
    an: bool,
    schluessel: String,
}

fn einst(inst: &Instance) -> Einst {
    inst.core.store.setting(EINSTELLUNG).unwrap_or_default()
}

fn als_json(e: &Einst) -> Value {
    json!({ "an": e.an, "pfad": (!e.schluessel.is_empty()).then(|| format!("/befehle/{}", e.schluessel)) })
}

/// `GET /api/befehlsseite`
pub async fn stand(Extension(inst): Extension<Arc<Instance>>) -> Json<Value> {
    Json(als_json(&einst(&inst)))
}

#[derive(Deserialize)]
pub struct Schalter {
    an: bool,
}

/// `PUT /api/befehlsseite {an}`. Die Adresse bleibt nach dem Ausschalten dieselbe, damit der Link im
/// Panel nach dem Wiedereinschalten noch stimmt.
pub async fn schalten(
    Extension(inst): Extension<Arc<Instance>>,
    Json(b): Json<Schalter>,
) -> ApiResult<Json<Value>> {
    let mut e = einst(&inst);
    e.an = b.an;
    if e.schluessel.is_empty() {
        e.schluessel = uuid::Uuid::new_v4().simple().to_string()[..16].to_string();
    }
    inst.core.store.set_setting(EINSTELLUNG, &e)?;
    tracing::info!(
        "Öffentliche Befehlsseite von {} {}",
        inst.name(),
        if e.an {
            "eingeschaltet"
        } else {
            "ausgeschaltet"
        }
    );
    Ok(Json(als_json(&e)))
}

/// `GET /api/befehlsseite/vorschau`: so sieht die Seite aus, auch wenn sie noch aus ist
pub async fn vorschau(
    Extension(inst): Extension<Arc<Instance>>,
    kopf: HeaderMap,
) -> ApiResult<Response> {
    Ok(antwort(seite(&inst, will_englisch(&kopf)).await?))
}

type Zwischenstand = HashMap<(String, bool), (Instant, String)>;
static FERTIG: LazyLock<parking_lot::Mutex<Zwischenstand>> = LazyLock::new(Default::default);

/// `GET /befehle/<schlüssel>` auf dem Webhook-Port, ohne Anmeldung
pub async fn oeffentlich(
    State(host): State<Arc<Host>>,
    Path(key): Path<String>,
    kopf: HeaderMap,
) -> Response {
    // Ausgeschaltet und unbekannt sehen von außen gleich aus
    let weg = || (StatusCode::NOT_FOUND, "404").into_response();
    let Some(inst) = find(&host, EINSTELLUNG, "/schluessel", &key).filter(|i| einst(i).an) else {
        return weg();
    };
    let en = will_englisch(&kopf);
    let fach = (key, en);
    let da = FERTIG
        .lock()
        .get(&fach)
        .filter(|(t, _)| t.elapsed() < HALTBAR)
        .map(|(_, h)| h.clone());
    if let Some(h) = da {
        return antwort(h);
    }
    match seite(&inst, en).await {
        Ok(h) => {
            FERTIG.lock().insert(fach, (Instant::now(), h.clone()));
            antwort(h)
        }
        Err(e) => {
            // keine Einzelheiten nach außen
            tracing::warn!("Befehlsseite für {}: {e:#}", inst.name());
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn antwort(html: String) -> Response {
    (
        [
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::VARY, "Accept-Language, Cookie"),
        ],
        Html(html),
    )
        .into_response()
}

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Eigene Beschreibung: Links `[Text](https://…)` bleiben Links, andere Markdown-Zeichen fallen weg.
fn beschreibung(s: &str) -> String {
    let glatt = |t: &str| esc(&t.replace("**", "").replace("~~", "").replace('`', ""));
    let mut aus = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        let teil = rest[i + 1..]
            .split_once("](")
            .filter(|(t, _)| !t.contains(['[', ']']))
            .and_then(|(t, r)| r.split_once(')').map(|(u, r)| (t, u, r)));
        aus += &glatt(&rest[..i]);
        rest = match teil {
            Some((t, u, r)) if u.starts_with("https://") || u.starts_with("http://") => {
                aus += &format!(
                    "<a href=\"{}\" rel=\"noopener nofollow\">{}</a>",
                    esc(u),
                    glatt(t)
                );
                r
            }
            Some((t, _, r)) => {
                aus += &glatt(t);
                r
            }
            None => {
                aus.push('[');
                &rest[i + 1..]
            }
        };
    }
    aus + &glatt(rest)
}

async fn seite(inst: &Instance, en: bool) -> anyhow::Result<String> {
    let liste = sammeln(&inst.core).await?;
    let auswahl = inst
        .core
        .store
        .globals(true)
        .remove(AUSWAHL)
        .unwrap_or_default();
    let kanal = inst.core.status()["twitch"]["broadcaster"]["name"]
        .as_str()
        .map(String::from);
    Ok(html(liste, &auswahl, kanal.as_deref(), en))
}

fn html(liste: Vec<Eintrag>, auswahl: &Value, kanal: Option<&str>, en: bool) -> String {
    let t = |s: &str| esc(&sprache(s, en));
    let titel = match kanal {
        Some(k) => format!("{} · {}", t("Chatbefehle"), esc(k)),
        None => t("Chatbefehle"),
    };
    // ohne eigene Wahl wie in der Weboberfläche: alles für Zuschauer, nichts für Mods
    let sichtbar: Vec<&Eintrag> = liste
        .iter()
        .filter(|b| {
            auswahl["an"][&b.id]
                .as_bool()
                .unwrap_or(b.recht < Permission::Moderator)
        })
        .collect();
    let bereiche: Vec<&[&Eintrag]> = sichtbar
        .chunk_by(|a, b| a.bereich() == b.bereich())
        .collect();
    let (mut inhalt, mut sprung) = (String::new(), String::new());
    for (i, l) in bereiche.iter().enumerate() {
        let name = t(l[0].bereich().1);
        sprung += &format!("<a href=\"#b{i}\">{name}</a>");
        let hinweis = if l[0].offline {
            format!("<p>{}</p>", t(NUR_OFFLINE))
        } else {
            String::new()
        };
        let zeilen: String = l.iter().map(|b| zeile(b, auswahl, en)).collect();
        inhalt +=
            &format!("<section id=\"b{i}\"><h2>{name}</h2>{hinweis}<ul>{zeilen}</ul></section>");
    }
    if inhalt.is_empty() {
        inhalt = format!("<p>{}</p>", t("Gerade gibt es keine Chatbefehle."));
    } else if bereiche.len() > 2 {
        inhalt = format!("<nav>{sprung}</nav>{inhalt}");
    }
    include_str!("befehlsseite.html")
        .replace("{sprache}", if en { "en" } else { "de" })
        .replace("{titel}", &titel)
        .replace("{inhalt}", &inhalt)
}

fn zeile(b: &Eintrag, auswahl: &Value, en: bool) -> String {
    let text = match auswahl["text"][&b.id].as_str() {
        Some(x) => beschreibung(x),
        None if b.vorgabe => esc(&sprache(&b.text, en)),
        None => esc(&b.text),
    };
    let wer = match b.recht {
        Permission::Everyone => "",
        Permission::Subscriber => "nur Abonnenten",
        Permission::Vip => "nur VIPs",
        Permission::Moderator => "nur Moderatoren",
        Permission::Broadcaster => "nur für den Kanal",
    };
    let wer = if wer.is_empty() {
        String::new()
    } else {
        format!(" <small>{}</small>", esc(&sprache(wer, en)))
    };
    let namen: String = b
        .namen
        .iter()
        .map(|n| format!("<code>{}</code> ", esc(n)))
        .collect();
    format!("<li><b>{namen}</b><span>{text}{wer}</span></li>")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: &str, name: &str, text: &str, recht: Permission) -> Eintrag {
        Eintrag {
            id: id.into(),
            namen: vec![name.into()],
            text: text.into(),
            recht,
            quelle: "Punkte".into(),
            vorgabe: true,
            offline: false,
        }
    }

    #[test]
    fn seite_zeigt_nur_angehaktes() {
        let l = vec![
            e("a", "!alle", "Zeigt die Bestenliste", Permission::Everyone),
            e("b", "!weg", "", Permission::Everyone),
            e("c", "!mod", "", Permission::Moderator),
            e("d", "!modan", "<script>x</script>", Permission::Moderator),
        ];
        let w = json!({ "an": { "b": false, "d": true }, "text": {} });
        let h = html(l.clone(), &w, Some("A<b>"), false);
        assert!(h.contains("!alle") && h.contains("!modan") && h.contains("A&lt;b&gt;"));
        assert!(!h.contains("!weg") && !h.contains("!mod<") && !h.contains("<script"));
        assert!(html(l, &w, None, true).contains("Shows the leaderboard"));
    }

    #[test]
    fn seite_trennt_nach_bereichen() {
        let mut l = vec![
            e("a", "!top", "", Permission::Everyone),
            e("b", "!horn", "", Permission::Subscriber),
            e("c", "!preis", "Preis", Permission::Everyone),
        ];
        l[1].quelle = "Soundboard".into();
        l[2].quelle = "EVE Online".into();
        l[2].offline = true;
        let h = html(l.clone(), &Value::Null, None, false);
        assert_eq!(h.matches("<section").count(), 3);
        assert!(h.contains("<a href=\"#b2\">EVE Online</a>") && h.contains("nur Abonnenten"));
        assert_eq!(h.matches(NUR_OFFLINE).count(), 1);
        let v = l[2].als_json(false);
        assert_eq!(v["text"], "Preis (nur wenn kein Stream läuft)");
        assert_eq!(v["bereich"], "EVE Online");
    }

    #[test]
    fn beschreibung_ohne_fremdes_html() {
        assert_eq!(
            beschreibung("**Hier** [Info](https://x.de/?a=1&b=\"2) <b>"),
            "Hier <a href=\"https://x.de/?a=1&amp;b=&quot;2\" rel=\"noopener nofollow\">Info</a> &lt;b&gt;"
        );
        assert_eq!(beschreibung("[x](javascript:alert(1))"), "x)");
        assert_eq!(
            beschreibung("[offen [x](https://a.b)"),
            "[offen <a href=\"https://a.b\" rel=\"noopener nofollow\">x</a>"
        );
    }

    #[test]
    fn maskottchen_aus_dem_repo() {
        let js = include_str!("../../../../maskottchen-overlay/reaktionen.js");
        let l = maskottchen_befehle(js);
        assert!(l.contains(&("!hug".into(), "umarmen".into())) && l.len() == 5);
    }
}
