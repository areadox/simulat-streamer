# Roulette

Ein Rad mit eigenen Feldern für den Stream: Es erscheint, zählt herunter, dreht sich und zeigt groß an, welches Feld gezogen wurde.

| Datei | Zweck |
|---|---|
| `roulette.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `einstellungen.json` | Felder, Zeiten, Chatnachricht, Belohnung, Lautstärke, Farbe |

## Streambot-Server

1. Im Tab **Overlays** bei *Roulette* auf **Installieren** klicken. Die Action **`Roulette`** und der Befehl **`!roulette`** (anfangs nur für Mods) werden mit angelegt.
2. Unter **Einstellungen** trägst du die Felder ein. Größere Felder sind breiter und kommen entsprechend öfter. Jedes Feld kann eine Action starten.
3. Das Overlay ist automatisch in „Alle Overlays zusammen“ dabei. Position und Größe stellst du dort ein.

Gestartet wird das Rad per Chatbefehl, Kanalpunkte-Belohnung, automatisch alle paar Minuten (Timer „Roulette“) oder mit dem Knopf **Speichern und jetzt drehen**. Das Feld zieht der Server, das Overlay zeigt es nur an. Mehrere Starts laufen nacheinander.

Platzhalter in der Chatnachricht: `{feld}` und `{name}`. In der Action des Feldes: `%feld%`, `%feldNummer%`, `%user%`.

## URL-Parameter

`?test=1` dreht das Rad einmal mit deinen Feldern · `?debug=1` zeigt den Verbindungsstatus · `?sound=0` schaltet den Ton ab.
