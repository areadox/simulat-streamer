/* Alle Zähler, die es gibt – gemeinsam für das Overlay (zaehler.html) und seine Einstellungen.
   id = Name in der Antwort des Servers, name = Beschriftung, info = Erklärung in den Einstellungen,
   en/infoEn = dasselbe auf Englisch,
   bild = Symbol, demo = Beispielwert für die Vorschau.
   Copyright (C) 2026 areadox – AGPL-3.0-or-later, siehe LICENSE */
window.ZAEHLER_ARTEN = [
  { id: 'zuschauer', name: 'Zuschauer', info: 'gerade live, alle Plattformen zusammen', en: 'Viewers', infoEn: 'live right now, all platforms together', bild: 'auge', demo: 128, an: true },
  { id: 'zuschauerTwitch', name: 'Twitch', info: 'Zuschauer nur auf Twitch', en: 'Twitch', infoEn: 'viewers on Twitch only', bild: 'auge', farbe: '#a970ff', demo: 91 },
  { id: 'zuschauerYoutube', name: 'YouTube', info: 'Zuschauer nur auf YouTube', en: 'YouTube', infoEn: 'viewers on YouTube only', bild: 'auge', farbe: '#ff4e45', demo: 25 },
  { id: 'zuschauerKick', name: 'Kick', info: 'Zuschauer nur auf Kick', en: 'Kick', infoEn: 'viewers on Kick only', bild: 'auge', farbe: '#53fc18', demo: 12 },
  { id: 'spitze', name: 'Höchststand', info: 'meiste Zuschauer in diesem Stream', en: 'Peak', infoEn: 'most viewers in this stream', bild: 'spitze', demo: 163 },
  { id: 'follower', name: 'Follower', info: 'alle Twitch-Follower', en: 'Followers', infoEn: 'all Twitch followers', bild: 'herz', demo: 2480, an: true },
  { id: 'neueFollower', name: 'Neue Follower', info: 'seit Streamstart', en: 'New followers', infoEn: 'since the start of the stream', bild: 'herz', demo: 7, an: true },
  { id: 'aboYoutube', name: 'YouTube-Abos', info: 'alle Abonnenten auf YouTube (YouTube rundet große Zahlen)', en: 'YouTube subscribers', infoEn: 'all subscribers on YouTube (YouTube rounds large numbers)', bild: 'herz', farbe: '#ff4e45', demo: 640 },
  { id: 'subs', name: 'Subs gesamt', info: 'alle aktiven Subs, Twitch und Kick zusammen', en: 'Total subs', infoEn: 'all active subs, Twitch and Kick together', bild: 'stern', demo: 86, an: true },
  { id: 'subsTwitch', name: 'Twitch-Subs', info: 'alle aktiven Subs auf Twitch', en: 'Twitch subs', infoEn: 'all active subs on Twitch', bild: 'stern', farbe: '#a970ff', demo: 74 },
  { id: 'subsKick', name: 'Kick-Subs', info: 'alle aktiven Subs auf Kick', en: 'Kick subs', infoEn: 'all active subs on Kick', bild: 'stern', farbe: '#53fc18', demo: 12 },
  { id: 'subPunkte', name: 'Sub-Punkte', info: 'Sub-Punkte auf Twitch', en: 'Sub points', infoEn: 'sub points on Twitch', bild: 'stern', farbe: '#a970ff', demo: 92 },
  { id: 'neueSubs', name: 'Neue Subs', info: 'seit Streamstart, mit geschenkten', en: 'New subs', infoEn: 'since the start of the stream, including gifted ones', bild: 'stern', demo: 5, an: true },
  { id: 'resubs', name: 'Resubs', info: 'seit Streamstart', en: 'Resubs', infoEn: 'since the start of the stream', bild: 'stern', demo: 3 },
  { id: 'geschenkt', name: 'Geschenkte Subs', info: 'seit Streamstart', en: 'Gifted subs', infoEn: 'since the start of the stream', bild: 'geschenk', demo: 4 },
  { id: 'bits', name: 'Bits', info: 'seit Streamstart', en: 'Bits', infoEn: 'since the start of the stream', bild: 'bits', demo: 1250, an: true },
  { id: 'spenden', name: 'Spenden', info: 'Summe seit Streamstart', en: 'Donations', infoEn: 'total since the start of the stream', bild: 'geld', demo: 42.5 },
  { id: 'raids', name: 'Raids', info: 'seit Streamstart', en: 'Raids', infoEn: 'since the start of the stream', bild: 'raid', demo: 2 },
  { id: 'nachrichten', name: 'Nachrichten', info: 'im Twitch-Chat seit Streamstart', en: 'Messages', infoEn: 'in the Twitch chat since the start of the stream', bild: 'chat', demo: 934 },
  { id: 'chatter', name: 'Chatter', info: 'verschiedene Leute im Twitch-Chat seit Streamstart', en: 'Chatters', infoEn: 'different people in the Twitch chat since the start of the stream', bild: 'chat', demo: 48 },
  { id: 'laufzeit', name: 'Live seit', info: 'Laufzeit des Streams', en: 'Live for', infoEn: 'running time of the stream', bild: 'uhr', demo: 7384 },
];
