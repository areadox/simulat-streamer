// Streambot – Stream-Deck-Plugin
// Spricht über HTTP mit dem Streambot-Server (gleiche Anmeldung wie die Weboberfläche)
// und über WebSocket mit der Stream-Deck-App.
'use strict';

const WebSocket = require('ws');

// ---------- Start-Parameter der Stream-Deck-App ----------
const arg = name => {
  const i = process.argv.indexOf('-' + name);
  return i >= 0 ? process.argv[i + 1] : undefined;
};
const PORT = arg('port');
const PLUGIN_UUID = arg('pluginUUID');
const REGISTER = arg('registerEvent');

const A = {
  action: 'de.areadox.streambot.action',
  multistream: 'de.areadox.streambot.multistream',
  test: 'de.areadox.streambot.test',
  streaminfo: 'de.areadox.streambot.streaminfo',
  soundboard: 'de.areadox.streambot.soundboard',
  overlay: 'de.areadox.streambot.overlay',
  overlayaktion: 'de.areadox.streambot.overlayaktion',
  roulette: 'de.areadox.streambot.roulette',
  rouletterad: 'de.areadox.streambot.rouletterad',
};

let sd = null;
let global = { server: '', benutzer: '', passwort: '' };
/** sichtbare Tasten: context → { action, settings } */
const tasten = new Map();
/** Multistream-Stopp braucht einen zweiten Druck: context → Zeitpunkt des ersten */
const stoppBestaetigen = new Map();
let letzterStatus = null;
/** Overlay-Ebenen (pfad → an), alle 2 Sekunden neu, solange eine Overlay-Taste sichtbar ist */
let ebenen = null;

function senden(event, extra) {
  if (sd && sd.readyState === WebSocket.OPEN) sd.send(JSON.stringify(Object.assign({ event }, extra)));
}
/** Roulette-Räder [{id, name}] für den Drehregler, alle 15 Sekunden neu */
let raeder = null;
/** Drehregler: context → Zeitpunkt, bis zu dem „dreht …“ angezeigt wird */
const radMeldung = new Map();

const titel = (context, title) => senden('setTitle', { context, payload: { title, target: 0 } });
const zustand = (context, state) => senden('setState', { context, payload: { state } });
const anzeige = (context, payload) => senden('setFeedback', { context, payload });
const ok = context => senden('showOk', { context });
const alarm = context => senden('showAlert', { context });
const log = text => { senden('logMessage', { payload: { message: String(text) } }); };

// ---------- Streambot-Server ----------
function basis() {
  let s = String(global.server || '').trim().replace(/\/+$/, '');
  if (s && !/^https?:\/\//i.test(s)) s = 'http://' + s;
  return s;
}

async function server(pfad, body, methode) {
  const b = basis();
  if (!b) throw new Error('Server-Adresse fehlt (Taste anklicken → Einstellungen)');
  const headers = { 'Content-Type': 'application/json' };
  if (global.benutzer || global.passwort)
    headers.Authorization = 'Basic ' + Buffer.from(`${global.benutzer}:${global.passwort}`).toString('base64');
  const steuerung = new AbortController();
  const zeit = setTimeout(() => steuerung.abort(), 10000);
  try {
    const r = await fetch(b + pfad, {
      method: methode || (body === undefined ? 'GET' : 'POST'),
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: steuerung.signal,
    });
    const text = await r.text();
    let daten = null;
    try { daten = text ? JSON.parse(text) : null; } catch { daten = text; }
    if (r.status === 401) throw new Error('Benutzer oder Passwort falsch');
    if (!r.ok) throw new Error((daten && (daten.error || daten.message)) || `HTTP ${r.status}`);
    return daten;
  } finally {
    clearTimeout(zeit);
  }
}
const op = (name, body) => server('/api/ops/' + encodeURIComponent(name), body || {});

// ---------- Tasten ----------
function dauer(seit) {
  if (!seit) return '';
  let s = Math.max(0, Math.floor((Date.now() - new Date(seit).getTime()) / 1000));
  const h = Math.floor(s / 3600); s %= 3600;
  const m = Math.floor(s / 60); s %= 60;
  return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(s).padStart(2, '0');
}

function kurz(text, n) {
  text = String(text || '');
  return text.length > n ? text.slice(0, n - 1) + '…' : text;
}

function tasteZeigen(context) {
  const t = tasten.get(context);
  if (!t) return;
  const st = letzterStatus;
  if (t.action === A.action) {
    titel(context, t.settings.titel || kurz(t.settings.actionName, 18) || '');
  } else if (t.action === A.multistream) {
    if (stoppBestaetigen.has(context)) return titel(context, 'nochmal\ndrücken');
    if (!st) return titel(context, 'Multistream');
    if (st.fehlerText) { zustand(context, 0); return titel(context, 'kein Server'); }
    const live = st.eingang === 'live';
    zustand(context, live ? 1 : 0);
    titel(context, live ? 'LIVE\n' + dauer(st.seit) : st.eingang === 'test' ? 'Test läuft' : 'Start');
  } else if (t.action === A.test) {
    const an = st && st.eingang === 'test';
    zustand(context, an ? 1 : 0);
    titel(context, an ? 'Test\nbeenden' : 'Test');
  } else if (t.action === A.streaminfo) {
    titel(context, t.settings.beschriftung || kurz(t.settings.spiel || t.settings.titel, 20) || 'Titel');
  } else if (t.action === A.soundboard) {
    titel(context, t.settings.titel || kurz(t.settings.eintragName, 18) || 'Sound');
  } else if (t.action === A.overlayaktion) {
    titel(context, t.settings.titel || kurz(t.settings.aktionName, 18) || 'Overlay');
  } else if (t.action === A.roulette) {
    titel(context, t.settings.titel || kurz(t.settings.radName, 18) || 'Roulette');
  } else if (t.action === A.rouletterad) {
    const m = radMeldung.get(context);
    if (m && m.bis > Date.now()) return anzeige(context, { title: 'Roulette', value: m.text });
    const i = radIndex(t.settings);
    if (!raeder) return anzeige(context, { title: 'Roulette', value: t.settings.radName || '…' });
    if (!raeder.length) return anzeige(context, { title: 'Roulette', value: 'kein Rad' });
    anzeige(context, { title: `Roulette ${i + 1}/${raeder.length}`, value: kurz(raeder[i].name, 16) });
  } else if (t.action === A.overlay) {
    const name = t.settings.titel || kurz(t.settings.pfadName, 14) || 'Overlay';
    const e = ebenen && ebenen.find(x => x.pfad === t.settings.pfad);
    zustand(context, e && e.an ? 1 : 0);
    titel(context, !t.settings.pfad ? name : !ebenen ? name : !e ? name + '\nfehlt' : name + '\n' + (e.an ? 'AN' : 'AUS'));
  }
}

async function statusHolen() {
  const braucht = [...tasten.values()].some(t => t.action === A.multistream || t.action === A.test);
  if (!braucht) return;
  try {
    letzterStatus = await op('multistream.status');
  } catch (e) {
    letzterStatus = { fehlerText: e.message };
  }
  for (const [c, t] of tasten) if (t.action === A.multistream || t.action === A.test) tasteZeigen(c);
}
setInterval(statusHolen, 2000);

async function ebenenHolen() {
  if (![...tasten.values()].some(t => t.action === A.overlay)) return;
  try { ebenen = await op('overlays.ebenen'); } catch { ebenen = null; }
  for (const [c, t] of tasten) if (t.action === A.overlay) tasteZeigen(c);
}
setInterval(ebenenHolen, 2000);

/** Position des gewählten Rads in der Liste (über die ID, sonst das erste) */
function radIndex(settings) {
  if (!raeder || !raeder.length) return 0;
  const i = raeder.findIndex(r => r.id === settings.radId);
  return i < 0 ? 0 : i;
}

async function raederHolen() {
  if (![...tasten.values()].some(t => t.action === A.rouletterad)) return;
  try { raeder = await op('roulette.raeder'); } catch (e) { log('Roulette: ' + e.message); }
  for (const [c, t] of tasten) if (t.action === A.rouletterad) tasteZeigen(c);
}
setInterval(raederHolen, 15000);

// Drehregler: Rad wählen; die Wahl wird in den Tasten-Einstellungen gespeichert
async function radWaehlen(context, ticks) {
  const t = tasten.get(context);
  if (!t) return;
  if (!raeder) await raederHolen();
  if (!raeder || !raeder.length) return tasteZeigen(context);
  const n = raeder.length;
  const r = raeder[(((radIndex(t.settings) + ticks) % n) + n) % n];
  t.settings = Object.assign({}, t.settings, { radId: r.id, radName: r.name });
  senden('setSettings', { context, payload: t.settings });
  radMeldung.delete(context);
  tasteZeigen(context);
}

async function radDrehen(context) {
  const t = tasten.get(context);
  if (!t) return;
  try {
    if (!raeder) await raederHolen();
    const r = raeder && raeder[radIndex(t.settings)];
    const erg = await op('roulette.drehen', { rad: r ? r.id : (t.settings.radId || '') });
    radMeldung.set(context, { bis: Date.now() + 3000, text: 'dreht: ' + kurz(erg && erg.name || '', 10) });
    tasteZeigen(context);
    setTimeout(() => tasteZeigen(context), 3100);
  } catch (e) {
    log('Roulette: ' + e.message);
    alarm(context);
  }
}

async function gedrueckt(context, action, settings) {
  try {
    if (action === A.action) {
      if (!settings.actionId) throw new Error('Keine Action gewählt');
      await server('/api/actions/' + encodeURIComponent(settings.actionId) + '/run', { args: { __source: 'StreamDeck' }, wait: false });
      ok(context);
    } else if (action === A.multistream) {
      const st = await op('multistream.status');
      if (st.eingang === 'live') {
        // Stoppen nur mit zweitem Druck innerhalb von 3 Sekunden
        if (!stoppBestaetigen.has(context)) {
          stoppBestaetigen.set(context, Date.now());
          tasteZeigen(context);
          setTimeout(() => { stoppBestaetigen.delete(context); tasteZeigen(context); }, 3000);
          return;
        }
        stoppBestaetigen.delete(context);
        await op('multistream.stop');
      } else {
        await op('multistream.start');
      }
      ok(context);
    } else if (action === A.test) {
      const st = await op('multistream.status');
      if (st.eingang === 'test') await op('multistream.stop');
      else if (st.eingang === 'live') throw new Error('Multistream läuft schon richtig');
      else await op('multistream.start', { test: true });
      ok(context);
    } else if (action === A.streaminfo) {
      const info = await op('streaminfo.get');
      const plattformen = ['twitch'];
      if (info && info.youtube && info.youtube.verbunden) plattformen.push('youtube');
      if (info && info.kick && info.kick.verbunden) plattformen.push('kick');
      const neu = {
        titel: settings.titel !== undefined && settings.titel !== '' ? settings.titel : info.titel,
        spiel: settings.spiel !== undefined && settings.spiel !== '' ? settings.spiel : info.spiel,
        tags: settings.tags !== undefined && settings.tags !== '' ? settings.tags : (info.tags || []).join(', '),
        plattformen,
      };
      const r = await op('streaminfo.setzen', neu);
      const fehler = Object.entries(r || {}).filter(([, v]) => !String(v).startsWith('ok') && !/beim Start/.test(String(v)));
      if (fehler.length) { log('Streaminfo: ' + JSON.stringify(r)); alarm(context); } else ok(context);
    } else if (action === A.soundboard) {
      if (!settings.eintrag) throw new Error('Kein Soundboard-Eintrag gewählt');
      await op('soundboard.abspielen', { eintrag: settings.eintrag });
      ok(context);
    } else if (action === A.overlayaktion) {
      if (!settings.aktion) throw new Error('Keine Overlay-Aktion gewählt');
      await op('overlays.aktion', { aktion: settings.aktion });
      ok(context);
    } else if (action === A.roulette) {
      await op('roulette.drehen', { rad: settings.rad || '' });
      ok(context);
    } else if (action === A.overlay) {
      if (!settings.pfad) throw new Error('Kein Overlay gewählt');
      const modus = settings.modus || 'umschalten';
      await op('overlays.schalten', { pfad: settings.pfad, an: modus === 'an' ? true : modus === 'aus' ? false : undefined });
      await ebenenHolen();
    }
  } catch (e) {
    log(`Taste ${action}: ${e.message}`);
    alarm(context);
  }
  if (action === A.multistream || action === A.test) setTimeout(statusHolen, 800);
}

// ---------- Einstellungsseite (Property Inspector) ----------
async function anPi(action, context, payload) {
  senden('sendToPropertyInspector', { action, context, payload });
}

async function vonPi(action, context, p) {
  if (p.art === 'global') {
    // passwort null = unverändert lassen (die Seite kennt das gespeicherte Passwort nicht)
    global = { server: p.server || '', benutzer: p.benutzer || '', passwort: p.passwort == null ? global.passwort : p.passwort };
    senden('setGlobalSettings', { context: PLUGIN_UUID, payload: global });
    letzterStatus = null;
    statusHolen();
  }
  if (p.art === 'global' || p.art === 'pruefen') {
    try {
      const me = await server('/api/me');
      anPi(action, context, { art: 'verbindung', ok: true, text: 'Verbunden' + (me && me.name ? ' als ' + me.name : '') });
    } catch (e) {
      anPi(action, context, { art: 'verbindung', ok: false, text: e.message });
    }
  }
  if (p.art === 'actions') {
    try {
      const liste = await server('/api/actions');
      const actions = (Array.isArray(liste) ? liste : [])
        .map(a => ({ id: a.id, name: a.name, gruppe: a.group || '', an: a.enabled !== false }))
        .sort((a, b) => (a.gruppe + a.name).localeCompare(b.gruppe + b.name, 'de'));
      anPi(action, context, { art: 'actions', actions });
    } catch (e) {
      anPi(action, context, { art: 'actions', fehler: e.message, actions: [] });
    }
  }
  if (p.art === 'streaminfo') {
    try {
      const info = await op('streaminfo.get');
      anPi(action, context, { art: 'streaminfo', titel: info.titel, spiel: info.spiel, tags: (info.tags || []).join(', ') });
    } catch (e) {
      anPi(action, context, { art: 'streaminfo', fehler: e.message });
    }
  }
  // Auswahllisten für die Einstellungsseiten: soundboard.liste, overlays.ebenen, overlays.aktionen
  if (p.art === 'liste') {
    try {
      const l = await op(p.op);
      anPi(action, context, { art: 'liste', op: p.op, liste: Array.isArray(l) ? l : [] });
    } catch (e) {
      anPi(action, context, { art: 'liste', op: p.op, liste: [], fehler: e.message });
    }
  }
  if (p.art === 'globalHolen') {
    anPi(action, context, { art: 'global', server: global.server, benutzer: global.benutzer, passwortGesetzt: !!global.passwort });
  }
}

// ---------- Verbindung zur Stream-Deck-App ----------
function verbinden() {
  sd = new WebSocket('ws://127.0.0.1:' + PORT);
  sd.on('open', () => {
    senden(REGISTER, { uuid: PLUGIN_UUID });
    senden('getGlobalSettings', { context: PLUGIN_UUID });
  });
  sd.on('message', raw => {
    let m;
    try { m = JSON.parse(raw); } catch { return; }
    const { event, action, context, payload } = m;
    const settings = (payload && payload.settings) || {};
    switch (event) {
      case 'didReceiveGlobalSettings':
        global = Object.assign({ server: '', benutzer: '', passwort: '' }, payload && payload.settings);
        statusHolen();
        break;
      case 'willAppear':
        tasten.set(context, { action, settings });
        tasteZeigen(context);
        statusHolen();
        if (action === A.overlay) ebenenHolen();
        if (action === A.rouletterad) raederHolen();
        break;
      case 'willDisappear':
        tasten.delete(context);
        break;
      case 'didReceiveSettings':
        if (tasten.has(context)) tasten.get(context).settings = settings;
        tasteZeigen(context);
        break;
      case 'keyDown':
        gedrueckt(context, action, settings);
        break;
      case 'dialRotate':
        radWaehlen(context, (payload && payload.ticks) || 0);
        break;
      case 'dialDown':
      case 'touchTap':
        radDrehen(context);
        break;
      case 'sendToPlugin':
        vonPi(action, context, payload || {});
        break;
      default:
        break;
    }
  });
  sd.on('close', () => process.exit(0));
  sd.on('error', e => console.error(e));
}

if (require.main === module) verbinden();
module.exports = { basis, dauer, kurz, setGlobal: g => { global = g; }, server, op };
