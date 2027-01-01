# Simulat-Streamer für Windows, Mac und Linux

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Der Simulat-Streamer als Programm für Windows, Mac und Linux, für alle ohne eigenen Server. Es ist derselbe Code wie der [Server](../..), mit denselben Overlays, Actions und demselben Stream-Deck-Plugin. Docker brauchst du nicht. Das Programm läuft nur, solange der PC an ist.

## Installieren

**Windows 10 und 11**

1. [simulat-streamer-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-setup.exe) herunterladen und ausführen. Adminrechte sind nicht nötig.
2. Windows warnt beim ersten Mal, weil der Installer nicht signiert ist: *Weitere Informationen → Trotzdem ausführen*.

**Mac ab macOS 12, Apple-Chip und Intel**

1. [simulat-streamer-mac.dmg](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-mac.dmg) herunterladen, öffnen und *Simulat-Streamer* in den Ordner *Programme* ziehen.
2. Das Programm dort starten. Es ist nicht bei Apple angemeldet, deshalb blockiert macOS den ersten Start: *Fertig* anklicken, nicht *In den Papierkorb legen*.
3. *Systemeinstellungen → Datenschutz & Sicherheit* öffnen, unten auf *Dennoch öffnen* klicken und mit dem Mac-Passwort bestätigen. Der Knopf steht dort etwa eine Stunde lang nach dem Startversuch. Danach startet das Programm normal.

**Linux (x86_64, ab Ubuntu 22.04, Debian 12 oder ähnlich neu)**

1. [simulat-streamer-linux.AppImage](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-linux.AppImage) herunterladen und in einen Ordner legen, in dem sie bleiben kann.
2. Die Datei ausführbar machen und starten: `chmod +x simulat-streamer-linux.AppImage && ./simulat-streamer-linux.AppImage`. Danach steht das Programm auch im Anwendungsmenü.
3. GNOME zeigt Symbole neben der Uhr nur mit der Erweiterung [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/), bei Ubuntu ist sie dabei. Ohne Symbol geht alles über die Weboberfläche unter `http://127.0.0.1:8091`, beendet wird dann mit `./simulat-streamer-linux.AppImage --beenden`.

**Danach überall gleich**

1. Die Weboberfläche öffnet sich im Browser, und neben der Uhr erscheint ein Symbol.
2. In der *Übersicht* bei Twitch auf *anmelden* klicken und den Code unter [twitch.tv/activate](https://www.twitch.tv/activate) eingeben.
3. OBS verbinden: Adresse `127.0.0.1`, Port `4455`, Passwort aus *OBS → Werkzeuge → WebSocket-Servereinstellungen*.

FFmpeg für den Multistream ist dabei.

## Bedienen

Doppelklick auf das Symbol neben der Uhr öffnet die Weboberfläche, am Mac der erste Eintrag im Menü. Im Menü (Rechtsklick, am Mac Klick) gibt es den Ordner mit Overlays und Sounds, das Protokoll, *Mit Windows starten* (Mac und Linux: *Bei der Anmeldung starten*), *Im Heimnetz erreichbar*, *Updates* und *Beenden*.

- **Sprache:** Auf einem deutschen System ist alles deutsch, sonst englisch. In `einstellungen.env` lässt sich das mit `STREAMBOT_SPRACHE=de` oder `en` festlegen, die Weboberfläche hat dafür *Sprache / Language* im Menü.
- **Zugriff:** Das Programm ist nur auf diesem PC erreichbar und braucht deshalb kein Login. *Im Heimnetz erreichbar* geht erst, wenn unter *Übersicht → Mein Konto* ein Login-Passwort gesetzt ist.
- **Updates:** Das Programm sieht alle sechs Stunden nach und zeigt Neuerungen an. Installiert wird auf Knopfdruck unter *Benutzer & Update*, oder von selbst, wenn dort *Automatische Updates* eingeschaltet ist. Angeboten werden nur stabile Versionen, außer du wählst dort *Alle, auch Vorabversionen*. Fragt macOS dabei, ob Simulat-Streamer Apps verwalten darf, bitte erlauben.
- **Echtheit:** Vor jedem Update prüft das Programm einen Nachweis von GitHub, dass die Ausgabe wirklich aus diesem Projekt stammt. Fehlt er oder passt er nicht, wird nichts installiert, und der Grund steht unter *Benutzer & Update*. Einen Download von Hand prüfst du mit der [GitHub-CLI](https://cli.github.com): `gh attestation verify simulat-streamer-setup.exe --repo areadox/simulat-streamer --source-ref refs/heads/main`
- **Kick und Ko-fi:** Dafür [Tailscale](https://tailscale.com/download) auf dem PC installieren und im Tab *Dienste* die Karte *Adresse für Kick und Ko-fi* einschalten.
- **Streamer.bot auf demselben PC:** Beide benutzen Port 8080. In `einstellungen.env` lässt sich ein anderer eintragen (`STREAMBOT_WS_PORT`).

## Daten

Alles liegt in einem Ordner:

- Windows: `%LOCALAPPDATA%\Simulat-Streamer`
- Mac: `~/Library/Application Support/Simulat-Streamer`
- Linux: `~/.local/share/Simulat-Streamer`

Darin sind `data` (Datenbank und Sicherungen), `schluessel`, `dateien` (Overlays und Sounds), `protokoll` und `einstellungen.env`. Für einen neuen PC das Programm beenden und den ganzen Ordner kopieren. Beim Deinstallieren unter Windows wirst du gefragt, ob die Daten auch weg sollen. Auf Mac und Linux schaltest du den Autostart aus, beendest das Programm und löschst es, den Datenordner löschst du bei Bedarf von Hand.

## Entwickeln

[`windows-programm.yaml`](../../../.github/workflows/windows-programm.yaml) baut den Installer, probiert ihn mit [`probe.ps1`](test/probe.ps1) aus und veröffentlicht ihn, sobald sich auf `main` die Datei `VERSION` ändert, als [Vorabversion](https://github.com/areadox/simulat-streamer/releases/tag/vorabversion). [`mac-linux-programm.yaml`](../../../.github/workflows/mac-linux-programm.yaml) macht dasselbe für Mac und Linux mit [`probe.sh`](test/probe.sh), die Pakete entstehen in [`paket`](paket). Zur stabilen Version wird eine Vorabversion durch [`stabil.yaml`](../../../.github/workflows/stabil.yaml), sobald ihr Commit in der Datei `STABIL` steht; dabei werden nur die fertigen Dateien kopiert. In [`VERSION`](../../VERSION) steht die Versionsnummer und dahinter die Nummer der Vorabversion. Die eingebaute Twitch-Client-ID steht im Workflow. Wer eine eigene Ausgabe baut, setzt dafür die Repo-Variable `TWITCH_CLIENT_ID`; wer nur eine eigene Twitch-Anwendung benutzen will, trägt sie in `einstellungen.env` ein. `STREAMBOT_ORDNER=/tmp/test cargo run -p simulat-streamer` startet das Programm mit einem eigenen Datenordner.
