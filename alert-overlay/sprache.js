/* Englische Fassung der Seiten in diesem Ordner. Die Seiten selbst sind deutsch, hier steht das Englische dazu
   (deutsch: englisch, `{}` = eingesetzter Wert); übersetzt wird im Browser, auch per file://.
   Einstellseiten und Docks: Wahl unter „Sprache / Language“, sonst Browsersprache.
   Overlays im Stream (data-stream) bleiben deutsch, außer die Adresse enthält sprache=en.
   Copyright (C) 2026 areadox – AGPL-3.0-or-later, siehe LICENSE */
(function () {
  'use strict';
  const EN = {
    "Alerts einstellen": "Set up alerts",
    "Eigener Alert mit Chatbefehl, Kanalpunkten oder erster Nachricht als Auslöser": "Your own alert triggered by a chat command, channel points or a first message",
    "Vorschau": "Preview",
    "VORSCHAU": "PREVIEW",
    "Braucht die Verbindung zum Server": "Needs the connection to the server",
    "Aus = ganze 1920×1080-Fläche": "Off = whole 1920×1080 area",
    "ALERTS // EINSTELLUNGEN": "ALERTS // SETTINGS",
    "Nicht verbunden": "Not connected",
    "Mit dem Server verbinden": "Connect to the server",
    "Neu verbinden": "Reconnect",
    "● ungespeicherte Änderungen": "● unsaved changes",
    "Speichern": "Save",
    "ALERT-ARTEN": "ALERT TYPES",
    "+ Eigener Alert": "+ Your own alert",
    "ALLGEMEIN": "GENERAL",
    "– so sieht es in OBS aus": "– this is how it looks in OBS",
    "Testname": "Test name",
    "Anzahl": "Number",
    "Empfänger": "Recipient",
    "Sub-Stufe": "Sub tier",
    "▶ Abspielen": "▶ Play",
    "📺 In OBS testen": "📺 Test in OBS",
    "mit Ton": "with sound",
    "bei Änderungen automatisch": "automatically on changes",
    "nur den Alert zeigen": "show only the alert",
    "Spende": "Donation",
    "Eigener Alert": "Your own alert",
    "Chatbefehl": "Chat command",
    "Kanalpunkte-Belohnung": "Channel point reward",
    "Befehl, z. B. !hallo": "Command, e.g. !hello",
    "Titel der Belohnung, genau wie bei Twitch": "Title of the reward, exactly as on Twitch",
    "Erste Nachricht von jedem Zuschauer im Stream": "First message of every viewer in the stream",
    "Lautstärke": "Volume",
    "Lautstärke Sounddateien": "Volume of sound files",
    "Abstand von oben (px)": "Distance from the top (px)",
    "Standard 130 · Position und Größe des ganzen Overlays stellst du im {} unter Overlays → Alle Overlays zusammen ein": "Default 130 · You set the position and size of the whole overlay in the {} under Overlays → All overlays together",
    "Sound-Ordner": "Sound folder",
    "relativ zur follow-alert.html, z. B. sounds/ · muss zu SOUNDORDNER in der Action passen": "relative to follow-alert.html, e.g. sounds/ · must match SOUNDORDNER in the action",
    "Synth: Groß (Alarm)": "Synth: big (alarm)",
    "Kein Sound": "No sound",
    "kein Sound": "no sound",
    "Aktiv (wird angezeigt)": "Active (is shown)",
    "Kopfbalken": "Header bar",
    "Gelbe Zeile": "Yellow line",
    "Platzhalter: {anzahl} (Monate, Bits, Subs, Zuschauer, Spendenbetrag) · {empfaenger} · {name} · {nachricht} (Spende)": "Placeholders: {anzahl} (months, bits, subs, viewers, donation amount) · {empfaenger} (recipient) · {name} · {nachricht} (donation message)",
    "Gelbe Zeile, wenn ein Platzhalter-Wert fehlt": "Yellow line if the value of a placeholder is missing",
    "leer = „?“ statt des fehlenden Werts": "empty = “?” instead of the missing value",
    "Chatnachricht": "Chat message",
    "schreibt der Bot über die Action „Alerts Chat“ · leer = keine Nachricht · Platzhalter: {name} {anzahl} {empfaenger} {stufe}": "written by the bot through the action “Alerts Chat” · empty = no message · placeholders: {name} {anzahl} (number) {empfaenger} (recipient) {stufe} (tier)",
    "z. B. IDENTITY DECRYPTED – leer = keine": "e.g. IDENTITY DECRYPTED – empty = none",
    "Zeichen links": "Characters on the left",
    "leer = keine": "empty = none",
    "Zeichen rechts": "Characters on the right",
    "Farbe Kopfbalken": "Colour of the header bar",
    "Schrift im Kopfbalken": "Text in the header bar",
    "Schwarz": "Black",
    "Weiß": "White",
    "Farbe Rahmen & Leuchten": "Colour of frame & glow",
    "Anzeigedauer (Sekunden)": "Display time (seconds)",
    "Eigene Lautstärke": "Own volume",
    "nur für Sounddateien · leer = allgemein": "only for sound files · empty = general setting",
    "Bild verschieben waagerecht (px)": "Move picture horizontally (px)",
    "Bild verschieben senkrecht (px)": "Move picture vertically (px)",
    "Bildgröße (px)": "Picture size (px)",
    "für das eigene Bild · leer = 140": "for your own picture · empty = 140",
    "Rahmen-Überstand (px)": "Frame overhang (px)",
    "für den eigenen Rahmen · leer = -20 · negativ = größer als die Karte": "for your own frame · empty = -20 · negative = larger than the card",
    "Eingebauten Kopfbalken und Rahmen zeigen": "Show the built-in header bar and frame",
    "Großer Auftritt (Wackeln, schnelles Leuchten)": "Big entrance (shaking, fast glow)",
    "Nachricht des Spenders anzeigen": "Show the donor’s message",
    "Hallo zusammen!": "Hello everyone!",
    "Name in der Liste": "Name in the list",
    "Auslöser": "Trigger",
    "Profilbild des Zuschauers als Bild zeigen": "Show the viewer’s profile picture",
    "Abklingzeit (Sekunden)": "Cooldown (seconds)",
    "so lange nach dem letzten Mal nicht erneut · 0 = immer": "not again for this long after the last time · 0 = always",
    "Gelbe Zeile und Chatnachricht kennen": "The yellow line and chat message know",
    "und": "and",
    "(Text nach dem Befehl, Eingabe bei Kanalpunkten, erste Chatnachricht). Abgespielt wird er von der Action „Alerts Eigene“.": "(text after the command, input for channel points, first chat message). It is played by the action “Alerts Eigene”.",
    "Den eigenen Alert „{}“ löschen?": "Delete your own alert “{}”?",
    "Server nicht erreichbar ({})": "Server cannot be reached ({})",
    "WebSocket-Passwort fehlt oder ist falsch – Seite mit ?passwort=… öffnen": "WebSocket password missing or wrong – open the page with ?passwort=…",
    "Action „{}“ nicht gefunden": "Action “{}” not found",
    "Fehler in der Action": "Error in the action",
    "Keine Verbindung zum Server": "No connection to the server",
    "Keine Antwort von der Action „{}“ – ist sie angelegt und kompiliert?": "No answer from the action “{}” – has it been created and compiled?",
    "Datei zu groß (max. 15 MB)": "File too large (max. 15 MB)",
    "Speichern über den Server": "Saving through the server",
    "alerts.json geladen": "alerts.json loaded",
    "alerts.json ist fehlerhaft: {}": "alerts.json is faulty: {}",
    "Noch keine alerts.json – wird beim Speichern angelegt": "No alerts.json yet – it is created when saving",
    "Verbindung zum Server verloren": "Connection to the server lost",
    "Gespeichert ✔ – OBS übernimmt es beim nächsten Alert": "Saved ✔ – OBS applies it with the next alert",
    "Speichern fehlgeschlagen: {}": "Saving failed: {}",
    "{} · aus": "{} · off",
    "· aus": "· off",
    "Eingebaut": "Built in",
    "{} (nicht gefunden)": "{} (not found)",
    "Gelb": "Yellow",
    "Lila": "Purple",
    "Eigene …": "Custom …",
    "Datei wählen": "Choose file",
    "EVE-Bilder suchen": "Search EVE images",
    "Die EVE-Suche geht nur, wenn du diese Seite aus der Weboberfläche öffnest": "The EVE search only works if you open this page from the web interface",
    "Entfernen": "Remove",
    "BILD & RAHMEN": "PICTURE & FRAME",
    "– eigene Dateien für {}, werden sofort gespeichert": "– your own files for {}, saved immediately",
    "Zum Hochladen von Bild, Rahmen und Sounds oben mit dem Server verbinden.": "To upload a picture, frame and sounds, connect to the server at the top.",
    "Diesen eigenen Alert löschen": "Delete this alert of your own",
    "Diese Alert-Art auf Standard zurücksetzen": "Reset this alert type to the default",
    "{} BEARBEITEN": "EDIT {}",
    "Aussehen": "Look",
    "Cyberpunk-Karte": "Cyberpunk card",
    "Eigenes Design (Baukasten)": "Own design (construction kit)",
    "– Hörprobe und neue Datei in den Sound-Ordner laden": "– listen and upload a new file to the sound folder",
    "AKTUELL": "CURRENT",
    "NEUER SOUND": "NEW SOUND",
    "MP3, WAV oder OGG hierher ziehen · landet im Sound-Ordner und wird für {} gewählt": "Drag an MP3, WAV or OGG here · it goes to the sound folder and is selected for {}",
    "Alle Einstellungen von „{}“ auf Standard zurücksetzen?": "Reset all settings of “{}” to the default?",
    "🖼 Bild": "🖼 Picture",
    "👤 Profilbild": "👤 Profile picture",
    "⬛ Form": "⬛ Shape",
    "– Ebenen anklicken, ziehen, an der Ecke Größe ändern": "– click layers, drag them, resize at the corner",
    "Erscheinen": "Appear",
    "Verschwinden": "Disappear",
    "Neu:": "New:",
    "+ Bild / GIF": "+ Picture / GIF",
    "+ Profilbild": "+ Profile picture",
    "+ Form": "+ Shape",
    "EBENEN": "LAYERS",
    "– oben = vorne": "– top = front",
    "Platzhalter in Texten: {name} {anzahl} {empfaenger} {nachricht} {stufe}. Das Profilbild gibt es bei eigenen Alerts und der VIP-Begrüßung; sonst zeigt die Ebene ihr Ersatzbild (falls hochgeladen). Pfeiltasten verschieben die gewählte Ebene um 1 px, mit Umschalt um 10 px, Entf löscht sie.": "Placeholders in texts: {name} {anzahl} (number) {empfaenger} (recipient) {nachricht} (message) {stufe} (tier). The profile picture exists for your own alerts and the VIP greeting; otherwise the layer shows its replacement picture (if uploaded). Arrow keys move the selected layer by 1 px, with Shift by 10 px, Del deletes it.",
    "nach vorne": "to the front",
    "nach hinten": "to the back",
    "Noch keine Ebene – oben eine hinzufügen.": "No layer yet – add one at the top.",
    "Breite": "Width",
    "Höhe": "Height",
    "Drehung °": "Rotation °",
    "Deckkraft %": "Opacity %",
    "Schrift": "Font",
    "Schriftgröße": "Font size",
    "Farbe": "Colour",
    "Ausrichtung": "Alignment",
    "Fett": "Bold",
    "Kursiv": "Italic",
    "Kontur px": "Outline px",
    "Konturfarbe": "Outline colour",
    "Leuchten px": "Glow px",
    "Leuchtfarbe": "Glow colour",
    "Datei": "File",
    "oder Adresse (https://…)": "or address (https://…)",
    "Fläche ganz füllen (beschneiden)": "Fill the whole area (crop)",
    "Rund": "Round",
    "Ecken px": "Corners px",
    "Fläche ganz füllen": "Fill the whole area",
    "Ersatzbild, wenn es kein Profilbild gibt": "Replacement picture if there is no profile picture",
    "Form": "Shape",
    "Verlauf bis (leer = keiner)": "Gradient to (empty = none)",
    "Rand px": "Border px",
    "Randfarbe": "Border colour",
    "Effekt (dauerhaft)": "Effect (permanent)",
    "an": "on",
    "Mitte": "Centre",
    "Links": "Left",
    "Rechts": "Right",
    "Rechteck": "Rectangle",
    "Kreis / Oval": "Circle / oval",
    "Zuerst mit dem Server verbinden": "Connect to the server first",
    "Eine Ebene anklicken, um sie zu bearbeiten.": "Click a layer to edit it.",
    "Kopieren": "Copy",
    "Ebene löschen": "Delete layer",
    "Bitte PNG, GIF, WebP oder JPG": "Please use PNG, GIF, WebP or JPG",
    "Bild wird hochgeladen …": "Uploading the picture …",
    "Bild gespeichert ✔ – jetzt noch „Speichern“": "Picture saved ✔ – now click “Save”",
    "Hochladen fehlgeschlagen: {}": "Upload failed: {}",
    "Diese Ebene löschen?": "Delete this layer?",
    "Bild": "Picture",
    "BILD": "PICTURE",
    "RAHMEN": "FRAME",
    "Rahmen": "Frame",
    "links neben dem Namen · PNG, GIF oder WebP": "to the left of the name · PNG, GIF or WebP",
    "transparentes PNG über der ganzen Karte · ca. 1000×330": "transparent PNG over the whole card · approx. 1000×330",
    "Bitte ein Bild (PNG, GIF, WebP, JPG)": "Please choose a picture (PNG, GIF, WebP, JPG)",
    "wird hochgeladen …": "uploading …",
    "Gespeichert ✔ – OBS zeigt es beim nächsten Alert": "Saved ✔ – OBS shows it with the next alert",
    "Entfernt": "Removed",
    "{} – mit „▶ Abspielen“ und „mit Ton“ anhören": "{} – listen with “▶ Play” and “with sound”",
    "Nur MP3, WAV oder OGG": "Only MP3, WAV or OGG",
    "{} gespeichert ✔ – jetzt noch „Speichern“": "{} saved ✔ – now click “Save”",
    "Sound konnte nicht gespeichert werden: {}": "The sound could not be saved: {}",
    "Test-Alert „{}“ wird jetzt in OBS gezeigt": "The test alert “{}” is now shown in OBS",
    "Test fehlgeschlagen: {}": "Test failed: {}",
    "Noch keine Verbindung zum Speichern.": "No connection for saving yet.",
    "Im Simulat-Streamer unter": "In the Simulat-Streamer, under",
    "das Overlay installieren (legt die Action": ", install the overlay (it creates the action",
    "an) und die Einstellseite von dort öffnen.": ") and open the settings page from there.",
    "Ohne Verbindung kannst du trotzdem alles einstellen: „Speichern“ lädt dann die": "You can still set everything up without a connection: “Save” then downloads the",
    "herunter.": "file.",
    "Schreibmaschine": "Typewriter",
    "Einblenden": "Fade in",
    "Von oben": "From the top",
    "Von unten": "From the bottom",
    "Von links": "From the left",
    "Von rechts": "From the right",
    "Heranzoomen": "Zoom in",
    "Aufploppen": "Pop up",
    "Hereindrehen": "Spin in",
    "Kein Effekt": "No effect",
    "Pulsieren": "Pulse",
    "Wackeln": "Shake",
    "Schweben": "Float",
    "Drehen": "Rotate",
    "Leuchten": "Glow",
    "Blinken": "Blink",
    "ONLINE // letzte Nachricht: {}": "ONLINE // last message: {}",
    "ein/aus": "on/off",
    "leer = 0 · negativ = nach links": "empty = 0 · negative = to the left",
    "leer = 0": "empty = 0",
    "Automatisch": "Automatic",
    "PASSWORT FALSCH": "WRONG PASSWORD",
    "PASSWORT FALSCH – ?passwort=… angeben": "WRONG PASSWORD – ADD ?passwort=…",
    "OFFLINE — neuer Versuch …": "OFFLINE — trying again …",
  };

  // >>> vorlage sprache.js: nicht hier ändern, sondern in vorlagen/
  const imStream = document.currentScript.hasAttribute('data-stream');
  const adresse = new URLSearchParams(location.search).get('sprache');
  let wahl = (document.cookie.match(/(?:^|; )sprache=(de|en)/) || [])[1] || '';
  if (!wahl) try { wahl = localStorage.getItem('sprache') || ''; } catch (e) {}
  const englisch = imStream ? adresse === 'en' : wahl || adresse ? (wahl || adresse) === 'en' : !/^de/i.test(navigator.language || 'de');

  // Auswahl „Sprache / Language“, falls die Seite eine hat
  document.addEventListener('DOMContentLoaded', () => {
    const s = document.getElementById('sprachwahl');
    if (!s) return;
    s.value = wahl;
    s.onchange = () => {
      document.cookie = `sprache=${s.value}; Path=/; SameSite=Lax; Max-Age=${s.value ? 31536000 : 0}`;
      try { s.value ? localStorage.setItem('sprache', s.value) : localStorage.removeItem('sprache'); } catch (e) {}
      location.reload();
    };
  });
  if (!englisch) return;

  const fest = new Map(), vorlagen = [];
  for (const [de, en] of Object.entries(EN)) {
    if (de.includes('{}')) vorlagen.push([new RegExp('^' + de.split('{}').map(x => x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('([\\s\\S]*?)') + '$'), en]);
    else fest.set(de, en);
  }
  const t = s => {
    const kern = String(s).trim(), k = kern.replace(/[ \t\n]+/g, ' ');
    if (!k) return s;
    let en = fest.get(k);
    if (en === undefined) for (const [re, vorlage] of vorlagen) {
      const m = re.exec(k);
      if (m) { let i = 1; en = vorlage.replace(/\{\}/g, () => t(m[i++])); break; }
    }
    return en === undefined ? s : String(s).replace(kern, () => en);
  };
  const setze = (alt, neu, tun) => { if (neu !== alt) tun(neu); };
  const element = e => {
    for (const a of ['title', 'placeholder', 'aria-label', 'label', 'alt']) {
      const v = e.getAttribute(a);
      if (v) setze(v, t(v), n => e.setAttribute(a, n));
    }
  };
  const gehe = n => {
    if (n.nodeType === 3) {
      const p = n.parentNode && n.parentNode.nodeName;
      if (p !== 'SCRIPT' && p !== 'STYLE' && p !== 'TEXTAREA') setze(n.nodeValue, t(n.nodeValue), x => { n.nodeValue = x; });
    } else if (n.nodeType === 1) {
      element(n);
      n.childNodes.forEach(gehe);
    }
  };
  new MutationObserver(liste => {
    for (const m of liste) {
      if (m.type === 'childList') m.addedNodes.forEach(gehe);
      else if (m.type === 'characterData') gehe(m.target);
      else element(m.target);
    }
  }).observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['title', 'placeholder', 'aria-label', 'label', 'alt'] });
  for (const f of ['confirm', 'alert']) { const alt = window[f].bind(window); window[f] = s => alt(t(s)); }
  document.documentElement.lang = 'en';
  gehe(document.documentElement);
  // <<< vorlage sprache.js
})();
