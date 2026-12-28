# Simulat-Streamer Multistream – OBS-Plugin

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Schickt Bild und bis zu 6 Tonspuren über **eine** SRT-Verbindung an den Simulat-Streamer.
Der Server verteilt den Stream an Twitch, YouTube, Kick usw. und gibt jedem Ziel die
gewünschte Tonspur (z. B. YouTube ohne Musik, Twitch-VOD-Spur).

Das Plugin braucht keine eigenen Einstellungen in OBS: Server-Adresse und Anzahl der
Tonspuren schickt der Server über obs-websocket, sobald du im Tab **Multistream** speicherst.

Das Plugin richtet sich nach der Sprache von OBS: Deutsch, wenn OBS auf Deutsch steht, sonst Englisch.

## Installation (Windows)

1. [streambot-multistream-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-setup.exe) herunterladen.
2. OBS schließen und die Datei ausführen. Der Installer ist nicht signiert, Windows fragt deshalb
   evtl. nach: „Weitere Informationen → Trotzdem ausführen“.
3. OBS starten. Im Menü **Werkzeuge** steht jetzt „Simulat-Streamer Multistream starten/stoppen“.

Deinstallieren geht über Windows → Einstellungen → Apps.

Von Hand geht es auch: [ZIP](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-windows.zip)
nach `C:\ProgramData\obs-studio\plugins\` entpacken.

## Installation (Mac)

Für macOS 12 oder neuer, Apple-Chip und Intel.

1. [streambot-multistream-mac.pkg](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-mac.pkg) herunterladen und OBS beenden.
2. Die Datei doppelklicken. Sie ist nicht bei Apple angemeldet, deshalb blockiert macOS sie zuerst:
   „Fertig“ anklicken, dann Systemeinstellungen → Datenschutz & Sicherheit → „Dennoch öffnen“.
3. Den Installer durchklicken und OBS starten.

Deinstallieren: den Ordner `streambot-multistream.plugin` in
`~/Library/Application Support/obs-studio/plugins` löschen.

## Installation (Linux)

Für x86_64, OBS aus den Paketquellen oder als Flatpak.

1. [streambot-multistream-linux.tar.gz](https://github.com/areadox/simulat-streamer/releases/download/obs-plugin/streambot-multistream-linux.tar.gz) herunterladen und OBS beenden.
2. Im Ordner mit dem Download:
   ```bash
   tar -xzf streambot-multistream-linux.tar.gz
   ./streambot-multistream/installieren.sh
   ```
3. OBS starten.

Deinstallieren: `./streambot-multistream/installieren.sh --entfernen`

## Voraussetzung

OBS 31 oder neuer (Linux: ab 30), obs-websocket eingeschaltet und mit dem Server verbunden
(Simulat-Streamer → Übersicht → OBS).

## Benutzung

- **Tonspuren festlegen:** OBS → Bearbeiten → Erweiterte Audioeigenschaften. Dort anhaken,
  welche Quelle auf welcher Spur liegt (z. B. Musik nur auf Spur 1).
- **Bild:** Das Plugin benutzt den Video-Encoder aus OBS → Einstellungen → Ausgabe → Streaming
  (Encoder, Bitrate, Keyframe-Intervall). Läuft der normale OBS-Stream gleichzeitig, wird nur
  einmal kodiert.
- **Dock:** OBS → Docks → „Simulat-Streamer Multistream“. Zeigt Live-Zeit, Bitrate, Tonspuren und den
  Zustand jedes Ziels (meldet der Server alle 2 Sekunden) und hat einen Start/Stopp-Knopf.
- **Checkliste:** Ist vor dem Start noch etwas offen, zeigt der Startknopf im Dock (und der Eintrag im
  Menü Werkzeuge) erst die Checkliste vom Server. „Trotzdem starten“ geht immer. Die Punkte trägst du
  im Simulat-Streamer unter Multistream → Checkliste ein. Hotkey und „Stream starten“ fragen nicht nach.
- **Chat:** Der Reiter „Chat“ im Dock zeigt den Chat von Twitch, YouTube und Kick zusammen. Unten
  schreibst du an alle oder an eine Plattform. Emotes von Twitch, Kick, 7TV, BetterTTV und
  FrankerFaceZ erscheinen als Bilder, eigene Emojis von YouTube-Kanälen als Text. Ein- und ausschalten:
  Reiter „Einstellungen“ → „Chat-Reiter anzeigen“. Er geht auch, wenn der Multistream aus ist.
- **Raid:** Beim Wechsel in die Abspann-Szene öffnet sich auf Wunsch ein Raid-Fenster. „Sofort raiden“
  startet den Raid und öffnet deinen Twitch-Chat im Browser, wo „Jetzt raiden“ den Countdown überspringt
  (Einstellungen: [Abspann](../abspann-overlay/README.md)). Nach dem Start zeigt das Fenster den
  Countdown bis zum Raid und hat Knöpfe für den Twitch-Chat, den Stream-Manager und „Raid abbrechen“.
- **Test:** „Test: nur bis zum Server senden“ im Dock. Der Server leitet dann nichts weiter und
  meldet Bild und Pegel jeder Tonspur zurück. Im Dock steht außerdem pro Tonspur, welche Quellen
  darauf liegen und an welche Ziele sie geht.
- **Starten/Stoppen:** im Dock, im Simulat-Streamer-Tab Multistream, im Menü Werkzeuge, per Hotkey
  (Einstellungen → Hotkeys → „Simulat-Streamer Multistream starten/stoppen“) oder automatisch mit
  „Stream starten“, wenn das im Tab angehakt ist.
- Bricht die Verbindung ab, verbindet das Plugin bis zu 20 Mal neu.

Die Aufnahme bleibt frei und kann ganz normal benutzt werden.

## Steuerung über obs-websocket

Vendor `streambot`, Aufruf mit `CallVendorRequest`:

| requestType | Daten | Antwort |
|---|---|---|
| `einstellen` | `{url, spuren, abitrate?, mitStream?}` | `{ok}` |
| `start` | `{test?}` | `{ok, fehler}` |
| `stop` | – | `{ok}` |
| `status` | – | `{version, aktiv, verbindet, urlGesetzt, spuren, mitStream, fehler}` |
| `melden` | `{eingang, tonspuren, ziele: [{name, tonspur, vodspur, zustand, fehler}], startcheck?: {an, offen, punkte, automatisch}}` | `{ok, sprache}` (für das Dock; `sprache` ist `de` oder `en`, der Server schickt seine Meldungen passend) |
| `raidFenster` | `{vorschlaege: [{login, name, spiel, zuschauer, titel}], hinweis, kanal}` | `{ok}` (öffnet das Raid-Fenster; `kanal` = eigener Twitch-Kanal für „Sofort raiden“) |
| `chat` | `{lauf, von, bis, liste, kanaele, bilder, bilderVergessen}` | `{an, stand, sprache, emotes}` (Chat-Reiter; `an` = eingeschaltet, `stand` = letzte Nummer im Dock) |

## Bauen

Wird bei jeder Änderung in diesem Ordner von GitHub Actions gebaut
(`.github/workflows/obs-plugin.yaml`). Lokal unter Windows mit Visual Studio 2022 und CMake ≥ 3.28:

```
cmake --preset windows-x64
cmake --build --preset windows-x64 --config RelWithDebInfo
```

Auf dem Mac heißt das Preset `macos` (Xcode 16), unter Linux `ubuntu-x86_64` (Pakete siehe Workflow).

Aufbau nach der offiziellen [obs-plugintemplate](https://github.com/obsproject/obs-plugintemplate)
(GPL-2.0). `src/obs-websocket-api.h` stammt aus [obs-websocket](https://github.com/obsproject/obs-websocket) (GPL-2.0).
