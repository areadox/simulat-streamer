# Steam

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Zeigt das aktuelle Steam-Spiel mit Spielzeit und Erfolgen und blendet neue Erfolge ein.

| Datei | Zweck |
|---|---|
| `steam.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `einstellungen.json` | was wann wo gezeigt wird |

## Simulat-Streamer

1. Im Tab **Dienste** bei *Steam* auf **Einrichten** klicken: eigenen Web-API-Schlüssel und die Adresse des Steam-Profils eintragen. Profil und Spieldetails müssen in Steam öffentlich sein.
2. Im Tab **Overlays** bei *Steam* auf **Installieren** klicken.
3. Unter **Einstellungen** Position, Dauer und Aussehen festlegen.
4. In **Alle Overlays zusammen** haben das Spiel und der neue Erfolg je eine eigene Ebene und lassen sich getrennt verschieben.

Der Server fragt alle 20 Sekunden nach, ein Erfolg erscheint also etwas später als im Spiel. Bei Spielen, die nicht von Steam kommen, gibt es nur den Namen.

## URL-Parameter

`?host=` · `?port=` · `?endpoint=` · `?passwort=` für die Verbindung zum Server · `?nur=spiel` oder `?nur=erfolg` zeigt nur einen der beiden Teile · `?sound=0` stumm · `?test=1` zeigt ein Beispiel.

## Rechte

Inoffizielles Angebot, nicht von Valve. Steam ist eine Marke der Valve Corporation. Bilder und Namen der Spiele gehören ihren Herstellern. Für die Schnittstelle gelten die [Steam Web API Terms of Use](https://steamcommunity.com/dev/apiterms).
