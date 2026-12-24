# Simulat-Streamer für Windows

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Der Simulat-Streamer als Programm für Windows 10 und 11, für alle ohne eigenen Server. Es ist derselbe Code wie der [Server](../..), mit denselben Overlays, Actions und demselben Stream-Deck-Plugin. Docker brauchst du nicht. Das Programm läuft nur, solange der PC an ist.

## Installieren

1. [simulat-streamer-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-setup.exe) herunterladen und ausführen. Adminrechte sind nicht nötig.
2. Windows warnt beim ersten Mal, weil der Installer nicht signiert ist: *Weitere Informationen → Trotzdem ausführen*.
3. Danach öffnet sich die Weboberfläche im Browser, und neben der Uhr erscheint ein Symbol.
4. In der *Übersicht* bei Twitch auf *anmelden* klicken und den Code unter [twitch.tv/activate](https://www.twitch.tv/activate) eingeben.
5. OBS verbinden: Adresse `127.0.0.1`, Port `4455`, Passwort aus *OBS → Werkzeuge → WebSocket-Servereinstellungen*.

FFmpeg für den Multistream ist dabei.

## Bedienen

Doppelklick auf das Symbol neben der Uhr öffnet die Weboberfläche. Im Menü (Rechtsklick) gibt es den Ordner mit Overlays und Sounds, das Protokoll, *Mit Windows starten*, *Im Heimnetz erreichbar*, *Updates* und *Beenden*.

- **Sprache:** Auf einem deutschen Windows ist alles deutsch, sonst englisch. In `einstellungen.env` lässt sich das mit `STREAMBOT_SPRACHE=de` oder `en` festlegen, die Weboberfläche hat dafür *Sprache / Language* im Menü.
- **Zugriff:** Das Programm ist nur auf diesem PC erreichbar und braucht deshalb kein Login. *Im Heimnetz erreichbar* geht erst, wenn unter *Übersicht → Mein Konto* ein Login-Passwort gesetzt ist.
- **Updates:** Das Programm sieht zweimal am Tag nach und zeigt Neuerungen an. Installiert wird nur auf Knopfdruck, unter *Benutzer & Update*.
- **Kick und Ko-fi:** Dafür [Tailscale](https://tailscale.com/download/windows) auf dem PC installieren und im Tab *Dienste* die Karte *Adresse für Kick und Ko-fi* einschalten.
- **Streamer.bot auf demselben PC:** Beide benutzen Port 8080. In `einstellungen.env` lässt sich ein anderer eintragen (`STREAMBOT_WS_PORT`).

## Daten

Alles liegt in `%LOCALAPPDATA%\Simulat-Streamer`: `data` (Datenbank und Sicherungen), `schluessel`, `dateien` (Overlays und Sounds), `protokoll` und `einstellungen.env`. Für einen neuen PC das Programm beenden und den ganzen Ordner kopieren. Beim Deinstallieren wirst du gefragt, ob die Daten auch weg sollen.

## Entwickeln

[`windows-programm.yaml`](../../../.github/workflows/windows-programm.yaml) baut den Installer, probiert ihn mit [`probe.ps1`](test/probe.ps1) aus und veröffentlicht ihn von `main`. Die eingebaute Twitch-Client-ID steht im Workflow. Wer eine eigene Ausgabe baut, setzt dafür die Repo-Variable `TWITCH_CLIENT_ID`; wer nur eine eigene Twitch-Anwendung benutzen will, trägt sie in `einstellungen.env` ein. Unter Linux startet `STREAMBOT_ORDNER=/tmp/test cargo run -p simulat-streamer` dasselbe ohne Symbol.
