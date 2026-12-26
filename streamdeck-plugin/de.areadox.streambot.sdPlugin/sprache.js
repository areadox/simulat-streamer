// Deutsch und Englisch für plugin.js und die Einstellungsseiten in pi/.
// Im Quelltext steht Deutsch, hier die englische Fassung. Die Namen der Tasten in der
// Stream-Deck-App stehen in manifest.json (Englisch) und de.json (Deutsch).
'use strict';

const EN = {
  // Tasten und Drehregler
  'nochmal\ndrücken': 'press\nagain',
  'kein Server': 'no server',
  'Test läuft': 'Test running',
  'Test\nbeenden': 'End\ntest',
  'Titel': 'Title',
  'Modul': 'Module',
  'fehlt': 'missing',
  'AN': 'ON',
  'AUS': 'OFF',
  'kein Rad': 'no wheel',
  'dreht: ': 'spinning: ',
  'kein Eintrag': 'no entry',
  '■ gestoppt': '■ stopped',
  'keine Overlays': 'no overlays',
  'kein Timer': 'no timer',
  // Meldungen
  'Server-Adresse fehlt (Taste anklicken → Einstellungen)': 'Server address is missing (click the key → settings)',
  'Benutzer oder Passwort falsch': 'Wrong user or password',
  'Keine Action gewählt': 'No action selected',
  'Multistream läuft schon richtig': 'The multistream is already live',
  'Kein Soundboard-Eintrag gewählt': 'No soundboard entry selected',
  'Keine Overlay-Aktion gewählt': 'No overlay action selected',
  'Kein Modul oder keine Aktion gewählt': 'No module or no action selected',
  'Kein Overlay gewählt': 'No overlay selected',
  'Verbunden': 'Connected',
  ' als ': ' as ',
  // Einstellungsseiten
  'Simulat-Streamer (für alle Tasten)': 'Simulat-Streamer (for all keys)',
  'Adresse': 'Address',
  'Benutzer': 'User',
  'Passwort': 'Password',
  'wie in der Weboberfläche': 'as in the web interface',
  'gespeichert (leer lassen = behalten)': 'saved (leave empty = keep)',
  'Speichern und prüfen': 'Save and check',
  'Prüfe …': 'Checking …',
  'Automatisch': 'Automatic',
  'Von Areadox': 'By Areadox',
  'Fehler melden': 'Report a bug',
  'Quellcode': 'Source code',
  '– nichts gefunden –': '– nothing found –',
  '– lädt –': '– loading –',
  'Liste neu laden': 'Reload list',
  'Beschriftung': 'Label',
  'Aktion': 'Action',
  'Wert': 'Value',
  'Druck': 'Press',
  'Rad': 'Wheel',
  'Eintrag': 'Entry',
  'Spiel': 'Game',
  'Schritt': 'Step',
  ' (aus)': ' (off)',
  '– Action wählen –': '– select action –',
  '– Modul wählen –': '– select module –',
  '– Overlay wählen –': '– select overlay –',
  '– Aktion wählen –': '– select action –',
  '– Rad wählen –': '– select wheel –',
  '– Eintrag wählen –': '– select entry –',
  '🎲 Zufälliger Eintrag': '🎲 Random entry',
  'Zufall': 'Random',
  'leer = Name der Action': 'empty = name of the action',
  'leer = Name der Aktion': 'empty = name of the action',
  'leer = Name des Overlays': 'empty = name of the overlay',
  'leer = Name des Rads': 'empty = name of the wheel',
  'leer = Name des Eintrags': 'empty = name of the entry',
  'leer = so lassen': 'empty = leave as is',
  'mit Komma, leer = so lassen': 'separated by commas, empty = leave as is',
  'leer = Spiel': 'empty = game',
  'ein/aus umschalten': 'toggle on/off',
  'nur einschalten': 'only switch on',
  'nur ausschalten': 'only switch off',
  'Aktuelle Werte übernehmen': 'Use current values',
  'Drehen wählt den Eintrag, Drücken löst ihn aus. Beim Soundboard stoppt Antippen des Displays alles. Die Liste kommt vom Server.':
    'Turning selects the entry, pressing triggers it. On the soundboard, tapping the display stops everything. The list comes from the server.',
  'Zeigt, ob der Multistream läuft. Starten mit einem Druck, Stoppen mit zwei Drücken innerhalb von 3 Sekunden. Der Test schickt Bild und Ton nur bis zum Server.':
    'Shows whether the multistream is running. Start with one press, stop with two presses within 3 seconds. The test sends video and audio only as far as the server.',
  'Subathon-Tasten mit Start/Pause zeigen die Restzeit. „Zurücksetzen“ braucht zwei Drücke innerhalb von 3 Sekunden. Das Overlay muss in OBS laufen.':
    'Subathon keys with start/pause show the remaining time. "Reset" needs two presses within 3 seconds. The overlay must be running in OBS.',
  'Gilt für die Browserquelle „Alle Overlays zusammen“. Die Taste zeigt, ob das Overlay gerade an ist.':
    'Applies to the browser source "All overlays together". The key shows whether the overlay is currently on.',
  'Für alles Weitere (z. B. Subathon oder Roulette) die Taste „Action ausführen“ nehmen.':
    'For anything else (e.g. subathon or roulette), use the "Run action" key.',
  'Dreht das Rad wie der Chat-Befehl. Die Räder richtest du im Tab Overlays beim Roulette ein.':
    'Spins the wheel like the chat command. You set up the wheels in the Overlays tab under Roulette.',
  'Regler drehen wählt das Rad, Drücken oder Antippen des Displays dreht es. Die Liste der Räder kommt vom Server (Tab Overlays → Roulette) und wird alle 15 Sekunden neu geladen.':
    'Turning the dial selects the wheel, pressing it or tapping the display spins it. The list of wheels comes from the server (Overlays tab → Roulette) and is reloaded every 15 seconds.',
  'Spielt den Eintrag wie im Tab Soundboard ab. Die Overlay-Aktion „Soundboard stoppen“ hält ihn an.':
    'Plays the entry as in the Soundboard tab. The overlay action "Stop soundboard" stops it.',
  'Ein Druck setzt die Werte auf Twitch und – wenn im Server verbunden – auf YouTube und Kick. Praktisch: eine Taste pro Spiel.':
    'One press sets the values on Twitch and – if connected in the server – on YouTube and Kick. Handy: one key per game.',
  'Pro Rastung so viel Zeit dazu (rechts) oder weg (links), z. B. 30s, 1m, 5m. Drücken oder Antippen startet bzw. pausiert den Timer. Das Display zeigt die Restzeit. Das Subathon-Overlay muss in OBS laufen.':
    'Adds (right) or removes (left) this much time per notch, e.g. 30s, 1m, 5m. Pressing or tapping starts or pauses the timer. The display shows the remaining time. The subathon overlay must be running in OBS.',
  // Feste Namen vom Server (Module, Overlays, Overlay-Aktionen)
  'Subathon-Timer': 'Subathon timer',
  'Subathon-Feuerwerk': 'Subathon fireworks',
  'Subathon-Legende': 'Subathon legend',
  'Werbung': 'Ads',
  'Abspann': 'Credits',
  'VIP-Begrüßung': 'VIP welcome',
  'Zähler': 'Counters',
  'Start / Weiter': 'Start / resume',
  'Start / Pause': 'Start / pause',
  'Zeit dazu': 'Add time',
  'Zeit abziehen': 'Subtract time',
  'Zeit setzen': 'Set time',
  'Happy Hour an': 'Happy hour on',
  'Happy Hour aus': 'Happy hour off',
  'Platzhalter statt Zeit': 'Placeholder instead of time',
  'Zeit wieder zeigen': 'Show the time again',
  'Ganz ausblenden': 'Hide completely',
  'Wieder einblenden': 'Show again',
  'Finale testen': 'Test finale',
  'Zurücksetzen (2× drücken)': 'Reset (press twice)',
  'Test: Follow': 'Test: follow',
  'Test: Sub': 'Test: sub',
  'Test: Resub': 'Test: resub',
  'Test: Gift-Sub': 'Test: gift sub',
  'Test: Gift-Bombe': 'Test: gift bomb',
  'Test: Bits': 'Test: bits',
  'Test: Raid': 'Test: raid',
  'Test: Spende': 'Test: donation',
  'Shoutout an letzten Raider': 'Shoutout to the latest raider',
  'Shoutout an Kanal': 'Shoutout to channel',
  'Werbung zeigen (nächste)': 'Show ad (next)',
  'Nächste Werbung zeigen': 'Show next ad',
  'Abspann starten': 'Start credits',
  'Abspann stoppen': 'Stop credits',
  'Soundboard stoppen': 'Stop soundboard',
  'Zufälliger Eintrag': 'Random entry',
  'Alles stoppen': 'Stop everything',
  'Rad drehen': 'Spin wheel',
  'Test-Begrüßung': 'Test welcome',
  'Dauer, z. B. 5m oder 1h30m': 'Duration, e.g. 5m or 1h30m',
  'Dauer, z. B. 5m': 'Duration, e.g. 5m',
  'Dauer, z. B. 2h': 'Duration, e.g. 2h',
  'Faktor und Dauer, z. B. 2 30m': 'Factor and duration, e.g. 2 30m',
  'Kanalname': 'Channel name',
  'Rad (Name), leer = erstes': 'Wheel (name), empty = first',
};

/** info = Startparameter der Stream-Deck-App (JSON-Text), wahl = Einstellung „Sprache / Language“ */
function istEnglisch(info, wahl) {
  if (wahl === 'de' || wahl === 'en') return wahl === 'en';
  try {
    const s = JSON.parse(info).application.language;
    return !!s && !/^de/i.test(s);
  } catch {
    return false;
  }
}

if (typeof module !== 'undefined') module.exports = { EN, istEnglisch };
