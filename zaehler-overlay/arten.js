/* Alle Zähler, die es gibt – gemeinsam für das Overlay (zaehler.html) und seine Einstellungen.
   id = Name in der Antwort des Servers, name = Beschriftung, info = Erklärung in den Einstellungen,
   bild = Symbol, demo = Beispielwert für die Vorschau.
   Copyright (C) 2026 areadox – AGPL-3.0-or-later, siehe LICENSE */
window.ZAEHLER_ARTEN = [
  { id: 'zuschauer', name: 'Zuschauer', info: 'gerade live, alle Plattformen zusammen', bild: 'auge', demo: 128, an: true },
  { id: 'zuschauerTwitch', name: 'Twitch', info: 'Zuschauer nur auf Twitch', bild: 'auge', farbe: '#a970ff', demo: 91 },
  { id: 'zuschauerYoutube', name: 'YouTube', info: 'Zuschauer nur auf YouTube', bild: 'auge', farbe: '#ff4e45', demo: 25 },
  { id: 'zuschauerKick', name: 'Kick', info: 'Zuschauer nur auf Kick', bild: 'auge', farbe: '#53fc18', demo: 12 },
  { id: 'spitze', name: 'Höchststand', info: 'meiste Zuschauer in diesem Stream', bild: 'spitze', demo: 163 },
  { id: 'follower', name: 'Follower', info: 'alle Twitch-Follower', bild: 'herz', demo: 2480, an: true },
  { id: 'neueFollower', name: 'Neue Follower', info: 'seit Streamstart', bild: 'herz', demo: 7, an: true },
  { id: 'aboYoutube', name: 'YouTube-Abos', info: 'alle Abonnenten auf YouTube (YouTube rundet große Zahlen)', bild: 'herz', farbe: '#ff4e45', demo: 640 },
  { id: 'subs', name: 'Subs gesamt', info: 'alle aktiven Subs, Twitch und Kick zusammen', bild: 'stern', demo: 86, an: true },
  { id: 'subsTwitch', name: 'Twitch-Subs', info: 'alle aktiven Subs auf Twitch', bild: 'stern', farbe: '#a970ff', demo: 74 },
  { id: 'subsKick', name: 'Kick-Subs', info: 'alle aktiven Subs auf Kick', bild: 'stern', farbe: '#53fc18', demo: 12 },
  { id: 'subPunkte', name: 'Sub-Punkte', info: 'Sub-Punkte auf Twitch', bild: 'stern', farbe: '#a970ff', demo: 92 },
  { id: 'neueSubs', name: 'Neue Subs', info: 'seit Streamstart, mit geschenkten', bild: 'stern', demo: 5, an: true },
  { id: 'resubs', name: 'Resubs', info: 'seit Streamstart', bild: 'stern', demo: 3 },
  { id: 'geschenkt', name: 'Geschenkte Subs', info: 'seit Streamstart', bild: 'geschenk', demo: 4 },
  { id: 'bits', name: 'Bits', info: 'seit Streamstart', bild: 'bits', demo: 1250, an: true },
  { id: 'spenden', name: 'Spenden', info: 'Summe seit Streamstart', bild: 'geld', demo: 42.5 },
  { id: 'raids', name: 'Raids', info: 'seit Streamstart', bild: 'raid', demo: 2 },
  { id: 'nachrichten', name: 'Nachrichten', info: 'im Twitch-Chat seit Streamstart', bild: 'chat', demo: 934 },
  { id: 'chatter', name: 'Chatter', info: 'verschiedene Leute im Twitch-Chat seit Streamstart', bild: 'chat', demo: 48 },
  { id: 'laufzeit', name: 'Live seit', info: 'Laufzeit des Streams', bild: 'uhr', demo: 7384 },
];
