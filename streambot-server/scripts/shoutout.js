// Action „Shoutout“ für das Shoutout-Overlay.
//
// Trigger: Command.Triggered (Befehl „Shoutout“ mit !so / !shoutout), Twitch.FirstWord, Twitch.Raid
// Das Overlay ruft die Action selbst noch einmal auf (soModus), sobald die Karte erscheint.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

// ===== Bekannte Streamer: Login-Name -> eigener Text ("" = kein Text) =====
// Bequemer: in der Weboberfläche unter Overlays → shoutout-overlay → Einstellungen pflegen.
// Das landet in shoutout-overlay/bekannte.json und wird zusätzlich zu dieser Liste gelesen.
const BEKANNTE_DATEI = 'shoutout-overlay/bekannte.json';
const BEKANNTE = {
  // Beispiele – durch deine eigenen Freunde ersetzen:
  beispielkanal: 'Mein Lieblings-Streamer!',
  nochjemand: '',
};

// ===== Was soll passieren, wenn die Karte erscheint? =====
const CHAT_NACHRICHT = true;    // Nachricht mit Link in den Chat
const TWITCH_SHOUTOUT = true;   // offizieller Twitch-Shoutout

const arg = n => (args[n] === undefined || args[n] === null ? '' : String(args[n]));
try {
  if (CPH.FileExists(BEKANNTE_DATEI)) Object.assign(BEKANNTE, JSON.parse(CPH.ReadFile(BEKANNTE_DATEI) || '{}'));
} catch (e) { CPH.LogWarn(BEKANNTE_DATEI + ' nicht lesbar: ' + e.message); }
const bekannt = login => Object.keys(BEKANNTE).find(k => k.toLowerCase() === login);

function execute() {
  // 3) Rückmeldung vom Overlay: Karte ist gerade erschienen
  if ('soModus' in args) {
    const l = arg('soLogin'), n = arg('soName') || l, g = arg('soSpiel');
    if (!l.trim()) return false;
    if (CHAT_NACHRICHT) CPH.SendMessage(`Schaut unbedingt bei ${n} vorbei: https://twitch.tv/${l}${g.trim() ? ' – zuletzt gespielt: ' + g : ''}`);
    if (TWITCH_SHOUTOUT) {
      try { CPH.TwitchSendShoutoutByLogin(l); } catch (e) { CPH.LogWarn('Twitch-Shoutout: ' + e.message); }
    }
    return true;
  }

  // 1) und 2): Daten holen und ans Overlay schicken
  const istBefehl = 'command' in args;
  const istRaid = 'viewers' in args || ['TwitchRaid', 'Twitch.Raid'].includes(arg('__source'));
  let login = istBefehl ? arg('input0') : arg('userName');
  if (istBefehl && !login.trim()) {
    CPH.SendMessage('Benutzung: !so @streamername');
    return false;
  }
  login = login.trim().replace(/^@/, '').toLowerCase();
  if (!login) return false;

  // Automatischer Modus (First Words): nur für bekannte Streamer – Raider bekommen immer einen Shoutout
  if (!istBefehl && !istRaid && !bekannt(login)) return true;

  const info = CPH.TwitchGetExtendedUserInfoByLogin(login);
  if (!info) {
    if (istBefehl) CPH.SendMessage(`Streamer "${login}" wurde nicht gefunden.`);
    return false;
  }

  const key = bekannt(login);
  CPH.WebsocketBroadcastJson(JSON.stringify({
    typ: 'areadox-so',
    login: info.UserLogin,
    name: info.UserName,
    avatar: info.ProfileImageUrl,
    spiel: info.Game || '',
    notiz: key ? BEKANNTE[key] : '',
    // Das Overlay schickt beides zurück: So zählt eine Karte nur einmal, auch wenn es mehrfach offen ist
    nr: Date.now() + '-' + Math.random().toString(36).slice(2),
    ereignis: arg('__ereignis'),
  }));
  return true;
}
