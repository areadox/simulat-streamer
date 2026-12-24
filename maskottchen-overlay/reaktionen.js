/* Was Brummbyte kann. Lesen das Overlay und der Einstellungsdialog im Simulat-Streamer.
   Eigene Texte gehören in die Einstellungen, nicht hierher (diese Datei wird beim Aktualisieren ersetzt).
   pose  = ruhe, winken, jubeln, tanzen, alarm, umarmen, brumm
   augen = normal, froh, zwinkern, herz, stern, muenze, alarm, schlaf
   licht = Farbe von Gesicht, Ohren und Reaktor · teile = herz, stern, muenze · dauer in Sekunden
   ohne  = Text, wenn ein Platzhalter der anderen Texte unbekannt ist
   Copyright (C) 2026 areadox – AGPL-3.0-or-later, siehe LICENSE */
window.MASKOTTCHEN = {
  befehle: { "!winken": "winken", "!tanzen": "tanzen", "!umarmen": "umarmen", "!hug": "umarmen", "!brumm": "brumm" },
  reaktionen: {
    follow:   { pose: "winken",  augen: "froh",     dauer: 6, texte: ["Neuer Freund erkannt: {name}! Willkommen!", "Piep! Hallo {name}!"] },
    sub:      { pose: "jubeln",  augen: "herz",     licht: "#ff5c8f", teile: "herz", dauer: 7, texte: ["{name} hat abonniert! Meine Schaltkreise glühen!", "Bärenstark, {name}! Danke für den Sub!"] },
    resub:    { pose: "jubeln",  augen: "herz",     licht: "#ff5c8f", teile: "herz", dauer: 7, texte: ["{name} bleibt dabei: {anzahl} Monate!"], ohne: "{name} bleibt dabei! Danke!" },
    giftsub:  { pose: "jubeln",  augen: "stern",    licht: "#f9f002", teile: "stern", dauer: 7, texte: ["{name} beschenkt {empfaenger}!"], ohne: "{name} verschenkt einen Sub!" },
    giftbomb: { pose: "tanzen",  augen: "stern",    licht: "#f9f002", teile: "stern", dauer: 10, texte: ["{name} verschenkt {anzahl} Subs! Party!"], ohne: "{name} verschenkt Subs! Party!" },
    cheer:    { pose: "jubeln",  augen: "muenze",   licht: "#f9f002", teile: "muenze", dauer: 6, texte: ["{anzahl} Bits von {name}! Danke!"], ohne: "Bits von {name}! Danke!" },
    spende:   { pose: "jubeln",  augen: "muenze",   licht: "#f9f002", teile: "muenze", dauer: 7, texte: ["Frisches Öl von {name}! Danke!"] },
    raid:     { pose: "alarm",   augen: "alarm",    licht: "#ff2a6d", dauer: 8, texte: ["ALARM! {name} raidet mit {anzahl} Leuten!"], ohne: "ALARM! {name} raidet!" },
    winken:   { pose: "winken",  augen: "zwinkern", dauer: 5, texte: ["Hey {name}!", "Na, {name}?", "Moin {name}!"] },
    tanzen:   { pose: "tanzen",  augen: "froh",     dauer: 8, texte: ["{name} startet tanzen.exe!"] },
    umarmen:  { pose: "umarmen", augen: "herz",     licht: "#ff5c8f", teile: "herz", dauer: 6, texte: ["Bärenumarmung für {name}!"] },
    brumm:    { pose: "brumm",   augen: "froh",     dauer: 4, texte: ["Brumm. Piep.", "Brumm brumm!", "01000010 … also: Brumm."] },
    aufwachen:{ pose: "ruhe",    augen: "alarm",    dauer: 2.6, texte: ["Neustart … Bin wach!"] },
  },
};
