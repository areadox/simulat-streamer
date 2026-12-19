# Werbe-Overlay

Blendet in OBS Werbung für deine Kanäle und Projekte ein, z. B. GitHub, Discord oder deine Website. Die Einblendungen erscheinen automatisch alle paar Minuten (der Reihe nach oder zufällig) und zusätzlich, wenn jemand im Chat den passenden Befehl schreibt. Eingestellt wird alles bequem über eine eigene Einstellseite mit Live-Vorschau, die über Streamer.bot speichert.

![Vorschau](vorschau.png)

| Datei | Zweck |
|---|---|
| `werbung.html` | das Overlay (OBS-Browserquelle) |
| `einstellungen.html` | Einstellseite mit Vorschau, speichert direkt in den Ordner |
| `werbung.json` | die Liste deiner Werbungen und die allgemeinen Einstellungen |
| `streamerbot-werbung-speichern.cs` | Code für die Streamer.bot-Action, über die die Einstellseite speichert |
| `werbung/<id>/` | optionale eigene Dateien pro Werbung: `bild.png`, `rahmen.png`, `sound.mp3` |

## Funktionen

- beliebig viele Werbungen, jede mit eigener Farbe, eigenem Text, Symbol und Chatbefehl
- **automatisch** alle X Minuten, *der Reihe nach* oder *zufällig* (nie zweimal dieselbe hintereinander). Gezählt wird nur, solange die Browserquelle sichtbar ist, also z. B. nicht in der Pause-Szene.
- **Chatbefehle** wie `!github` oder `!discord`. Das Overlay liest den Chat direkt über den Streamer.bot-WebSocket mit, du brauchst dafür keine eigene Action. Nach jeder Einblendung gibt es eine einstellbare Sperre gegen Spam.
- **Chatnachricht** pro Werbung, z. B. mit dem Link: Der Bot schreibt sie beim Einblenden in den Chat, wahlweise bei jeder Einblendung oder nur beim Chatbefehl
- bei GitHub-Werbung optional die **zuletzt bearbeiteten Repos** live von GitHub, alternativ eigene Stichpunkte
- **eigenes Bild, eigener Rahmen und eigener Sound** pro Werbung
- Änderungen an `werbung.json` und an den Dateien greifen bei der nächsten Einblendung, ohne OBS neu zu laden

## 1. Dateien ablegen

Kopiere den ganzen Ordner `werbe-overlay` dorthin, wo deine Overlays liegen, z. B. in die Freigabe vom [Overlay-Server](../overlay-server) oder in einen lokalen Ordner.

## 2. Streamer.bot vorbereiten

1. *Servers/Clients → WebSocket Server*: **Auto Start** und **Enabled** an, Adresse `127.0.0.1`, Port `8080`. Das reicht schon für die Chatbefehle.
2. Damit die Einstellseite speichern kann: neue Action mit genau dem Namen **`Werbung speichern`** anlegen, Sub-Action *Core → C# → Execute C# Code*, den Inhalt von [`streamerbot-werbung-speichern.cs`](streamerbot-werbung-speichern.cs) einfügen.
3. Oben im Code bei `ORDNER` den Ordner eintragen, in dem `werbung.html` liegt, z. B. `@"X:\meinkanal\werbe-overlay"`. Danach **Compile** klicken; es muss „Compiled successfully“ erscheinen. Einen Auslöser braucht die Action nicht.

> Meldet die Einstellseite „Ordner nicht gefunden“, obwohl der Pfad stimmt, läuft Streamer.bot vermutlich als Administrator. Als Administrator sieht Streamer.bot keine verbundenen Netzlaufwerke. Trag dann den Netzwerkpfad ein, z. B. `@"\\192.168.0.10\overlays\meinkanal\werbe-overlay"`.

Die Action schreibt nur in diesen einen Ordner, und dort nur `werbung.json` sowie `bild.png`, `rahmen.png` und `sound.mp3` in `werbung/<id>/`.

Damit zusätzlich der Link im Chat erscheint, trag auf der Einstellseite bei der Werbung eine **Chatnachricht** ein. Das Overlay lässt sie beim Einblenden über die Action `Werbung speichern` in den Chat schreiben (über deinen Bot-Account, falls eingerichtet). Eigene Streamer.bot-Commands mit *Send Message to Channel* brauchst du dafür nicht mehr. Hast du noch welche von früher, lösch sie, sonst kommt der Link doppelt. Die Chatnachricht kommt nur, wenn die Browserquelle in OBS geladen ist, und nicht bei der Vorschau oder beim Test aus der Einstellseite.

Eine Werbung aus einer eigenen Action heraus auslösen (Sub-Action *Core → C# → Execute C# Code*):

```csharp
CPH.WebsocketBroadcastJson("{\"areadox\":\"werbung\",\"id\":\"github\"}");   // bestimmte Werbung
CPH.WebsocketBroadcastJson("{\"areadox\":\"werbung\"}");                     // die nächste aus der Liste
```

## 3. Werbungen einstellen

![Einstellseite](einstellungen.png)

1. `einstellungen.html` öffnen, egal in welchem Browser. Du kannst sie per Doppelklick als Datei öffnen oder über den Overlay-Server, z. B. `http://192.168.0.10:8090/meinkanal/werbe-overlay/einstellungen.html`. Die Seite verbindet sich von selbst mit Streamer.bot (oben steht dann „Speichern über Streamer.bot“).
2. Links Werbungen anlegen, kopieren, sortieren oder ausschalten. Rechts bearbeiten. Bild, Rahmen und Sound einfach in die Felder ziehen; sie werden sofort gespeichert.
3. **Speichern** (oder `Strg + S`). OBS übernimmt die Änderungen bei der nächsten Einblendung.
4. **📺 In OBS testen** blendet die ausgewählte Werbung sofort im echten Overlay ein. Das geht auch, wenn sie ausgeschaltet ist, und ungespeicherte Änderungen werden vorher gespeichert. Dafür muss die Seite über Streamer.bot verbunden sein.

Die Einstellseite muss auf demselben PC laufen wie Streamer.bot. Für einen anderen PC oder ein WebSocket-Passwort hängst du Parameter an: `einstellungen.html?host=192.168.0.20&port=8080&passwort=…` (beim Streambot-Server mit mehreren Benutzern zusätzlich `&endpoint=/u/<name>`)

**Ohne Streamer.bot-Action:** In Chrome und Edge gibt es zusätzlich den Knopf „Overlay-Ordner wählen“. Das klappt aber nur, wenn die Seite als Datei per Doppelklick geöffnet wurde, nicht über `http://`. In allen anderen Fällen kannst du bearbeiten und die `werbung.json` herunterladen, oder du bearbeitest sie direkt mit einem Texteditor (Aufbau siehe unten).

## 4. Overlay in OBS einbinden

Neue Quelle → *Browser*:

- **URL** vom Overlay-Server, z. B. `http://192.168.0.10:8090/meinkanal/werbe-overlay/werbung.html`, oder
- **Lokale Datei** geht nicht: Als lokale Datei darf OBS die `werbung.json` nicht nachladen und zeigt nur die eingebaute Beispiel-Werbung. Nutze daher den Overlay-Server oder einen anderen kleinen Webserver.

Breite **1920**, Höhe **1080**. Haken bei *Audio über OBS steuern*, wenn der Sound über einen eigenen Mixer-Kanal laufen soll.

**Ausprobieren:** `werbung.html?test=1` zeigt sofort eine Werbung und danach alle 20 Sekunden die nächste. `?debug=1` blendet unten links den Verbindungsstatus zu Streamer.bot ein.

## Einstellungen per URL

Überschreiben die Werte aus `werbung.json`, z. B. `werbung.html?intervall=10&pos=oben`.

| Parameter | Standard | Bedeutung |
|---|---|---|
| `host` | `127.0.0.1` | Adresse von Streamer.bot (der PC, auf dem OBS läuft) |
| `port` | `8080` | Port des Streamer.bot-WebSocket-Servers |
| `passwort` | – | falls in Streamer.bot ein WebSocket-Passwort gesetzt ist |
| `modus` | `liste` | `liste` (der Reihe nach) oder `zufall` |
| `intervall` | `20` | Minuten zwischen automatischen Einblendungen, `0` = aus |
| `start` | wie `intervall` | Minuten bis zur ersten automatischen Einblendung |
| `dauer` | `14` | Anzeigedauer in Sekunden |
| `cooldown` | `60` | Sekunden Sperre nach einer Einblendung durch den Chat |
| `pos` | `unten` | `unten`, `mitte` oder `oben` |
| `sound` | – | `0` schaltet alle Sounds ab |
| `lautstaerke` | `0.8` | Lautstärke eigener Sounddateien (0 bis 1) |
| `liste` | `werbung.json` | andere Listendatei, z. B. für eine zweite Szene |
| `test` | – | `1` zeigt sofort Werbungen im 20-Sekunden-Takt |
| `debug` | – | `1` zeigt den Verbindungsstatus |

`host` bleibt auch dann `127.0.0.1`, wenn das Overlay vom Overlay-Server kommt: Die Browserquelle läuft in OBS auf deinem Streaming-PC, und dort läuft auch Streamer.bot.

## Aufbau von `werbung.json`

```json
{
  "modus": "liste",
  "intervall": 20,
  "dauer": 14,
  "cooldown": 60,
  "pos": "unten",
  "lautstaerke": 0.8,
  "hinweis": "IM CHAT FÜR DEN LINK",
  "chatbei": "immer",
  "werbungen": [
    {
      "id": "github",
      "befehl": "!github",
      "farbe": "cyan",
      "symbol": "branch",
      "kopf": "OPEN SOURCE // REPOSITORY ONLINE",
      "gross": "GITHUB.COM/DEINNAME",
      "text": "SELBST PROGRAMMIERTE TOOLS — KOSTENLOS",
      "github": "deinname",
      "chat": "Meine Tools: https://github.com/deinname"
    }
  ]
}
```

`chatbei` legt fest, wann die Chatnachricht einer Werbung kommt: `immer` (bei jeder Einblendung, Standard) oder `befehl` (nur, wenn jemand den Chatbefehl schreibt).

Felder einer Werbung (alles außer `id` ist optional):

| Feld | Bedeutung |
|---|---|
| `id` | Name des Unterordners in `werbung/` (nur `a–z`, `0–9`, `-`, `_`) |
| `aktiv` | `false` = wird nicht eingeblendet |
| `befehl` | Chatbefehl, mehrere mit Komma: `"!discord,!dc"` |
| `chat` | Chatnachricht beim Einblenden, z. B. `"Mein Discord: https://discord.gg/…"` |
| `farbe` | `cyan`, `pink`, `gelb`, `lila` oder ein Hex-Wert wie `"#00ff88"` |
| `symbol` | eingebautes Symbol: `branch`, `web`, `chat`, `herz` oder `keins` |
| `kopf` | Text im Kopfbalken |
| `system`, `status` | die kleine Terminal-Zeile: `> SYSTEM::1A2B // STATUS` |
| `kanji` | Zeichen am rechten Rand |
| `gross` | der große Text. Was vor dem letzten `/` steht, wird abgedunkelt. |
| `text` | die gelbe Zeile |
| `hinweis` | Text hinter dem Befehl (Standard: allgemeiner `hinweis`) |
| `github` | GitHub-Benutzer: zeigt die zuletzt bearbeiteten Repos |
| `chips` | eigene Stichpunkte statt Repos: `["Clips", "Events"]` |
| `maxchips` | höchstens so viele Stichpunkte/Repos (Standard 5) |
| `dauer`, `lautstaerke` | eigene Werte nur für diese Werbung |
| `bildgroesse` | Kantenlänge des Bildes in px (Standard 150) |
| `rahmenabstand` | wie weit `rahmen.png` über die Karte ragt, in px (Standard −20) |
| `standardrahmen` | `false` blendet Kopfbalken und eingebauten Rahmen aus, wenn dein Rahmen alles übernimmt |
| `bild`, `rahmen`, `sound` | anderer Pfad statt `werbung/<id>/…`, oder `false` zum Abschalten |
