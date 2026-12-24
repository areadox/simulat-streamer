// Action „Roulette“ für das Roulette-Overlay (roulette-overlay/roulette.html).
// Zieht ein Feld, lässt das Rad im Overlay drehen und schreibt das Ergebnis in den Chat.
// Einstellungen und Felder kommen aus roulette-overlay/einstellungen.json
// (im Simulat-Streamer unter Overlays → Roulette → Einstellungen).
//
// Es kann mehrere Räder geben. Welches dreht, bestimmt (in dieser Reihenfolge):
//   Argument rad (Name oder ID des Rads, z. B. aus einer anderen Action), die Kanalpunkte-
//   Belohnung des Rads, sein Timer, sein Chatbefehl oder „!roulette <Name>“. Sonst das erste.
//
// Trigger: Befehl „Roulette“, Timer „Roulette…“, Kanalpunkte (nur eingestellte Belohnungen).
// Danach stehen rad, feld und feldNummer als Argumente bereit, auch in der Action des Feldes.
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ORDNER = 'roulette-overlay';
const DIESE_ACTION = '11111111-0000-4000-8000-000000000009';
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

// Felder mit Anzahl > 1 mehrfach aufs Rad, gleichmäßig verteilt statt nebeneinander.
// Steht genauso in roulette.html (für den Test).
function verteilen(felder) {
  const summe = felder.reduce((s, f) => s + f.anzahl, 0);
  const rad = Array(summe).fill(null);
  // häufigste zuerst, jeweils in gleichen Abständen auf den nächsten freien Platz
  const folge = felder.map((_, i) => i).sort((a, b) => felder[b].anzahl - felder[a].anzahl);
  for (const i of folge) {
    const start = rad.indexOf(null);
    for (let k = 0; k < felder[i].anzahl; k++) {
      const ziel = Math.round(start + k * summe / felder[i].anzahl);
      for (let d = 0; ; d++) {
        const platz = [ziel + d, ziel - d].map(x => (x + summe) % summe).find(x => rad[x] === null);
        if (platz !== undefined) { rad[platz] = felder[i]; break; }
      }
    }
  }
  return rad;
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

const klein = x => String(x === undefined || x === null ? '' : x).trim().toLowerCase();

// Alle Räder; ältere Einstellungen kennen nur eins, dessen Werte direkt in der Datei stehen
function alleRaeder(e) {
  if (Array.isArray(e.raeder)) return e.raeder.filter(Boolean);
  return [Object.assign({ id: 'rad1', name: 'Roulette', befehl: '!roulette' }, e)];
}

function waehleRad(raeder) {
  const nach = x => raeder.find(r => klein(r.id) === klein(x) || klein(r.name) === klein(x));
  if (klein(args.rad)) {
    const r = nach(args.rad);
    if (!r) CPH.LogWarn('Roulette: Das Rad „' + args.rad + '“ gibt es nicht.');
    return r;
  }
  if (args.triggerType === 'Twitch.RewardRedemption') return raeder.find(r => r.rewardId && r.rewardId === String(args.rewardId || ''));
  if (args.triggerType === 'Timer.Elapsed') return raeder.find(r => r.timerId && r.timerId === String(args.timerId || '')) || raeder[0];
  if (args.triggerType === 'Command.Triggered')
    return (klein(args.rawInput) && nach(args.rawInput)) || raeder.find(r => klein(r.befehl) && klein(r.befehl) === klein(args.command)) || raeder[0];
  return raeder[0];
}

function execute() {
  const e = waehleRad(alleRaeder(einstellungen()));
  if (!e) return true;

  const felder = (Array.isArray(e.felder) ? e.felder : [])
    .filter(f => f && String(f.text || '').trim())
    .map((f, i) => ({
      text: String(f.text).trim(), farbe: f.farbe || '', bild: String(f.bild || ''), nr: i + 1,
      gewicht: zahl(f.gewicht, 1, 0.1, 100), anzahl: Math.round(zahl(f.anzahl, 1, 1, 20)), action: String(f.action || ''),
    }));
  if (felder.length < 2) {
    CPH.LogWarn('Roulette: Es sind mindestens zwei Felder nötig, Rad „' + (e.name || '') + '“ (Overlays → Roulette → Einstellungen).');
    return true;
  }

  // zusammen unter 60 s, so lange darf ein Skript laufen
  const vorlauf = zahl(e.vorlauf, 5, 0, 15);
  const drehdauer = zahl(e.drehdauer, 8, 2, 20);
  const anzeigedauer = zahl(e.anzeigedauer, 8, 2, 15);
  const rad = verteilen(felder);
  const nummer = ziehen(rad);
  const feld = rad[nummer];

  CPH.WebsocketBroadcastJson(JSON.stringify({
    areadox: 'roulette',
    felder: rad.map(f => ({ text: f.text, farbe: f.farbe, bild: f.bild, gewicht: f.gewicht })),
    nummer, ort: 0.12 + Math.random() * 0.76,   // wo im Feld der Zeiger stehen bleibt
    vorlauf, drehdauer, anzeigedauer,
    titel: String(e.titel || ''), farbe: e.farbe || '', lautstaerke: zahl(e.lautstaerke, 0.5, 0, 1),
    name: String(args.user || ''),
  }));
  CPH.Wait(Math.round((vorlauf + drehdauer) * 1000));

  CPH.SetArgument('rad', e.name || e.id);
  CPH.SetArgument('feld', feld.text);
  CPH.SetArgument('feldNummer', feld.nr);
  CPH.LogInfo('Roulette „' + (e.name || '') + '“: ' + feld.text);
  const chat = String(e.chat || '').trim();
  if (chat) {
    try {
      CPH.SendMessage(chat.split('{feld}').join(feld.text).split('{name}').join(String(args.user || '')).split('{rad}').join(e.name || '').trim(), ALS_BOT);
    } catch (err) { CPH.LogWarn('Roulette: Chatnachricht nicht möglich: ' + err.message); }
  }
  if (feld.action) {
    try {
      // „rad:<id>“ = danach dieses Rad drehen (diese Action nochmal, sie reiht sich hinten ein)
      if (feld.action.startsWith('rad:')) {
        CPH.SetArgument('rad', feld.action.slice(4));
        feld.action = DIESE_ACTION;
      }
      CPH.RunAction(feld.action, false);
    } catch (err) { CPH.LogWarn('Roulette: Action „' + feld.action + '“: ' + err.message); }
  }
  // die nächste Runde (gleiche Warteschlange) erst, wenn das Ergebnis wieder weg ist
  CPH.Wait(Math.round(anzeigedauer * 1000) + 1000);
  return true;
}
