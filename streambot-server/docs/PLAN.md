# Plan: Simulat-Streamer

🇩🇪 Deutsch · [🇬🇧 English](PLAN.en.md)

Stand: 18.12.2026 · Etappe 1 abgeschlossen, Etappe 2 (erste Version) umgesetzt

Dieses Dokument legt fest, **was** nachgebaut wird, **in welcher Reihenfolge** und **wie** der Server aufgebaut ist. Am Ende stehen offene Fragen, die vor dem ersten Code geklärt sein sollten.

---

## 1. Rahmen

| Punkt | Entscheidung |
|---|---|
| Ziel | Eigener Klon von Streamer.bot, langfristig mit vollem Funktionsumfang |
| Sprache | Rust |
| Betrieb | Linux-VM unter Proxmox, als Docker-Container oder systemd-Dienst |
| Bedienung | Weboberfläche statt Windows-Programm |
| Lizenz | AGPL-3.0-or-later (OBS-Plugin: GPL-2.0-or-later) |
| Wichtigste Randbedingung | Die Overlays in diesem Repo (Alert, Shoutout, Werbung) laufen ohne Änderung weiter |

## 2. Was Streamer.bot heute kann

Laut [streamer.bot/features](https://streamer.bot/features) sind es rund **490 Trigger, 500 Sub-Actions und 30 Integrationen**. Das Grundprinzip ist einfach: Ein **Trigger** („wenn das passiert“) startet eine **Action**, die eine Liste von **Sub-Actions** („mach das“) nacheinander abarbeitet. Dazwischen fließen **Argumente** (z. B. `user`, `input0`, `viewers`).

### 2.1 Kern (Core)

Quelle: [docs.streamer.bot/api/sub-actions](https://docs.streamer.bot/api/sub-actions)

| Bereich | Inhalt |
|---|---|
| Actions | Action ausführen, Action/Gruppe/Sub-Action an- und abschalten, Gewichtung (Zufall) |
| Action Queues | Warteschlangen, blockierend oder parallel, pausieren, leeren, mischen |
| Argumente und Globals | Argument setzen, globale Variablen (dauerhaft oder flüchtig), Variablen pro Zuschauer |
| Logik | If/Else, Switch, While, Break/Continue, Zufallszahl, Eingabe holen, Delay |
| Befehle | Chatbefehle mit Aliasen, Cooldowns (global und pro Nutzer), Rechten, Gruppen |
| Timer | Wiederholende Timer, Cron-Zeitpläne |
| Dateien | Lesen, Schreiben, Zufallszeile, Datei-/Ordner-Überwachung (File Tail, File Watcher) |
| Netzwerk | URL abrufen, UDP senden |
| Punkte, Zitate, Gruppen | Zuschauerpunkte mit Bestenliste, Zitate-Datenbank, Nutzergruppen |
| Signale, eigene Events | Lokale Signale, Custom Event Trigger |
| Sounds | Sound abspielen, aus Ordner, stoppen |
| System | Tastendruck, Programm starten, Windows-Benachrichtigung, Prozess-Überwachung, Zwischenablage |
| Eingabegeräte | MIDI, Controller, Hotkeys, Sprachsteuerung |
| C# | Eigener Code mit Zugriff auf alles über das `CPH`-Objekt |
| Server | WebSocket-Server (Requests und Events), HTTP-Server, UDP-Server, WebSocket-Clients |

### 2.2 Plattformen

| Plattform | Umfang (Trigger / Sub-Actions) | Typische Funktionen |
|---|---|---|
| Twitch | 131 / 106 | Chat, Follows, Subs, Gift-Subs, Bits, Raids, Kanalpunkte, Umfragen, Vorhersagen, Hype Train, Werbung, Shoutouts, Moderation, Shared Chat, Guest Star |
| YouTube | 26 / 12 | Chat, Mitgliedschaften, Super Chats, Stream-Steuerung |
| Kick | 18 / 27 | Chat, Follows, Subs, Moderation, Kanalinfo |
| Joystick.tv | – | Tips, Tip-Ziele, Subathon |

### 2.3 Streaming-Software

OBS Studio (WebSocket 4 und 5, 29 Sub-Actions), Meld Studio, Streamlabs Desktop, PolyPop.

### 2.4 Weitere Integrationen

| Gruppe | Dienste |
|---|---|
| Spenden und Shops | StreamElements, Streamlabs, Ko-fi, Patreon, Fourthwall, TipeeeStream, Pally.gg, Throne, TreatStream, Shopify, DonorDrive, Streamloots |
| Chat und Automatisierung | Discord (Webhooks), IFTTT, Crowd Control |
| VTuber | VTube Studio, T.I.T.S., mtion, Streamfog |
| Hardware und Geräte | Elgato (Stream Deck, Wave Link, Camera Hub, Control Center, Studio), OBSBOT, Lumia Stream |
| Audio | Voicemod, Speaker.bot (Text-to-Speech) |
| Sonstiges | HypeRate.io und Pulsoid (Puls), Pronomen-API |

### 2.5 Was diese Repo-Overlays wirklich benutzen

Ein Blick in `alert-overlay`, `shoutout-overlay` und `werbe-overlay` zeigt den Pflichtteil der Kompatibilität:

- **WebSocket-Requests:** `Authenticate` (Challenge mit SHA-256), `Subscribe`, `DoAction`
- **Events:** `General.Custom` und `Twitch.ChatMessage`
- **Adresse:** `ws://127.0.0.1:8080/` bzw. konfigurierbar
- **C#-Aufrufe:** `CPH.WebsocketBroadcastJson`, `CPH.SendMessage`, `CPH.TwitchSendShoutoutByLogin`, `CPH.TwitchGetExtendedUserInfoByLogin`, `CPH.GetGlobalVar`, `CPH.SetGlobalVar`

Wenn genau das funktioniert, laufen alle drei Overlays.

## 3. Was auf einem Server anders ist

Ein Teil der Funktionen hängt am Windows-PC und kann in einer VM nicht direkt laufen:

| Funktion | Problem in der VM | Lösung |
|---|---|---|
| Sounds abspielen | Die VM hat keinen Lautsprecher | Sounds über eine **Audio-Browserquelle in OBS** ausgeben (der Server schickt „spiel X“ per WebSocket) |
| Tastendruck, Programm starten, Zwischenablage, Prozess-Überwachung, Benachrichtigungen | Brauchen den Streaming-PC | Kleiner optionaler **PC-Agent** (ebenfalls Rust), der sich mit dem Server verbindet und das lokal ausführt |
| MIDI, Controller, Hotkeys, Sprachsteuerung | Geräte hängen am PC | ebenfalls über den PC-Agent |
| Voicemod, Elgato-Apps, VTube Studio | Laufen lokal auf dem PC | Direkt übers Heimnetz ansprechen, wo die App das erlaubt, sonst über den PC-Agent |
| C#-Code | Keine .NET-Laufzeit im Rust-Programm | Eingebettete Skriptsprache mit einem `CPH`-ähnlichen Objekt (siehe 4.4) |
| Webhooks (Kick, Ko-fi, Patreon u. a.) | Brauchen eine öffentlich erreichbare HTTPS-Adresse | Optional per Cloudflare Tunnel oder Reverse Proxy; Twitch (EventSub WebSocket) braucht das **nicht** |
| Anmeldung bei Twitch/YouTube | Kein Browser auf dem Server | Device-Code-Anmeldung (Code am Handy/PC eingeben) bzw. OAuth über die Weboberfläche |
| Sicherheit | Der Server ist im Netz erreichbar, nicht nur auf 127.0.0.1 | Login für die Weboberfläche, Passwort für die WebSocket-API, Tokens verschlüsselt speichern |

## 4. Architektur

### 4.1 Überblick

```
                 ┌──────────────────────── Simulat-Streamer (Linux-VM) ────────────────────────┐
 Twitch/YouTube ─┤ Plattform-Module ─┐                                                           │
 Kick/Discord ───┤                   ├─► Event-Bus ─► Trigger-Abgleich ─► Action-Engine ──┐      │
 OBS ────────────┤ Integrations-     │      ▲                              (Queues, Logik, │      │
 Spenden-Dienste ┤ Module ───────────┘      │                               Skripte)       │      │
                 │                          │                                              ▼      │
 Overlays (OBS) ◄┤ WebSocket-Server (Streamer.bot-kompatibel, :8080) ◄──── Ausgaben ◄──────┘      │
 Browser ───────►┤ Weboberfläche + HTTP-API (:8090)                                               │
 PC-Agent ◄─────►┤ Agent-Schnittstelle                                                            │
                 │ SQLite (Einstellungen, Actions, Globals, Punkte, Zitate, Tokens)               │
                 └────────────────────────────────────────────────────────────────────────────────┘
```

### 4.2 Aufteilung in Crates (Cargo-Workspace)

| Crate | Aufgabe |
|---|---|
| `sb-core` | Gemeinsame Typen: Event, Argumente, Action, Trigger, Sub-Action; Event-Bus |
| `sb-engine` | Führt Actions aus: Queues, Logik, Variablen, Befehle, Cooldowns, Timer, Cron |
| `sb-store` | SQLite-Zugriff, Migrationen, Import/Export |
| `sb-script` | Eingebettete Skriptsprache und das `CPH`-Objekt |
| `sb-api` | WebSocket-Server (kompatibel), HTTP-Server, UDP-Server, Weboberfläche ausliefern |
| `sb-twitch`, `sb-youtube`, `sb-kick` | Je eine Plattform: Anmeldung, Events rein, Aktionen raus |
| `sb-obs` | OBS WebSocket 5 |
| `sb-integrations-*` | Weitere Dienste, jeweils klein und einzeln abschaltbar |
| `sb-agent` | Der optionale PC-Agent für Windows |
| `streambot` | Das Programm selbst: lädt Konfiguration, startet alles |

Jedes Plattform- und Integrations-Modul implementiert dieselbe Schnittstelle (verbinden, Events liefern, Sub-Actions anbieten). So kommen neue Integrationen dazu, ohne den Kern anzufassen.

### 4.3 Bibliotheken (Vorschlag)

| Zweck | Crate |
|---|---|
| Async-Laufzeit | `tokio` |
| HTTP, WebSocket-Server, Weboberfläche | `axum` |
| Datenbank | `sqlx` mit SQLite |
| Twitch (Helix, EventSub, OAuth) | `twitch_api`, `twitch_oauth2` |
| OBS | `obws` |
| HTTP-Client | `reqwest` |
| JSON | `serde`, `serde_json` |
| Zeitpläne | `cron` bzw. `tokio-cron-scheduler` |
| Logging | `tracing` |
| Skriptsprache | `rquickjs` (JavaScript) oder `rhai` oder `mlua` (Lua), siehe offene Fragen |
| Weboberfläche in die Binärdatei packen | `rust-embed` |

### 4.4 Skripte statt C#

C# lässt sich in Rust nicht sinnvoll ausführen. Vorschlag: **JavaScript** über QuickJS (`rquickjs`), weil die Overlays ohnehin in JavaScript geschrieben sind. Skripte bekommen ein `CPH`-Objekt mit denselben Methodennamen wie in Streamer.bot (`CPH.SendMessage(...)`, `CPH.GetGlobalVar(...)` usw.) und die Argumente als `args`. Die vorhandenen C#-Skripte müssen einmalig nach JavaScript übersetzt werden, die Logik bleibt gleich.

### 4.5 Twitch-Anbindung

- Events über **EventSub WebSocket** (kein offener Port nötig)
- Chat lesen über EventSub `channel.chat.message`, schreiben über die Helix-API (IRC wird von Twitch zurückgefahren)
- Zwei Konten wie bei Streamer.bot: **Broadcaster** und optional **Bot-Konto**
- Anmeldung per Device-Code-Flow oder OAuth-Weiterleitung über die Weboberfläche

### 4.6 Weboberfläche

Ersetzt das Windows-Fenster: Actions und Sub-Actions bearbeiten, Trigger zuordnen, Befehle, Timer, Konten verbinden, Live-Log der Events, Globals ansehen. Vorschlag: Svelte mit TypeScript, fertig gebaut in die Rust-Binärdatei eingebettet, damit es nur **eine Datei bzw. ein Container** ist.

### 4.7 Betrieb in der Proxmox-VM

- Docker-Image (passt zum vorhandenen `overlay-server`) oder einzelne Binärdatei mit systemd-Unit
- Daten in einem Volume (`/data`: SQLite, Sounds, Logs)
- Ports: `8080` WebSocket-API, `8090`-Bereich für Weboberfläche (genaue Nummer abstimmen, `overlay-server` nutzt schon 8090)
- Overlays verbinden sich künftig mit `ws://<server-ip>:8080/` statt `127.0.0.1`; das geht über die vorhandenen Einstellungen bzw. URL-Parameter

## 5. Etappen und Reihenfolge

### Etappe 2: Kern plus erste Version (Ziel: die eigenen Overlays laufen) – umgesetzt

Alle Punkte unten sind umgesetzt. Abweichungen vom ursprünglichen Plan:
- Speicher mit `rusqlite` statt `sqlx` (einfacher, kein Async nötig).
- Twitch und OBS ohne die Crates `twitch_api` und `obws`, sondern direkt über HTTP/WebSocket. Dafür gibt es `twitch.helix` und `obs.request` für alle Anfragen.
- Weboberfläche zunächst ohne Svelte: einfaches HTML/JavaScript ohne Build-Schritt, Actions werden als JSON bearbeitet, Skripte in eigenen Feldern.
- Die C#-Skripte der Overlays liegen als JavaScript in `scripts/` und lassen sich mit `scripts/areadox-overlays.json` importieren.

1. Cargo-Workspace, Konfiguration, SQLite, Logging, Docker-Image
2. Event-Bus und Action-Engine mit den wichtigsten Core-Sub-Actions: Delay, If/Else, Argumente, Globals, Log, Action ausführen, URL abrufen, Datei lesen/schreiben
3. Befehle mit Cooldowns und Rechten, Timer
4. Twitch: Anmeldung, Chat, Follow, Sub, Gift-Sub, Bits, Raid, Kanalpunkte, Shoutout, Nutzerinfo
5. WebSocket-Server kompatibel zu Streamer.bot: `Authenticate`, `Subscribe`, `UnSubscribe`, `DoAction`, `GetActions`, `GetEvents`, `GetInfo`, `General.Custom`, Twitch-Events
6. Skripte (JavaScript) mit den `CPH`-Methoden, die die Overlays brauchen
7. OBS WebSocket 5: Szenen, Quellen, Filter, Aufnahme/Stream
8. Weboberfläche, zunächst schlicht
9. **Abnahme:** Alert-, Shoutout- und Werbe-Overlay laufen gegen den neuen Server

### Zwischenschritt: mehrere Benutzer – umgesetzt

Mehrere Streamer teilen sich einen Server (Crate `sb-host`): eigener Login, eigene Datenbank unter `data/users/<name>/`, eigener Dateiordner, eigene Twitch- und OBS-Verbindungen. Der WebSocket-Server ordnet Overlays über ihr WebSocket-Passwort (oder den Pfad `/u/<name>`) dem richtigen Benutzer zu. Eine bestehende Einzelbenutzer-Installation wird beim ersten Start zum Admin-Benutzer.

### Zwischenschritt: Overlays direkt vom Server (erledigt, 18.12.2026)

- Server liefert die Dateien jedes Benutzers unter `/o/<name>-<schlüssel>/…` aus und hängt Verbindungsdaten automatisch an.
- Mitgelieferte Overlays mit einem Klick installieren (inkl. Actions), eigene Dateien und Ordner per Upload.
- Tab „Overlays“ in der Weboberfläche mit kopierbaren OBS-Adressen.

### Etappe 3: Integrationen ausbauen

- ~~Restliche Twitch-Funktionen (Umfragen, Vorhersagen, Hype Train, Werbung, Moderation)~~ erledigt 19.12.2026; offen: Shared Chat, Kanalpunkte-Belohnungen verwalten
- ~~YouTube, Kick~~ erledigt 24.12.2026 (Chat, Ereignisse, gemeinsames Chat-Overlay; `sb-multistream/src/chat.rs`)
- ~~Sounds über die Audio-Browserquelle~~ erledigt 19.12.2026 (sound-overlay); Punkte, Zitate, Nutzergruppen erledigt 19.12.2026 (Crate sb-community, Tab „Community“); ~~Action Queues~~ erledigt 19.12.2026 (anhalten/fortsetzen/leeren, Verlauf, Zufallsschritt, Actions/Befehle/Timer schalten, tägliche Sicherung)
- ~~Discord-Webhooks~~ erledigt 19.12.2026 (inkl. Live-Meldung); ~~StreamElements, Streamlabs, Ko-fi~~ erledigt 19.12.2026 (Crate sb-donations); offen: weitere Spendendienste
- HTTP- und UDP-Server, WebSocket-Clients

### Etappe 4: Kompatibilität und Rest

- ~~Import von Streamer.bot-Exporten (Actions, Befehle, Timer), soweit sinnvoll übersetzbar~~ erledigt 19.12.2026; C#-Code wird seit 20.12.2026 automatisch nach JavaScript übersetzt
- PC-Agent für Tastendruck, Programme, MIDI, Controller usw.
- Restliche Integrationen (Elgato, VTube Studio, Voicemod, Meld, Streamlabs Desktop u. a.)
- Restliche WebSocket-Requests (`GetCommands`, `GetGlobals`, `GetCredits`, `GetActiveViewers`, `SendMessage` …)

## 6. Offene Fragen

1. ~~Name~~: Simulat-Streamer (24.12.2026). Interne Namen wie `streambot-server/`, `STREAMBOT_…` und die Container heißen weiter so, damit vorhandene Installationen laufen.
2. ~~Skriptsprache~~: entschieden für JavaScript (QuickJS).
3. ~~Weboberfläche~~: grafischer Action-Editor gebaut (19.12.2026), weiter ohne Framework.
4. **Erste Plattform neben Twitch:** YouTube oder Kick zuerst?
5. **Öffentliche Erreichbarkeit:** Soll der Server von außen erreichbar sein (für Webhooks), oder bleibt er nur im Heimnetz?
6. **PC-Agent:** Wird er überhaupt gebraucht, oder reichen Sounds über OBS?
7. ~~Eigenes Repo~~: seit 24.12.2026 `areadox/simulat-streamer`, vorher `areadox/streamer-hilfen`.
