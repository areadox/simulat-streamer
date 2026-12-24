# Shoutout overlay

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows a card in OBS with profile picture, name, your own note, last game played and channel link as soon as you give a shoutout. Everything is controlled via [Simulat-Streamer](../streambot-server/README.en.md). Several shoutouts in quick succession are shown one after the other.

![Preview](vorschau.png)

| File | Purpose |
|---|---|
| `shoutout.html` | the overlay (OBS browser source) |
| `sounds/` | optional sounds per streamer (`sounds/<loginname>.mp3`) |
| `einstellungen.json` | with Simulat-Streamer only: scene, heading, duration, volume from *Overlays → Shoutout → Einstellungen* (Settings); URL parameters take precedence |

## Features

- **Command `!so @name`** for mods and you
- **Automatically on raids**: every raider gets a shoutout
- **Automatically for friends**: streamers from your list get a shoutout the first time they chat in the stream, with their own text on the card
- **Separate sound per streamer**: `sounds/<loginname>.mp3`, otherwise `sounds/standard.mp3`, otherwise without sound. With a sound, the card stays as long as the sound is playing.
- **Only in the gaming scene**: if you are in a different scene (break, start, end), the shoutouts wait and appear as soon as you are back
- **Chat message and official Twitch shoutout** are only sent when the card really appears

## 1. Setting it up

In Simulat-Streamer, in the **Overlays** tab, click **Installieren** (Install) next to *Shoutout*. This also creates the action **`Shoutout`** (triggers: command `!so` / `!shoutout` for mods and you, raid, first message) and the command.

Under **⚙ Einstellungen** (Settings) you enter the streamers you are friends with (with text for the card and their own sound), choose the scene and set heading, duration and volume. Whether a chat message and the official Twitch shoutout are sent is defined at the top of the action's script (`CHAT_NACHRICHT`, `TWITCH_SHOUTOUT`).

If a VIP is on your list, they only get the shoutout and no additional [VIP welcome](../vip-overlay/README.en.md).

## 2. Adding the overlay to OBS

New source → *Browser*:

- **URL**: the easiest is the shared address from **Overlays → Alle Overlays zusammen** (All overlays together), otherwise the address under *Für OBS* (For OBS) next to *Shoutout*.
- Width **1920**, height **1080**, the background stays transparent.
- Under **Page permissions**, choose at least *Read access to user information*. Only then can the overlay detect which scene is currently active.

Without page permission, the overlay always shows shoutouts when its browser source is live. This is fine if the source is only in your gaming scene.

**Trying it out:** `shoutout.html?test=1` immediately shows a sample card, `shoutout.html?test=channelname` one with that name (and its sound). `?debug=1` shows the connection status and the messages received at the top left.

## Settings via URL

All optional; join several values with `&`, e.g. `shoutout.html?szene=Spiel&dauer=8&position=unten`.

| Parameter | Default | Meaning |
|---|---|---|
| `host`, `port`, `endpoint`, `passwort` | – | connection to the server; Simulat-Streamer appends it to the address itself |
| `szene` | `Game` | name of the scene in which shoutouts may appear. Empty (`szene=`) = always when the browser source is live |
| `dauer` | `12` | display time in seconds if there is no sound |
| `lautstaerke` | `0.8` | volume of the sounds (0 to 1) |
| `text` | `Schaut mal vorbei!` | heading above the name (default means "Go and check them out!") |
| `farbe` | `00e5ff` | glow colour as a hex value without `#` |
| `position` | `mitte` | `oben` (top), `mitte` (centre) or `unten` (bottom) |
| `aktion` | `Shoutout` | name of the action for chat message and Twitch shoutout |
| `test` | – | `1` or a channel name: shows a sample card |
| `debug` | – | `1` shows the connection status |

## How it works

1. The action fetches the channel data from Twitch and uses `CPH.WebsocketBroadcastJson` to send a message to all connected overlays:

   ```json
   { "typ": "areadox-so", "login": "kanal", "name": "Kanal", "avatar": "https://…", "spiel": "EVE Online", "notiz": "Text from your list" }
   ```

2. The overlay queues the card and shows it as soon as the gaming scene is active.
3. At that moment the overlay calls the action `Shoutout` with `soModus`. The action then writes the chat message and triggers the Twitch shoutout.

So you can also trigger the card from your own actions or programs by sending such a message.
