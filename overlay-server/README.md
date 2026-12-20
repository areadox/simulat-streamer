# Dateiordner des Streambot-Servers

Hier liegen die Dateien der Streamer (installierte Overlays, `alerts.json`, Sounds, Bilder). Der Streambot-Server bindet diesen Ordner als `/data/files` ein (siehe `streambot-server/docker-compose.yml`).

Früher lag hier ein eigener Webserver (Caddy + Samba). Den braucht es nicht mehr: Der Streambot-Server liefert die Overlays selbst aus.

Den Ordner `overlays/` bitte nicht löschen, darin stehen deine Daten.
