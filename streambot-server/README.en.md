# Simulat-Streamer: the server

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

An independent re-creation of Streamer.bot in **Rust** that runs as a server service without Windows, e.g. in a Linux VM under Proxmox. It is operated via a web interface in the browser. **Several streamers** can share one server: each has their own login, their own Twitch and OBS connections, their own actions and their own file folder. Overlays connect via WebSocket as usual, just with the server's address instead of `127.0.0.1`.

> **Status: first version (stage 2).** Core, Twitch, OBS and the overlays from this repo work. Many Streamer.bot functions are still missing, see [plan](docs/PLAN.en.md).

> The web interface is available in German and English. It follows the browser language; *Sprache / Language* in the menu sets it permanently. Names of supplied actions, chat commands and the bot's chat messages are German by default and can be changed.

Not affiliated with the official Streamer.bot project.

## What already works

| Area | Scope |
|---|---|
| Actions | triggers, sub-actions, queues (pause, resume, discard waiting ones), action history with duration and failed step, placeholders `%argument%` and `~globalVariable~` |
| Sub-actions | wait, log, set argument, global variables, start action, if/else (with real regex), loop, one of these at random, abort, random number, fetch URL, read/write file, JSON to overlays, play sound, script, every module function via `call` |
| Scripts | JavaScript instead of C#, with a `CPH` object (`SendMessage`, `WebsocketBroadcastJson`, `GetGlobalVar`, `PlaySound`, `TwitchPollCreate`, `TwitchTimeoutUser` …) |
| Commands | `!command` with aliases, permissions (everyone up to channel only) and cooldowns; list of all active chat commands as a public page or text for a Twitch panel |
| Timers | interval in seconds or cron expression |
| Twitch | sign-in by code (without a browser on the server), channel and bot account, reading and writing chat, follow, sub, resub, gift sub, gift bomb, bits, raid, channel points, stream online/offline, first words, channel update, polls, predictions, Hype Train (with level-ups), ad breaks, goals, ban/timeout, mods and VIPs, shoutouts (given/received), deleted messages, Stream Together (recognises messages from the other streamers' chats; under *Commands → Stream Together* you set what the bot may do with them). Actions: chat, shoutout, announcement, title/game, start/end poll and prediction, ban/timeout/unban, delete message, clear chat, chat modes, grant VIP/mod, ads, clip, marker, raid, any Helix calls |
| Community | viewer points (chat, watch time, bonuses for follow/sub/bits/raid) with leaderboard and `!punkte`/`!top`, quotes with `!zitat` (search, `add`, `del`), user groups, Discord webhooks and automatic live message |
| Dashboard | **Dashboard** tab: your own pages made of movable tiles, e.g. chat of all platforms with moderation, title and category, numbers, OBS, clip, marker, raid, ads, polls, predictions, soundboard, giveaway tool, Jellyfin Stream Music, Chat-Collection, subathon timer, notes and your own web pages; the Twitch Creator Dashboard opens as a window |
| Stream schedule | **Stream schedule** tab: see the schedule of the Twitch channel as a week, add streams (weekly or one-off), change, cancel and delete them, add breaks |
| Chat protection | **Chat protection** tab: checks every chat message on Twitch, YouTube and Kick for links (with allowed sites and `!permit`), capital letters, repetition, too many messages or emotes, character spam, blocked words and advertising bots; deletes and optionally gives timeouts. Caught messages trigger no commands and appear in no overlay |
| Offline tools | **Offline tools** tab: chat tools you install one by one for the time without a stream; they switch off by themselves while you are live. Info bot with your own questions and answers, the next stream from the Twitch schedule and a greeting in offline chat; tidy up chat (clears the Twitch chat when nobody writes for a while); EVE Online with market prices, pilots (also remembered per viewer), systems and server status. More games can be added as modules (`crates/sb-core/src/offline.rs`) |
| Activity | **Activity** tab: who followed, subscribed, donated, raided or redeemed channel points, across all platforms, with filters by type, platform, period and search |
| Analysis | **Analysis** tab: viewers over time across Twitch, YouTube and Kick, chat per minute, new followers, subs, bits and donations. Every change of title or category is analysed separately, and the last 100 streams are kept for comparison |
| Read aloud | **Read aloud** page (next to Activity): reads the whole chat or only events to you (follows, subs, bits, donations, channel points), raids too if you like. The voice runs on the server without any service. Through OBS with "Monitor Only" or on your phone, only you hear it |
| Games | Detects the running game through Steam or, for games you added yourself, by its open window. Shows the assigned source in OBS and hides those of the other games, sets the category if you want and starts actions |
| YouTube and Kick | reading and writing chat, commands, points, Super Chats, memberships, follows, subs, gift subs, Kicks and rewards as triggers. The server queries YouTube itself; Kick sends webhooks and needs a public https address for this (switch in the *Services* tab). Shared [chat overlay](../chat-overlay/README.en.md) |
| Donations | StreamElements (tips), Streamlabs (donations), Ko-fi (donations, memberships, shop) and PayPal (straight to your own account) as triggers with Streamer.bot arguments, alert "Donation" in the alert overlay |
| Sounds | via the [sound overlay](../sound-overlay/README.en.md) as a browser source in OBS, also "wait until finished" |
| OBS | OBS WebSocket 5: scene, sources, filters, sound, stream/recording and any other request; events such as scene changes |
| WebSocket server | Streamer.bot-compatible with password: `Authenticate`, `Subscribe`, `UnSubscribe`, `GetEvents`, `GetActions`, `DoAction`, `GetInfo`, `GetBroadcaster`, `GetCommands`, `GetGlobals`, `GetGlobal`, `SendMessage`, `ExecuteCodeTrigger` |
| Several users | separate login per streamer, admins manage users; data, Twitch, OBS, actions and files are separate per user |
| Streamer.bot import | import texts (`U0JBRR…`) and `actions.json`: actions, triggers, commands, timers, queues and around 50 step types are translated, with preview; C# code is automatically translated to JavaScript (whatever cannot be translated stays switched off with notes). Type codes from [streamerz](https://github.com/PedroZamecki/streamerz) (MIT) |
| Web interface | status, Twitch sign-in, OBS connection, graphical action editor (triggers, steps, if/else, loops, functions with parameter fields; JSON view still possible), commands, timers, variables, live log, test events, export/import (incl. variables, points, quotes, groups), daily database backup (7 days), help as a wiki with search (guides plus automatically up-to-date lists of all triggers with arguments, steps, functions and CPH commands) |

Tested: the alert, shoutout and promotion overlays from this repo run unchanged in the browser against the server (sign-in with password, Twitch events, chat commands, saving via the settings pages).

## Setting it up

### 1. Create a Twitch application

1. At [dev.twitch.tv/console/apps](https://dev.twitch.tv/console/apps), click **Register Your Application** (your Twitch account needs two-factor authentication for this).
2. Choose any name, **OAuth Redirect URL** `http://localhost`, category e.g. *Chat Bot*, **Client Type: Public**.
3. Copy the **Client ID** under *Manage*.

### 2. Start the server (Docker)

In the Linux VM with Docker and Docker Compose:

```bash
git clone https://github.com/areadox/simulat-streamer.git
cd simulat-streamer/streambot-server
sudo ./install.sh
```

The script first asks for the language (Deutsch/English), then **where the server is located** and sets everything up accordingly:

| | Home network | Internet (e.g. at a hosting provider) |
|---|---|---|
| Address | `http://<server-ip>:8091/` | `https://<your-domain>/`, certificate automatic |
| Requirement | none | domain pointing to the server |
| Open ports | 8080, 8091, 8092, 1935 on the home network | only 80 and 443 (TCP), plus 9000–9009 (UDP) for multistream |
| Passwords | at least 8 characters during setup | at least 12 characters, WebSocket and SRT password mandatory |

You can change the location later by running it again; data and settings are kept. It also works without the script: copy `.env.example` to `.env`, fill it in and run `docker compose up -d --build` (home network).

The first build takes a few minutes. After that, the server runs along with the system (`restart: unless-stopped`). The database is in `streambot-server/data/`.

**Back up the key:** Stream keys, tokens and passwords are only stored encrypted in the database and in the daily backups. The server creates the key for them on first start in `streambot-server/schluessel/streambot.key`. The admin downloads it under *Overview → Daily backups → Download key* (after entering the password again, and the file gets its own password) and keeps it in a different place from the backups. If the key is missing later, the server does not start. In that case, put `streambot-schluessel.txt` into the folder `schluessel/` and run `docker compose run --rm streambot streambot schluessel-wiederherstellen`, then `docker compose up -d`. If there is no copy left, create an empty file `schluessel/neu-anfangen` and restart; then only the credentials have to be entered again.

### 3. Web interface

Open `http://<server-ip>:8091/` and sign in with the user and password from `.env` (default user `admin`). The first time, the **setup wizard** starts and guides you through Twitch, OBS, overlays and more services. You can start it again at any time at the bottom of the *Overview*. To do it by hand:

- **Twitch:** under *Channel*, click *sign in*. A code appears that you enter at [twitch.tv/activate](https://www.twitch.tv/activate). Optionally do the same for a *Bot account* (it is best to sign in with the bot account in a private browser window).
- **OBS:** in OBS, switch on the server under *Tools → WebSocket Server Settings* and look up the password. In the web interface, enter the IP of the streaming PC, port `4455` and the password. The Windows firewall must allow port 4455 on the home network.

### 4. Create further streamers

As admin, assign name and password under *Users → New user*. The new user signs in with their details, connects their own Twitch and OBS and automatically gets a random **WebSocket password**, which can be changed under *Overview → My account*.

How does the server know whom an overlay belongs to? By the WebSocket password in the overlay (`?passwort=…`). With several users, everyone therefore needs their own WebSocket password; the server does not allow the same one twice. Alternatively, the path `ws://<server-ip>:8080/u/<name>` works (for the overlays `&endpoint=/u/<name>`); all overlays and settings pages in this repo support it, and the addresses in the *Overlays* tab already contain it. If there is only one user, the server behaves like a normal Streamer.bot.

All users share the Twitch application (`TWITCH_CLIENT_ID`) but each signs in with their own channel.

### 5. Overlays

The server serves the overlays itself; no separate web server is needed.

1. Open the **Overlays** tab in the web interface.
2. Under *Ready-made overlays*, click **Install** (alert, shoutout, promotion). This copies the overlay into your file folder and creates the matching actions (*Alerts speichern*, *Alerts Chat*, *Shoutout* with the command `!so`/`!shoutout`, *Werbung speichern*). Existing actions with the same name remain unchanged. **Refresh** fetches new versions of the HTML files; your settings (`alerts.json`, `werbung.json`) and your own sounds are kept.
3. Simply drag your own overlays onto the upload field (individual files or whole folders). The help page *Build your own overlays* explains how to build one yourself or have an AI build it, with a template to download.
4. On the overlay’s card, click *Copy address* and add it in OBS as a **browser source**. Server, port, your user path (`endpoint=/u/<name>`) and, if applicable, your WebSocket password are already in the address. This way the overlay finds the right user even without a password. Open the settings pages (`…einstellungen.html`) in a normal browser via *Open*.
5. Trigger a follow under *Overview → Test event*: the alert overlay should show it.

The addresses look like this: `http://<server-ip>:8080/o/<name>/alert-overlay/follow-alert.html?host=<server-ip>&port=8080&endpoint=/u/<name>` (with a WebSocket password, the path contains `<name>-<key>` instead of `<name>`, and `&passwort=…` is at the end). If the password changes, *Overlays → Renew addresses in OBS* enters the new addresses in the browser sources. The server redirects old addresses with port `8091`.

The supplied overlays are copied from this repo into the image during the Docker build (`STREAMBOT_BUNDLED_DIR`, `/app/overlays` in the image). At start-up, installed overlays automatically receive the new HTML/JS/CSS files; settings and sounds are kept.

### Updating with one command

Run once in the folder `streambot-server`:

```sh
sudo ln -sf "$(pwd)/update.sh" /usr/local/bin/update
```

After that, `update` is enough on the VM: it fetches the new state, rebuilds the container and starts it. `update --immer` (always) rebuilds even without changes.

On the first `update` (as root, with systemd), the service `streambot-update.path` is also set up. After that, the admin can also start the update in the web interface under *Users & update*. For this the container merely places an empty file in `data/update/`, and the service then runs `update.sh`. It does not read any content from the file, its result is stored in `stand/` (read-only for the container), and the container gets no further rights (no Docker socket). Switching it off: `systemctl disable --now streambot-update.path`.

Under *Which versions* you choose there what is offered: stable versions only (default) or all, including pre-releases. Changes are collected on `main` and are only offered as a pre-release once the file [`VERSION`](VERSION) changes. The stable version is the commit named in the file [`STABIL`](../STABIL). The command `update` follows this setting too.

The setting *Automatic updates* is there too: off, just tell me (default) or install automatically, if you like only within a time window. While anyone is streaming or recording with OBS, it waits.

Overlays from another web server also work: append `?host=<server-ip>&port=8080&passwort=…` to the URL. The actions are then available via *Overview → Restore (import)* with [`scripts/areadox-overlays.json`](scripts/areadox-overlays.json).

### 6. Sounds

1. Install `sound-overlay` in the **Overlays** tab and add its address in OBS as a browser source; switch on **"Control audio via OBS"** there.
2. Upload sounds to the folder `sound-overlay/sounds` (upload field, folder `sound-overlay/sounds`).
3. In an action, use the sub-action *Play sound*: `{"type": "playSound", "file": "tada.mp3", "volume": 0.8, "wait": true}`, in a script `CPH.PlaySound("tada.mp3", 0.8, true)`.

More about this in the [README of the sound overlay](../sound-overlay/README.en.md).

### 7. Points, quotes, Discord, user groups

Everything in the **Community** tab:

- **Points:** run immediately (default: 1 per message, 5 every 5 minutes for watching, only during the stream). Under *Settings* you can change the name (e.g. "Cookies"), amounts, bonuses and the chat commands `!punkte` and `!top`. In the list you can change points, delete viewers or set everything to 0. In actions: `CPH.GetPoints(user)`, `CPH.AddPoints(user, 100)`, `CPH.RemovePoints(…)` or the functions `points.*`.
- **Quotes:** `!zitat` (random), `!zitat 5`, `!zitat searchword`, `!zitat add Text - Person`, `!zitat del 5`. Who may add/delete is defined in the settings (default: moderators).
- **Discord:** In Discord, *Edit Channel → Integrations → Webhooks → New Webhook*, copy the URL and enter it here with a name. The **live message** automatically sends text plus a card with title, game and preview image when the stream starts (at most once every 30 minutes). In actions: function `discord.send` with `webhook` = name, or `CPH.DiscordPostTextToWebhook("Name", "Text")`.
- **User groups:** e.g. "Stammzuschauer" (regulars). Query with `CPH.UserInGroup(user, "Stammzuschauer")` or `groups.has`.

Watch time uses Twitch's list of chatters. The channel needs the permission `moderator:read:chatters` for this (it is included); without it, everyone who has written in the last 15 minutes counts.

### 8. Donations (StreamElements, Streamlabs, Ko-fi, PayPal)

All services with status, switch and settings are in the **Services** tab. You enter third-party services without an interface (Tangia, Sound Alerts …) there with their overlay link.

Under *Services → Donations → Set up*:

- **StreamElements:** paste the JWT token from the dashboard (profile picture → Channel → *Show secrets*).
- **Streamlabs:** paste the *Socket API Token* from *Settings → API Settings → API Tokens*.
- **Ko-fi:** paste the *Verification Token* from Ko-fi (*Settings → More → API*). Ko-fi sends webhooks, so the server needs an address reachable from the internet, see the next section. The dialog then shows the complete address for Ko-fi.
- **PayPal:** paste the *Client ID* and *Secret* of a live app from [developer.paypal.com](https://developer.paypal.com/dashboard/applications/live) (needs a business account). With `!spende 5 Keep it up!` in chat, viewers get a payment link from PayPal. The server does not need an address reachable from the internet for this. The donation page `/spende/…` for your Twitch panel does need one and stays off until you switch it on.

The server connects to StreamElements and Streamlabs itself, so nothing has to be opened for that. Donations appear in the alert overlay as the alert "Donation". Details are in the help wiki under *Donations*.

### Address for Kick and Ko-fi (Tailscale Funnel)

On the home network, the admin switches on the card **Address for Kick and Ko-fi** under *Services*, signs in to Tailscale via the link shown (free account) and allows Funnel. Nothing else is necessary, not even port forwarding. Only the webhook port `8092` becomes public (Kick, Ko-fi and, if switched on, the page with the chat commands and the donation page); the web interface stays on the home network.

Tailscale runs in a separate container (`tailscale/dienst.sh`), which just waits when switched off. Server and container exchange information via files in `data/tailscale/`; the server gets no access to Docker. A Cloudflare tunnel or port forwarding to `8092` still works.

If the server is on the internet, it already has an address. In that case the same card connects it to OBS at home: install Tailscale on the streaming PC too and enter its Tailscale address (`100.…`) for OBS.

### Twitch permissions after an update

New functions sometimes need further Twitch permissions. The overview then shows a notice with the button **Sign in the channel again**. Sign in again once and you are done; actions and settings are kept.

## Multistream

OBS sends one stream with several audio tracks via SRT to the server (UDP port 9000, a separate port 9000–9009 per user). Without re-encoding, the server uses FFmpeg to pass it on to Twitch, YouTube, Kick or your own RTMP/SRT targets; you choose the audio track per target. For Twitch there is also a VOD track as in OBS (own RTMP sender in `sb-multistream/src/rtmp.rs`, sends the track as `additionalMedia`). The connection from the OBS plugin is encrypted (SRT with AES): the server creates the password as soon as it can reach the plugin and sends it over obs-websocket. Setup in the *Multistream* tab and in the wiki. Note: from home, every target needs its own upload bandwidth.

It also works without the plugin: the tab *Multistream → Set up OBS* shows an SRT address with a password that OBS takes as the server under *Stream → Custom*. The stream is encrypted, only one audio track arrives, and only H.264. For programs without SRT there is an RTMP input with a stream key on the home network (TCP port 1935, `STREAMBOT_RTMP_PORT`, `sb-multistream/src/eingang.rs`). One port for all users, the key decides. RTMP is not encrypted, so on the internet this input is off.

## Switching from Streamer.bot

- You build **actions** in the graphical editor: the triggers at the top ("When?"), the steps below ("What happens?"). *+ Step* offers all types, functions of Twitch, OBS and sound as well as ready-made templates. Via the *JSON* switch, everything can also be edited as text.
- **Triggers** are named like the events: `Twitch.Follow`, `Twitch.ChatMessage`, `Command.Triggered`, `Timer.Elapsed` … You narrow them down with `filter`, e.g. `{"type": "Twitch.RewardRedemption", "filter": {"rewardName": "Hydrate"}}`.
- **C#** becomes **JavaScript**. `CPH` and `args` still exist. The four C# scripts of this repo are available in translated form in [`scripts/`](scripts).
- **Arguments** have the same names as in Streamer.bot (`user`, `userName`, `userId`, `message`, `input0`, `rawInput`, `bits`, `viewers`, `tier` …).

## Development

```bash
cargo test            # all tests
cargo run -p streambot
```

Without Docker, the program reads the same environment variables as in `.env.example`; data is then stored in `./data`.

| Crate | Task |
|---|---|
| `sb-core` | data model, SQLite storage, event bus, action engine, commands, timers, files |
| `sb-script` | JavaScript (QuickJS) with `CPH` object |
| `sb-host` | users and their separate instances |
| `sb-api` | Streamer.bot-compatible WebSocket server, HTTP API, web interface |
| `sb-twitch` | Twitch sign-in, EventSub, Helix |
| `sb-obs` | OBS WebSocket 5 |
| `streambot` | the program |

## Switching from the single-user version

If you come from an earlier version with only one user: on first start it automatically becomes the user from `STREAMBOT_ADMIN_USER`; their data and file folder stay where they were.

## Security

On a home network, do not open the ports `8080` and `8091` to the internet. If the server is to be on the internet, choose *Internet* in `./install.sh`: everything then runs via HTTPS, with stricter rules. What has been checked and what is still open is described in the [security review](docs/SICHERHEIT.en.md).

Scripts and file sub-actions can only read and write in the file folder.

Copyright (C) 2026 areadox – AGPL-3.0-or-later, see [LICENSE](../LICENSE)
