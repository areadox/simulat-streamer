# Alert overlay

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows alerts in OBS for **follows, subs, resubs, gift subs, gift bombs, bits, raids and donations** (StreamElements, Streamlabs, Ko-fi) – in cyberpunk style with a "decrypted" name, glitch effects and sound. The events come via [Simulat-Streamer](../streambot-server/README.en.md). You set texts, colours, duration and sounds conveniently on a settings page with live preview.

![Preview](vorschau.png)

| File | Purpose |
|---|---|
| `follow-alert.html` | the overlay (OBS browser source) |
| `alerts-einstellungen.html` | settings page with preview, saves via Simulat-Streamer |
| `baukasten.js` | draws alerts you have designed yourself from layers (overlay and settings page) |
| `standard.js` | built-in defaults, apply to everything not in `alerts.json` |
| `alerts.json` | texts, colours, duration and sounds of all alert types |
| `sounds/` | your own sound files (`.mp3`, `.wav`, `.ogg`) |
| `alerts/<type>/` | optional images of your own per alert type: `bild.png` (to the left of the name), `rahmen.png` (over the whole card) and `ebene-<id>.*` (images in the designer) |

## Features

- eight alert types (incl. donation), each of which can be **switched on and off** individually
- separate **texts** (with placeholders such as `{anzahl}` (amount) or `{empfaenger}` (recipient)), **colours**, **display time** and **sound** per alert type
- **your own sound files** or built-in synth sounds, with their own volume
- **your own image and frame** per alert type, as in the promotion overlay. If you like, without the built-in header bar and frame
- **queue**: if several alerts come at once, they run one after the other
- **gift bomb protection**: a gift bomb shows a single alert instead of one per gifted sub
- **chat messages**: if you like, the bot writes a thank-you message to chat for every alert, with adjustable text per alert type
- changes to `alerts.json` take effect with the next alert, without reloading OBS

## 1. Setting it up

In Simulat-Streamer, in the **Overlays** tab, click **Installieren** (Install) next to *Alerts*. This also creates the actions:

- **`Alerts speichern`** (Save alerts): the settings page uses it to save texts, images and sounds
- **`Alerts Chat`**: writes a thank-you message to chat for every alert
- **`Alerts Eigene`** (Custom alerts): plays your own alerts (see below)

You set the chat texts on the settings page in the field **Chatnachricht** (Chat message; empty = no message). Placeholders: `{name}`, `{anzahl}` (amount), `{empfaenger}` (recipient), `{stufe}` (tier). For a gift bomb only one message is sent, not one per gifted sub.

### Custom alerts

On the settings page, **"+ Eigener Alert"** (+ Custom alert) creates further alerts. Each one gets a trigger: chat command (e.g. `!hype`), channel points reward (title) or everyone's first message in the stream. There is a separate overlay for VIPs: [`vip-overlay`](../vip-overlay/README.en.md). The yellow line and chat message know `{name}` and `{nachricht}` (message).

Triggering an alert from an action of your own (step *Skript* (Script)):

```js
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'alert', type: 'raid', user: 'Name', amount: 42 }));
```

Possible values for `type`: `follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`, `spende` (donation) or a custom alert (`eigen_…`). Optionally also `amount`, `recipient` and `tier` (`1`, `2`, `3` or `"prime"`).

## 3. Configuring alerts

![Settings page](einstellungen.png)

1. In the **Overlays** tab, click **⚙ Einstellungen** (Settings) next to *Alerts*. The page connects to the server by itself.
2. Choose an alert type on the left and switch it on or off with the checkbox. Edit it on the right. Below the preview you can change test name, amount and sub tier.
3. Simply drag new sounds into the field "Neuer Sound" (New sound). They end up in the sound folder and are set for the selected alert type straight away.
4. Under **Bild & Rahmen** (Image & frame), drag in an image of your own (appears to the left of the name) and a frame of your own (transparent PNG over the whole card). They are saved immediately and apply only to the selected alert type. You set size and overhang at the top with *Bildgröße* (Image size) and *Rahmen-Überstand* (Frame overhang).
5. **Speichern** (Save), or `Ctrl + S`. OBS applies the changes with the next alert.
6. **📺 In OBS testen** (Test in OBS) immediately shows the selected alert type with your test data in the real overlay. This also works if it is switched off, and unsaved changes are saved first.

You set position and size of the whole alert overlay in Simulat-Streamer in the tab **Overlays → Alle Overlays zusammen** (All overlays together). There is also a single OBS link there for all overlays.

Without a connection, "Speichern" downloads `alerts.json`. You can also edit the file directly (structure see below).

### Your own design (designer)

Instead of the cyberpunk card you can design every alert type yourself: click **"Eigenes Design (Baukasten)"** (Own design (designer)) at the top of the editor.

- Add **layers**: text (with placeholders such as `{name}` or `{anzahl}`), image or GIF, profile picture and shapes (rectangle, circle, with gradient, border and glow).
- Click on the canvas and **drag**, resize at the yellow **corner**. Arrow keys move by 1 px (10 px with Shift), Delete removes.
- At the bottom: order (▲ ▼), on/off and all properties: font, size, colour, outline, glow, rotation, opacity and a continuous effect (pulse, wobble, float, rotate, glow, blink).
- For the whole alert you choose how it **appears** and **disappears** (fade in, from the top/bottom/left/right, zoom, pop up, spin in).
- Sound, duration and chat message stay as they are. "Cyberpunk-Karte" (Cyberpunk card) switches back at any time; your design stays saved.

The profile picture is available for custom alerts. For follow, sub and so on, the layer shows its substitute image if you upload one.

## 4. Adding the overlay to OBS

The easiest way is the shared address from **Overlays → Alle Overlays zusammen** (one browser source for everything). Separately, use the address under *Für OBS* (For OBS) next to *Alerts*: new source → *Browser*, width **1920**, height **1080**.

**Trying it out:** `follow-alert.html?test=1` plays all alert types one after the other. `?debug=1` shows the connection status at the bottom left.

## Settings via URL

| Parameter | Default | Meaning |
|---|---|---|
| `host`, `port`, `endpoint`, `passwort` | – | connection to the server; Simulat-Streamer appends it to the address itself |
| `sound` | – | `0` switches off all sounds |
| `off` | – | switch off alert types, e.g. `off=follow,cheer` |
| `einstellungen` | `alerts.json` | different settings file, e.g. for a second scene |
| `test` | – | `1` plays all alert types one after the other |
| `debug` | – | `1` shows the connection status |

## Structure of `alerts.json`

```json
{
  "lautstaerke": 0.8,
  "soundordner": "sounds/",
  "abstand": 130,
  "alerts": {
    "follow": {
      "aktiv": true,
      "titel": "NEW FOLLOWER DETECTED",
      "system": "NEURAL_LINK",
      "status": "IDENTITY DECRYPTED",
      "kanjiLinks": "接続",
      "kanjiRechts": "新規",
      "kopf": "gelb",
      "kopftext": "schwarz",
      "rahmen": "pink",
      "dauer": 7,
      "sound": "follow.mp3",
      "text": "JOINED THE NETWORK"
    }
  }
}
```

General fields:

| Field | Meaning |
|---|---|
| `lautstaerke` | volume of the sound files (0 to 1) |
| `soundordner` | sound folder relative to `follow-alert.html` (default `sounds/`) |
| `abstand` | distance of the alert from the top edge of the picture in px (default 130) |

Fields of an alert type under `alerts` (`follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`). Everything is optional; missing fields use the built-in default.

| Field | Meaning |
|---|---|
| `aktiv` | `false` = is not shown |
| `titel` | text in the header bar |
| `chat` | thank-you message in chat (empty = none), see [Setting it up](#1-setting-it-up) |
| `text` | the yellow line. Placeholders: `{anzahl}` (months, bits, subs, viewers or donation amount such as "5,00 €"), `{empfaenger}` (for gift subs), `{name}`, `{nachricht}` (for donations) |
| `textOhne` | yellow line if a placeholder value is missing (otherwise it shows `?`) |
| `system`, `status` | the small terminal line: `> SYSTEM::1A2B // STATUS` |
| `kanjiLinks`, `kanjiRechts` | characters on the left and right edge |
| `kopf`, `rahmen` | colour of header bar and frame: `cyan`, `pink`, `gelb` (yellow), `lila` (purple) or a hex value such as `"#00ff88"` |
| `kopftext` | font colour in the header bar: `schwarz` (black) or `weiss` (white) |
| `dauer` | display time in seconds |
| `sound` | file name from the sound folder, a built-in sound (`synth:follow`, `synth:sub`, `synth:cheer`, `synth:big`) or `aus` (off) |
| `lautstaerke` | separate volume for this alert type only |
| `gross` | `true` = big entrance with shaking and fast glowing |
| `stufe` | `true` = show the sub tier (`// TIER 1`, `// PRIME GAMING`) |
| `bildgroesse` | size of your own image in px (default 140) |
| `rahmenabstand` | how far your own frame extends beyond the card, in px (default -20, negative = larger than the card) |
| `standardrahmen` | `false` = hide the built-in header bar and frame, e.g. if your own frame brings everything with it |
| `bild`, `rahmenbild` | different path or address for image or frame instead of `alerts/<type>/bild.png` and `rahmen.png`; `false` = none |
