# Roulette

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Ein Rad mit eigenen Feldern für den Stream: Es erscheint, zählt herunter, dreht sich und zeigt groß an, welches Feld gezogen wurde.

| Datei | Zweck |
|---|---|
| `roulette.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `bilder/` | hochgeladene Bilder der Felder |
| `einstellungen.json` | Räder mit Feldern, Zeiten, Chatnachricht, Belohnung, Lautstärke, Farbe |

## Simulat-Streamer

1. Im Tab **Overlays** bei *Roulette* auf **Installieren** klicken. Die Action **`Roulette`** und der Befehl **`!roulette`** (anfangs nur für Mods) werden mit angelegt.
2. Unter **Einstellungen** trägst du die Felder ein. Größere Felder sind breiter und kommen entsprechend öfter, mit **Anzahl** steht ein Feld mehrfach auf dem Rad. Bilder (PNG, JPG, WebP, GIF, SVG) erscheinen im Feld und groß in der Mitte, wenn es gezogen wird. Jedes Feld kann eine Action oder ein anderes Rad starten. Mit **+ Rad** legst du weitere Räder an.
3. Das Overlay ist automatisch in „Alle Overlays zusammen“ dabei. Position und Größe stellst du dort ein.

Jedes Rad hat einen eigenen Chatbefehl, eine eigene Kanalpunkte-Belohnung und eine eigene Automatik (Timer „Roulette: <Name>“). `!roulette <Name>` dreht ein Rad nach Namen. Das Feld zieht der Server, das Overlay zeigt es nur an. Mehrere Starts laufen nacheinander.

Aus einer anderen Action: die Action **Roulette** starten und vorher das Argument `rad` auf den Namen des Rads setzen.

Platzhalter in der Chatnachricht: `{feld}`, `{name}` und `{rad}`. In der Action des Feldes: `%rad%`, `%feld%`, `%feldNummer%`, `%user%`.

## URL-Parameter

`?test=1` dreht das Rad einmal mit deinen Feldern (`&rad=<Name>` für ein bestimmtes) · `?debug=1` zeigt den Verbindungsstatus · `?sound=0` schaltet den Ton ab.
