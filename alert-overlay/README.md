# Alert-Overlay

Zeigt in OBS Alerts für **Follows, Subs, Resubs, Gift-Subs, Gift-Bombs, Bits, Raids und Spenden** (StreamElements, Streamlabs, Ko-fi) – im Cyberpunk-Stil mit „entschlüsseltem“ Namen, Glitch-Effekten und Sound. Die Events kommen direkt über den WebSocket-Server von Streamer.bot, du brauchst dafür keine eigenen Actions. Texte, Farben, Dauer und Sounds stellst du bequem über eine Einstellseite mit Live-Vorschau ein.

![Vorschau](vorschau.png)

| Datei | Zweck |
|---|---|
| `follow-alert.html` | das Overlay (OBS-Browserquelle) |
| `alerts-einstellungen.html` | Einstellseite mit Vorschau, speichert über Streamer.bot |
| `alerts.json` | Texte, Farben, Dauer und Sounds aller Alert-Arten |
| `streamerbot-alerts-speichern.cs` | Code für die Streamer.bot-Action, über die die Einstellseite speichert |
| `streamerbot-alerts-chat.cs` | Code für die Streamer.bot-Action, die die Dankesnachrichten in den Chat schreibt |
| `sounds/` | deine eigenen Sounddateien (`.mp3`, `.wav`, `.ogg`) |
| `alerts/<art>/` | optionale eigene Bilder pro Alert-Art: `bild.png` (links neben dem Namen) und `rahmen.png` (über der ganzen Karte) |

## Funktionen

- acht Alert-Arten (inkl. Spende), jede einzeln **ein- und ausschaltbar**
- pro Alert-Art eigene **Texte** (mit Platzhaltern wie `{anzahl}` oder `{empfaenger}`), **Farben**, **Anzeigedauer** und **Sound**
- **eigene Sounddateien** oder eingebaute Synth-Sounds, mit eigener Lautstärke
- **eigenes Bild und eigener Rahmen** pro Alert-Art, wie beim Werbe-Overlay. Auf Wunsch ohne den eingebauten Kopfbalken und Rahmen
- **Warteschlange**: kommen mehrere Alerts gleichzeitig, laufen sie nacheinander
- **Gift-Bomb-Schutz**: Bei einer Gift-Bomb erscheint ein einziger Alert statt einem pro verschenktem Sub
- **Chatnachrichten**: auf Wunsch schreibt der Bot zu jedem Alert eine Dankesnachricht in den Chat, Text pro Alert-Art einstellbar
- Änderungen an `alerts.json` greifen beim nächsten Alert, ohne OBS neu zu laden

## 1. Dateien ablegen

Kopiere den ganzen Ordner `alert-overlay` dorthin, wo deine Overlays liegen, z. B. in die Freigabe vom [Overlay-Server](../overlay-server).

## 2. Streamer.bot vorbereiten

1. *Servers/Clients → WebSocket Server*: **Auto Start** und **Enabled** an, Adresse `127.0.0.1`, Port `8080`. Das reicht schon für die Alerts selbst.
2. Damit die Einstellseite speichern kann: neue Action mit genau dem Namen **`Alerts speichern`** anlegen, Sub-Action *Core → C# → Execute C# Code*, den Inhalt von [`streamerbot-alerts-speichern.cs`](streamerbot-alerts-speichern.cs) einfügen.
3. Oben im Code bei `ORDNER` den Ordner eintragen, in dem `follow-alert.html` liegt, und bei `SOUNDORDNER` den Sound-Ordner, z. B. `@"X:\meinkanal\alert-overlay"` und `@"X:\meinkanal\alert-overlay\sounds"`. Danach **Compile** klicken; es muss „Compiled successfully“ erscheinen. Einen Auslöser braucht die Action nicht.

> Meldet die Einstellseite „Ordner nicht gefunden“, obwohl der Pfad stimmt, läuft Streamer.bot vermutlich als Administrator. Als Administrator sieht Streamer.bot keine verbundenen Netzlaufwerke. Trag dann den Netzwerkpfad ein, z. B. `@"\\192.168.0.10\overlays\meinkanal\alert-overlay"`.

### Chatnachrichten (optional)

Damit der Bot sich im Chat bedankt: neue Action **`Alerts Chat`** anlegen, Sub-Action *Core → C# → Execute C# Code*, den Inhalt von [`streamerbot-alerts-chat.cs`](streamerbot-alerts-chat.cs) einfügen und **Compile** klicken. Dann unter *Triggers* die Twitch-Auslöser **Follow, Subscription, Resubscription, Gift Subscription, Gift Bomb, Cheer** und **Raid** hinzufügen.

Die Texte stellst du auf der Einstellseite im Feld **Chatnachricht** ein (leer = keine Nachricht). Beim Speichern legt die Action `Alerts speichern` sie zusätzlich als globale Variablen `alertChat_follow`, `alertChat_sub` … in Streamer.bot ab; daraus liest `Alerts Chat`. Speichere die Einstellungen deshalb einmal über die Einstellseite, bevor du die Chatnachrichten ausprobierst. Platzhalter: `{name}`, `{anzahl}`, `{empfaenger}`, `{stufe}`. Bei einer Gift-Bomb kommt nur eine Nachricht, nicht eine pro verschenktem Sub.

### Eigene Alerts und VIP-Begrüßung (nur Streambot-Server)

Auf der Einstellseite legst du mit **„+ Eigener Alert“** weitere Alerts an. Jeder bekommt einen Auslöser: Chatbefehl (z. B. `!hype`), Kanalpunkte-Belohnung (Titel) oder die erste Nachricht im Stream eines VIPs, Moderators, Abonnenten, bestimmter Zuschauer oder von jedem. **„+ VIP-Begrüßung“** legt fertig einen Alert an, der VIPs bei ihrer ersten Nachricht mit Profilbild begrüßt. Gelbe Zeile und Chatnachricht kennen `{name}` und `{nachricht}`. Abgespielt werden sie von der mitgelieferten Action **`Alerts Eigene`** (Skript `streambot-server/scripts/alerts-eigene.js`).

Oben im Code steht `ALS_BOT = true`: Die Nachricht geht dann über deinen Bot-Account, falls du einen in Streamer.bot eingerichtet hast, sonst über deinen eigenen.

Die Action `Alerts speichern` schreibt nur `alerts.json` in `ORDNER`, nur `bild.png` und `rahmen.png` in `ORDNER\alerts\<art>` und nur Audiodateien (`.mp3`, `.wav`, `.ogg`) in `SOUNDORDNER`. Löschen kann sie nur `bild.png` und `rahmen.png`.

> Wer die Action schon von früher hat: den neuen Code aus `streamerbot-alerts-speichern.cs` einfügen (`ORDNER` und `SOUNDORDNER` wieder eintragen) und neu kompilieren, sonst klappt das Hochladen von Bild und Rahmen nicht.

Einen Alert aus einer eigenen Action heraus auslösen (Sub-Action *Core → C# → Execute C# Code*):

```csharp
CPH.WebsocketBroadcastJson("{\"areadox\":\"alert\",\"type\":\"raid\",\"user\":\"Name\",\"amount\":42}");
```

Mögliche Werte für `type`: `follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`. Dazu optional `amount`, `recipient` und `tier` (`1`, `2`, `3` oder `"prime"`).

## 3. Alerts einstellen

![Einstellseite](einstellungen.png)

1. `alerts-einstellungen.html` öffnen, am besten über den Overlay-Server, z. B. `http://192.168.0.10:8090/meinkanal/alert-overlay/alerts-einstellungen.html`. Die Seite verbindet sich von selbst mit Streamer.bot (oben steht dann „Speichern über Streamer.bot“).
2. Links eine Alert-Art wählen und mit dem Haken ein- oder ausschalten. Rechts bearbeiten. Unter der Vorschau kannst du Testname, Anzahl und Sub-Stufe ändern.
3. Neue Sounds einfach in das Feld „Neuer Sound“ ziehen. Sie landen im Sound-Ordner und werden gleich für die gewählte Alert-Art eingestellt.
4. Unter **Bild & Rahmen** ein eigenes Bild (erscheint links neben dem Namen) und einen eigenen Rahmen (transparentes PNG über der ganzen Karte) hineinziehen. Sie werden sofort gespeichert und gelten nur für die gewählte Alert-Art. Größe und Überstand stellst du oben bei *Bildgröße* und *Rahmen-Überstand* ein.
5. **Speichern** (oder `Strg + S`). OBS übernimmt die Änderungen beim nächsten Alert.
6. **📺 In OBS testen** zeigt die gewählte Alert-Art mit deinen Testdaten sofort im echten Overlay. Das geht auch, wenn sie ausgeschaltet ist, und ungespeicherte Änderungen werden vorher gespeichert.

Position und Größe des ganzen Alert-Overlays stellst du im Streambot-Server im Tab **Overlays → Alle Overlays zusammen** ein. Dort gibt es auch einen einzigen OBS-Link für alle Overlays.

Die Einstellseite muss auf demselben PC laufen wie Streamer.bot. Für einen anderen PC oder ein WebSocket-Passwort hängst du Parameter an: `alerts-einstellungen.html?host=192.168.0.20&port=8080&passwort=…` (beim Streambot-Server mit mehreren Benutzern zusätzlich `&endpoint=/u/<name>`)

**Ohne Streamer.bot-Action** kannst du trotzdem alles einstellen: „Speichern“ lädt dann die `alerts.json` herunter, die du neben `follow-alert.html` legst. Oder du bearbeitest die Datei direkt mit einem Texteditor (Aufbau siehe unten).

## 4. Overlay in OBS einbinden

Neue Quelle → *Browser*:

- **URL** vom Overlay-Server, z. B. `http://192.168.0.10:8090/meinkanal/alert-overlay/follow-alert.html`
- Breite **1920**, Höhe **1080**
- Haken bei *Audio über OBS steuern*, wenn der Sound über einen eigenen Mixer-Kanal laufen soll

Als **lokale Datei** darf OBS die `alerts.json` nicht nachladen und nutzt dann die eingebauten Standardwerte. Nimm daher den Overlay-Server oder einen anderen kleinen Webserver.

**Ausprobieren:** `follow-alert.html?test=1` spielt alle Alert-Arten nacheinander ab. `?debug=1` blendet unten links den Verbindungsstatus zu Streamer.bot ein.

## Einstellungen per URL

| Parameter | Standard | Bedeutung |
|---|---|---|
| `host` | `127.0.0.1` | Adresse von Streamer.bot (der PC, auf dem OBS läuft) |
| `port` | `8080` | Port des Streamer.bot-WebSocket-Servers |
| `passwort` | – | falls in Streamer.bot ein WebSocket-Passwort gesetzt ist |
| `sound` | – | `0` schaltet alle Sounds ab |
| `off` | – | Alert-Arten abschalten, z. B. `off=follow,cheer` |
| `einstellungen` | `alerts.json` | andere Einstellungsdatei, z. B. für eine zweite Szene |
| `test` | – | `1` spielt alle Alert-Arten nacheinander ab |
| `debug` | – | `1` zeigt den Verbindungsstatus |

`host` bleibt auch dann `127.0.0.1`, wenn das Overlay vom Overlay-Server kommt: Die Browserquelle läuft in OBS auf deinem Streaming-PC, und dort läuft auch Streamer.bot.

## Aufbau von `alerts.json`

```json
{
  "lautstaerke": 0.8,
  "soundordner": "sounds/",
  "abstand": 130,
  "alerts": {
    "follow": {
      "aktiv": true,
      "titel": "NEW FOLLOWER DETECTED",
      "system": "NEURAL_LINK",
      "status": "IDENTITY DECRYPTED",
      "kanjiLinks": "接続",
      "kanjiRechts": "新規",
      "kopf": "gelb",
      "kopftext": "schwarz",
      "rahmen": "pink",
      "dauer": 7,
      "sound": "follow.mp3",
      "text": "JOINED THE NETWORK"
    }
  }
}
```

Allgemeine Felder:

| Feld | Bedeutung |
|---|---|
| `lautstaerke` | Lautstärke der Sounddateien (0 bis 1) |
| `soundordner` | Sound-Ordner relativ zu `follow-alert.html` (Standard `sounds/`) |
| `abstand` | Abstand des Alerts vom oberen Bildrand in px (Standard 130) |

Felder einer Alert-Art unter `alerts` (`follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`). Alles ist optional, fehlende Felder nehmen den eingebauten Standard.

| Feld | Bedeutung |
|---|---|
| `aktiv` | `false` = wird nicht angezeigt |
| `titel` | Text im Kopfbalken |
| `chat` | Dankesnachricht im Chat (leer = keine), siehe [Chatnachrichten](#chatnachrichten-optional) |
| `text` | die gelbe Zeile. Platzhalter: `{anzahl}` (Monate, Bits, Subs, Zuschauer oder Spendenbetrag wie „5,00 €“), `{empfaenger}` (bei Gift-Subs), `{name}`, `{nachricht}` (bei Spenden) |
| `textOhne` | gelbe Zeile, wenn ein Platzhalter-Wert fehlt (sonst steht dort `?`) |
| `system`, `status` | die kleine Terminal-Zeile: `> SYSTEM::1A2B // STATUS` |
| `kanjiLinks`, `kanjiRechts` | Zeichen am linken und rechten Rand |
| `kopf`, `rahmen` | Farbe von Kopfbalken und Rahmen: `cyan`, `pink`, `gelb`, `lila` oder ein Hex-Wert wie `"#00ff88"` |
| `kopftext` | Schrift im Kopfbalken: `schwarz` oder `weiss` |
| `dauer` | Anzeigedauer in Sekunden |
| `sound` | Dateiname aus dem Sound-Ordner, ein eingebauter Sound (`synth:follow`, `synth:sub`, `synth:cheer`, `synth:big`) oder `aus` |
| `lautstaerke` | eigene Lautstärke nur für diese Alert-Art |
| `gross` | `true` = großer Auftritt mit Wackeln und schnellem Leuchten |
| `stufe` | `true` = Sub-Stufe anzeigen (`// TIER 1`, `// PRIME GAMING`) |
| `bildgroesse` | Größe des eigenen Bilds in px (Standard 140) |
| `rahmenabstand` | wie weit der eigene Rahmen über die Karte hinausragt, in px (Standard -20, negativ = größer als die Karte) |
| `standardrahmen` | `false` = eingebauten Kopfbalken und Rahmen ausblenden, z. B. wenn dein eigener Rahmen alles mitbringt |
| `bild`, `rahmenbild` | anderer Pfad oder Adresse für Bild bzw. Rahmen statt `alerts/<art>/bild.png` und `rahmen.png`; `false` = keins |
