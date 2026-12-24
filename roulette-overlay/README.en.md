# Roulette

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

A wheel with your own fields for the stream: it appears, counts down, spins and shows in large type which field was drawn.

| File | Purpose |
|---|---|
| `roulette.html` | the overlay (OBS browser source 1920 × 1080) |
| `bilder/` | uploaded images of the fields |
| `einstellungen.json` | wheels with fields, times, chat message, reward, volume, colour |

## Simulat-Streamer

1. In the **Overlays** tab, click **Installieren** (Install) next to *Roulette*. The action **`Roulette`** and the command **`!roulette`** (initially for mods only) are created as well.
2. Enter the fields under **Einstellungen** (Settings). Larger fields are wider and accordingly come up more often; with **Anzahl** (Quantity) a field appears on the wheel several times. Images (PNG, JPG, WebP, GIF, SVG) appear in the field and large in the centre when it is drawn. Each field can start an action or another wheel. **+ Rad** (+ Wheel) creates further wheels.
3. The overlay is automatically included in "Alle Overlays zusammen" (All overlays together). You set position and size there.

Each wheel has its own chat command, its own channel points reward and its own automatic mode (timer "Roulette: <Name>"). `!roulette <Name>` spins a wheel by name. The server draws the field; the overlay only displays it. Several starts run one after the other.

From another action: start the action **Roulette** and first set the argument `rad` to the name of the wheel.

Placeholders in the chat message: `{feld}` (field), `{name}` and `{rad}` (wheel). In the field's action: `%rad%`, `%feld%`, `%feldNummer%` (field number), `%user%`.

## URL parameters

`?test=1` spins the wheel once with your fields (`&rad=<Name>` for a particular one) · `?debug=1` shows the connection status · `?sound=0` switches off the sound.
