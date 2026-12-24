# Shoutout-Overlay

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Zeigt in OBS eine Karte mit Profilbild, Name, eigener Notiz, zuletzt gespieltem Spiel und Kanal-Link, sobald du einen Shoutout gibst. Gesteuert wird alles über den [Simulat-Streamer](../streambot-server). Mehrere Shoutouts kurz hintereinander werden nacheinander angezeigt.

![Vorschau](vorschau.png)

| Datei | Zweck |
|---|---|
| `shoutout.html` | das Overlay (OBS-Browserquelle) |
| `sounds/` | optionale Sounds pro Streamer (`sounds/<loginname>.mp3`) |
| `einstellungen.json` | nur beim Simulat-Streamer: Szene, Überschrift, Dauer, Lautstärke aus *Overlays → Shoutout → Einstellungen* (URL-Parameter haben Vorrang) |

## Funktionen

- **Befehl `!so @name`** für Mods und dich
- **Automatisch bei Raids**: jeder Raider bekommt einen Shoutout
- **Automatisch für Freunde**: Streamer aus deiner Liste bekommen beim ersten Chatten im Stream einen Shoutout, mit eigenem Text auf der Karte
- **Eigener Sound pro Streamer**: `sounds/<loginname>.mp3`, sonst `sounds/standard.mp3`, sonst ohne Ton. Mit Sound bleibt die Karte so lange stehen, wie der Sound läuft.
- **Nur in der Gaming-Szene**: Bist du gerade in einer anderen Szene (Pause, Start, Ende), warten die Shoutouts und kommen, sobald du zurück bist
- **Chatnachricht und offizieller Twitch-Shoutout** werden erst geschickt, wenn die Karte wirklich erscheint

## 1. Einrichten

Im Simulat-Streamer im Tab **Overlays** bei *Shoutout* auf **Installieren** klicken. Dabei werden die Action **`Shoutout`** (Auslöser: Befehl `!so` / `!shoutout` für Mods und dich, Raid, erste Nachricht) und der Befehl mit angelegt.

Unter **⚙ Einstellungen** trägst du deine befreundeten Streamer ein (mit Text für die Karte und eigenem Sound), wählst die Szene und stellst Überschrift, Dauer und Lautstärke ein. Ob Chatnachricht und offizieller Twitch-Shoutout kommen, steht oben im Skript der Action (`CHAT_NACHRICHT`, `TWITCH_SHOUTOUT`).

Steht ein VIP auf deiner Liste, bekommt er nur den Shoutout und keine zusätzliche [VIP-Begrüßung](../vip-overlay/).

## 2. Overlay in OBS einbinden

Neue Quelle → *Browser*:

- **URL**: am einfachsten die gemeinsame Adresse aus **Overlays → Alle Overlays zusammen**, sonst die Adresse unter *Für OBS* bei *Shoutout*.
- Breite **1920**, Höhe **1080**, Hintergrund bleibt durchsichtig.
- Unter **Seitenberechtigungen** mindestens *Lesezugriff auf Benutzerinformationen* wählen. Nur dann kann das Overlay erkennen, welche Szene gerade läuft.

Ohne Seitenberechtigung zeigt das Overlay Shoutouts immer dann, wenn seine Browserquelle gerade auf Sendung ist. Das passt, wenn die Quelle nur in deiner Gaming-Szene liegt.

**Ausprobieren:** `shoutout.html?test=1` zeigt sofort eine Beispielkarte, `shoutout.html?test=kanalname` eine mit diesem Namen (und dessen Sound). `?debug=1` zeigt oben links den Verbindungsstatus und die empfangenen Nachrichten.

## Einstellungen per URL

Alles optional, mehrere Werte mit `&` verbinden, z. B. `shoutout.html?szene=Spiel&dauer=8&position=unten`.

| Parameter | Standard | Bedeutung |
|---|---|---|
| `host`, `port`, `endpoint`, `passwort` | – | Verbindung zum Server; hängt der Simulat-Streamer selbst an die Adresse |
| `szene` | `Game` | Name der Szene, in der Shoutouts erscheinen dürfen. Leer (`szene=`) = immer, wenn die Browserquelle auf Sendung ist |
| `dauer` | `12` | Anzeigedauer in Sekunden, wenn es keinen Sound gibt |
| `lautstaerke` | `0.8` | Lautstärke der Sounds (0 bis 1) |
| `text` | `Schaut mal vorbei!` | Überschrift über dem Namen |
| `farbe` | `00e5ff` | Leuchtfarbe als Hex-Wert ohne `#` |
| `position` | `mitte` | `oben`, `mitte` oder `unten` |
| `aktion` | `Shoutout` | Name der Action für Chatnachricht und Twitch-Shoutout |
| `test` | – | `1` oder ein Kanalname: zeigt eine Beispielkarte |
| `debug` | – | `1` zeigt den Verbindungsstatus |

## Wie es funktioniert

1. Die Action holt die Kanaldaten von Twitch und schickt per `CPH.WebsocketBroadcastJson` eine Nachricht an alle verbundenen Overlays:

   ```json
   { "typ": "areadox-so", "login": "kanal", "name": "Kanal", "avatar": "https://…", "spiel": "EVE Online", "notiz": "Text aus deiner Liste" }
   ```

2. Das Overlay reiht die Karte ein und zeigt sie, sobald die Gaming-Szene läuft.
3. In dem Moment ruft das Overlay die Action `Shoutout` mit `soModus` auf. Die schreibt dann die Chatnachricht und löst den Twitch-Shoutout aus.

Du kannst die Karte also auch aus eigenen Actions oder Programmen heraus auslösen, indem du so eine Nachricht schickst.
