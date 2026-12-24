# Counters (Zähler)

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows figures about the stream: viewers, followers, subs, bits, donations and more, added up across Twitch, YouTube and Kick.

| File | Purpose |
|---|---|
| `zaehler.html` | the overlay (OBS browser source 1920 × 1080) |
| `arten.js` | list of all counters |
| `einstellungen.json` | selection, order, labels, appearance |

## Simulat-Streamer

1. In the **Overlays** tab, click **Installieren** (Install) next to *Zähler* (Counters).
2. Under **Einstellungen** (Settings), tick what should be visible, sort the counters and choose bar, list or "einer nach dem anderen" (one after the other).
3. The overlay is automatically included in "Alle Overlays zusammen" (All overlays together).

YouTube and Kick are counted too if they are connected in the **Multistream** tab. A counter for which there is no figure (e.g. Twitch subs without affiliate status) is hidden. The counters "seit Streamstart" (since the start of the stream) begin at 0 with every stream.

## URL parameters

`?nur=subs,follower` shows only these counters (IDs from `arten.js`), e.g. for a second browser source · `?position=oben-links` (top left) · `?test=1` shows sample figures · `?debug=1` shows the connection status.
