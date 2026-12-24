// Action „VIP Begrüßung“ für das VIP-Overlay (vip-overlay/vip.html).
// Begrüßt VIPs bei ihrer ersten Chatnachricht im Stream: Karte mit Profilbild im Overlay
// und auf Wunsch eine Chatnachricht. Einstellungen kommen aus vip-overlay/einstellungen.json
// (im Simulat-Streamer unter Overlays → VIP → Einstellungen).
//
// Trigger: Twitch.FirstWord
// Zum Testen per Hand: Action mit dem Argument vipLogin=<loginname> ausführen.
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ORDNER = 'vip-overlay';
const SHOUTOUT_LISTE = 'shoutout-overlay/bekannte.json';   // wer dort steht, bekommt schon den Shoutout
const ALS_BOT = true;   // Chatnachricht über das Bot-Konto (falls verbunden)

const arg = n => (args[n] === undefined || args[n] === null ? '' : String(args[n]));
const wahr = n => arg(n).toLowerCase() === 'true';

function einstellungen() {
  const std = { wer: 'vip', chat: '', zusaetzlich: [] };
  try {
    const text = CPH.ReadFile(ORDNER + '/einstellungen.json');
    return Object.assign(std, text ? JSON.parse(text) : {});
  } catch (e) {
    CPH.LogWarn('VIP Begrüßung: einstellungen.json ist kaputt: ' + e.message);
    return std;
  }
}

// Wer wird begrüßt? vip | vip_mod | vip_mod_abo
function zaehlt(e, login) {
  const extra = (Array.isArray(e.zusaetzlich) ? e.zusaetzlich : String(e.zusaetzlich || '').split(/[\s,;]+/))
    .map(n => String(n).trim().replace(/^@/, '').toLowerCase()).filter(Boolean);
  if (extra.includes(login)) return true;
  if (wahr('isVip')) return true;
  if ((e.wer === 'vip_mod' || e.wer === 'vip_mod_abo') && wahr('isModerator')) return true;
  if (e.wer === 'vip_mod_abo' && wahr('isSubscribed')) return true;
  return false;
}

// Streamer auf deiner Shoutout-Liste bekommen beim ersten Chatten schon die Shoutout-Karte
function hatShoutout(login) {
  try {
    if (!CPH.FileExists(SHOUTOUT_LISTE)) return false;
    const liste = JSON.parse(CPH.ReadFile(SHOUTOUT_LISTE) || '{}');
    return Object.keys(liste).some(k => k.toLowerCase() === login);
  } catch (e) { return false; }
}

function profil(login) {
  try {
    const info = CPH.TwitchGetExtendedUserInfoByLogin(login);
    const url = info && (info.ProfileImageUrl || info.profileImageUrl);
    return {
      name: (info && (info.UserName || info.userName || info.DisplayName)) || '',
      avatar: typeof url === 'string' && url.startsWith('https://') ? url : '',
    };
  } catch (e) {
    CPH.LogWarn('VIP Begrüßung: Profil von ' + login + ' nicht gefunden: ' + e.message);
    return { name: '', avatar: '' };
  }
}

function execute() {
  const e = einstellungen();
  const test = arg('vipLogin') !== '';
  const login = (test ? arg('vipLogin') : arg('userName')).trim().replace(/^@/, '').toLowerCase();
  if (!login) return true;
  if (!test) {
    if (wahr('isBroadcaster')) return true;   // dich selbst nicht begrüßen
    if (!zaehlt(e, login)) return true;
    if (hatShoutout(login)) return true;
  }
  const p = profil(login);
  const name = (test ? '' : arg('user')) || p.name || login;
  CPH.WebsocketBroadcastJson(JSON.stringify({
    areadox: 'vip', login, name, avatar: p.avatar, nachricht: test ? '' : arg('message').slice(0, 200), test,
  }));
  const chat = String(e.chat || '').trim();
  if (chat && !test) CPH.SendMessage(chat.split('{name}').join(name), ALS_BOT);
  return true;
}
