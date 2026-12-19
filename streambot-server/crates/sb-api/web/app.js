// Weboberfläche des Streambot-Servers – ohne Framework, ohne Build-Schritt.
'use strict';

const $ = s => document.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

async function api(method, path, body) {
  const r = await fetch('api/' + path, {
    method,
    headers: body !== undefined ? { 'Content-Type': 'application/json' } : {},
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  if (r.status === 204) return null;
  const text = await r.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = text; }
  if (!r.ok) throw new Error((data && data.error) || text || r.statusText);
  return data;
}
const op = (name, params) => api('POST', 'ops/' + encodeURIComponent(name), params || {});

let toastTimer;
function toast(text, fehler) {
  const t = $('#toast');
  t.textContent = text;
  t.className = 'zeigen' + (fehler ? ' fehler' : '');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.className = '', 3500);
}
const versuch = fn => async (...a) => { try { await fn(...a); } catch (e) { toast(e.message, true); } };

// ---------- Tabs ----------
document.querySelectorAll('#tabs button').forEach(b => b.onclick = () => {
  document.querySelectorAll('#tabs button, .tab').forEach(x => x.classList.remove('aktiv'));
  b.classList.add('aktiv');
  $('#' + b.dataset.tab).classList.add('aktiv');
  const f = laden[b.dataset.tab]; if (f) versuch(f)();
  location.hash = b.dataset.tab;
});

let status = { modules: {}, ops: [], events: {} };
let ich = null;

async function ladeIch() {
  ich = await api('GET', 'me');
  $('#ich').textContent = ich.openMode ? '' : `angemeldet als ${ich.display} (${ich.name})`;
  $('#tab-benutzer').hidden = !ich.admin;
  const f = $('#konto-form');
  f.display.value = ich.display;
  f.wsPassword.value = ich.wsPassword || '';
}

$('#konto-form').onsubmit = versuch(async e => {
  e.preventDefault();
  const f = e.target;
  const body = { display: f.display.value, wsPassword: f.wsPassword.value };
  if (f.password.value) {
    if (f.password.value.length < 6) throw new Error('Passwort zu kurz (mindestens 6 Zeichen)');
    body.password = f.password.value;
  }
  await api('PUT', 'me', body);
  toast(body.password ? 'Gespeichert. Bitte mit dem neuen Passwort neu anmelden.' : 'Gespeichert');
  f.password.value = '';
  await ladeIch();
  setTimeout(ladeStatus, 1200);
});

// ---------- Übersicht ----------
async function ladeStatus() {
  status = await api('GET', 'status');
  const m = status.modules;
  const tw = m.twitch || {};
  let h = '';
  if (!tw.configured) {
    h = '<p class="fehler">TWITCH_CLIENT_ID ist nicht gesetzt. Siehe Hilfe.</p>';
  } else {
    h += `<p><span class="punkt ${tw.eventsub ? 'an' : ''}"></span>Ereignisse ${tw.eventsub ? 'verbunden' : 'getrennt'}</p>`;
    for (const rolle of ['broadcaster', 'bot']) {
      const a = tw[rolle];
      const titel = rolle === 'broadcaster' ? 'Kanal' : 'Bot-Konto';
      h += `<p><b>${titel}:</b> ${a ? esc(a.name) + ` <button data-logout="${rolle}" class="gefahr">trennen</button>` : `nicht verbunden <button data-login="${rolle}">anmelden</button>`}</p>`;
    }
    if (tw.broadcaster && (tw.missingScopes || []).length) {
      h += `<p class="fehler">Für neue Funktionen (Umfragen, Moderation, Werbung …) fehlen Twitch-Berechtigungen. <button data-login="broadcaster">Kanal neu anmelden</button></p>`;
    }
    const p = tw.pendingLogin;
    if (p) {
      h += `<div class="karte"><p>Öffne <a href="${esc(p.verificationUri)}" target="_blank">${esc(p.verificationUri)}</a> und gib diesen Code ein (als ${p.role === 'bot' ? 'Bot-Konto' : 'Kanal'} angemeldet):</p>
            <div class="code-box">${esc(p.userCode)}</div><p class="hinweis">Die Seite aktualisiert sich von selbst.</p></div>`;
    }
  }
  $('#twitch-status').innerHTML = h;
  $('#twitch-status').querySelectorAll('[data-login]').forEach(b => b.onclick = versuch(async () => { await op('twitch.startLogin', { role: b.dataset.login }); ladeStatus(); }));
  $('#twitch-status').querySelectorAll('[data-logout]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Konto wirklich trennen?')) return;
    await op('twitch.logout', { role: b.dataset.logout }); ladeStatus();
  }));

  const o = m.obs || {};
  $('#obs-status').innerHTML = `<p><span class="punkt ${o.connected ? 'an' : ''}"></span>${esc(o.info || (o.connected ? 'verbunden' : 'getrennt'))}</p>`;
  const f = $('#obs-form');
  if (!f.dataset.geladen) {
    f.enabled.checked = !!o.enabled; f.host.value = o.host || ''; f.port.value = o.port || 4455;
    f.password.placeholder = o.hasPassword ? 'gesetzt – leer lassen für unverändert' : 'kein Passwort';
    f.dataset.geladen = 1;
  }
  const w = m.websocket || {};
  $('#ws-status').innerHTML = `<p>Port ${esc(w.port)} · ${w.clients || 0} verbunden · ${w.password ? 'mit Passwort' : '<span class="fehler">ohne Passwort</span>'}</p>`;
  const host = location.hostname, port = w.port || 8080;
  const viele = ich && ich.userCount > 1;
  const pw = ich && ich.wsPassword ? '&passwort=' + encodeURIComponent(ich.wsPassword) : '';
  $('#ws-hinweis').innerHTML = `<p><b>Am einfachsten:</b> im Tab <a href="#overlays" onclick="document.querySelector('[data-tab=overlays]').click();return false">Overlays</a> gibt es fertige Adressen für OBS, da muss nichts angehängt werden.</p>
    <p>Overlays verbinden sich mit <code>ws://${esc(host)}:${esc(port)}/</code> – wie mit Streamer.bot, nur mit der Adresse dieses Servers statt 127.0.0.1.</p>
    <p>Für Overlays von woanders an die URL anhängen: <code>?host=${esc(host)}&amp;port=${esc(port)}&amp;endpoint=${esc(w.path || '/u/' + (ich ? ich.name : ''))}${esc(pw)}</code></p>` +
    (viele ? '<p class="hinweis">Auf diesem Server gibt es mehrere Benutzer. Dein Overlay findet über <code>endpoint=/u/dein-name</code> oder dein WebSocket-Passwort zu dir.</p>' : '');
  if (tw.pendingLogin) setTimeout(ladeStatus, 3000);
}

$('#obs-form').onsubmit = versuch(async e => {
  e.preventDefault();
  const f = e.target;
  const body = { enabled: f.enabled.checked, host: f.host.value, port: Number(f.port.value) || 4455 };
  if (f.password.value) body.password = f.password.value;
  await op('obs.configure', body);
  f.password.value = '';
  toast('OBS-Einstellungen gespeichert');
  setTimeout(ladeStatus, 1500);
});

$('#test-form').onsubmit = versuch(async e => {
  e.preventDefault();
  const f = e.target;
  await op('twitch.testEvent', { type: f.type.value, user: f.user.value, amount: Number(f.amount.value) || 1, recipient: f.recipient.value, tier: f.tier.value });
  toast('Test-Ereignis ' + f.type.value + ' ausgelöst');
});

$('#import-datei').onchange = versuch(async e => {
  const file = e.target.files[0];
  if (!file) return;
  const data = JSON.parse(await file.text());
  const r = await api('POST', 'import', data);
  toast(`Importiert: ${r.actions} Actions, ${r.commands} Befehle, ${r.timers} Timer`);
  e.target.value = '';
});

// ---------- Actions ----------
let actions = [], aktuelleAction = null;

async function ladeActions() {
  actions = await api('GET', 'actions');
  zeigeActionListe();
  if (aktuelleAction) {
    const a = actions.find(x => x.id === aktuelleAction.id);
    if (a) zeigeAction(a);
  }
}

function zeigeActionListe() {
  const q = $('#action-suche').value.toLowerCase();
  let h = '', gruppe = null;
  for (const a of actions.filter(a => !q || a.name.toLowerCase().includes(q) || (a.group || '').toLowerCase().includes(q))) {
    if ((a.group || '') !== gruppe) { gruppe = a.group || ''; h += `<li class="gruppe">${esc(gruppe || 'Ohne Gruppe')}</li>`; }
    h += `<li data-id="${a.id}" class="${a.enabled ? '' : 'aus'} ${aktuelleAction && aktuelleAction.id === a.id ? 'aktiv' : ''}"><span>${esc(a.name)}</span><span class="hinweis">${a.subActions.length}</span></li>`;
  }
  $('#action-liste').innerHTML = h || '<li class="hinweis">Noch keine Actions</li>';
  $('#action-liste').querySelectorAll('li[data-id]').forEach(li => li.onclick = () => zeigeAction(actions.find(a => a.id === li.dataset.id)));
}
$('#action-suche').oninput = zeigeActionListe;

// Skript-Code wird in eigenen Feldern bearbeitet, im JSON steht nur ein Verweis „@skript:N“.
let skripte = [];
function skripteHerausziehen(list) {
  return (list || []).map(sa => {
    const x = { ...sa };
    if (x.type === 'script' && typeof x.code === 'string') { skripte.push({ name: x.name || '', code: x.code }); x.code = '@skript:' + (skripte.length - 1); }
    for (const k of ['then', 'else', 'body']) if (Array.isArray(x[k])) x[k] = skripteHerausziehen(x[k]);
    return x;
  });
}
function skripteEinsetzen(list) {
  return (list || []).map(sa => {
    const x = { ...sa };
    const m = x.type === 'script' && /^@skript:(\d+)$/.exec(x.code || '');
    if (m) {
      const el = document.querySelector(`textarea[data-skript="${m[1]}"]`);
      x.code = el ? el.value : (skripte[m[1]] || {}).code || '';
    }
    for (const k of ['then', 'else', 'body']) if (Array.isArray(x[k])) x[k] = skripteEinsetzen(x[k]);
    return x;
  });
}

function zeigeAction(a) {
  aktuelleAction = a;
  skripte = [];
  const subJson = JSON.stringify(skripteHerausziehen(a.subActions), null, 2);
  zeigeActionListe();
  const ed = $('#action-editor');
  ed.classList.remove('leer');
  ed.innerHTML = `
    <div class="zeile">
      <label>Name <input id="a-name" value="${esc(a.name)}"></label>
      <label>Gruppe <input id="a-gruppe" value="${esc(a.group || '')}"></label>
      <label>Warteschlange <input id="a-queue" value="${esc(a.queue || '')}" placeholder="leer = parallel"></label>
      <label style="display:flex;gap:6px;align-items:center"><input type="checkbox" id="a-an" ${a.enabled ? 'checked' : ''}> eingeschaltet</label>
    </div>
    <label>Trigger (JSON) <textarea id="a-trigger" spellcheck="false">${esc(JSON.stringify(a.triggers || [], null, 2))}</textarea></label>
    <label>Sub-Actions (JSON) <textarea id="a-sub" spellcheck="false" style="min-height:220px">${esc(subJson)}</textarea></label>
    ${skripte.map((sk, i) => `<label>Skript @skript:${i}${sk.name ? ' – ' + esc(sk.name) : ''} <textarea data-skript="${i}" spellcheck="false" style="min-height:360px">${esc(sk.code)}</textarea></label>`).join('')}
    <div class="knoepfe">
      <button class="primaer" id="a-speichern">Speichern</button>
      <button id="a-test">Ausführen</button>
      <button id="a-vorlage">Vorlage einfügen …</button>
      <span style="flex:1"></span>
      <button class="gefahr" id="a-loeschen">Löschen</button>
    </div>
    <p class="hinweis">Platzhalter: <code>%argument%</code> und <code>~globaleVariable~</code>. Alle Sub-Action-Typen und Funktionen stehen unter „Hilfe“.</p>`;
  $('#a-speichern').onclick = versuch(speichereAction);
  $('#a-test').onclick = versuch(async () => {
    await speichereAction();
    const r = await api('POST', `actions/${aktuelleAction.id}/run`, { wait: true, args: {} });
    toast('Fertig. Argumente: ' + JSON.stringify(r.args).slice(0, 300));
  });
  $('#a-loeschen').onclick = versuch(async () => {
    if (!actions.some(x => x.id === a.id)) { aktuelleAction = null; $('#action-editor').innerHTML = ''; return; }
    if (!confirm(`Action „${a.name}“ löschen?`)) return;
    await api('DELETE', 'actions/' + a.id);
    aktuelleAction = null;
    $('#action-editor').className = 'editor leer';
    $('#action-editor').innerHTML = '<p>Gelöscht.</p>';
    ladeActions();
  });
  $('#a-vorlage').onclick = vorlageWaehlen;
}

async function speichereAction() {
  let triggers, subActions;
  try { triggers = JSON.parse($('#a-trigger').value || '[]'); } catch (e) { throw new Error('Trigger: ungültiges JSON – ' + e.message); }
  try { subActions = skripteEinsetzen(JSON.parse($('#a-sub').value || '[]')); } catch (e) { throw new Error('Sub-Actions: ungültiges JSON – ' + e.message); }
  const a = {
    ...aktuelleAction,
    name: $('#a-name').value.trim(), group: $('#a-gruppe').value.trim(), queue: $('#a-queue').value.trim() || undefined,
    enabled: $('#a-an').checked, triggers, subActions,
  };
  const saved = actions.some(x => x.id === a.id) ? await api('PUT', 'actions/' + a.id, a) : await api('POST', 'actions', a);
  aktuelleAction = saved;
  toast('Gespeichert');
  await ladeActions();
}

$('#action-neu').onclick = () => zeigeAction({ id: crypto.randomUUID ? crypto.randomUUID() : undefined, name: 'Neue Action', group: '', enabled: true, triggers: [], subActions: [] });

const VORLAGEN = {
  'Chatnachricht senden': { type: 'call', op: 'twitch.sendMessage', params: { message: 'Danke %user%!' } },
  'Skript (JavaScript)': { type: 'script', code: 'function execute() {\n  CPH.LogInfo("Hallo " + args.user);\n  return true;\n}' },
  'JSON an Overlays senden': { type: 'broadcastJson', json: '{"typ":"test","user":"%user%"}' },
  'Warten': { type: 'delay', ms: 1000 },
  'Wenn/Sonst': { type: 'if', left: '%user%', op: 'equals', right: 'areadox', then: [], else: [] },
  'Globale Variable setzen': { type: 'setGlobal', name: 'zaehler', value: '1', persisted: true },
  'Globale Variable lesen': { type: 'getGlobal', name: 'zaehler', into: 'zaehler' },
  'Argument setzen': { type: 'setArgument', name: 'text', value: 'Hallo %user%' },
  'Zufallszahl': { type: 'randomNumber', min: 1, max: 6, into: 'wuerfel' },
  'OBS-Szene wechseln': { type: 'call', op: 'obs.setScene', params: { scene: 'Pause' } },
  'OBS-Quelle zeigen/verstecken': { type: 'call', op: 'obs.setSourceVisibility', params: { scene: 'Szene', source: 'Quelle', visible: true } },
  'Andere Action starten': { type: 'runAction', action: 'Name', wait: false },
  'Shoutout': { type: 'call', op: 'twitch.shoutout', params: { login: '%input0%' } },
  'Log': { type: 'log', message: '%user% hat %command% benutzt' },
  'Sound abspielen': { type: 'playSound', file: 'beispiel.mp3', volume: 0.8, wait: false },
  'Umfrage starten': { type: 'call', op: 'twitch.createPoll', params: { title: 'Was spielen wir?', choices: 'Minecraft|Valorant|Just Chatting', duration: 120 } },
  'Vorhersage starten': { type: 'call', op: 'twitch.createPrediction', params: { title: 'Schaffen wir den Boss?', outcomes: 'Ja|Nein', duration: 120 } },
  'Timeout': { type: 'call', op: 'twitch.timeout', params: { user: '%input0%', duration: 600, reason: 'Bitte freundlich bleiben' } },
  'Clip erstellen': { type: 'call', op: 'twitch.createClip', params: {}, into: 'clip' },
  'Werbung schalten': { type: 'call', op: 'twitch.runAd', params: { length: 90 } },
  'Stream-Marker': { type: 'call', op: 'twitch.createMarker', params: { description: '%rawInput%' } },
  'Chat-Modus (Emote-only)': { type: 'call', op: 'twitch.chatSettings', params: { emoteOnly: true } },
};

function vorlageWaehlen() {
  const d = $('#dialog'), f = $('#dialog-form');
  f.innerHTML = `<h2>Vorlage einfügen</h2><div class="formular">${Object.keys(VORLAGEN).map(k => `<button value="${esc(k)}">${esc(k)}</button>`).join('')}<button value="">Abbrechen</button></div>`;
  d.onclose = () => {
    const v = VORLAGEN[d.returnValue];
    if (!v) return;
    let list;
    try { list = JSON.parse($('#a-sub').value || '[]'); } catch { list = []; }
    list.push(structuredClone(v));
    $('#a-sub').value = JSON.stringify(list, null, 2);
  };
  d.showModal();
}

// ---------- Formular-Dialog ----------
function formDialog(titel, felder, werte) {
  return new Promise(resolve => {
    const d = $('#dialog'), f = $('#dialog-form');
    f.innerHTML = `<h2>${esc(titel)}</h2><div class="formular">` + felder.map(x => {
      const v = werte[x.name];
      if (x.type === 'checkbox') return `<label><input type="checkbox" name="${x.name}" ${v ? 'checked' : ''}> ${esc(x.label)}</label>`;
      if (x.type === 'textarea') return `<label>${esc(x.label)}<textarea name="${x.name}" rows="8" placeholder="${esc(x.placeholder || '')}">${esc(v ?? '')}</textarea></label>`;
      if (x.type === 'select') return `<label>${esc(x.label)}<select name="${x.name}">${x.options.map(o => `<option value="${o[0]}" ${o[0] === v ? 'selected' : ''}>${esc(o[1])}</option>`).join('')}</select></label>`;
      return `<label>${esc(x.label)}<input name="${x.name}" type="${x.type || 'text'}" value="${esc(v ?? '')}" placeholder="${esc(x.placeholder || '')}"></label>`;
    }).join('') + `</div><div class="knoepfe" style="margin-top:12px"><button value="ok" class="primaer">Speichern</button><button value="">Abbrechen</button></div>`;
    d.onclose = () => {
      if (d.returnValue !== 'ok') return resolve(null);
      const out = {};
      for (const x of felder) {
        const el = f.elements[x.name];
        out[x.name] = x.type === 'checkbox' ? el.checked : x.type === 'number' ? Number(el.value) || 0 : el.value;
      }
      resolve(out);
    };
    d.showModal();
  });
}

// ---------- Befehle ----------
const RECHTE = [['everyone', 'Alle'], ['subscriber', 'Abonnenten'], ['vip', 'VIPs'], ['moderator', 'Moderatoren'], ['broadcaster', 'Nur Kanal']];
async function ladeBefehle() {
  const list = await api('GET', 'commands');
  $('#befehl-liste').innerHTML = list.map(c => `<tr>
    <td>${c.enabled ? '✔' : '–'}</td><td>${esc(c.name)}</td><td>${esc(c.commands.join(', '))}</td>
    <td>${esc((RECHTE.find(r => r[0] === c.permission) || [, c.permission])[1])}</td>
    <td>${c.globalCooldown}s / ${c.userCooldown}s</td>
    <td><button data-edit="${c.id}">Bearbeiten</button> <button data-del="${c.id}" class="gefahr">Löschen</button></td></tr>`).join('') || '<tr><td colspan="6" class="hinweis">Noch keine Befehle</td></tr>';
  $('#befehl-liste').querySelectorAll('[data-edit]').forEach(b => b.onclick = () => befehlBearbeiten(list.find(c => c.id === b.dataset.edit)));
  $('#befehl-liste').querySelectorAll('[data-del]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Befehl löschen?')) return;
    await api('DELETE', 'commands/' + b.dataset.del); ladeBefehle();
  }));
}
const befehlBearbeiten = versuch(async c => {
  const neu = !c;
  c = c || { name: '', commands: ['!'], enabled: true, mode: 'startsWith', permission: 'everyone', globalCooldown: 0, userCooldown: 0, caseSensitive: false };
  const r = await formDialog(neu ? 'Neuer Befehl' : 'Befehl bearbeiten', [
    { name: 'name', label: 'Name (für den Trigger)' },
    { name: 'commands', label: 'Befehle, mit Komma getrennt', placeholder: '!so, !shoutout' },
    { name: 'mode', label: 'Erkennung', type: 'select', options: [['startsWith', 'Am Anfang der Nachricht'], ['exact', 'Genau die ganze Nachricht'], ['anywhere', 'Irgendwo in der Nachricht']] },
    { name: 'permission', label: 'Wer darf?', type: 'select', options: RECHTE },
    { name: 'globalCooldown', label: 'Cooldown gesamt (Sekunden)', type: 'number' },
    { name: 'userCooldown', label: 'Cooldown pro Nutzer (Sekunden)', type: 'number' },
    { name: 'enabled', label: 'eingeschaltet', type: 'checkbox' },
  ], { ...c, commands: c.commands.join(', ') });
  if (!r) return;
  const body = { ...c, ...r, commands: r.commands.split(',').map(s => s.trim()).filter(Boolean) };
  if (neu) await api('POST', 'commands', body); else await api('PUT', 'commands/' + c.id, body);
  ladeBefehle();
});
$('#befehl-neu').onclick = () => befehlBearbeiten(null);

// ---------- Timer ----------
async function ladeTimer() {
  const list = await api('GET', 'timers');
  $('#timer-liste').innerHTML = list.map(t => `<tr>
    <td>${t.enabled ? '✔' : '–'}</td><td>${esc(t.name)}</td><td>${t.interval ? t.interval + ' s' : '–'}</td><td>${esc(t.cron || '–')}</td>
    <td><button data-edit="${t.id}">Bearbeiten</button> <button data-del="${t.id}" class="gefahr">Löschen</button></td></tr>`).join('') || '<tr><td colspan="5" class="hinweis">Noch keine Timer</td></tr>';
  $('#timer-liste').querySelectorAll('[data-edit]').forEach(b => b.onclick = () => timerBearbeiten(list.find(t => t.id === b.dataset.edit)));
  $('#timer-liste').querySelectorAll('[data-del]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Timer löschen?')) return;
    await api('DELETE', 'timers/' + b.dataset.del); ladeTimer();
  }));
}
const timerBearbeiten = versuch(async t => {
  const neu = !t;
  t = t || { name: '', interval: 600, cron: '', enabled: true };
  const r = await formDialog(neu ? 'Neuer Timer' : 'Timer bearbeiten', [
    { name: 'name', label: 'Name (für den Trigger)' },
    { name: 'interval', label: 'Abstand in Sekunden', type: 'number' },
    { name: 'cron', label: 'oder Cron-Ausdruck mit Sekunden (optional)', placeholder: '0 */15 * * * *' },
    { name: 'enabled', label: 'eingeschaltet', type: 'checkbox' },
  ], { ...t, cron: t.cron || '' });
  if (!r) return;
  const body = { ...t, ...r, cron: r.cron.trim() || undefined };
  if (neu) await api('POST', 'timers', body); else await api('PUT', 'timers/' + t.id, body);
  ladeTimer();
});
$('#timer-neu').onclick = () => timerBearbeiten(null);

// ---------- Variablen ----------
async function ladeGlobals() {
  const persisted = !$('#global-temp').checked;
  const g = await api('GET', 'globals?persisted=' + persisted);
  const keys = Object.keys(g);
  $('#global-liste').innerHTML = keys.map(k => `<tr><td>${esc(k)}</td><td class="wert">${esc(JSON.stringify(g[k]))}</td>
    <td><button data-edit="${esc(k)}">Bearbeiten</button> <button data-del="${esc(k)}" class="gefahr">Löschen</button></td></tr>`).join('') || '<tr><td colspan="3" class="hinweis">Keine Variablen</td></tr>';
  $('#global-liste').querySelectorAll('[data-edit]').forEach(b => b.onclick = () => globalBearbeiten(b.dataset.edit, g[b.dataset.edit]));
  $('#global-liste').querySelectorAll('[data-del]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Variable löschen?')) return;
    await api('DELETE', `globals/${encodeURIComponent(b.dataset.del)}?persisted=${persisted}`); ladeGlobals();
  }));
}
const globalBearbeiten = versuch(async (name, wert) => {
  const r = await formDialog(name ? 'Variable bearbeiten' : 'Neue Variable', [
    { name: 'name', label: 'Name' }, { name: 'value', label: 'Wert (Text oder JSON)' },
  ], { name: name || '', value: wert === undefined ? '' : (typeof wert === 'string' ? wert : JSON.stringify(wert)) });
  if (!r || !r.name) return;
  let value = r.value;
  try { if (/^[\[{\d"]|^(true|false|null)$/.test(value.trim())) value = JSON.parse(value); } catch { /* Text */ }
  await api('PUT', 'globals/' + encodeURIComponent(r.name), { value, persisted: !$('#global-temp').checked });
  ladeGlobals();
});
$('#global-neu').onclick = () => globalBearbeiten(null);
$('#global-temp').onchange = ladeGlobals;

// ---------- Live-Log ----------
function startLog() {
  const es = new EventSource('api/events');
  es.onmessage = m => {
    const e = JSON.parse(m.data);
    if (!$('#log-chat').checked && e.event.endsWith('.ChatMessage')) return;
    if (!$('#log-obs').checked && e.event === 'Obs.Event') return;
    const li = document.createElement('li');
    if (!e.public) li.className = 'intern';
    const zeit = new Date(e.time).toLocaleTimeString('de-DE');
    li.innerHTML = `<span class="zeit">${esc(zeit)}</span><span class="name">${esc(e.event)}</span><span class="daten">${esc(JSON.stringify(e.args))}</span>`;
    const list = $('#log-liste');
    list.prepend(li);
    while (list.children.length > 300) list.lastChild.remove();
    if (/^(Twitch|Obs)\.(Connected|Disconnected)/.test(e.event)) ladeStatus();
  };
  es.onerror = () => setTimeout(() => { es.close(); startLog(); }, 5000);
}
$('#log-leeren').onclick = () => $('#log-liste').innerHTML = '';

// ---------- Hilfe ----------
function ladeHilfe() {
  const typen = [
    ['delay', 'Warten', '{"type":"delay","ms":1000}'],
    ['log', 'Ins Log schreiben', '{"type":"log","message":"…"}'],
    ['setArgument', 'Argument setzen', '{"type":"setArgument","name":"x","value":"%user%"}'],
    ['setGlobal / getGlobal', 'Globale Variable', '{"type":"setGlobal","name":"x","value":"1","persisted":true}'],
    ['runAction', 'Andere Action starten', '{"type":"runAction","action":"Name","wait":false}'],
    ['if', 'Bedingung (equals, notEquals, contains, startsWith, greaterThan, lessThan, isEmpty, regex …)', '{"type":"if","left":"%x%","op":"equals","right":"1","then":[],"else":[]}'],
    ['while', 'Schleife', '{"type":"while","left":"%x%","op":"lessThan","right":"5","body":[]}'],
    ['break / loopBreak', 'Action / Schleife beenden', '{"type":"break"}'],
    ['randomNumber', 'Zufallszahl', '{"type":"randomNumber","min":1,"max":6,"into":"wurf"}'],
    ['fetchUrl', 'URL abrufen', '{"type":"fetchUrl","url":"https://…","into":"antwort","parseJson":true}'],
    ['readFile / writeFile', 'Datei im Dateiordner', '{"type":"readFile","path":"zitate.txt","randomLine":true,"into":"zitat"}'],
    ['broadcastJson', 'JSON an Overlays (General.Custom)', '{"type":"broadcastJson","json":"{…}"}'],
    ['playSound', 'Sound über das Sound-Overlay (Dateiname aus sound-overlay/sounds, Pfad oder URL)', '{"type":"playSound","file":"tada.mp3","volume":0.8,"wait":true}'],
    ['script', 'JavaScript mit CPH-Objekt', '{"type":"script","code":"function execute(){ … return true; }"}'],
    ['call', 'Funktion eines Moduls (siehe unten)', '{"type":"call","op":"twitch.sendMessage","params":{"message":"Hi %user%"}}'],
  ];
  const ev = Object.entries(status.events || {}).map(([s, l]) => l.map(k => `<code>${esc(s)}.${esc(k)}</code>`).join(' ')).join(' ');
  $('#hilfe-inhalt').innerHTML = `
    <h2>Sub-Action-Typen</h2>
    <table>${typen.map(t => `<tr><td><code>${esc(t[0])}</code></td><td>${esc(t[1])}<br><code>${esc(t[2])}</code></td></tr>`).join('')}</table>
    <h2 style="margin-top:20px">Trigger</h2>
    <p>Ereignisse: ${ev} <code>Command.Triggered</code> <code>Timer.Elapsed</code> <code>Custom.CodeTrigger</code>. Mit <code>filter</code> lässt sich auf Argumente einschränken, z. B. <code>{"type":"Twitch.RewardRedemption","filter":{"rewardName":"Hydrate"}}</code>. <code>Twitch.*</code> passt auf alle Twitch-Ereignisse.</p>
    <h2 style="margin-top:20px">Funktionen für <code>call</code> und <code>CPH.Call()</code></h2>
    <table>${status.ops.map(o => `<tr><td><code>${esc(o.name)}</code></td><td>${esc(o.description)}</td></tr>`).join('')}</table>
    <h2 style="margin-top:20px">Skripte</h2>
    <p>Skripte sind JavaScript. Argumente stehen in <code>args</code>, das <code>CPH</code>-Objekt kennt u. a. <code>SendMessage</code>, <code>WebsocketBroadcastJson</code>, <code>GetGlobalVar</code>, <code>SetGlobalVar</code>, <code>SetArgument</code>, <code>RunAction</code>, <code>TwitchSendShoutoutByLogin</code>, <code>TwitchGetExtendedUserInfoByLogin</code>, <code>ObsSetScene</code>, <code>ReadFile</code>, <code>WriteFile</code>, <code>ListFiles</code>, <code>LogInfo</code> und <code>Call(funktion, parameter)</code>. <code>return false</code> in <code>execute()</code> beendet die Action.</p>`;
}

// ---------- Overlays ----------
const groesse = n => n < 1024 ? n + ' B' : n < 1048576 ? (n / 1024).toFixed(0) + ' KB' : (n / 1048576).toFixed(1) + ' MB';
const overlayBasis = () => location.origin + ich.overlayPath;
// Fertige OBS-Adresse: Verbindung, Benutzerpfad und ggf. Passwort stehen schon drin
function overlayUrl(pfad) {
  const ws = (status.modules && status.modules.websocket) || {};
  const q = new URLSearchParams({ host: location.hostname, port: ws.port || 8080, endpoint: '/u/' + ich.name });
  if (ich.wsPassword) q.set('passwort', ich.wsPassword);
  return overlayBasis() + pfadUrl(pfad) + '?' + q.toString().replace(/%2F/g, '/');
}
const pfadUrl = p => p.split('/').map(encodeURIComponent).join('/');

// Einstellungen der mitgelieferten Overlays: Einstellseite öffnen (verbindet sich mit diesem Server)
const EINSTELLUNGEN = {
  'alert-overlay': () => window.open(overlayUrl('alert-overlay/alerts-einstellungen.html'), '_blank'),
  'werbe-overlay': () => window.open(overlayUrl('werbe-overlay/einstellungen.html'), '_blank'),
  'shoutout-overlay': bekannteBearbeiten,
};

// Shoutout: bekannte Streamer (bekommen beim ersten Chatten automatisch einen Shoutout)
async function bekannteBearbeiten() {
  const datei = 'shoutout-overlay/bekannte.json';
  let liste = {};
  try { liste = await (await fetch(overlayBasis() + datei + '?v=' + Date.now())).json(); } catch {}
  const text = Object.entries(liste).map(([k, v]) => v ? `${k} = ${v}` : k).join('\n');
  const r = await formDialog('Shoutout: bekannte Streamer', [
    { name: 'liste', type: 'textarea', label: 'Ein Streamer pro Zeile: Login-Name, optional „= Text auf der Karte“. Sie bekommen beim ersten Chatten im Stream automatisch einen Shoutout.', placeholder: 'beispielkanal = Mein Lieblings-Streamer!\nnochjemand' },
  ], { liste: text });
  if (!r) return;
  const neu = {};
  for (const zeile of r.liste.split('\n')) {
    const [login, ...rest] = zeile.split('=');
    const l = login.trim().replace(/^@/, '').toLowerCase();
    if (l) neu[l] = rest.join('=').trim();
  }
  const res = await fetch('api/files?path=' + encodeURIComponent(datei), { method: 'POST', body: JSON.stringify(neu, null, 2) + '\n' });
  if (!res.ok) throw new Error('Speichern fehlgeschlagen');
  toast(`${Object.keys(neu).length} bekannte Streamer gespeichert`);
}

async function ladeOverlays() {
  if (!ich) await ladeIch();
  if (!status.modules || !status.modules.websocket) await ladeStatus();
  const [pakete, dateien] = await Promise.all([api('GET', 'overlays'), api('GET', 'files')]);
  $('#overlay-paket-liste').innerHTML = pakete.length ? pakete.map(p => `<div class="paket">
      <div><b>${esc(p.name)}</b>${p.installed ? ' <span class="ok">✔ installiert</span>' : ''}<small>${esc(p.description)}</small></div>
      <div class="knoepfe" style="margin:0;flex-wrap:nowrap">${p.installed && EINSTELLUNGEN[p.name] ? `<button data-einst="${esc(p.name)}">Einstellungen</button>` : ''}
      <button data-install="${esc(p.name)}" class="${p.installed ? '' : 'primaer'}">${p.installed ? 'Aktualisieren' : 'Installieren'}</button></div>
    </div>`).join('') : '<p class="hinweis">Keine mitgelieferten Overlays gefunden.</p>';
  $('#overlay-paket-liste').querySelectorAll('[data-einst]').forEach(b => b.onclick = versuch(() => EINSTELLUNGEN[b.dataset.einst]()));
  $('#overlay-paket-liste').querySelectorAll('[data-install]').forEach(b => b.onclick = versuch(async () => {
    b.disabled = true;
    try {
      const r = await api('POST', 'overlays/' + encodeURIComponent(b.dataset.install) + '/install');
      toast(`${b.dataset.install}: ${r.copied} Dateien` + (r.actions.length ? `, neu: ${r.actions.join(', ')}` : ''));
    } finally { b.disabled = false; }
    ladeOverlays();
  }));

  const seiten = dateien.filter(d => /\.html?$/i.test(d.path));
  $('#overlay-seiten').innerHTML = seiten.length ? seiten.map(d => {
    const url = overlayUrl(d.path);
    const einst = /einstellungen/i.test(d.path) ? '<small class="hinweis"><br>Einstellseite: im Browser öffnen, nicht in OBS</small>' : '';
    return `<tr><td>${esc(d.path)}${einst}</td><td class="url">${esc(url)}</td>
      <td><button data-kopie="${esc(url)}">Kopieren</button> <a class="knopf" href="${esc(url)}" target="_blank" rel="noopener">Öffnen</a></td></tr>`;
  }).join('') : '<tr><td colspan="3" class="hinweis">Noch keine Overlays. Oben eins installieren oder hochladen.</td></tr>';
  $('#overlay-seiten').querySelectorAll('[data-kopie]').forEach(b => b.onclick = versuch(async () => {
    await kopieren(b.dataset.kopie); toast('Adresse kopiert');
  }));

  $('#datei-liste').innerHTML = dateien.map(d => `<tr><td>${esc(d.path)}</td><td>${groesse(d.size)}</td>
    <td><button class="gefahr" data-loesch="${esc(d.path)}">Löschen</button></td></tr>`).join('');
  $('#datei-liste').querySelectorAll('[data-loesch]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm(`„${b.dataset.loesch}“ löschen?`)) return;
    await api('DELETE', 'files?path=' + encodeURIComponent(b.dataset.loesch)); ladeOverlays();
  }));
}

async function kopieren(text) {
  try { await navigator.clipboard.writeText(text); }
  catch {
    // ohne HTTPS gibt es keine Zwischenablage-API: Umweg über ein Textfeld
    const t = document.createElement('textarea'); t.value = text; document.body.append(t); t.select();
    document.execCommand('copy'); t.remove();
  }
}

async function hochladen(liste) {
  if (!liste.length) return;
  const ziel = $('#upload-form').ziel.value.trim().replace(/^\/+|\/+$/g, '');
  const st = $('#upload-status');
  let n = 0;
  for (const { datei, pfad } of liste) {
    st.textContent = `Lade hoch (${n + 1}/${liste.length}): ${pfad}`;
    const r = await fetch('api/files?path=' + encodeURIComponent((ziel ? ziel + '/' : '') + pfad), { method: 'POST', body: datei });
    if (!r.ok) {
      const t = await r.text(); let m = t; try { m = JSON.parse(t).error; } catch {}
      throw new Error(`${pfad}: ${m || r.statusText}`);
    }
    n++;
  }
  st.textContent = `${n} Datei(en) hochgeladen.`;
  toast(`${n} Datei(en) hochgeladen`);
  ladeOverlays();
}
const ausInput = input => [...input.files].map(f => ({ datei: f, pfad: f.webkitRelativePath || f.name }));
$('#upload-dateien').onchange = versuch(async e => { await hochladen(ausInput(e.target)); e.target.value = ''; });
$('#upload-ordner').onchange = versuch(async e => { await hochladen(ausInput(e.target)); e.target.value = ''; });

// Ziehen & Ablegen, auch ganze Ordner
async function eintraegeLesen(eintrag, pfad, out) {
  if (eintrag.isFile) {
    out.push({ datei: await new Promise((ok, f) => eintrag.file(ok, f)), pfad: pfad + eintrag.name });
  } else if (eintrag.isDirectory) {
    const leser = eintrag.createReader();
    let teil;
    do {
      teil = await new Promise((ok, f) => leser.readEntries(ok, f));
      for (const e of teil) await eintraegeLesen(e, pfad + eintrag.name + '/', out);
    } while (teil.length);
  }
}
const feld = $('#upload-feld');
feld.ondragover = e => { e.preventDefault(); feld.classList.add('drueber'); };
feld.ondragleave = () => feld.classList.remove('drueber');
feld.ondrop = versuch(async e => {
  e.preventDefault(); feld.classList.remove('drueber');
  const eintraege = [...e.dataTransfer.items].map(i => i.webkitGetAsEntry && i.webkitGetAsEntry()).filter(Boolean);
  const liste = [];
  if (eintraege.length) for (const en of eintraege) await eintraegeLesen(en, '', liste);
  else for (const f of e.dataTransfer.files) liste.push({ datei: f, pfad: f.name });
  await hochladen(liste);
});

// ---------- Benutzer (Admin) ----------
async function ladeBenutzer() {
  const list = await api('GET', 'users');
  $('#benutzer-liste').innerHTML = list.map(u => `<tr>
    <td>${esc(u.name)}</td><td>${esc(u.display)}</td><td>${u.admin ? '✔' : '–'}</td><td><code>${esc(u.filesDir || '(Hauptordner)')}</code></td>
    <td>${esc(u.twitch || '–')}</td><td>${u.obs ? 'verbunden' : '–'}</td><td>${u.clients} ${u.hasWsPassword ? '' : '<span class="hinweis">ohne WS-Passwort</span>'}</td>
    <td><button data-edit="${esc(u.name)}">Bearbeiten</button> ${u.name === ich.name ? '' : `<button data-del="${esc(u.name)}" class="gefahr">Löschen</button>`}</td></tr>`).join('');
  $('#benutzer-liste').querySelectorAll('[data-edit]').forEach(b => b.onclick = () => benutzerBearbeiten(list.find(u => u.name === b.dataset.edit)));
  $('#benutzer-liste').querySelectorAll('[data-del]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm(`Benutzer „${b.dataset.del}“ löschen? Seine Daten bleiben auf dem Server, aber er kann sich nicht mehr anmelden.`)) return;
    await api('DELETE', 'users/' + encodeURIComponent(b.dataset.del)); ladeBenutzer();
  }));
}
const benutzerBearbeiten = versuch(async u => {
  const neu = !u;
  const felder = neu
    ? [{ name: 'name', label: 'Benutzername (a–z, 0–9, - und _)' }, { name: 'display', label: 'Anzeigename' }, { name: 'password', label: 'Passwort (mindestens 6 Zeichen)', type: 'password' }, { name: 'admin', label: 'Admin (darf Benutzer verwalten)', type: 'checkbox' }]
    : [{ name: 'display', label: 'Anzeigename' }, { name: 'password', label: 'Neues Passwort (leer = unverändert)', type: 'password' }, { name: 'filesDir', label: 'Dateiordner (relativ zum Hauptordner)' }, { name: 'admin', label: 'Admin', type: 'checkbox' }];
  const r = await formDialog(neu ? 'Neuer Benutzer' : `Benutzer ${u.name}`, felder, neu ? { admin: false } : { display: u.display, filesDir: u.filesDir, admin: u.admin, password: '' });
  if (!r) return;
  if (neu) await api('POST', 'users', r);
  else {
    if (!r.password) delete r.password;
    await api('PUT', 'users/' + encodeURIComponent(u.name), r);
  }
  ladeBenutzer();
});
$('#benutzer-neu').onclick = () => benutzerBearbeiten(null);

const laden = { overlays: ladeOverlays, benutzer: ladeBenutzer, uebersicht: ladeStatus, actions: ladeActions, befehle: ladeBefehle, timer: ladeTimer, globals: ladeGlobals, hilfe: async () => { await ladeStatus(); ladeHilfe(); } };

versuch(async () => { await ladeIch(); await ladeStatus(); })();
startLog();
setInterval(() => { if ($('#uebersicht').classList.contains('aktiv')) ladeStatus().catch(() => {}); }, 15000);
const start = location.hash.slice(1);
if (start && laden[start]) document.querySelector(`#tabs button[data-tab="${start}"]`)?.click();
