# Simulat-Streamer Multistream – OBS plugin

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Sends video and up to 6 audio tracks over **one** SRT connection to Simulat-Streamer.
The server distributes the stream to Twitch, YouTube, Kick and so on and gives each target the
audio track you want (e.g. YouTube without music, Twitch VOD track).

The plugin needs no settings of its own in OBS: the server sends the server address and number of
audio tracks via obs-websocket as soon as you save in the **Multistream** tab.

The plugin follows the language of OBS: German if OBS is set to German, otherwise English.

## Installation (Windows)

1. Download [streambot-multistream-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-setup.exe).
2. Close OBS and run the file. The installer is not signed, so Windows may ask:
   "More info → Run anyway".
3. Start OBS. The **Tools** menu now contains "Simulat-Streamer multistream start/stop".

Uninstall it via Windows → Settings → Apps.

It also works by hand: unpack the [ZIP](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-windows.zip)
to `C:\ProgramData\obs-studio\plugins\`.

## Installation (Mac)

For macOS 12 or newer, Apple chip and Intel.

1. Download [streambot-multistream-mac.pkg](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-mac.pkg) and quit OBS.
2. Double-click the file. It is not registered with Apple, so macOS blocks it at first:
   click "Done", then System Settings → Privacy & Security → "Open Anyway".
3. Click through the installer and start OBS.

To uninstall, delete the folder `streambot-multistream.plugin` in
`~/Library/Application Support/obs-studio/plugins`.

## Installation (Linux)

For x86_64, OBS from the package sources or as a Flatpak.

1. Download [streambot-multistream-linux.tar.gz](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-linux.tar.gz) and quit OBS.
2. In the folder with the download:
   ```bash
   tar -xzf streambot-multistream-linux.tar.gz
   ./streambot-multistream/installieren.sh
   ```
3. Start OBS.

To uninstall: `./streambot-multistream/installieren.sh --entfernen`

## Requirement

OBS 31 or newer (Linux: 30 or newer), obs-websocket switched on and connected to the server
(Simulat-Streamer → Overview → OBS).

## Usage

- **Defining audio tracks:** OBS → Edit → Advanced Audio Properties. Tick there
  which source is on which track (e.g. music only on track 1).
- **Video:** The plugin uses the video encoder from OBS → Settings → Output → Streaming
  (encoder, bitrate, keyframe interval). If the normal OBS stream is running at the same time, encoding
  only takes place once.
- **Dock:** OBS → Docks → "Simulat-Streamer Multistream". Shows live time, bitrate, audio tracks and the
  state of every target (reported by the server every 2 seconds) and has a start/stop button.
- **Checklist:** If something is still open before the start, the start button in the dock (and the entry
  in the Tools menu) shows the checklist from the server first. “Start anyway” always works. You enter the
  items in Simulat-Streamer under Multistream → Checklist. Hotkey and “Start Streaming” do not ask.
- **Chat:** The “Chat” tab in the dock shows the chat of Twitch, YouTube and Kick together. At the
  bottom you write to all of them or to one platform. Emotes from Twitch, Kick, 7TV, BetterTTV
  and FrankerFaceZ appear as images, custom emojis of YouTube channels as text. Switch it on and off:
  “Settings” tab → “Show the chat tab”. It also works while the multistream is off.
- **Raid:** when you switch to the credits scene, a raid window opens if you want it to. "Raid immediately"
  starts the raid and opens your Twitch chat in the browser, where "Raid now" skips the countdown
  (settings: [Credits](../abspann-overlay/README.en.md)). After the start the window shows the countdown to the raid and has buttons for the Twitch chat, the Stream Manager and “Cancel raid”.
- **Test:** "Test: send only to the server" in the dock. The server then passes nothing on and
  reports video and level of every audio track back. For each audio track, the dock also shows which sources
  are on it and which targets it goes to.
- **Starting/stopping:** in the dock, in the Multistream tab of Simulat-Streamer, in the Tools menu, via hotkey
  (Settings → Hotkeys → "Start/Stop Simulat-Streamer multistream") or automatically with
  "Start Streaming" if this is ticked in the tab.
- If the connection is lost, the plugin reconnects up to 20 times.

Recording remains free and can be used as normal.

## Control via obs-websocket

Vendor `streambot`, called with `CallVendorRequest`:

| requestType | Data | Response |
|---|---|---|
| `einstellen` (configure) | `{url, spuren, abitrate?, mitStream?}` | `{ok}` |
| `start` | `{test?}` | `{ok, fehler}` |
| `stop` | – | `{ok}` |
| `status` | – | `{version, aktiv, verbindet, urlGesetzt, spuren, mitStream, fehler}` |
| `melden` (report) | `{eingang, tonspuren, ziele: [{name, tonspur, vodspur, zustand, fehler}], startcheck?: {an, offen, punkte, automatisch}}` | `{ok, sprache}` (for the dock; `sprache` is `de` or `en`, the server sends its messages accordingly) |
| `raidFenster` | `{vorschlaege: [{login, name, spiel, zuschauer, titel}], hinweis, kanal}` | `{ok}` (opens the raid window; `kanal` = your own Twitch channel for "Raid immediately") |
| `chat` | `{lauf, von, bis, liste, kanaele, bilder, bilderVergessen}` | `{an, stand, sprache, emotes}` (chat tab; `an` = switched on, `stand` = last number in the dock) |

## Building

Built by GitHub Actions on every change in this folder
(`.github/workflows/obs-plugin.yaml`). Locally on Windows with Visual Studio 2022 and CMake ≥ 3.28:

```
cmake --preset windows-x64
cmake --build --preset windows-x64 --config RelWithDebInfo
```

On a Mac the preset is `macos` (Xcode 16), on Linux `ubuntu-x86_64` (see the workflow for the packages).

Structure based on the official [obs-plugintemplate](https://github.com/obsproject/obs-plugintemplate)
(GPL-2.0). `src/obs-websocket-api.h` comes from [obs-websocket](https://github.com/obsproject/obs-websocket) (GPL-2.0).
