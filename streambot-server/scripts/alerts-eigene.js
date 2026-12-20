// Action „Alerts Eigene“ für das Alert-Overlay: spielt selbst angelegte Alerts ab.
// Eigene Alerts legst du auf der Einstellseite des Alert-Overlays mit „+ Eigener Alert“ an.
// Sie stehen in alerts.json als eigen_<id> mit einem Auslöser:
//   befehl       – Chatbefehl, z. B. !hallo
//   belohnung    – Kanalpunkte-Belohnung (Titel)
//   erste_vip    – erste Nachricht eines VIPs im Stream (VIP-Begrüßung)
//   erste_mod    – erste Nachricht eines Moderators im Stream
//   erste_abo    – erste Nachricht eines Abonnenten im Stream
//   erste_alle   – erste Nachricht von irgendwem im Stream
//   erste_nutzer – erste Nachricht bestimmter Zuschauer (Login-Namen mit Komma getrennt)
//
// Trigger: Twitch.ChatMessage (nur Nachrichten mit !), Twitch.RewardRedemption, Twitch.FirstWord
// ORDNER ist relativ zum Dateiordner des Servers.
// Copyright (C) 2026 areadox – GPL-3.0-or-later

const ORDNER = 'alert-overlay';
const ALS_BOT = true;   // Chatnachricht über das Bot-Konto (falls verbunden)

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
  if (quelle === 'Twitch.ChatMessage' && art === 'befehl') {
    const teile = arg('message').trim().split(/\s+/);
    if (!teile[0].startsWith('!') || ohneAusrufe(teile[0]) !== ohneAusrufe(aus.wert) || !ohneAusrufe(aus.wert)) return null;
    return teile.slice(1).join(' ');
  }
  if (quelle === 'Twitch.RewardRedemption' && art === 'belohnung') {
    const w = klein(aus.wert);
    if (!w || (w !== klein(arg('rewardName')) && w !== klein(arg('rewardId')))) return null;
    return arg('rawInput');
  }
  if (quelle === 'Twitch.FirstWord' && art.startsWith('erste_')) {
    if (wahr('isBroadcaster')) return null;   // dich selbst nicht begrüßen
    const ok = {
      erste_vip: wahr('isVip'),
      erste_mod: wahr('isModerator'),
      erste_abo: wahr('isSubscribed'),
      erste_alle: true,
      erste_nutzer: String(aus.wert || '').split(/[\s,;]+/).map(ohneAusrufe).filter(Boolean)
        .some(n => n.replace(/^@/, '') === klein(arg('userName'))),
    }[art];
    return ok ? arg('message') : null;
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
  if (!login) return '';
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

  for (const a of liste) {
    const nachricht = passt(a, quelle);
    if (nachricht === null || !abgekuehlt(a)) continue;
    if (a.avatar && bild === null) bild = profilbild(login);
    const t = { areadox: 'alert', type: a.key, user: name, nachricht: nachricht.slice(0, 200) };
    if (a.avatar && bild) t.bild = bild;
    CPH.WebsocketBroadcastJson(JSON.stringify(t));

    const chat = String(a.chat || '').trim();
    if (chat) CPH.SendMessage(chat.split('{name}').join(name).split('{nachricht}').join(nachricht), ALS_BOT);
  }
  return true;
}
