# VIP-Begrüßung

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Begrüßt VIPs bei ihrer ersten Chatnachricht im Stream mit einer goldenen Karte: Profilbild mit Krone, Name, eigener Text und auf Wunsch ihre erste Nachricht. Dazu ein Sound (eigener pro VIP oder ein Standard-Sound) und eine Chatnachricht.

| Datei | Zweck |
|---|---|
| `vip.html` | das Overlay (OBS-Browserquelle) |
| `einstellungen.json` | Texte, Gruppe, Chatnachricht, Dauer, Lautstärke, Farbe |
| `sounds/` | `standard.mp3` und `<loginname>.mp3` |

## Simulat-Streamer

1. Im Tab **Overlays** bei *VIP-Begrüßung* auf **Installieren** klicken. Die Action **`VIP Begrüßung`** (Trigger *Twitch → First Word*) wird mit angelegt.
2. Unter **Einstellungen** stellst du ein, wer begrüßt wird (VIPs, auch Mods, auch Abonnenten, plus einzelne Namen), die Texte, die Chatnachricht und die Farbe. Dort lädst du auch Sounds hoch und testest mit einem echten Twitch-Namen.
3. Das Overlay ist automatisch in „Alle Overlays zusammen“ dabei. Position und Größe stellst du dort ein.

Platzhalter in Überschrift, Text und Chatnachricht: `{name}`.

## URL-Parameter

`?test=1` zeigt eine Testkarte · `?debug=1` zeigt den Verbindungsstatus · `?farbe=ffd34d`, `?titel=…`, `?text=…`, `?dauer=8`, `?lautstaerke=0.8` überschreiben die Einstellungen · `?sound=0` schaltet den Ton ab.

Das Overlay hört auf Broadcasts der Form `{"areadox":"vip","login":"…","name":"…","avatar":"https://…","nachricht":"…"}`.
