// Action „Werbung speichern“ für die Einstellseite des Werbe-Overlays.
// JavaScript-Fassung von werbe-overlay/streamerbot-werbung-speichern.cs.
//
// Liest und schreibt werbung.json sowie bild.png / rahmen.png / sound.mp3 in werbung/<id>/
// und schreibt die Chatnachricht einer Werbung in den Chat, wenn das Overlay sie einblendet.
// ORDNER ist relativ zum Dateiordner des Servers (STREAMBOT_FILES_DIR).
// Copyright (C) 2026 areadox – GPL-3.0-or-later

const ORDNER = 'werbe-overlay';

const ERLAUBT = ['bild.png', 'rahmen.png', 'sound.mp3'];
const MAX_BYTES = 15 * 1024 * 1024;

const arg = n => (args[n] === undefined || args[n] === null ? '' : String(args[n]));
const idOk = id => /^[a-z0-9_-]+$/.test(id || '');
function idOrdner(id) {
  if (!idOk(id)) throw new Error('Ungültige ID: ' + id);
  return ORDNER + '/werbung/' + id;
}
function datei(name) {
  if (!ERLAUBT.includes(name)) throw new Error('Dateiname nicht erlaubt: ' + name);
  return name;
}
function liste(ordner) {
  const da = CPH.ListFiles(ordner, []);
  return ERLAUBT.filter(n => da.includes(n));
}

function execute() {
  const modus = arg('werbungModus');
  if (modus === 'chat') {
    // Chatnachricht zur Werbung (kommt vom Overlay beim Einblenden)
    let text = arg('werbungText').trim();
    if (text) CPH.SendMessage(text.slice(0, 480), true);
    return true;   // keine Antwort nötig
  }

  const antwort = { areadox: 'werbung-antwort', anfrage: arg('werbungAnfrage'), ok: true };
  try {
    if (!CPH.DirectoryExists(ORDNER)) throw new Error('Ordner nicht gefunden: ' + ORDNER + ' – bitte im Skript anpassen');
    switch (modus) {
      case 'lesen': {
        antwort.json = CPH.ReadFile(ORDNER + '/werbung.json');
        const dateien = {};
        for (const d of CPH.ListDirectories(ORDNER + '/werbung')) dateien[d] = liste(ORDNER + '/werbung/' + d);
        antwort.dateien = dateien;
        break;
      }
      case 'dateien':
        antwort.dateien = liste(idOrdner(arg('werbungId')));
        break;
      case 'speichern': {
        const json = arg('werbungJson').trim();
        if (!json.startsWith('{') || !json.endsWith('}')) throw new Error('Ungültige Daten');
        CPH.WriteFile(ORDNER + '/werbung.json', json + '\n');
        break;
      }
      case 'datei': {
        const d = idOrdner(arg('werbungId'));
        CPH.WriteFileBase64(d + '/' + datei(arg('werbungDatei')), arg('werbungDaten'), MAX_BYTES);
        antwort.dateien = liste(d);
        break;
      }
      case 'loeschen': {
        const d = idOrdner(arg('werbungId'));
        CPH.DeleteFile(d + '/' + datei(arg('werbungDatei')));
        antwort.dateien = liste(d);
        break;
      }
      case 'test': {
        const id = arg('werbungId');
        if (!idOk(id)) throw new Error('Ungültige ID: ' + id);
        CPH.WebsocketBroadcastJson(JSON.stringify({ areadox: 'werbung', id, test: true }));
        break;
      }
      case 'umbenennen': {
        const alt = idOrdner(arg('werbungId'));
        const neu = idOrdner(arg('werbungNeu'));
        if (CPH.DirectoryExists(alt)) {
          if (CPH.DirectoryExists(neu)) throw new Error('Es gibt schon einen Ordner mit dieser ID');
          CPH.MoveFile(alt, neu);
        }
        break;
      }
      default:
        throw new Error('Unbekannter Modus: ' + modus);
    }
  } catch (e) {
    antwort.ok = false;
    antwort.fehler = String(e.message || e);
    delete antwort.json; delete antwort.dateien;
  }
  CPH.WebsocketBroadcastJson(JSON.stringify(antwort));
  return true;
}
