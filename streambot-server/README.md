# Streambot-Server (Arbeitsname)

Ein eigener Nachbau von Streamer.bot in **Rust**, der ohne Windows-Desktop als Serverdienst läuft, z. B. in einer Linux-VM unter Proxmox. Bedient wird er über eine Weboberfläche im Browser.

> **Status: Planung.** Hier gibt es noch keinen lauffähigen Code. Der Plan steht in [`docs/PLAN.md`](docs/PLAN.md).

## Ziel in einem Satz

Alles, was Streamer.bot kann (Trigger, Aktionen, Twitch, YouTube, Kick, OBS und die vielen Integrationen), soll Schritt für Schritt auch hier gehen, und die vorhandenen Overlays aus diesem Repo sollen ohne Änderung weiterlaufen.

## Etappen

1. **Planung:** Funktionsinventar und Architektur ([`docs/PLAN.md`](docs/PLAN.md))
2. **Kern plus erste Version:** Aktions-Engine, Twitch, OBS, Streamer.bot-kompatible WebSocket-API, Weboberfläche, Docker
3. **Integrationen ausbauen:** YouTube, Kick, Discord, Spenden-Dienste, Skriptsprache statt C#
4. **Kompatibilität:** Import von Streamer.bot-Exporten, restliche Integrationen

Nicht verbunden mit dem offiziellen Streamer.bot-Projekt.

Copyright (C) 2026 areadox – GPL-3.0-or-later, siehe [LICENSE](../LICENSE)
