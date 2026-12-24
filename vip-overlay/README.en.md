# VIP welcome

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Welcomes VIPs at their first chat message in the stream with a golden card: profile picture with a crown, name, your own text and, if you like, their first message. Plus a sound (a separate one per VIP or a default sound) and a chat message.

| File | Purpose |
|---|---|
| `vip.html` | the overlay (OBS browser source) |
| `einstellungen.json` | texts, group, chat message, duration, volume, colour |
| `sounds/` | `standard.mp3` and `<loginname>.mp3` |

## Simulat-Streamer

1. In the **Overlays** tab, click **Installieren** (Install) next to *VIP-Begrüßung* (VIP welcome). The action **`VIP Begrüßung`** (trigger *Twitch → First Word*) is created as well.
2. Under **Einstellungen** (Settings) you choose who is welcomed (VIPs, also mods, also subscribers, plus individual names), the texts, the chat message and the colour. You also upload sounds there and test with a real Twitch name.
3. The overlay is automatically included in "Alle Overlays zusammen" (All overlays together). You set position and size there.

Placeholder in heading, text and chat message: `{name}`.

## URL parameters

`?test=1` shows a test card · `?debug=1` shows the connection status · `?farbe=ffd34d` (colour), `?titel=…` (title), `?text=…`, `?dauer=8` (duration), `?lautstaerke=0.8` (volume) override the settings · `?sound=0` switches off the sound.

The overlay listens for broadcasts of the form `{"areadox":"vip","login":"…","name":"…","avatar":"https://…","nachricht":"…"}`.
