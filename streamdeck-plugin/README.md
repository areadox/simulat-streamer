# Simulat-Streamer – Stream-Deck-Plugin

🇩🇪 Deutsch · [🇬🇧 English](README.en.md)

Plugin für das Elgato Stream Deck, das den Simulat-Streamer steuert. Dieselbe Datei ist für Windows 10 und neuer und für macOS 12 und neuer. Für Linux gibt es von Elgato keine Stream-Deck-App.

## Installieren

1. [de.areadox.streambot.streamDeckPlugin](https://github.com/areadox/simulat-streamer/releases/download/streamdeck-plugin/de.areadox.streambot.streamDeckPlugin) herunterladen und doppelklicken. Die Stream-Deck-App installiert es.
2. In der Stream-Deck-App eine Simulat-Streamer-Taste auf das Deck ziehen, anklicken und unten unter „Simulat-Streamer“ eintragen:
   - Adresse: `http://<IP der VM>:8091` (wie die Weboberfläche), beim Programm auf demselben PC `http://127.0.0.1:8091`
   - Benutzer und Passwort: wie in der Weboberfläche
   - „Speichern und prüfen“ zeigt „Verbunden als …“. Das gilt dann für alle Tasten.

Die Namen der Tasten richten sich nach der Sprache der Stream-Deck-App: Deutsch auf Deutsch, sonst Englisch. Die Texte auf den Tasten und in den Einstellungen ebenso; „Sprache / Language“ unter „Simulat-Streamer“ stellt sie fest auf Deutsch oder Englisch.

## Tasten

| Taste | Was sie macht |
|---|---|
| Action ausführen | führt eine Action aus (Liste kommt vom Server, gruppiert) |
| Multistream starten/stoppen | zeigt LIVE und die Laufzeit, vor dem Start die offenen Punkte der Checkliste; Start mit einem Druck, Stopp mit zwei Drücken innerhalb von 3 Sekunden |
| Multistream-Test | Bild und Ton nur bis zum Server schicken, nochmal drücken beendet den Test |
| Titel, Spiel und Tags | setzt die eingetragenen Werte auf Twitch und – wenn im Server verbunden und als Ziel eingeschaltet – YouTube und Kick (leere Felder bleiben, wie sie sind) |
| Soundboard | spielt einen Eintrag aus dem Tab Soundboard ab (Auswahlliste vom Server) oder einen zufälligen |
| Overlay ein/aus | blendet ein Overlay in „Alle Overlays zusammen“ ein oder aus; die Taste zeigt AN/AUS. Modus: umschalten, nur ein oder nur aus |
| Overlay-Aktion | Werbung zeigen, Abspann starten/stoppen, Soundboard stoppen |
| Roulette drehen | dreht ein bestimmtes Roulette-Rad (Auswahlliste vom Server) |
| Roulette (Drehregler, Stream Deck +) | Regler drehen wählt das Rad, Drücken oder Antippen dreht es; das Display zeigt das gewählte Rad |
| Overlay-Modul | eine Aktion eines Overlays: Subathon (Start/Pause mit Restzeit auf der Taste, Start, Pause, Zeit dazu/abziehen/setzen, Happy Hour an/aus, Platzhalter, ausblenden, Finale testen, Zurücksetzen mit 2 Drücken), Alerts testen, Shoutout an letzten Raider oder an einen Kanal, Werbung, Abspann, Soundboard zufällig/stoppen, Roulette, VIP-Begrüßung testen |
| Subathon (Drehregler) | Drehen = Zeit dazu oder weg (Schritt einstellbar, z. B. 1m), Drücken/Antippen = Start/Pause; das Display zeigt die Restzeit |
| Soundboard (Drehregler) | Drehen = Eintrag wählen, Drücken = abspielen, Antippen = alles stoppen |
| Overlays (Drehregler) | Drehen = Overlay aus „Alle Overlays zusammen“ wählen, Drücken = ein/aus |
| Musik (Drehregler) | Drehen = Lautstärke (5 % je Rastung), Drücken = Play/Pause, Antippen = nächster Titel; das Display zeigt Titel, Spielzeit und Fortschritt. Braucht Jellyfin Stream Music |
| Giveaway | startet das Giveaway und lost aus (Auslosen mit zwei Drücken innerhalb von 3 Sekunden); zeigt Teilnehmer, Restzeit und Gewinner. Stichwort, Dauer und Zahl der Gewinner einstellbar. Braucht das Giveaway-Tool |
| Vorlesen | wechselt zwischen Chat, Ereignissen und Aus (oder nur eins davon ein/aus) und zeigt, was an ist |
| Zuschauer | alle Zuschauer von Twitch, YouTube und Kick zusammen; ein Druck zeigt sie kurz einzeln |
| Nachricht in alle Chats | schickt einen festen Text an alle verbundenen Chats |

## Technik

- `plugin.js` läuft mit dem Node.js der Stream-Deck-App (SDK 2) und spricht mit dem Server über dessen HTTP-API (`/api/actions`, `/api/ops/...`) mit Basic-Auth.
- Einstellungsseiten in `pi/`, Symbole in `imgs/`.
- Sprachen: Im Quelltext stehen die Texte auf Deutsch, die englische Fassung in `sprache.js`. Die Namen der Tasten stehen in `manifest.json` (Englisch) und `de.json` (Deutsch).
- Gebaut wird das Paket von `.github/workflows/streamdeck-plugin.yaml` (Release `streamdeck-plugin`).
