// Standardwerte und Beispieldaten des Alert-Overlays – an einer Stelle für
// follow-alert.html (Overlay) und alerts-einstellungen.html (Einstellseite).
// alerts.json enthält nur deine Änderungen darüber; fehlende Werte kommen von hier.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later
//   text: Platzhalter {anzahl}, {empfaenger}, {name}, {nachricht} · textOhne: wenn ein Platzhalter-Wert fehlt
//   sound: 'aus', 'synth:follow|sub|cheer|big' oder ein Dateiname aus dem Sound-Ordner
//   chat: Dankesnachricht der Action „Alerts Chat“ (leer = keine)
window.ALERT_STANDARD = {
  lautstaerke: 0.8,
  soundordner: 'sounds/',
  abstand: 130,
  alerts: {
    follow:   { aktiv: true, titel: 'NEW FOLLOWER DETECTED', system: 'NEURAL_LINK', status: 'IDENTITY DECRYPTED', kanjiLinks: '接続', kanjiRechts: '新規', kopf: 'gelb', kopftext: 'schwarz', rahmen: 'pink', dauer: 7, sound: 'synth:follow', text: 'JOINED THE AREADOX NETWORK', chat: 'Willkommen im Netzwerk, @{name}! Danke fürs Folgen 💜' },
    sub:      { aktiv: true, titel: 'NEW SUBSCRIBER', system: 'CHROME_INSTALL', status: 'IDENTITY DECRYPTED', kanjiLinks: '契約', kanjiRechts: '強化', kopf: 'cyan', kopftext: 'schwarz', rahmen: 'cyan', dauer: 8, sound: 'synth:sub', text: 'HAS INSTALLED PREMIUM CHROME', stufe: true, chat: '@{name} hat Premium-Chrome installiert – danke für den Sub! 🔧' },
    resub:    { aktiv: true, titel: 'RESUB DETECTED', system: 'CHROME_UPGRADE', status: 'IDENTITY DECRYPTED', kanjiLinks: '継続', kanjiRechts: '強化', kopf: 'cyan', kopftext: 'schwarz', rahmen: 'cyan', dauer: 8, sound: 'synth:sub', text: '{anzahl} MONATE IM NETZWERK', textOhne: 'IST WIEDER IM NETZWERK', stufe: true, chat: '@{name} ist seit {anzahl} Monaten im Netzwerk – danke für den Resub! 🔧' },
    giftsub:  { aktiv: true, titel: 'SUB GIFTED', system: 'PACKAGE_DROP', status: 'IDENTITY DECRYPTED', kanjiLinks: '贈物', kanjiRechts: '配達', kopf: 'lila', kopftext: 'weiss', rahmen: 'lila', dauer: 7.5, sound: 'synth:sub', text: 'SCHENKT {empfaenger} EIN SUB', textOhne: 'HAT EIN SUB VERSCHENKT', stufe: true, chat: '@{name} schenkt @{empfaenger} ein Sub – vielen Dank! 🎁' },
    giftbomb: { aktiv: true, titel: 'GIFT BOMB INCOMING', system: 'MASS_DEPLOY', status: 'IDENTITY DECRYPTED', kanjiLinks: '爆弾', kanjiRechts: '贈物', kopf: 'pink', kopftext: 'schwarz', rahmen: 'lila', dauer: 10, sound: 'synth:big', text: 'WIRFT {anzahl} SUBS INS NETZWERK', gross: true, stufe: true, chat: '@{name} wirft {anzahl} Subs ins Netzwerk – vielen Dank! 💣' },
    cheer:    { aktiv: true, titel: 'BITS RECEIVED', system: 'EDDIES_TRANSFER', status: 'IDENTITY DECRYPTED', kanjiLinks: '送金', kanjiRechts: '電子', kopf: 'gelb', kopftext: 'schwarz', rahmen: 'gelb', dauer: 7.5, sound: 'synth:cheer', text: 'SENDET {anzahl} BITS', chat: 'Danke für {anzahl} Bits, @{name}! ⚡' },
    raid:     { aktiv: true, titel: 'RAID INCOMING', system: 'PERIMETER_BREACH', status: 'IDENTITY DECRYPTED', kanjiLinks: '襲撃', kanjiRechts: '警報', kopf: 'pink', kopftext: 'schwarz', rahmen: 'pink', dauer: 10, sound: 'synth:big', text: 'STÜRMT REIN MIT {anzahl} RUNNERN', gross: true, chat: 'Raid-Alarm! @{name} stürmt mit {anzahl} Runnern rein – willkommen alle! Schaut auch mal bei @{name} vorbei 💜' },
    spende:   { aktiv: true, titel: 'DONATION RECEIVED', system: 'CREDCHIP_TRANSFER', status: 'IDENTITY DECRYPTED', kanjiLinks: '寄付', kanjiRechts: '感謝', kopf: 'gelb', kopftext: 'schwarz', rahmen: 'cyan', dauer: 9, sound: 'synth:cheer', text: 'SPENDET {anzahl}', nachricht: true, chat: 'Vielen Dank für {anzahl}, @{name}! 💛' },
  }
};

// Beispieldaten für Vorschau und Test
window.ALERT_DEMO = {
  follow:   { user: 'NightCityRunner' },
  sub:      { user: 'Chromefox', tier: '1' },
  resub:    { user: 'V_the_Merc', amount: 14, tier: 'prime' },
  giftsub:  { user: 'Glitch_Queen_2077', recipient: 'NightCityRunner', tier: '1' },
  giftbomb: { user: 'Arasaka_Exec', amount: 10, tier: '1' },
  cheer:    { user: 'WortgewandtPro', amount: 500 },
  raid:     { user: 'NetwatchAgent', amount: 42 },
  spende:   { user: 'Corpo_Sponsor', amount: '10,00 €', nachricht: 'Weiter so, Choom!' },
};
