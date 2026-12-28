# Chat

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows the chat from Twitch, YouTube and Kick in one shared window, with emotes, role badges and Super Chats.

| File | Purpose |
|---|---|
| `chat.html` | the overlay (OBS browser source 1920 × 1080) |
| `einstellungen.json` | position, size, appearance, what is shown |

## Simulat-Streamer

1. In the **Overlays** tab, click **Install** next to *Chat*.
2. Under **Settings**, choose position, size and appearance.
3. You connect YouTube and Kick in the **Multistream** tab. How the Kick chat reaches the server is explained in the help wiki under *Chat from YouTube and Kick*.

Deleted messages and messages from banned viewers also disappear from the overlay. Exception: single deleted messages on Kick, because Kick does not report them.

Emotes from Twitch and Kick come straight from the platform. With *7TV, BetterTTV und FrankerFaceZ* switched on, the overlay asks these services for the emotes of your Twitch channel (only the channel ID is transmitted). YouTube only supplies custom channel emojis as text.

With Stream Together the overlay also shows messages from the other streamers' chats, with the channel after the name. You can switch this off in Simulat-Streamer under **Commands → Stream Together**.

## URL parameters

`?position=oben-rechts` (top right) · `?test=1` shows sample messages · `?debug=1` shows the connection status.
