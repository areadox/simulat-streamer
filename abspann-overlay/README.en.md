# End credits (Abspann)

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Transparent end credits for OBS: scrolls through all followers, subscriptions, bits, raids, donations, VIPs, moderators and chatters since the start of the stream and shows a closing text at the end.

| File | Purpose |
|---|---|
| `abspann.html` | The overlay (browser source 1920 × 1080) |
| `einstellungen.json` | Texts, speed, colours, sections, when it starts |

## How it works

From the start of the stream, Simulat-Streamer records who has followed, subscribed, gifted, cheered, donated, raided or written in chat. The list starts afresh with every new stream. The overlay fetches it with the WebSocket request `GetCredits`, just as with Streamer.bot.

**When it starts** (settings in Simulat-Streamer under Overlays → Credits):

- **Scene**: as soon as the configured scene (default "Abspann") becomes active in OBS. It fades out when you leave the scene.
- **On load**: immediately when the browser source is loaded (in OBS, tick "Refresh browser when scene becomes active").
- **Only by button**: via "▶ Test in OBS" or an action that sends `{"areadox":"abspann","aktion":"start"}` (`stop` fades it out).

## End of stream: raid and stopping

In the settings under "End of stream" (applies when switching to the configured scene):

- **Open raid window in OBS**: the OBS plugin "Simulat-Streamer Multistream" shows a window with the streamers you know from the shoutout list who are currently live, or you enter a channel. The server starts the raid on Twitch.
- **Raid immediately**: after a raid is started Twitch waits up to 90 seconds, and only Twitch's own "Raid now" button skips that; programs are not allowed to. The "Raid immediately" button in the raid window therefore starts the raid and opens your Twitch chat in the browser straight away, where you click "Raid now". You need to be signed in there with your channel. If the raid is already running, "Raid now …" in the dock opens the same window.
- **Mute microphone**: while the scene is live, all microphones or the selected audio source are muted. They are switched back on when you leave the scene, even after OBS has been restarted. Anything that was already muted stays muted.
- **End stream**: after the raid (as soon as Twitch carries it out, without a raid after the credits) or after the credits, in each case after the configured delay. The multistream and "Start Streaming" in OBS are stopped. Changing the scene beforehand cancels the stop.
- At the end of the scrolling text the overlay sends the WebSocket request `CreditsFertig`.

## URL parameters

`host`, `port`, `passwort` (appended by the server itself), `test=1` (sample data), `debug=1`, as well as `titel`, `schluss`, `tempo`, `szene`, `start`, `wiederholen=1` (title, closing text, speed, scene, start, repeat), which take precedence over `einstellungen.json`.
