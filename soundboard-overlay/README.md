# Soundboard

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Sounds mit Bild, GIF oder Video: per Chatbefehl, Kanalpunkte-Belohnung oder Knopfdruck im Simulat-Streamer.

## Einrichten

1. Im Tab **Overlays** bei *Soundboard* auf **Installieren** klicken. Dabei entsteht die Action **Soundboard**.
2. In OBS reicht der gemeinsame Link unter *Alle Overlays zusammen*. Dort legst du auch fest, wo GIFs erscheinen. Einzeln geht es mit *Adresse kopieren* bei `soundboard` (Browserquelle 1920 × 1080, „Audio über OBS steuern“ an).
3. Im Tab **Soundboard** Einträge anlegen: Name, Sound, Bild/GIF/Video, optional Chatbefehl (z. B. `!airhorn`) und Kanalpunkte-Belohnung.

## Gut zu wissen

- Einträge laufen nacheinander, damit sich nichts überlagert. Mit `?modus=gleichzeitig` an der Overlay-Adresse sofort.
- Ohne feste Dauer bleibt das Bild so lange, wie Sound oder Video laufen (Bilder ohne Sound: 4 Sekunden).
- Hat ein Video eigenen Ton und du wählst keinen Sound, läuft der Ton des Videos.
- Der Text unter dem Bild kennt `%user%` (wer es ausgelöst hat) und `%name%`.
- Pro Eintrag einstellbar: Position (auch zufällig), Animation (Reinzoomen, Einblenden, von oben/unten/links/rechts, Hüpfen, Reindrehen, keine) und Textfarbe.
- Für den Chatbefehl: wer ihn nutzen darf (alle, Abonnenten und VIPs, VIPs, Moderatoren), Abklingzeit insgesamt und pro Zuschauer, dazu eine Chatnachricht beim Auslösen.
- Alles liegt im Dateiordner unter `soundboard-overlay/` (`soundboard.json` und `medien/`).

Copyright (C) 2026 areadox – AGPL-3.0-or-later
