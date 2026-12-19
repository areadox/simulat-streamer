# Chat Collection

Sammelspiel für den Twitch-Chat. Zuschauer tippen einen Befehl (voreingestellt `!eumel`) und ziehen ein zufälliges Sammelitem. Seltene Items kommen seltener, manche sind „Shiny“. Jede Ziehung erscheint als Animation in OBS und landet in der Sammlung des Zuschauers. Entstanden aus der „Eumel Collection“, die vorher in StreamElements lief.

![Vorschau](vorschau.jpg)

Es gibt zwei Ausgaben mit denselben Funktionen. Nutze nur eine davon gleichzeitig.

| Ausgabe | Was es ist |
|---|---|
| **Programm** (`ChatCollection-x.zip`) | eigenständiges Windows-Programm mit eigenem Fenster, läuft mit jeder OBS-Version |
| **OBS-Plugin** (`ChatCollection-OBS-Plugin-x.zip`) | startet und endet mit OBS, Menüeinträge unter *Werkzeuge*, Dock wird automatisch angelegt. Braucht **OBS 33 oder neuer** |

Die fertigen Downloads stehen unter [Releases](https://github.com/areadox/streamer-hilfen/releases).

## Funktionen

- Komplett einstellbares Spiel: Seltenheiten mit Gewichten, Items mit eigenen Bildern, Befehle, Chat-Texte mit Platzhaltern, Shiny-Chance, Cooldown pro Zuschauer
- Animation mit Truhe (eingebaut oder selbst animiert als WebM/GIF/PNG), Effekten, Ausblend-Stil, Position und Größe
- Schriften, Größen und Farben für alle Texte, Texte passen sich automatisch an
- Optional Antworten im Chat über ein Bot- oder eigenes Konto
- Dock für OBS mit Test-Ziehung, Status, Karte entfernen und Overlay neu laden
- Eingebaute Hilfe mit Suche (Knopf „❓ Hilfe“)
- Liest den Chat ohne Anmeldung mit, kein Streamer.bot oder StreamElements nötig

## Installation

**Setup (empfohlen):** `ChatCollection-Setup-x.exe` aus den [Releases](https://github.com/areadox/streamer-hilfen/releases) starten und auswählen, was du willst: das Programm, das OBS-Plugin (OBS 33+) oder beides. Das Setup legt Startmenü-Einträge an, räumt alte Plugin-Versionen im OBS-Ordner weg und lässt sich über die Windows-Einstellungen wieder entfernen. Programm und Plugin teilen sich deine Daten in `%APPDATA%\ChatCollection`, die beim Deinstallieren erhalten bleiben.

Ohne Installation geht es auch mit den Zips:

**Programm:** Zip in einen festen Ordner entpacken und `ChatCollection.exe` starten. Beim ersten Start lädt es einmalig WebView2 von Microsoft nach.

**OBS-Plugin:** OBS schließen, `Installieren.cmd` ausführen (Admin-Abfrage bestätigen), OBS starten. Das Plugin landet im neuen Plugin-Ort von OBS (`C:\ProgramData\obs-studio\plugins\chat-collection`), deine Daten in `%APPDATA%\ChatCollection`.

In OBS dann eine Browserquelle `http://127.0.0.1:3456/overlay` mit 1920 × 1080 anlegen (im Plugin per *Werkzeuge → Chat Collection: Overlay-Quelle einfügen*). Alles Weitere steht in der Hilfe im Programm.

## Aufbau

| Datei / Ordner | Zweck |
|---|---|
| `server.js` | Server ohne Abhängigkeiten (Node.js 22): Twitch-Chat über IRC, Spiel, Einstellungen, Overlay per Server-Sent Events |
| `public/overlay.html` | OBS-Browserquelle mit der Animation |
| `public/dock.html` | Bedienung, als OBS-Dock (`/dock`) und im Programmfenster (`/app`) |
| `public/hilfe.html` | Hilfe (`/hilfe`) |
| `startprogramm/` | `ChatCollection.exe`: kleines Windows-Fenster (C#, WebView2), startet den Server |
| `obs-plugin/` | OBS-Plugin in C ohne Qt, startet den Server mit OBS |
| `installer/` | Setup (NSIS) mit Auswahl Programm / OBS-Plugin |
| `pakete/` | LIESMICH-Dateien und `Installieren.cmd` für die Zips |

Zum Ausprobieren ohne Windows-Build reicht `node server.js`, dann `http://127.0.0.1:3456/app` im Browser öffnen.

## Neue Version veröffentlichen

Der Workflow [`.github/workflows/chat-collection.yml`](../.github/workflows/chat-collection.yml) baut alles automatisch unter Linux (server.exe, ChatCollection.exe, Plugin, Zips und Setup) und hängt die Dateien an das Release:

- Release mit dem Tag `chat-collection-v0.0.11` (oder `Chat-Collection-0.0.11`) anlegen, oder nur den Tag pushen. Die Versionsnummer kommt aus dem Tag.
- Oder unter *Actions → Chat Collection Release → Run workflow* von Hand starten. Gibt es das Release schon, werden die Dateien dort ersetzt.

## Von Hand bauen

- **server.exe** (Node Single Executable): `node --experimental-sea-config sea-config.json`, dann `node.exe` (Windows x64, v22) kopieren und den Blob mit `npx postject server.exe NODE_SEA_BLOB sea-prep.blob --sentinel-fuse NODE_SEA_FUSE_fce680ab2cc467b6e072b8b5df1996b2` einsetzen. Optional das PE-Subsystem auf GUI stellen, damit kein Konsolenfenster aufgeht.
- **ChatCollection.exe**: `csc` oder `mcs` mit `-target:winexe -win32icon:icon.ico` und Verweisen auf `System.Windows.Forms`, `System.Drawing`, `System.IO.Compression`, `System.IO.Compression.FileSystem`.
- **chat-collection.dll**: mit mingw-w64 gegen die Header von OBS 33 (`libobs`, `frontend/api`). Die Import-Bibliotheken entstehen per `dlltool -d obs.def` und `dlltool -d obs-frontend-api.def`.

Fertige Pakete: Programm = `ChatCollection.exe` + `programm\server.exe`. Plugin = `plugins\chat-collection\chat-collection.dll` + `plugins\chat-collection\data\` (`ChatCollection.exe`, `programm\server.exe`) + `Installieren.cmd`.
