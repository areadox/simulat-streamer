//! Skripte in JavaScript (QuickJS) mit einem `CPH`-Objekt wie bei Streamer.bot.
//!
//! Ein Skript kann `function execute() { ... return true; }` definieren (wie in
//! Streamer.bot) oder einfach Code von oben nach unten ausführen. `return false`
//! in `execute` beendet die Action. Die Argumente stehen in `args`.

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use rquickjs::{Context, Function, Runtime};
use sb_core::{Args, CoreRef, ScriptRunner};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const PRELUDE: &str = include_str!("prelude.js");

pub struct JsRunner {
    pub timeout: Duration,
    pub memory_limit: usize,
}

impl Default for JsRunner {
    fn default() -> Self {
        JsRunner {
            timeout: Duration::from_secs(60),
            memory_limit: 128 * 1024 * 1024,
        }
    }
}

#[async_trait]
impl ScriptRunner for JsRunner {
    async fn run(&self, core: CoreRef, name: &str, code: &str, args: Args) -> Result<(bool, Args)> {
        let handle = tokio::runtime::Handle::current();
        let (name, code) = (name.to_string(), code.to_string());
        let (timeout, mem) = (self.timeout, self.memory_limit);
        tokio::task::spawn_blocking(move || {
            run_blocking(handle, core, &name, &code, args, timeout, mem)
        })
        .await?
    }
}

fn run_blocking(
    handle: tokio::runtime::Handle,
    core: CoreRef,
    name: &str,
    code: &str,
    args: Args,
    timeout: Duration,
    memory_limit: usize,
) -> Result<(bool, Args)> {
    let rt = Runtime::new()?;
    rt.set_memory_limit(memory_limit);
    let deadline = Instant::now() + timeout;
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    let ctx = Context::full(&rt)?;

    ctx.with(|ctx| -> Result<(bool, Args)> {
        let fail = |e: rquickjs::Error| -> anyhow::Error {
            if matches!(e, rquickjs::Error::Exception) {
                let ex = ctx.catch();
                if let Some(ex) = ex.as_exception() {
                    let msg = ex.message().unwrap_or_default();
                    let stack = ex.stack().unwrap_or_default();
                    return anyhow!("Skriptfehler: {msg}\n{stack}");
                }
                if Instant::now() > deadline {
                    return anyhow!("Skript nach {} s abgebrochen", timeout.as_secs());
                }
                return anyhow!("Skriptfehler: {ex:?}");
            }
            anyhow!("Skriptfehler: {e}")
        };

        let g = ctx.globals();
        let core2 = core.clone();
        let call = Function::new(ctx.clone(), move |op: String, params: String| -> String {
            let params: Value = serde_json::from_str(&params).unwrap_or(Value::Null);
            match handle.block_on(core2.call_op(&op, params)) {
                Ok(v) => json!({ "value": v }).to_string(),
                Err(e) => json!({ "__error": format!("{op}: {e:#}") }).to_string(),
            }
        })
        .map_err(fail)?;
        g.set("__sb_call", call).map_err(fail)?;
        g.set("__sb_name", name.to_string()).map_err(fail)?;
        let args_json = serde_json::to_string(&args)?;
        ctx.eval::<(), _>(format!("globalThis.args = {args_json};")).map_err(fail)?;
        ctx.eval::<(), _>(PRELUDE).map_err(fail)?;
        ctx.eval::<(), _>(code).map_err(fail)?;
        let out: String = ctx
            .eval(
                "(function () {
                    const r = (typeof execute === 'function') ? execute() : undefined;
                    return JSON.stringify({ ok: r !== false, args: (typeof args === 'object' && args) ? args : {} });
                })()",
            )
            .map_err(fail)?;
        let v: Value = serde_json::from_str(&out)?;
        let ok = v["ok"].as_bool().unwrap_or(true);
        let args = v["args"].as_object().cloned().unwrap_or_default();
        Ok((ok, args))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_core::{Config, Core, Store, args};
    use std::sync::Arc;

    fn core() -> CoreRef {
        let mut cfg = Config::from_env();
        cfg.files_dir = std::env::temp_dir().join(format!("sbjs-{}", std::process::id()));
        let c = Core::new(cfg, Store::in_memory().unwrap());
        c.set_script_runner(Arc::new(JsRunner::default()));
        c
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn execute_and_cph() {
        let c = core();
        let mut rx = c.bus.subscribe();
        let code = r#"
            function execute() {
                CPH.SetGlobalVar('zaehler', (CPH.GetGlobalVar('zaehler') || 0) + 1);
                CPH.SetArgument('gruss', 'Hallo ' + args.user);
                CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'test', user: args.user }));
                CPH.WriteFile('t/x.txt', 'inhalt');
                return CPH.ReadFile('t/x.txt') === 'inhalt';
            }"#;
        let (ok, out) = JsRunner::default()
            .run(c.clone(), "Test", code, args! { "user" => "Thomas" })
            .await
            .unwrap();
        assert!(ok);
        assert_eq!(out["gruss"], json!("Hallo Thomas"));
        assert_eq!(c.store.get_global("zaehler", true), Some(json!(1)));
        let ev = rx.recv().await.unwrap();
        assert_eq!(ev.name(), "General.Custom");
        assert_eq!(ev.data["areadox"], json!("test"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn errors_and_timeouts() {
        let c = core();
        let e = JsRunner::default()
            .run(c.clone(), "T", "throw new Error('kaputt')", Args::new())
            .await
            .unwrap_err();
        assert!(e.to_string().contains("kaputt"), "{e}");
        let e = JsRunner::default()
            .run(c.clone(), "T", "CPH.SendMessage('x')", Args::new())
            .await
            .unwrap_err();
        assert!(e.to_string().contains("twitch.sendMessage"), "{e}");
        let r = JsRunner {
            timeout: Duration::from_millis(200),
            ..Default::default()
        };
        let e = r
            .run(c.clone(), "T", "while(true){}", Args::new())
            .await
            .unwrap_err();
        assert!(
            e.to_string().contains("abgebrochen") || e.to_string().contains("interrupted"),
            "{e}"
        );
        let (ok, _) = JsRunner::default()
            .run(c, "T", "function execute(){ return false; }", Args::new())
            .await
            .unwrap();
        assert!(!ok);
    }
}
