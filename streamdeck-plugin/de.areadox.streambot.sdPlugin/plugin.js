// Simulat-Streamer – Stream-Deck-Plugin
// Spricht über HTTP mit dem Simulat-Streamer (gleiche Anmeldung wie die Weboberfläche)
// und über WebSocket mit der Stream-Deck-App.
'use strict';

const WebSocket = require('ws');
const { EN, istEnglisch } = require('./sprache.js');
// das Manifest verlangt vier Stellen, die letzte ist immer 0
const VERSION = require('./manifest.json').Version.replace(/\.0$/, '');

// ---------- Start-Parameter der Stream-Deck-App ----------
const arg = name => {
  const i = process.argv.indexOf('-' + name);
  return i >= 0 ? process.argv[i + 1] : undefined;
};
const PORT = arg('port');
const PLUGIN_UUID = arg('pluginUUID');
const REGISTER = arg('registerEvent');
const INFO = arg('info');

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
  modul: 'de.areadox.streambot.modul',
  subathondial: 'de.areadox.streambot.subathondial',
  soundboarddial: 'de.areadox.streambot.soundboarddial',
  overlaydial: 'de.areadox.streambot.overlaydial',
};

let sd = null;
let global = { server: '', benutzer: '', passwort: '', sprache: '' };
const englisch = () => istEnglisch(INFO, global.sprache);
/** deutscher Text → Text in der eingestellten Sprache (unbekannte Texte bleiben, wie sie sind) */
const T = text => (englisch() && Object.hasOwn(EN, text) ? EN[text] : text);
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
/** Drehregler mit Auswahlliste: action → Liste vom Server (null = noch nicht geladen) */
const listen = {};
/** Drehregler: context → kurze Meldung {bis, text} nach dem Drücken */
const meldung = new Map();
/** Subathon-Stand vom Server ({bekannt, status, restMs …}) und wann er kam */
let subathon = null;
/** Subathon-Drehregler: context → noch nicht gesendete Schritte */
const subathonOffen = new Map();

// Titel, Zustand und Anzeige nur senden, wenn sie sich geändert haben (Anzeigen laufen jede Sekunde)
const zuletzt = new Map();
function geaendert(context, art, wert) {
  const k = context + '|' + art, t = JSON.stringify(wert);
  if (zuletzt.get(k) === t) return false;
  zuletzt.set(k, t);
  return true;
}
const titel = (context, title) => { if (geaendert(context, 't', title)) senden('setTitle', { context, payload: { title, target: 0 } }); };
const zustand = (context, state) => { if (geaendert(context, 's', state)) senden('setState', { context, payload: { state } }); };
const anzeige = (context, payload) => { if (geaendert(context, 'f', payload)) senden('setFeedback', { context, payload }); };
const vergessen = context => { for (const a of ['t', 's', 'f']) zuletzt.delete(context + '|' + a); };
const ok = context => senden('showOk', { context });
const alarm = context => senden('showAlert', { context });
const log = text => { senden('logMessage', { payload: { message: String(text) } }); };

// ---------- Simulat-Streamer ----------
function basis() {
  let s = String(global.server || '').trim().replace(/\/+$/, '');
  if (s && !/^https?:\/\//i.test(s)) s = 'http://' + s;
  return s;
}

async function server(pfad, body, methode) {
  const b = basis();
  if (!b) throw new Error(T('Server-Adresse fehlt (Taste anklicken → Einstellungen)'));
  const headers = { 'Content-Type': 'application/json', 'Accept-Language': englisch() ? 'en' : 'de' };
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
    if (r.status === 401) throw new Error(T('Benutzer oder Passwort falsch'));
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
    if (stoppBestaetigen.has(context)) return titel(context, T('nochmal\ndrücken'));
    if (!st) return titel(context, 'Multistream');
    if (st.fehlerText) { zustand(context, 0); return titel(context, T('kein Server')); }
    const live = st.eingang === 'live';
    zustand(context, live ? 1 : 0);
    titel(context, live ? 'LIVE\n' + dauer(st.seit) : st.eingang === 'test' ? T('Test läuft') : 'Start');
  } else if (t.action === A.test) {
    const an = st && st.eingang === 'test';
    zustand(context, an ? 1 : 0);
    titel(context, an ? T('Test\nbeenden') : 'Test');
  } else if (t.action === A.streaminfo) {
    titel(context, t.settings.beschriftung || kurz(t.settings.spiel || t.settings.titel, 20) || T('Titel'));
  } else if (t.action === A.soundboard) {
    titel(context, t.settings.titel || kurz(T(t.settings.eintragName), 18) || 'Sound');
  } else if (t.action === A.overlayaktion) {
    titel(context, t.settings.titel || kurz(T(t.settings.aktionName), 18) || 'Overlay');
  } else if (t.action === A.roulette) {
    titel(context, t.settings.titel || kurz(t.settings.radName, 18) || 'Roulette');
  } else if (DIALS[t.action]) {
    listeZeigen(context, t);
  } else if (t.action === A.subathondial) {
    subathonDialZeigen(context, t);
  } else if (t.action === A.modul) {
    if (stoppBestaetigen.has(context)) return titel(context, T('nochmal\ndrücken'));
    const name = t.settings.titel || kurz(T(t.settings.aktionName), 18) || T('Modul');
    if (t.settings.modul === 'subathon' && ['umschalten', 'start', 'pause'].includes(t.settings.aktion)) {
      const z = subathonText();
      zustand(context, subathon && subathon.status === 'running' ? 1 : 0);
      return titel(context, z ? name + '\n' + z : name);
    }
    titel(context, name);
  } else if (t.action === A.overlay) {
    const name = t.settings.titel || kurz(T(t.settings.pfadName), 14) || 'Overlay';
    const e = ebenen && ebenen.find(x => x.pfad === t.settings.pfad);
    zustand(context, e && e.an ? 1 : 0);
    titel(context, !t.settings.pfad ? name : !ebenen ? name : !e ? name + '\n' + T('fehlt') : name + '\n' + T(e.an ? 'AN' : 'AUS'));
  }
}

/** alle sichtbaren Tasten neu beschriften (z. B. nach dem Wechsel der Sprache) */
function allesZeigen() {
  for (const c of tasten.keys()) tasteZeigen(c);
}

/** Version einmal je Server melden, damit er auf Updates hinweisen kann */
let gemeldetAn = null;
async function versionMelden() {
  const ziel = basis() + '|' + global.benutzer;
  if (!basis() || gemeldetAn === ziel) return;
  gemeldetAn = ziel;
  // Server gerade nicht erreichbar: beim nächsten Mal wieder versuchen
  try { await op('tools.melden', { tool: 'streamdeck-plugin', version: VERSION }); } catch { gemeldetAn = null; }
}
setInterval(versionMelden, 60000);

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

// ---------- Drehregler mit Auswahlliste (Stream Deck +) ----------
// Drehen wählt einen Eintrag (gespeichert in den Einstellungen), Drücken löst ihn aus,
// Antippen des Displays macht „tippen“ (sonst wie Drücken).
const DIALS = {
  [A.rouletterad]: {
    titel: 'Roulette', op: 'roulette.raeder', id: 'id', idFeld: 'radId', nameFeld: 'radName', alle: 15000, leer: 'kein Rad',
    druecken: async r => { const e = await op('roulette.drehen', { rad: r.id }); return T('dreht: ') + kurz((e && e.name) || r.name, 10); },
  },
  [A.soundboarddial]: {
    titel: 'Soundboard', op: 'soundboard.liste', id: 'id', idFeld: 'eintrag', nameFeld: 'eintragName', alle: 15000, leer: 'kein Eintrag',
    druecken: async r => { await op('soundboard.abspielen', { eintrag: r.id }); return '▶ ' + kurz(r.name, 12); },
    tippen: async () => { await op('module.aktion', { modul: 'soundboard', aktion: 'stop' }); return T('■ gestoppt'); },
  },
  [A.overlaydial]: {
    titel: 'Overlay', op: 'overlays.ebenen', id: 'pfad', idFeld: 'pfad', nameFeld: 'pfadName', alle: 2000, leer: 'keine Overlays',
    wert: r => kurz(T(r.name), 11) + ' · ' + T(r.an ? 'AN' : 'AUS'),
    druecken: async r => {
      const e = await op('overlays.schalten', { pfad: r.pfad });
      r.an = !!(e && e.an);
      return kurz(T(r.name), 10) + ' ' + T(r.an ? 'AN' : 'AUS');
    },
  },
};

function listenIndex(action, settings) {
  const l = listen[action], d = DIALS[action];
  if (!l || !l.length) return 0;
  const i = l.findIndex(r => r[d.id] === settings[d.idFeld]);
  return i < 0 ? 0 : i;
}

function listeZeigen(context, t) {
  const d = DIALS[t.action], l = listen[t.action];
  const m = meldung.get(context);
  if (m && m.bis > Date.now()) return anzeige(context, { title: d.titel, value: m.text });
  if (!l) return anzeige(context, { title: d.titel, value: kurz(T(t.settings[d.nameFeld]), 16) || '…' });
  if (!l.length) return anzeige(context, { title: d.titel, value: T(d.leer) });
  const i = listenIndex(t.action, t.settings), r = l[i];
  anzeige(context, { title: `${d.titel} ${i + 1}/${l.length}`, value: d.wert ? d.wert(r) : kurz(r.name, 16) });
}

async function listeHolen(action) {
  if (![...tasten.values()].some(t => t.action === action)) return;
  try { const l = await op(DIALS[action].op); listen[action] = Array.isArray(l) ? l : []; } catch (e) { log(DIALS[action].titel + ': ' + e.message); }
  for (const [c, t] of tasten) if (t.action === action) tasteZeigen(c);
}
for (const [action, d] of Object.entries(DIALS)) setInterval(() => listeHolen(action), d.alle);

async function listeWaehlen(context, ticks) {
  const t = tasten.get(context);
  if (!t) return;
  const d = DIALS[t.action];
  if (!listen[t.action]) await listeHolen(t.action);
  const l = listen[t.action];
  if (!l || !l.length) return tasteZeigen(context);
  const r = l[(((listenIndex(t.action, t.settings) + ticks) % l.length) + l.length) % l.length];
  t.settings = Object.assign({}, t.settings, { [d.idFeld]: r[d.id], [d.nameFeld]: r.name });
  senden('setSettings', { context, payload: t.settings });
  meldung.delete(context);
  tasteZeigen(context);
}

async function listeAusloesen(context, getippt) {
  const t = tasten.get(context);
  if (!t) return;
  const d = DIALS[t.action];
  try {
    if (!listen[t.action]) await listeHolen(t.action);
    const l = listen[t.action];
    const r = l && l[listenIndex(t.action, t.settings)];
    if (!r && !(getippt && d.tippen)) throw new Error(T(d.leer));
    const text = await (getippt && d.tippen ? d.tippen(r) : d.druecken(r));
    meldung.set(context, { bis: Date.now() + 2500, text });
    tasteZeigen(context);
    setTimeout(() => tasteZeigen(context), 2600);
  } catch (e) {
    log(d.titel + ': ' + e.message);
    alarm(context);
  }
}

// ---------- Subathon ----------
/** Dauer in ms: „5m“, „1h30m“, „90s“, „1:30:00“, „10“ (= Minuten) */
function dauerMs(text) {
  const t = String(text || '').trim().toLowerCase().replace(/\s+/g, '').replace(/,/g, '.');
  if (!t) return null;
  if (t.includes(':')) {
    const teile = t.split(':').map(Number);
    return teile.some(isNaN) ? null : teile.reduce((a, x) => a * 60 + x, 0) * 1000;
  }
  if (/^\d+(\.\d+)?$/.test(t)) return Math.round(Number(t) * 60000);
  const F = { d: 86400000, h: 3600000, m: 60000, s: 1000 };
  let summe = 0, rest = t.replace(/(\d+(?:\.\d+)?)([dhms])/g, (_, z, e) => { summe += Number(z) * F[e]; return ''; });
  return rest ? null : Math.round(summe);
}
function zeitText(ms) {
  let s = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(s / 3600); s %= 3600;
  const m = Math.floor(s / 60); s %= 60;
  return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(s).padStart(2, '0');
}
function subathonText() {
  if (!subathon) return '';
  if (!subathon.bekannt) return T('kein Timer');
  const rest = subathon.status === 'running' ? subathon.restMs - (Date.now() - subathon.geholt) : subathon.restMs;
  const zeichen = { running: '▶ ', paused: '❚❚ ', ended: '✓ ', idle: '' }[subathon.status] || '';
  return zeichen + zeitText(rest);
}
function subathonDialZeigen(context, t) {
  const m = meldung.get(context);
  const offen = subathonOffen.get(context);
  const schritt = dauerMs(t.settings.schritt || '1m') || 60000;
  const titelText = 'Subathon' + (subathon && subathon.multiplikator > 1 ? ' x' + subathon.multiplikator : '');
  if (offen && offen.ticks) {
    const ms = offen.ticks * schritt;
    return anzeige(context, { title: titelText, value: (ms > 0 ? '+' : '−') + zeitText(Math.abs(ms)) });
  }
  if (m && m.bis > Date.now()) return anzeige(context, { title: titelText, value: m.text });
  anzeige(context, { title: titelText, value: subathonText() || '…' });
}
function subathonSichtbar() {
  return [...tasten.values()].some(t => t.action === A.subathondial || (t.action === A.modul && t.settings.modul === 'subathon'));
}
async function subathonHolen() {
  if (!subathonSichtbar()) return;
  try { subathon = Object.assign(await op('subathon.stand'), { geholt: Date.now() }); } catch (e) { subathon = null; }
  subathonAnzeigen();
}
function subathonAnzeigen() {
  for (const [c, t] of tasten) if (t.action === A.subathondial || (t.action === A.modul && t.settings.modul === 'subathon')) tasteZeigen(c);
}
setInterval(subathonHolen, 3000);
setInterval(() => { if (subathonSichtbar() && subathon && subathon.status === 'running') subathonAnzeigen(); }, 1000);

// Drehen sammelt Schritte und schickt sie nach einer kurzen Pause gemeinsam
function subathonDrehen(context, ticks) {
  const t = tasten.get(context);
  if (!t) return;
  const o = subathonOffen.get(context) || { ticks: 0 };
  o.ticks += ticks;
  clearTimeout(o.timer);
  o.timer = setTimeout(async () => {
    subathonOffen.delete(context);
    const ms = o.ticks * (dauerMs(t.settings.schritt || '1m') || 60000);
    if (!ms) return tasteZeigen(context);
    try {
      await op('module.aktion', { modul: 'subathon', aktion: ms > 0 ? 'plus' : 'minus', wert: Math.abs(ms) / 1000 + 's' });
      meldung.set(context, { bis: Date.now() + 1500, text: (ms > 0 ? '+' : '−') + zeitText(Math.abs(ms)) + ' ✓' });
      setTimeout(subathonHolen, 600);
    } catch (e) { log('Subathon: ' + e.message); alarm(context); }
    tasteZeigen(context);
  }, 700);
  subathonOffen.set(context, o);
  tasteZeigen(context);
}
async function subathonUmschalten(context) {
  try {
    await op('module.aktion', { modul: 'subathon', aktion: 'umschalten' });
    setTimeout(subathonHolen, 600);
  } catch (e) { log('Subathon: ' + e.message); alarm(context); }
}

async function gedrueckt(context, action, settings) {
  try {
    if (action === A.action) {
      if (!settings.actionId) throw new Error(T('Keine Action gewählt'));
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
      else if (st.eingang === 'live') throw new Error(T('Multistream läuft schon richtig'));
      else await op('multistream.start', { test: true });
      ok(context);
    } else if (action === A.streaminfo) {
      const info = await op('streaminfo.get');
      // ohne „plattformen“ nimmt der Server Twitch und die eingeschalteten Ziele
      const neu = {
        titel: settings.titel !== undefined && settings.titel !== '' ? settings.titel : info.titel,
        spiel: settings.spiel !== undefined && settings.spiel !== '' ? settings.spiel : info.spiel,
        tags: settings.tags !== undefined && settings.tags !== '' ? settings.tags : (info.tags || []).join(', '),
      };
      const r = await op('streaminfo.setzen', neu);
      const fehler = Object.entries(r || {}).filter(([, v]) => !String(v).startsWith('ok') && !/beim Start|stream starts/.test(String(v)));
      if (fehler.length) { log('Streaminfo: ' + JSON.stringify(r)); alarm(context); } else ok(context);
    } else if (action === A.soundboard) {
      if (!settings.eintrag) throw new Error(T('Kein Soundboard-Eintrag gewählt'));
      if (settings.eintrag === '__zufall') await op('module.aktion', { modul: 'soundboard', aktion: 'zufall' });
      else await op('soundboard.abspielen', { eintrag: settings.eintrag });
      ok(context);
    } else if (action === A.overlayaktion) {
      if (!settings.aktion) throw new Error(T('Keine Overlay-Aktion gewählt'));
      await op('overlays.aktion', { aktion: settings.aktion });
      ok(context);
    } else if (action === A.modul) {
      if (!settings.modul || !settings.aktion) throw new Error(T('Kein Modul oder keine Aktion gewählt'));
      // Zurücksetzen braucht einen zweiten Druck innerhalb von 3 Sekunden
      if (settings.aktion === 'reset' && !stoppBestaetigen.has(context)) {
        stoppBestaetigen.set(context, Date.now());
        tasteZeigen(context);
        setTimeout(() => { stoppBestaetigen.delete(context); tasteZeigen(context); }, 3000);
        return;
      }
      stoppBestaetigen.delete(context);
      await op('module.aktion', { modul: settings.modul, aktion: settings.aktion, wert: settings.wert || '' });
      ok(context);
      if (settings.modul === 'subathon') setTimeout(subathonHolen, 600);
    } else if (action === A.roulette) {
      await op('roulette.drehen', { rad: settings.rad || '' });
      ok(context);
    } else if (action === A.overlay) {
      if (!settings.pfad) throw new Error(T('Kein Overlay gewählt'));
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
    global = { server: p.server || '', benutzer: p.benutzer || '', passwort: p.passwort == null ? global.passwort : p.passwort, sprache: p.sprache || '' };
    senden('setGlobalSettings', { context: PLUGIN_UUID, payload: global });
    letzterStatus = null;
    statusHolen();
    allesZeigen();
  }
  if (p.art === 'global' || p.art === 'pruefen') {
    try {
      const me = await server('/api/me');
      anPi(action, context, { art: 'verbindung', ok: true, text: T('Verbunden') + (me && me.name ? T(' als ') + me.name : '') });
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
    anPi(action, context, { art: 'global', server: global.server, benutzer: global.benutzer, passwortGesetzt: !!global.passwort, sprache: global.sprache || '' });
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
        global = Object.assign({ server: '', benutzer: '', passwort: '', sprache: '' }, payload && payload.settings);
        versionMelden();
        statusHolen();
        allesZeigen();
        break;
      case 'willAppear':
        vergessen(context);
        tasten.set(context, { action, settings });
        tasteZeigen(context);
        statusHolen();
        if (action === A.overlay) ebenenHolen();
        if (DIALS[action]) listeHolen(action);
        if (subathonSichtbar()) subathonHolen();
        break;
      case 'willDisappear':
        tasten.delete(context);
        vergessen(context);
        break;
      case 'didReceiveSettings':
        if (tasten.has(context)) tasten.get(context).settings = settings;
        tasteZeigen(context);
        break;
      case 'keyDown':
        // Die Stream-Deck-App schaltet bei Tasten mit zwei Zuständen selbst um: Zustand neu senden
        zuletzt.delete(context + '|s');
        gedrueckt(context, action, settings);
        break;
      case 'dialRotate':
        if (action === A.subathondial) subathonDrehen(context, (payload && payload.ticks) || 0);
        else if (DIALS[action]) listeWaehlen(context, (payload && payload.ticks) || 0);
        break;
      case 'dialDown':
      case 'touchTap':
        if (action === A.subathondial) subathonUmschalten(context);
        else if (DIALS[action]) listeAusloesen(context, event === 'touchTap');
        break;
      case 'keyUp':
        // nach dem automatischen Umschalten den richtigen Zustand wiederherstellen
        zuletzt.delete(context + '|s');
        setTimeout(() => tasteZeigen(context), 50);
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
module.exports = { basis, dauer, dauerMs, zeitText, kurz, T, setGlobal: g => { global = g; }, server, op };
