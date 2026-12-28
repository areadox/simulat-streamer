# Chat

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Zeigt den Chat von Twitch, YouTube und Kick in einem gemeinsamen Fenster, mit Emotes, Rollen-Abzeichen und Super Chats.

| Datei | Zweck |
|---|---|
| `chat.html` | das Overlay (OBS-Browserquelle 1920 × 1080) |
| `einstellungen.json` | Position, Größe, Aussehen, was gezeigt wird |

## Simulat-Streamer

1. Im Tab **Overlays** bei *Chat* auf **Installieren** klicken.
2. Unter **Einstellungen** Position, Größe und Aussehen wählen.
3. YouTube und Kick verbindest du im Tab **Multistream**. Wie der Kick-Chat zum Server kommt, steht im Hilfe-Wiki unter *Chat von YouTube und Kick*.

Gelöschte Nachrichten und Nachrichten gebannter Zuschauer verschwinden auch im Overlay. Ausnahme: Einzelne gelöschte Nachrichten auf Kick, die meldet Kick nicht.

Emotes von Twitch und Kick kommen direkt von der Plattform. Mit *7TV, BetterTTV und FrankerFaceZ* fragt das Overlay bei diesen Diensten die Emotes deines Twitch-Kanals ab (übermittelt wird nur die Kanal-ID). YouTube gibt eigene Kanal-Emojis nur als Text heraus.

Bei Stream Together zeigt das Overlay auch Nachrichten aus den Chats der Mitstreamer, mit dem Kanal hinter dem Namen. Abschalten lässt sich das im Simulat-Streamer unter **Befehle → Stream Together**.

## URL-Parameter

`?position=oben-rechts` · `?test=1` zeigt Beispielnachrichten · `?debug=1` zeigt den Verbindungsstatus.
