# Shoutout-Overlay

Zeigt in OBS eine Karte mit Profilbild, Name, zuletzt gespieltem Spiel und Kanal-Link, sobald du einen Shoutout gibst. Gesteuert wird alles über [Streamer.bot](https://streamer.bot). Mehrere Shoutouts kurz hintereinander werden nacheinander angezeigt.

![Vorschau](vorschau.png)

| Datei | Zweck |
|---|---|
| `shoutout.html` | das Overlay (OBS-Browserquelle) |
| `streamerbot-shoutout.cs` | Code für die Streamer.bot-Action |

## 1. WebSocket-Server in Streamer.bot einschalten

*Servers/Clients → WebSocket Server*: **Auto Start** und **Enabled** an, Adresse `127.0.0.1`, Port `8080`. Ein Passwort ist optional (siehe unten).

## 2. Action anlegen

Neue Action, z. B. „Shoutout“, mit diesen Sub-Actions in genau dieser Reihenfolge:

1. **Twitch → User → Get User Info for Target**: Als Benutzer `%input0%` eintragen, also das erste Wort nach dem Befehl. Das `@` davor entfernt Streamer.bot selbst.
2. **Core → C# → Execute C# Code**: den Inhalt von `streamerbot-shoutout.cs` einfügen, dann **Compile** klicken. Es muss „Compiled successfully“ erscheinen.
3. Optional **Twitch → Chat → Twitch Shoutout**, damit zusätzlich der offizielle Twitch-Shoutout ausgelöst wird. Und/oder **Send Message to Channel** mit z. B. `Schaut bei %targetUser% vorbei: https://twitch.tv/%targetUserName%`.

### Auslöser (Triggers)

- **Befehl**: unter *Commands* einen Befehl `!so` anlegen, auf Mods und dich beschränken und die Action als Auslöser verknüpfen.
- **Automatisch bei Raids** (optional): eine zweite Action mit dem Auslöser *Twitch → Raid* anlegen. Bei Sub-Action 1 steht dort `%userName%` statt `%input0%`, der Rest ist gleich.
- **Nur für befreundete Streamer** (optional): Lege in Streamer.bot eine Benutzergruppe an, z. B. „Freunde“. Füge vor Sub-Action 2 eine *If/Else*-Prüfung „User in Group“ ein. So kommt die Karte nur bei Kanälen, die du kennst.

## 3. Overlay in OBS einbinden

Neue Quelle → *Browser*:

- **Lokale Datei**: `shoutout.html` auswählen, oder
- **URL** vom Overlay-Server (siehe [`../overlay-server`](../overlay-server)), z. B. `http://192.168.0.10:8090/meinkanal/shoutout.html`

Breite **1920**, Höhe **1080**, Hintergrund bleibt durchsichtig. Haken bei *Audio über OBS steuern* ist nicht nötig.

Der kleine rote Punkt unten rechts heißt: keine Verbindung zu Streamer.bot. Steht die Verbindung, verschwindet er.

**Ausprobieren ohne Streamer.bot:** `shoutout.html?test=1` zeigt sofort eine Beispielkarte.

## Einstellungen per URL

Alles optional, mehrere Werte mit `&` verbinden, z. B. `shoutout.html?dauer=8&farbe=00c2ff&position=oben`.

| Parameter | Standard | Bedeutung |
|---|---|---|
| `host` | `127.0.0.1` | Adresse von Streamer.bot (der PC, auf dem OBS läuft) |
| `port` | `8080` | Port des Streamer.bot-WebSocket-Servers |
| `passwort` | – | falls in Streamer.bot ein WebSocket-Passwort gesetzt ist |
| `dauer` | `10` | Anzeigedauer in Sekunden |
| `farbe` | `9146ff` | Akzentfarbe als Hex-Wert ohne `#` |
| `position` | `unten` | `oben`, `unten` oder `mitte` |
| `text` | `Schaut vorbei bei` | Überschrift über dem Namen |
| `test` | – | `1` zeigt eine Beispielkarte |

`host` bleibt auch dann `127.0.0.1`, wenn das Overlay vom Overlay-Server kommt. Die Browserquelle läuft nämlich in OBS auf deinem Streaming-PC, und dort läuft auch Streamer.bot.

## Wie es funktioniert

Der C#-Code schickt per `CPH.WebsocketBroadcastJson` eine kleine Nachricht an alle verbundenen WebSocket-Clients:

```json
{ "typ": "shoutout", "login": "kanal", "name": "Kanal", "avatar": "https://…", "spiel": "EVE Online" }
```

Das Overlay abonniert in Streamer.bot die Ereignisse `General → Custom` und zeigt jede Nachricht mit `"typ": "shoutout"` an. Du kannst die Karte also auch aus eigenen Actions oder Programmen heraus auslösen.
