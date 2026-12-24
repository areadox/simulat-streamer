# Streamer-Hilfen

Kleine Helfer für Twitch-Streams mit OBS und dem Streambot-Server von [Areadox Gaming](https://areadox.de). Alles ist kostenlos und quelloffen.

| Ordner | Was es macht |
|---|---|
| [`alert-overlay`](alert-overlay) | Alerts für Follows, Subs, Gift-Subs, Bits und Raids im Cyberpunk-Stil – mit Einstellseite, Live-Vorschau, eigenen Sounds und eigenen Alerts |
| [`shoutout-overlay`](shoutout-overlay) | Shoutout-Karte mit Profilbild in OBS, ausgelöst über `!so`, bei Raids oder wenn befreundete Streamer chatten |
| [`vip-overlay`](vip-overlay) | Begrüßt VIPs bei ihrer ersten Chatnachricht im Stream mit Profilbild, Krone und eigenem Sound |
| [`abspann-overlay`](abspann-overlay) | Durchsichtiger Abspann mit allen Followern, Abos, Bits, Raids, Spenden und Chattern seit Streamstart |
| [`werbe-overlay`](werbe-overlay) | Werbe-Einblendungen für GitHub, Discord, Website & Co. – automatisch im Wechsel oder per Chatbefehl, mit Einstellseite und Live-Vorschau |
| [`chat-collection`](chat-collection) | Sammelspiel für den Twitch-Chat (z. B. `!eumel`) mit Truhen-Animation in OBS, als eigenes Programm oder OBS-Plugin, ohne Streamer.bot |
| [`sound-overlay`](sound-overlay) | Spielt Sounds aus Actions des Streambot-Servers als Browserquelle in OBS ab |
| [`roulette-overlay`](roulette-overlay) | Roulette-Rad mit eigenen Feldern: dreht sich nach einem Countdown und zeigt das gezogene Feld groß an |
| [`zaehler-overlay`](zaehler-overlay) | Zähler für Zuschauer, Follower, Subs, Bits, Spenden und mehr, zusammengezählt über Twitch, YouTube und Kick |
| [`chat-overlay`](chat-overlay) | Chat von Twitch, YouTube und Kick in einem gemeinsamen Fenster, mit Emotes und Super Chats |
| [`soundboard-overlay`](soundboard-overlay) | Soundboard für den Streambot-Server: Sounds mit Bild, GIF oder Video per Knopf, Chatbefehl oder Kanalpunkte |
| [`subathon-overlay`](subathon-overlay) | Der Subathon-Timer aus dem [Subathon-Tool](https://github.com/areadox/Subathon-Tool) als Overlay für den Streambot-Server, mit Steuer-Dock |
| [`streambot-server`](streambot-server) | Eigener Nachbau von Streamer.bot in Rust, der ohne Windows als Server läuft (z. B. in einer Linux-VM), mit Weboberfläche und Streamer.bot-kompatiblem WebSocket für die Overlays |
| [`obs-plugin`](obs-plugin) | OBS-Plugin „Streambot Multistream“: schickt Bild und mehrere Tonspuren über eine Verbindung an den Streambot-Server, der an Twitch, YouTube und Kick verteilt |
| [`streamdeck-plugin`](streamdeck-plugin) | Stream-Deck-Plugin „Streambot“: Actions ausführen, Multistream starten/stoppen und testen, Titel/Spiel/Tags setzen |

> **Umgezogen:** Der Server, die Overlays, das OBS-Plugin und das Stream-Deck-Plugin werden seit dem 24.12.2026 unter dem Namen **Simulat-Streamer** in [areadox/simulat-streamer](https://github.com/areadox/simulat-streamer) weiterentwickelt. Die Ordner hier bleiben auf dem Stand vom Umzug. Vorhandene Installationen wechseln mit dem nächsten `update` von selbst. `chat-collection` bleibt in diesem Repo.

Die Overlays laufen mit dem Streambot-Server: Dort installierst du sie mit einem Klick im Tab *Overlays*. Jeder Ordner hat eine eigene Anleitung.

## Weitere Streaming-Tools von areadox

Diese Tools haben jeweils ein eigenes Repo mit fertigen Downloads:

- [Subathon-Tool](https://github.com/areadox/Subathon-Tool): Subathon-Timer für OBS und Streamer.bot
- [CyberGiveaway](https://github.com/areadox/giveaway_tool): Giveaway-Tool mit OBS-Overlay
- [ChatGameOverlay](https://github.com/areadox/ChatGameOverlay): Twitch-Chat immer im Vordergrund über dem Spiel
- [Jellyfin Stream Music](https://github.com/areadox/jellyfin_overlay): Musik vom eigenen Jellyfin-Server mit Now-Playing-Overlay
- [Kanalwache](https://github.com/areadox/Kanalwache): schaut automatisch zu, sobald deine Lieblingskanäle live gehen
- [areadox-blur](https://github.com/areadox/areadox-blur): Weichzeichner-Plugin für OBS

## Lizenz

Copyright (C) 2026 areadox

Die Streamer-Hilfen sind freie Software: Sie dürfen sie unter den Bedingungen der **GNU General Public License, Version 3** oder (nach Ihrer Wahl) jeder späteren Version weitergeben und verändern – auch gewerblich. Wer eine veränderte Version weitergibt, muss deren Quellcode ebenfalls unter der GPL offenlegen. Sie werden ohne jede Gewährleistung bereitgestellt. Den vollständigen Text finden Sie in [LICENSE](LICENSE).
