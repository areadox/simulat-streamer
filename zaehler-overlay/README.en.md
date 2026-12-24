# Counters (Zähler)

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Shows figures about the stream: viewers, followers, subs, bits, donations and more, added up across Twitch, YouTube and Kick.

| File | Purpose |
|---|---|
| `zaehler.html` | the overlay (OBS browser source 1920 × 1080) |
| `arten.js` | list of all counters |
| `einstellungen.json` | selection, order, labels, appearance |

## Simulat-Streamer

1. In the **Overlays** tab, click **Install** next to *Counters*.
2. Under **Settings**, tick what should be visible, sort the counters and choose bar, list or "one after the other".
3. **+ Counter** adds more, each with its own selection, position and appearance. In "All overlays together" each one has its own layer that you can move.
4. The overlay is automatically included in "All overlays together".

YouTube and Kick are counted too if they are connected in the **Multistream** tab. A counter for which there is no figure (e.g. Twitch subs without affiliate status) is hidden. The counters "since the start of the stream" begin at 0 with every stream.

**EVE Online:** the counters *ISK earned*, *ISK profit* and *ISK per hour* need a one-time sign-in under *EVE Online* on the **Services** tab. The wallet balance itself is never shown. EVE Online only provides a new value every two minutes.

## URL parameters

`?nur=subs,follower` shows only these counters (IDs from `arten.js`), e.g. for a second browser source · `?gruppe=z2` shows only one of the counters you created (the settings give you the address) · `?position=oben-links` (top left) · `?test=1` shows sample figures · `?debug=1` shows the connection status.
