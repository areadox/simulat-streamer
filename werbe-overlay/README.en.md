# Promotion overlay

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows promotional inserts in OBS for your channels and projects, e.g. GitHub, Discord or your website. The inserts appear automatically every few minutes (in order or at random) and also when someone writes the matching command in chat. Everything is set conveniently on a separate settings page with live preview, which saves via [Simulat-Streamer](../streambot-server/README.en.md).

![Preview](vorschau.png)

| File | Purpose |
|---|---|
| `werbung.html` | the overlay (OBS browser source) |
| `einstellungen.html` | settings page with preview, saves via Simulat-Streamer |
| `werbung.json` | the list of your promotions and the general settings |
| `werbung/<id>/` | optional files of your own per promotion: `bild.png` (image), `rahmen.png` (frame), `sound.mp3` |

## Features

- any number of promotions, each with its own colour, text, icon and chat command
- **automatic** every X minutes, *in order* or *at random* (never the same one twice in a row). Time only counts while the browser source is visible, so not in the break scene, for example.
- **chat commands** such as `!github` or `!discord`. The overlay reads the chat directly via the server's WebSocket; you do not need an action of your own for this. After every insert there is an adjustable lock against spam.
- **chat message** per promotion, e.g. with the link: the bot writes it to chat when the insert appears, either every time or only for the chat command
- for GitHub promotion, optionally the **most recently edited repos** live from GitHub, or your own bullet points
- **your own image, frame and sound** per promotion
- changes to `werbung.json` and to the files take effect with the next insert, without reloading OBS

## 1. Setting it up

In Simulat-Streamer, in the **Overlays** tab, click **Installieren** (Install) next to *Werbung* (Promotion). This also creates the action **`Werbung speichern`** (Save promotion): the settings page uses it to save, and it writes the chat messages.

To make the link appear in chat, enter a **Chatnachricht** (Chat message) for the promotion on the settings page. The overlay has it written to chat when the insert appears (via your bot account, if set up). The chat message is only sent if the browser source is loaded in OBS, and not during the preview or a test from the settings page.

Triggering a promotion from an action of your own (step *Skript* (Script)):

```js
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'werbung', id: 'github' }));   // a particular promotion
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'werbung' }));                 // the next one in the list
```

## 3. Configuring promotions

![Settings page](einstellungen.png)

1. In the **Overlays** tab, click **⚙ Einstellungen** (Settings) next to *Werbung*. The page connects to the server by itself.
2. Create, copy, sort or switch off promotions on the left. Edit them on the right. Simply drag image, frame and sound into the fields; they are saved immediately.
3. **Speichern** (Save), or `Ctrl + S`. OBS applies the changes with the next insert.
4. **📺 In OBS testen** (Test in OBS) immediately shows the selected promotion in the real overlay. This also works if it is switched off, and unsaved changes are saved first. The page must be connected to the server for this.

Without a connection you can edit and download `werbung.json`, or you edit it directly with a text editor (structure see below).

## 4. Adding the overlay to OBS

The easiest way is the shared address from **Overlays → Alle Overlays zusammen** (All overlays together; one browser source for everything). Separately, use the address under *Für OBS* (For OBS) next to *Werbung*: new source → *Browser*, width **1920**, height **1080**.

**Trying it out:** `werbung.html?test=1` immediately shows a promotion and then the next one every 20 seconds. `?debug=1` shows the connection status at the bottom left.

## Settings via URL

They override the values from `werbung.json`, e.g. `werbung.html?intervall=10&pos=oben`.

| Parameter | Default | Meaning |
|---|---|---|
| `host`, `port`, `endpoint`, `passwort` | – | connection to the server; Simulat-Streamer appends it to the address itself |
| `modus` | `liste` | `liste` (in order) or `zufall` (random) |
| `intervall` | `20` | minutes between automatic inserts, `0` = off |
| `start` | same as `intervall` | minutes until the first automatic insert |
| `dauer` | `14` | display time in seconds |
| `cooldown` | `60` | seconds of lock after an insert triggered by chat |
| `pos` | `unten` | `unten` (bottom), `mitte` (centre) or `oben` (top) |
| `sound` | – | `0` switches off all sounds |
| `lautstaerke` | `0.8` | volume of your own sound files (0 to 1) |
| `liste` | `werbung.json` | different list file, e.g. for a second scene |
| `test` | – | `1` immediately shows promotions every 20 seconds |
| `debug` | – | `1` shows the connection status |

## Structure of `werbung.json`

```json
{
  "modus": "liste",
  "intervall": 20,
  "dauer": 14,
  "cooldown": 60,
  "pos": "unten",
  "lautstaerke": 0.8,
  "hinweis": "IN CHAT FOR THE LINK",
  "chatbei": "immer",
  "werbungen": [
    {
      "id": "github",
      "befehl": "!github",
      "farbe": "cyan",
      "symbol": "branch",
      "kopf": "OPEN SOURCE // REPOSITORY ONLINE",
      "gross": "GITHUB.COM/YOURNAME",
      "text": "SELF-MADE TOOLS — FREE OF CHARGE",
      "github": "yourname",
      "chat": "My tools: https://github.com/yourname"
    }
  ]
}
```

`chatbei` defines when a promotion's chat message is sent: `immer` (with every insert, default) or `befehl` (only when someone writes the chat command).

Fields of a promotion (everything except `id` is optional):

| Field | Meaning |
|---|---|
| `id` | name of the subfolder in `werbung/` (only `a–z`, `0–9`, `-`, `_`) |
| `aktiv` | `false` = is not shown |
| `befehl` | chat command, several separated by commas: `"!discord,!dc"` |
| `chat` | chat message when the insert appears, e.g. `"My Discord: https://discord.gg/…"` |
| `farbe` | `cyan`, `pink`, `gelb` (yellow), `lila` (purple) or a hex value such as `"#00ff88"` |
| `symbol` | built-in icon: `branch`, `web`, `chat`, `herz` (heart) or `keins` (none) |
| `kopf` | text in the header bar |
| `system`, `status` | the small terminal line: `> SYSTEM::1A2B // STATUS` |
| `kanji` | characters on the right edge |
| `gross` | the large text. Whatever comes before the last `/` is darkened. |
| `text` | the yellow line |
| `hinweis` | text after the command (default: general `hinweis`) |
| `github` | GitHub user: shows the most recently edited repos |
| `chips` | your own bullet points instead of repos: `["Clips", "Events"]` |
| `maxchips` | at most this many bullet points/repos (default 5) |
| `dauer`, `lautstaerke` | separate values for this promotion only |
| `bildgroesse` | edge length of the image in px (default 150) |
| `rahmenabstand` | how far `rahmen.png` extends beyond the card, in px (default −20) |
| `standardrahmen` | `false` hides the header bar and built-in frame if your frame takes care of everything |
| `bild`, `rahmen`, `sound` | different path instead of `werbung/<id>/…`, or `false` to switch it off |
