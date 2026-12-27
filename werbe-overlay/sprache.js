/* Englische Fassung der Seiten in diesem Ordner. Die Seiten selbst sind deutsch, hier steht das Englische dazu
   (deutsch: englisch, `{}` = eingesetzter Wert); übersetzt wird im Browser, auch per file://.
   Einstellseiten und Docks: Wahl unter „Sprache / Language“, sonst Browsersprache.
   Overlays im Stream (data-stream) bleiben deutsch, außer die Adresse enthält sprache=en.
   Copyright (C) 2026 areadox – AGPL-3.0-or-later, siehe LICENSE */
(function () {
  'use strict';
  const EN = {
    "Werbung einstellen": "Set up ads",
    "Vorschau": "Preview",
    "VORSCHAU": "PREVIEW",
    "Braucht die Verbindung zum Server": "Needs the connection to the server",
    "Aus = ganze 1920×1080-Fläche": "Off = whole 1920×1080 area",
    "WERBUNG // EINSTELLUNGEN": "ADS // SETTINGS",
    "Kein Ordner verbunden": "No folder connected",
    "Mit dem Server verbinden": "Connect to the server",
    "Neu verbinden": "Reconnect",
    "Overlay-Ordner wählen": "Choose overlay folder",
    "● ungespeicherte Änderungen": "● unsaved changes",
    "Speichern": "Save",
    "WERBUNGEN": "ADS",
    "+ Neu": "+ New",
    "Kopieren": "Copy",
    "Löschen": "Delete",
    "ALLGEMEIN": "GENERAL",
    "– so sieht es in OBS aus": "– this is how it looks in OBS",
    "▶ Abspielen": "▶ Play",
    "📺 In OBS testen": "📺 Test in OBS",
    "mit Ton": "with sound",
    "bei Änderungen automatisch": "automatically on changes",
    "nur die Werbung zeigen": "show only the ad",
    "Reihenfolge": "Order",
    "Der Reihe nach": "One after the other",
    "Zufällig": "Random",
    "Alle X Minuten einblenden": "Show every X minutes",
    "0 = nur per Chatbefehl": "0 = only by chat command",
    "Erste Einblendung nach Minuten": "First display after minutes",
    "leer = wie oben": "empty = as above",
    "Anzeigedauer (Sekunden)": "Display time (seconds)",
    "Sperre nach Chatbefehl (Sekunden)": "Lock after a chat command (seconds)",
    "Unten": "Bottom",
    "Mitte": "Centre",
    "Oben": "Top",
    "Lautstärke Sounddateien": "Volume of sound files",
    "Text hinter dem Chatbefehl": "Text after the chat command",
    "Chatnachricht schicken": "Send chat message",
    "Bei jeder Einblendung": "On every display",
    "Nur bei Chatbefehl": "Only on a chat command",
    "Aktiv (wird eingeblendet)": "Active (is shown)",
    "ID / Ordnername": "ID / folder name",
    "nur a–z, 0–9, - und _ · Dateien liegen in werbung/{}": "only a–z, 0–9, - and _ · files are in werbung/{}",
    "nur a–z, 0–9, - und _ · Dateien liegen in werbung/": "only a–z, 0–9, - and _ · files are in werbung/",
    "Chatbefehl": "Chat command",
    "z. B. !github – mehrere mit Komma, leer = keiner": "e.g. !github – several with commas, empty = none",
    "Chatnachricht": "Chat message",
    "schreibt der Bot beim Einblenden in den Chat, z. B. der Link · leer = keine": "written to chat by the bot when shown, e.g. the link · empty = none",
    "Farbe": "Colour",
    "Symbol (wenn kein eigenes Bild)": "Symbol (if there is no picture of your own)",
    "Website / Globus": "Website / globe",
    "Herz": "Heart",
    "Keins": "None",
    "Großer Text": "Large text",
    "Teil vor dem letzten „/“ wird abgedunkelt (z. B. GITHUB.COM/DEINNAME)": "The part before the last “/” is darkened (e.g. GITHUB.COM/YOURNAME)",
    "Gelbe Zeile": "Yellow line",
    "Kopfbalken": "Header bar",
    "z. B. ZUGRIFF GEWÄHRT": "e.g. ACCESS GRANTED",
    "Zeichen am Rand": "Characters at the edge",
    "z. B. 開発 – leer = keine": "e.g. 開発 – empty = none",
    "Eigener Text hinter dem Befehl": "Own text after the command",
    "leer = allgemeiner Text": "empty = general text",
    "GitHub-Benutzer für Repo-Liste": "GitHub user for the repo list",
    "zeigt die zuletzt bearbeiteten Repos": "shows the most recently edited repos",
    "Eigene Stichpunkte": "Own bullet points",
    "mit Komma trennen – wird ignoriert, wenn GitHub-Benutzer gesetzt": "separate with commas – ignored if a GitHub user is set",
    "Max. Stichpunkte/Repos": "Max. bullet points/repos",
    "Eigene Anzeigedauer (s)": "Own display time (s)",
    "Eigene Lautstärke": "Own volume",
    "Bildgröße (px)": "Picture size (px)",
    "Rahmen-Überstand (px)": "Frame overhang (px)",
    "leer = -20 · negativ = größer als die Karte": "empty = -20 · negative = larger than the card",
    "Eingebauten Kopfbalken/Rahmen zeigen": "Show the built-in header bar/frame",
    "Bild": "Picture",
    "BILD": "PICTURE",
    "Rahmen": "Frame",
    "RAHMEN": "FRAME",
    "ersetzt das Symbol links · PNG/GIF/WebP": "replaces the symbol on the left · PNG/GIF/WebP",
    "transparentes PNG über der Karte · ca. 1080×380": "transparent PNG over the card · approx. 1080×380",
    "statt des Synth-Sounds · MP3": "instead of the synth sound · MP3",
    "Server nicht erreichbar ({})": "Server cannot be reached ({})",
    "WebSocket-Passwort fehlt oder ist falsch – Seite mit ?passwort=… öffnen": "WebSocket password missing or wrong – open the page with ?passwort=…",
    "Action „{}“ nicht gefunden": "Action “{}” not found",
    "Fehler in der Action": "Error in the action",
    "Keine Verbindung zum Server": "No connection to the server",
    "Keine Antwort von der Action „{}“ – ist sie angelegt und kompiliert?": "No answer from the action “{}” – has it been created and compiled?",
    "Speichern über den Server": "Saving through the server",
    "Datei zu groß (max. 15 MB)": "File too large (max. 15 MB)",
    "Kein Schreibrecht für den Ordner": "No permission to write to the folder",
    "Ordner: {}": "Folder: {}",
    "Achtung: In diesem Ordner liegt keine werbung.html": "Note: there is no werbung.html in this folder",
    "Ordner konnte nicht geöffnet werden: {}": "The folder could not be opened: {}",
    "Blendet die ausgewählte Werbung jetzt im echten Overlay ein": "Shows the selected ad in the real overlay now",
    "Geht nur beim Speichern über den Server": "Only works when saving through the server",
    "werbung.json geladen": "werbung.json loaded",
    "werbung.json ist fehlerhaft: {}": "werbung.json is faulty: {}",
    "Noch keine werbung.json – wird beim Speichern angelegt": "No werbung.json yet – it is created when saving",
    "Verbindung zum Server verloren": "Connection to the server lost",
    "werbung.json heruntergeladen – in den Overlay-Ordner kopieren": "werbung.json downloaded – copy it to the overlay folder",
    "Gespeichert ✔ – OBS übernimmt es bei der nächsten Einblendung": "Saved ✔ – OBS applies it the next time an ad is shown",
    "Speichern fehlgeschlagen: {}": "Saving failed: {}",
    "Noch keine Werbung": "No ads yet",
    "Ohne Titel": "Untitled",
    "– kein Befehl –": "– no command –",
    "{} · aus": "{} · off",
    "· aus": "· off",
    "nach oben": "move up",
    "nach unten": "move down",
    "Gelb": "Yellow",
    "Lila": "Purple",
    "Eigene …": "Custom …",
    "Lege links mit „+ Neu“ eine Werbung an.": "Create an ad with “+ New” on the left.",
    "Für Bild, Rahmen und Sound zuerst oben mit dem Server verbinden oder den Overlay-Ordner wählen.": "For picture, frame and sound, first connect to the server at the top or choose the overlay folder.",
    "Datei wählen": "Choose file",
    "Entfernen": "Remove",
    "WERBUNG BEARBEITEN": "EDIT AD",
    "EIGENE DATEIEN": "YOUR OWN FILES",
    "– Datei hierher ziehen oder klicken · landet in werbung/{}/": "– drag a file here or click · it goes to werbung/{}/",
    "keine – eingebaut": "none – built in",
    "vorhanden": "present",
    "Zuerst mit dem Server verbinden oder den Ordner wählen": "Connect to the server first or choose the folder",
    "Bitte zuerst eine ID vergeben": "Please enter an ID first",
    "wird gespeichert …": "saving …",
    "{} gespeichert ✔": "{} saved ✔",
    "Datei konnte nicht gespeichert werden: {}": "The file could not be saved: {}",
    "{} von „{}“ wirklich löschen?": "Really delete {} of “{}”?",
    "Löschen fehlgeschlagen: {}": "Deleting failed: {}",
    "ID: nur a–z, 0–9, - und _": "ID: only a–z, 0–9, - and _",
    "Diese ID gibt es schon": "This ID already exists",
    "Ordner konnte nicht umbenannt werden: {}": "The folder could not be renamed: {}",
    "ID geändert – Speichern nicht vergessen": "ID changed – do not forget to save",
    "Kopiert (eigene Dateien werden nicht mitkopiert)": "Copied (your own files are not copied)",
    "Werbung „{}“ aus der Liste löschen? (Ihre Dateien im Ordner werbung/{}": "Delete the ad “{}” from the list? (Its files in the folder werbung/{}",
    "„{}“ wird jetzt in OBS eingeblendet": "“{}” is now shown in OBS",
    "Test fehlgeschlagen: {}": "Test failed: {}",
    "Noch keine Verbindung zum Speichern.": "No connection for saving yet.",
    "Im Simulat-Streamer unter": "In the Simulat-Streamer, under",
    "das Werbe-Overlay installieren (legt die Action": ", install the ad overlay (it creates the action",
    "an) und die Einstellseite von dort öffnen.": ") and open the settings page from there.",
    "Oder ohne Verbindung:": "Or without a connection:",
    "„Overlay-Ordner wählen“": "“Choose overlay folder”",
    "und den Ordner mit": "and select the folder with",
    "auswählen.": ".",
    "IM CHAT FÜR DEN LINK": "IN CHAT FOR THE LINK",
    "KEINE WERBUNG.JSON GEFUNDEN": "NO WERBUNG.JSON FOUND",
    "WERBUNG.JSON ANLEGEN": "CREATE WERBUNG.JSON",
    "MIT EINSTELLUNGEN.HTML BEARBEITEN": "EDIT WITH EINSTELLUNGEN.HTML",
    "ÜBERTRAGUNG AKTIV": "TRANSMISSION ACTIVE",
    "NEUE ÜBERTRAGUNG": "NEW TRANSMISSION",
    "NEUE WERBUNG": "NEW AD",
    "// TIPPE": "// TYPE",
    "leer = 5": "empty = 5",
    "leer = allgemein": "empty = general setting",
    "leer = 150": "empty = 150",
    "Automatisch": "Automatic",
    "Einblenden": "Fade in",
    "PASSWORT FALSCH": "WRONG PASSWORD",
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
