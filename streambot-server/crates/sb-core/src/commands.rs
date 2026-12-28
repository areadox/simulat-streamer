//! Chatbefehle: erkennt `!befehl` in Chatnachrichten und löst `Command.Triggered` aus.
//!
//! Erwartet in den Argumenten der Chatnachricht: `message`, `userName`,
//! `isBroadcaster`, `isModerator`, `isVip`, `isSubscribed`.

use crate::event::{Args, Event};
use crate::model::{Command, CommandMode, Permission};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn flag(args: &Args, key: &str) -> bool {
    matches!(args.get(key), Some(Value::Bool(true)))
}

/// Rolle des Schreibers einer Chatnachricht
pub fn user_level(args: &Args) -> Permission {
    if flag(args, "isBroadcaster") {
        Permission::Broadcaster
    } else if flag(args, "isModerator") {
        Permission::Moderator
    } else if flag(args, "isVip") {
        Permission::Vip
    } else if flag(args, "isSubscribed") {
        Permission::Subscriber
    } else {
        Permission::Everyone
    }
}

/// Prüft, ob die Nachricht den Befehl enthält. Gibt den benutzten Auslöser und
/// den Rest der Nachricht zurück.
pub fn match_command(cmd: &Command, message: &str) -> Option<(String, String)> {
    let msg = message.trim();
    let norm = |s: &str| {
        if cmd.case_sensitive {
            s.to_string()
        } else {
            s.to_lowercase()
        }
    };
    let nmsg = norm(msg);
    for trig in cmd
        .commands
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
    {
        let nt = norm(trig);
        match cmd.mode {
            CommandMode::Exact if nmsg == nt => return Some((trig.to_string(), String::new())),
            CommandMode::StartsWith => {
                if nmsg == nt {
                    return Some((trig.to_string(), String::new()));
                }
                if nmsg.starts_with(&nt) && msg[nt.len()..].starts_with(char::is_whitespace) {
                    return Some((trig.to_string(), msg[nt.len()..].trim().to_string()));
                }
            }
            CommandMode::Anywhere if nmsg.contains(&nt) => {
                return Some((trig.to_string(), msg.to_string()));
            }
            _ => {}
        }
    }
    None
}

impl crate::Core {
    pub fn check_commands(&self, ev: &Event) {
        if ev.is_echo() {
            return;
        }
        let message = match ev.args.get("message") {
            Some(Value::String(s)) => s.clone(),
            _ => return,
        };
        let user = ev
            .args
            .get("userName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        let level = user_level(&ev.args);
        let plattform = ev.source.to_lowercase();
        for cmd in self
            .store
            .commands()
            .iter()
            .filter(|c| c.enabled && c.on_platform(&plattform))
        {
            let Some((used, rest)) = match_command(cmd, &message) else {
                continue;
            };
            if level < cmd.permission {
                tracing::debug!("Befehl {} für {user} nicht erlaubt", cmd.name);
                continue;
            }
            let skip_cd = cmd.broadcaster_ignores_cooldown && level == Permission::Broadcaster;
            if !skip_cd && !self.take_cooldown(cmd, &user) {
                tracing::debug!("Befehl {} im Cooldown", cmd.name);
                continue;
            }
            let mut args = ev.args.clone();
            args.insert("command".into(), json!(used));
            args.insert("commandName".into(), json!(cmd.name));
            args.insert("commandId".into(), json!(cmd.id));
            args.insert("commandSource".into(), json!(ev.source));
            args.insert("rawInput".into(), json!(rest));
            args.insert("rawInputEscaped".into(), json!(rest.replace('"', "\\\"")));
            let words: Vec<&str> = rest.split_whitespace().collect();
            for (i, w) in words.iter().enumerate() {
                args.insert(format!("input{i}"), json!(w));
                args.insert(format!("inputEscaped{i}"), json!(w.replace('"', "\\\"")));
            }
            args.insert("inputCount".into(), json!(words.len()));
            self.bus
                .publish(Event::new("Command", "Triggered", args).internal());
        }
    }

    /// true = Befehl darf jetzt laufen (und der Cooldown beginnt).
    fn take_cooldown(&self, cmd: &Command, user: &str) -> bool {
        let now = Instant::now();
        let mut cds = self.cooldowns.lock();
        let g_key = (cmd.id, None);
        let u_key = (cmd.id, Some(user.to_string()));
        let busy = |key: &(uuid::Uuid, Option<String>), secs: u64| {
            secs > 0
                && cds
                    .get(key)
                    .is_some_and(|t| now.duration_since(*t) < Duration::from_secs(secs))
        };
        if busy(&g_key, cmd.global_cooldown) || busy(&u_key, cmd.user_cooldown) {
            return false;
        }
        if cds.len() > 1000 {
            // abgelaufene Einträge wegräumen, sonst wächst die Liste mit jedem Zuschauer
            let l = self.store.commands();
            cds.retain(|(id, user), t| {
                l.iter().find(|c| c.id == *id).is_some_and(|c| {
                    let secs = match user {
                        Some(_) => c.user_cooldown,
                        None => c.global_cooldown,
                    };
                    now.duration_since(*t) < Duration::from_secs(secs)
                })
            });
        }
        if cmd.global_cooldown > 0 {
            cds.insert(g_key, now);
        }
        if cmd.user_cooldown > 0 {
            cds.insert(u_key, now);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(mode: CommandMode) -> Command {
        serde_json::from_value(
            json!({ "name": "SO", "commands": ["!so", "!shoutout"], "mode": mode }),
        )
        .unwrap()
    }

    #[test]
    fn matching() {
        let c = cmd(CommandMode::StartsWith);
        assert_eq!(
            match_command(&c, "!so @Areadox"),
            Some(("!so".into(), "@Areadox".into()))
        );
        assert_eq!(match_command(&c, "!SO"), Some(("!so".into(), "".into())));
        assert_eq!(match_command(&c, "!soo x"), None);
        assert_eq!(match_command(&c, "hallo !so"), None);
        let c = cmd(CommandMode::Anywhere);
        assert!(match_command(&c, "hallo !so").is_some());
        let c = cmd(CommandMode::Exact);
        assert!(match_command(&c, "!so x").is_none());
    }
}
