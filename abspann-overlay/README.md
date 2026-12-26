# Abspann

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Durchsichtiger Abspann für OBS: lässt alle Follower, Abos, Bits, Raids, Spenden, VIPs, Moderatoren und Chatter seit Streamstart als Rolltext durchlaufen und zeigt am Ende einen Schlusstext.

| Datei | Zweck |
|---|---|
| `abspann.html` | Das Overlay (Browserquelle 1920 × 1080) |
| `einstellungen.json` | Texte, Tempo, Farben, Abschnitte, wann es startet |

## So funktioniert es

Der Simulat-Streamer sammelt ab Streamstart mit, wer gefolgt, abonniert, verschenkt, gecheert, gespendet, geraidet oder im Chat geschrieben hat. Bei jedem neuen Stream fängt die Liste von vorn an. Das Overlay holt sie sich mit der WebSocket-Anfrage `GetCredits`, genau wie bei Streamer.bot.

**Wann es startet** (Einstellungen im Simulat-Streamer unter Overlays → Abspann):

- **Szene**: sobald in OBS die eingestellte Szene (Standard „Abspann“) aktiv wird. Beim Verlassen der Szene blendet es aus.
- **Beim Laden**: sofort, wenn die Browserquelle geladen wird (in OBS „Browser aktualisieren, wenn Szene aktiv wird“ anhaken).
- **Nur per Knopf**: über „▶ In OBS testen“ oder eine Action, die `{"areadox":"abspann","aktion":"start"}` sendet (`stop` blendet aus).

## Stream-Ende: Raid und Beenden

In den Einstellungen unter „Stream-Ende“ (gilt beim Wechsel in die eingestellte Szene):

- **Raid-Fenster in OBS öffnen**: Das OBS-Plugin „Simulat-Streamer Multistream“ zeigt ein Fenster mit deinen bekannten Streamern aus der Shoutout-Liste, die gerade live sind, oder du gibst einen Kanal ein. Der Server startet den Raid bei Twitch.
- **Sofort raiden**: Twitch wartet nach dem Raid-Start bis zu 90 Sekunden, und nur Twitchs eigener Knopf „Jetzt raiden“ überspringt das; Programme dürfen es nicht. Der Knopf „Sofort raiden“ im Raid-Fenster startet deshalb den Raid und öffnet gleich deinen Twitch-Chat im Browser, wo du „Jetzt raiden“ anklickst. Du musst dort mit deinem Kanal angemeldet sein. Läuft der Raid schon, öffnet „Jetzt raiden …“ im Dock dasselbe Fenster.
- **Mikrofon stummschalten**: solange die Szene läuft, sind alle Mikrofone oder die gewählte Audioquelle stumm. Beim Verlassen der Szene gehen sie wieder an, auch nach einem Neustart von OBS. Was vorher schon stumm war, bleibt stumm.
- **Stream beenden**: nach dem Raid (sobald Twitch ihn ausführt, ohne Raid nach dem Abspann) oder nach dem Abspann, jeweils nach dem eingestellten Nachlauf. Beendet werden der Multistream und „Stream starten“ in OBS. Wer vorher die Szene wechselt, bricht das Beenden ab.
- Am Ende des Rolltexts schickt das Overlay die WebSocket-Anfrage `CreditsFertig`.

## URL-Parameter

`host`, `port`, `passwort` (hängt der Server selbst an), `test=1` (Beispieldaten), `debug=1`, sowie `titel`, `schluss`, `tempo`, `szene`, `start`, `wiederholen=1`, die Vorrang vor `einstellungen.json` haben.
