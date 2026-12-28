# Music

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows the current track from [Jellyfin Stream Music](https://github.com/areadox/jellyfin_overlay) with cover, progress and “Requested by …”.

| File | Purpose |
|---|---|
| `musik.html` | the overlay (OBS browser source 1920 × 1080) |
| `einstellungen.json` | what is shown when and where |

## Simulat-Streamer

1. Connect Jellyfin Stream Music to the server: in the program under **Settings → Simulat-Streamer** enter the address and the overlay password. The address is in the **Services** tab under *My tools*.
2. In the **Overlays** tab click **Install** at *Music*.
3. Under **Settings** choose position, duration and appearance.

The program comes with its own overlay that works without a server. Use only one of the two in OBS. This one is part of “All overlays together” and also works when OBS runs on a different computer than the music.

## URL parameters

`?host=` · `?port=` · `?endpoint=` · `?passwort=` for the connection to the server · `?groesse=` size in percent · `?test=1` shows an example.
