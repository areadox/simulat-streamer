# Spielautomat

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Ein animierter Spielautomat für den Chat: Zuschauer setzen ihre Punkte, der Automat fährt ins Bild, dreht und verschwindet wieder.

| Datei | Zweck |
|---|---|
| `spielautomat.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `symbole/` | mitgelieferte Bilder für die Walzen (Brummbyte) |
| `bilder/`, `toene/` | hochgeladene Bilder und Töne |
| `einstellungen.json` | Einsätze, Symbole, Gewinne, Farben, Texte, Zeiten, Platz |

## Simulat-Streamer

1. Im Tab **Overlays** bei *Spielautomat* auf **Installieren** klicken. Die Actions **`Spielautomat`** und **`Spielautomat Runde`** und der Befehl **`!slot`** (für alle, 30 Sekunden Pause pro Zuschauer) werden mit angelegt.
2. Unter **Einstellungen** ist alles änderbar, auch Bilder, Gewinne, Töne und Farben.
3. Das Overlay ist automatisch in „Alle Overlays zusammen“ dabei.

`!slot 50` setzt 50 Punkte, `!slot alles` alle bis zum größten Einsatz. Der Server lost aus und bucht sofort, das Overlay zeigt das Ergebnis nur an. Mehrere Runden laufen nacheinander.

Gespielt wird mit den Zuschauerpunkten des Servers. Solange der Automat eingeschaltet ist, gibt es für Abos, Bits und Spenden keine Punkte, damit sich Einsätze nicht mit Geld kaufen lassen.

## URL-Parameter

`?test=1` zeigt eine Runde mit deinen Einstellungen · `?debug=1` zeigt den Verbindungsstatus · `?sound=0` schaltet den Ton ab · `?sprache=en` übersetzt die vorgegebenen Texte · `&groesse=`, `&halt=`, `&hoehe=`, `&bleiben=1` überschreiben die Einstellungen.
