// Action „Roulette“ für das Roulette-Overlay (roulette-overlay/roulette.html).
// Zieht ein Feld, lässt das Rad im Overlay drehen und schreibt das Ergebnis in den Chat.
// Einstellungen und Felder kommen aus roulette-overlay/einstellungen.json
// (im Streambot-Server unter Overlays → Roulette → Einstellungen).
//
// Trigger: Befehl „Roulette“ (!roulette), Timer „Roulette“, Kanalpunkte (nur die eingestellte
// Belohnung). Per Hand, aus anderen Actions oder vom Stream Deck startet das Rad immer.
// Danach stehen feld und feldNummer als Argumente bereit, auch in der Action des Feldes.
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – GPL-3.0-or-later

const ORDNER = 'roulette-overlay';
const ALS_BOT = true;   // Chatnachricht über das Bot-Konto (falls verbunden)

const zahl = (x, std, min, max) => {
  const n = x === undefined || x === null || x === '' ? NaN : Number(x);
  return Math.min(max, Math.max(min, isNaN(n) ? std : n));
};

function einstellungen() {
  const text = CPH.ReadFile(ORDNER + '/einstellungen.json');
  if (!text) return {};
  try {
    return JSON.parse(text) || {};
  } catch (e) {
    CPH.LogWarn('Roulette: einstellungen.json ist kaputt: ' + e.message);
    return {};
  }
}

// Ein Feld ziehen; größere Felder (Gewicht) kommen entsprechend öfter
function ziehen(felder) {
  let r = Math.random() * felder.reduce((s, f) => s + f.gewicht, 0);
  for (let i = 0; i < felder.length; i++) {
    r -= felder[i].gewicht;
    if (r < 0) return i;
  }
  return felder.length - 1;
}

function execute() {
  const e = einstellungen();
  if (args.triggerType === 'Twitch.RewardRedemption' && (!e.rewardId || String(args.rewardId || '') !== e.rewardId)) return true;

  const felder = (Array.isArray(e.felder) ? e.felder : [])
    .filter(f => f && String(f.text || '').trim())
    .map(f => ({ text: String(f.text).trim(), farbe: f.farbe || '', gewicht: zahl(f.gewicht, 1, 0.1, 100), action: String(f.action || '') }));
  if (felder.length < 2) {
    CPH.LogWarn('Roulette: Es sind mindestens zwei Felder nötig (Overlays → Roulette → Einstellungen).');
    return true;
  }

  // zusammen unter 60 s, so lange darf ein Skript laufen
  const vorlauf = zahl(e.vorlauf, 5, 0, 15);
  const drehdauer = zahl(e.drehdauer, 8, 2, 20);
  const anzeigedauer = zahl(e.anzeigedauer, 8, 2, 15);
  const nummer = ziehen(felder);
  const feld = felder[nummer];

  CPH.WebsocketBroadcastJson(JSON.stringify({
    areadox: 'roulette',
    felder: felder.map(f => ({ text: f.text, farbe: f.farbe, gewicht: f.gewicht })),
    nummer, ort: 0.12 + Math.random() * 0.76,   // wo im Feld der Zeiger stehen bleibt
    vorlauf, drehdauer, anzeigedauer,
    titel: String(e.titel || ''), farbe: e.farbe || '', lautstaerke: zahl(e.lautstaerke, 0.5, 0, 1),
    name: String(args.user || ''),
  }));
  CPH.Wait(Math.round((vorlauf + drehdauer) * 1000));

  CPH.SetArgument('feld', feld.text);
  CPH.SetArgument('feldNummer', nummer + 1);
  CPH.LogInfo('Roulette: ' + feld.text);
  const chat = String(e.chat || '').trim();
  if (chat) {
    try {
      CPH.SendMessage(chat.split('{feld}').join(feld.text).split('{name}').join(String(args.user || '')).trim(), ALS_BOT);
    } catch (err) { CPH.LogWarn('Roulette: Chatnachricht nicht möglich: ' + err.message); }
  }
  if (feld.action) {
    try {
      CPH.RunAction(feld.action, false);
    } catch (err) { CPH.LogWarn('Roulette: Action „' + feld.action + '“: ' + err.message); }
  }
  // die nächste Runde (gleiche Warteschlange) erst, wenn das Ergebnis wieder weg ist
  CPH.Wait(Math.round(anzeigedauer * 1000) + 1000);
  return true;
}
