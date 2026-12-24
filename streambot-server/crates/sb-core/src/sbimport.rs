//! Import von Streamer.bot-Exporten (Import-Text `U0JBRR…`, Export-JSON oder `actions.json`).
//!
//! Streamer.bot speichert Trigger und Sub-Actions mit Zahlen-Codes. Was sich übersetzen lässt,
//! wird zu unseren Triggern und Schritten; der Rest landet als ausgeschalteter Kommentar-Schritt
//! in der Action und steht im Bericht, damit nichts stillschweigend verloren geht.

use crate::model::{
    Action, Command, CommandMode, CompareOp, Permission, SubAction, SubActionEntry, Timer, Trigger,
};
use crate::sb_codes::{self, SUB_ACTIONS, TRIGGERS};
use anyhow::{Result, anyhow, bail};
use base64::Engine;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::Read;
use uuid::Uuid;

/// Größte entpackte Datenmenge (Schutz vor „Zip-Bomben“).
const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Ergebnis der Übersetzung eines C#-Skripts nach JavaScript.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CsTranslation {
    pub code: String,
    pub warnings: Vec<String>,
    /// fehlerfrei übersetzt und von JavaScript akzeptiert → Schritt einschalten
    pub ok: bool,
}

/// Bericht zu einer Action.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ActionReport {
    pub name: String,
    pub group: String,
    pub triggers: usize,
    pub steps: usize,
    pub converted: usize,
    pub csharp: usize,
    /// davon automatisch und fehlerfrei nach JavaScript übersetzt
    pub csharp_ok: usize,
    pub warnings: Vec<String>,
    /// Gibt es schon eine Action mit dieser ID oder diesem Namen?
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub meta: Value,
    pub actions: Vec<Action>,
    pub commands: Vec<Command>,
    pub timers: Vec<Timer>,
    pub report: Vec<ActionReport>,
    pub notes: Vec<String>,
}

/// Import-Text, Export-JSON oder `actions.json` lesen.
pub fn decode(text: &str) -> Result<Value> {
    let t = text.trim().trim_start_matches('\u{feff}');
    if t.starts_with('{') {
        return Ok(serde_json::from_str(t)?);
    }
    let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    let raw = base64::engine::general_purpose::STANDARD
        .decode(compact.as_bytes())
        .map_err(|_| anyhow!("Das ist kein Streamer.bot-Import-Text (er beginnt mit „U0JBRR“)."))?;
    let gz = raw.strip_prefix(b"SBAE").ok_or_else(|| {
        anyhow!("Das ist kein Streamer.bot-Import-Text (er beginnt mit „U0JBRR“).")
    })?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(gz)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|e| anyhow!("Import-Text ist beschädigt ({e})"))?;
    if out.len() as u64 > MAX_BYTES {
        bail!("Import-Text ist zu groß");
    }
    let s = String::from_utf8_lossy(&out);
    Ok(serde_json::from_str(s.trim_start_matches('\u{feff}'))?)
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Null) | None => String::new(),
        Some(x) => x.to_string(),
    }
}
fn b(v: &Value, k: &str) -> bool {
    match v.get(k) {
        Some(Value::Bool(x)) => *x,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
        _ => false,
    }
}
fn n(v: &Value, k: &str) -> i64 {
    v.get(k)
        .and_then(|x| {
            x.as_f64()
                .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
        })
        .unwrap_or(0.0) as i64
}
fn code(v: &Value) -> u32 {
    v.get("type").and_then(|t| t.as_u64()).unwrap_or(0) as u32
}
fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k)
        .and_then(|x| x.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[])
}
fn uuid_of(v: &Value, k: &str) -> Option<Uuid> {
    Uuid::parse_str(&s(v, k)).ok().filter(|u| !u.is_nil())
}

/// Dateiname aus einem Windows-Pfad (`C:\Sounds\ding.mp3` → `ding.mp3`).
fn file_name(p: &str) -> String {
    p.rsplit(['\\', '/']).next().unwrap_or(p).to_string()
}

fn entry(action: SubAction) -> SubActionEntry {
    SubActionEntry {
        id: Uuid::new_v4(),
        enabled: true,
        action,
    }
}

/// Nutzer für VIP/Mod/Bann/Raid: SB speichert ihn je nach Version unter verschiedenen Namen.
/// Leer heißt in Streamer.bot „der auslösende Nutzer“.
fn nutzer(v: &Value) -> String {
    [
        "userLogin",
        "userName",
        "user",
        "login",
        "targetUser",
        "targetUserName",
        "channel",
    ]
    .iter()
    .map(|k| s(v, k))
    .find(|x| !x.trim().is_empty())
    .unwrap_or_else(|| "%userName%".into())
}

fn call(op: &str, params: Value) -> SubAction {
    SubAction::Call {
        op: op.into(),
        params,
        into: None,
    }
}

/// Zustand bei „Set … State“: 0 = an, 1 = aus, 2 = umschalten.
fn state_enabled(v: &Value, w: &mut Vec<String>, what: &str) -> bool {
    match n(v, "state") {
        0 => true,
        1 => false,
        _ => {
            w.push(format!(
                "{what}: „Umschalten“ gibt es hier nicht, wird als „einschalten“ übernommen"
            ));
            true
        }
    }
}

struct Ctx<'a> {
    queues: &'a HashMap<String, String>,
    commands: &'a HashMap<String, String>,
    timers: &'a HashMap<String, String>,
    actions: &'a HashMap<String, String>,
    translate: &'a dyn Fn(&str) -> Option<CsTranslation>,
}

struct Stats {
    steps: usize,
    converted: usize,
    csharp: usize,
    csharp_ok: usize,
}

fn sorted(list: &[Value]) -> Vec<&Value> {
    let mut v: Vec<&Value> = list.iter().collect();
    v.sort_by_key(|x| n(x, "index"));
    v
}

fn compare_op(op: i64) -> CompareOp {
    match op {
        0 | 7 => CompareOp::Equals,
        1 | 8 => CompareOp::NotEquals,
        2 => CompareOp::Contains,
        3 => CompareOp::Regex,
        4 => CompareOp::LessThan,
        5 => CompareOp::GreaterThan,
        6 => CompareOp::NotExists,
        _ => CompareOp::IsEmpty,
    }
}

fn check_text(t: &str, w: &mut Vec<String>) {
    if t.contains('$')
        && regex::Regex::new(r"\$[A-Za-z]+\(")
            .map(|r| r.is_match(t))
            .unwrap_or(false)
    {
        let m = format!(
            "Inline-Funktionen wie $…()$ gibt es hier nicht: {}",
            t.chars().take(60).collect::<String>()
        );
        if !w.contains(&m) {
            w.push(m);
        }
    }
}

fn convert_list(
    list: &[Value],
    cx: &Ctx,
    w: &mut Vec<String>,
    st: &mut Stats,
) -> Vec<SubActionEntry> {
    let mut out = Vec::new();
    for v in sorted(list) {
        out.extend(convert_one(v, cx, w, st));
    }
    out
}

/// Eine Sub-Action übersetzen (manche werden zu mehreren Schritten, Gruppen werden aufgelöst).
fn convert_one(v: &Value, cx: &Ctx, w: &mut Vec<String>, st: &mut Stats) -> Vec<SubActionEntry> {
    let c = code(v);
    let enabled = v.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true);
    let sb_name = sb_codes::name(SUB_ACTIONS, c).unwrap_or("unbekannt");
    // Gruppen zählen nicht als eigener Schritt
    if c == 99900 {
        let body = convert_list(arr(v, "subActions"), cx, w, st);
        let mut res = Vec::new();
        if b(v, "random") {
            res.push(SubActionEntry {
                id: Uuid::new_v4(),
                enabled,
                action: SubAction::Random { body },
            });
        } else {
            let name = s(v, "name");
            if !name.is_empty() {
                res.push(entry(SubAction::Comment {
                    text: format!("── {name} ──"),
                }));
            }
            res.extend(body.into_iter().map(|mut e| {
                e.enabled &= enabled;
                e
            }));
        }
        return res;
    }
    st.steps += 1;
    let mut ok = true;
    let mut more: Vec<SubActionEntry> = Vec::new();
    let action: SubAction = match c {
        // ---- Allgemein ----
        1009 => SubAction::Comment {
            text: s(v, "value"),
        },
        1020 => {
            check_text(&s(v, "message"), w);
            SubAction::Log {
                message: s(v, "message"),
            }
        }
        1002 => {
            if b(v, "random") && n(v, "maxValue") > n(v, "value") {
                more.push(entry(SubAction::RandomNumber {
                    min: n(v, "value"),
                    max: n(v, "maxValue"),
                    into: "sbDelay".into(),
                }));
                SubAction::Call {
                    op: "core.wait".into(),
                    params: json!({ "ms": "%sbDelay%" }),
                    into: None,
                }
            } else {
                SubAction::Delay {
                    ms: n(v, "value").max(0) as u64,
                }
            }
        }
        123 => {
            check_text(&s(v, "value"), w);
            SubAction::SetArgument {
                name: s(v, "variableName"),
                value: s(v, "value"),
            }
        }
        1003 => SubAction::RandomNumber {
            min: n(v, "min"),
            max: n(v, "max"),
            into: "randomNumber".into(),
        },
        121 => {
            if n(v, "source") != 0 {
                w.push(format!(
                    "Nutzer-Variable „{}“ wird als normale globale Variable gelesen",
                    s(v, "variableName")
                ));
            }
            let dest = s(v, "destinationVariable");
            SubAction::GetGlobal {
                name: s(v, "variableName"),
                into: (!dest.is_empty()).then_some(dest),
                persisted: b(v, "persisted"),
                default: Some(s(v, "defaultValue")).filter(|d| !d.is_empty()),
            }
        }
        122 => {
            if n(v, "destination") != 0 {
                w.push(format!(
                    "Nutzer-Variable „{}“ wird als normale globale Variable gesetzt",
                    s(v, "variableName")
                ));
            }
            let (name, value, persisted) = (s(v, "variableName"), s(v, "value"), b(v, "persisted"));
            check_text(&value, w);
            match n(v, "source") {
                1 | 2 => {
                    let sign = if n(v, "source") == 1 { "+" } else { "-" };
                    let step = if value.trim().is_empty() {
                        "1".to_string()
                    } else {
                        value
                    };
                    SubAction::Script {
                        name: format!("Variable {name} {sign}= {step}"),
                        code: format!(
                            "function execute() {{\n  const alt = Number(CPH.GetGlobalVar({n}, {p})) || 0;\n  const schritt = Number({s}) || 0;\n  CPH.SetGlobalVar({n}, alt {sign} schritt, {p});\n  return true;\n}}",
                            n = json!(name),
                            p = persisted,
                            s = js_text(&step)
                        ),
                    }
                }
                _ => SubAction::SetGlobal {
                    name,
                    value,
                    persisted,
                },
            }
        }
        124 => SubAction::Break,
        129 => SubAction::LoopBreak,
        120 => {
            let op = compare_op(n(v, "operation"));
            let mut then = Vec::new();
            let mut otherwise = Vec::new();
            for g in sorted(arr(v, "subActions")) {
                match code(g) {
                    99901 => then.extend(convert_list(arr(g, "subActions"), cx, w, st)),
                    99902 => otherwise.extend(convert_list(arr(g, "subActions"), cx, w, st)),
                    _ => then.extend(convert_one(g, cx, w, st)),
                }
            }
            SubAction::If {
                left: s(v, "input"),
                op,
                right: s(v, "value"),
                then,
                otherwise,
            }
        }
        128 => {
            let op = compare_op(n(v, "operation"));
            SubAction::While {
                left: s(v, "input"),
                op,
                right: s(v, "value"),
                body: convert_list(arr(v, "subActions"), cx, w, st),
                max_iterations: 1000,
            }
        }
        4 => {
            let id = s(v, "actionId");
            let name = cx.actions.get(&id).cloned().unwrap_or(id);
            SubAction::RunAction {
                action: name,
                wait: b(v, "runImmedately"),
            }
        }
        1004 => {
            let id = s(v, "actionId");
            let name = cx.actions.get(&id).cloned().unwrap_or(id);
            call(
                "core.setActionEnabled",
                json!({ "action": name, "enabled": state_enabled(v, w, "Action schalten") }),
            )
        }
        9 => {
            let id = s(v, "commandId");
            let name = cx.commands.get(&id).cloned().unwrap_or(id);
            call(
                "core.setCommandEnabled",
                json!({ "command": name, "enabled": state_enabled(v, w, "Befehl schalten") }),
            )
        }
        8 => {
            let id = s(v, "timerId");
            let name = cx.timers.get(&id).cloned().unwrap_or(id);
            call(
                "core.setTimerEnabled",
                json!({ "timer": name, "enabled": state_enabled(v, w, "Timer schalten") }),
            )
        }
        1001 => {
            let q = cx
                .queues
                .get(&s(v, "actionQueueId"))
                .cloned()
                .unwrap_or_default();
            if n(v, "state") == 0 {
                call("core.queuePause", json!({ "queue": q }))
            } else {
                call(
                    "core.queueResume",
                    json!({ "queue": q, "clear": b(v, "clear") }),
                )
            }
        }
        1005 => call(
            "core.queueClear",
            json!({ "queue": cx.queues.get(&s(v, "actionQueueId")).cloned().unwrap_or_default() }),
        ),
        1007 => SubAction::FetchUrl {
            url: s(v, "url"),
            into: Some(s(v, "variableName"))
                .filter(|x| !x.is_empty())
                .unwrap_or_else(|| "fetchResult".into()),
            parse_json: b(v, "parseAsJson"),
        },
        3 => SubAction::WriteFile {
            path: file_name(&s(v, "file")),
            text: s(v, "text"),
            append: b(v, "append"),
        },
        5 | 1006 => {
            w.push(format!(
                "Datei „{}“ muss in deinem Dateiordner liegen",
                file_name(&s(v, "file"))
            ));
            SubAction::ReadFile {
                path: file_name(&s(v, "file")),
                into: Some(s(v, "variableName"))
                    .filter(|x| !x.is_empty())
                    .unwrap_or_else(|| "fileContent".into()),
                random_line: c == 5,
            }
        }
        1 => {
            let vol = v.get("volume").and_then(|x| x.as_f64()).unwrap_or(1.0);
            let file = file_name(&s(v, "soundFile"));
            w.push(format!(
                "Sound „{file}“ muss im Sound-Overlay (sounds/) oder Dateiordner liegen"
            ));
            SubAction::PlaySound {
                file,
                volume: Some(if vol > 1.0 { vol / 100.0 } else { vol }),
                wait: b(v, "finishBeforeContinuing"),
            }
        }
        // ---- Zitate ----
        1000 => {
            let id = s(v, "quoteId");
            let call = if n(v, "quoteType") == 0 || id.is_empty() {
                "CPH.Call('quotes.random', {})".to_string()
            } else {
                format!("CPH.Call('quotes.get', {{ id: {} }})", js_text(&id))
            };
            SubAction::Script {
                name: "Zitat holen".into(),
                code: format!(
                    "// wie „Get Quote“ in Streamer.bot: setzt %quote%, %quoteId%, %quoteUser% …\nfunction execute() {{\n  const q = {call};\n  if (!q) {{ CPH.SetArgument('quoteSuccess', false); return true; }}\n  CPH.SetArgument('quoteSuccess', true);\n  CPH.SetArgument('quote', q.text);\n  CPH.SetArgument('quoteId', q.id);\n  CPH.SetArgument('quoteUser', q.author || q.addedBy);\n  CPH.SetArgument('quoteGameName', q.game);\n  CPH.SetArgument('quoteTimestamp', q.created);\n  return true;\n}}"
                ),
            }
        }
        1037 => call(
            "quotes.add",
            json!({ "text": s(v, "quoteVariable"), "author": "%user%" }),
        ),
        1036 => call("quotes.delete", json!({ "id": s(v, "quoteId") })),
        // ---- Twitch ----
        10 => {
            check_text(&s(v, "text"), w);
            call(
                "twitch.sendMessage",
                json!({ "message": s(v, "text"), "bot": b(v, "useBot") }),
            )
        }
        23 => call("twitch.announce", json!({ "message": s(v, "text") })),
        12 => call(
            "twitch.chatSettings",
            json!({ "subscriberOnly": n(v, "status") == 0 }),
        ),
        13 => call(
            "twitch.chatSettings",
            json!({ "emoteOnly": n(v, "status") == 0 }),
        ),
        14 => call(
            "twitch.chatSettings",
            json!({ "slowMode": if n(v, "status") == 0 { n(v, "duration").max(3) } else { 0 } }),
        ),
        28 => {
            if n(v, "status") == 0 {
                call(
                    "twitch.chatSettings",
                    json!({ "followerMode": n(v, "duration") }),
                )
            } else {
                call("twitch.chatSettings", json!({ "followerMode": false }))
            }
        }
        15 => call("twitch.updateChannel", json!({ "title": s(v, "title") })),
        16 => call("twitch.updateChannel", json!({ "game": s(v, "game") })),
        17 => call(
            "twitch.createMarker",
            json!({ "description": s(v, "description") }),
        ),
        18 => call("twitch.createClip", json!({})),
        19 => call(
            "twitch.runAd",
            json!({ "length": n(v, "duration").max(30) }),
        ),
        20 => call(
            "twitch.timeout",
            json!({ "user": s(v, "userLogin"), "duration": n(v, "duration"), "reason": s(v, "reason") }),
        ),
        29 => call("twitch.shoutout", json!({ "login": s(v, "userLogin") })),
        500 => call("twitch.raid", json!({ "user": nutzer(v) })),
        501 => call("twitch.cancelRaid", json!({})),
        502 => call("twitch.addVip", json!({ "user": nutzer(v) })),
        503 => call("twitch.removeVip", json!({ "user": nutzer(v) })),
        504 => call("twitch.addModerator", json!({ "user": nutzer(v) })),
        505 => call("twitch.removeModerator", json!({ "user": nutzer(v) })),
        510 => call("twitch.clearChat", json!({})),
        511 => call(
            "twitch.ban",
            json!({ "user": nutzer(v), "reason": s(v, "reason") }),
        ),
        512 | 513 => call("twitch.unban", json!({ "user": nutzer(v) })),
        // ---- OBS ----
        34 => call("obs.setScene", json!({ "scene": s(v, "sceneName") })),
        30 => {
            let st = n(v, "state");
            if st == 2 {
                w.push("Quelle umschalten: wird als „einblenden“ übernommen".into());
            }
            call(
                "obs.setSourceVisibility",
                json!({ "scene": s(v, "sceneName"), "source": s(v, "sourceName"), "visible": st != 1 }),
            )
        }
        35 => {
            let st = n(v, "state");
            if st == 2 {
                w.push("Filter umschalten: wird als „einschalten“ übernommen".into());
            }
            let src = Some(s(v, "sourceName"))
                .filter(|x| !x.is_empty())
                .unwrap_or_else(|| s(v, "sceneName"));
            call(
                "obs.setFilterState",
                json!({ "source": src, "filter": s(v, "filterName"), "enabled": st != 1 }),
            )
        }
        42 => call(
            "obs.setInputMute",
            json!({ "input": s(v, "sourceName"), "muted": n(v, "state") == 0 }),
        ),
        46 => {
            let raw: Value = serde_json::from_str(&s(v, "raw")).unwrap_or(Value::Null);
            let (rt, rd) = match &raw {
                Value::Object(o) => (
                    o.get("requestType")
                        .and_then(|x| x.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    o.get("requestData").cloned().unwrap_or(json!({})),
                ),
                _ => (String::new(), json!({})),
            };
            call(
                "obs.request",
                json!({ "requestType": rt, "requestData": rd }),
            )
        }
        // ---- C# ----
        99999 => {
            st.csharp += 1;
            let src = base64::engine::general_purpose::STANDARD
                .decode(s(v, "byteCode"))
                .map(|b| String::from_utf8_lossy(&b).to_string())
                .unwrap_or_default()
                .replace("\r\n", "\n");
            let name = s(v, "name");
            let label = if name.is_empty() {
                String::new()
            } else {
                format!(" „{name}“")
            };
            let original = format!(
                "\n/* ---- Original (C#) ----\n{}\n*/\n",
                src.replace("*/", "* /")
            );
            let (code, step_on) = match (cx.translate)(&src) {
                Some(t) if t.ok => {
                    st.csharp_ok += 1;
                    (t.code + &original, enabled)
                }
                Some(t) => {
                    w.push(format!(
                        "C#-Code{label} nur teilweise übersetzt (Schritt ist ausgeschaltet): {}",
                        t.warnings.join("; ")
                    ));
                    (t.code + &original, false)
                }
                None => {
                    w.push(format!(
                        "C#-Code{label} muss in JavaScript übersetzt werden (Schritt ist ausgeschaltet, der Originalcode steht drin)"
                    ));
                    (
                        format!(
                            "// Aus Streamer.bot übernommen. Der C#-Code unten muss noch in JavaScript\n// übersetzt werden, danach den Schritt einschalten. Hilfe: Wiki → Skripte.\n\nfunction execute() {{\n  return true;\n}}\n{original}"
                        ),
                        false,
                    )
                }
            };
            if step_on {
                st.converted += 1;
            }
            return vec![SubActionEntry {
                id: Uuid::new_v4(),
                enabled: step_on,
                action: SubAction::Script {
                    code,
                    name: if name.is_empty() {
                        "C#-Code".into()
                    } else {
                        name
                    },
                },
            }];
        }
        _ => {
            ok = false;
            let felder: Vec<String> = v
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter(|(k, _)| {
                            !matches!(
                                k.as_str(),
                                "id" | "weight" | "type" | "parentId" | "enabled" | "index"
                            )
                        })
                        .map(|(k, x)| {
                            format!(
                                "{k}: {}",
                                if let Value::String(t) = x {
                                    t.clone()
                                } else {
                                    x.to_string()
                                }
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            w.push(format!("Schritt „{sb_name}“ gibt es hier (noch) nicht"));
            SubAction::Comment {
                text: format!(
                    "[Nicht übernommen] Streamer.bot-Schritt „{sb_name}“ ({c}){}",
                    if felder.is_empty() {
                        String::new()
                    } else {
                        format!("\n{}", felder.join("\n"))
                    }
                ),
            }
        }
    };
    if ok {
        st.converted += 1;
    }
    let mut res = more;
    res.push(SubActionEntry {
        id: Uuid::new_v4(),
        enabled: enabled && ok,
        action,
    });
    res
}

/// Text als JavaScript-Ausdruck, `%arg%` wird zu `args["arg"]`.
fn js_text(t: &str) -> String {
    let re = regex::Regex::new(r"^%([^%]+)%$").expect("regex");
    if let Some(c) = re.captures(t.trim()) {
        format!("args[{}]", json!(&c[1]))
    } else {
        json!(t).to_string()
    }
}

/// Trigger übersetzen. `known` sagt, ob es das Ereignis hier gibt.
fn convert_trigger(
    t: &Value,
    cx: &Ctx,
    known: &dyn Fn(&str) -> bool,
    w: &mut Vec<String>,
) -> Option<Trigger> {
    let c = code(t);
    let name = sb_codes::name(TRIGGERS, c).unwrap_or("unbekannt");
    let mut filter = Map::new();
    let kind: String = match c {
        401 => {
            let id = s(t, "commandId");
            if !cx.commands.contains_key(&id) {
                w.push("Befehls-Trigger: der Befehl war nicht im Export, bitte im Trigger neu auswählen".into());
            }
            filter.insert("commandId".into(), json!(id));
            "Command.Triggered".into()
        }
        701 => {
            let id = s(t, "timerId");
            if !cx.timers.contains_key(&id) {
                w.push("Timer-Trigger: der Timer war nicht im Export".into());
            }
            filter.insert("timerId".into(), json!(id));
            "Timer.Elapsed".into()
        }
        18002 => {
            let n = s(t, "name");
            if !n.is_empty() {
                filter.insert("triggerName".into(), json!(n));
            }
            "Custom.CodeTrigger".into()
        }
        702 => {
            w.push(
                "Trigger „Test“ entfällt (zum Testen gibt es hier den Knopf „Ausführen“)".into(),
            );
            return None;
        }
        _ => {
            let split = [
                ("Twitch", "Twitch"),
                ("YouTube", "YouTube"),
                ("Kick", "Kick"),
                ("Obs", "Obs"),
                ("Kofi", "Kofi"),
                ("StreamElements", "StreamElements"),
                ("Streamlabs", "Streamlabs"),
            ]
            .iter()
            .find_map(|(p, src)| name.strip_prefix(p).map(|k| format!("{src}.{k}")));
            let Some(k) = split else {
                w.push(format!("Trigger „{name}“ gibt es hier nicht"));
                return None;
            };
            if let Some(r) = t
                .get("rewardId")
                .and_then(|x| x.as_str())
                .filter(|x| !x.is_empty())
            {
                filter.insert("rewardId".into(), json!(r));
            }
            if k == "Twitch.Raid" {
                let (min, max) = (n(t, "min"), n(t, "max"));
                if min > 0 || max > 0 {
                    let bis = if max > 0 {
                        max.to_string()
                    } else {
                        String::new()
                    };
                    filter.insert("viewers".into(), json!(format!("zahl:{min}-{bis}")));
                }
            }
            if k == "Twitch.FirstWord" {
                let wer = s(t, "username");
                if !wer.trim().is_empty() {
                    let feld = if b(t, "isUserId") {
                        "userId"
                    } else {
                        "userName"
                    };
                    filter.insert(feld.into(), json!(wer.trim()));
                }
            }
            if !known(&k) {
                w.push(format!("Trigger „{name}“ wird hier (noch) nicht ausgelöst"));
            }
            k
        }
    };
    let behandelt: &[&str] = match kind.as_str() {
        "Twitch.Raid" => &["min", "max"],
        "Twitch.FirstWord" => &["username", "isUserId"],
        _ => &[],
    };
    let extra: Vec<&String> = t
        .as_object()
        .map(|o| {
            o.keys()
                .filter(|k| !behandelt.contains(&k.as_str()))
                .filter(|k| {
                    !matches!(
                        k.as_str(),
                        "id" | "type"
                            | "enabled"
                            | "exclusions"
                            | "commandId"
                            | "timerId"
                            | "rewardId"
                            | "name"
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if !extra.is_empty() {
        w.push(format!(
            "Einstellungen am Trigger „{name}“ ({}) werden nicht übernommen, ggf. einen Filter setzen",
            extra.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(", ")
        ));
    }
    Some(Trigger {
        id: uuid_of(t, "id").unwrap_or_else(Uuid::new_v4),
        enabled: t.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true),
        kind,
        filter,
    })
}

fn convert_command(v: &Value, notes: &mut Vec<String>) -> Command {
    let name = s(v, "name");
    let mut cmds: Vec<String> = s(v, "command")
        .split(['\n', '\r'])
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect();
    if cmds.is_empty() {
        cmds.push(format!("!{}", name.to_lowercase().replace(' ', "")));
    }
    if n(v, "mode") == 1 {
        notes.push(format!(
            "Befehl „{name}“ nutzt Regex, hier wird er als normaler Befehl übernommen"
        ));
    }
    let groups: Vec<String> = arr(v, "permittedGroups")
        .iter()
        .filter_map(|g| g.as_str().map(|x| x.to_lowercase()))
        .collect();
    let permission = if groups.is_empty() {
        Permission::Everyone
    } else if groups.iter().any(|g| g.contains("sub")) {
        Permission::Subscriber
    } else if groups.iter().any(|g| g.contains("vip")) {
        Permission::Vip
    } else if groups.iter().any(|g| g.contains("mod")) {
        Permission::Moderator
    } else {
        notes.push(format!(
            "Befehl „{name}“: Gruppen {groups:?} gibt es hier nicht, gilt nur für den Kanal"
        ));
        Permission::Broadcaster
    };
    if !arr(v, "permittedUsers").is_empty() {
        notes.push(format!(
            "Befehl „{name}“: erlaubte Einzelnutzer werden nicht übernommen"
        ));
    }
    Command {
        id: uuid_of(v, "id").unwrap_or_else(Uuid::new_v4),
        name,
        enabled: v.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true),
        commands: cmds,
        mode: match n(v, "location") {
            1 => CommandMode::Exact,
            2 => CommandMode::Anywhere,
            _ => CommandMode::StartsWith,
        },
        case_sensitive: b(v, "caseSensitive"),
        permission,
        global_cooldown: n(v, "globalCooldown").max(0) as u64,
        user_cooldown: n(v, "userCooldown").max(0) as u64,
        broadcaster_ignores_cooldown: true,
        plattformen: Vec::new(),
    }
}

fn convert_timer(v: &Value) -> Timer {
    Timer {
        id: uuid_of(v, "id").unwrap_or_else(Uuid::new_v4),
        name: s(v, "name"),
        enabled: v.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true),
        interval: n(v, "interval").max(1) as u64,
        cron: None,
    }
}

/// Export übersetzen. `known` prüft, ob es ein Ereignis (`Quelle.Typ`) hier gibt.
pub fn convert(
    root: &Value,
    known: &dyn Fn(&str) -> bool,
    translate: &dyn Fn(&str) -> Option<CsTranslation>,
) -> Result<Imported> {
    // Export (data.actions) oder actions.json (actions direkt)
    let data = root.get("data").filter(|d| d.is_object()).unwrap_or(root);
    if data.get("actions").is_none() && data.get("commands").is_none() {
        bail!("Keine Actions oder Befehle gefunden");
    }
    let mut notes = Vec::new();
    let queues: HashMap<String, String> = arr(data, "queues")
        .iter()
        .map(|q| (s(q, "id"), s(q, "name")))
        .collect();
    let blocking: HashMap<String, bool> = arr(data, "queues")
        .iter()
        .map(|q| {
            (
                s(q, "id"),
                q.get("blocking").and_then(|x| x.as_bool()).unwrap_or(true),
            )
        })
        .collect();
    let commands: Vec<Command> = arr(data, "commands")
        .iter()
        .map(|c| convert_command(c, &mut notes))
        .collect();
    if commands.iter().any(|c| !c.enabled) {
        notes.push("Ausgeschaltete Befehle bleiben ausgeschaltet (Streamer.bot exportiert sie meist so). Im Tab „Befehle“ einschalten.".into());
    }
    let timers: Vec<Timer> = arr(data, "timers").iter().map(convert_timer).collect();
    let cmd_names: HashMap<String, String> = commands
        .iter()
        .map(|c| (c.id.to_string(), c.name.clone()))
        .collect();
    let timer_names: HashMap<String, String> = timers
        .iter()
        .map(|t| (t.id.to_string(), t.name.clone()))
        .collect();
    let action_names: HashMap<String, String> = arr(data, "actions")
        .iter()
        .map(|a| (s(a, "id"), s(a, "name")))
        .collect();
    let cx = Ctx {
        queues: &queues,
        commands: &cmd_names,
        timers: &timer_names,
        actions: &action_names,
        translate,
    };

    let mut actions = Vec::new();
    let mut report = Vec::new();
    for a in arr(data, "actions") {
        let mut w = Vec::new();
        let mut st = Stats {
            steps: 0,
            converted: 0,
            csharp: 0,
            csharp_ok: 0,
        };
        // v3/v10: Sub-Actions unter „actions“
        let subs = if a.get("subActions").is_some() {
            arr(a, "subActions")
        } else {
            arr(a, "actions")
        };
        let sub_actions = convert_list(subs, &cx, &mut w, &mut st);
        let triggers: Vec<Trigger> = arr(a, "triggers")
            .iter()
            .filter_map(|t| convert_trigger(t, &cx, known, &mut w))
            .collect();
        let qid = s(a, "queue");
        let queue = queues
            .get(&qid)
            .filter(|_| blocking.get(&qid).copied().unwrap_or(true) && !b(a, "concurrent"))
            .cloned();
        if b(a, "randomAction") {
            w.push("„Zufällige Action“ (nur ein Schritt läuft) wird als normale Action übernommen; ggf. Schritt „Zufällig einer davon“ nutzen".into());
        }
        let action = Action {
            id: uuid_of(a, "id").unwrap_or_else(Uuid::new_v4),
            name: s(a, "name"),
            group: s(a, "group"),
            enabled: a.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true),
            queue,
            triggers,
            sub_actions,
        };
        report.push(ActionReport {
            name: action.name.clone(),
            group: action.group.clone(),
            triggers: action.triggers.len(),
            steps: st.steps,
            converted: st.converted,
            csharp: st.csharp,
            csharp_ok: st.csharp_ok,
            warnings: w,
            exists: false,
        });
        actions.push(action);
    }
    Ok(Imported {
        meta: root.get("meta").cloned().unwrap_or(Value::Null),
        actions,
        commands,
        timers,
        report,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pack(json: &str) -> String {
        let mut gz = flate2::GzBuilder::new().write(b"SBAE".to_vec(), flate2::Compression::fast());
        gz.write_all(json.as_bytes()).unwrap();
        base64::engine::general_purpose::STANDARD.encode(gz.finish().unwrap())
    }

    #[test]
    fn import_string_round() {
        let csharp = base64::engine::general_purpose::STANDARD
            .encode("public class CPHInline { public bool Execute() { return true; } }");
        let json = format!(
            r#"{{"meta":{{"name":"Test"}},"version":23,"data":{{
            "actions":[{{"id":"d649c4a7-9020-4a91-a3d9-92204394362c","queue":"11111111-1111-1111-1111-111111111111","enabled":true,"name":"Hallo","group":"G",
              "concurrent":false,"randomAction":false,
              "triggers":[{{"commandId":"7db74456-c49d-4e7c-a309-ffe0c9ba9b6b","id":"232653f1-9be8-456a-be35-2683bbae98fd","type":401,"enabled":true,"exclusions":[]}},
                          {{"id":"332653f1-9be8-456a-be35-2683bbae98fd","type":101,"enabled":true,"exclusions":[]}}],
              "subActions":[
                {{"text":"Hi %user%","useBot":true,"fallback":true,"id":"01f4c03f-ad96-466c-ad1f-8308dcd22e6e","type":10,"enabled":true,"index":1}},
                {{"value":"Notiz","color":"","type":1009,"enabled":true,"index":0}},
                {{"input":"%rawInput%","operation":9,"value":null,"autoType":true,"type":120,"enabled":true,"index":2,"subActions":[
                   {{"random":false,"type":99901,"index":0,"subActions":[{{"type":124,"enabled":true,"index":0}}]}},
                   {{"random":false,"type":99902,"index":1,"subActions":[{{"value":500,"maxValue":0,"random":false,"type":1002,"enabled":true,"index":0}}]}}]}},
                {{"name":"Code","byteCode":"{csharp}","type":99999,"enabled":true,"index":3}},
                {{"key":"F1","type":1012,"enabled":true,"index":4}},
                {{"name":"Zufall","random":true,"type":99900,"enabled":true,"index":5,"subActions":[{{"value":"a","type":1009,"index":0}},{{"value":"b","type":1009,"index":1}}]}}
              ]}}],
            "queues":[{{"id":"11111111-1111-1111-1111-111111111111","name":"Alerts","blocking":true}}],
            "commands":[{{"id":"7db74456-c49d-4e7c-a309-ffe0c9ba9b6b","name":"Hallo","enabled":true,"command":"!hallo\r\n!hi","location":0,"permittedGroups":["Moderators"],"globalCooldown":5,"userCooldown":10}}],
            "timers":[]}}}}"#
        );
        let v = decode(&pack(&json)).unwrap();
        let r = convert(&v, &|k| k == "Twitch.Follow", &|_| None).unwrap();
        assert_eq!(r.actions.len(), 1);
        let a = &r.actions[0];
        assert_eq!(a.queue.as_deref(), Some("Alerts"));
        assert_eq!(a.triggers.len(), 2);
        assert_eq!(a.triggers[0].kind, "Command.Triggered");
        assert_eq!(a.triggers[1].kind, "Twitch.Follow");
        // nach index sortiert: Kommentar zuerst
        assert!(matches!(a.sub_actions[0].action, SubAction::Comment { .. }));
        assert!(
            matches!(&a.sub_actions[1].action, SubAction::Call { op, .. } if op == "twitch.sendMessage")
        );
        match &a.sub_actions[2].action {
            SubAction::If {
                op,
                then,
                otherwise,
                ..
            } => {
                assert_eq!(*op, CompareOp::IsEmpty);
                assert!(matches!(then[0].action, SubAction::Break));
                assert!(matches!(otherwise[0].action, SubAction::Delay { ms: 500 }));
            }
            other => panic!("{other:?}"),
        }
        assert!(
            matches!(&a.sub_actions[3].action, SubAction::Script { code, .. } if code.contains("CPHInline"))
        );
        assert!(!a.sub_actions[3].enabled);
        assert!(!a.sub_actions[4].enabled); // Tastendruck gibt es nicht
        assert!(matches!(&a.sub_actions[5].action, SubAction::Random { body } if body.len() == 2));
        let rep = &r.report[0];
        assert_eq!(rep.csharp, 1);
        assert!(
            rep.warnings.iter().any(|w| w.contains("Keyboard")),
            "{:?}",
            rep.warnings
        );
        let c = &r.commands[0];
        assert_eq!(c.commands, vec!["!hallo", "!hi"]);
        assert_eq!(c.permission, Permission::Moderator);
        assert_eq!(c.user_cooldown, 10);
    }

    #[test]
    fn vip_und_mod() {
        let mut w = Vec::new();
        let mut st = Stats {
            steps: 0,
            converted: 0,
            csharp: 0,
            csharp_ok: 0,
        };
        let leer = HashMap::new();
        let keine = |_: &str| None;
        let cx = Ctx {
            queues: &leer,
            commands: &leer,
            timers: &leer,
            actions: &leer,
            translate: &keine,
        };
        let r = convert_one(&json!({"type": 502, "enabled": true}), &cx, &mut w, &mut st);
        match &r[0].action {
            SubAction::Call { op, params, .. } => {
                assert_eq!(op, "twitch.addVip");
                assert_eq!(params["user"], "%userName%");
            }
            _ => panic!("kein Call"),
        }
        let r = convert_one(
            &json!({"type": 505, "userLogin": "bob"}),
            &cx,
            &mut w,
            &mut st,
        );
        assert!(
            matches!(&r[0].action, SubAction::Call { op, params, .. } if op == "twitch.removeModerator" && params["user"] == "bob")
        );
        assert!(w.is_empty(), "{w:?}");
    }

    #[test]
    fn rejects_other_text() {
        assert!(decode("hallo welt").is_err());
        assert!(decode(&base64::engine::general_purpose::STANDARD.encode("XXXXabc")).is_err());
    }
}
