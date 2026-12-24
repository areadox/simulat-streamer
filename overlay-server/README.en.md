# File folder of Simulat-Streamer

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

This is where the streamers' files are stored (installed overlays, `alerts.json`, sounds, images). Simulat-Streamer mounts this folder as `/data/files` (see `streambot-server/docker-compose.yml`).

There used to be a separate web server here (Caddy + Samba). It is no longer needed: Simulat-Streamer serves the overlays itself.

Please do not delete the folder `overlays/`; it contains your data.
