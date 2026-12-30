# Maskottchen

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Brummbyte, ein schwebender Roboterbär: fliegt bei Follows, Abos, Bits, Spenden und Raids durchs Bild, reagiert und nennt den Namen in einer Sprechblase.

| Datei | Zweck |
|---|---|
| `maskottchen.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `einstellungen.json` | Größe, Haltepunkt, abgeschaltete Reaktionen, eigene Texte |
| `reaktionen.js` | die mitgelieferten Reaktionen, Texte und Chatbefehle |

## Simulat-Streamer

1. Im Tab **Overlays** bei *Maskottchen* auf **Installieren** klicken.
2. Unter **Einstellungen** Größe und Haltepunkt wählen, Reaktionen abschalten und eigene Texte schreiben.

Er reagiert auf Ereignisse von Twitch, YouTube und Kick und auf Spenden über StreamElements, Streamlabs, Ko-fi und PayPal. Kommen mehrere hintereinander, bleibt er da, bis alle dran waren.

## Chatbefehle

`!winken` · `!tanzen` · `!umarmen` (auch `!hug`) · `!brumm`, höchstens alle 5 Sekunden einer.

## Aus einer eigenen Action steuern

```js
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'maskottchen', aktion: 'tanzen', name: 'Areadox' }));
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'maskottchen', text: 'Gleich geht es los!' }));
```

## URL-Parameter

`?groesse=150` (Prozent) · `?halt=80` (0 = links, 100 = rechts) · `?bleiben=1` bleibt immer im Bild · `?schlaf=10` Minuten ohne Chat, bis er dabei einschläft · `?test=1` spielt Beispiele ab.
