// Action „Spielautomat“ für das Overlay spielautomat-overlay/spielautomat.html.
// Ein Zuschauer setzt Punkte (!slot 50 oder !slot alles). Das Skript prüft den Einsatz, lost aus und
// bucht sofort. Gezeigt wird die Runde von der Action „Spielautomat Runde“, eine nach der anderen.
// Einstellungen: spielautomat-overlay/einstellungen.json (im Simulat-Streamer unter Overlays →
// Spielautomat → Einstellungen).
//
// Aus einer anderen Action: Argument einsatz setzen (z. B. 50), gespielt wird für %userName%.
// Ohne Zuschauer oder mit dem Argument probe läuft eine Proberunde ohne Punkte und ohne Chat.
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ORDNER = 'spielautomat-overlay';
const RUNDE = '11111111-0000-4000-8000-000000000011';
const ALS_BOT = true;   // Chatnachricht über das Bot-Konto (falls verbunden)

const zahl = (x, std, min, max) => {
  const n = x === undefined || x === null || x === '' ? NaN : Number(x);
  return Math.min(max, Math.max(min, isNaN(n) ? std : n));
};
const schreibe = n => String(Math.round(n)).replace(/\B(?=(\d{3})+$)/g, '.');

function einstellungen() {
  const text = CPH.ReadFile(ORDNER + '/einstellungen.json');
  if (!text) return {};
  try {
    return JSON.parse(text) || {};
  } catch (e) {
    CPH.LogWarn('Spielautomat: einstellungen.json ist kaputt: ' + e.message);
    return {};
  }
}

// „50“, „1.000“ oder „alles“; null = nichts Brauchbares
function leseEinsatz(text, stand, max) {
  const t = String(text === undefined || text === null ? '' : text).trim().toLowerCase().split(/\s+/)[0];
  if (['alles', 'alle', 'all', 'allin', 'all-in', 'max'].includes(t)) return Math.min(stand, max);
  if (/^\d{1,3}(\.\d{3})+$/.test(t)) return Number(t.split('.').join(''));
  return /^\d{1,9}$/.test(t) ? Number(t) : null;
}

// Eine Walze: Symbole mit größerem Gewicht kommen öfter
function ziehen(symbole) {
  let r = Math.random() * symbole.reduce((s, x) => s + x.gewicht, 0);
  for (let i = 0; i < symbole.length; i++) {
    r -= symbole[i].gewicht;
    if (r < 0) return i;
  }
  return symbole.length - 1;
}

function execute() {
  const e = einstellungen(), texte = e.chat || {};
  const symbole = (Array.isArray(e.symbole) ? e.symbole : []).filter(s => s && s.bild).map(s => ({
    bild: String(s.bild), gewicht: zahl(s.gewicht, 1, 0.1, 100), mal: zahl(s.mal, 0, 0, 10000), jackpot: s.jackpot === true, action: String(s.action || ''),
  }));
  if (symbole.length < 2) {
    CPH.LogWarn('Spielautomat: Es sind mindestens zwei Symbole nötig (Overlays → Spielautomat → Einstellungen).');
    return true;
  }
  const min = Math.round(zahl(e.min, 10, 1, 1e9)), max = Math.max(min, Math.round(zahl(e.max, 500, 1, 1e9)));
  const wer = String(args.userName || '').trim();
  const probe = !wer || args.probe === true || args.probe === 'true';
  const name = String(args.user || wer || 'Testzuschauer');
  let einsatz = Math.min(max, Math.max(min, 50)), konto = { points: 0, name: 'Punkte' };

  if (!probe) {
    const sage = (text, stand) => {
      const werte = { name, punkte: konto.name, stand: schreibe(stand), min: schreibe(min), max: schreibe(max), befehl: String(args.command || '!slot') };
      text = String(text || '').replace(/\{(\w+)\}/g, (alt, k) => (k in werte ? werte[k] : alt)).trim();
      if (text) try { CPH.SendMessage(text, ALS_BOT); } catch (err) { CPH.LogWarn('Spielautomat: Chatnachricht nicht möglich: ' + err.message); }
      return true;
    };
    konto = CPH.SpendPoints(wer, 0);
    if (!konto.enabled) {
      CPH.LogWarn('Spielautomat: Die Punkte sind ausgeschaltet (Community → Punkte → Einstellungen).');
      return true;
    }
    einsatz = leseEinsatz(args.einsatz !== undefined ? args.einsatz : args.rawInput, konto.points, max);
    if (einsatz === null) return sage(texte.hilfe, konto.points);
    if (einsatz < min && konto.points >= min || einsatz > max) return sage(texte.hilfe, konto.points);
    if (einsatz < min || einsatz > konto.points) return sage(texte.zuwenig, konto.points);
    const q = (CPH.Call('core.queues') || []).find(x => x.name === 'Spielautomat');
    if (q && q.waiting.length >= Math.round(zahl(e.warteschlange, 10, 1, 100))) return sage(texte.voll, konto.points);
    // abziehen und prüfen in einem Schritt, damit niemand dieselben Punkte zweimal setzt
    konto = CPH.SpendPoints(wer, einsatz);
    if (!konto.ok) return sage(texte.zuwenig, konto.points);
  }

  const ergebnis = [ziehen(symbole), ziehen(symbole), ziehen(symbole)];
  const drei = ergebnis[0] === ergebnis[1] && ergebnis[1] === ergebnis[2];
  const zwei = !drei && new Set(ergebnis).size === 2;
  const treffer = drei ? symbole[ergebnis[0]] : null;
  const mal = drei ? treffer.mal : zwei ? zahl(e.zwei, 1, 0, 100) : 0;
  const gewinn = Math.floor(einsatz * mal);
  let stand = konto.points;
  if (!probe && gewinn > 0) stand = CPH.AddPoints(wer, gewinn);

  CPH.SetArgument('slotRunde', JSON.stringify({
    probe, stand, punkte: konto.name, action: treffer ? treffer.action : '',
    runde: {
      areadox: 'spielautomat', symbole: symbole.map(s => s.bild), ergebnis, einsatz, mal, gewinn, name,
      art: drei && gewinn > 0 ? 'gewinn' : gewinn > 0 ? 'zwei' : 'niete', jackpot: drei && treffer.jackpot && gewinn > 0,
      // zusammen unter 60 s, so lange darf ein Skript laufen
      vorlauf: 1.5, drehdauer: zahl(e.drehdauer, 2.7, 1, 10), spannung: zahl(e.spannung, 1.9, 0, 6), anzeigedauer: zahl(e.anzeigedauer, 4, 1, 15),
    },
  }));
  CPH.RunAction(RUNDE, false);
  return true;
}
