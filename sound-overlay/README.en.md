# Sound overlay

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Plays sounds from your actions in OBS, e.g. for channel points, commands or follows. It replaces playback on the PC, which Streamer.bot does under Windows, and is intended for [Simulat-Streamer](../streambot-server/README.en.md).

| File | Purpose |
|---|---|
| `sound.html` | the overlay (OBS browser source, invisible) |
| `sounds/` | your sound files |

## Setting it up

1. In the web interface of Simulat-Streamer, install `sound-overlay` under **Overlays**.
2. Copy the address of `sound-overlay/sound.html` and add it in OBS as a **browser source**. The size does not matter.
3. In the properties of the browser source, switch on **"Control audio via OBS"**. The sound then appears in the audio mixer and can be adjusted there.
4. Upload sounds: under *Overlays → Eigenes Overlay hochladen* (Upload your own overlay), enter `sound-overlay/sounds` as the folder and drag the files in.

## Using it in actions

Sub-action:

```json
{ "type": "playSound", "file": "tada.mp3", "volume": 0.8, "wait": true }
```

- `file`: a file name from `sound-overlay/sounds`, a path in the file folder (e.g. `alert-overlay/sounds/follow.mp3`) or an `https://` address
- `volume`: 0 to 1 (default 1)
- `wait`: `true` = the action only continues when the sound has finished

In a script: `CPH.PlaySound("tada.mp3", 0.8, true);` and `CPH.StopAllSounds();`

## Parameters

| Parameter | Effect |
|---|---|
| `?modus=nacheinander` | sounds wait for each other instead of overlapping |
| `?lautstaerke=0.5` | base volume for all sounds |
| `?debug=1` | shows the connection and the latest sounds |

In a normal browser (for testing) you have to click once so that sounds are allowed. This is not necessary in OBS.
