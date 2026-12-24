// Action „Soundboard“ für das Soundboard-Overlay.
// Läuft bei jeder Chatnachricht und jeder Kanalpunkte-Einlösung. Passt ein Eintrag aus
// soundboard.json (Chatbefehl oder Belohnung), bekommt das Overlay Sound und Bild/GIF/Video.
// Einträge legst du im Simulat-Streamer im Tab „Soundboard“ an.
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ORDNER = 'soundboard-overlay';
const ALS_BOT = true;   // Chatnachricht über das Bot-Konto (falls verbunden)
// Chatnachrichten von Twitch, YouTube und Kick
const CHAT = ['Twitch.ChatMessage', 'YouTube.Message', 'Kick.ChatMessage'];
// Darstellung, die ans Overlay geht (Position, Animation, Textfarbe)
const DARSTELLUNG = ['position', 'animation', 'textfarbe'];

// Wer darf den Chatbefehl nutzen? alle | abo | vip | mod (höhere Rollen dürfen immer)
function darf(recht) {
  const ja = k => args[k] === true || args[k] === 'True' || args[k] === 'true';
  if (ja('isBroadcaster') || ja('isModerator')) return true;
  if (recht === 'mod') return false;
  if (recht === 'vip') return ja('isVip');
  if (recht === 'abo') return ja('isSubscribed') || ja('isVip');
  return true;
}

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
  if (CHAT.includes(args.triggerType)) {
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
  if (CHAT.includes(args.triggerType)) {
    if (!darf(e.recht || 'alle')) return true;
    const jetzt = Date.now();
    const key = 'soundboard.zuletzt.' + e.id;
    const keyNutzer = key + '.' + String(args.userId || args.userName || args.user || '');
    if (Number(e.cooldown) > 0 && jetzt - Number(CPH.GetGlobalVar(key, false) || 0) < Number(e.cooldown) * 1000) return true;
    if (Number(e.cooldownNutzer) > 0 && jetzt - Number(CPH.GetGlobalVar(keyNutzer, false) || 0) < Number(e.cooldownNutzer) * 1000) return true;
    CPH.SetGlobalVar(key, jetzt, false);
    if (Number(e.cooldownNutzer) > 0) CPH.SetGlobalVar(keyNutzer, jetzt, false);
  }
  const nachricht = {
    areadox: 'soundboard', id: e.id, name: e.name, sound: e.sound || '', bild: e.bild || '',
    dauer: Number(e.dauer) || 0, lautstaerke: e.lautstaerke == null ? 1 : Number(e.lautstaerke),
    groesse: Number(e.groesse) || 100, text: e.text || '', user: args.user || '',
  };
  for (const k of DARSTELLUNG) if (e[k]) nachricht[k] = e[k];
  CPH.WebsocketBroadcastJson(JSON.stringify(nachricht));
  if (e.chat) {
    try { CPH.SendMessage(String(e.chat).replace(/%user%/gi, String(args.user || '')).replace(/%name%/gi, e.name || ''), ALS_BOT); }
    catch (err) { CPH.LogWarn('Soundboard: Chatnachricht nicht möglich: ' + err.message); }
  }
  CPH.LogInfo('Soundboard: ' + e.name + (args.user ? ' (von ' + args.user + ')' : ''));
  return true;
}
