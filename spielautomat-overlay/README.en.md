# Slot machine

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

An animated slot machine for chat: viewers bet their points, the machine slides into view, spins and disappears again.

| File | Purpose |
|---|---|
| `spielautomat.html` | the overlay (OBS browser source 1920 × 1080) |
| `symbole/` | bundled images for the reels (Brummbyte) |
| `bilder/`, `toene/` | uploaded images and sounds |
| `einstellungen.json` | stakes, symbols, winnings, colours, texts, times, position |

## Simulat-Streamer

1. In the **Overlays** tab, click **Install** next to *Slot machine*. The actions **`Spielautomat`** and **`Spielautomat Runde`** and the command **`!slot`** (for everyone, 30 seconds cooldown per viewer) are created as well.
2. Everything can be changed under **Settings**, including images, winnings, sounds and colours.
3. The overlay is automatically included in "All overlays together".

`!slot 50` bets 50 points, `!slot all` bets everything up to the highest stake. The server draws and books at once; the overlay only displays the result. Several rounds run one after the other.

The game uses the server's viewer points. While the slot machine is switched on, subs, bits and donations give no points, so that stakes cannot be bought with money.

## URL parameters

`?test=1` shows one round with your settings · `?debug=1` shows the connection status · `?sound=0` switches off the sound · `?sprache=en` translates the default texts · `&groesse=` (size), `&halt=` (horizontal), `&hoehe=` (vertical), `&bleiben=1` (always visible) override the settings.
