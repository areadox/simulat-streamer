// Action „Spielautomat Runde“: zeigt eine Runde, die „Spielautomat“ schon ausgelost und gebucht hat,
// schreibt danach das Ergebnis in den Chat und startet die Action des Symbols.
// Läuft in der Warteschlange „Spielautomat“, damit immer nur eine Runde im Bild ist.
// In der Action des Symbols stehen slotEinsatz, slotGewinn, slotMal, slotStand und user bereit.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ORDNER = 'spielautomat-overlay';
const ALS_BOT = true;   // Chatnachricht über das Bot-Konto (falls verbunden)

const schreibe = n => String(Math.round(n)).replace(/\B(?=(\d{3})+$)/g, '.');

function execute() {
  let d;
  try { d = JSON.parse(args.slotRunde); } catch (e) { return true; }   // nur von „Spielautomat“ aus
  const r = d.runde;
  CPH.WebsocketBroadcastJson(JSON.stringify(r));
  const nah = r.ergebnis[0] === r.ergebnis[1];
  CPH.Wait(Math.round((r.vorlauf + r.drehdauer + (nah ? r.spannung : 0)) * 1000) + 300);

  CPH.SetArgument('slotEinsatz', r.einsatz);
  CPH.SetArgument('slotGewinn', r.gewinn);
  CPH.SetArgument('slotMal', r.mal);
  CPH.SetArgument('slotStand', d.stand);
  if (!d.probe) {
    let chat = {};
    try { chat = JSON.parse(CPH.ReadFile(ORDNER + '/einstellungen.json') || '{}').chat || {}; } catch (e) { /* ohne Nachricht */ }
    const werte = { name: r.name, einsatz: schreibe(r.einsatz), gewinn: schreibe(r.gewinn), mal: String(r.mal).replace('.', ','), stand: schreibe(d.stand), punkte: d.punkte };
    const text = String(chat[r.art === 'zwei' ? 'zurueck' : r.art] || '').replace(/\{(\w+)\}/g, (alt, k) => (k in werte ? werte[k] : alt)).trim();
    if (text) try { CPH.SendMessage(text, ALS_BOT); } catch (e) { CPH.LogWarn('Spielautomat: Chatnachricht nicht möglich: ' + e.message); }
    if (d.action) try { CPH.RunAction(d.action, false); } catch (e) { CPH.LogWarn('Spielautomat: Action „' + d.action + '“: ' + e.message); }
  }
  // die nächste Runde erst, wenn das Ergebnis lange genug zu sehen war
  CPH.Wait(Math.round(r.anzeigedauer * 1000) + (r.jackpot ? 3000 : 0));
  return true;
}
