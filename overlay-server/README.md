# Dateiordner des Simulat-Streamers

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Hier liegen die Dateien der Streamer (installierte Overlays, `alerts.json`, Sounds, Bilder). Der Simulat-Streamer bindet diesen Ordner als `/data/files` ein (siehe `streambot-server/docker-compose.yml`).

Früher lag hier ein eigener Webserver (Caddy + Samba). Den braucht es nicht mehr: Der Simulat-Streamer liefert die Overlays selbst aus.

Den Ordner `overlays/` bitte nicht löschen, darin stehen deine Daten.
