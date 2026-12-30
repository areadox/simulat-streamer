# Simulat-Streamer

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Dein eigener Streaming-Server von [Areadox Gaming](https://areadox.de): Er reagiert auf Ereignisse aus Twitch, YouTube und Kick, steuert OBS, liefert Overlays und Alerts aus und verteilt deinen Stream an mehrere Plattformen. Er läuft ohne Windows, z. B. in einer Linux-VM zu Hause oder bei einem Hoster, und wird im Browser bedient. Alles ist kostenlos und quelloffen.

Nicht verbunden mit dem offiziellen Streamer.bot-Projekt. Actions aus Streamer.bot lassen sich importieren.

> Weboberfläche, Einstellseiten der Overlays, Programm und Plugins gibt es auf Deutsch und Englisch. Die Sprache wird automatisch gewählt und lässt sich im Menü unter *Sprache / Language* umstellen. Die Overlays im Stream bleiben deutsch, außer ihre Adresse enthält `sprache=en`; kopierst du die Adresse aus der englischen Weboberfläche, ist das schon drin.

## Installieren

**Als Programm auf deinem PC, ohne eigenen Server** ([Anleitung](streambot-server/crates/programm)):

- Windows 10 und 11: [simulat-streamer-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-setup.exe)
- Mac ab macOS 12, Apple-Chip und Intel: [simulat-streamer-mac.dmg](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-mac.dmg)
- Linux (x86_64): [simulat-streamer-linux.AppImage](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-linux.AppImage)

**Als Server** auf einem Linux-System mit [Docker](https://docs.docker.com/engine/install/):

```bash
git clone https://github.com/areadox/simulat-streamer.git
cd simulat-streamer/streambot-server
sudo ./install.sh
```

Die ausführliche Anleitung steht bei [`streambot-server`](streambot-server). Für den Streaming-PC gibt es dazu:

- OBS-Plugin für den Multistream: [Windows](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-setup.exe), [Mac](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-mac.pkg), [Linux](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-linux.tar.gz) ([Anleitung](obs-plugin))
- [Stream-Deck-Plugin](https://github.com/areadox/simulat-streamer/releases/download/streamdeck-plugin/de.areadox.streambot.streamDeckPlugin) für Windows und Mac ([Anleitung](streamdeck-plugin))

## Was wo liegt

| Ordner | Was es macht |
|---|---|
| [`alert-overlay`](alert-overlay) | Alerts für Follows, Subs, Gift-Subs, Bits und Raids im Cyberpunk-Stil – mit Einstellseite, Live-Vorschau, eigenen Sounds und eigenen Alerts |
| [`shoutout-overlay`](shoutout-overlay) | Shoutout-Karte mit Profilbild in OBS, ausgelöst über `!so`, bei Raids oder wenn befreundete Streamer chatten |
| [`vip-overlay`](vip-overlay) | Begrüßt VIPs bei ihrer ersten Chatnachricht im Stream mit Profilbild, Krone und eigenem Sound |
| [`abspann-overlay`](abspann-overlay) | Durchsichtiger Abspann mit allen Followern, Abos, Bits, Raids, Spenden und Chattern seit Streamstart |
| [`werbe-overlay`](werbe-overlay) | Werbe-Einblendungen für GitHub, Discord, Website & Co. – automatisch im Wechsel oder per Chatbefehl, mit Einstellseite und Live-Vorschau |
| [`sound-overlay`](sound-overlay) | Spielt Sounds aus Actions des Simulat-Streamers als Browserquelle in OBS ab |
| [`roulette-overlay`](roulette-overlay) | Roulette-Rad mit eigenen Feldern: dreht sich nach einem Countdown und zeigt das gezogene Feld groß an |
| [`spielautomat-overlay`](spielautomat-overlay) | Spielautomat für den Chat: Zuschauer setzen ihre Punkte, der Automat fährt ins Bild und dreht |
| [`zaehler-overlay`](zaehler-overlay) | Zähler für Zuschauer, Follower, Subs, Bits, Spenden und mehr, zusammengezählt über Twitch, YouTube und Kick |
| [`chat-overlay`](chat-overlay) | Chat von Twitch, YouTube und Kick in einem gemeinsamen Fenster, mit Emotes und Super Chats |
| [`maskottchen-overlay`](maskottchen-overlay) | Brummbyte, ein schwebender Roboterbär: fliegt bei Follows, Abos, Bits, Spenden und Raids durchs Bild und reagiert auf Chatbefehle |
| [`eve-overlay`](eve-overlay) | EVE-Online-Charaktere mit Porträt, Corporation, Allianz und Schiff |
| [`steam-overlay`](steam-overlay) | Aktuelles Steam-Spiel mit Spielzeit und Erfolgen, neue Erfolge werden eingeblendet |
| [`musik-overlay`](musik-overlay) | Laufendes Lied aus Jellyfin Stream Music mit Cover und „Wunsch von …“ |
| [`soundboard-overlay`](soundboard-overlay) | Soundboard für den Simulat-Streamer: Sounds mit Bild, GIF oder Video per Knopf, Chatbefehl oder Kanalpunkte |
| [`subathon-overlay`](subathon-overlay) | Der Subathon-Timer aus dem [Subathon-Tool](https://github.com/areadox/Subathon-Tool) als Overlay für den Simulat-Streamer, mit Steuer-Dock |
| [`streambot-server`](streambot-server) | Eigener Nachbau von Streamer.bot in Rust, der ohne Windows als Server läuft (z. B. in einer Linux-VM), mit Weboberfläche und Streamer.bot-kompatiblem WebSocket für die Overlays |
| [`obs-plugin`](obs-plugin) | OBS-Plugin „Simulat-Streamer Multistream“: schickt Bild und mehrere Tonspuren über eine Verbindung an den Simulat-Streamer, der an Twitch, YouTube und Kick verteilt |
| [`streamdeck-plugin`](streamdeck-plugin) | Stream-Deck-Plugin „Simulat-Streamer“: Actions ausführen, Multistream starten/stoppen und testen, Titel/Spiel/Tags setzen |

Die Overlays installierst du im Server mit einem Klick im Tab *Overlays*. Jeder Ordner hat eine eigene Anleitung.

Ordner, Einstellungen und Dateien heißen intern noch `streambot`, damit vorhandene Installationen und Plugins ohne Neueinrichtung weiterlaufen.

## Weitere Streaming-Tools von areadox

Diese Tools haben jeweils ein eigenes Repo mit fertigen Downloads:

- [Subathon-Tool](https://github.com/areadox/Subathon-Tool): Subathon-Timer für OBS und Streamer.bot
- [CyberGiveaway](https://github.com/areadox/giveaway_tool): Giveaway-Tool mit OBS-Overlay
- [ChatGameOverlay](https://github.com/areadox/ChatGameOverlay): Twitch-Chat immer im Vordergrund über dem Spiel, über den Server auch YouTube und Kick
- [Jellyfin Stream Music](https://github.com/areadox/jellyfin_overlay): Musik vom eigenen Jellyfin-Server mit Now-Playing-Overlay
- [Kanalwache](https://github.com/areadox/Kanalwache): schaut automatisch zu, sobald deine Lieblingskanäle live gehen
- [areadox-blur](https://github.com/areadox/areadox-blur): Weichzeichner-Plugin für OBS
- [Chat Collection](https://github.com/areadox/streamer-hilfen/tree/main/chat-collection): Sammelspiel für den Twitch-Chat

## Unterstützen

Wenn dir das Programm hilft, freue ich mich über einen Kaffee: [ko-fi.com/areadox](https://ko-fi.com/areadox) – freiwillig und ohne Gegenleistung.

## Fehler melden

Etwas geht nicht oder du hast eine Idee? [Melde es hier auf GitHub](https://github.com/areadox/simulat-streamer/issues/new/choose), auf Deutsch oder Englisch. In der Weboberfläche geht es unter *Über & Fehler melden*, dort ist die Version schon eingetragen. Meldungen sind öffentlich: bitte keine Passwörter, Stream-Keys, Tokens oder Overlay-Adressen mitschicken.

## Lizenz

Copyright (C) 2026 areadox

Simulat-Streamer ist freie Software unter der **GNU Affero General Public License, Version 3** oder (nach deiner Wahl) jeder späteren Version, siehe [LICENSE](LICENSE). Du darfst ihn kostenlos nutzen, verändern und weitergeben, auch gewerblich. Wer eine veränderte Version weitergibt oder anderen über das Netz anbietet, muss deren Quellcode ebenfalls unter der AGPL offenlegen. Es gibt keine Gewährleistung.

Ausnahme: Das OBS-Plugin in [`obs-plugin`](obs-plugin) steht unter der GNU General Public License, Version 2 oder später, siehe [obs-plugin/LICENSE](obs-plugin/LICENSE).

### Verwendete Open-Source-Software

Im Simulat-Streamer steckt Software von vielen anderen, danke dafür! Alle Bestandteile mit ihren Lizenztexten stehen in [lizenzen.txt](streambot-server/crates/sb-api/web/lizenzen.txt), in der Weboberfläche unter *Über & Fehler melden* und im Ordner des Programms. Dazu kommen:

- [FFmpeg](https://ffmpeg.org) für den Multistream: im Windows-Programm als unveränderte Fassung von [gyan.dev](https://www.gyan.dev/ffmpeg/builds/) (GPL-3.0), auf Mac und Linux [selbst gebaut](streambot-server/crates/programm/paket/ffmpeg.sh) (LGPL-3.0) mit [SRT](https://github.com/Haivision/srt) (MPL-2.0) und [OpenSSL](https://github.com/openssl/openssl) (Apache-2.0), im Docker-Image aus Debian
- [Tailscale](https://github.com/tailscale/tailscale) (BSD-3-Clause) und [Caddy](https://github.com/caddyserver/caddy) (Apache-2.0) als eigene Container
- [ws](https://github.com/websockets/ws) (MIT) im Stream-Deck-Plugin
- [OBS Studio und obs-websocket](https://github.com/obsproject) (GPL-2.0-or-later) beim OBS-Plugin, siehe [FREMDE-LIZENZEN.txt](obs-plugin/FREMDE-LIZENZEN.txt)
- die Schriften Orbitron, Rajdhani und Share Tech Mono (SIL OFL 1.1), geladen von Google Fonts

Namen und Logos von Twitch, YouTube, Kick, OBS und anderen gehören ihren Inhabern. EVE Online und alle Bilder daraus: © 2014 CCP hf. All rights reserved.

Bis zum 24.12.2026 lag das Projekt in [streamer-hilfen](https://github.com/areadox/streamer-hilfen), der Verlauf ist mit umgezogen. Ältere Stände dort und im Verlauf stehen unter GPL-3.0-or-later.
