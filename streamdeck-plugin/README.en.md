# Simulat-Streamer – Stream Deck plugin

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Plugin for the Elgato Stream Deck that controls Simulat-Streamer.

> The plugin's labels are currently in German; this guide describes the keys in English.

## Installing

1. Download [de.areadox.streambot.streamDeckPlugin](https://github.com/areadox/simulat-streamer/releases/download/streamdeck-plugin/de.areadox.streambot.streamDeckPlugin) and double-click it. The Stream Deck app installs it.
2. In the Stream Deck app, drag a Simulat-Streamer key onto the deck, click it and enter the following at the bottom under "Simulat-Streamer":
   - Address: `http://<IP of the VM>:8091` (as for the web interface)
   - User and password: as in the web interface
   - "Speichern und prüfen" (Save and check) shows "Verbunden als …" (Connected as …). This then applies to all keys.

## Keys

| Key | What it does |
|---|---|
| Action ausführen (Run action) | runs an action (the list comes from the server, grouped) |
| Multistream starten/stoppen (Start/stop multistream) | shows LIVE and the running time; start with one press, stop with two presses within 3 seconds |
| Multistream-Test | send video and audio only as far as the server; pressing again ends the test |
| Titel, Spiel und Tags (Title, game and tags) | sets the entered values on Twitch and – if connected in the server – YouTube and Kick (empty fields stay as they are) |
| Soundboard | plays an entry from the Soundboard tab (selection list from the server) or a random one |
| Overlay ein/aus (Overlay on/off) | shows or hides an overlay in "Alle Overlays zusammen" (All overlays together); the key shows AN/AUS (on/off). Mode: toggle, only on or only off |
| Overlay-Aktion (Overlay action) | show promotion, start/stop end credits, stop soundboard |
| Roulette drehen (Spin roulette) | spins a particular roulette wheel (selection list from the server) |
| Roulette (dial, Stream Deck +) | turning the dial selects the wheel, pressing or tapping spins it; the display shows the selected wheel |
| Overlay-Modul (Overlay module) | one action of an overlay: subathon (start/pause with remaining time on the key, start, pause, add/subtract/set time, happy hour on/off, placeholder, hide, test finale, reset with 2 presses), test alerts, shoutout to the last raider or to a channel, promotion, end credits, soundboard random/stop, roulette, test VIP welcome |
| Subathon (dial) | turning = add or remove time (adjustable step, e.g. 1m), pressing/tapping = start/pause; the display shows the remaining time |
| Soundboard (dial) | turning = choose an entry, pressing = play, tapping = stop everything |
| Overlays (dial) | turning = choose an overlay from "Alle Overlays zusammen", pressing = on/off |

## Technical details

- `plugin.js` runs with the Node.js of the Stream Deck app (SDK 2) and talks to the server via its HTTP API (`/api/actions`, `/api/ops/...`) with basic auth.
- Settings pages in `pi/`, icons in `imgs/`.
- The package is built by `.github/workflows/streamdeck-plugin.yaml` (release `streamdeck-plugin`).
