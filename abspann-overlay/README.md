# Abspann

Durchsichtiger Abspann für OBS: lässt alle Follower, Abos, Bits, Raids, Spenden, VIPs, Moderatoren und Chatter seit Streamstart als Rolltext durchlaufen und zeigt am Ende einen Schlusstext.

| Datei | Zweck |
|---|---|
| `abspann.html` | Das Overlay (Browserquelle 1920 × 1080) |
| `einstellungen.json` | Texte, Tempo, Farben, Abschnitte, wann es startet |

## So funktioniert es

Der Streambot-Server sammelt ab Streamstart mit, wer gefolgt, abonniert, verschenkt, gecheert, gespendet, geraidet oder im Chat geschrieben hat. Bei jedem neuen Stream fängt die Liste von vorn an. Das Overlay holt sie sich mit der WebSocket-Anfrage `GetCredits`, genau wie bei Streamer.bot.

**Wann es startet** (Einstellungen im Streambot-Server unter Overlays → Abspann):

- **Szene**: sobald in OBS die eingestellte Szene (Standard „Abspann“) aktiv wird. Beim Verlassen der Szene blendet es aus.
- **Beim Laden**: sofort, wenn die Browserquelle geladen wird (in OBS „Browser aktualisieren, wenn Szene aktiv wird“ anhaken).
- **Nur per Knopf**: über „▶ In OBS testen“ oder eine Action, die `{"areadox":"abspann","aktion":"start"}` sendet (`stop` blendet aus).

## URL-Parameter

`host`, `port`, `passwort` (hängt der Server selbst an), `test=1` (Beispieldaten), `debug=1`, sowie `titel`, `schluss`, `tempo`, `szene`, `start`, `wiederholen=1`, die Vorrang vor `einstellungen.json` haben.
