# Subathon

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Subathon timer with control dock. Subs, gift subs, bits and optionally follows or raids extend the timer automatically.

This is the [Subathon-Tool](https://github.com/areadox/Subathon-Tool) as an overlay for Simulat-Streamer. You do not need the Windows program for it.

## Setting it up

1. In Simulat-Streamer, in the **Overlays** tab, click **Installieren** (Install) next to *Subathon*. This creates the action **Subathon Bus**, through which overlay and dock talk to each other.
2. Show the timer in OBS: either via the shared link under *Alle Overlays zusammen* (All overlays together; you can also move and resize it there) or separately via *Adresse kopieren* (Copy address) next to `subathon` (browser source 800 × 400).
3. **Control:** Click **⚙ Steuerung** (Control) on the card. The page opens in the browser. You can also add it to OBS as a dock: *Docks → Custom Browser Docks…*, name `Subathon`, with the address of the control page as the URL.

**Legend:** The layer `subathon-legende` shows what adds how much time (subs, gift subs, bits, follow, raid). The values come live from the control settings; entries with 0 are omitted, and during happy hour the multiplied values are shown. It hides together with the timer.

**Finale:** When the timer runs out, the separate layer `subathon-feuerwerk` shows fireworks across the whole picture and a thank-you text, while the timer fades out. It is already included in *Alle Overlays zusammen*; separately, use it as a browser source in 1920 × 1080. You will find on/off, text and "🎆 Finale testen" (Test finale) in the control page.

The browser source with the timer must be running in OBS because it counts the time. So switch off "Shutdown source when not visible". Use the timer only **once** in OBS.

## Operation

In the dock: start/pause, ±1m/5m/10m/1h, free time entry (`15m`, `1h30m`, `2:00:00`), happy hour, placeholder, statistics, history and settings (time per sub, bits, follow, raid, maximum duration, language).

In chat (mods and channel only): `!sa start`, `!sa pause`, `!sa add 10m`, `!sa minus 5m`, `!sa set 2h`, `!sa happy 2 30m`, `!sa happy aus` (off), `!sa ausblenden` / `einblenden` (hide / show), `!sa unsichtbar` / `sichtbar` (invisible / visible). `!subathon` works instead of `!sa` too.

Appearance via parameters on the overlay address: `scale`, `accent`, `accent2`, `title`, `pos`, `panel=0`, `popups=0`, `lang`. All details are in the [Subathon-Tool](https://github.com/areadox/Subathon-Tool#optik-per-url).

## Good to know

- The timer state is stored in the browser storage of the OBS browser source. It survives restarts of OBS and the PC. A state from the Windows program is not taken over; set the time once in the dock with *Setzen* (Set).
- The preview in the Overlays tab only runs a sample time. It counts nothing and does not disturb the real timer.

Copyright (C) 2026 areadox – AGPL-3.0-or-later
