# Streambot-Server (Arbeitsname)

Ein eigener Nachbau von Streamer.bot in **Rust**, der ohne Windows als Serverdienst läuft, z. B. in einer Linux-VM unter Proxmox. Bedient wird er über eine Weboberfläche im Browser. **Mehrere Streamer** können sich einen Server teilen: Jeder hat einen eigenen Login, eigene Twitch- und OBS-Verbindungen, eigene Actions und einen eigenen Dateiordner. Overlays verbinden sich wie gewohnt per WebSocket, nur mit der Adresse des Servers statt `127.0.0.1`.

> **Status: erste Version (Etappe 2).** Kern, Twitch, OBS und die Overlays aus diesem Repo funktionieren. Viele Streamer.bot-Funktionen fehlen noch, siehe [Plan](docs/PLAN.md).

Nicht verbunden mit dem offiziellen Streamer.bot-Projekt.

## Was schon geht

| Bereich | Umfang |
|---|---|
| Actions | Trigger, Sub-Actions, Warteschlangen, Platzhalter `%argument%` und `~globaleVariable~` |
| Sub-Actions | Warten, Log, Argument setzen, globale Variablen, Action starten, Wenn/Sonst, Schleife, Abbruch, Zufallszahl, URL abrufen, Datei lesen/schreiben, JSON an Overlays, Skript, jede Modul-Funktion über `call` |
| Skripte | JavaScript statt C#, mit `CPH`-Objekt (`SendMessage`, `WebsocketBroadcastJson`, `GetGlobalVar` …) |
| Befehle | `!befehl` mit Aliasen, Rechten (Alle bis Nur Kanal) und Cooldowns |
| Timer | Abstand in Sekunden oder Cron-Ausdruck |
| Twitch | Anmeldung per Code (ohne Browser auf dem Server), Kanal- und Bot-Konto, Chat lesen und schreiben, Follow, Sub, Resub, Gift-Sub, Gift-Bomb, Bits, Raid, Kanalpunkte, Stream online/offline, First Words, Shoutout, Ankündigung, Titel/Spiel, beliebige Helix-Aufrufe |
| OBS | OBS WebSocket 5: Szene, Quellen, Filter, Ton, Stream/Aufnahme und jede andere Anfrage; Ereignisse wie Szenenwechsel |
| WebSocket-Server | Streamer.bot-kompatibel mit Passwort: `Authenticate`, `Subscribe`, `UnSubscribe`, `GetEvents`, `GetActions`, `DoAction`, `GetInfo`, `GetBroadcaster`, `GetCommands`, `GetGlobals`, `GetGlobal`, `SendMessage`, `ExecuteCodeTrigger` |
| Mehrere Benutzer | Eigener Login je Streamer, Admins verwalten Benutzer; Daten, Twitch, OBS, Actions und Dateien sind pro Benutzer getrennt |
| Weboberfläche | Status, Twitch-Anmeldung, OBS-Verbindung, Actions, Befehle, Timer, Variablen, Live-Log, Test-Ereignisse, Export/Import |

Getestet: Alert-, Shoutout- und Werbe-Overlay aus diesem Repo laufen unverändert im Browser gegen den Server (Anmeldung mit Passwort, Twitch-Ereignisse, Chatbefehle, Speichern über die Einstellseiten).

## Einrichten

### 1. Twitch-Anwendung anlegen

1. Auf [dev.twitch.tv/console/apps](https://dev.twitch.tv/console/apps) **Anwendung registrieren** (dein Twitch-Konto braucht dafür die Zwei-Faktor-Anmeldung).
2. Name frei wählen, **OAuth-Redirect-URL** `http://localhost`, Kategorie z. B. *Chat Bot*, **Client-Typ: Öffentlich**.
3. Unter *Verwalten* die **Client-ID** kopieren.

### 2. Server starten (Docker)

In der Linux-VM mit Docker und Docker Compose:

```bash
git clone https://github.com/areadox/streamer-hilfen.git
cd streamer-hilfen/streambot-server
cp .env.example .env
nano .env                    # erster Benutzer mit Passwort, WebSocket-Passwort, TWITCH_CLIENT_ID
docker compose up -d --build
```

Der erste Build dauert einige Minuten. Danach läuft der Server mit dem System mit (`restart: unless-stopped`). Die Datenbank liegt in `streambot-server/data/`.

### 3. Weboberfläche

`http://<server-ip>:8091/` öffnen und mit dem Benutzer und Passwort aus der `.env` anmelden (Standard-Benutzer `admin`).

- **Twitch:** bei *Kanal* auf *anmelden* klicken. Es erscheint ein Code, den du unter [twitch.tv/activate](https://www.twitch.tv/activate) eingibst. Optional genauso ein *Bot-Konto* (dazu am besten in einem privaten Browserfenster mit dem Bot-Konto anmelden).
- **OBS:** in OBS unter *Werkzeuge → WebSocket-Servereinstellungen* den Server einschalten und das Passwort ansehen. In der Weboberfläche die IP des Streaming-PCs, Port `4455` und das Passwort eintragen. Die Windows-Firewall muss Port 4455 im Heimnetz erlauben.

### 4. Weitere Streamer anlegen

Als Admin unter *Benutzer → Neuer Benutzer* Name und Passwort vergeben. Der neue Benutzer meldet sich mit seinen Daten an, verbindet sein eigenes Twitch und OBS und setzt unter *Übersicht → Mein Konto* ein **WebSocket-Passwort**.

Woran erkennt der Server, zu wem ein Overlay gehört? Am WebSocket-Passwort, das im Overlay steht (`?passwort=…`). Deshalb braucht bei mehreren Benutzern jeder ein eigenes WebSocket-Passwort; zweimal dasselbe lässt der Server nicht zu. Alternativ geht der Pfad `ws://<server-ip>:8080/u/<name>` (bei den Overlays `&endpoint=/u/<name>`), das unterstützen aber nicht alle Einstellseiten. Gibt es nur einen Benutzer, verhält sich der Server wie ein normales Streamer.bot.

Alle Benutzer teilen sich die Twitch-Anwendung (`TWITCH_CLIENT_ID`), melden sich aber jeweils mit ihrem eigenen Kanal an.

### 5. Overlays aus diesem Repo

1. In der Weboberfläche unter *Übersicht → Importieren* die Datei [`scripts/areadox-overlays.json`](scripts/areadox-overlays.json) einspielen. Das legt die Actions *Alerts speichern*, *Alerts Chat*, *Shoutout*, *Werbung speichern* und den Befehl *Shoutout* (`!so`, `!shoutout`) an.
2. Jeder Benutzer hat einen eigenen Dateiordner: im Docker-Setup `overlay-server/overlays/<name>`. Das passt zum Overlay-Server, wo die Overlays ohnehin unter `<kanal>/alert-overlay` usw. liegen. Die Skripte erwarten die Overlays in diesem Ordner unter `alert-overlay` und `werbe-overlay`. Liegen sie woanders, passe oben im Skript `ORDNER` an (Weboberfläche → Actions) oder ändere als Admin den Dateiordner des Benutzers.
3. In den Overlay-URLs in OBS die Adresse des Servers anhängen, z. B.
   `http://<server-ip>:8090/meinkanal/alert-overlay/follow-alert.html?host=<server-ip>&port=8080&passwort=<dein WebSocket-Passwort>`
   Das gilt auch für die Einstellseiten.
4. In der Weboberfläche unter *Test-Ereignis* einen Follow auslösen: Das Alert-Overlay sollte ihn zeigen.

## Von Streamer.bot umsteigen

- **Actions** bestehen aus Triggern und Sub-Actions im JSON-Format. Unter *Hilfe* in der Weboberfläche stehen alle Typen mit Beispiel, unter *Vorlage einfügen* gibt es fertige Bausteine.
- **Trigger** heißen wie die Ereignisse: `Twitch.Follow`, `Twitch.ChatMessage`, `Command.Triggered`, `Timer.Elapsed` … Mit `filter` schränkst du ein, z. B. `{"type": "Twitch.RewardRedemption", "filter": {"rewardName": "Hydrate"}}`.
- **C#** wird zu **JavaScript**. `CPH` und `args` gibt es weiterhin. Die vier C#-Skripte dieses Repos liegen übersetzt in [`scripts/`](scripts).
- **Argumente** heißen wie in Streamer.bot (`user`, `userName`, `userId`, `message`, `input0`, `rawInput`, `bits`, `viewers`, `tier` …).

## Entwicklung

```bash
cargo test            # alle Tests
cargo run -p streambot
```

Ohne Docker liest das Programm dieselben Umgebungsvariablen wie in `.env.example`; Daten landen dann in `./data`.

| Crate | Aufgabe |
|---|---|
| `sb-core` | Datenmodell, SQLite-Speicher, Event-Bus, Action-Engine, Befehle, Timer, Dateien |
| `sb-script` | JavaScript (QuickJS) mit `CPH`-Objekt |
| `sb-host` | Benutzer und ihre getrennten Instanzen |
| `sb-api` | Streamer.bot-kompatibler WebSocket-Server, HTTP-API, Weboberfläche |
| `sb-twitch` | Twitch-Anmeldung, EventSub, Helix |
| `sb-obs` | OBS WebSocket 5 |
| `streambot` | Das Programm |

## Umstieg von der Einzelbenutzer-Version

Wer von einer früheren Version mit nur einem Benutzer kommt: Beim ersten Start wird daraus automatisch der Benutzer aus `STREAMBOT_ADMIN_USER`; seine Daten und sein Dateiordner bleiben, wo sie waren.

## Sicherheit

Nur im Heimnetz betreiben und die Ports `8080` und `8091` nicht ins Internet freigeben. Setze ein Admin-Passwort und am besten auch ein WebSocket-Passwort. Skripte und Datei-Sub-Actions können nur im Dateiordner lesen und schreiben.

Copyright (C) 2026 areadox – GPL-3.0-or-later, siehe [LICENSE](../LICENSE)
