# Shoutout-Overlay

Zeigt in OBS eine Karte mit Profilbild, Name, eigener Notiz, zuletzt gespieltem Spiel und Kanal-Link, sobald du einen Shoutout gibst. Gesteuert wird alles über [Streamer.bot](https://streamer.bot). Mehrere Shoutouts kurz hintereinander werden nacheinander angezeigt.

![Vorschau](vorschau.png)

| Datei | Zweck |
|---|---|
| `shoutout.html` | das Overlay (OBS-Browserquelle) |
| `streamerbot-shoutout.cs` | Code für die Streamer.bot-Action |
| `sounds/` | optionale Sounds pro Streamer (`sounds/<loginname>.mp3`) |
| `einstellungen.json` | nur beim Streambot-Server: Szene, Überschrift, Dauer, Lautstärke aus *Overlays → Shoutout → Einstellungen* (URL-Parameter haben Vorrang) |

## Funktionen

- **Befehl `!so @name`** für Mods und dich
- **Automatisch bei Raids**: jeder Raider bekommt einen Shoutout
- **Automatisch für Freunde**: Streamer aus deiner Liste bekommen beim ersten Chatten im Stream einen Shoutout, mit eigenem Text auf der Karte
- **Eigener Sound pro Streamer**: `sounds/<loginname>.mp3`, sonst `sounds/standard.mp3`, sonst ohne Ton. Mit Sound bleibt die Karte so lange stehen, wie der Sound läuft.
- **Nur in der Gaming-Szene**: Bist du gerade in einer anderen Szene (Pause, Start, Ende), warten die Shoutouts und kommen, sobald du zurück bist
- **Chatnachricht und offizieller Twitch-Shoutout** werden erst geschickt, wenn die Karte wirklich erscheint

## 1. WebSocket-Server in Streamer.bot einschalten

*Servers/Clients → WebSocket Server*: **Auto Start** und **Enabled** an, Adresse `127.0.0.1`, Port `8080`. Ein Passwort ist optional (siehe unten).

## 2. Action anlegen

1. Neue Action mit genau dem Namen **`Shoutout`** anlegen. Das Overlay ruft sie später selbst auf, um Chatnachricht und Twitch-Shoutout auszulösen. Ein anderer Name geht auch, dann musst du ihn per `?aktion=…` angeben.
2. Sub-Action **Core → C# → Execute C# Code**: den Inhalt von [`streamerbot-shoutout.cs`](streamerbot-shoutout.cs) einfügen.
3. Oben im Code bei `Bekannte` deine befreundeten Streamer eintragen: Login-Name und ein kurzer Text für die Karte (`""` = kein Text).
4. Darunter mit `ChatNachricht` und `TwitchShoutout` festlegen, ob beim Erscheinen der Karte eine Chatnachricht mit Link und/oder der offizielle Twitch-Shoutout kommen soll.
5. **Compile** klicken. Es muss „Compiled successfully“ erscheinen.

### Auslöser (Triggers)

Alle Auslöser gehören an dieselbe Action `Shoutout`:

- **Befehl**: unter *Commands* einen Befehl `!so` anlegen (gern auch `!shoutout`), auf Mods und dich beschränken und mit der Action verknüpfen.
- **Raids**: Trigger *Twitch → Raid* hinzufügen. Jeder Raider bekommt dann automatisch einen Shoutout.
- **Freunde**: Trigger *Twitch → Chat → First Words* hinzufügen. Nur Streamer aus der Liste `Bekannte` bekommen dann einen Shoutout, sobald sie zum ersten Mal im Stream schreiben.

## 3. Overlay in OBS einbinden

Neue Quelle → *Browser*:

- **URL** vom Overlay-Server (siehe [`../overlay-server`](../overlay-server)), z. B. `http://192.168.0.10:8090/meinkanal/shoutout-overlay/shoutout.html`.
- Breite **1920**, Höhe **1080**, Hintergrund bleibt durchsichtig.
- Unter **Seitenberechtigungen** mindestens *Lesezugriff auf Benutzerinformationen* wählen. Nur dann kann das Overlay erkennen, welche Szene gerade läuft.
- Den Namen deiner Gaming-Szene per `?szene=…` angeben, z. B. `shoutout.html?szene=Spiel`. Standard ist `Game`.

Ohne Seitenberechtigung zeigt das Overlay Shoutouts immer dann, wenn seine Browserquelle gerade auf Sendung ist. Das passt, wenn die Quelle nur in deiner Gaming-Szene liegt.

**Ausprobieren:** `shoutout.html?test=1` zeigt sofort eine Beispielkarte, `shoutout.html?test=kanalname` eine mit diesem Namen (und dessen Sound). `?debug=1` zeigt oben links den Verbindungsstatus und die empfangenen Nachrichten.

## Einstellungen per URL

Alles optional, mehrere Werte mit `&` verbinden, z. B. `shoutout.html?szene=Spiel&dauer=8&position=unten`.

| Parameter | Standard | Bedeutung |
|---|---|---|
| `host` | `127.0.0.1` | Adresse von Streamer.bot (der PC, auf dem OBS läuft) |
| `port` | `8080` | Port des Streamer.bot-WebSocket-Servers |
| `passwort` | – | falls in Streamer.bot ein WebSocket-Passwort gesetzt ist |
| `endpoint` | `/` | Pfad des WebSocket-Servers, z. B. `/u/<name>` beim Streambot-Server mit mehreren Benutzern |
| `szene` | `Game` | Name der Szene, in der Shoutouts erscheinen dürfen. Leer (`szene=`) = immer, wenn die Browserquelle auf Sendung ist |
| `dauer` | `12` | Anzeigedauer in Sekunden, wenn es keinen Sound gibt |
| `lautstaerke` | `0.8` | Lautstärke der Sounds (0 bis 1) |
| `text` | `Schaut mal vorbei!` | Überschrift über dem Namen |
| `farbe` | `00e5ff` | Leuchtfarbe als Hex-Wert ohne `#` |
| `position` | `mitte` | `oben`, `mitte` oder `unten` |
| `aktion` | `Shoutout` | Name der Streamer.bot-Action für Chatnachricht und Twitch-Shoutout |
| `test` | – | `1` oder ein Kanalname: zeigt eine Beispielkarte |
| `debug` | – | `1` zeigt den Verbindungsstatus |

`host` bleibt auch dann `127.0.0.1`, wenn das Overlay vom Overlay-Server kommt. Die Browserquelle läuft nämlich in OBS auf deinem Streaming-PC, und dort läuft auch Streamer.bot.

## Wie es funktioniert

1. Die Action holt die Kanaldaten von Twitch und schickt per `CPH.WebsocketBroadcastJson` eine Nachricht an alle verbundenen Overlays:

   ```json
   { "typ": "areadox-so", "login": "kanal", "name": "Kanal", "avatar": "https://…", "spiel": "EVE Online", "notiz": "Text aus Bekannte" }
   ```

2. Das Overlay reiht die Karte ein und zeigt sie, sobald die Gaming-Szene läuft.
3. In dem Moment ruft das Overlay die Action `Shoutout` mit `soModus` auf. Die schreibt dann die Chatnachricht und löst den Twitch-Shoutout aus.

Du kannst die Karte also auch aus eigenen Actions oder Programmen heraus auslösen, indem du so eine Nachricht schickst.
