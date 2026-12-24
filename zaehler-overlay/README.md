# Zähler

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Zeigt Zahlen zum Stream an: Zuschauer, Follower, Subs, Bits, Spenden und mehr, zusammengezählt über Twitch, YouTube und Kick.

| Datei | Zweck |
|---|---|
| `zaehler.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `arten.js` | Liste aller Zähler |
| `einstellungen.json` | Auswahl, Reihenfolge, Beschriftung, Aussehen |

## Simulat-Streamer

1. Im Tab **Overlays** bei *Zähler* auf **Installieren** klicken.
2. Unter **Einstellungen** hakst du an, was zu sehen sein soll, sortierst die Zähler und wählst Leiste, Liste oder „einer nach dem anderen“.
3. Mit **+ Zähler** legst du weitere an, jeder mit eigener Auswahl, Position und eigenem Aussehen. In „Alle Overlays zusammen“ hat jeder seine eigene Ebene zum Verschieben.
4. Das Overlay ist automatisch in „Alle Overlays zusammen“ dabei.

YouTube und Kick zählen mit, wenn sie im Tab **Multistream** verbunden sind. Ein Zähler, für den es keine Zahl gibt (z. B. Twitch-Subs ohne Affiliate), wird ausgeblendet. Die Zähler „seit Streamstart“ beginnen bei jedem Stream bei 0.

**EVE Online:** Die Zähler *ISK verdient*, *ISK Gewinn* und *ISK pro Stunde* brauchen eine einmalige Anmeldung im Tab **Dienste** bei *EVE Online*. Der Kontostand selbst wird nie gezeigt. EVE Online liefert ihn nur alle zwei Minuten neu.

## URL-Parameter

`?nur=subs,follower` zeigt nur diese Zähler (IDs aus `arten.js`), z. B. für eine zweite Browserquelle · `?gruppe=z2` zeigt nur einen der angelegten Zähler (die Adresse gibt es in den Einstellungen) · `?position=oben-links` · `?test=1` zeigt Beispielzahlen · `?debug=1` zeigt den Verbindungsstatus.
