# Simulat-Streamer: der Server

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Ein eigener Nachbau von Streamer.bot in **Rust**, der ohne Windows als Serverdienst läuft, z. B. in einer Linux-VM unter Proxmox. Bedient wird er über eine Weboberfläche im Browser. **Mehrere Streamer** können sich einen Server teilen: Jeder hat einen eigenen Login, eigene Twitch- und OBS-Verbindungen, eigene Actions und einen eigenen Dateiordner. Overlays verbinden sich wie gewohnt per WebSocket, nur mit der Adresse des Servers statt `127.0.0.1`.

> **Status: erste Version (Etappe 2).** Kern, Twitch, OBS und die Overlays aus diesem Repo funktionieren. Viele Streamer.bot-Funktionen fehlen noch, siehe [Plan](docs/PLAN.md).

> Die Weboberfläche gibt es auf Deutsch und Englisch. Sie richtet sich nach der Sprache des Browsers; *Sprache / Language* im Menü stellt sie fest ein. Mitgelieferte Actions, Chat-Befehle und Chatnachrichten des Bots sind von Haus aus deutsch und lassen sich ändern.

Nicht verbunden mit dem offiziellen Streamer.bot-Projekt.

## Was schon geht

| Bereich | Umfang |
|---|---|
| Actions | Trigger, Sub-Actions, Warteschlangen (anhalten, fortsetzen, Wartende verwerfen), Action-Verlauf mit Dauer und Fehlerschritt, Platzhalter `%argument%` und `~globaleVariable~` |
| Sub-Actions | Warten, Log, Argument setzen, globale Variablen, Action starten, Wenn/Sonst (mit echtem Regex), Schleife, Zufällig einer davon, Abbruch, Zufallszahl, URL abrufen, Datei lesen/schreiben, JSON an Overlays, Sound abspielen, Skript, jede Modul-Funktion über `call` |
| Skripte | JavaScript statt C#, mit `CPH`-Objekt (`SendMessage`, `WebsocketBroadcastJson`, `GetGlobalVar`, `PlaySound`, `TwitchPollCreate`, `TwitchTimeoutUser` …) |
| Befehle | `!befehl` mit Aliasen, Rechten (Alle bis Nur Kanal) und Cooldowns; Liste aller aktiven Chatbefehle als öffentliche Seite oder Text für ein Twitch-Panel |
| Timer | Abstand in Sekunden oder Cron-Ausdruck |
| Twitch | Anmeldung per Code (ohne Browser auf dem Server), Kanal- und Bot-Konto, Chat lesen und schreiben, Follow, Sub, Resub, Gift-Sub, Gift-Bomb, Bits, Raid, Kanalpunkte, Stream online/offline, First Words, Kanal-Update, Umfragen, Vorhersagen, Hype Train (mit Stufenaufstieg), Werbepausen, Ziele, Bann/Timeout, Mods und VIPs, Shoutouts (gegeben/bekommen), gelöschte Nachrichten, Stream Together (erkennt Nachrichten aus den Chats der Mitstreamer, unter *Befehle → Stream Together* einstellbar, was der Bot damit darf). Aktionen: Chat, Shoutout, Ankündigung, Titel/Spiel, Umfrage und Vorhersage starten/beenden, Bann/Timeout/Entbannen, Nachricht löschen, Chat leeren, Chat-Modi, VIP/Mod vergeben, Werbung, Clip, Marker, Raid, beliebige Helix-Aufrufe |
| Community | Zuschauerpunkte (Chat, Zuschauzeit, Boni für Follow/Sub/Bits/Raid) mit Bestenliste und `!punkte`/`!top`, Zitate mit `!zitat` (Suche, `add`, `del`), Nutzergruppen, Discord-Webhooks und automatische Live-Meldung |
| Dashboard | Tab **Dashboard**: eigene Seiten aus verschiebbaren Kacheln, z. B. Chat aller Plattformen mit Moderation, Titel und Kategorie, Zahlen, OBS, Clip, Marker, Raid, Werbung, Umfragen, Vorhersagen, Soundboard, Giveaway-Tool, Jellyfin Stream Music, Chat-Collection, Subathon-Timer, Notizen und eigene Webseiten; das Twitch Creator Dashboard öffnet sich als Fenster |
| Streamplan | Tab **Streamplan**: den Zeitplan des Twitch-Kanals als Woche sehen, Termine anlegen (wöchentlich oder einmalig), ändern, absagen und löschen, Pausen eintragen |
| Chat-Schutz | Tab **Chat-Schutz**: prüft jede Chatnachricht bei Twitch, YouTube und Kick auf Links (mit erlaubten Seiten und `!permit`), Großbuchstaben, Wiederholungen, zu viele Nachrichten oder Emotes, Zeichen-Spam, gesperrte Wörter und Werbe-Bots; löscht und gibt auf Wunsch Timeouts. Abgefangene Nachrichten lösen keine Befehle aus und erscheinen in keinem Overlay |
| Offline-Tools | Tab **Offline-Tools**: einzeln installierbare Chat-Tools für die Zeit ohne Stream, im Stream schalten sie sich von selbst ab. Info-Bot mit eigenen Fragen und Antworten, nächstem Stream aus dem Twitch-Zeitplan und Begrüßung im Offline-Chat; Chat aufräumen (leert den Twitch-Chat, wenn länger niemand schreibt); EVE Online mit Marktpreisen, Piloten (auch je Zuschauer gemerkt), Systemen und Serverstatus. Weitere Spiele lassen sich als Modul ergänzen (`crates/sb-core/src/offline.rs`) |
| Aktivitäten | Tab **Aktivitäten**: wer gefolgt ist, abonniert, gespendet, geraidet oder Kanalpunkte eingelöst hat, über alle Plattformen, mit Filtern nach Art, Plattform, Zeitraum und Suche |
| Auswertung | Tab **Auswertung**: Zuschauerverlauf über Twitch, YouTube und Kick, Chat pro Minute, neue Follower, Subs, Bits und Spenden. Jeder Wechsel von Titel und Kategorie wird einzeln ausgewertet, die letzten 100 Streams bleiben zum Vergleichen gespeichert |
| Vorlesen | Seite **Vorlesen** (bei Aktivitäten): liest dir den ganzen Chat oder nur Ereignisse vor (Follows, Abos, Bits, Spenden, Kanalpunkte), auf Wunsch auch Raids. Die Stimme läuft ohne Dienst auf dem Server. Über OBS mit „Nur Monitor“ oder auf dem Handy hörst nur du sie |
| Spiele | Erkennt das laufende Spiel über Steam oder, bei selbst eingetragenen Spielen, am offenen Fenster. Blendet die zugeordnete Quelle in OBS ein und die der anderen Spiele aus, setzt auf Wunsch die Kategorie und startet Actions |
| YouTube und Kick | Chat lesen und schreiben, Befehle, Punkte, Super Chats, Mitgliedschaften, Follows, Subs, Gift-Subs, Kicks und Belohnungen als Trigger. YouTube fragt der Server selbst ab, Kick schickt Webhooks und braucht dafür eine öffentliche https-Adresse (Schalter im Tab *Dienste*). Gemeinsames [Chat-Overlay](../chat-overlay) |
| Spenden | StreamElements (Tips), Streamlabs (Spenden), Ko-fi (Spenden, Mitgliedschaften, Shop) und PayPal (direkt aufs eigene Konto) als Trigger mit Streamer.bot-Argumenten, Alert „Spende“ im Alert-Overlay |
| Sounds | Über das [Sound-Overlay](../sound-overlay) als Browserquelle in OBS, auch „warten bis fertig“ |
| OBS | OBS WebSocket 5: Szene, Quellen, Filter, Ton, Stream/Aufnahme und jede andere Anfrage; Ereignisse wie Szenenwechsel |
| WebSocket-Server | Streamer.bot-kompatibel mit Passwort: `Authenticate`, `Subscribe`, `UnSubscribe`, `GetEvents`, `GetActions`, `DoAction`, `GetInfo`, `GetBroadcaster`, `GetCommands`, `GetGlobals`, `GetGlobal`, `SendMessage`, `ExecuteCodeTrigger` |
| Mehrere Benutzer | Eigener Login je Streamer, Admins verwalten Benutzer; Daten, Twitch, OBS, Actions und Dateien sind pro Benutzer getrennt |
| Streamer.bot-Import | Import-Texte (`U0JBRR…`) und `actions.json`: Actions, Trigger, Befehle, Timer, Warteschlangen und rund 50 Schritt-Typen werden übersetzt, mit Vorschau; C#-Code wird automatisch nach JavaScript übersetzt (was nicht geht, bleibt ausgeschaltet mit Hinweisen). Typ-Codes aus [streamerz](https://github.com/PedroZamecki/streamerz) (MIT) |
| Weboberfläche | Status, Twitch-Anmeldung, OBS-Verbindung, grafischer Action-Editor (Trigger, Schritte, Wenn/Sonst, Schleifen, Funktionen mit Parameterfeldern; JSON-Ansicht weiterhin möglich), Befehle, Timer, Variablen, Live-Log, Test-Ereignisse, Export/Import (inkl. Variablen, Punkte, Zitate, Gruppen), tägliche Datenbank-Sicherung (7 Tage), Hilfe als Wiki mit Suche (Anleitungen plus automatisch aktuelle Listen aller Trigger mit Argumenten, Schritte, Funktionen und CPH-Befehle) |

Getestet: Alert-, Shoutout- und Werbe-Overlay aus diesem Repo laufen unverändert im Browser gegen den Server (Anmeldung mit Passwort, Twitch-Ereignisse, Chatbefehle, Speichern über die Einstellseiten).

## Einrichten

### 1. Twitch-Anwendung anlegen

1. Auf [dev.twitch.tv/console/apps](https://dev.twitch.tv/console/apps) **Anwendung registrieren** (dein Twitch-Konto braucht dafür die Zwei-Faktor-Anmeldung).
2. Name frei wählen, **OAuth-Redirect-URL** `http://localhost`, Kategorie z. B. *Chat Bot*, **Client-Typ: Öffentlich**.
3. Unter *Verwalten* die **Client-ID** kopieren.

### 2. Server starten (Docker)

In der Linux-VM mit Docker und Docker Compose:

```bash
git clone https://github.com/areadox/simulat-streamer.git
cd simulat-streamer/streambot-server
sudo ./install.sh
```

Das Skript fragt zuerst nach der Sprache (Deutsch/English), dann, **wo der Server steht**, und richtet alles passend ein:

| | Heimnetz | Internet (z. B. beim Hoster) |
|---|---|---|
| Adresse | `http://<server-ip>:8091/` | `https://<deine-domain>/`, Zertifikat automatisch |
| Voraussetzung | keine | Domain, die auf den Server zeigt |
| Offene Ports | 8080, 8091, 8092, 1935 im Heimnetz | nur 80 und 443 (TCP), dazu 9000–9009 (UDP) für Multistream |
| Passwörter | mindestens 8 Zeichen beim Einrichten | mindestens 12 Zeichen, WebSocket- und SRT-Passwort Pflicht |

Den Standort änderst du später mit einem erneuten Aufruf, Daten und Einstellungen bleiben. Ohne Skript geht es auch: `.env.example` nach `.env` kopieren, ausfüllen und `docker compose up -d --build` (Heimnetz).

Der erste Build dauert einige Minuten. Danach läuft der Server mit dem System mit (`restart: unless-stopped`). Die Datenbank liegt in `streambot-server/data/`.

**Schlüssel sichern:** Stream-Keys, Tokens und Passwörter stehen nur verschlüsselt in der Datenbank und in den täglichen Sicherungen. Den Schlüssel dazu legt der Server beim ersten Start in `streambot-server/schluessel/streambot.key` an. Der Admin lädt ihn unter *Übersicht → Tägliche Sicherungen → Schlüssel herunterladen* herunter (nach erneuter Passworteingabe, die Datei bekommt ein eigenes Passwort) und bewahrt ihn an einem anderen Ort als die Sicherungen auf. Fehlt der Schlüssel später, startet der Server nicht. Dann `streambot-schluessel.txt` in den Ordner `schluessel/` legen und `docker compose run --rm streambot streambot schluessel-wiederherstellen` ausführen, danach `docker compose up -d`. Gibt es keine Kopie mehr, eine leere Datei `schluessel/neu-anfangen` anlegen und neu starten; dann müssen nur die Zugänge neu eingetragen werden.

### 3. Weboberfläche

`http://<server-ip>:8091/` öffnen und mit dem Benutzer und Passwort aus der `.env` anmelden (Standard-Benutzer `admin`). Beim ersten Mal startet der **Einrichtungs-Assistent** und führt durch Twitch, OBS, Overlays und weitere Dienste. Er lässt sich unten in der *Übersicht* jederzeit wieder starten. Von Hand geht es so:

- **Twitch:** bei *Kanal* auf *anmelden* klicken. Es erscheint ein Code, den du unter [twitch.tv/activate](https://www.twitch.tv/activate) eingibst. Optional genauso ein *Bot-Konto* (dazu am besten in einem privaten Browserfenster mit dem Bot-Konto anmelden).
- **OBS:** in OBS unter *Werkzeuge → WebSocket-Servereinstellungen* den Server einschalten und das Passwort ansehen. In der Weboberfläche die IP des Streaming-PCs, Port `4455` und das Passwort eintragen. Die Windows-Firewall muss Port 4455 im Heimnetz erlauben.

### 4. Weitere Streamer anlegen

Als Admin unter *Benutzer → Neuer Benutzer* Name und Passwort vergeben. Der neue Benutzer meldet sich mit seinen Daten an, verbindet sein eigenes Twitch und OBS und bekommt von selbst ein zufälliges **WebSocket-Passwort**, das sich unter *Übersicht → Mein Konto* ändern lässt.

Woran erkennt der Server, zu wem ein Overlay gehört? Am WebSocket-Passwort, das im Overlay steht (`?passwort=…`). Deshalb braucht bei mehreren Benutzern jeder ein eigenes WebSocket-Passwort; zweimal dasselbe lässt der Server nicht zu. Alternativ geht der Pfad `ws://<server-ip>:8080/u/<name>` (bei den Overlays `&endpoint=/u/<name>`); das können alle Overlays und Einstellseiten in diesem Repo, und die Adressen im Tab *Overlays* enthalten ihn schon. Gibt es nur einen Benutzer, verhält sich der Server wie ein normales Streamer.bot.

Alle Benutzer teilen sich die Twitch-Anwendung (`TWITCH_CLIENT_ID`), melden sich aber jeweils mit ihrem eigenen Kanal an.

### 5. Overlays

Der Server liefert die Overlays selbst aus, ein eigener Webserver ist nicht nötig.

1. In der Weboberfläche den Tab **Overlays** öffnen.
2. Bei *Fertige Overlays* auf **Installieren** klicken (Alert, Shoutout, Werbung). Das kopiert das Overlay in deinen Dateiordner und legt die passenden Actions an (*Alerts speichern*, *Alerts Chat*, *Shoutout* mit Befehl `!so`/`!shoutout`, *Werbung speichern*). Vorhandene Actions mit demselben Namen bleiben unverändert. **Aktualisieren** holt neue Versionen der HTML-Dateien, deine Einstellungen (`alerts.json`, `werbung.json`) und eigene Sounds bleiben erhalten.
3. Eigene Overlays einfach auf das Upload-Feld ziehen (einzelne Dateien oder ganze Ordner). Wie du selbst eins baust oder von einer KI bauen lässt, steht in der Hilfe unter *Eigene Overlays bauen*, mit Vorlage zum Herunterladen.
4. Auf der Karte des Overlays auf *Adresse kopieren* klicken und in OBS als **Browserquelle** einfügen. Server, Port, dein Benutzerpfad (`endpoint=/u/<name>`) und ggf. dein WebSocket-Passwort stehen schon in der Adresse. So findet das Overlay auch ohne Passwort zum richtigen Benutzer. Die Einstellseiten (`…einstellungen.html`) öffnest du über *Öffnen* im normalen Browser.
5. Unter *Übersicht → Test-Ereignis* einen Follow auslösen: Das Alert-Overlay sollte ihn zeigen.

Die Adressen sehen so aus: `http://<server-ip>:8080/o/<name>/alert-overlay/follow-alert.html?host=<server-ip>&port=8080&endpoint=/u/<name>` (mit WebSocket-Passwort steht statt `<name>` ein `<name>-<schlüssel>` im Pfad und `&passwort=…` am Ende). Ändert sich das Passwort, trägt *Overlays → Adressen in OBS erneuern* die neuen Adressen in die Browserquellen ein. Alte Adressen mit Port `8091` leitet der Server um.

Die mitgelieferten Overlays werden beim Docker-Build aus diesem Repo ins Image kopiert (`STREAMBOT_BUNDLED_DIR`, im Image `/app/overlays`). Beim Start bekommen installierte Overlays automatisch die neuen HTML/JS/CSS-Dateien, Einstellungen und Sounds bleiben.

### Aktualisieren mit einem Befehl

Einmalig im Ordner `streambot-server` ausführen:

```sh
sudo ln -sf "$(pwd)/update.sh" /usr/local/bin/update
```

Danach reicht auf der VM `update`: holt den neuen Stand, baut den Container neu und startet ihn. `update --immer` baut auch ohne Änderungen neu.

Beim ersten `update` (als root, mit systemd) richtet sich außerdem der Dienst `streambot-update.path` ein. Danach kann der Admin das Update auch in der Weboberfläche unter *Benutzer & Update* starten. Der Container legt dafür nur eine leere Datei in `data/update/` ab, und der Dienst führt dann `update.sh` aus. Er liest keinen Inhalt aus der Datei, sein Ergebnis steht in `stand/` (für den Container nur lesbar), und der Container bekommt keine weiteren Rechte (kein Docker-Socket). Abschalten: `systemctl disable --now streambot-update.path`.

Dort stellst du unter *Welche Versionen* ein, was angeboten wird: nur stabile Versionen (Vorgabe) oder alle, auch Vorabversionen. Auf `main` sammeln sich die Änderungen, angeboten werden sie erst als Vorabversion, sobald sich die Datei [`VERSION`](VERSION) ändert. Stabil ist der Commit, der in der Datei [`STABIL`](../STABIL) steht. Auch der Befehl `update` hält sich an diese Einstellung.

Dort steht auch die Einstellung *Automatische Updates*: aus, nur Bescheid sagen (Vorgabe) oder automatisch installieren, auf Wunsch nur in einem Zeitfenster. Solange jemand streamt oder mit OBS aufnimmt, wartet die Automatik.

Overlays von einem anderen Webserver gehen auch: `?host=<server-ip>&port=8080&passwort=…` an die URL hängen. Die Actions gibt es dann über *Übersicht → Einspielen (Import)* mit [`scripts/areadox-overlays.json`](scripts/areadox-overlays.json).

### 6. Sounds

1. Im Tab **Overlays** das `sound-overlay` installieren und seine Adresse in OBS als Browserquelle einfügen, dort **„Audio über OBS steuern“** einschalten.
2. Sounds in den Ordner `sound-overlay/sounds` hochladen (Upload-Feld, Ordner `sound-overlay/sounds`).
3. In einer Action die Sub-Action *Sound abspielen* nutzen: `{"type": "playSound", "file": "tada.mp3", "volume": 0.8, "wait": true}`, im Skript `CPH.PlaySound("tada.mp3", 0.8, true)`.

Mehr dazu im [README des Sound-Overlays](../sound-overlay/README.md).

### 7. Punkte, Zitate, Discord, Nutzergruppen

Alles im Tab **Community**:

- **Punkte:** laufen sofort (Standard: 1 pro Nachricht, 5 alle 5 Minuten fürs Zuschauen, nur während des Streams). Unter *Einstellungen* lassen sich Name („Kekse“), Mengen, Boni und die Chatbefehle `!punkte` und `!top` ändern. In der Liste kann man Punkte ändern, Zuschauer löschen oder alles auf 0 setzen. In Actions: `CPH.GetPoints(user)`, `CPH.AddPoints(user, 100)`, `CPH.RemovePoints(…)` oder die Funktionen `points.*`.
- **Zitate:** `!zitat` (zufällig), `!zitat 5`, `!zitat Suchwort`, `!zitat add Text - Person`, `!zitat del 5`. Wer hinzufügen/löschen darf, steht in den Einstellungen (Standard: Moderatoren).
- **Discord:** In Discord *Kanal bearbeiten → Integrationen → Webhooks → Neuer Webhook*, URL kopieren und hier mit einem Namen eintragen. Die **Live-Meldung** schickt beim Streamstart automatisch Text plus Karte mit Titel, Spiel und Vorschaubild (höchstens einmal in 30 Minuten). In Actions: Funktion `discord.send` mit `webhook` = Name, oder `CPH.DiscordPostTextToWebhook("Name", "Text")`.
- **Nutzergruppen:** z. B. „Stammzuschauer“. Abfragen mit `CPH.UserInGroup(user, "Stammzuschauer")` oder `groups.has`.

Die Zuschauzeit nutzt die Chatterliste von Twitch. Dafür braucht der Kanal die Berechtigung `moderator:read:chatters` (ist dabei); ohne sie zählt, wer in den letzten 15 Minuten geschrieben hat.

### 8. Spenden (StreamElements, Streamlabs, Ko-fi, PayPal)

Alle Dienste mit Status, Schalter und Einstellungen stehen im Tab **Dienste**. Fremde Dienste ohne Schnittstelle (Tangia, Sound Alerts …) trägst du dort mit ihrem Overlay-Link ein.

Unter *Dienste → Spenden → Einrichten*:

- **StreamElements:** JWT-Token aus dem Dashboard (Profilbild → Channel → *Show secrets*) einfügen.
- **Streamlabs:** *Socket API Token* aus *Einstellungen → API-Einstellungen → API Tokens* einfügen.
- **Ko-fi:** *Verification Token* aus Ko-fi (*Settings → More → API*) einfügen. Ko-fi schickt Webhooks, dafür braucht der Server eine Adresse aus dem Internet, siehe nächster Abschnitt. Die vollständige Adresse für Ko-fi zeigt danach der Dialog.
- **PayPal:** *Client ID* und *Secret* einer Live-App von [developer.paypal.com](https://developer.paypal.com/dashboard/applications/live) einfügen (Geschäftskonto nötig). Zuschauer bekommen mit `!spende 5 Weiter so!` im Chat einen Bezahl-Link von PayPal. Dafür braucht der Server keine Adresse aus dem Internet. Die Spendenseite `/spende/…` fürs Twitch-Panel braucht eine und ist ausgeschaltet, bis du sie einschaltest.

StreamElements, Streamlabs und PayPal verbindet der Server selbst nach draußen, dafür muss nichts freigegeben werden. Spenden erscheinen im Alert-Overlay als Alert „Spende“ (nach *Overlays → Alerts → ⋯ → Aktualisieren*). Details stehen im Hilfe-Wiki unter *Spenden*.

### Adresse für Kick und Ko-fi (Tailscale Funnel)

Im Heimnetz schaltet der Admin unter *Dienste* die Karte **Adresse für Kick und Ko-fi** ein, meldet sich über den angezeigten Link bei Tailscale an (kostenloses Konto) und erlaubt Funnel. Mehr ist nicht nötig, auch keine Portfreigabe. Öffentlich wird nur der Webhook-Port `8092` (Kick, Ko-fi und, wenn eingeschaltet, die Seite mit den Chatbefehlen und die Spendenseite), die Weboberfläche bleibt im Heimnetz.

Tailscale läuft in einem eigenen Container (`tailscale/dienst.sh`), der ausgeschaltet nur wartet. Server und Container tauschen sich über Dateien in `data/tailscale/` aus, der Server bekommt keinen Zugriff auf Docker. Ein Cloudflare-Tunnel oder eine Portfreigabe auf `8092` geht weiterhin.

Steht der Server im Internet, hat er schon eine Adresse. Dann verbindet dieselbe Karte ihn mit OBS zu Hause: Tailscale auch auf dem Streaming-PC installieren und bei OBS dessen Tailscale-Adresse (`100.…`) eintragen.

### Twitch-Berechtigungen nach einem Update

Neue Funktionen brauchen manchmal weitere Twitch-Berechtigungen. Dann zeigt die Übersicht einen Hinweis mit dem Knopf **Kanal neu anmelden**. Einmal neu anmelden, fertig; Actions und Einstellungen bleiben erhalten.

## Multistream

OBS schickt einen Stream mit mehreren Tonspuren per SRT an den Server (UDP-Port 9000, pro Benutzer ein eigener Port 9000–9009). Der Server leitet ihn ohne neu zu kodieren mit FFmpeg an Twitch, YouTube, Kick oder eigene RTMP/SRT-Ziele weiter; pro Ziel wählst du die Tonspur.  Für Twitch gibt es zusätzlich eine VOD-Spur wie in OBS (eigener RTMP-Sender in `sb-multistream/src/rtmp.rs`, sendet die Spur als `additionalMedia`). Die Verbindung vom OBS-Plugin ist verschlüsselt (SRT mit AES): Das Passwort erzeugt der Server, sobald das Plugin erreichbar ist, und schickt es ihm über obs-websocket. Einrichtung im Tab *Multistream* und im Wiki. Achtung: Von zu Hause braucht jedes Ziel eigenen Upload.

Ohne Plugin geht es auch: Im Tab *Multistream → OBS einrichten* steht eine SRT-Adresse mit Passwort, die OBS unter *Stream → Benutzerdefiniert* als Server nimmt. Der Stream ist verschlüsselt, es kommt nur eine Tonspur an, nur H.264. Für Programme ohne SRT gibt es im Heimnetz einen RTMP-Eingang mit Streamschlüssel (TCP-Port 1935, `STREAMBOT_RTMP_PORT`, `sb-multistream/src/eingang.rs`). Ein Port für alle Benutzer, der Schlüssel entscheidet. RTMP ist unverschlüsselt, im Internetbetrieb ist dieser Eingang deshalb aus.

## Von Streamer.bot umsteigen

- **Actions** baust du im grafischen Editor: oben die Trigger („Wann?“), darunter die Schritte („Was passiert?“). *+ Schritt* bietet alle Typen, Funktionen von Twitch, OBS und Sound sowie fertige Vorlagen. Über den Schalter *JSON* lässt sich alles auch als Text bearbeiten.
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

Im Heimnetz die Ports `8080` und `8091` nicht ins Internet freigeben. Soll der Server im Internet stehen, bei `./install.sh` *Internet* wählen: Dann läuft alles über HTTPS, mit strengeren Regeln. Was geprüft wurde und was noch offen ist, steht in der [Sicherheitsprüfung](docs/SICHERHEIT.md).

Skripte und Datei-Sub-Actions können nur im Dateiordner lesen und schreiben.

Copyright (C) 2026 areadox – AGPL-3.0-or-later, siehe [LICENSE](../LICENSE)
