# Mascot

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Brummbyte, a hovering robot bear: flies across the screen on follows, subs, bits, donations and raids, reacts and says the name in a speech bubble.

| File | Purpose |
|---|---|
| `maskottchen.html` | the overlay (OBS browser source 1920 × 1080) |
| `einstellungen.json` | size, stopping point, disabled reactions, your own texts |
| `reaktionen.js` | the bundled reactions, texts and chat commands |

## Simulat-Streamer

1. In the **Overlays** tab, click **Install** next to *Mascot*.
2. Under **Settings**, choose size and stopping point, switch off reactions and write your own texts.

He reacts to events from Twitch, YouTube and Kick and to donations via StreamElements, Streamlabs, Ko-fi and PayPal. If several arrive in a row, he stays until all of them have had their turn. The bundled texts are German.

## Chat commands

`!winken` (wave) · `!tanzen` (dance) · `!umarmen` (also `!hug`) · `!brumm` (growl), at most one every 5 seconds.

## Controlling him from your own action

```js
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'maskottchen', aktion: 'tanzen', name: 'Areadox' }));
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'maskottchen', text: 'Starting soon!' }));
```

## URL parameters

`?groesse=150` (size in percent) · `?halt=80` (0 = left, 100 = right) · `?bleiben=1` always stays on screen · `?schlaf=10` minutes without chat until he falls asleep while staying · `?test=1` plays samples.
