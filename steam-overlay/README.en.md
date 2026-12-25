# Steam

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows the current Steam game with playtime and achievements, and pops up new achievements.

| File | Purpose |
|---|---|
| `steam.html` | the overlay (OBS browser source 1920 × 1080) |
| `einstellungen.json` | what is shown, when and where |

## Simulat-Streamer

1. In the **Services** tab, click **Set up** next to *Steam*: enter your own Web API key and the address of your Steam profile. Profile and game details must be public on Steam.
2. In the **Overlays** tab, click **Install** next to *Steam*.
3. Set position, duration and appearance under **Settings**.
4. In **All overlays together** the game and the new achievement each have their own layer and can be moved separately.

The server asks Steam every 20 seconds, so an achievement appears a little later than in the game. For games that are not from Steam, only the name is available.

## URL parameters

`?host=` · `?port=` · `?endpoint=` · `?passwort=` (password) for the connection to the server · `?nur=spiel` (game only) or `?nur=erfolg` (achievements only) · `?sound=0` muted · `?test=1` shows a sample.

## Rights

Unofficial, not a Valve product. Steam is a trademark of Valve Corporation. Game images and names belong to their publishers. The interface is subject to the [Steam Web API Terms of Use](https://steamcommunity.com/dev/apiterms).
