// Action „Soundboard“ für das Soundboard-Overlay.
// Läuft bei jeder Chatnachricht und jeder Kanalpunkte-Einlösung. Passt ein Eintrag aus
// soundboard.json (Chatbefehl oder Belohnung), bekommt das Overlay Sound und Bild/GIF/Video.
// Einträge legst du im Streambot-Server im Tab „Soundboard“ an.
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – GPL-3.0-or-later

const ORDNER = 'soundboard-overlay';

function eintraege() {
  const text = CPH.ReadFile(ORDNER + '/soundboard.json');
  if (!text) return [];
  try {
    const d = JSON.parse(text);
    return (d.eintraege || []).filter(e => e && e.an !== false);
  } catch (e) {
    CPH.LogWarn('Soundboard: soundboard.json ist kaputt: ' + e.message);
    return [];
  }
}

function passend(liste) {
  if (args.triggerType === 'Twitch.RewardRedemption') {
    const id = String(args.rewardId || '');
    const name = String(args.rewardName || '').toLowerCase();
    return liste.find(e => (e.rewardId && e.rewardId === id) || (!e.rewardId && e.rewardTitle && e.rewardTitle.toLowerCase() === name));
  }
  if (args.triggerType === 'Twitch.ChatMessage') {
    const wort = String(args.message || '').trim().split(/\s+/)[0].toLowerCase();
    if (!wort.startsWith('!')) return null;
    return liste.find(e => e.befehl && ('!' + String(e.befehl).replace(/^!/, '').toLowerCase()) === wort);
  }
  return null;
}

function execute() {
  const e = passend(eintraege());
  if (!e) return true;
  // Abklingzeit pro Eintrag (nur für Chatbefehle; Kanalpunkte regelt Twitch selbst)
  if (args.triggerType === 'Twitch.ChatMessage' && Number(e.cooldown) > 0) {
    const key = 'soundboard.zuletzt.' + e.id;
    const zuletzt = Number(CPH.GetGlobalVar(key, false) || 0);
    if (Date.now() - zuletzt < Number(e.cooldown) * 1000) return true;
    CPH.SetGlobalVar(key, Date.now(), false);
  }
  CPH.WebsocketBroadcastJson(JSON.stringify({
    areadox: 'soundboard', id: e.id, name: e.name, sound: e.sound || '', bild: e.bild || '',
    dauer: Number(e.dauer) || 0, lautstaerke: e.lautstaerke == null ? 1 : Number(e.lautstaerke),
    groesse: Number(e.groesse) || 100, text: e.text || '', user: args.user || '',
  }));
  CPH.LogInfo('Soundboard: ' + e.name + (args.user ? ' (von ' + args.user + ')' : ''));
  return true;
}
