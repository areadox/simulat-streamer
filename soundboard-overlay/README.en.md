# Soundboard

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Sounds with a picture, GIF or video: via chat command, channel points reward or at the press of a button in Simulat-Streamer.

## Setting it up

1. In the **Overlays** tab, click **Installieren** (Install) next to *Soundboard*. This creates the action **Soundboard**.
2. In OBS, the shared link under *Alle Overlays zusammen* (All overlays together) is enough. You also define there where GIFs appear. To use it separately, click *Adresse kopieren* (Copy address) next to `soundboard` (browser source 1920 × 1080, "Control audio via OBS" on).
3. Create entries in the **Soundboard** tab: name, sound, picture/GIF/video, optionally a chat command (e.g. `!airhorn`) and a channel points reward.

## Good to know

- Entries run one after the other so that nothing overlaps. With `?modus=gleichzeitig` on the overlay address they run immediately.
- Without a fixed duration, the picture stays as long as the sound or video is running (pictures without sound: 4 seconds).
- If a video has its own sound and you do not choose a sound, the video's sound is played.
- The text below the picture knows `%user%` (who triggered it) and `%name%`.
- Adjustable per entry: position (also random), animation (zoom in, fade in, from the top/bottom/left/right, bounce, spin in, none) and text colour.
- For the chat command: who may use it (everyone, subscribers and VIPs, VIPs, moderators), overall cooldown and cooldown per viewer, plus a chat message when triggered.
- Everything is stored in the file folder under `soundboard-overlay/` (`soundboard.json` and `medien/`).

Copyright (C) 2026 areadox – AGPL-3.0-or-later
