# Simulat-Streamer – Stream Deck plugin

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Plugin for the Elgato Stream Deck that controls Simulat-Streamer. The same file is for Windows 10 and newer and for macOS 12 and newer. Elgato offers no Stream Deck app for Linux.

## Installing

1. Download [de.areadox.streambot.streamDeckPlugin](https://github.com/areadox/simulat-streamer/releases/download/streamdeck-plugin/de.areadox.streambot.streamDeckPlugin) and double-click it. The Stream Deck app installs it.
2. In the Stream Deck app, drag a Simulat-Streamer key onto the deck, click it and enter the following at the bottom under "Simulat-Streamer":
   - Address: `http://<IP of the VM>:8091` (as for the web interface), for the program on the same PC `http://127.0.0.1:8091`
   - User and password: as in the web interface
   - "Save and check" shows "Connected as …". This then applies to all keys.

The names of the keys follow the language of the Stream Deck app: German in German, otherwise English. The texts on the keys and in the settings do the same; "Sprache / Language" under "Simulat-Streamer" sets them to German or English permanently.

## Keys

| Key | What it does |
|---|---|
| Run action | runs an action (the list comes from the server, grouped) |
| Start/stop multistream | shows LIVE and the running time, before the start the open checklist items; start with one press, stop with two presses within 3 seconds |
| Multistream test | send video and audio only as far as the server; pressing again ends the test |
| Title, game and tags | sets the entered values on Twitch and – if connected in the server and switched on as a target – YouTube and Kick (empty fields stay as they are) |
| Soundboard | plays an entry from the Soundboard tab (selection list from the server) or a random one |
| Overlay on/off | shows or hides an overlay in "All overlays together"; the key shows ON/OFF. Mode: toggle, only on or only off |
| Overlay action | show promotion, start/stop end credits, stop soundboard |
| Spin roulette | spins a particular roulette wheel (selection list from the server) |
| Roulette (dial, Stream Deck +) | turning the dial selects the wheel, pressing or tapping spins it; the display shows the selected wheel |
| Overlay module | one action of an overlay: subathon (start/pause with remaining time on the key, start, pause, add/subtract/set time, happy hour on/off, placeholder, hide, test finale, reset with 2 presses), test alerts, shoutout to the last raider or to a channel, promotion, end credits, soundboard random/stop, roulette, test VIP welcome |
| Subathon (dial) | turning = add or remove time (adjustable step, e.g. 1m), pressing/tapping = start/pause; the display shows the remaining time |
| Soundboard (dial) | turning = choose an entry, pressing = play, tapping = stop everything |
| Overlays (dial) | turning = choose an overlay from "All overlays together", pressing = on/off |
| Music (dial) | turning = volume (5% per notch), pressing = play/pause, tapping = next track; the display shows title, playing time and progress. Needs Jellyfin Stream Music |
| Giveaway | starts the giveaway and draws (drawing takes two presses within 3 seconds); shows participants, remaining time and winner. Keyword, duration and number of winners are adjustable. Needs the giveaway tool |
| Read aloud | switches between chat, events and off (or just one of them on/off) and shows what is on |
| Viewers | all viewers of Twitch, YouTube and Kick together; a press briefly shows them separately |
| Message to all chats | sends a fixed text to all connected chats |

## Technical details

- `plugin.js` runs with the Node.js of the Stream Deck app (SDK 2) and talks to the server via its HTTP API (`/api/actions`, `/api/ops/...`) with basic auth.
- Settings pages in `pi/`, icons in `imgs/`.
- Languages: the texts are in German in the source, the English version is in `sprache.js`. The names of the keys are in `manifest.json` (English) and `de.json` (German).
- The package is built by `.github/workflows/streamdeck-plugin.yaml` (release `streamdeck-plugin`).
