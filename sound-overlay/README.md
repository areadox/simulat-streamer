# Sound-Overlay

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Spielt Sounds aus deinen Actions in OBS ab, z. B. bei Kanalpunkten, Befehlen oder Follows. Es ersetzt das Abspielen am PC, das Streamer.bot unter Windows macht, und ist für den [Simulat-Streamer](../streambot-server) gedacht.

| Datei | Zweck |
|---|---|
| `sound.html` | das Overlay (OBS-Browserquelle, unsichtbar) |
| `sounds/` | deine Sounddateien |

## Einrichten

1. In der Weboberfläche des Simulat-Streamers unter **Overlays** das `sound-overlay` installieren.
2. Die Adresse von `sound-overlay/sound.html` kopieren und in OBS als **Browserquelle** einfügen. Größe ist egal.
3. In den Eigenschaften der Browserquelle **„Audio über OBS steuern“** einschalten. Dann erscheint der Sound im Audio-Mixer und lässt sich dort regeln.
4. Sounds hochladen: unter *Overlays → Eigenes Overlay hochladen* als Ordner `sound-overlay/sounds` angeben und die Dateien hineinziehen.

## In Actions benutzen

Sub-Action:

```json
{ "type": "playSound", "file": "tada.mp3", "volume": 0.8, "wait": true }
```

- `file`: ein Dateiname aus `sound-overlay/sounds`, ein Pfad im Dateiordner (z. B. `alert-overlay/sounds/follow.mp3`) oder eine `https://`-Adresse
- `volume`: 0 bis 1 (Standard 1)
- `wait`: `true` = die Action macht erst weiter, wenn der Sound zu Ende ist

Im Skript: `CPH.PlaySound("tada.mp3", 0.8, true);` und `CPH.StopAllSounds();`

## Parameter

| Parameter | Wirkung |
|---|---|
| `?modus=nacheinander` | Sounds warten aufeinander, statt sich zu überlagern |
| `?lautstaerke=0.5` | Grundlautstärke für alle Sounds |
| `?debug=1` | zeigt Verbindung und die letzten Sounds an |

Im normalen Browser (zum Testen) muss man einmal klicken, damit Töne erlaubt sind. In OBS ist das nicht nötig.
