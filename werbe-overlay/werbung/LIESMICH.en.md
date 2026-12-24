# Your own files per promotion

[🇩🇪 Deutsch](LIESMICH.md) · 🇬🇧 English

There is a subfolder here for every promotion, named after its ID, e.g. `werbung/github/`. It can contain:

| File | Effect |
|---|---|
| `bild.png` | replaces the built-in icon on the left (PNG, GIF or WebP) |
| `rahmen.png` | transparent PNG laid over the card as a frame |
| `sound.mp3` | is played instead of the built-in synth sound |

The settings page (`einstellungen.html`) creates the folders and files itself, but you can also copy them in by hand. If a file is missing, the overlay uses the built-in design or the built-in sound.
