# Subathon

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Subathon-Timer mit Steuer-Dock. Subs, Gift Subs, Bits und optional Follows oder Raids verlängern den Timer automatisch.

Das ist das [Subathon-Tool](https://github.com/areadox/Subathon-Tool) als Overlay für den Simulat-Streamer. Das Windows-Programm brauchst du dafür nicht.

## Einrichten

1. Im Simulat-Streamer im Tab **Overlays** bei *Subathon* auf **Installieren** klicken. Dabei entsteht die Action **Subathon Bus**, über die Overlay und Dock miteinander reden.
2. Den Timer in OBS anzeigen: entweder über den gemeinsamen Link unter *Alle Overlays zusammen* (dort auch verschieben und Größe einstellen) oder einzeln über *Adresse kopieren* bei `subathon` (Browserquelle 800 × 400).
3. **Steuerung:** Auf der Karte auf **⚙ Steuerung** klicken. Die Seite öffnet sich im Browser. Du kannst sie in OBS auch als Dock einbinden: *Docks → Benutzerdefinierte Browser-Docks…*, Name `Subathon`, als URL die Adresse der Steuerung.

**Legende:** Die Ebene `subathon-legende` zeigt, was wie viel Zeit bringt (Subs, Gift Subs, Bits, Follow, Raid). Die Werte kommen live aus den Einstellungen der Steuerung, Einträge mit 0 fehlen, bei Happy Hour stehen die vervielfachten Werte da. Sie blendet sich zusammen mit dem Timer aus.

**Finale:** Läuft der Timer ab, zeigt die eigene Ebene `subathon-feuerwerk` ein Feuerwerk über das ganze Bild und einen Dankestext, der Timer blendet sich dabei aus. Unter *Alle Overlays zusammen* ist sie schon dabei, einzeln als Browserquelle in 1920 × 1080. Ein- und ausschalten, Text und „🎆 Finale testen“ findest du in der Steuerung.

Die Browserquelle mit dem Timer muss in OBS laufen, denn sie zählt die Zeit. „Quelle herunterfahren, wenn nicht sichtbar“ also ausschalten. Den Timer nur **einmal** in OBS verwenden.

## Bedienung

Im Dock: Start/Pause, ±1m/5m/10m/1h, freie Zeiteingabe (`15m`, `1h30m`, `2:00:00`), Happy Hour, Platzhalter, Statistik, Verlauf und Einstellungen (Zeit pro Sub, Bits, Follow, Raid, Höchstdauer, Sprache).

Im Chat (nur Mods und Kanal): `!sa start`, `!sa pause`, `!sa add 10m`, `!sa minus 5m`, `!sa set 2h`, `!sa happy 2 30m`, `!sa happy aus`, `!sa ausblenden` / `einblenden`, `!sa unsichtbar` / `sichtbar`. Statt `!sa` geht auch `!subathon`.

Optik per Parameter an der Overlay-Adresse: `scale`, `accent`, `accent2`, `title`, `pos`, `panel=0`, `popups=0`, `lang`. Alle Details stehen im [Subathon-Tool](https://github.com/areadox/Subathon-Tool#optik-per-url).

## Gut zu wissen

- Der Timerstand liegt im Browserspeicher der OBS-Browserquelle. Er übersteht OBS- und PC-Neustarts. Ein Stand aus dem Windows-Programm wird nicht übernommen; stell die Zeit einmal im Dock mit *Setzen* ein.
- In der Vorschau im Overlays-Tab läuft nur eine Beispielzeit. Sie zählt nichts und stört den echten Timer nicht.

Copyright (C) 2026 areadox – AGPL-3.0-or-later
