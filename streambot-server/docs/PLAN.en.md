# Plan: Simulat-Streamer

[🇩🇪 Deutsch](PLAN.md) · 🇬🇧 English

As of 1 January 2027 · stages 1 and 2 implemented, stages 3 and 4 for the most part, 1.0.0 is released as the stable version

This document defines **what** is re-created, **in which order** and **how** the server is structured. At the end there are open questions that should be settled before the first code.

---

## 1. Framework

| Point | Decision |
|---|---|
| Goal | Own clone of Streamer.bot, in the long run with the full range of functions |
| Language | Rust |
| Operation | Linux VM under Proxmox, as a Docker container or systemd service |
| Use | Web interface instead of a Windows program |
| Licence | AGPL-3.0-or-later (OBS plugin: GPL-2.0-or-later) |
| Most important constraint | The overlays in this repo (alert, shoutout, promotion) keep running without changes |

## 2. What Streamer.bot can do today

According to [streamer.bot/features](https://streamer.bot/features), there are around **490 triggers, 500 sub-actions and 30 integrations**. The basic principle is simple: a **trigger** ("when this happens") starts an **action**, which works through a list of **sub-actions** ("do this") one after the other. **Arguments** flow in between (e.g. `user`, `input0`, `viewers`).

The "Status" column is as of 1 January 2027, compared with the code. ✅ is in · 🟡 partly in · ⬜ still missing. ✅ means that the functions named work, not every single Streamer.bot trigger.

### 2.1 Core

Source: [docs.streamer.bot/api/sub-actions](https://docs.streamer.bot/api/sub-actions)

| Area | Content | Status |
|---|---|---|
| Actions | Run action, switch action/group/sub-action on and off, weighting (random) | 🟡 missing: switching whole groups, weighting |
| Action queues | Queues, blocking or parallel, pause, clear, shuffle | 🟡 missing: shuffle |
| Arguments and globals | Set argument, global variables (persistent or volatile), variables per viewer | ✅ variables per viewer only in scripts |
| Logic | If/else, switch, while, break/continue, random number, get input, delay | 🟡 missing: switch, get input |
| Commands | Chat commands with aliases, cooldowns (global and per user), permissions, groups | ✅ |
| Timers | Repeating timers, cron schedules | ✅ |
| Files | Read, write, random line, file/folder monitoring (file tail, file watcher) | 🟡 missing: file/folder monitoring |
| Network | Fetch URL, send UDP | 🟡 fetch URL; missing: UDP |
| Points, quotes, groups | Viewer points with leaderboard, quotes database, user groups | ✅ |
| Signals, own events | Local signals, custom event trigger | ✅ code triggers |
| Sounds | Play sound, from folder, stop | 🟡 missing: random sound from folder |
| System | Key press, start program, Windows notification, process monitoring, clipboard | 🟡 only: detecting the running game by its open window |
| Input devices | MIDI, controllers, hotkeys, voice control | ⬜ |
| C# | Own code with access to everything via the `CPH` object | ✅ JavaScript with `CPH`, C# is translated |
| Servers | WebSocket server (requests and events), HTTP server, UDP server, WebSocket clients | 🟡 WebSocket server; actions can be started via the web API; missing: UDP, WebSocket clients |

### 2.2 Platforms

| Platform | Scope (triggers / sub-actions) | Typical functions | Status |
|---|---|---|---|
| Twitch | 131 / 106 | Chat, follows, subs, gift subs, bits, raids, channel points, polls, predictions, Hype Train, ads, shoutouts, moderation, shared chat, Guest Star | 🟡 missing: Guest Star |
| YouTube | 26 / 12 | Chat, memberships, Super Chats, stream control | 🟡 chat, memberships, Super Chats, title; missing: starting/ending the broadcast |
| Kick | 18 / 27 | Chat, follows, subs, moderation, channel info | ✅ |
| Joystick.tv | – | Tips, tip goals, subathon | ⬜ |

### 2.3 Streaming software

- [x] OBS Studio (WebSocket 5; not the old version 4)
- [ ] Meld Studio
- [ ] Streamlabs Desktop
- [ ] PolyPop

### 2.4 Further integrations

| Group | Services | Status |
|---|---|---|
| Donations and shops | StreamElements, Streamlabs, Ko-fi, Patreon, Fourthwall, TipeeeStream, Pally.gg, Throne, TreatStream, Shopify, DonorDrive, Streamloots | 🟡 StreamElements, Streamlabs, Ko-fi, plus PayPal |
| Chat and automation | Discord (webhooks), IFTTT, Crowd Control | 🟡 Discord (webhooks and own bot) |
| VTuber | VTube Studio, T.I.T.S., mtion, Streamfog | ⬜ |
| Hardware and devices | Elgato (Stream Deck, Wave Link, Camera Hub, Control Center, Studio), OBSBOT, Lumia Stream | 🟡 Stream Deck via our own plugin |
| Audio | Voicemod, Speaker.bot (text-to-speech) | 🟡 reading aloud is built in, without Speaker.bot |
| Other | HypeRate.io and Pulsoid (heart rate), pronouns API | ⬜ |

### 2.5 What the overlays in this repo really use

A look at `alert-overlay`, `shoutout-overlay` and `werbe-overlay` shows the mandatory part of the compatibility:

- **WebSocket requests:** `Authenticate` (challenge with SHA-256), `Subscribe`, `DoAction`
- **Events:** `General.Custom` and `Twitch.ChatMessage`
- **Address:** `ws://127.0.0.1:8080/` or configurable
- **C# calls:** `CPH.WebsocketBroadcastJson`, `CPH.SendMessage`, `CPH.TwitchSendShoutoutByLogin`, `CPH.TwitchGetExtendedUserInfoByLogin`, `CPH.GetGlobalVar`, `CPH.SetGlobalVar`

If exactly this works, all three overlays run.

## 3. What is different on a server

Some of the functions depend on the Windows PC and cannot run directly in a VM:

| Function | Problem in the VM | Solution |
|---|---|---|
| Playing sounds | The VM has no loudspeaker | Output sounds via an **audio browser source in OBS** (the server sends "play X" via WebSocket) |
| Key press, starting programs, clipboard, process monitoring, notifications | Need the streaming PC | Small optional **PC agent** (also Rust) that connects to the server and carries this out locally |
| MIDI, controllers, hotkeys, voice control | Devices are attached to the PC | also via the PC agent |
| Voicemod, Elgato apps, VTube Studio | Run locally on the PC | Address them directly over the home network where the app allows it, otherwise via the PC agent |
| C# code | No .NET runtime in the Rust program | Embedded scripting language with a `CPH`-like object (see 4.4) |
| Webhooks (Kick, Ko-fi, Patreon and others) | Need a publicly reachable HTTPS address | Optionally via Cloudflare Tunnel or reverse proxy; Twitch (EventSub WebSocket) does **not** need this |
| Signing in to Twitch/YouTube | No browser on the server | Device code sign-in (enter the code on phone/PC) or OAuth via the web interface |
| Security | The server is reachable on the network, not just on 127.0.0.1 | Login for the web interface, password for the WebSocket API, store tokens encrypted |

## 4. Architecture

### 4.1 Overview

```
                 ┌──────────────────────── Simulat-Streamer (Linux VM) ─────────────────────────┐
 Twitch/YouTube ─┤ Platform modules ─┐                                                           │
 Kick/Discord ───┤                   ├─► Event bus ─► Trigger matching ─► Action engine ──┐      │
 OBS ────────────┤ Integration       │      ▲                             (queues, logic, │      │
 Donation serv. ─┤ modules ──────────┘      │                              scripts)       │      │
                 │                          │                                             ▼      │
 Overlays (OBS) ◄┤ WebSocket server (Streamer.bot-compatible, :8080) ◄──── Outputs ◄──────┘      │
 Browser ───────►┤ Web interface + HTTP API (:8090)                                              │
 PC agent ◄─────►┤ Agent interface                                                               │
                 │ SQLite (settings, actions, globals, points, quotes, tokens)                   │
                 └───────────────────────────────────────────────────────────────────────────────┘
```

### 4.2 Division into crates (Cargo workspace)

| Crate | Task |
|---|---|
| `sb-core` | Common types: event, arguments, action, trigger, sub-action; event bus |
| `sb-engine` | Runs actions: queues, logic, variables, commands, cooldowns, timers, cron |
| `sb-store` | SQLite access, migrations, import/export |
| `sb-script` | Embedded scripting language and the `CPH` object |
| `sb-api` | WebSocket server (compatible), HTTP server, UDP server, serving the web interface |
| `sb-twitch`, `sb-youtube`, `sb-kick` | One platform each: sign-in, events in, actions out |
| `sb-obs` | OBS WebSocket 5 |
| `sb-integrations-*` | Further services, each small and individually switchable |
| `sb-agent` | The optional PC agent for Windows |
| `streambot` | The program itself: loads the configuration, starts everything |

Every platform and integration module implements the same interface (connect, deliver events, offer sub-actions). This way, new integrations can be added without touching the core.

### 4.3 Libraries (proposal)

| Purpose | Crate |
|---|---|
| Async runtime | `tokio` |
| HTTP, WebSocket server, web interface | `axum` |
| Database | `sqlx` with SQLite |
| Twitch (Helix, EventSub, OAuth) | `twitch_api`, `twitch_oauth2` |
| OBS | `obws` |
| HTTP client | `reqwest` |
| JSON | `serde`, `serde_json` |
| Schedules | `cron` or `tokio-cron-scheduler` |
| Logging | `tracing` |
| Scripting language | `rquickjs` (JavaScript) or `rhai` or `mlua` (Lua), see open questions |
| Packing the web interface into the binary | `rust-embed` |

### 4.4 Scripts instead of C#

C# cannot be run sensibly in Rust. Proposal: **JavaScript** via QuickJS (`rquickjs`), because the overlays are written in JavaScript anyway. Scripts get a `CPH` object with the same method names as in Streamer.bot (`CPH.SendMessage(...)`, `CPH.GetGlobalVar(...)` and so on) and the arguments as `args`. The existing C# scripts have to be translated to JavaScript once; the logic stays the same.

### 4.5 Twitch connection

- Events via **EventSub WebSocket** (no open port needed)
- Read chat via EventSub `channel.chat.message`, write via the Helix API (IRC is being scaled back by Twitch)
- Two accounts as in Streamer.bot: **broadcaster** and optionally a **bot account**
- Sign-in via device code flow or OAuth redirect through the web interface

### 4.6 Web interface

Replaces the Windows window: edit actions and sub-actions, assign triggers, commands, timers, connect accounts, live log of events, view globals. Proposal: Svelte with TypeScript, pre-built and embedded in the Rust binary, so that it is just **one file or one container**.

### 4.7 Operation in the Proxmox VM

- Docker image (fits the existing `overlay-server`) or a single binary with a systemd unit
- Data in a volume (`/data`: SQLite, sounds, logs)
- Ports: `8080` WebSocket API, the `8090` range for the web interface (agree on the exact number, `overlay-server` already uses 8090)
- In future, overlays connect to `ws://<server-ip>:8080/` instead of `127.0.0.1`; this works via the existing settings or URL parameters

## 5. Stages and order

### Stage 2: core plus first version (goal: my own overlays run) – implemented

All points below are implemented. Deviations from the original plan:
- Storage with `rusqlite` instead of `sqlx` (simpler, no async needed).
- Twitch and OBS without the crates `twitch_api` and `obws`, but directly via HTTP/WebSocket. For this there are `twitch.helix` and `obs.request` for all requests.
- Web interface initially without Svelte: simple HTML/JavaScript without a build step, actions are edited as JSON, scripts in fields of their own.
- The overlays' C# scripts are available as JavaScript in `scripts/` and can be imported with `scripts/areadox-overlays.json`.

- [x] Cargo workspace, configuration, SQLite, logging, Docker image
- [x] Event bus and action engine with the most important core sub-actions: delay, if/else, arguments, globals, log, run action, fetch URL, read/write file
- [x] Commands with cooldowns and permissions, timers
- [x] Twitch: sign-in, chat, follow, sub, gift sub, bits, raid, channel points, shoutout, user info
- [x] WebSocket server compatible with Streamer.bot: `Authenticate`, `Subscribe`, `UnSubscribe`, `DoAction`, `GetActions`, `GetEvents`, `GetInfo`, `General.Custom`, Twitch events
- [x] Scripts (JavaScript) with the `CPH` methods that the overlays need
- [x] OBS WebSocket 5: scenes, sources, filters, recording/stream
- [x] Web interface, plain at first
- [x] **Acceptance:** alert, shoutout and promotion overlays run against the new server

### Intermediate step: several users – implemented

Several streamers share one server (crate `sb-host`): separate login, separate database under `data/users/<name>/`, separate file folder, separate Twitch and OBS connections. The WebSocket server assigns overlays to the right user via their WebSocket password (or the path `/u/<name>`). An existing single-user installation becomes the admin user on first start.

### Intermediate step: overlays directly from the server (done, 18 December 2026)

- [x] The server delivers each user's files under `/o/<name>-<key>/…` and appends connection data automatically.
- [x] Install the supplied overlays with one click (incl. actions), your own files and folders by upload.
- [x] "Overlays" tab in the web interface with copyable OBS addresses.

### Stage 3: expanding the integrations

- [x] Remaining Twitch functions: polls, predictions, Hype Train, ads, moderation (19 December 2026)
- [x] Twitch: shared chat (Stream Together)
- [x] Twitch: managing channel points rewards
- [x] YouTube, Kick (24 December 2026: chat, events, shared chat overlay; `sb-multistream/src/chat.rs`)
- [x] Sounds via the audio browser source (19 December 2026, sound-overlay)
- [x] Points, quotes, user groups (19 December 2026, crate `sb-community`)
- [x] Action queues (19 December 2026: pause/resume/clear, history, random step, switching actions/commands/timers, daily backup)
- [x] Discord webhooks (19 December 2026, incl. live message)
- [x] StreamElements, Streamlabs, Ko-fi (19 December 2026, crate `sb-donations`)
- [x] PayPal (30 December 2026)
- [ ] Further donation services (Patreon, Fourthwall, TipeeeStream and others)
- [ ] HTTP server for your own requests from outside (starting actions already works via the web API)
- [ ] UDP server
- [ ] WebSocket clients

### Stage 4: compatibility and the rest

- [x] Import of Streamer.bot exports (19 December 2026: actions, commands, timers), as far as they can sensibly be translated
- [x] Translating C# code to JavaScript automatically (20 December 2026)
- [ ] PC agent for key presses, programs, MIDI, controllers and so on
- [x] Stream Deck (our own plugin)
- [ ] Remaining integrations (other Elgato programs, VTube Studio, Voicemod, Meld, Streamlabs Desktop and others)
- [x] WebSocket requests `GetCommands`, `GetGlobals`, `GetGlobal`, `GetCredits`, `SendMessage`, `GetCodeTriggers`, `ExecuteCodeTrigger`
- [ ] WebSocket request `GetActiveViewers`: is answered, but always returns an empty list
- [ ] Other Streamer.bot WebSocket requests

## 6. Open questions

1. ~~Name~~: Simulat-Streamer (24 December 2026). Internal names such as `streambot-server/`, `STREAMBOT_…` and the containers keep their names so that existing installations continue to run.
2. ~~Scripting language~~: decided in favour of JavaScript (QuickJS).
3. ~~Web interface~~: graphical action editor built (19 December 2026), still without a framework.
4. ~~First platform besides Twitch~~: YouTube and Kick are both in (24 December 2026).
5. ~~Public reachability~~: chosen at installation, home network or internet; from a home network, webhooks work via Tailscale Funnel.
6. **PC agent:** Is it needed at all, or are sounds via OBS enough?
7. ~~Own repo~~: since 24 December 2026 `areadox/simulat-streamer`, previously `areadox/streamer-hilfen`.
