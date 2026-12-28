//! Action-Engine: Trigger auswerten, Warteschlangen, Sub-Actions ausführen.

use crate::CoreRef;
use crate::event::{Args, Event};
use crate::gemeinsam::Was;
use crate::model::{Action, CompareOp, SubAction, SubActionEntry, Trigger};
use crate::util::{MAX_ABRUF, begrenzt_text, value_to_text};
use crate::vars::{substitute, substitute_json, substitute_url, substitute_value};
use anyhow::{Context, Result, anyhow, bail};
use parking_lot::Mutex;
use rand::Rng;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{Notify, mpsc, oneshot};

const MAX_DEPTH: u32 = 16;
const HISTORY: usize = 300;

/// Auftrag für eine Warteschlange.
pub struct Job {
    action: Action,
    args: Args,
    depth: u32,
    done: Option<oneshot::Sender<Result<Args>>>,
    /// Nummer in der Warteschlange und Stand von „leeren“ beim Einreihen
    nr: u64,
    epoch: u64,
}

/// Zustand einer Warteschlange (für Anzeige und Steuerung).
#[derive(Default)]
pub struct QueueInfo {
    waiting: VecDeque<(u64, String)>,
    running: Option<(String, Instant)>,
    paused: bool,
    done: u64,
    epoch: u64,
    next_nr: u64,
}

pub struct QueueHandle {
    tx: mpsc::UnboundedSender<Job>,
    info: Arc<Mutex<QueueInfo>>,
    resume: Arc<Notify>,
}

/// Ein Lauf einer Action (Verlauf).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    pub action: String,
    pub action_id: String,
    /// auslösendes Ereignis, z. B. `Twitch.Follow`, sonst „manuell“
    pub source: String,
    pub user: String,
    pub queue: String,
    pub started: String,
    pub duration_ms: u64,
    pub ok: bool,
    /// false = mit „Action beenden“ oder `return false` vorzeitig beendet
    pub completed: bool,
    pub error: String,
    pub depth: u32,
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
    crate::module_ops::spawn(core.clone());
    let mut rx = core.bus.subscribe();
    let c = core.clone();
    c.spawn_task(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if ev.is_chat() {
                        if ev.darf(Was::Befehle) {
                            core.check_commands(&ev);
                        }
                        if !ev.fremd() {
                            core.chat_vergleichen(&ev);
                        }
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

pub(crate) fn trigger_matches(t: &Trigger, ev: &Event) -> bool {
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
        filter_passt(&value_to_text(want), &have)
    })
}

/// Passt ein Wert zur Bedingung eines Triggers?
pub(crate) fn filter_passt(want: &str, have: &str) -> bool {
    // „re:…“ = regulärer Ausdruck (ohne Groß-/Kleinschreibung), z. B. „re:^!“ für Befehle
    if let Some(muster) = want.strip_prefix("re:") {
        return regex::RegexBuilder::new(muster)
            .case_insensitive(true)
            .build()
            .is_ok_and(|r| r.is_match(have));
    }
    // „zahl:5-100“, „zahl:5-“ oder „zahl:-100“ = Zahlenbereich (Grenzen eingeschlossen)
    if let Some(bereich) = want.strip_prefix("zahl:") {
        let (von, bis) = bereich.split_once('-').unwrap_or((bereich, bereich));
        let Ok(x) = have.trim().parse::<f64>() else {
            return false;
        };
        let ok_von = von.trim().parse::<f64>().map_or(true, |v| x >= v);
        let ok_bis = bis.trim().parse::<f64>().map_or(true, |b| x <= b);
        return ok_von && ok_bis;
    }
    want.eq_ignore_ascii_case(have)
}

impl crate::Core {
    /// Alle Actions starten, deren Trigger zum Ereignis passt.
    pub fn handle_event(self: &Arc<Self>, ev: &Event) {
        // Broadcasts lösen keine Actions aus (sonst Endlosschleifen)
        if ev.source == "General" && ev.kind == "Custom" {
            return;
        }
        if !ev.darf_wirken() {
            return;
        }
        let actions = self.store.actions();
        let ereignis = self.doppelt.ereignis(ev);
        for action in actions.iter().filter(|a| a.enabled) {
            if let Some(t) = action.triggers.iter().find(|t| trigger_matches(t, ev)) {
                let mut args = ev.args.clone();
                args.insert("__source".into(), json!(ev.name()));
                args.insert("__ereignis".into(), json!(ereignis));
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
        let mut job = Job {
            action,
            args,
            depth,
            done,
            nr: 0,
            epoch: 0,
        };
        match job
            .action
            .queue
            .clone()
            .map(|q| q.trim().to_string())
            .filter(|q| !q.is_empty())
        {
            None => {
                let core = self.clone();
                tokio::spawn(async move { core.run_job(job).await });
            }
            Some(q) => {
                let mut queues = self.queues.lock();
                let h = self.queue_handle(&mut queues, &q);
                {
                    let mut info = h.info.lock();
                    info.next_nr += 1;
                    job.nr = info.next_nr;
                    job.epoch = info.epoch;
                    info.waiting.push_back((job.nr, job.action.name.clone()));
                }
                let _ = h.tx.send(job);
            }
        }
    }

    /// Warteschlange holen oder anlegen (mit eigener Aufgabe, die die Jobs nacheinander abarbeitet).
    fn queue_handle<'a>(
        self: &Arc<Self>,
        queues: &'a mut std::collections::HashMap<String, QueueHandle>,
        q: &str,
    ) -> &'a QueueHandle {
        queues.entry(q.to_string()).or_insert_with(|| {
            let (tx, mut rx) = mpsc::unbounded_channel::<Job>();
            let info = Arc::new(Mutex::new(QueueInfo::default()));
            let resume = Arc::new(Notify::new());
            let core = self.clone();
            let (i2, r2) = (info.clone(), resume.clone());
            self.spawn_task(async move {
                while let Some(job) = rx.recv().await {
                    // pausiert: warten, bis es weitergeht
                    loop {
                        let n = r2.notified();
                        if !i2.lock().paused {
                            break;
                        }
                        n.await;
                    }
                    let skip = {
                        let mut info = i2.lock();
                        info.waiting.retain(|(nr, _)| *nr != job.nr);
                        let skip = job.epoch < info.epoch;
                        if !skip {
                            info.running = Some((job.action.name.clone(), Instant::now()));
                        }
                        skip
                    };
                    if skip {
                        if let Some(done) = job.done {
                            let _ = done.send(Err(anyhow!("Warteschlange wurde geleert")));
                        }
                        continue;
                    }
                    core.run_job(job).await;
                    let mut info = i2.lock();
                    info.running = None;
                    info.done += 1;
                }
            });
            tracing::info!("Warteschlange „{q}“ gestartet");
            QueueHandle { tx, info, resume }
        })
    }

    /// Alle Warteschlangen (auch die, die in Actions eingetragen, aber noch nie gelaufen sind).
    pub fn queues_status(&self) -> Value {
        let mut names: std::collections::BTreeSet<String> = self
            .store
            .actions()
            .iter()
            .filter_map(|a| a.queue.as_ref().map(|q| q.trim().to_string()))
            .filter(|q| !q.is_empty())
            .collect();
        let queues = self.queues.lock();
        names.extend(queues.keys().cloned());
        let list: Vec<Value> = names
            .into_iter()
            .map(|n| {
                let actions: Vec<String> = self
                    .store
                    .actions()
                    .iter()
                    .filter(|a| a.queue.as_deref().map(str::trim) == Some(n.as_str()))
                    .map(|a| a.name.clone())
                    .collect();
                match queues.get(&n) {
                    Some(h) => {
                        let i = h.info.lock();
                        json!({ "name": n, "actions": actions, "paused": i.paused, "done": i.done,
                            "waiting": i.waiting.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
                            "running": i.running.as_ref().map(|(a, t)| json!({ "action": a, "seconds": t.elapsed().as_secs() })) })
                    }
                    None => json!({ "name": n, "actions": actions, "paused": false, "done": 0, "waiting": [], "running": null }),
                }
            })
            .collect();
        Value::Array(list)
    }

    /// Warteschlange pausieren (`None` = alle).
    pub fn queue_pause(self: &Arc<Self>, name: Option<&str>, paused: bool) -> usize {
        let mut queues = self.queues.lock();
        let names: Vec<String> = match name {
            Some(n) => vec![n.trim().to_string()],
            None => {
                let mut v: Vec<String> = queues.keys().cloned().collect();
                for a in self.store.actions().iter() {
                    if let Some(q) = a
                        .queue
                        .as_ref()
                        .map(|q| q.trim().to_string())
                        .filter(|q| !q.is_empty())
                        && !v.contains(&q)
                    {
                        v.push(q);
                    }
                }
                v
            }
        };
        for n in &names {
            let h = self.queue_handle(&mut queues, n);
            h.info.lock().paused = paused;
            if !paused {
                h.resume.notify_waiters();
            }
        }
        names.len()
    }

    /// Wartende Aufträge einer Warteschlange verwerfen (die laufende Action läuft zu Ende).
    pub fn queue_clear(&self, name: &str) -> usize {
        let queues = self.queues.lock();
        let Some(h) = queues.get(name.trim()) else {
            return 0;
        };
        let mut i = h.info.lock();
        let n = i.waiting.len();
        i.epoch += 1;
        i.waiting.clear();
        n
    }

    pub fn history(&self) -> Vec<RunRecord> {
        self.history.lock().iter().cloned().collect()
    }

    pub fn history_clear(&self) {
        self.history.lock().clear();
    }

    /// Bedingung für Wenn/Schleife. Ein einzelner, unbekannter Platzhalter wie `%x%` gilt als leer.
    fn condition(&self, left: &str, op: CompareOp, right: &str, ctx: &RunCtx) -> bool {
        if matches!(op, CompareOp::Exists | CompareOp::NotExists) {
            let name = left.trim().trim_matches('%');
            let has = ctx.args.get(name).is_some_and(|v| !v.is_null());
            return has == (op == CompareOp::Exists);
        }
        let text = |t: &str| {
            let out = substitute(t, &ctx.args, &self.store);
            let tt = t.trim();
            if out.trim() == tt
                && tt.len() > 2
                && tt.starts_with('%')
                && tt.ends_with('%')
                && !tt[1..tt.len() - 1].contains('%')
            {
                String::new()
            } else {
                out
            }
        };
        compare(&text(left), op, &text(right))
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
        tracing::debug!("Action „{}“ startet", action.name);
        let text = |k: &str| args.get(k).map(value_to_text).unwrap_or_default();
        let mut rec = RunRecord {
            action: action.name.clone(),
            action_id: action.id.to_string(),
            source: Some(text("__source"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "manuell".into()),
            user: text("user"),
            queue: action.queue.clone().unwrap_or_default(),
            started: chrono::Utc::now().to_rfc3339(),
            duration_ms: 0,
            ok: true,
            completed: true,
            error: String::new(),
            depth,
        };
        let t0 = Instant::now();
        let mut ctx = RunCtx {
            args,
            depth,
            action_name: action.name.clone(),
        };
        let res = self.run_list(&action.sub_actions, &mut ctx).await;
        rec.duration_ms = t0.elapsed().as_millis() as u64;
        match &res {
            Ok(flow) => rec.completed = *flow == Flow::Continue,
            Err(e) => {
                rec.ok = false;
                rec.error = format!("{e:#}");
            }
        }
        {
            let mut h = self.history.lock();
            h.push_front(rec);
            h.truncate(HISTORY);
        }
        res?;
        Ok(ctx.args)
    }

    fn run_list<'a>(
        self: &'a Arc<Self>,
        list: &'a [SubActionEntry],
        ctx: &'a mut RunCtx,
    ) -> Pin<Box<dyn Future<Output = Result<Flow>> + Send + 'a>> {
        Box::pin(async move {
            for (i, entry) in list.iter().enumerate().filter(|(_, e)| e.enabled) {
                let flow = self.run_one(&entry.action, ctx).await.with_context(|| {
                    format!("Schritt {} ({})", i + 1, step_label(&entry.action))
                })?;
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
                let ok = self.condition(left, *op, right, ctx);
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
                while self.condition(left, *op, right, ctx) {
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
                let url = substitute_url(url, &ctx.args, &self.store);
                self.url_erlaubt(&url)?;
                let r = self.http.get(url).send().await?;
                let text = begrenzt_text(r, MAX_ABRUF).await?;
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
            SubAction::BroadcastJson { json } => {
                self.broadcast_json(&substitute_json(json, &ctx.args, &self.store))
            }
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
            SubAction::Random { body } => {
                let on: Vec<&SubActionEntry> = body.iter().filter(|e| e.enabled).collect();
                if !on.is_empty() {
                    let pick = on[rand::rng().random_range(0..on.len())];
                    let one = std::slice::from_ref(pick);
                    return self.run_list(one, ctx).await;
                }
            }
            SubAction::Call { op, params, into } => {
                let mut p = substitute_value(params, &ctx.args, &self.store);
                let op = antwort_op(op, &ctx.args);
                if op == "discord.send"
                    && p.get("everyone").is_none()
                    && crate::vars::pingt_alle(&params.to_string())
                {
                    p["everyone"] = Value::Bool(true);
                }
                if op.ends_with(".sendMessage") || op == "twitch.announce" {
                    p["__von"] = crate::doppelt::von(&ctx.args);
                }
                let res = self.call_op_action(op, p).await?;
                if let Some(into) = into {
                    ctx.args.insert(into.clone(), res);
                }
            }
        }
        Ok(Flow::Continue)
    }
}

/// Kam der Auslöser aus dem Chat von YouTube oder Kick, geht „Chatnachricht senden“ dorthin
/// zurück statt zu Twitch. Skripte machen dasselbe in prelude.js (`CPH.SendMessage`).
fn antwort_op<'a>(op: &'a str, args: &Args) -> &'a str {
    match args.get("chatPlattform").and_then(|v| v.as_str()) {
        Some("youtube") if op == "twitch.sendMessage" => "youtube.sendMessage",
        Some("kick") if op == "twitch.sendMessage" => "kick.sendMessage",
        _ => op,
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
        CompareOp::IsNotEmpty | CompareOp::Exists => !left.trim().is_empty(),
        CompareOp::NotExists => left.trim().is_empty(),
        CompareOp::Regex => match regex::RegexBuilder::new(right)
            .case_insensitive(true)
            .size_limit(1 << 20)
            .build()
        {
            Ok(re) => re.is_match(left),
            // kein gültiger regulärer Ausdruck: einfache Platzhalter * und ?
            Err(_) => simple_regex(left, right),
        },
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

/// Kurzname eines Schritts für Fehlermeldungen, z. B. „Funktion twitch.sendMessage“.
fn step_label(sa: &SubAction) -> String {
    match sa {
        SubAction::Call { op, .. } => format!("Funktion {op}"),
        SubAction::Script { name, .. } if !name.is_empty() => format!("Skript {name}"),
        SubAction::Script { .. } => "Skript".into(),
        SubAction::RunAction { action, .. } => format!("Action {action}"),
        other => serde_json::to_value(other)
            .ok()
            .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(String::from))
            .unwrap_or_else(|| "?".into()),
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => matches!(
            s.trim().to_lowercase().as_str(),
            "true" | "1" | "ja" | "an" | "on" | "yes"
        ),
        _ => false,
    }
}

fn str_param(p: &Value, key: &str) -> Result<String> {
    p.get(key)
        .map(value_to_text)
        .ok_or_else(|| anyhow!("Parameter „{key}“ fehlt"))
}

/// Eingebaute Funktionen, die Sub-Action `call`, Skripte und die API nutzen können.
pub(crate) fn register_core_ops(core: &CoreRef) {
    crate::files::register_file_ops(core);
    crate::sicherungsort::register_ops(core);
    crate::sound::register_sound_ops(core);
    crate::dashboard::register(core);
    crate::fernsteuerung::register(core);
    crate::giveawaypreise::register(core);
    crate::tooleinstellungen::register(core);
    crate::overlay_ops::register(core);
    crate::module_ops::register(core);
    crate::doppelt::register(core);
    crate::gemeinsam::register(core);
    core.register_op(
        "core.setActionEnabled",
        "Action ein- oder ausschalten. {action, enabled}",
        |c, p| async move {
            let name = str_param(&p, "action")?;
            let mut a = c
                .store
                .find_action(&name)
                .ok_or_else(|| anyhow!("Action nicht gefunden: {name}"))?;
            a.enabled = p.get("enabled").map(truthy).unwrap_or(true);
            c.store.put_action(&a)?;
            Ok(json!(a.enabled))
        },
    );
    core.register_op(
        "core.setCommandEnabled",
        "Chatbefehl ein- oder ausschalten. {command (Name, ID oder !befehl), enabled}",
        |c, p| async move {
            let name = str_param(&p, "command")?;
            let mut cmd = c
                .store
                .commands()
                .iter()
                .find(|x| {
                    x.id.to_string() == name
                        || x.name.eq_ignore_ascii_case(&name)
                        || x.commands.iter().any(|k| k.eq_ignore_ascii_case(&name))
                })
                .cloned()
                .ok_or_else(|| anyhow!("Befehl nicht gefunden: {name}"))?;
            cmd.enabled = p.get("enabled").map(truthy).unwrap_or(true);
            c.store.put_command(&cmd)?;
            Ok(json!(cmd.enabled))
        },
    );
    core.register_op(
        "core.setTimerEnabled",
        "Timer ein- oder ausschalten. {timer, enabled}",
        |c, p| async move {
            let name = str_param(&p, "timer")?;
            let mut t = c
                .store
                .timers()
                .iter()
                .find(|x| x.id.to_string() == name || x.name.eq_ignore_ascii_case(&name))
                .cloned()
                .ok_or_else(|| anyhow!("Timer nicht gefunden: {name}"))?;
            t.enabled = p.get("enabled").map(truthy).unwrap_or(true);
            c.store.put_timer(&t)?;
            Ok(json!(t.enabled))
        },
    );
    core.register_op(
        "core.actionExists",
        "Gibt es diese Action? {action}",
        |c, p| async move {
            Ok(json!(
                c.store.find_action(&str_param(&p, "action")?).is_some()
            ))
        },
    );
    core.register_op(
        "core.queues",
        "Warteschlangen mit laufender und wartenden Actions.",
        |c, _| async move { Ok(c.queues_status()) },
    );
    core.register_op(
        "core.queuePause",
        "Warteschlange anhalten (wartende Actions bleiben stehen). {queue? (leer = alle)}",
        |c, p| async move {
            let q = p
                .get("queue")
                .map(value_to_text)
                .filter(|q| !q.trim().is_empty());
            Ok(json!(c.queue_pause(q.as_deref(), true)))
        },
    );
    core.register_op(
        "core.queueResume",
        "Angehaltene Warteschlange fortsetzen. {queue? (leer = alle), clear?}",
        |c, p| async move {
            let q = p
                .get("queue")
                .map(value_to_text)
                .filter(|q| !q.trim().is_empty());
            if p.get("clear").map(truthy).unwrap_or(false)
                && let Some(q) = &q
            {
                c.queue_clear(q);
            }
            Ok(json!(c.queue_pause(q.as_deref(), false)))
        },
    );
    core.register_op(
        "core.queueClear",
        "Wartende Actions einer Warteschlange verwerfen. {queue}",
        |c, p| async move { Ok(json!(c.queue_clear(&str_param(&p, "queue")?))) },
    );
    core.register_op(
        "core.history",
        "Letzte Action-Läufe. {limit?, action?, errors? (nur Fehler)}",
        |c, p| async move {
            let limit = p.get("limit").and_then(|v| v.as_u64()).unwrap_or(100) as usize;
            let action = p
                .get("action")
                .map(value_to_text)
                .unwrap_or_default()
                .to_lowercase();
            let errors = p.get("errors").map(truthy).unwrap_or(false);
            let list: Vec<RunRecord> = c
                .history()
                .into_iter()
                .filter(|r| {
                    action.is_empty() || r.action.to_lowercase() == action || r.action_id == action
                })
                .filter(|r| !errors || !r.ok)
                .take(limit)
                .collect();
            Ok(json!(list))
        },
    );
    core.register_op("core.historyClear", "Verlauf leeren.", |c, _| async move {
        c.history_clear();
        Ok(Value::Null)
    });
    core.register_op(
        "core.backupNow",
        "Sicherung der Datenbank jetzt anlegen.",
        |c, _| async move {
            let name = c.backup_now().await?;
            Ok(json!(name))
        },
    );
    core.register_op(
        "core.backups",
        "Vorhandene automatische Sicherungen.",
        |c, _| async move { Ok(json!(c.list_backups())) },
    );
    core.register_op(
        "tools.liste",
        "Eigene Streamer-Tools mit Downloads und Hinweis auf Updates. {neu?, nurGemeldete?}",
        |c, p| async move {
            c.tools_liste(p["neu"] == true, p["nurGemeldete"] == true)
                .await
        },
    );
    core.register_op(
        "tools.melden",
        "Installierte Version eines eigenen Tools melden. {tool, version}",
        |c, p| async move {
            c.merke_tool_version(
                p["tool"].as_str().unwrap_or(""),
                p["version"].as_str().unwrap_or(""),
            );
            Ok(Value::Null)
        },
    );
    core.register_op(
        "core.codeTriggers",
        "Bekannte Code-Trigger-Namen (von Programmen wie dem Giveaway-Tool).",
        |c, _p| async move { Ok(json!(c.code_trigger())) },
    );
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
            c.url_erlaubt(&url)?;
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
            let text = begrenzt_text(resp, MAX_ABRUF).await?;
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
pub(crate) mod tests {
    use super::*;
    use crate::model::*;
    use crate::{Config, Core, Store, args};

    #[test]
    fn zahlenbereich_filter() {
        let t = |f: &str| Trigger {
            id: uuid::Uuid::new_v4(),
            enabled: true,
            kind: "Twitch.Raid".into(),
            filter: serde_json::from_value(json!({ "viewers": f })).unwrap(),
        };
        let mut a = Args::new();
        a.insert("viewers".into(), json!(12));
        let ev = Event::new("Twitch", "Raid", a);
        assert!(trigger_matches(&t("zahl:5-"), &ev));
        assert!(trigger_matches(&t("zahl:5-12"), &ev));
        assert!(!trigger_matches(&t("zahl:13-"), &ev));
        assert!(!trigger_matches(&t("zahl:-10"), &ev));
    }

    pub(crate) fn test_core() -> CoreRef {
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
