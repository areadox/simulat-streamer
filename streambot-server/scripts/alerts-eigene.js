// Action „Alerts Eigene“ für das Alert-Overlay: spielt selbst angelegte Alerts ab.
// Eigene Alerts legst du auf der Einstellseite des Alert-Overlays mit „+ Eigener Alert“ an.
// Sie stehen in alerts.json als eigen_<id> mit einem Auslöser:
//   befehl       – Chatbefehl, z. B. !hallo
//   belohnung    – Kanalpunkte-Belohnung (Titel)
//   erste_alle   – erste Nachricht von irgendwem im Stream
//   (VIPs, Mods, Abos und einzelne Zuschauer begrüßt das VIP-Overlay mit der Action „VIP Begrüßung“)
//
// Trigger: Twitch.ChatMessage, YouTube.Message, Kick.ChatMessage (nur Nachrichten mit !), Twitch.RewardRedemption, Twitch.FirstWord
// Schritt „Overlay-Aktion“ → „Eigener Alert“: Argument alertEigen=<Schlüssel>, dann genau dieser Alert, ohne Abklingzeit.
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ORDNER = 'alert-overlay';
const ALS_BOT = true;   // Chatnachricht über das Bot-Konto (falls verbunden)

// Chatnachrichten von Twitch, YouTube und Kick
const CHAT = ['Twitch.ChatMessage', 'YouTube.Message', 'Kick.ChatMessage'];

const arg = n => (args[n] === undefined || args[n] === null ? '' : String(args[n]));
const wahr = n => arg(n).toLowerCase() === 'true';

function eigeneAlerts() {
  const text = CPH.ReadFile(ORDNER + '/alerts.json');
  if (!text) return [];
  try {
    const alerts = JSON.parse(text).alerts || {};
    return Object.keys(alerts)
      .filter(k => /^eigen_[a-z0-9_-]+$/.test(k) && alerts[k] && alerts[k].aktiv !== false)
      .map(k => Object.assign({ key: k }, alerts[k]));
  } catch (e) {
    CPH.LogWarn('Alerts Eigene: alerts.json ist kaputt: ' + e.message);
    return [];
  }
}

const klein = s => String(s || '').trim().toLowerCase();
const ohneAusrufe = s => klein(s).replace(/^!/, '');

// Passt der Auslöser zum Ereignis? Gibt den Text für {nachricht} zurück, sonst null.
function passt(a, quelle) {
  const aus = a.ausloeser || {};
  const art = aus.art || '';
  if (CHAT.includes(quelle) && art === 'befehl') {
    const teile = arg('message').trim().split(/\s+/);
    if (!teile[0].startsWith('!') || ohneAusrufe(teile[0]) !== ohneAusrufe(aus.wert) || !ohneAusrufe(aus.wert)) return null;
    return teile.slice(1).join(' ');
  }
  if (quelle === 'Twitch.RewardRedemption' && art === 'belohnung') {
    const w = klein(aus.wert);
    if (!w || (w !== klein(arg('rewardName')) && w !== klein(arg('rewardId')))) return null;
    return arg('rawInput');
  }
  if (quelle === 'Twitch.FirstWord' && art === 'erste_alle') {
    if (wahr('isBroadcaster')) return null;   // dich selbst nicht begrüßen
    return arg('message');
  }
  return null;
}

// Abklingzeit pro eigenem Alert (Sekunden, 0 = keine)
function abgekuehlt(a) {
  const s = Number(a.abklingzeit) || 0;
  if (s <= 0) return true;
  const name = 'alertEigenZuletzt_' + a.key;
  const zuletzt = Number(CPH.GetGlobalVar(name, false)) || 0;
  if (Date.now() - zuletzt < s * 1000) return false;
  CPH.SetGlobalVar(name, Date.now(), false);
  return true;
}

function profilbild(login) {
  if (arg('userAvatar').startsWith('https://')) return arg('userAvatar');   // YouTube und Kick schicken es mit
  if (!login || login.includes('@')) return '';
  try {
    const info = CPH.TwitchGetExtendedUserInfoByLogin(login);
    const url = info && (info.ProfileImageUrl || info.profileImageUrl);
    return typeof url === 'string' && url.startsWith('https://') ? url : '';
  } catch (e) {
    CPH.LogWarn('Alerts Eigene: Profilbild von ' + login + ' nicht gefunden: ' + e.message);
    return '';
  }
}

function execute() {
  const quelle = arg('__source');
  const liste = eigeneAlerts();
  if (!liste.length) return true;

  const name = arg('user') || arg('userName') || 'Unbekannt';
  const login = klein(arg('userName'));
  let bild = null;   // nur einmal holen, auch wenn mehrere Alerts passen

  const direkt = arg('alertEigen');
  for (const a of liste) {
    const nachricht = direkt ? (a.key === direkt ? arg('rawInput') : null) : passt(a, quelle);
    if (nachricht === null || (!direkt && !abgekuehlt(a))) continue;
    const mitBild = a.avatar || (a.stil === 'baukasten' && ((a.baukasten || {}).ebenen || []).some(e => e && e.quelle === 'avatar'));
    if (mitBild && bild === null) bild = profilbild(login);
    const t = { areadox: 'alert', type: a.key, user: name, nachricht: nachricht.slice(0, 200) };
    if (mitBild && bild) t.bild = bild;
    CPH.WebsocketBroadcastJson(JSON.stringify(t));

    const chat = String(a.chat || '').trim();
    if (chat) CPH.SendMessage(chat.split('{name}').join(name).split('{nachricht}').join(nachricht), ALS_BOT);
  }
  return true;
}
