# Simulat-Streamer

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Your own streaming server by [Areadox Gaming](https://areadox.de/en/): it reacts to events from Twitch, YouTube and Kick, controls OBS, serves overlays and alerts and distributes your stream to several platforms. It runs without Windows, e.g. in a Linux VM at home or with a hosting provider, and is operated in the browser. Everything is free of charge and open source.

Not affiliated with the official Streamer.bot project. Actions from Streamer.bot can be imported.

> The web interface, the overlay settings pages, the program and the plugins are available in German and English. The language is chosen automatically and can be changed with *Sprache / Language* in the menu. The overlays shown on stream stay German unless their address contains `sprache=en`; if you copy the address from the English web interface, this is already included.

## Installing

**As a program on your PC, without your own server** ([guide](streambot-server/crates/programm/README.en.md)):

- Windows 10 and 11: [simulat-streamer-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-setup.exe)
- Mac with macOS 12 or newer, Apple chip and Intel: [simulat-streamer-mac.dmg](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-mac.dmg)
- Linux (x86_64): [simulat-streamer-linux.AppImage](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-linux.AppImage)

**As a server** on a Linux system with [Docker](https://docs.docker.com/engine/install/):

```bash
git clone https://github.com/areadox/simulat-streamer.git
cd simulat-streamer/streambot-server
sudo ./install.sh
```

The detailed guide is in [`streambot-server`](streambot-server/README.en.md). For the streaming PC there are also:

- OBS plugin for multistreaming: [Windows](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-setup.exe), [Mac](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-mac.pkg), [Linux](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-linux.tar.gz) ([guide](obs-plugin/README.en.md))
- [Stream Deck plugin](https://github.com/areadox/simulat-streamer/releases/download/streamdeck-plugin/de.areadox.streambot.streamDeckPlugin) for Windows and Mac ([guide](streamdeck-plugin/README.en.md))

## What is where

| Folder | What it does |
|---|---|
| [`alert-overlay`](alert-overlay/README.en.md) | Alerts for follows, subs, gift subs, bits and raids in cyberpunk style – with settings page, live preview, your own sounds and your own alerts |
| [`shoutout-overlay`](shoutout-overlay/README.en.md) | Shoutout card with profile picture in OBS, triggered via `!so`, on raids or when befriended streamers chat |
| [`vip-overlay`](vip-overlay/README.en.md) | Welcomes VIPs at their first chat message in the stream with profile picture, crown and their own sound |
| [`abspann-overlay`](abspann-overlay/README.en.md) | Transparent end credits with all followers, subscriptions, bits, raids, donations and chatters since the start of the stream |
| [`werbe-overlay`](werbe-overlay/README.en.md) | Promotional inserts for GitHub, Discord, website & co. – rotating automatically or by chat command, with settings page and live preview |
| [`sound-overlay`](sound-overlay/README.en.md) | Plays sounds from Simulat-Streamer actions as a browser source in OBS |
| [`roulette-overlay`](roulette-overlay/README.en.md) | Roulette wheel with your own fields: spins after a countdown and shows the drawn field in large type |
| [`spielautomat-overlay`](spielautomat-overlay/README.en.md) | Slot machine for chat: viewers bet their points, the machine slides into view and spins |
| [`zaehler-overlay`](zaehler-overlay/README.en.md) | Counters for viewers, followers, subs, bits, donations and more, added up across Twitch, YouTube and Kick |
| [`chat-overlay`](chat-overlay/README.en.md) | Chat from Twitch, YouTube and Kick in one shared window, with emotes and Super Chats |
| [`maskottchen-overlay`](maskottchen-overlay/README.en.md) | Brummbyte, a hovering robot bear: flies across the screen on follows, subs, bits, donations and raids and reacts to chat commands |
| [`eve-overlay`](eve-overlay/README.en.md) | EVE Online characters with portrait, corporation, alliance and ship |
| [`steam-overlay`](steam-overlay/README.en.md) | Current Steam game with playtime and achievements, new achievements pop up |
| [`musik-overlay`](musik-overlay/README.en.md) | Current track from Jellyfin Stream Music with cover and “Requested by …” |
| [`soundboard-overlay`](soundboard-overlay/README.en.md) | Soundboard for Simulat-Streamer: sounds with picture, GIF or video via button, chat command or channel points |
| [`subathon-overlay`](subathon-overlay/README.en.md) | The subathon timer from the [Subathon-Tool](https://github.com/areadox/Subathon-Tool) as an overlay for Simulat-Streamer, with control dock |
| [`streambot-server`](streambot-server/README.en.md) | Own re-creation of Streamer.bot in Rust that runs as a server without Windows (e.g. in a Linux VM), with web interface and Streamer.bot-compatible WebSocket for the overlays |
| [`obs-plugin`](obs-plugin/README.en.md) | OBS plugin "Simulat-Streamer Multistream": sends video and several audio tracks over one connection to Simulat-Streamer, which distributes them to Twitch, YouTube and Kick |
| [`streamdeck-plugin`](streamdeck-plugin/README.en.md) | Stream Deck plugin "Simulat-Streamer": run actions, start/stop and test the multistream, set title/game/tags |

You install the overlays in the server with one click in the *Overlays* tab. Each folder has its own guide.

Internally, folders, settings and files are still called `streambot` so that existing installations and plugins keep running without being set up again.

## More streaming tools by areadox

Each of these tools has its own repo with ready-made downloads:

- [Subathon-Tool](https://github.com/areadox/Subathon-Tool): subathon timer for OBS and Streamer.bot
- [CyberGiveaway](https://github.com/areadox/giveaway_tool): giveaway tool with OBS overlay
- [ChatGameOverlay](https://github.com/areadox/ChatGameOverlay): Twitch chat always on top of your game, plus YouTube and Kick via the server
- [Jellyfin Stream Music](https://github.com/areadox/jellyfin_overlay): music from your own Jellyfin server with now-playing overlay
- [Kanalwache](https://github.com/areadox/Kanalwache): starts watching automatically as soon as your favourite channels go live
- [areadox-blur](https://github.com/areadox/areadox-blur): blur plugin for OBS
- [Chat Collection](https://github.com/areadox/streamer-hilfen/tree/main/chat-collection): collecting game for Twitch chat

## Support

If the program helps you, I'd appreciate a coffee: [ko-fi.com/areadox](https://ko-fi.com/areadox) – voluntary, no strings attached.

## Reporting bugs

Something not working, or do you have an idea? [Report it here on GitHub](https://github.com/areadox/simulat-streamer/issues/new/choose), in English or German. In the web interface, use *About & report a bug*, where the version is already filled in. Reports are public: please do not include passwords, stream keys, tokens or overlay addresses.

## Licence

Copyright (C) 2026 areadox

Simulat-Streamer is free software under the **GNU Affero General Public License, version 3** or (at your option) any later version, see [LICENSE](LICENSE). You may use, modify and redistribute it free of charge, also commercially. Anyone who distributes a modified version or offers it to others over the network must also publish its source code under the AGPL. There is no warranty.

Exception: the OBS plugin in [`obs-plugin`](obs-plugin/README.en.md) is licensed under the GNU General Public License, version 2 or later, see [obs-plugin/LICENSE](obs-plugin/LICENSE).

### Open source software used

Simulat-Streamer contains software by many others, thank you! All components and their licence texts are in [lizenzen.txt](streambot-server/crates/sb-api/web/lizenzen.txt), in the web interface under *About & report a bug* and in the folder of the program. In addition:

- [FFmpeg](https://ffmpeg.org) for the multistream: in the Windows program as the unmodified build from [gyan.dev](https://www.gyan.dev/ffmpeg/builds/) (GPL-3.0), on Mac and Linux [built from source](streambot-server/crates/programm/paket/ffmpeg.sh) (LGPL-3.0) with [SRT](https://github.com/Haivision/srt) (MPL-2.0) and [OpenSSL](https://github.com/openssl/openssl) (Apache-2.0), in the Docker image from Debian
- [Tailscale](https://github.com/tailscale/tailscale) (BSD-3-Clause) and [Caddy](https://github.com/caddyserver/caddy) (Apache-2.0) as separate containers
- [ws](https://github.com/websockets/ws) (MIT) in the Stream Deck plugin
- [OBS Studio and obs-websocket](https://github.com/obsproject) (GPL-2.0-or-later) for the OBS plugin, see [FREMDE-LIZENZEN.txt](obs-plugin/FREMDE-LIZENZEN.txt)
- the fonts Orbitron, Rajdhani and Share Tech Mono (SIL OFL 1.1), loaded from Google Fonts

Names and logos of Twitch, YouTube, Kick, OBS and others belong to their owners. EVE Online and all images from it: © 2014 CCP hf. All rights reserved.

Until 24 December 2026 the project was located in [streamer-hilfen](https://github.com/areadox/streamer-hilfen); the history has moved with it. Older versions there and in the history are licensed under GPL-3.0-or-later.
