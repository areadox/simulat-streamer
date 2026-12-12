# Overlay-Server

Ein kleiner Webserver im Heimnetz, der deine HTML-Overlays für OBS ausliefert. Neue oder geänderte Overlays kopierst du einfach vom Windows-PC in eine Netzwerkfreigabe. OBS zeigt die neue Version nach einem Klick auf *Aktualisieren* an.

- **Caddy** liefert die Dateien aus (Port `8090`) und schaltet das Zwischenspeichern ab, damit Änderungen sofort sichtbar sind.
- **Samba** stellt denselben Ordner als Freigabe `\\<server>\overlays` bereit.

> Nur im internen Netz betreiben! Der Server hat keinen Login. Gib Port 8090 und 445 nicht ins Internet frei.

## Voraussetzungen

Ein Linux-Rechner im Heimnetz mit Docker und Docker Compose, z. B. ein Raspberry Pi, ein NAS oder ein kleiner Server. Auf dem Server darf nicht schon ein anderer Samba-Dienst Port 445 belegen.

## Einrichten

```bash
git clone https://github.com/areadox/streamer-hilfen.git
cd streamer-hilfen/overlay-server
cp .env.example .env
nano .env            # Passwort für die Freigabe setzen
docker compose up -d
```

Mit Portainer geht es genauso: Stack anlegen, Inhalt von `docker-compose.yml` einfügen und die Werte aus `.env.example` als Umgebungsvariablen eintragen. In dem Fall müssen `Caddyfile` und der Ordner `overlays` auf dem Server liegen. Passe dafür die Pfade unter `volumes:` an.

## Benutzen

1. Freigabe am Windows-PC verbinden: im Explorer `\\<server-ip>\overlays` eingeben und mit Benutzer und Passwort aus der `.env` anmelden. Am besten gleich *Als Netzlaufwerk verbinden*.
2. Pro Kanal oder Thema einen Unterordner anlegen, z. B. `meinkanal`, und die HTML-Dateien dort hineinkopieren.
3. In OBS: neue Quelle → *Browser* → URL `http://<server-ip>:8090/meinkanal/datei.html`

Wichtig: Der Port `:8090` gehört in die URL, ohne ihn ist der Server nicht erreichbar. Unter `http://<server-ip>:8090/` zeigt der Server alle Ordner und Dateien an. So kannst du die Links bequem kopieren.

Nach einer Änderung an einem Overlay: in OBS die Browserquelle markieren → *Eigenschaften* → *Cache der aktuellen Seite aktualisieren*.

## Gut zu wissen

- Overlays, die sich mit Streamer.bot verbinden (z. B. das [Shoutout-Overlay](../shoutout-overlay)), verwenden weiter `127.0.0.1` als Adresse von Streamer.bot. Die Browserquelle läuft auf dem Streaming-PC, nicht auf dem Server.
- Overlays mit Pfaden wie `C:\…` funktionieren vom Server aus nicht. Bilder, Schriften und Skripte gehören in denselben Ordner und werden relativ eingebunden (`bild.png`, `fonts/…`).
- Port ändern: `OVERLAY_PORT` in der `.env`, dann `docker compose up -d`.
- Aktualisieren: `docker compose pull && docker compose up -d`.
