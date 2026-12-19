//! Action-Engine: Trigger auswerten, Warteschlangen, Sub-Actions ausführen.

use crate::CoreRef;
use crate::event::{Args, Event};
use crate::model::{Action, CompareOp, SubAction, SubActionEntry, Trigger};
use crate::util::value_to_text;
use crate::vars::{substitute, substitute_value};
use anyhow::{Result, anyhow, bail};
use rand::Rng;
use serde_json::{Value, json};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

const MAX_DEPTH: u32 = 16;

/// Auftrag für eine Warteschlange.
pub struct Job {
    action: Action,
    args: Args,
    depth: u32,
    done: Option<oneshot::Sender<Result<Args>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continue,
    Break,
    LoopBreak,
}

struct RunCtx {
    args: Args,
    depth: u32,
    action_name: String,
}

/// Startet die Ereignisschleife: Befehle prüfen und Trigger auslösen.
pub fn spawn(core: CoreRef) {
    let mut rx = core.bus.subscribe();
    let c = core.clone();
    c.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if ev.kind == "ChatMessage" {
                        core.check_commands(&ev);
                    }
                    core.handle_event(&ev);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!("Engine kommt nicht hinterher, {n} Ereignisse übersprungen");
                }
                Err(_) => break,
            }
        }
    });
}

fn trigger_matches(t: &Trigger, ev: &Event) -> bool {
    if !t.enabled {
        return false;
    }
    let (src, kind) = t.kind.split_once('.').unwrap_or((t.kind.as_str(), ""));
    if !src.eq_ignore_ascii_case(&ev.source)
        || !(kind == "*" || kind.eq_ignore_ascii_case(&ev.kind))
    {
        return false;
    }
    t.filter.iter().all(|(k, want)| {
        let have = ev.args.get(k).map(value_to_text).unwrap_or_default();
        value_to_text(want).eq_ignore_ascii_case(&have)
    })
}

impl crate::Core {
    /// Alle Actions starten, deren Trigger zum Ereignis passt.
    pub fn handle_event(self: &Arc<Self>, ev: &Event) {
        // Broadcasts lösen keine Actions aus (sonst Endlosschleifen)
        if ev.source == "General" && ev.kind == "Custom" {
            return;
        }
        let actions = self.store.actions();
        for action in actions.iter().filter(|a| a.enabled) {
            if let Some(t) = action.triggers.iter().find(|t| trigger_matches(t, ev)) {
                let mut args = ev.args.clone();
                args.insert("__source".into(), json!(ev.name()));
                args.insert("triggerType".into(), json!(t.kind));
                args.insert("eventSource".into(), json!(ev.source));
                self.enqueue(action.clone(), args, 0, None);
            }
        }
    }

    /// Action über Name oder ID starten. Mit `wait` wird auf das Ende gewartet
    /// und die Argumente am Ende werden zurückgegeben.
    pub async fn run_action(
        self: &Arc<Self>,
        id_or_name: &str,
        args: Args,
        wait: bool,
    ) -> Result<Option<Args>> {
        let action = self
            .store
            .find_action(id_or_name)
            .ok_or_else(|| anyhow!("Action nicht gefunden: {id_or_name}"))?;
        self.run_action_inner(action, args, wait, 0).await
    }

    async fn run_action_inner(
        self: &Arc<Self>,
        action: Action,
        args: Args,
        wait: bool,
        depth: u32,
    ) -> Result<Option<Args>> {
        if depth > MAX_DEPTH {
            bail!("Zu viele verschachtelte Actions (Endlosschleife?)");
        }
        if !action.enabled {
            bail!("Action „{}“ ist ausgeschaltet", action.name);
        }
        if wait {
            // direkt ausführen, Warteschlange umgehen (sonst Verklemmung bei gleicher Queue)
            return self.execute(action, args, depth).await.map(Some);
        }
        self.enqueue(action, args, depth, None);
        Ok(None)
    }

    fn enqueue(
        self: &Arc<Self>,
        action: Action,
        args: Args,
        depth: u32,
        done: Option<oneshot::Sender<Result<Args>>>,
    ) {
        let job = Job {
            action,
            args,
            depth,
            done,
        };
        match job.action.queue.clone().filter(|q| !q.trim().is_empty()) {
            None => {
                let core = self.clone();
                tokio::spawn(async move { core.run_job(job).await });
            }
            Some(q) => {
                let mut queues = self.queues.lock();
                let tx = queues.entry(q.clone()).or_insert_with(|| {
                    let (tx, mut rx) = mpsc::unbounded_channel::<Job>();
                    let core = self.clone();
                    self.spawn_task(async move {
                        while let Some(job) = rx.recv().await {
                            core.run_job(job).await;
                        }
                    });
                    tracing::info!("Warteschlange „{q}“ gestartet");
                    tx
                });
                let _ = tx.send(job);
            }
        }
    }

    async fn run_job(self: &Arc<Self>, job: Job) {
        let name = job.action.name.clone();
        let res = self.execute(job.action, job.args, job.depth).await;
        if let Err(e) = &res {
            tracing::warn!("Action „{name}“: {e:#}");
        }
        if let Some(done) = job.done {
            let _ = done.send(res);
        }
    }

    /// Führt eine Action aus und gibt die Argumente am Ende zurück.
    pub async fn execute(
        self: &Arc<Self>,
        action: Action,
        mut args: Args,
        depth: u32,
    ) -> Result<Args> {
        args.insert("actionId".into(), json!(action.id));
        args.insert("actionName".into(), json!(action.name));
        args.insert("runningActionId".into(), json!(uuid::Uuid::new_v4()));
        tracing::info!("Action „{}“ startet", action.name);
        let mut ctx = RunCtx {
            args,
            depth,
            action_name: action.name.clone(),
        };
        self.run_list(&action.sub_actions, &mut ctx).await?;
        Ok(ctx.args)
    }

    fn run_list<'a>(
        self: &'a Arc<Self>,
        list: &'a [SubActionEntry],
        ctx: &'a mut RunCtx,
    ) -> Pin<Box<dyn Future<Output = Result<Flow>> + Send + 'a>> {
        Box::pin(async move {
            for entry in list.iter().filter(|e| e.enabled) {
                let flow = self.run_one(&entry.action, ctx).await?;
                if flow != Flow::Continue {
                    return Ok(flow);
                }
            }
            Ok(Flow::Continue)
        })
    }

    async fn run_one(self: &Arc<Self>, sa: &SubAction, ctx: &mut RunCtx) -> Result<Flow> {
        let s = |t: &str, ctx: &RunCtx| substitute(t, &ctx.args, &self.store);
        match sa {
            SubAction::Delay { ms } => {
                tokio::time::sleep(std::time::Duration::from_millis(*ms)).await
            }
            SubAction::Comment { .. } => {}
            SubAction::Log { message } => {
                tracing::info!(target: "action", "[{}] {}", ctx.action_name, s(message, ctx))
            }
            SubAction::SetArgument { name, value } => {
                let v = s(value, ctx);
                ctx.args.insert(name.clone(), Value::String(v));
            }
            SubAction::SetGlobal {
                name,
                value,
                persisted,
            } => {
                let v = s(value, ctx);
                self.store
                    .set_global(&s(name, ctx), Value::String(v), *persisted)?;
            }
            SubAction::GetGlobal {
                name,
                into,
                persisted,
                default,
            } => {
                let name = s(name, ctx);
                let v = self
                    .store
                    .get_global(&name, *persisted)
                    .or_else(|| default.as_ref().map(|d| Value::String(d.clone())))
                    .unwrap_or(Value::Null);
                ctx.args.insert(into.clone().unwrap_or(name), v);
            }
            SubAction::RunAction { action, wait } => {
                let target = s(action, ctx);
                let a = self
                    .store
                    .find_action(&target)
                    .ok_or_else(|| anyhow!("Action nicht gefunden: {target}"))?;
                if let Some(out) = self
                    .run_action_inner(a, ctx.args.clone(), *wait, ctx.depth + 1)
                    .await?
                {
                    ctx.args = out;
                }
            }
            SubAction::If {
                left,
                op,
                right,
                then,
                otherwise,
            } => {
                let ok = compare(&s(left, ctx), *op, &s(right, ctx));
                let branch = if ok { then } else { otherwise };
                return self.run_list(branch, ctx).await;
            }
            SubAction::While {
                left,
                op,
                right,
                body,
                max_iterations,
            } => {
                let mut n = 0;
                while compare(&s(left, ctx), *op, &s(right, ctx)) {
                    n += 1;
                    if n > *max_iterations {
                        tracing::warn!(
                            "[{}] Schleife nach {max_iterations} Durchläufen abgebrochen",
                            ctx.action_name
                        );
                        break;
                    }
                    match self.run_list(body, ctx).await? {
                        Flow::Break => return Ok(Flow::Break),
                        Flow::LoopBreak => break,
                        Flow::Continue => {}
                    }
                }
            }
            SubAction::Break => return Ok(Flow::Break),
            SubAction::LoopBreak => return Ok(Flow::LoopBreak),
            SubAction::RandomNumber { min, max, into } => {
                let (lo, hi) = if min <= max {
                    (*min, *max)
                } else {
                    (*max, *min)
                };
                let n = rand::rng().random_range(lo..=hi);
                ctx.args.insert(into.clone(), json!(n));
            }
            SubAction::FetchUrl {
                url,
                into,
                parse_json,
            } => {
                let text = self.http.get(s(url, ctx)).send().await?.text().await?;
                let v = if *parse_json {
                    serde_json::from_str(&text).unwrap_or(Value::String(text))
                } else {
                    Value::String(text)
                };
                ctx.args.insert(into.clone(), v);
            }
            SubAction::ReadFile {
                path,
                into,
                random_line,
            } => {
                let text = self.read_text(&s(path, ctx)).await?.unwrap_or_default();
                let v = if *random_line {
                    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
                    if lines.is_empty() {
                        String::new()
                    } else {
                        lines[rand::rng().random_range(0..lines.len())].to_string()
                    }
                } else {
                    text
                };
                ctx.args.insert(into.clone(), Value::String(v));
            }
            SubAction::WriteFile { path, text, append } => {
                let mut t = s(text, ctx);
                if *append {
                    t.push('\n');
                }
                self.write_bytes(&s(path, ctx), t.as_bytes(), *append)
                    .await?;
            }
            SubAction::BroadcastJson { json } => self.broadcast_json(&s(json, ctx)),
            SubAction::PlaySound { file, volume, wait } => {
                self.play_sound(&s(file, ctx), volume.unwrap_or(1.0), *wait, 120.0)
                    .await?;
            }
            SubAction::Script { code, name } => {
                let runner = self
                    .script_runner()
                    .ok_or_else(|| anyhow!("Keine Skript-Unterstützung geladen"))?;
                let label = if name.is_empty() {
                    ctx.action_name.clone()
                } else {
                    name.clone()
                };
                let (go_on, args) = runner
                    .run(self.clone(), &label, code, ctx.args.clone())
                    .await?;
                ctx.args = args;
                if !go_on {
                    return Ok(Flow::Break);
                }
            }
            SubAction::Call { op, params, into } => {
                let p = substitute_value(params, &ctx.args, &self.store);
                let res = self.call_op(op, p).await?;
                if let Some(into) = into {
                    ctx.args.insert(into.clone(), res);
                }
            }
        }
        Ok(Flow::Continue)
    }
}

pub fn compare(left: &str, op: CompareOp, right: &str) -> bool {
    let num = || {
        Some((
            left.trim().parse::<f64>().ok()?,
            right.trim().parse::<f64>().ok()?,
        ))
    };
    let lc = left.to_lowercase();
    let rc = right.to_lowercase();
    match op {
        CompareOp::Equals => num().map(|(a, b)| a == b).unwrap_or(lc == rc),
        CompareOp::NotEquals => !compare(left, CompareOp::Equals, right),
        CompareOp::Contains => lc.contains(&rc),
        CompareOp::NotContains => !lc.contains(&rc),
        CompareOp::StartsWith => lc.starts_with(&rc),
        CompareOp::EndsWith => lc.ends_with(&rc),
        CompareOp::GreaterThan => num().map(|(a, b)| a > b).unwrap_or(false),
        CompareOp::GreaterOrEqual => num().map(|(a, b)| a >= b).unwrap_or(false),
        CompareOp::LessThan => num().map(|(a, b)| a < b).unwrap_or(false),
        CompareOp::LessOrEqual => num().map(|(a, b)| a <= b).unwrap_or(false),
        CompareOp::IsEmpty => left.trim().is_empty(),
        CompareOp::IsNotEmpty => !left.trim().is_empty(),
        CompareOp::Regex => simple_regex(left, right),
    }
}

/// Sehr kleine Mustersuche ohne Regex-Crate: `*` = beliebig viele Zeichen, `?` = ein Zeichen.
fn simple_regex(text: &str, pattern: &str) -> bool {
    fn m(t: &[char], p: &[char]) -> bool {
        match (p.first(), t.first()) {
            (None, None) => true,
            (Some('*'), _) => m(t, &p[1..]) || (!t.is_empty() && m(&t[1..], p)),
            (Some('?'), Some(_)) => m(&t[1..], &p[1..]),
            (Some(a), Some(b)) if a.to_lowercase().eq(b.to_lowercase()) => m(&t[1..], &p[1..]),
            _ => false,
        }
    }
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    m(&t, &p)
}

fn str_param(p: &Value, key: &str) -> Result<String> {
    p.get(key)
        .map(value_to_text)
        .ok_or_else(|| anyhow!("Parameter „{key}“ fehlt"))
}

/// Eingebaute Funktionen, die Sub-Action `call`, Skripte und die API nutzen können.
pub(crate) fn register_core_ops(core: &CoreRef) {
    crate::files::register_file_ops(core);
    crate::sound::register_sound_ops(core);
    core.register_op(
        "core.broadcastJson",
        "JSON an WebSocket-Clients senden (General.Custom). {json}",
        |c, p| async move {
            let json = match p.get("json") {
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
                None => bail!("Parameter „json“ fehlt"),
            };
            c.broadcast_json(&json);
            Ok(Value::Null)
        },
    );
    core.register_op(
        "core.log",
        "Ins Log schreiben. {message, level?}",
        |_, p| async move {
            let msg = str_param(&p, "message")?;
            match p.get("level").and_then(|l| l.as_str()).unwrap_or("info") {
                "error" => tracing::error!(target: "action", "{msg}"),
                "warn" => tracing::warn!(target: "action", "{msg}"),
                "debug" | "verbose" => tracing::debug!(target: "action", "{msg}"),
                _ => tracing::info!(target: "action", "{msg}"),
            }
            Ok(Value::Null)
        },
    );
    core.register_op(
        "core.runAction",
        "Action starten. {action, args?, wait?}",
        |c, p| async move {
            let name = str_param(&p, "action")?;
            let args = p
                .get("args")
                .and_then(|a| a.as_object())
                .cloned()
                .unwrap_or_default();
            let wait = p.get("wait").and_then(|w| w.as_bool()).unwrap_or(false);
            let out = c.run_action(&name, args, wait).await?;
            Ok(out.map(Value::Object).unwrap_or(Value::Null))
        },
    );
    core.register_op(
        "core.getGlobal",
        "Globale Variable lesen. {name, persisted?}",
        |c, p| async move {
            let persisted = p.get("persisted").and_then(|v| v.as_bool()).unwrap_or(true);
            Ok(c.store
                .get_global(&str_param(&p, "name")?, persisted)
                .unwrap_or(Value::Null))
        },
    );
    core.register_op(
        "core.setGlobal",
        "Globale Variable setzen. {name, value, persisted?}",
        |c, p| async move {
            let persisted = p.get("persisted").and_then(|v| v.as_bool()).unwrap_or(true);
            c.store.set_global(
                &str_param(&p, "name")?,
                p.get("value").cloned().unwrap_or(Value::Null),
                persisted,
            )?;
            Ok(Value::Null)
        },
    );
    core.register_op(
        "core.unsetGlobal",
        "Globale Variable löschen. {name, persisted?}",
        |c, p| async move {
            let persisted = p.get("persisted").and_then(|v| v.as_bool()).unwrap_or(true);
            c.store.unset_global(&str_param(&p, "name")?, persisted)?;
            Ok(Value::Null)
        },
    );
    core.register_op(
        "core.emit",
        "Eigenes Ereignis auslösen (Custom Event Trigger). {source?, type, args?}",
        |c, p| async move {
            let source = p
                .get("source")
                .map(value_to_text)
                .unwrap_or_else(|| "Custom".into());
            let kind = str_param(&p, "type")?;
            let args = p
                .get("args")
                .and_then(|a| a.as_object())
                .cloned()
                .unwrap_or_default();
            c.bus.publish(Event::new(&source, &kind, args));
            Ok(Value::Null)
        },
    );
    core.register_op(
        "core.fetchUrl",
        "URL abrufen. {url, method?, body?, headers?}",
        |c, p| async move {
            let url = str_param(&p, "url")?;
            let method = p
                .get("method")
                .map(value_to_text)
                .unwrap_or_else(|| "GET".into());
            let mut req = c.http.request(
                method.parse().map_err(|_| anyhow!("Methode {method}"))?,
                url,
            );
            if let Some(Value::Object(h)) = p.get("headers") {
                for (k, v) in h {
                    req = req.header(k, value_to_text(v));
                }
            }
            if let Some(body) = p.get("body") {
                req = match body {
                    Value::String(s) => req.body(s.clone()),
                    other => req.json(other),
                };
            }
            let resp = req.send().await?;
            let status = resp.status().as_u16();
            let text = resp.text().await?;
            Ok(json!({ "status": status, "body": text }))
        },
    );
    core.register_op("core.wait", "Warten. {ms}", |_, p| async move {
        let ms = p.get("ms").and_then(|v| v.as_u64()).unwrap_or(0);
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
        Ok(Value::Null)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::{Config, Core, Store, args};

    fn test_core() -> CoreRef {
        let mut cfg = Config::from_env();
        cfg.files_dir = std::env::temp_dir().join(format!("sbtest-{}", uuid::Uuid::new_v4()));
        Core::new(cfg, Store::in_memory().unwrap())
    }

    #[test]
    fn compare_works() {
        assert!(compare("10", CompareOp::GreaterThan, "9"));
        assert!(compare("Hallo", CompareOp::Equals, "hallo"));
        assert!(compare("!so areadox", CompareOp::Regex, "!so *"));
        assert!(!compare("abc", CompareOp::GreaterThan, "1"));
    }

    #[tokio::test]
    async fn runs_logic_and_globals() {
        let core = test_core();
        let action: Action = serde_json::from_value(json!({
            "name": "Test",
            "subActions": [
                { "type": "setArgument", "name": "zahl", "value": "0" },
                { "type": "setGlobal", "name": "g", "value": "x" },
                { "type": "while", "left": "%zahl%", "op": "lessThan", "right": "3", "body": [
                    { "type": "call", "op": "core.getGlobal", "params": { "name": "g" }, "into": "gv" },
                    { "type": "setGlobal", "name": "g", "value": "%gv%x" },
                    { "type": "randomNumber", "min": 1, "max": 1, "into": "eins" },
                    { "type": "if", "left": "%zahl%", "op": "equals", "right": "0",
                      "then": [ { "type": "setArgument", "name": "zahl", "value": "1" } ],
                      "else": [ { "type": "setArgument", "name": "zahl", "value": "3" } ] }
                ]},
                { "type": "break" },
                { "type": "setArgument", "name": "nie", "value": "1" }
            ]
        }))
        .unwrap();
        let out = core.execute(action, Args::new(), 0).await.unwrap();
        assert_eq!(out["zahl"], json!("3"));
        assert!(out.get("nie").is_none());
        assert_eq!(core.store.get_global("g", true), Some(json!("xxx")));
    }

    #[tokio::test]
    async fn trigger_and_queue() {
        let core = test_core();
        let action: Action = serde_json::from_value(json!({
            "name": "Follow-Danke",
            "queue": "alerts",
            "triggers": [ { "type": "Twitch.Follow" } ],
            "subActions": [ { "type": "setGlobal", "name": "letzter", "value": "%user%", "persisted": false } ]
        }))
        .unwrap();
        core.store.put_action(&action).unwrap();
        spawn(core.clone());
        core.bus
            .publish(Event::new("Twitch", "Follow", args! { "user" => "Neu" }));
        for _ in 0..50 {
            if core.store.get_global("letzter", false).is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(core.store.get_global("letzter", false), Some(json!("Neu")));
    }

    #[tokio::test]
    async fn files_stay_in_folder() {
        let core = test_core();
        core.write_bytes("a/b.txt", b"hallo", false).await.unwrap();
        assert_eq!(
            core.read_text("a/b.txt").await.unwrap().as_deref(),
            Some("hallo")
        );
        assert!(core.read_text("../geheim").await.is_err());
        assert_eq!(
            core.list_files("a", &["txt".into()]).await.unwrap(),
            vec!["b.txt".to_string()]
        );
    }
}
