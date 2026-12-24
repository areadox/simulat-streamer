// Action „Alerts speichern“ für die Einstellseite des Alert-Overlays (alerts-einstellungen.html).
//
// Liest und schreibt alerts.json, listet die Sounds, nimmt neue Sounds entgegen, speichert eigene
// Bilder (alerts/<art>/bild.png, rahmen.png) und kann einen Test-Alert auslösen. Beim Speichern landen die Chatnachrichten als globale Variablen
// alertChat_<art> – die liest die Action „Alerts Chat“.
//
// ORDNER ist relativ zum Dateiordner des Servers (STREAMBOT_FILES_DIR), z. B. „meinkanal/alert-overlay“.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ORDNER = 'alert-overlay';
const SOUNDORDNER = ORDNER + '/sounds';

const ENDUNGEN = ['mp3', 'wav', 'ogg'];
const TYPEN = ['follow', 'sub', 'resub', 'giftsub', 'giftbomb', 'cheer', 'raid', 'spende'];
const BILDER = ['bild.png', 'rahmen.png'];
const MAX_BYTES = 15 * 1024 * 1024;

const arg = n => (args[n] === undefined || args[n] === null ? '' : String(args[n]));

function soundName(name) {
  name = (name || '').trim();
  if (!name || name.length > 100 || name.startsWith('.') || name.includes('..') || !/^[\p{L}\p{N} ._-]+$/u.test(name))
    throw new Error('Ungültiger Dateiname: ' + name);
  const ext = name.split('.').pop().toLowerCase();
  if (!ENDUNGEN.includes(ext)) throw new Error('Nur .mp3, .wav und .ogg erlaubt');
  return name;
}

const sounds = () => CPH.ListFiles(SOUNDORDNER, ENDUNGEN);

const istEigen = typ => /^eigen_[a-z0-9_-]{1,40}$/.test(typ);
function bildOrdner(typ) {
  if (!TYPEN.includes(typ) && !istEigen(typ)) throw new Error('Unbekannte Alert-Art: ' + typ);
  return ORDNER + '/alerts/' + typ;
}
// bild.png, rahmen.png oder Bilder für Baukasten-Ebenen (ebene-<id>.png|gif|webp|jpg)
function bildDatei(name) {
  if (!BILDER.includes(name) && !/^ebene-[a-z0-9]{1,12}\.(png|gif|webp|jpe?g)$/.test(name)) throw new Error('Dateiname nicht erlaubt: ' + name);
  return name;
}
function bilder(typ) {
  const o = bildOrdner(typ);
  if (!CPH.DirectoryExists(o)) return [];
  const da = CPH.ListFiles(o, []);
  return BILDER.filter(n => da.includes(n));
}

function execute() {
  const antwort = { areadox: 'alerts-antwort', anfrage: arg('alertAnfrage'), ok: true };
  try {
    if (!CPH.DirectoryExists(ORDNER)) throw new Error('Ordner nicht gefunden: ' + ORDNER + ' – bitte im Skript anpassen');
    const pfad = ORDNER + '/alerts.json';
    switch (arg('alertModus')) {
      case 'lesen':
        antwort.json = CPH.ReadFile(pfad);
        antwort.sounds = sounds();
        break;
      case 'sounds':
        antwort.sounds = sounds();
        break;
      case 'speichern': {
        const json = arg('alertJson').trim();
        if (!json.startsWith('{') || !json.endsWith('}')) throw new Error('Ungültige Daten');
        CPH.WriteFile(pfad, json + '\n');
        for (const typ of TYPEN)
          if (('alertChat_' + typ) in args) CPH.SetGlobalVar('alertChat_' + typ, arg('alertChat_' + typ), true);
        break;
      }
      case 'sound': {
        const name = soundName(arg('alertDatei'));
        CPH.WriteFileBase64(SOUNDORDNER + '/' + name, arg('alertDaten'), MAX_BYTES);
        antwort.datei = name;
        antwort.sounds = sounds();
        break;
      }
      case 'dateien':
        antwort.dateien = bilder(arg('alertTyp'));
        break;
      case 'datei': {
        const typ = arg('alertTyp');
        CPH.WriteFileBase64(bildOrdner(typ) + '/' + bildDatei(arg('alertDatei')), arg('alertDaten'), MAX_BYTES);
        antwort.dateien = bilder(typ);
        break;
      }
      case 'loeschen': {
        const typ = arg('alertTyp');
        const pfad = bildOrdner(typ) + '/' + bildDatei(arg('alertDatei'));
        if (CPH.FileExists(pfad)) CPH.DeleteFile(pfad);
        antwort.dateien = bilder(typ);
        break;
      }
      case 'test': {
        const typ = arg('alertTyp');
        if (!TYPEN.includes(typ) && !istEigen(typ)) throw new Error('Unbekannte Alert-Art: ' + typ);
        const t = { areadox: 'alert', test: true, type: typ, user: arg('alertName') || 'TestUser' };
        if (arg('alertNachricht')) t.nachricht = arg('alertNachricht');
        const anzahl = parseInt(arg('alertAnzahl'), 10);
        if (!isNaN(anzahl)) t.amount = anzahl;
        if (arg('alertEmpfaenger')) t.recipient = arg('alertEmpfaenger');
        if (arg('alertStufe')) t.tier = arg('alertStufe');
        CPH.WebsocketBroadcastJson(JSON.stringify(t));
        break;
      }
      default:
        throw new Error('Unbekannter Modus: ' + arg('alertModus'));
    }
  } catch (e) {
    antwort.ok = false;
    antwort.fehler = String(e.message || e);
    for (const k of ['json', 'sounds', 'datei', 'dateien']) delete antwort[k];
  }
  CPH.WebsocketBroadcastJson(JSON.stringify(antwort));
  return true;
}
