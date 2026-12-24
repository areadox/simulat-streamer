# End credits (Abspann)

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Transparent end credits for OBS: scrolls through all followers, subscriptions, bits, raids, donations, VIPs, moderators and chatters since the start of the stream and shows a closing text at the end.

| File | Purpose |
|---|---|
| `abspann.html` | The overlay (browser source 1920 × 1080) |
| `einstellungen.json` | Texts, speed, colours, sections, when it starts |

## How it works

From the start of the stream, Simulat-Streamer records who has followed, subscribed, gifted, cheered, donated, raided or written in chat. The list starts afresh with every new stream. The overlay fetches it with the WebSocket request `GetCredits`, just as with Streamer.bot.

**When it starts** (settings in Simulat-Streamer under Overlays → Abspann):

- **Szene** (Scene): as soon as the configured scene (default "Abspann") becomes active in OBS. It fades out when you leave the scene.
- **Beim Laden** (On load): immediately when the browser source is loaded (in OBS, tick "Refresh browser when scene becomes active").
- **Nur per Knopf** (By button only): via "▶ In OBS testen" (Test in OBS) or an action that sends `{"areadox":"abspann","aktion":"start"}` (`stop` fades it out).

## End of stream: raid and stopping

In the settings under "Stream-Ende" (End of stream; applies when switching to the configured scene):

- **Raid-Fenster in OBS öffnen** (Open raid window in OBS): the OBS plugin "Simulat-Streamer Multistream" shows a window with the streamers you know from the shoutout list who are currently live, or you enter a channel. The server starts the raid on Twitch.
- **Stream beenden** (Stop the stream): after the raid (as soon as Twitch carries it out, without a raid after the credits) or after the credits, in each case after the configured delay. The multistream and "Start Streaming" in OBS are stopped. Changing the scene beforehand cancels the stop.
- At the end of the scrolling text the overlay sends the WebSocket request `CreditsFertig`.

## URL parameters

`host`, `port`, `passwort` (appended by the server itself), `test=1` (sample data), `debug=1`, as well as `titel`, `schluss`, `tempo`, `szene`, `start`, `wiederholen=1` (title, closing text, speed, scene, start, repeat), which take precedence over `einstellungen.json`.
