# Alert-Overlay

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Zeigt in OBS Alerts für **Follows, Subs, Resubs, Gift-Subs, Gift-Bombs, Bits, Raids und Spenden** (StreamElements, Streamlabs, Ko-fi, PayPal) – im Cyberpunk-Stil mit „entschlüsseltem“ Namen, Glitch-Effekten und Sound. Die Events kommen über den [Simulat-Streamer](../streambot-server). Texte, Farben, Dauer und Sounds stellst du bequem über eine Einstellseite mit Live-Vorschau ein.

![Vorschau](vorschau.png)

| Datei | Zweck |
|---|---|
| `follow-alert.html` | das Overlay (OBS-Browserquelle) |
| `alerts-einstellungen.html` | Einstellseite mit Vorschau, speichert über den Simulat-Streamer |
| `baukasten.js` | zeichnet selbst gestaltete Alerts aus Ebenen (Overlay und Einstellseite) |
| `standard.js` | eingebaute Standardwerte, gelten für alles, was nicht in `alerts.json` steht |
| `alerts.json` | Texte, Farben, Dauer und Sounds aller Alert-Arten |
| `sounds/` | deine eigenen Sounddateien (`.mp3`, `.wav`, `.ogg`) |
| `alerts/<art>/` | optionale eigene Bilder pro Alert-Art: `bild.png` (links neben dem Namen), `rahmen.png` (über der ganzen Karte) und `ebene-<id>.*` (Bilder im Baukasten) |

## Funktionen

- acht Alert-Arten (inkl. Spende), jede einzeln **ein- und ausschaltbar**
- pro Alert-Art eigene **Texte** (mit Platzhaltern wie `{anzahl}` oder `{empfaenger}`), **Farben**, **Anzeigedauer** und **Sound**
- **eigene Sounddateien** oder eingebaute Synth-Sounds, mit eigener Lautstärke
- **eigenes Bild und eigener Rahmen** pro Alert-Art, wie beim Werbe-Overlay. Auf Wunsch ohne den eingebauten Kopfbalken und Rahmen
- **Warteschlange**: kommen mehrere Alerts gleichzeitig, laufen sie nacheinander
- **Gift-Bomb-Schutz**: Bei einer Gift-Bomb erscheint ein einziger Alert statt einem pro verschenktem Sub
- **Chatnachrichten**: auf Wunsch schreibt der Bot zu jedem Alert eine Dankesnachricht in den Chat, Text pro Alert-Art einstellbar
- Änderungen an `alerts.json` greifen beim nächsten Alert, ohne OBS neu zu laden

## 1. Einrichten

Im Simulat-Streamer im Tab **Overlays** bei *Alerts* auf **Installieren** klicken. Dabei werden die Actions mit angelegt:

- **`Alerts speichern`**: über sie speichert die Einstellseite Texte, Bilder und Sounds
- **`Alerts Chat`**: schreibt zu jedem Alert eine Dankesnachricht in den Chat
- **`Alerts Eigene`**: spielt deine eigenen Alerts ab (siehe unten)

Die Chattexte stellst du auf der Einstellseite im Feld **Chatnachricht** ein (leer = keine Nachricht). Platzhalter: `{name}`, `{anzahl}`, `{empfaenger}`, `{stufe}`. Bei einer Gift-Bomb kommt nur eine Nachricht, nicht eine pro verschenktem Sub.

### Eigene Alerts

Auf der Einstellseite legst du mit **„+ Eigener Alert“** weitere Alerts an. Jeder bekommt einen Auslöser: Chatbefehl (z. B. `!hype`), Kanalpunkte-Belohnung (Titel) oder die erste Nachricht im Stream von jedem. Für VIPs gibt es ein eigenes Overlay: [`vip-overlay`](../vip-overlay/). Gelbe Zeile und Chatnachricht kennen `{name}` und `{nachricht}`.

Einen Alert aus einer eigenen Action heraus auslösen (Schritt *Skript*):

```js
CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'alert', type: 'raid', user: 'Name', amount: 42 }));
```

Mögliche Werte für `type`: `follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`, `spende` oder ein eigener Alert (`eigen_…`). Dazu optional `amount`, `recipient` und `tier` (`1`, `2`, `3` oder `"prime"`).

## 3. Alerts einstellen

![Einstellseite](einstellungen.png)

1. Im Tab **Overlays** bei *Alerts* auf **⚙ Einstellungen** klicken. Die Seite verbindet sich von selbst mit dem Server.
2. Links eine Alert-Art wählen und mit dem Haken ein- oder ausschalten. Rechts bearbeiten. Unter der Vorschau kannst du Testname, Anzahl und Sub-Stufe ändern.
3. Neue Sounds einfach in das Feld „Neuer Sound“ ziehen. Sie landen im Sound-Ordner und werden gleich für die gewählte Alert-Art eingestellt.
4. Unter **Bild & Rahmen** ein eigenes Bild (erscheint links neben dem Namen) und einen eigenen Rahmen (transparentes PNG über der ganzen Karte) hineinziehen. Sie werden sofort gespeichert und gelten nur für die gewählte Alert-Art. Größe und Überstand stellst du oben bei *Bildgröße* und *Rahmen-Überstand* ein.
5. **Speichern** (oder `Strg + S`). OBS übernimmt die Änderungen beim nächsten Alert.
6. **📺 In OBS testen** zeigt die gewählte Alert-Art mit deinen Testdaten sofort im echten Overlay. Das geht auch, wenn sie ausgeschaltet ist, und ungespeicherte Änderungen werden vorher gespeichert.

Position und Größe des ganzen Alert-Overlays stellst du im Simulat-Streamer im Tab **Overlays → Alle Overlays zusammen** ein. Dort gibt es auch einen einzigen OBS-Link für alle Overlays.

Ohne Verbindung lädt „Speichern“ die `alerts.json` herunter. Du kannst die Datei auch direkt bearbeiten (Aufbau siehe unten).

### Eigenes Design (Baukasten)

Statt der Cyberpunk-Karte kannst du jede Alert-Art selbst gestalten: oben im Editor auf **„Eigenes Design (Baukasten)“** klicken.

- **Ebenen** hinzufügen: Text (mit Platzhaltern wie `{name}` oder `{anzahl}`), Bild oder GIF, Profilbild und Formen (Rechteck, Kreis, mit Verlauf, Rand und Leuchten).
- Auf der Fläche anklicken und **ziehen**, an der gelben **Ecke** die Größe ändern. Pfeiltasten verschieben um 1 px (mit Umschalt 10 px), Entf löscht.
- Unten die Reihenfolge (▲ ▼), ein/aus und alle Eigenschaften: Schrift, Größe, Farbe, Kontur, Leuchten, Drehung, Deckkraft und ein Dauer-Effekt (Pulsieren, Wackeln, Schweben, Drehen, Leuchten, Blinken).
- Für den ganzen Alert wählst du, wie er **erscheint** und **verschwindet** (Einblenden, von oben/unten/links/rechts, Zoom, Aufploppen, Hereindrehen).
- Sound, Dauer und Chatnachricht bleiben wie gehabt. Mit „Cyberpunk-Karte“ wechselst du jederzeit zurück, dein Design bleibt gespeichert.

Das Profilbild gibt es bei eigenen Alerts. Bei Follow, Sub usw. zeigt die Ebene ihr Ersatzbild, falls du eins hochlädst.

## 4. Overlay in OBS einbinden

Am einfachsten über die gemeinsame Adresse aus **Overlays → Alle Overlays zusammen** (eine Browserquelle für alles). Einzeln geht es mit der Adresse unter *Für OBS* bei *Alerts*: neue Quelle → *Browser*, Breite **1920**, Höhe **1080**.

**Ausprobieren:** `follow-alert.html?test=1` spielt alle Alert-Arten nacheinander ab. `?debug=1` blendet unten links den Verbindungsstatus ein.

## Einstellungen per URL

| Parameter | Standard | Bedeutung |
|---|---|---|
| `host`, `port`, `endpoint`, `passwort` | – | Verbindung zum Server; hängt der Simulat-Streamer selbst an die Adresse |
| `sound` | – | `0` schaltet alle Sounds ab |
| `off` | – | Alert-Arten abschalten, z. B. `off=follow,cheer` |
| `einstellungen` | `alerts.json` | andere Einstellungsdatei, z. B. für eine zweite Szene |
| `test` | – | `1` spielt alle Alert-Arten nacheinander ab |
| `debug` | – | `1` zeigt den Verbindungsstatus |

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
