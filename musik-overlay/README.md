# Musik

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Zeigt den laufenden Titel aus [Jellyfin Stream Music](https://github.com/areadox/jellyfin_overlay) mit Cover, Fortschritt und „Wunsch von …“.

| Datei | Zweck |
|---|---|
| `musik.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `einstellungen.json` | was wann wo gezeigt wird |

## Simulat-Streamer

1. Jellyfin Stream Music mit dem Server verbinden: im Programm unter **Einstellungen → Simulat-Streamer** Adresse und Overlay-Passwort eintragen. Die Adresse steht im Tab **Dienste** unter *Meine Tools*.
2. Im Tab **Overlays** bei *Musik* auf **Installieren** klicken.
3. Unter **Einstellungen** Position, Dauer und Aussehen festlegen.

Das Programm bringt ein eigenes Overlay mit, das ohne Server läuft. Nimm in OBS nur eines von beiden. Dieses hier liegt mit in „Alle Overlays zusammen“ und geht auch, wenn OBS auf einem anderen Rechner läuft als die Musik.

## URL-Parameter

`?host=` · `?port=` · `?endpoint=` · `?passwort=` für die Verbindung zum Server · `?groesse=` in Prozent · `?test=1` zeigt ein Beispiel.
