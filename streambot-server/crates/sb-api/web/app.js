// Weboberfläche des Simulat-Streamers – ohne Framework, ohne Build-Schritt.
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
  // als Popover zuletzt öffnen, sonst verdeckt ein offener Dialog die Meldung
  if (t.showPopover) { if (t.matches(':popover-open')) t.hidePopover(); t.showPopover(); }
  t.textContent = text;
  t.className = 'zeigen' + (fehler ? ' fehler' : '');
  t.title = fehler ? 'Klicken zum Schließen' : '';
  t.onclick = () => { t.className = ''; };
  clearTimeout(toastTimer);
  // Fehler bleiben länger stehen (zum Lesen), Klick schließt sie
  toastTimer = setTimeout(() => t.className = '', fehler ? Math.max(10000, text.length * 80) : 3500);
}
// UUID auch über http:// im Heimnetz (crypto.randomUUID gibt es nur bei https oder localhost)
function uuid() {
  if (crypto.randomUUID) return crypto.randomUUID();
  const b = crypto.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 0x0f) | 0x40; b[8] = (b[8] & 0x3f) | 0x80;
  const h = [...b].map(x => x.toString(16).padStart(2, '0')).join('');
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}
const versuch = fn => async (...a) => { try { await fn(...a); } catch (e) { toast(e.message, true); } };
// Datei im Dateiordner des Streamers speichern (Text, JSON oder hochgeladene Datei)
async function dateiSchreiben(pfad, inhalt) {
  // eigen: von dieser Oberfläche erzeugt, also keine hochgeladene Seite, die erst freigegeben werden muss
  const r = await fetch('api/files?eigen=true&path=' + encodeURIComponent(pfad), { method: 'POST', body: inhalt });
  if (!r.ok) throw new Error('Speichern fehlgeschlagen: ' + (await r.text()));
}
const jsonSchreiben = (pfad, daten) => dateiSchreiben(pfad, JSON.stringify(daten, null, 2) + '\n');
// Datei aus dem Overlay-Ordner anhören; ein neuer Ton stoppt den vorigen
let hoerprobe = null;
function anhoeren(pfad) {
  if (hoerprobe) hoerprobe.pause();
  hoerprobe = pfad ? new Audio(overlayBasis() + pfadUrl(pfad) + '?v=' + Date.now()) : null;
  if (hoerprobe) hoerprobe.play().catch(() => {});
}

// ---------- Sprache ----------
// Der Server liefert Oberfläche und Meldungen je nach Cookie oder Browsersprache deutsch oder englisch
$('#sprachwahl').value = (document.cookie.match(/(?:^|; )sprache=(de|en)/) || [])[1] || '';
$('#sprachwahl').onchange = e => {
  const w = e.target.value;
  document.cookie = `sprache=${w}; Path=/; SameSite=Lax; Max-Age=${w ? 31536000 : 0}`;
  location.reload();
};

// ---------- Tabs ----------
// Auf schmalen Bildschirmen klappt das Menü über den ☰-Knopf auf
function menueZeigen(auf) {
  $('header').classList.toggle('offen', auf);
  $('#menue-knopf').setAttribute('aria-expanded', String(auf));
}
$('#menue-knopf').onclick = () => menueZeigen(!$('header').classList.contains('offen'));
// Kopf jeder Seite: ein Satz, wofür sie da ist, und die passende Hilfeseite
const SEITEN = {
  uebersicht: ['Was verbunden ist und was gerade passiert.', 'start'],
  dashboard: ['Alles, was du im Stream brauchst, auf einer Seite. Du bestimmst, was drauf ist.', 'dashboard'],
  dienste: ['Alle Dienste verbinden, ein- und ausschalten.', 'dienste'],
  overlays: ['Was im Stream eingeblendet wird.', 'overlays'],
  soundboard: ['Sounds, Bilder und GIFs auf Knopfdruck.', 'soundboard'],
  checkliste: ['Was vor dem Livegehen zu tun ist.', 'checkliste'],
  multistream: ['Titel ändern und gleichzeitig auf mehreren Plattformen streamen.', 'multistream'],
  obs: ['Was der Server in OBS für dich einstellt.', 'obs'],
  streamplan: ['Wann du streamst, so wie es auf deinem Twitch-Kanal steht.', 'streamplan'],
  actions: ['Was passieren soll, wenn etwas passiert.', 'actions'],
  befehle: ['Worauf der Bot im Chat hört und was er antwortet.', 'befehle'],
  kanalpunkte: ['Belohnungen anlegen und festlegen, was sie auslösen.', 'kanalpunkte'],
  timer: ['Actions regelmäßig oder zu festen Zeiten starten.', 'timer'],
  globals: ['Werte, die sich deine Actions merken.', 'variablen'],
  schutz: ['Spam, Links und Geschrei aus dem Chat halten.', 'chatschutz'],
  offline: ['Was der Bot im Chat macht, solange du nicht streamst.', 'offline'],
  aktivitaeten: ['Wer gefolgt ist, abonniert, gespendet oder Kanalpunkte eingelöst hat.', 'aktivitaeten'],
  auswertung: ['Wie dein Stream läuft und gelaufen ist.', 'auswertung'],
  vorlesen: ['Chat oder Ereignisse als Sprache, die nur du hörst.', 'vorlesen'],
  community: ['Punkte, Discord, Meldungen und Nutzergruppen.', 'community'],
  log: ['Was der Server gerade macht und wo es hakt.', 'warteschlangen'],
  tools: ['', ''],
  benutzer: ['Server aktualisieren und weitere Streamer anlegen.', 'benutzer'],
  hilfe: ['', ''],
  ueber: ['Von wem der Simulat-Streamer ist, wo du Fehler meldest und welche Software darin steckt.', ''],
};
// Mehrere Seiten können sich einen Eintrag im Menü teilen (.verbund), jede behält ihre eigene Adresse
const verbundKnopf = tab => document.querySelector(`.verbund [data-tab="${CSS.escape(tab)}"]`);
const tabKnopf = tab => verbundKnopf(tab) || document.querySelector(`#tabs [data-tab="${CSS.escape(tab)}"]`);
document.querySelectorAll('#tabs [data-tab], .verbund [data-tab]').forEach(b => b.onclick = () => {
  const tab = b.dataset.tab;
  const imVerbund = verbundKnopf(tab), verbund = imVerbund && imVerbund.parentElement;
  const menue = document.querySelector(`#tabs [data-tab="${verbund ? verbund.firstElementChild.dataset.tab : tab}"]`);
  document.querySelectorAll('#tabs button, .verbund, .verbund button, .tab').forEach(x => x.classList.remove('aktiv'));
  menue.classList.add('aktiv');
  menue.scrollIntoView({ block: 'nearest' });
  if (verbund) { verbund.classList.add('aktiv'); imVerbund.classList.add('aktiv'); }
  $('#menue-titel').textContent = $('#seite-titel').textContent = (imVerbund || menue).textContent;
  const [text, hilfe] = SEITEN[tab];
  $('#seite-text').textContent = text;
  $('#seite-hilfe').hidden = !hilfe;
  $('#seite-hilfe').href = '#hilfe/' + hilfe;
  menueZeigen(false);
  $('#' + tab).classList.add('aktiv');
  if (adresse()[0] !== tab) { location.hash = tab; scrollTo(0, 0); }
  // Adresse mit Unterreiter (#community/discord) gleich dort öffnen
  const teil = adresse()[1];
  if (teil && teilKnopf(tab, teil)) teilMarkieren(tab, teil);
  const f = laden[tab]; if (f) versuch(f)();
});

// Unterreiter: Knöpfe mit data-teil in .unternav, dazu die Bereiche #<tab>-<teil>
const adresse = () => location.hash.slice(1).split('/');
const teilKnopf = (tab, teil) => document.querySelector(`#${tab} > .unternav [data-teil="${CSS.escape(teil)}"]`);
const teilVon = tab => document.querySelector(`#${tab} > .unternav .aktiv`).dataset.teil;
function teilMarkieren(tab, teil) {
  document.querySelectorAll(`#${tab} > .unternav button`).forEach(b => b.classList.toggle('aktiv', b.dataset.teil === teil));
  document.querySelectorAll(`#${tab} > .teil`).forEach(t => t.classList.toggle('aktiv', t.id === `${tab}-${teil}`));
  if (tab === 'multistream') $('#ms-sichern').hidden = !['ziele', 'uebertragung'].includes(teil);
}
function zeigeTeil(tab, teil) {
  teilMarkieren(tab, teil);
  location.hash = tab + '/' + teil;
  if (teilLaden[tab]) versuch(teilLaden[tab])();
}
document.querySelectorAll('.unternav [data-teil]').forEach(b => b.onclick = () => zeigeTeil(b.closest('.tab').id, b.dataset.teil));

// Links wie #dienste und die Zurück-Taste des Browsers (#hilfe/… macht hilfe.js)
// Seiten, die umgezogen sind: alte Links und Lesezeichen führen zur neuen
const UMGEZOGEN = { '#community/zitate': '#befehle/zitate' };
const umziehen = () => { const neu = UMGEZOGEN[location.hash]; if (neu) history.replaceState(null, '', neu); };
window.addEventListener('hashchange', () => {
  umziehen();
  const [tab, teil] = adresse(), b = tab && tabKnopf(tab);
  if (!b || b.hidden || tab === 'hilfe' && teil) return;
  if (!$('#' + tab).classList.contains('aktiv')) b.click();
  else if (teil && teilKnopf(tab, teil) && teilVon(tab) !== teil) zeigeTeil(tab, teil);
});

let status = { modules: {}, ops: [], events: {} };
let ich = null;
// Standort des Servers und öffentliche Adresse für Kick und Ko-fi: {standort, adresse, tailscale?}
let netz = { standort: 'heimnetz', adresse: null };
const ladeNetz = async () => { netz = await api('GET', 'internet').catch(() => netz); return netz; };
const WS_ART = location.protocol === 'https:' ? 'wss' : 'ws';

async function ladeIch() {
  [ich] = await Promise.all([api('GET', 'me'), ladeNetz()]);
  $('#ich').hidden = $('#zweitfaktor-knopf').hidden = ich.openMode;
  $('#ich').textContent = ich.display === ich.name ? `angemeldet als ${ich.name}` : `angemeldet als ${ich.display} (${ich.name})`;
  $('#tab-benutzer').hidden = !ich.admin;
  $('#tab-benutzer').textContent = ich.admin ? 'Benutzer & Update' : 'Benutzer';
  updateHinweis();
}

$('#konto-knopf').onclick = versuch(async () => {
  if (!ich) await ladeIch();
  const r = await formDialog('Mein Konto', [
    { name: 'display', label: 'Anzeigename' },
    { name: 'wsPassword', label: 'WebSocket-Passwort für deine Overlays (leer = ohne). Nach einer Änderung hilft dir der Server, die Adressen in OBS zu erneuern.' },
    { name: 'password', type: 'password', label: 'Neues Login-Passwort (leer lassen für unverändert)' },
  ], { display: ich.display, wsPassword: ich.wsPassword || '' });
  if (!r) return;
  const body = { display: r.display, wsPassword: r.wsPassword };
  if (r.password) {
    body.password = r.password;
  }
  const wsNeu = body.wsPassword.trim() !== (ich.wsPassword || '');
  await api('PUT', 'me', body);
  toast(body.password ? 'Gespeichert. Bitte mit dem neuen Passwort neu anmelden.' : 'Gespeichert');
  await ladeIch();
  setTimeout(ladeStatus, 1200);
  if (wsNeu) await obsAdressen();
});

$('#ich').onclick = () => $('#konto-knopf').click();

// Zweiter Faktor: nach dem Passwort ein Code aus einer Authenticator-App
$('#zweitfaktor-knopf').onclick = versuch(async () => {
  await ladeIch();
  const an = ich.zweitfaktor;
  const neu = an ? null : await api('POST', 'zweitfaktor/neu');
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog';
  dlg.innerHTML = `<form><h2>Zweiter Faktor</h2>
    ${an ? `<p>Der zweite Faktor ist eingeschaltet. Zum Ausschalten einen aktuellen Code aus der App eingeben.</p>
    <p class="hinweis">Für ein neues App-Passwort ausschalten und wieder einschalten.</p>`
    : `<p>Zusätzlich zum Passwort fragt die Weboberfläche dann einen Code aus einer Authenticator-App ab, je Browser alle 30 Tage. Das lohnt sich vor allem, wenn der Server im Internet steht.</p>
    <p>Diesen QR-Code mit der App scannen:</p>
    <div class="zf-bild">${neu.bild}</div>
    <p class="hinweis">Oder von Hand eintragen: <code>${esc(neu.geheim.replace(/(.{4})(?=.)/g, '$1 '))}</code></p>`}
    <label>Code aus der App <input name="code" inputmode="numeric" autocomplete="one-time-code" maxlength="7" required></label>
    <div class="knoepfe"><button class="primaer">${an ? 'Ausschalten' : 'Einschalten'}</button><button type="button" id="zf-zu">Abbrechen</button></div></form>`;
  document.body.appendChild(dlg);
  dlg.showModal();
  dlg.addEventListener('close', () => dlg.remove());
  dlg.querySelector('#zf-zu').onclick = () => dlg.close();
  dlg.querySelector('form').onsubmit = versuch(async e => {
    e.preventDefault();
    const code = e.target.code.value;
    if (an) {
      await api('DELETE', 'zweitfaktor', { code });
      toast('Der zweite Faktor ist ausgeschaltet');
      dlg.close();
    } else {
      const r = await api('POST', 'zweitfaktor', { geheim: neu.geheim, code });
      dlg.innerHTML = `<h2>Zweiter Faktor eingeschaltet</h2>
        <p>Programme können keinen Code eingeben. Trage im Stream-Deck-Plugin statt deines Passworts dieses App-Passwort ein. Es wird nur jetzt angezeigt:</p>
        <p><code>${esc(r.appPasswort)}</code></p>
        <p class="hinweis">Handy verloren? Auf dem Server eine leere Datei <code>zweitfaktor-aus</code> in den Ordner <code>schluessel/</code> legen und neu starten.</p>
        <div class="knoepfe"><button class="primaer" id="zf-kopieren">Kopieren</button><button id="zf-zu">Schließen</button></div>`;
      dlg.querySelector('#zf-zu').onclick = () => dlg.close();
      dlg.querySelector('#zf-kopieren').onclick = () => kopieren(r.appPasswort);
    }
    await ladeIch();
  });
});
$('#assistent-knopf').onclick = versuch(() => asStarten());

// ---------- Übersicht ----------
const punkt = an => `<span class="punkt ${an ? 'an' : ''}"></span>`;
const zumTab = tab => tabKnopf(tab).click();

function kachel(id, titel, an, zeilen, knoepfe) {
  $(id).className = 'kachel ' + (an === null ? '' : an ? 'gut' : 'schlecht');
  $(id).innerHTML = `<div class="kachel-kopf">${an === null ? '' : punkt(an)}<h2>${titel}</h2></div>
    <div class="kachel-inhalt">${zeilen}</div><div class="kachel-knoepfe">${knoepfe}</div>`;
}

async function ladeStatus() {
  status = await api('GET', 'status');
  const m = status.modules;
  $('#ue-version').textContent = `${status.name} ${status.version}`;
  $('#menue-version').textContent = `Version ${status.version}`;
  const hinweise = [];

  // Twitch
  const tw = m.twitch || {};
  if (!tw.configured) {
    kachel('#k-twitch', 'Twitch', false, netz.programm ? '<p>Einmalig fehlt noch die Client-ID deiner Twitch-Anwendung.</p>' : '<p>TWITCH_CLIENT_ID fehlt in der <code>.env</code>.</p>',
      (netz.programm ? '<button class="klein" id="tw-client-id">Client-ID eintragen</button>' : '') + '<a class="knopf" href="#hilfe/twitch">Anleitung</a>');
    if (netz.programm) $('#tw-client-id').onclick = versuch(twitchClientId);
  } else {
    const konto = (rolle, titel) => {
      const a = tw[rolle];
      return `<p class="zeile"><span><b>${titel}:</b> ${a ? esc(a.name) : '<span class="hinweis">nicht verbunden</span>'}</span>${a
        ? `<button class="klein gefahr" data-logout="${rolle}" title="trennen">✕</button>` : `<button class="klein" data-login="${rolle}">anmelden</button>`}</p>`;
    };
    kachel('#k-twitch', 'Twitch', !!(tw.broadcaster && tw.eventsub),
      konto('broadcaster', 'Kanal') + konto('bot', 'Bot') + `<p class="hinweis">Ereignisse ${tw.eventsub ? 'kommen an' : 'getrennt'}</p>`, '');
    if (tw.broadcaster && (tw.missingScopes || []).length) {
      hinweise.push(`<div class="ue-hinweis">Für neue Funktionen fehlen Twitch-Berechtigungen. <button data-login="broadcaster">Kanal neu anmelden</button></div>`);
    }
    const p = tw.pendingLogin;
    if (p) {
      hinweise.push(`<div class="ue-hinweis ue-code"><div>Öffne <a href="${esc(p.verificationUri)}" target="_blank" rel="noopener">${esc(p.verificationUri)}</a> und gib diesen Code ein (angemeldet als ${p.role === 'bot' ? 'Bot-Konto' : 'Kanal'}):</div>
        <div class="code-box">${esc(p.userCode)}</div><div class="hinweis">Die Seite merkt von selbst, wenn es geklappt hat.</div></div>`);
    }
  }

  if (ich && ich.passwortSchwach) hinweise.push('<div class="ue-hinweis">Der Server steht im Internet, dein Passwort ist dafür zu kurz. Bitte unter <b>Mein Konto</b> ein neues mit mindestens 12 Zeichen setzen.</div>');

  // OBS
  const o = m.obs || {};
  kachel('#k-obs', 'OBS', o.enabled ? !!o.connected : null,
    `<p>${o.enabled ? esc(o.info || (o.connected ? 'verbunden' : 'getrennt')) : '<span class="hinweis">nicht eingerichtet</span>'}</p>${o.enabled && o.host ? `<p class="hinweis">${esc(o.host)}:${esc(o.port)}</p>` : ''}`,
    '<a class="knopf" href="#obs/verbindung">Einstellen</a>');

  // Overlays / WebSocket
  const w = m.websocket || {};
  kachel('#k-overlays', 'Overlays', null,
    `<p><b>${w.clients || 0}</b> Overlay${w.clients === 1 ? '' : 's'} verbunden</p><p class="hinweis">WebSocket-Port ${esc(w.port)} · ${w.password ? 'mit Passwort' : 'ohne Passwort'}</p>`,
    '<button id="ue-overlays">Overlays</button><button id="ue-verbindung">Verbindungsdaten</button>');
  $('#ue-overlays').onclick = () => zumTab('overlays');
  $('#ue-verbindung').onclick = () => verbindungsdaten(w);

  // Dienste: Kurzfassung, verwaltet wird im Tab Dienste
  const d = m.donations || {};
  kachel('#k-dienste', 'Dienste', null, [['streamelements', 'StreamElements'], ['streamlabs', 'Streamlabs'], ['kofi', 'Ko-fi'], ['paypal', 'PayPal']].map(([key, name]) => {
    const x = d[key] || {}, ok = key === 'kofi' ? x.hasToken : x.connected;
    return `<p title="${esc(x.info || '')}">${x.enabled ? punkt(ok) : '<span class="punkt aus"></span>'}${name} <span class="hinweis">${!x.enabled ? 'aus' : ok ? 'verbunden' : 'nicht verbunden'}</span></p>`;
  }).join(''), '<button id="ue-dienste">Alle Dienste verwalten</button>');
  $('#ue-dienste').onclick = () => zumTab('dienste');

  $('#ue-hinweise').innerHTML = hinweise.join('');
  updateHinweis();
  toolHinweis();
  document.querySelectorAll('#uebersicht [data-login]').forEach(b => b.onclick = versuch(async () => { await op('twitch.startLogin', { role: b.dataset.login }); ladeStatus(); }));
  document.querySelectorAll('#uebersicht [data-logout]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Konto wirklich trennen?')) return;
    await op('twitch.logout', { role: b.dataset.logout }); ladeStatus();
  }));
  ladeZahlen().catch(() => {});
  clearTimeout(ladeStatus.timer);
  if (tw.pendingLogin) ladeStatus.timer = setTimeout(() => ladeStatus().catch(() => {}), 3000);
}

// kleine Zahlenleiste: was ist eingerichtet?
async function ladeZahlen() {
  const [a, c, t, top, hist] = await Promise.all([api('GET', 'actions'), api('GET', 'commands'), api('GET', 'timers'), op('points.top', { count: 1000 }).catch(() => []), op('core.history', { limit: 300 }).catch(() => [])]);
  const z = (n, text, tab) => `<a href="#${tab}" data-ztab="${tab}"><b>${n}</b> ${text}</a>`;
  $('#ue-zahlen').innerHTML = z(a.filter(x => x.enabled).length, 'Actions', 'actions') + z(c.filter(x => x.enabled).length, 'Befehle', 'befehle')
    + z(t.filter(x => x.enabled).length, 'Timer', 'timer') + z(top.length, 'Zuschauer', 'community')
    + z(hist.length, 'Läufe', 'log') + (hist.some(r => !r.ok) ? `<a href="#log" data-zfehler="1" class="fehler"><b>${hist.filter(r => !r.ok).length}</b> Fehler</a>` : '');
  $('#ue-zahlen').querySelectorAll('[data-ztab]').forEach(x => x.onclick = e => { e.preventDefault(); zumTab(x.dataset.ztab); if (x.dataset.ztab === 'log') zeigeTeil('log', 'verlauf'); });
  $('#ue-zahlen').querySelectorAll('[data-zfehler]').forEach(x => x.onclick = e => { e.preventDefault(); zumTab('log'); $('#verlauf-nur-fehler').checked = true; zeigeTeil('log', 'verlauf'); });
  zeigeFehlerZahl(hist);
}

// Nur beim Programm: Es startet danach neu, die Seite wartet darauf.
async function twitchClientId() {
  const r = await formDialog('Twitch-Anwendung', [{ name: 'id', label: 'Client-ID von dev.twitch.tv/console/apps (Client-Typ „Öffentlich“)' }], { id: '' });
  if (!r) return;
  await api('POST', 'programm', { twitchClientId: r.id });
  toast('Gespeichert, das Programm startet kurz neu …');
  const warten = async () => { try { await api('GET', 'me'); location.reload(); } catch (e) { setTimeout(warten, 1000); } };
  setTimeout(warten, 4000);
}

async function obsEinstellen() {
  const o = (status.modules || {}).obs || {};
  const r = await formDialog('OBS verbinden', [
    { name: 'enabled', type: 'checkbox', label: 'mit OBS verbinden' },
    { name: 'host', label: netz.programm ? 'IP-Adresse des PCs mit OBS (127.0.0.1 = dieser PC)' : 'IP-Adresse des Streaming-PCs', placeholder: netz.programm ? '127.0.0.1' : '192.168.0.20' },
    { name: 'port', type: 'number', label: 'Port (OBS: Werkzeuge → WebSocket-Servereinstellungen)' },
    { name: 'password', type: 'password', label: 'Passwort', placeholder: o.hasPassword ? 'gesetzt – leer lassen für unverändert' : 'kein Passwort' },
  ], { enabled: true, host: o.host || (netz.programm ? '127.0.0.1' : ''), port: o.port || 4455 });
  if (!r) return;
  const body = { enabled: r.enabled, host: r.host.trim() || (netz.programm ? '127.0.0.1' : ''), port: r.port || 4455 };
  if (r.password) body.password = r.password;
  await op('obs.configure', body);
  toast('OBS-Einstellungen gespeichert');
  setTimeout(ladeStatus, 1500);
}

function verbindungsdaten(w) {
  const host = location.hostname, port = w.port || 8080;
  const pw = ich && ich.wsPassword ? '&passwort=' + encodeURIComponent(ich.wsPassword) : '';
  const d = $('#dialog'), f = $('#dialog-form');
  f.innerHTML = `<h2>Verbindungsdaten für Overlays</h2>
    <p><b>Am einfachsten:</b> im Tab <i>Overlays</i> gibt es fertige Adressen für OBS, da muss nichts angehängt werden.</p>
    <p>Overlays verbinden sich mit <code>${WS_ART}://${esc(host)}:${esc(port)}${esc(w.path || '')}</code>, wie mit Streamer.bot, nur mit der Adresse dieses Servers statt 127.0.0.1.</p>
    <p>Für Overlays von woanders an die URL anhängen:<br><code>?host=${esc(host)}&amp;port=${esc(port)}&amp;endpoint=${esc(w.path || '/u/' + (ich ? ich.name : ''))}${esc(pw)}</code></p>
    ${ich && ich.userCount > 1 ? '<p class="hinweis">Auf diesem Server gibt es mehrere Benutzer. Dein Overlay findet über <code>endpoint=/u/dein-name</code> oder dein WebSocket-Passwort zu dir.</p>' : ''}
    <div class="knoepfe" style="margin-top:12px"><button value="" class="primaer">Schließen</button></div>`;
  d.onclose = null;
  d.showModal();
}

// Letzte Ereignisse (aus dem Live-Log-Strom)
const letzte = [];
function merkeEreignis(e) {
  if (!e.public || /\.(ChatMessage|Event)$|^Obs\.|^General\./.test(e.event)) return;
  letzte.unshift(e);
  letzte.length = Math.min(letzte.length, 8);
  $('#ue-ereignisse').innerHTML = letzte.map(x => {
    const y = x.args || {};
    const wer = y.user || y.userName || y.from || '';
    const was = y.formattedAmount || (y.bits ? y.bits + ' Bits' : y.viewers ? y.viewers + ' Zuschauer' : y.rewardName || y.title || '');
    const name = typeof ActionEditor !== 'undefined' && ActionEditor.triggerName ? ActionEditor.triggerName(x.event) : x.event;
    return `<li><span class="zeit">${esc(new Date(x.time).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' }))}</span><span class="was">${esc(name)}</span><span>${esc(wer)}${was ? ' <span class="hinweis">· ' + esc(String(was)) + '</span>' : ''}</span></li>`;
  }).join('');
}
$('#ue-zum-log').onclick = e => { e.preventDefault(); zumTab('log'); };

// Test-Ereignis: passende Felder zeigen
const TEST_FELDER = {
  Follow: [], Sub: ['tier'], ReSub: ['amount', 'tier'], GiftSub: ['recipient', 'tier'], GiftBomb: ['amount', 'tier'], Cheer: ['amount'], Raid: ['amount'],
  Chat: ['recipient'], Reward: ['recipient', 'amount'], Timeout: ['amount'], Ban: [], ShoutoutReceived: ['amount'], AdRun: ['amount'],
};
const TEST_PLATZ = { ReSub: 'Monate', GiftBomb: 'Anzahl Subs', Cheer: 'Bits', Raid: 'Zuschauer', Chat: 'Chat-Text', Reward: 'Belohnung', GiftSub: 'Empfänger', Timeout: 'Sekunden', ShoutoutReceived: 'Zuschauer', AdRun: 'Sekunden' };
function testFelder() {
  const f = $('#test-form'), t = f.type.value;
  const felder = t.startsWith('spende:') ? ['amount', 'recipient'] : (TEST_FELDER[t] || ['amount', 'recipient']);
  for (const n of ['amount', 'recipient', 'tier']) f[n].hidden = !felder.includes(n);
  f.amount.placeholder = t.startsWith('spende:') ? 'Betrag (5)' : (TEST_PLATZ[t] || 'Anzahl');
  f.recipient.placeholder = t.startsWith('spende:') ? 'Nachricht' : (TEST_PLATZ[t] || 'Text');
}
$('#test-form').type.onchange = testFelder;
testFelder();

$('#test-form').onsubmit = versuch(async e => {
  e.preventDefault();
  const f = e.target;
  if (f.type.value.startsWith('spende:')) {
    await op('donations.testEvent', { type: f.type.value.slice(7), user: f.user.value, amount: Number(f.amount.value) || 5, message: f.recipient.value });
  } else {
    await op('twitch.testEvent', { type: f.type.value, user: f.user.value, amount: Number(f.amount.value) || 1, recipient: f.recipient.value, tier: f.tier.value });
  }
  toast('Test-Ereignis ' + f.type.selectedOptions[0].textContent + ' ausgelöst');
});

$('#import-datei').onchange = versuch(async e => {
  const file = e.target.files[0];
  if (!file) return;
  const data = JSON.parse(await file.text());
  const r = await api('POST', 'import', data);
  const c = r.community || {};
  toast(`Importiert: ${r.actions} Actions, ${r.commands} Befehle, ${r.timers} Timer, ${r.globals || 0} Variablen` + (c.viewers || c.quotes ? `, ${c.viewers || 0} Zuschauer, ${c.quotes || 0} Zitate` : ''));
  e.target.value = '';
});

// ---------- Spenden einrichten ----------
async function spendeEinrichten(key, d) {
  const x = d[key] || {};
  if (key === 'streamelements' || key === 'streamlabs') {
    const se = key === 'streamelements';
    const r = await formDialog(se ? 'StreamElements verbinden' : 'Streamlabs verbinden', [
      { name: 'enabled', type: 'checkbox', label: 'Spenden empfangen' },
      { name: 'token', type: 'password', label: se
        ? 'JWT-Token: streamelements.com → Profilbild → Kanal → „Show secrets“ → JWT Token kopieren'
        : 'Socket-API-Token: streamlabs.com → Einstellungen → API-Einstellungen → API Tokens → „Your Socket API Token“',
        placeholder: x.hasToken ? 'gesetzt – leer lassen für unverändert' : 'Token einfügen' },
    ], { enabled: x.enabled || !x.hasToken });
    if (!r) return;
    const body = { enabled: r.enabled };
    if (r.token.trim()) body.token = r.token.trim();
    await op('donations.configure', { [key]: body });
    toast('Gespeichert, verbinde …');
    setTimeout(ladeStatus, 2500);
    return;
  }
  if (key === 'paypal') return paypalEinrichten(x);
  // Ko-fi
  const { adresse } = await ladeNetz();
  const r = await formDialog('Ko-fi verbinden', [
    { name: 'enabled', type: 'checkbox', label: 'Ko-fi-Spenden empfangen' },
    { name: 'verificationToken', label: 'Verification Token: ko-fi.com → Einstellungen → More → API → „Advanced“ → Verification Token', placeholder: x.hasToken ? 'gesetzt – leer lassen für unverändert' : 'Token einfügen' },
    { name: 'pfad', label: adresse ? 'Webhook-Adresse, bei Ko-fi unter „Webhook URL“ eintragen'
      : 'Webhook-Adresse: Ko-fi braucht eine Adresse aus dem Internet. Schalte dafür unter Dienste „Adresse für Kick und Ko-fi“ ein, dann steht sie hier komplett. Bisher nur der hintere Teil' },
    { name: 'newKey', type: 'checkbox', label: 'Neuen geheimen Pfad erzeugen (alte Adresse geht dann nicht mehr)' },
  ], { enabled: x.enabled || !x.hasToken, pfad: (adresse || '') + (x.hookPath || '') });
  if (!r) return;
  const body = { enabled: r.enabled, newKey: r.newKey };
  if (r.verificationToken.trim()) body.verificationToken = r.verificationToken.trim();
  await op('donations.configure', { kofi: body });
  toast('Ko-fi gespeichert');
  ladeStatus();
}

async function paypalEinrichten(x) {
  const { adresse } = await ladeNetz();
  const r = await formDialog('PayPal verbinden', [
    { name: 'enabled', type: 'checkbox', label: 'Spenden über PayPal annehmen (braucht ein PayPal-Geschäftskonto)' },
    { name: 'clientId', label: 'Client-ID: developer.paypal.com → Apps & Credentials → „Live“ → Create App' },
    { name: 'secret', type: 'password', label: 'Secret: steht in derselben App unter der Client-ID', placeholder: x.hasToken ? 'gesetzt – leer lassen für unverändert' : 'Secret einfügen' },
    { name: 'waehrung', type: 'select', label: 'Währung', options: ['EUR', 'USD', 'GBP', 'CHF', 'CAD', 'AUD', 'SEK', 'NOK', 'DKK', 'PLN', 'CZK'].map(w => [w, w]) },
    { name: 'minimum', label: 'Kleinster Betrag' },
    { name: 'chat', type: 'checkbox', label: 'Spendenlink im Chat: Zuschauer schreiben den Befehl mit Betrag und Nachricht' },
    { name: 'befehl', label: 'Chatbefehl' },
    { name: 'seite', type: 'checkbox', label: 'Spendenseite einschalten, z. B. für das Twitch-Panel' },
    { name: 'pfad', label: adresse ? 'Adresse der Spendenseite' : 'Adresse der Spendenseite: Dafür braucht der Server eine Adresse aus dem Internet. Schalte unter Dienste „Adresse für Kick und Ko-fi“ ein. Der Chatbefehl geht auch ohne' },
    { name: 'sandbox', type: 'checkbox', label: 'Testmodus: PayPal-Sandbox mit eigenen Zugangsdaten, ohne echtes Geld' },
  ], { ...x, enabled: x.enabled || !x.hasToken, minimum: String(x.minimum ?? 1).replace('.', ','), pfad: x.pfad ? (adresse || '') + x.pfad : 'erscheint nach dem Speichern' });
  if (!r) return;
  const { pfad, ...body } = r;
  body.minimum = Number(r.minimum.trim().replace(',', '.')) || 1;
  await op('donations.configure', { paypal: body });
  toast('Gespeichert, verbinde …');
  setTimeout(ladeStatus, 2500);
}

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

// Bearbeiten übernimmt der grafische Editor (editor.js)
function zeigeAction(a) {
  aktuelleAction = a;
  zeigeActionListe();
  ActionEditor.zeige(a);
}

$('#action-neu').onclick = () => zeigeAction({ id: uuid(), name: 'Neue Action', group: '', enabled: true, triggers: [], subActions: [] });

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
  'Punkte geben': { type: 'call', op: 'points.add', params: { user: '%userName%', amount: 100 } },
  'Punkte abfragen': { type: 'call', op: 'points.get', params: { user: '%userName%' }, into: 'punkteInfo' },
  'Zufälliges Zitat holen (in %zitat%)': { type: 'call', op: 'quotes.format', params: {}, into: 'zitat' },
  'Discord-Nachricht': { type: 'call', op: 'discord.send', params: { webhook: '', content: '%user% hat gerade etwas Tolles gemacht!' } },
  'Discord: als Bot schreiben': { type: 'call', op: 'discord.botSend', params: { channel: 'allgemein', content: 'Willkommen %user%!' } },
  'Discord: Rolle vergeben': { type: 'call', op: 'discord.addRole', params: { user: '%userId%', role: '' } },
  'Nutzer in Gruppe aufnehmen': { type: 'call', op: 'groups.add', params: { group: 'Stammzuschauer', user: '%userName%' } },
  'Chat-Modus (Emote-only)': { type: 'call', op: 'twitch.chatSettings', params: { emoteOnly: true } },
};

// ---------- Formular-Dialog ----------
function formDialog(titel, felder, werte) {
  return new Promise(resolve => {
    const d = $('#dialog'), f = $('#dialog-form');
    f.innerHTML = `<h2>${esc(titel)}</h2><div class="formular">` + felder.map(x => {
      const v = werte[x.name];
      if (x.type === 'checkbox') return `<label><input type="checkbox" name="${x.name}" ${v ? 'checked' : ''}> ${esc(x.label)}</label>`;
      if (x.type === 'textarea') return `<label>${esc(x.label)}<textarea name="${x.name}" rows="8" placeholder="${esc(x.placeholder || '')}">${esc(v ?? '')}</textarea></label>`;
      if (x.type === 'select') return `<label>${esc(x.label)}<select name="${x.name}">${x.options.map(o => `<option value="${o[0]}" ${o[0] === v ? 'selected' : ''}>${esc(o[1])}</option>`).join('')}</select></label>`;
      return `<label>${esc(x.label)}<input name="${x.name}" type="${x.type || 'text'}" autocomplete="${x.type === 'password' ? 'new-password' : 'off'}" value="${esc(v ?? '')}" placeholder="${esc(x.placeholder || '')}"></label>`;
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
    d.returnValue = '';   // sonst gilt Esc nach einem früheren „Speichern“ auch als Speichern
    d.showModal();
  });
}

// ---------- Import aus Streamer.bot ----------
$('#sb-import-knopf').onclick = () => {
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog sb-import';
  dlg.innerHTML = `<h2>Aus Streamer.bot importieren</h2>
    <div id="sbi-schritt1">
      <p class="hinweis">In Streamer.bot: Actions markieren → Rechtsklick → <i>Export</i> → Text kopieren. Hier einfügen. Auch Import-Texte aus dem Internet (beginnen mit <code>U0JBRR</code>) und die Datei <code>data/actions.json</code> gehen.</p>
      <textarea id="sbi-text" rows="8" placeholder="U0JBRR…"></textarea>
      <div class="knoepfe" style="margin-top:10px"><button id="sbi-pruefen" class="primaer">Prüfen</button>
        <label class="knopf">Datei wählen <input type="file" id="sbi-datei" accept=".txt,.json,.sb" hidden></label>
        <button id="sbi-zu">Abbrechen</button></div>
    </div>
    <div id="sbi-schritt2" hidden></div>`;
  document.body.appendChild(dlg);
  dlg.showModal();
  dlg.addEventListener('close', () => dlg.remove());
  const q = sel => dlg.querySelector(sel);
  q('#sbi-zu').onclick = () => dlg.close();
  q('#sbi-datei').onchange = async e => { const f = e.target.files[0]; if (f) q('#sbi-text').value = await f.text(); };
  q('#sbi-pruefen').onclick = versuch(async () => {
    const text = q('#sbi-text').value.trim();
    if (!text) throw new Error('Bitte zuerst den Import-Text einfügen');
    const r = await api('POST', 'import/streamerbot', { text });
    const meta = r.meta || {};
    const zeilen = r.report.map((a, i) => {
      const anteil = a.steps ? Math.round(a.converted / a.steps * 100) : 100;
      const klasse = a.csharp > a.csharpOk || a.converted < a.steps ? 'teil' : 'voll';
      const cs = !a.csharp ? '' : a.csharpOk === a.csharp
        ? `<br><span class="hinweis">${a.csharp}× C#-Code, automatisch übersetzt</span>`
        : `<br><span class="hinweis">${a.csharp}× C#-Code, ${a.csharpOk ? a.csharpOk + ' davon ' : ''}${a.csharp - a.csharpOk} von Hand prüfen</span>`;
      return `<tr><td><input type="checkbox" data-sbi="${i}" checked></td>
        <td><b>${esc(a.name)}</b>${a.group ? `<br><span class="hinweis">${esc(a.group)}</span>` : ''}${a.exists ? '<br><span class="marke-warn">gibt es schon</span>' : ''}</td>
        <td>${a.triggers}</td><td class="${klasse}">${a.converted} von ${a.steps}${a.steps ? ` (${anteil} %)` : ''}${cs}</td>
        <td>${a.warnings.length ? `<details><summary>${a.warnings.length} Hinweis${a.warnings.length > 1 ? 'e' : ''}</summary><ul>${a.warnings.map(w => `<li>${esc(w)}</li>`).join('')}</ul></details>` : '<span class="ok">alles übernommen</span>'}</td></tr>`;
    }).join('');
    const extra = [
      r.commands.length ? `<p><b>Befehle:</b> ${r.commands.map(c => esc(c.commands.join(', ')) + (c.exists ? ' <span class="marke-warn">gibt es schon</span>' : '')).join(' · ')}</p>` : '',
      r.timers.length ? `<p><b>Timer:</b> ${r.timers.map(t => esc(t.name) + ` (${t.interval} s)` + (t.exists ? ' <span class="marke-warn">gibt es schon</span>' : '')).join(' · ')}</p>` : '',
      r.notes.length ? `<ul class="hinweis">${r.notes.map(n => `<li>${esc(n)}</li>`).join('')}</ul>` : '',
    ].join('');
    const gibtsSchon = r.report.some(a => a.exists) || r.commands.some(c => c.exists) || r.timers.some(t => t.exists);
    q('#sbi-schritt1').hidden = true;
    const s2 = q('#sbi-schritt2');
    s2.hidden = false;
    s2.innerHTML = `${meta.name ? `<p><b>${esc(meta.name)}</b>${meta.author ? ' von ' + esc(meta.author) : ''}${meta.version ? ' · Version ' + esc(meta.version) : ''}${meta.description ? `<br><span class="hinweis">${esc(meta.description)}</span>` : ''}</p>` : ''}
      <div class="sbi-tabelle"><table class="tabelle"><thead><tr><th></th><th>Action</th><th>Trigger</th><th>Schritte übernommen</th><th>Hinweise</th></tr></thead><tbody>${zeilen}</tbody></table></div>
      ${extra}
      <p class="hinweis">Was es hier noch nicht gibt, landet als ausgeschalteter Kommentar in der Action. C#-Code wird automatisch nach JavaScript übersetzt. Klappt das nicht vollständig, bleibt der Skript-Schritt ausgeschaltet und die Stellen zum Prüfen stehen oben im Code.</p>
      ${gibtsSchon ? '<label><input type="checkbox" id="sbi-ueberschreiben"> Vorhandene mit gleichem Namen überschreiben (sonst werden sie übersprungen)</label>' : ''}
      <div class="knoepfe" style="margin-top:10px"><button id="sbi-los" class="primaer">Übernehmen</button><button id="sbi-zurueck">Zurück</button><button id="sbi-zu2">Abbrechen</button></div>`;
    q('#sbi-zurueck').onclick = () => { s2.hidden = true; q('#sbi-schritt1').hidden = false; };
    q('#sbi-zu2').onclick = () => dlg.close();
    q('#sbi-los').onclick = versuch(async () => {
      const only = [...dlg.querySelectorAll('[data-sbi]')].filter(x => x.checked).map(x => r.report[x.dataset.sbi].name);
      if (!only.length && !r.commands.length && !r.timers.length) throw new Error('Nichts ausgewählt');
      const erg = await api('POST', 'import/streamerbot', { text, apply: true, overwrite: !!(q('#sbi-ueberschreiben') || {}).checked, only: only.length ? only : ['\u0000'] });
      toast(`Übernommen: ${erg.actions} Actions, ${erg.commands} Befehle, ${erg.timers} Timer` + (erg.skipped ? ` (${erg.skipped} übersprungen)` : ''));
      dlg.close();
      ladeActions();
    });
  });
};

// ---------- Befehle ----------
const RECHTE = [['everyone', 'Alle'], ['subscriber', 'Abonnenten'], ['vip', 'VIPs'], ['moderator', 'Moderatoren'], ['broadcaster', 'Nur Kanal']];
const PLATTFORMEN = [['twitch', 'Twitch'], ['youtube', 'YouTube'], ['kick', 'Kick']];
// Schalter in einer Tabelle: schaltet einen Befehl oder Timer direkt um
const listenSchalter = x => `<label class="schalter" title="${x.enabled ? 'ausschalten' : 'einschalten'}"><input type="checkbox" data-an="${x.id}" aria-label="${esc(x.name)} an oder aus" ${x.enabled ? 'checked' : ''}><i></i></label>`;
function listenSchalten(box, pfad, list, neu) {
  $(box).querySelectorAll('[data-an]').forEach(c => c.onchange = versuch(async () => {
    c.disabled = true;
    try { await api('PUT', pfad + '/' + c.dataset.an, { ...list.find(x => x.id === c.dataset.an), enabled: c.checked }); } finally { neu(); }
  }));
}
function sekunden(s) {
  if (s >= 3600 && s % 3600 === 0) return s / 3600 + ' Std.';
  return s >= 60 && s % 60 === 0 ? s / 60 + ' Min.' : s + ' s';
}
async function ladeBefehle() {
  const list = await api('GET', 'commands');
  $('#befehl-liste').innerHTML = list.map(c => `<tr>
    <td>${listenSchalter(c)}</td><td>${esc(c.name)}</td><td>${esc(c.commands.join(', '))}${(c.plattformen || []).length ? ` <small class="hinweis">nur ${esc(PLATTFORMEN.filter(([p]) => c.plattformen.includes(p)).map(([, n]) => n).join(', '))}</small>` : ''}</td>
    <td>${esc((RECHTE.find(r => r[0] === c.permission) || [, c.permission])[1])}</td>
    <td>${[c.globalCooldown ? `${sekunden(c.globalCooldown)} für alle` : '', c.userCooldown ? `${sekunden(c.userCooldown)} je Zuschauer` : ''].filter(Boolean).join(', ') || '–'}</td>
    <td class="aktionen"><button class="klein" data-edit="${c.id}">Bearbeiten</button> <button data-del="${c.id}" class="klein gefahr">Löschen</button></td></tr>`).join('') || '<tr><td colspan="6" class="hinweis">Noch keine Befehle</td></tr>';
  listenSchalten('#befehl-liste', 'commands', list, ladeBefehle);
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
    ...PLATTFORMEN.map(([p, n]) => ({ name: 'pf_' + p, label: 'im Chat von ' + n, type: 'checkbox' })),
    { name: 'enabled', label: 'eingeschaltet', type: 'checkbox' },
  ], { ...c, commands: c.commands.join(', '), ...Object.fromEntries(PLATTFORMEN.map(([p]) => ['pf_' + p, !(c.plattformen || []).length || c.plattformen.includes(p)])) });
  if (!r) return;
  const an = PLATTFORMEN.map(([p]) => p).filter(p => r['pf_' + p]);
  if (!an.length) throw new Error('Bitte mindestens eine Plattform anhaken');
  for (const [p] of PLATTFORMEN) delete r['pf_' + p];
  // alle drei = überall (leere Liste)
  const body = { ...c, ...r, plattformen: an.length === PLATTFORMEN.length ? [] : an, commands: r.commands.split(',').map(s => s.trim()).filter(Boolean) };
  if (neu) await api('POST', 'commands', body); else await api('PUT', 'commands/' + c.id, body);
  ladeBefehle();
});
$('#befehl-neu').onclick = () => befehlBearbeiten(null);

// ---------- Kanalpunkte ----------
const KP_TRIGGER = 'Twitch.RewardRedemption';
// gehört der Trigger zu dieser Belohnung? (per ID oder per Name, wie im Trigger-Dialog)
const kpPasst = (t, r) => t.type === KP_TRIGGER && t.filter && (
  (t.filter.rewardId && t.filter.rewardId === r.id) ||
  (t.filter.rewardName && String(t.filter.rewardName).toLowerCase() === String(r.title).toLowerCase()));

async function ladeKanalpunkte() {
  const info = $('#kp-info');
  const liste = $('#kp-liste');
  info.textContent = 'Lade Belohnungen von Twitch …';
  let rewards, acts;
  try {
    [rewards, acts] = await Promise.all([op('twitch.rewards'), api('GET', 'actions'), sbdLaden(), OverlayAktion.laden()]);
  } catch (e) {
    liste.innerHTML = '';
    info.innerHTML = /nicht verbunden|not connected/.test(e.message)
      ? 'Verbinde zuerst deinen Twitch-Kanal in der <a href="#uebersicht" data-ztab="uebersicht">Übersicht</a>.'
      : esc(e.message);
    info.querySelectorAll('[data-ztab]').forEach(x => x.onclick = ev => { ev.preventDefault(); zumTab(x.dataset.ztab); });
    return;
  }
  actions = acts;
  const tw = (status.modules && status.modules.twitch) || {};
  const fehlt = (tw.missingScopes || []).includes('channel:manage:redemptions');
  info.innerHTML = (rewards.length ? `${rewards.length} Belohnungen.` : 'Noch keine Belohnungen.') +
    (fehlt ? ' <b>Zum Anlegen und Ändern Twitch in der Übersicht einmal neu verbinden (neues Recht „Kanalpunkte verwalten“).</b>' : '');
  const sortiert = [...acts].sort((a, b) => a.name.localeCompare(b.name));
  liste.innerHTML = rewards.map((r, i) => {
    const verkn = acts.filter(a => a.triggers.some(t => kpPasst(t, r)));
    const aktiv = verkn[0];
    const status = !r.enabled ? '<span class="kp-status aus">aus</span>' : r.paused ? '<span class="kp-status pause">pausiert</span>' : '<span class="kp-status an">an</span>';
    const schalter = r.manageable ? `<button class="klein" data-kp-an="${i}">${r.enabled ? 'Ausschalten' : 'Einschalten'}</button>
      ${r.enabled ? `<button class="klein" data-kp-pause="${i}">${r.paused ? 'Fortsetzen' : 'Pausieren'}</button>` : ''}` : '';
    return `<tr>
      <td><span class="kp-bild" style="background-color:${esc(r.color || '#444')}">${r.image ? `<img src="${esc(r.image)}" alt="">` : ''}</span></td>
      <td><b>${esc(r.title)}</b>${r.prompt ? `<br><small class="hinweis">${esc(r.prompt)}</small>` : ''}
        ${r.manageable ? '' : '<br><small class="hinweis">im Twitch-Dashboard angelegt</small>'}</td>
      <td>${Number(r.cost).toLocaleString('de-DE')}</td>
      <td>${status} ${schalter}</td>
      <td><select data-kp-action="${i}">
          <option value="">– nichts –</option>
          ${sortiert.map(a => `<option value="${a.id}" ${aktiv && aktiv.id === a.id ? 'selected' : ''}>${esc(a.name)}</option>`).join('')}
          <option value="__overlay">🎬 Overlay-Aktion wählen …</option>
          <option value="__neu">+ Neue Action anlegen …</option>
        </select>
        ${aktiv ? aktiv.subActions.filter(s => s.op === OverlayAktion.OP).map(s => `<br><small class="kp-sbd">🎬 ${esc(OverlayAktion.text(s.params || {}))}</small>`).join('') : ''}
        ${verkn.length > 1 ? `<br><small class="hinweis">und ${verkn.length - 1} weitere: ${esc(verkn.slice(1).map(a => a.name).join(', '))}</small>` : ''}
        ${sbdDaten.eintraege.filter(e => e.rewardId === r.id).map(e => `<br><small class="kp-sbd">🔊 Soundboard: ${esc(e.name)}</small>`).join('')}</td>
      <td class="kp-knoepfe">
        ${aktiv ? `<button class="klein" data-kp-oeffnen="${aktiv.id}">Action öffnen</button>` : ''}
        <button class="klein" data-kp-test="${i}" title="So tun, als hätte jemand die Belohnung eingelöst">Testen</button>
        ${r.manageable ? `<button class="klein" data-kp-edit="${i}">Bearbeiten</button> <button class="klein gefahr" data-kp-del="${i}">Löschen</button>` : ''}
      </td></tr>`;
  }).join('') || '<tr><td colspan="6" class="hinweis">Auf „+ Neue Belohnung“ klicken, um die erste anzulegen.</td></tr>';

  const neu = () => ladeKanalpunkte().catch(e => toast(e.message, true));
  liste.querySelectorAll('[data-kp-action]').forEach(sel => sel.onchange = versuch(async () => {
    const r = rewards[Number(sel.dataset.kpAction)];
    if (sel.value === '__overlay') await kpOverlay(r);
    else await kpVerknuepfen(r, sel.value);
    neu();
  }));
  liste.querySelectorAll('[data-kp-an]').forEach(b => b.onclick = versuch(async () => {
    const r = rewards[Number(b.dataset.kpAn)];
    await op('twitch.updateReward', { id: r.id, enabled: !r.enabled });
    toast(r.enabled ? 'Ausgeschaltet' : 'Eingeschaltet'); neu();
  }));
  liste.querySelectorAll('[data-kp-pause]').forEach(b => b.onclick = versuch(async () => {
    const r = rewards[Number(b.dataset.kpPause)];
    await op('twitch.updateReward', { id: r.id, paused: !r.paused });
    toast(r.paused ? 'Fortgesetzt' : 'Pausiert'); neu();
  }));
  liste.querySelectorAll('[data-kp-oeffnen]').forEach(b => b.onclick = () => {
    zumTab('actions');
    const a = actions.find(x => x.id === b.dataset.kpOeffnen);
    if (a) zeigeAction(a);
  });
  liste.querySelectorAll('[data-kp-test]').forEach(b => b.onclick = versuch(async () => {
    const r = rewards[Number(b.dataset.kpTest)];
    const name = (ich && ich.name) || 'TestUser';
    await op('core.emit', { source: 'Twitch', type: 'RewardRedemption', args: {
      user: name, userName: name.toLowerCase(), userId: '0', rewardId: r.id, rewardName: r.title, rewardCost: r.cost,
      rewardPrompt: r.prompt || '', redemptionId: 'test', rawInput: r.inputRequired ? 'Testtext' : '', input0: r.inputRequired ? 'Testtext' : '', isTest: true } });
    toast(`Test-Einlösung „${r.title}“ ausgelöst`);
  }));
  liste.querySelectorAll('[data-kp-edit]').forEach(b => b.onclick = () => kpBearbeiten(rewards[Number(b.dataset.kpEdit)]));
  liste.querySelectorAll('[data-kp-del]').forEach(b => b.onclick = versuch(async () => {
    const r = rewards[Number(b.dataset.kpDel)];
    if (!confirm(`Belohnung „${r.title}“ bei Twitch löschen?`)) return;
    await op('twitch.deleteReward', { id: r.id });
    await kpVerknuepfen(r, '');
    toast('Gelöscht'); neu();
  }));
}

// neue Action nur für diese Belohnung; andere Verknüpfungen werden gelöst
async function kpNeueAction(r, subActions) {
  let name = 'Kanalpunkte: ' + r.title, n = 2;
  while (actions.some(a => a.name.toLowerCase() === name.toLowerCase())) name = `Kanalpunkte: ${r.title} (${n++})`;
  const a = await api('POST', 'actions', {
    name, group: 'Kanalpunkte', enabled: true,
    triggers: [{ type: KP_TRIGGER, enabled: true, filter: { rewardId: r.id } }], subActions,
  });
  for (const x of actions.filter(x => x.triggers.some(t => kpPasst(t, r)))) {
    await api('PUT', 'actions/' + x.id, { ...x, triggers: x.triggers.filter(t => !kpPasst(t, r)) });
  }
  return a;
}

// Overlay-Aktion direkt für eine Belohnung wählen, ohne Umweg über den Action-Editor
function kpOverlay(r) {
  // Hat die Belohnung schon eine so angelegte Action, wird sie geändert statt eine zweite angelegt
  const alt = actions.find(a => a.group === 'Kanalpunkte' && a.triggers.length === 1 && kpPasst(a.triggers[0], r) &&
    a.subActions.length === 1 && a.subActions[0].op === OverlayAktion.OP);
  const p = alt ? { ...alt.subActions[0].params } : OverlayAktion.neu();
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog';
  dlg.innerHTML = `<h2>Overlay-Aktion für „${esc(r.title)}“</h2>
    <p class="hinweis">Das passiert bei jeder Einlösung. <code>%user%</code> ist, wer eingelöst hat, <code>%rawInput%</code> der eingegebene Text.</p>
    <div class="ae-felder" id="kp-oa"></div>
    <div class="knoepfe" style="margin-top:12px"><button id="kp-oa-ok" class="primaer">Übernehmen</button><button id="kp-oa-zu">Abbrechen</button></div>`;
  document.body.appendChild(dlg);
  const zeichnen = () => {
    const el = dlg.querySelector('#kp-oa');
    el.innerHTML = OverlayAktion.felder(p);
    OverlayAktion.binde(el, p, zeichnen);
  };
  zeichnen();
  dlg.showModal();
  return new Promise(fertig => {
    dlg.onclose = () => { dlg.remove(); fertig(); };
    dlg.querySelector('#kp-oa-zu').onclick = () => dlg.close();
    dlg.querySelector('#kp-oa-ok').onclick = versuch(async () => {
      if (alt) await api('PUT', 'actions/' + alt.id, { ...alt, subActions: [{ ...alt.subActions[0], params: p }] });
      else await kpNeueAction(r, [{ type: 'call', op: OverlayAktion.OP, params: p }]);
      toast('Verknüpft');
      dlg.close();
    });
  });
}

// Action für eine Belohnung festlegen: alte Verknüpfungen weg, neue dazu
async function kpVerknuepfen(r, actionId) {
  if (actionId === '__neu') {
    const a = await kpNeueAction(r, [{ type: 'call', op: 'twitch.sendMessage', params: { message: '%user% hat „%rewardName%“ eingelöst!' } }]);
    toast('Action angelegt, jetzt nach Wunsch anpassen');
    actions = await api('GET', 'actions');
    zumTab('actions');
    const neu = actions.find(x => x.id === a.id);
    if (neu) zeigeAction(neu);
    return;
  }
  for (const x of actions) {
    const ohne = x.triggers.filter(t => !kpPasst(t, r));
    const soll = x.id === actionId;
    if (soll) ohne.push({ type: KP_TRIGGER, enabled: true, filter: { rewardId: r.id } });
    if (soll || ohne.length !== x.triggers.length) await api('PUT', 'actions/' + x.id, { ...x, triggers: ohne });
  }
  toast(actionId ? 'Verknüpft' : 'Verknüpfung entfernt');
}

const kpBearbeiten = versuch(async r => {
  const neu = !r;
  const w = r ? { ...r, prompt: r.prompt || '', color: r.color || '#9147FF' }
    : { title: '', cost: 100, prompt: '', color: '#9147FF', cooldown: 0, maxPerStream: 0, maxPerUser: 0, inputRequired: false, skipQueue: true, enabled: true };
  const x = await formDialog(neu ? 'Neue Kanalpunkte-Belohnung' : 'Belohnung bearbeiten', [
    { name: 'title', label: 'Name (höchstens 45 Zeichen)', placeholder: 'z. B. Hydrate!' },
    { name: 'cost', label: 'Kosten in Kanalpunkten', type: 'number' },
    { name: 'prompt', label: 'Beschreibung (optional)', placeholder: 'Was passiert, wenn man sie einlöst?' },
    { name: 'color', label: 'Farbe', type: 'color' },
    { name: 'cooldown', label: 'Abklingzeit in Sekunden (0 = keine)', type: 'number' },
    { name: 'maxPerStream', label: 'Höchstens so oft pro Stream (0 = unbegrenzt)', type: 'number' },
    { name: 'maxPerUser', label: 'Höchstens so oft pro Zuschauer und Stream (0 = unbegrenzt)', type: 'number' },
    { name: 'inputRequired', label: 'Zuschauer muss einen Text eingeben (%rawInput%)', type: 'checkbox' },
    { name: 'skipQueue', label: 'Einlösungen gleich als erledigt markieren', type: 'checkbox' },
    { name: 'enabled', label: 'eingeschaltet', type: 'checkbox' },
  ], w);
  if (!x) return;
  if (neu) {
    const r2 = await op('twitch.createReward', x);
    toast(`„${r2.title}“ angelegt. Wähle jetzt rechts, welche Action laufen soll.`);
  } else {
    await op('twitch.updateReward', { id: r.id, ...x });
    toast('Gespeichert');
  }
  ladeKanalpunkte();
});
$('#kp-neu').onclick = () => kpBearbeiten(null);
$('#kp-laden').onclick = versuch(ladeKanalpunkte);

// ---------- Zugänge ----------
const ZUGAENGE = {
  freesound: { name: 'Freesound', link: 'https://freesound.org/docs/api/authentication.html',
    text: 'Bei freesound.org anmelden, dann unter „API credentials“ (freesound.org/apiv2/apply) einen Schlüssel beantragen. Hier den „Client secret/Api key“ einfügen. Gesucht werden nur Sounds mit CC0-Lizenz, die darfst du ohne Namensnennung nutzen.' },
  klipy: { name: 'KLIPY', link: 'https://klipy.com/blog/klipy-partner-panel',
    text: 'Im KLIPY Partner Panel kostenlos registrieren, eine App anlegen und den API-Key hier einfügen.' },
};
function zugangEintragen(dienst, vorhanden) {
  const z = ZUGAENGE[dienst];
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog';
  dlg.innerHTML = `<h2>${esc(z.name)}-Zugang</h2>
    <p class="hinweis">${esc(z.text)} <a href="${esc(z.link)}" target="_blank" rel="noopener">Anleitung bei ${esc(z.name)}</a></p>
    <div class="formular"><label>API-Schlüssel <input type="password" data-k autocomplete="off" placeholder="${vorhanden ? 'leer lassen = entfernen' : ''}"></label></div>
    <div class="knoepfe" style="margin-top:12px"><button class="primaer" data-ok>Speichern und prüfen</button><button data-zu>Abbrechen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  dlg.showModal();
  dlg.querySelector('[data-zu]').onclick = () => dlg.close();
  dlg.querySelector('[data-ok]').onclick = versuch(async () => {
    const k = dlg.querySelector('[data-k]').value.trim();
    if (!k && !vorhanden) throw new Error('Bitte einen Schlüssel einfügen');
    const b = dlg.querySelector('[data-ok]'); b.disabled = true;
    try { await op('medien.setZugang', { dienst, schluessel: k }); } finally { b.disabled = false; }
    toast(k ? `${z.name}: Schlüssel funktioniert ✔` : `${z.name}: Schlüssel entfernt`);
    dlg.close(); ladeStatus();
  });
}

// Suche nach Sounds (Freesound) oder GIFs (KLIPY); liefert den Pfad der übernommenen Datei
function medienSuche(art, vorschlag) {
  return new Promise(fertig => {
    const sound = art === 'sound';
    const dlg = document.createElement('dialog');
    dlg.className = 'dialog medien-suche';
    dlg.innerHTML = `<h2>${sound ? 'Freie Sounds suchen' : 'GIFs suchen'}</h2>
      <p class="hinweis">${sound ? 'Freesound, nur CC0-Sounds (frei nutzbar ohne Namensnennung). Suchbegriffe am besten auf Englisch, z. B. „airhorn“, „applause“, „fail“.' : 'GIFs von KLIPY. Leer lassen zeigt beliebte GIFs. Achtung: Viele GIFs stammen aus Filmen oder Serien, die Rechte daran liegen nicht bei dir.'}</p>
      <div class="knoepfe"><input data-q placeholder="${sound ? 'airhorn' : 'party'}" value="${esc(vorschlag || '')}"><button class="primaer" data-los>Suchen</button></div>
      <div data-ergebnis class="${sound ? 'ms-sounds' : 'ms-gifs'}"><p class="hinweis">Suchbegriff eingeben.</p></div>
      <div class="knoepfe" style="margin-top:10px"><button data-mehr hidden>Mehr laden</button><button data-zu>Schließen</button></div>`;
    document.body.appendChild(dlg);
    let ergebnis = null;
    dlg.addEventListener('close', () => { dlg.remove(); fertig(ergebnis); });
    dlg.showModal();
    const q = s => dlg.querySelector(s);
    let seite = 1, begriff = '';
    const box = q('[data-ergebnis]');
    const uebernehmen = versuch(async (url, name, endung) => {
      const slug = String(name || art).toLowerCase().replace(/\.[a-z0-9]+$/, '').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || art;
      const pfad = 'medien/' + Date.now().toString(36) + '-' + slug + endung;
      box.classList.add('laedt');
      try { await op('medien.laden', { url, path: SBD_ORDNER + '/' + pfad }); } finally { box.classList.remove('laedt'); }
      ergebnis = { pfad, name };
      dlg.close();
    });
    const suche = versuch(async neu => {
      if (neu) { seite = 1; begriff = q('[data-q]').value.trim(); box.innerHTML = '<p class="hinweis">Suche …</p>'; }
      if (sound && !begriff) { box.innerHTML = '<p class="hinweis">Bitte einen Suchbegriff eingeben.</p>'; return; }
      let r;
      try { r = await op(sound ? 'medien.sounds' : 'medien.gifs', { q: begriff, page: seite }); }
      catch (e) {
        box.innerHTML = `<p class="hinweis">${esc(e.message)}</p>` + (/Schlüssel|key/i.test(e.message) ? '<button data-zur-uebersicht>Zu den Diensten</button>' : '');
        const zb = q('[data-zur-uebersicht]'); if (zb) zb.onclick = () => { dlg.close(); zumTab('dienste'); };
        return;
      }
      if (neu) box.innerHTML = '';
      const html = r.treffer.map((t, i) => sound
        ? `<div class="ms-sound"><div><b>${esc(t.name)}</b><br><small class="hinweis">${Number(t.dauer).toFixed(1)} s · von ${esc(t.von)} · CC0</small></div>
             <audio src="${esc(t.url)}" controls preload="none"></audio><button class="primaer klein" data-nimm="${i}">Übernehmen</button></div>`
        : `<button class="ms-gif" data-nimm="${i}" title="${esc(t.titel || '')}"><img src="${esc(t.vorschau)}" alt="" loading="lazy"></button>`).join('');
      const start = box.querySelectorAll('[data-nimm]').length;
      box.insertAdjacentHTML('beforeend', html || (neu ? '<p class="hinweis">Nichts gefunden.</p>' : ''));
      box.querySelectorAll('[data-nimm]').forEach((b, j) => {
        if (j < start) return;
        const t = r.treffer[Number(b.dataset.nimm)];
        b.onclick = () => uebernehmen(t.url, sound ? t.name : (t.titel || begriff || 'gif'), sound ? '.mp3' : '.gif');
      });
      q('[data-mehr]').hidden = !r.weiter;
    });
    q('[data-los]').onclick = () => suche(true);
    q('[data-q]').onkeydown = ev => { if (ev.key === 'Enter') { ev.preventDefault(); suche(true); } };
    q('[data-mehr]').onclick = () => { seite++; suche(false); };
    q('[data-zu]').onclick = () => dlg.close();
    if (vorschlag || !sound) suche(true);
    setTimeout(() => q('[data-q]').focus(), 0);
  });
}

// ---------- Soundboard ----------
const SBD_ORDNER = 'soundboard-overlay';
const SBD_DATEI = SBD_ORDNER + '/soundboard.json';
const sbdIstVideo = f => /\.(mp4|webm|mov|m4v)$/i.test(f || '');
const sbdUrl = pfad => overlayBasis() + SBD_ORDNER + '/' + pfad.split('/').map(encodeURIComponent).join('/');
let sbdDaten = { eintraege: [] };

async function sbdLaden() {
  try {
    const r = await fetch(overlayBasis() + SBD_DATEI + '?v=' + Date.now(), { cache: 'no-store' });
    sbdDaten = r.ok ? await r.json() : { eintraege: [] };
  } catch { sbdDaten = { eintraege: [] }; }
  if (!Array.isArray(sbdDaten.eintraege)) sbdDaten.eintraege = [];
  return sbdDaten;
}
async function sbdSpeichern() {
  await jsonSchreiben(SBD_DATEI, sbdDaten);
}
const sbdNachricht = (e, extra) => JSON.stringify(Object.assign({
  areadox: 'soundboard', id: e.id, name: e.name, sound: e.sound || '', bild: e.bild || '', dauer: Number(e.dauer) || 0,
  lautstaerke: e.lautstaerke == null ? 1 : Number(e.lautstaerke), groesse: Number(e.groesse) || 100, text: e.text || '', user: (ich && ich.name) || '',
}, Object.fromEntries(['position', 'animation', 'textfarbe'].filter(k => e[k]).map(k => [k, e[k]])), extra || {}));
const SBD_POSITIONEN = [['mitte', 'Mitte'], ['oben', 'oben'], ['unten', 'unten'], ['links', 'links'], ['rechts', 'rechts'], ['oben-links', 'oben links'],
  ['oben-rechts', 'oben rechts'], ['unten-links', 'unten links'], ['unten-rechts', 'unten rechts'], ['zufall', 'zufällig']];
const SBD_ANIMATIONEN = [['zoom', 'Reinzoomen'], ['blende', 'Einblenden'], ['oben', 'Von oben'], ['unten', 'Von unten'], ['links', 'Von links'],
  ['rechts', 'Von rechts'], ['huepfen', 'Hüpfen'], ['drehen', 'Reindrehen'], ['keine', 'Keine']];
const SBD_RECHTE = [['alle', 'alle'], ['abo', 'Abonnenten und VIPs'], ['vip', 'VIPs'], ['mod', 'nur Moderatoren']];
const auswahlHtml = (liste, wert) => liste.map(([v, t]) => `<option value="${v}" ${v === wert ? 'selected' : ''}>${esc(t)}</option>`).join('');

async function ladeSoundboard() {
  const [pakete] = await Promise.all([api('GET', 'overlays'), sbdLaden()]);
  const p = pakete.find(x => x.name === SBD_ORDNER);
  $('#sbd-installieren').hidden = !p || p.installed;
  const q = ($('#sbd-suche').value || '').toLowerCase();
  const liste = sbdDaten.eintraege.filter(e => !q || (e.name + ' ' + (e.befehl || '') + ' ' + (e.rewardTitle || '')).toLowerCase().includes(q));
  $('#sbd-liste').innerHTML = liste.map(e => {
    const i = sbdDaten.eintraege.indexOf(e);
    const vorschau = e.bild ? (sbdIstVideo(e.bild) ? `<video src="${esc(sbdUrl(e.bild))}" muted loop autoplay playsinline></video>` : `<img src="${esc(sbdUrl(e.bild))}" alt="">`) : '<span class="sbd-ohne">🔊</span>';
    const marken = [e.befehl ? `<span class="sbd-marke">💬 !${esc(String(e.befehl).replace(/^!/, ''))}</span>` : '',
      e.rewardTitle ? `<span class="sbd-marke kp">⭐ ${esc(e.rewardTitle)}</span>` : ''].join('');
    return `<div class="sbd-kachel ${e.an === false ? 'aus' : ''}">
      <button class="sbd-spielen" data-sbd-play="${i}" title="Jetzt im Stream abspielen">${vorschau}<span class="sbd-play">▶</span></button>
      <div class="sbd-name">${esc(e.name)}</div>
      <div class="sbd-marken">${marken || '<span class="hinweis">nur per Knopf</span>'}</div>
      <div class="sbd-knoepfe"><button class="klein" data-sbd-edit="${i}">Bearbeiten</button><button class="klein gefahr" data-sbd-del="${i}">✕</button></div>
    </div>`;
  }).join('') || '<p class="hinweis">Noch keine Einträge. Klick auf „+ Neuer Eintrag“.</p>';
  $('#sbd-liste').querySelectorAll('[data-sbd-play]').forEach(b => b.onclick = versuch(async () => {
    const e = sbdDaten.eintraege[Number(b.dataset.sbdPlay)];
    await op('core.broadcastJson', { json: sbdNachricht(e) });
    toast(`„${e.name}“ läuft im Stream`);
  }));
  $('#sbd-liste').querySelectorAll('[data-sbd-edit]').forEach(b => b.onclick = () => sbdBearbeiten(sbdDaten.eintraege[Number(b.dataset.sbdEdit)]));
  $('#sbd-liste').querySelectorAll('[data-sbd-del]').forEach(b => b.onclick = versuch(async () => {
    const e = sbdDaten.eintraege[Number(b.dataset.sbdDel)];
    if (!confirm(`„${e.name}“ löschen?`)) return;
    sbdDaten.eintraege = sbdDaten.eintraege.filter(x => x !== e);
    await sbdSpeichern();
    for (const f of [e.sound, e.bild]) {
      if (f && !sbdDaten.eintraege.some(x => x.sound === f || x.bild === f)) await api('DELETE', 'files?path=' + encodeURIComponent(SBD_ORDNER + '/' + f)).catch(() => {});
    }
    ladeSoundboard();
  }));
}
$('#sbd-suche').oninput = () => ladeSoundboard().catch(e => toast(e.message, true));
$('#sbd-stop').onclick = versuch(async () => { await op('core.broadcastJson', { json: JSON.stringify({ areadox: 'soundboard', aktion: 'stop' }) }); toast('Gestoppt'); });
$('#sbd-install').onclick = versuch(async () => {
  await api('POST', 'overlays/' + SBD_ORDNER + '/install');
  toast('Soundboard installiert'); ladeSoundboard();
});
$('#sbd-neu').onclick = () => sbdBearbeiten(null);

function sbdBearbeiten(alt) {
  const e = Object.assign({ id: 'e' + Date.now().toString(36), name: '', sound: '', bild: '', text: '', lautstaerke: 0.8, groesse: 100, dauer: 0, befehl: '', cooldown: 10, rewardId: '', rewardTitle: '', an: true,
    position: 'mitte', animation: 'zoom', textfarbe: '#ffffff', recht: 'alle', cooldownNutzer: 0, chat: '' }, alt || {});
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog sbd-dialog';
  dlg.innerHTML = `<h2>${alt ? 'Eintrag bearbeiten' : 'Neuer Soundboard-Eintrag'}</h2>
    <div class="formular">
      <label>Name <input data-f="name" value="${esc(e.name)}" placeholder="z. B. Airhorn"></label>
      <div class="sbd-dateien">
        <div class="sbd-drop" data-art="sound"><b>Sound</b><span data-anzeige="sound"></span><small>MP3, WAV oder OGG hierher ziehen oder klicken</small><button class="klein" data-suche="sound">🔍 Freie Sounds suchen</button><input type="file" accept="audio/*" hidden></div>
        <div class="sbd-drop" data-art="bild"><b>Bild / GIF / Video</b><span data-anzeige="bild"></span><small>PNG, GIF, WEBP, MP4 oder WEBM</small><button class="klein" data-suche="bild">🔍 GIFs suchen</button><button class="klein" data-eve>🚀 EVE-Bilder suchen</button><input type="file" accept="image/*,video/mp4,video/webm" hidden></div>
      </div>
      <label>Text unter dem Bild (optional, %user% = wer es ausgelöst hat) <input data-f="text" value="${esc(e.text)}" placeholder="%user% drückt auf die Hupe!"></label>
      <div class="sbd-zeile">
        <label>Lautstärke <input type="range" min="0" max="100" data-f="lautstaerke" value="${Math.round((e.lautstaerke ?? 1) * 100)}"></label>
        <label>Größe % <input type="number" min="20" max="300" step="10" data-f="groesse" value="${e.groesse}"></label>
        <label>Dauer in Sek. (0 = so lang wie der Sound) <input type="number" min="0" max="120" data-f="dauer" value="${e.dauer}"></label>
      </div>
      <div class="sbd-zeile">
        <label>Position <select data-f="position">${auswahlHtml(SBD_POSITIONEN, e.position)}</select></label>
        <label>Animation <select data-f="animation">${auswahlHtml(SBD_ANIMATIONEN, e.animation)}</select></label>
        <label>Textfarbe <input type="color" data-f="textfarbe" value="${esc(e.textfarbe || '#ffffff')}"></label>
      </div>
      <div class="sbd-zeile">
        <label>Chatbefehl (optional) <input data-f="befehl" value="${esc(e.befehl ? '!' + String(e.befehl).replace(/^!/, '') : '')}" placeholder="!airhorn"></label>
        <label>Abklingzeit Chat (Sek.) <input type="number" min="0" data-f="cooldown" value="${e.cooldown}"></label>
        <label>Abklingzeit pro Zuschauer (Sek.) <input type="number" min="0" data-f="cooldownNutzer" value="${e.cooldownNutzer || 0}"></label>
        <label>Wer darf den Befehl nutzen? <select data-f="recht">${auswahlHtml(SBD_RECHTE, e.recht)}</select></label>
      </div>
      <label>Chatnachricht beim Auslösen per Chat oder Kanalpunkte (optional, %user% = wer) <input data-f="chat" value="${esc(e.chat || '')}" placeholder="%user% lässt es krachen 📯"></label>
      <label>Kanalpunkte-Belohnung (optional)
        <select data-f="reward"><option value="">– keine –</option><option value="__lade" disabled>lade Belohnungen …</option></select></label>
      <div class="sbd-zeile" data-neu-reward hidden>
        <label>Name der neuen Belohnung <input data-f="rewardNeuName" value="${esc(e.name)}"></label>
        <label>Kosten <input type="number" min="1" data-f="rewardNeuKosten" value="500"></label>
      </div>
      <label><input type="checkbox" data-f="an" ${e.an !== false ? 'checked' : ''}> eingeschaltet</label>
    </div>
    <div class="knoepfe" style="margin-top:12px"><button class="primaer" data-ok>Speichern</button><button data-probe>▶ Im Stream testen</button><button data-zu>Abbrechen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  dlg.showModal();
  const q = s => dlg.querySelector(s);
  const f = n => q(`[data-f="${n}"]`);

  const zeigeDatei = art => {
    const v = e[art];
    q(`[data-anzeige="${art}"]`).innerHTML = v
      ? (art === 'bild' ? (sbdIstVideo(v) ? `<video src="${esc(sbdUrl(v))}" muted autoplay loop playsinline></video>` : `<img src="${esc(sbdUrl(v))}" alt="">`) : `<audio src="${esc(sbdUrl(v))}" controls></audio>`) + `<button class="klein gefahr" data-weg="${art}">entfernen</button>`
      : '';
    const weg = q(`[data-weg="${art}"]`);
    if (weg) weg.onclick = ev => { ev.stopPropagation(); e[art] = ''; zeigeDatei(art); };
  };
  ['sound', 'bild'].forEach(zeigeDatei);
  dlg.querySelectorAll('.sbd-drop').forEach(z => {
    const art = z.dataset.art, inp = z.querySelector('input');
    const hoch = versuch(async datei => {
      if (!datei) return;
      const name = datei.name.toLowerCase().replace(/[^a-z0-9._-]+/g, '-').replace(/^-+/, '') || 'datei';
      const pfad = 'medien/' + Date.now().toString(36) + '-' + name;
      z.classList.add('laedt');
      try {
        await dateiSchreiben(SBD_ORDNER + '/' + pfad, datei);
      } finally { z.classList.remove('laedt'); }
      e[art] = pfad;
      if (art === 'sound' && !f('name').value.trim()) f('name').value = datei.name.replace(/\.[^.]+$/, '');
      zeigeDatei(art);
    });
    z.onclick = ev => { if (!ev.target.closest('audio,video,button')) inp.click(); };
    z.querySelector('[data-suche]').onclick = versuch(async ev => {
      ev.stopPropagation();
      const r = await medienSuche(art, f('name').value.trim());
      if (!r) return;
      e[art] = r.pfad;
      if (!f('name').value.trim() && r.name) f('name').value = String(r.name).replace(/\.[^.]+$/, '');
      zeigeDatei(art);
    });
    const eve = z.querySelector('[data-eve]');
    if (eve) eve.onclick = versuch(async ev => {
      ev.stopPropagation();
      const r = await eveSuche(f('name').value.trim());
      if (!r) return;
      await hoch(r.datei);
      if (!f('name').value.trim()) f('name').value = r.name;
    });
    inp.onchange = () => hoch(inp.files[0]);
    z.ondragover = ev => { ev.preventDefault(); z.classList.add('drueber'); };
    z.ondragleave = () => z.classList.remove('drueber');
    z.ondrop = ev => { ev.preventDefault(); z.classList.remove('drueber'); hoch(ev.dataTransfer.files[0]); };
  });

  // Belohnungen laden
  let rewards = [];
  op('twitch.rewards').then(r => {
    rewards = r || [];
    f('reward').innerHTML = `<option value="">– keine –</option>` + rewards.map(x => `<option value="${esc(x.id)}" ${x.id === e.rewardId ? 'selected' : ''}>${esc(x.title)} (${x.cost})</option>`).join('') +
      (e.rewardId && !rewards.some(x => x.id === e.rewardId) ? `<option value="${esc(e.rewardId)}" selected>${esc(e.rewardTitle || e.rewardId)}</option>` : '') +
      `<option value="__neu">+ Neue Belohnung anlegen …</option>`;
  }).catch(err => {
    f('reward').innerHTML = `<option value="">– keine –</option>` + (e.rewardId ? `<option value="${esc(e.rewardId)}" selected>${esc(e.rewardTitle)}</option>` : '');
    f('reward').title = err.message;
  });
  f('reward').onchange = () => { q('[data-neu-reward]').hidden = f('reward').value !== '__neu'; if (f('reward').value === '__neu' && !f('rewardNeuName').value) f('rewardNeuName').value = f('name').value; };

  const werte = () => ({
    ...e, name: f('name').value.trim(), text: f('text').value.trim(), lautstaerke: Number(f('lautstaerke').value) / 100,
    groesse: Number(f('groesse').value) || 100, dauer: Number(f('dauer').value) || 0,
    befehl: f('befehl').value.trim().replace(/^!+/, '').split(/\s+/)[0] || '', cooldown: Number(f('cooldown').value) || 0, an: f('an').checked,
    position: f('position').value, animation: f('animation').value, textfarbe: f('textfarbe').value, recht: f('recht').value,
    cooldownNutzer: Number(f('cooldownNutzer').value) || 0, chat: f('chat').value.trim(),
  });
  q('[data-zu]').onclick = () => dlg.close();
  q('[data-probe]').onclick = versuch(async () => { await op('core.broadcastJson', { json: sbdNachricht(werte()) }); toast('Läuft im Stream'); });
  q('[data-ok]').onclick = versuch(async () => {
    const neu = werte();
    if (!neu.name) throw new Error('Bitte einen Namen eingeben');
    if (!neu.sound && !neu.bild) throw new Error('Bitte einen Sound oder ein Bild hochladen');
    if (neu.befehl && sbdDaten.eintraege.some(x => x.id !== neu.id && x.befehl && x.befehl.toLowerCase() === neu.befehl.toLowerCase())) throw new Error(`!${neu.befehl} gibt es schon`);
    const rw = f('reward').value;
    if (rw === '__neu') {
      const r = await op('twitch.createReward', { title: f('rewardNeuName').value.trim() || neu.name, cost: Number(f('rewardNeuKosten').value) || 500, skipQueue: true, enabled: true });
      neu.rewardId = r.id; neu.rewardTitle = r.title;
    } else if (rw && rw !== '__lade') {
      neu.rewardId = rw; neu.rewardTitle = (rewards.find(x => x.id === rw) || {}).title || e.rewardTitle || '';
    } else { neu.rewardId = ''; neu.rewardTitle = ''; }
    await sbdLaden();
    const i = sbdDaten.eintraege.findIndex(x => x.id === neu.id);
    if (i >= 0) sbdDaten.eintraege[i] = neu; else sbdDaten.eintraege.push(neu);
    await sbdSpeichern();
    dlg.close();
    toast('Gespeichert');
    ladeSoundboard();
  });
}

// ---------- Multistream ----------
const MS_PLATTFORMEN = {
  twitch: { name: 'Twitch', url: 'rtmp://live.twitch.tv/app', hilfe: 'Stream-Key: Twitch Creator-Dashboard → Einstellungen → Stream' },
  youtube: { name: 'YouTube', url: 'rtmp://a.rtmp.youtube.com/live2', hilfe: 'Stream-Key: YouTube Studio → Livestreaming' },
  kick: { name: 'Kick', url: 'rtmps://fa723fc1b171.global-contribute.live-video.net:443/app/', hilfe: 'Stream-URL und Key: Kick Dashboard → Settings → Stream URL & Key (URL dort prüfen)' },
  eigen: { name: 'Eigene', url: '', hilfe: 'rtmp://, rtmps:// oder srt://' },
};
let msCfg = null, msTimer = null, msRtmp = null;
const msZustand = { test: ['test', 'Test'], aus: ['aus', 'aus'], wartet: ['wartet', 'wartet auf OBS'], verbindet: ['verbindet', 'verbindet …'], live: ['an', 'live'], fehler: ['fehler', 'Fehler'] };
const msMarke = (z, text) => `<span class="ms-marke ${esc((msZustand[z] || ['aus'])[0])}">${esc(text || (msZustand[z] || [, z])[1])}</span>`;

async function ladeMultistream() {
  msCfg = await op('multistream.config');
  if (!msCfg.ziele.length) {
    msCfg.ziele = [
      { id: uuid(), name: 'Twitch', plattform: 'twitch', url: MS_PLATTFORMEN.twitch.url, key: '', tonspur: 1, vodspur: 2, an: true },
      { id: uuid(), name: 'YouTube', plattform: 'youtube', url: MS_PLATTFORMEN.youtube.url, key: '', tonspur: 2, an: true },
      { id: uuid(), name: 'Kick', plattform: 'kick', url: MS_PLATTFORMEN.kick.url, key: '', tonspur: 1, an: true },
    ];
  }
  $('#ms-an').checked = msCfg.an;
  $('#ms-port').value = msCfg.port;
  $('#ms-latenz').value = msCfg.latenz;
  $('#ms-host').value = msCfg.obsHost || (/^(localhost|127\.)/.test(location.hostname) ? (netz.programm ? '127.0.0.1' : '') : location.hostname);
  $('#ms-mitstream').checked = !!msCfg.mitStream;
  msVideoLaden();
  $('#ms-pass').value = '';
  $('#ms-pass').placeholder = msCfg.passphraseGesetzt ? 'gespeichert (leer lassen = behalten)' : '';
  $('#ms-krypt').checked = msCfg.verschluesseln;
  $('#ms-krypt-zeile').hidden = netz.standort === 'internet'; // dort ist sie Pflicht
  msKryptZeigen();
  msZieleZeigen();
  msObs();
  op('multistream.rtmp').then(r => { msRtmp = r; msRtmpZeigen(); }).catch(e => toast(e.message, true));
  siLaden().catch(e => toast(e.message, true));
  await msStatus();
  clearInterval(msTimer);
  msTimer = setInterval(() => { if ($('#multistream').classList.contains('aktiv')) msStatus().catch(() => {}); else clearInterval(msTimer); }, 3000);
}

function msKryptZeigen() {
  $('#ms-pass-feld').hidden = !$('#ms-krypt').checked;
  $('#ms-krypt-stand').textContent = msCfg.passphraseGesetzt
    ? 'Die Verbindung ist verschlüsselt. Das Passwort bekommt das OBS-Plugin vom Server, du musst es nirgends eintragen.'
    : 'Noch nicht verschlüsselt. Das geschieht von selbst, sobald OBS mit dem Plugin verbunden ist und gerade kein Stream läuft.';
}

function msZieleZeigen() {
  $('#ms-ziele').innerHTML = msCfg.ziele.map((z, i) => `<tr data-i="${i}">
    <td><input type="checkbox" data-f="an" ${z.an ? 'checked' : ''}></td>
    <td><input data-f="name" value="${esc(z.name)}" class="ms-name"></td>
    <td><select data-f="plattform">${Object.entries(MS_PLATTFORMEN).map(([k, p]) => `<option value="${k}" ${k === z.plattform ? 'selected' : ''}>${p.name}</option>`).join('')}</select></td>
    <td><input data-f="url" value="${esc(z.url)}" placeholder="rtmp://…" title="${esc((MS_PLATTFORMEN[z.plattform] || MS_PLATTFORMEN.eigen).hilfe)}"></td>
    <td><input type="password" data-f="key" value="${esc(z.key || '')}" autocomplete="new-password" placeholder="${z.keyGesetzt ? 'gespeichert' : 'Stream-Key'}" title="${esc((MS_PLATTFORMEN[z.plattform] || MS_PLATTFORMEN.eigen).hilfe)}"></td>
    <td><select data-f="tonspur">${[1, 2, 3, 4, 5, 6].map(n => `<option value="${n}" ${n === z.tonspur ? 'selected' : ''}>Spur ${n}</option>`).join('')}</select></td>
    <td>${z.plattform === 'twitch'
      ? `<select data-f="vodspur" title="Twitch speichert diese Spur im VOD statt der Live-Tonspur (wie „Twitch-VOD-Spur“ in OBS)"><option value="0">keine</option>${[1, 2, 3, 4, 5, 6].map(n => `<option value="${n}" ${n === z.vodspur ? 'selected' : ''}>Spur ${n}</option>`).join('')}</select>`
      : '<span class="hinweis" title="Eine eigene VOD-Spur gibt es nur bei Twitch">–</span>'}</td>
    <td><span data-zstatus="${esc(z.id)}"></span> <button class="klein gefahr" data-del="${i}">✕</button></td></tr>`).join('');
  $('#ms-ziele').querySelectorAll('tr').forEach(tr => {
    const z = msCfg.ziele[Number(tr.dataset.i)];
    tr.querySelectorAll('[data-f]').forEach(el => el.onchange = () => {
      const k = el.dataset.f;
      z[k] = el.type === 'checkbox' ? el.checked : (k === 'tonspur' || k === 'vodspur') ? Number(el.value) : el.value;
      if (k === 'plattform') {
        const p = MS_PLATTFORMEN[el.value];
        if (p.url) z.url = p.url;
        if (!z.name || Object.values(MS_PLATTFORMEN).some(x => x.name === z.name)) z.name = p.name;
        z.vodspur = el.value === 'twitch' ? (z.vodspur || 0) : 0;
        msZieleZeigen();
      }
    });
  });
  $('#ms-ziele').querySelectorAll('[data-del]').forEach(b => b.onclick = () => { msCfg.ziele.splice(Number(b.dataset.del), 1); msZieleZeigen(); });
}


function msObs() {
  const dockUrl = overlayUrl('multistream-dock.html');
  const MS_PLUGIN_URL = `https://github.com/areadox/simulat-streamer/releases/download/obs-plugin${status.vorab ? '-vorab' : ''}/streambot-multistream-`;
  $('#ms-obs').innerHTML = `<h3>So richtest du OBS ein (einmalig)</h3>
    <div id="ms-plugin" class="ms-zeile"></div>
    <ol>
      <li>OBS-Plugin herunterladen: <a class="knopf primaer" href="${MS_PLUGIN_URL}setup.exe" target="_blank" rel="noopener">Windows</a> <a class="knopf" href="${MS_PLUGIN_URL}mac.pkg" target="_blank" rel="noopener">Mac</a> <a class="knopf" href="${MS_PLUGIN_URL}linux.tar.gz" target="_blank" rel="noopener">Linux</a>
        <ul>
          <li><b>Windows:</b> OBS schließen, die Datei ausführen und OBS wieder starten. Windows fragt beim ersten Mal evtl. nach („Weitere Informationen → Trotzdem ausführen“), weil der Installer nicht signiert ist.</li>
          <li><b>Mac:</b> OBS schließen und die Datei öffnen. macOS blockiert sie zuerst: unter Systemeinstellungen → Datenschutz & Sicherheit ganz unten auf „Dennoch öffnen“ klicken.</li>
          <li><b>Linux:</b> OBS schließen, das Archiv entpacken und darin im Terminal <code>./installieren.sh</code> ausführen.</li>
        </ul></li>
      <li>OBS muss mit dem Server verbunden sein (Übersicht → OBS). Dann unter <b>Ziele</b> einmal <b>Speichern</b>: der Server schickt dem Plugin Adresse, Passwort und die Anzahl der Tonspuren. In OBS musst du am Plugin nichts einstellen.</li>
      <li><b>Tonspuren:</b> im Dock unter Einstellungen (oder in OBS unter Bearbeiten → Erweiterte Audioeigenschaften) bei jeder Quelle anhaken, auf welchen Spuren sie liegt. Beispiel: Musik nur auf Spur 1, Mikro und Spiel auf Spur 1 und 2.</li>
      <li>Mit welchen Werten das Bild gesendet wird, stellst du unter <b>Übertragung</b> ein: wie „Stream“ in OBS, automatisch nach Plattform oder eigene Werte. Bei eigenen Werten legst du auch die Auflösung fest, zum Beispiel 1664x936.</li>
      <li>Starten und stoppen: oben mit <b>Multistream starten</b>, in OBS im Menü <b>Werkzeuge → Simulat-Streamer Multistream starten/stoppen</b>, per Hotkey (OBS-Einstellungen → Hotkeys) oder per Stream Deck (Action mit <i>Funktion aufrufen → Multistream starten</i>). Mit dem Haken unter <b>Ziele</b> startet es auch zusammen mit „Stream starten“.</li>
    </ol>
    <h3>Stream Deck</h3>
    <p><a class="knopf" href="https://github.com/areadox/simulat-streamer/releases/download/streamdeck-plugin/de.areadox.streambot.streamDeckPlugin" target="_blank" rel="noopener">Stream-Deck-Plugin herunterladen</a> Doppelklicken installiert es. Tasten: Multistream starten/stoppen (mit LIVE-Zeit), Test, Action ausführen, Titel/Spiel/Tags. In einer Taste unten Adresse <code>${esc(location.origin)}</code>, Benutzer und Passwort der Weboberfläche eintragen.</p>
    <h3>Dock in OBS</h3>
    <p>Das Plugin bringt ein eigenes Dock mit: in OBS <b>Docks → Simulat-Streamer Multistream</b> anhaken. Reiter <b>Info</b>: Live-Zeit, Bitrate, jedes Ziel mit Zustand, Start/Stopp- und Test-Knopf. Reiter <b>Chat</b>: Twitch, YouTube und Kick zusammen lesen und schreiben (in den Einstellungen abschaltbar). Reiter <b>Einstellungen</b>: Verbindung, Bildwerte, „auch aufnehmen“ und die Häkchen-Tabelle, welche Quelle auf welcher Tonspur liegt.</p>
    <details><summary>Dasselbe als Browser-Dock (z. B. für einen zweiten Rechner)</summary>
      <p>In OBS: <b>Docks → Benutzerdefinierte Browser-Docks</b> und diese Adresse eintragen: <code class="ms-url">${esc(dockUrl)}</code> <button class="klein" id="ms-dock-kopie">kopieren</button></p>
    </details>
    <p class="hinweis">Die Aufnahme bleibt frei und du kannst wie gewohnt aufnehmen.</p>
    <p class="hinweis">Läuft der Server bei dir zu Hause, geht jeder Stream einzeln über deine Leitung raus. Rechne mit Bitrate × Anzahl der Ziele an Upload.${netz.programm ? '' : ' Der SRT-Port (UDP) muss in Docker freigegeben sein (siehe Hilfe).'}</p>`;
  $('#ms-dock-kopie').onclick = versuch(async () => { await kopieren(dockUrl); toast('Dock-Adresse kopiert'); });
}
// Adresse des SRT-Eingangs wie in den Feldern unter Übertragung
const msSrtAdresse = pass => `srt://${$('#ms-host').value.trim() || location.hostname}:${$('#ms-port').value || msCfg.port}?mode=caller&latency=${Number($('#ms-latenz').value || msCfg.latenz) * 1000}` + (pass ? `&passphrase=${pass}` : '');

// Ohne Plugin: OBS sendet mit „Stream starten“ an den Server wie an eine Plattform
function msRtmpZeigen() {
  if (!msRtmp) return;
  const el = $('#ms-rtmp');
  const krypt = msCfg.verschluesseln;
  const host = $('#ms-host').value.trim() || location.hostname;
  const server = `rtmp://${host}${msRtmp.port === 1935 ? '' : ':' + msRtmp.port}/live`;
  el.innerHTML = `<h3>Ohne Plugin</h3>
    <p>OBS sendet dann mit „Stream starten“ an diesen Server, so wie sonst an Twitch.</p>
    <div class="formular ms-schluessel">
      <label>Server <span class="ms-feld"><input id="ms-srt" readonly value="${esc(msSrtAdresse(krypt ? '•••' : ''))}"><button class="klein" id="ms-srt-kopie">Kopieren</button></span></label>
    </div>
    <ol>
      <li>In OBS <b>Einstellungen → Stream</b> öffnen und als Plattform <b>Benutzerdefiniert</b> wählen. Die Adresse von oben bei <b>Server</b> einfügen, den <b>Streamschlüssel</b> leer lassen.</li>
      <li>Unter <b>Einstellungen → Ausgabe</b> den Modus <b>Erweitert</b> wählen und beim Streaming das <b>Keyframe-Intervall</b> auf <b>2 s</b> stellen. Twitch, YouTube und Kick erwarten das, und OBS setzt es hier nicht von selbst.</li>
      <li>Unter <b>Ziele</b> muss <b>Multistream eingeschaltet</b> angehakt sein und <b>Zusammen mit „Stream starten“</b> nicht, sonst sendet das Plugin zusätzlich.</li>
      <li><b>Stream starten</b> in OBS schickt den Stream sofort an alle eingeschalteten Ziele.</li>
    </ol>
    <p class="hinweis">So kommt nur <b>Tonspur 1</b> an. Ziele mit einer anderen Spur bekommen keinen Stream, und Twitch bekommt keine eigene VOD-Spur. Bild und Bitrate stellst du in OBS ein (H.264), der Test geht nur mit dem Plugin.</p>
    <p class="hinweis">${krypt ? 'Der Stream kommt verschlüsselt an, das Passwort steckt in der Adresse. Wer sie kennt, kann auf deinen Kanälen live gehen.' : 'Der Stream ist nicht verschlüsselt. Das schaltest du unter Übertragung ein.'}</p>
    ${msRtmp.internet ? '' : `<details><summary>Für andere Programme: RTMP mit Streamschlüssel</summary>
      <p class="hinweis">Dieser Weg ist nicht verschlüsselt. Nimm ihn nur, wenn dein Programm kein SRT kann.</p>
      ${msRtmp.fehler ? `<p class="ms-warn">Der Eingang läuft gerade nicht: ${esc(msRtmp.fehler)}</p>` : ''}
      <div class="formular ms-schluessel">
        <label>Server <span class="ms-feld"><input id="ms-rtmp-server" readonly value="${esc(server)}"><button class="klein" id="ms-rtmp-server-kopie">Kopieren</button></span></label>
        <label>Streamschlüssel <span class="ms-feld"><input id="ms-rtmp-key" type="password" readonly autocomplete="off" value="${esc(msRtmp.key)}"><button class="klein" id="ms-rtmp-zeigen">Anzeigen</button><button class="klein" id="ms-rtmp-key-kopie">Kopieren</button><button class="klein gefahr" id="ms-rtmp-neu">Neu erzeugen</button></span></label>
      </div>
      <p class="hinweis">Wer den Schlüssel kennt, kann auf deinen Kanälen live gehen. Zeig ihn nicht im Stream.</p>
    </details>`}`;
  $('#ms-srt-kopie').onclick = versuch(async () => {
    const p = krypt ? (await op('multistream.srt')).passphrase : '';
    await kopieren(msSrtAdresse(p));
    toast(p ? 'Adresse mit Passwort kopiert' : 'Adresse kopiert');
  });
  if (msRtmp.internet) return;
  $('#ms-rtmp-server-kopie').onclick = versuch(async () => { await kopieren(server); toast('Adresse kopiert'); });
  $('#ms-rtmp-key-kopie').onclick = versuch(async () => { await kopieren(msRtmp.key); toast('Streamschlüssel kopiert'); });
  $('#ms-rtmp-zeigen').onclick = () => {
    const f = $('#ms-rtmp-key'), zu = f.type === 'password';
    f.type = zu ? 'text' : 'password';
    $('#ms-rtmp-zeigen').textContent = zu ? 'Verbergen' : 'Anzeigen';
  };
  $('#ms-rtmp-neu').onclick = versuch(async () => {
    if (!confirm('Neuen Streamschlüssel erzeugen? Der alte geht dann nicht mehr, du musst den neuen in OBS eintragen.')) return;
    msRtmp = await op('multistream.rtmp', { neu: true });
    msRtmpZeigen();
    toast('Neuer Streamschlüssel erzeugt');
  });
}
$('#ms-krypt').onchange = () => { if (msCfg) { msKryptZeigen(); msObs(); } };
['#ms-host', '#ms-port', '#ms-latenz', '#ms-pass'].forEach(s => $(s).oninput = () => { if (msCfg) { msObs(); msRtmpZeigen(); } });

async function msPluginZeigen() {
  const el = $('#ms-plugin');
  if (!el) return;
  const p = await op('multistream.plugin').catch(e => ({ installiert: false, fehler: e.message }));
  let text;
  if (p.installiert) {
    const zustand = p.aktiv ? (p.verbindet ? msMarke('verbindet', 'verbindet neu') : msMarke('live', 'sendet')) : msMarke('wartet', 'bereit');
    text = `<span><b>OBS-Plugin:</b> ${zustand} Version ${esc(p.version || '?')} · ${p.spuren} Tonspur${p.spuren === 1 ? '' : 'en'}`
      + (!p.urlGesetzt ? ' · <b>noch nicht eingestellt, bitte unter Ziele speichern</b>' : p.spurenNoetig > p.spuren ? ' · <b>braucht mehr Tonspuren, bitte unter Ziele speichern</b>' : '')
      + (p.fehler ? ` · <small class="hinweis">${esc(p.fehler)}</small>` : '') + '</span>';
  } else {
    text = `<span><b>OBS-Plugin:</b> ${msMarke('aus', 'nicht gefunden')} <small class="hinweis">${esc(p.fehler || '')}</small></span>`;
  }
  el.innerHTML = text;
}

async function msStartStopp(start) {
  const r = await op(start ? 'multistream.start' : 'multistream.stop');
  toast(r.hinweis || (start ? 'Multistream startet …' : 'Multistream gestoppt'));
  setTimeout(() => msPluginZeigen().catch(() => {}), 1500);
  setTimeout(() => msStatus().catch(() => {}), 2500);
}

function msPegelHtml(pegel) {
  return (pegel || []).map((p, i) => {
    const stumm = p == null || p < -60, stufen = p == null ? 0 : Math.max(0, Math.min(20, Math.round((p + 60) / 2.5)));
    return `<div>Spur ${i + 1}: <span style="color:${stumm ? '#888' : '#4ade80'}">${'▮'.repeat(stufen)}${'▯'.repeat(20 - stufen)}</span> ${stumm ? 'stumm' : p.toFixed(1) + ' LUFS'}</div>`;
  }).join('');
}

// ---------- Übertragung (Bild und Ton) ----------
// Felder, die nur bei „Eigene Werte“ gelten
const MS_EIGENE_FELDER = ['#ms-vaufl', '#ms-vbreite', '#ms-vhoehe', '#ms-vfps', '#ms-vbitrate', '#ms-venc'];
// Höchste empfohlene Bitrate je Plattform (wie plattform_max_bitrate im Server)
const MS_MAX_BITRATE = { twitch: 6000, kick: 8000, youtube: 12000 };
function msAufloesung() {
  const wahl = $('#ms-vaufl').value;
  if (wahl !== 'frei') return wahl;
  return `${Number($('#ms-vbreite').value) || 0}x${Number($('#ms-vhoehe').value) || 0}`;
}
function msAufloesungZeigen(aufl) {
  const wahl = $('#ms-vaufl');
  wahl.value = aufl;
  if (wahl.value !== aufl) wahl.value = 'frei';
  const [b, h] = (aufl || '1920x1080').split('x');
  $('#ms-vbreite').value = b;
  $('#ms-vhoehe').value = h;
}
// Hinweis zur Auflösung, leer wenn alles passt (gleiche Grenzen wie im Server)
function msAufloesungHinweis(aufl) {
  if (!aufl) return '';
  const [b, h] = aufl.split('x').map(Number);
  if (!(b >= 320 && b <= 7680 && h >= 240 && h <= 4320)) return 'Die Breite muss zwischen 320 und 7680 liegen, die Höhe zwischen 240 und 4320.';
  if (b % 2 || h % 2) return 'Breite und Höhe müssen gerade Zahlen sein.';
  if (Math.abs(b / h - 16 / 9) > 0.01) return `Das ist nicht 16:9. Ist deine Leinwand in OBS 16:9, wird das Bild verzerrt. Passend zur Breite wäre ${b}x${Math.round(b * 9 / 32) * 2}.`;
  return '';
}
function msVideoWerte() {
  return {
    modus: (document.querySelector('input[name="ms-vmodus"]:checked') || {}).value || 'obs',
    aufloesung: msAufloesung(),
    fps: Number($('#ms-vfps').value),
    bitrate: Number($('#ms-vbitrate').value) || 6000,
    encoder: $('#ms-venc').value,
    abitrate: Number($('#ms-abitrate').value) || 160,
  };
}
function msVideoLaden() {
  const v = msCfg.video || {};
  const modus = v.modus || 'obs';
  document.querySelectorAll('input[name="ms-vmodus"]').forEach(r => { r.checked = r.value === modus; });
  msAufloesungZeigen(v.aufloesung || '');
  $('#ms-vfps').value = String(v.fps || 0);
  $('#ms-vbitrate').value = v.bitrate || 6000;
  $('#ms-venc').value = v.encoder || 'auto';
  $('#ms-abitrate').value = String(v.abitrate || 160);
  msVideoInfo();
}
function msVideoInfo() {
  const v = msVideoWerte();
  MS_EIGENE_FELDER.forEach(id => { $(id).classList.toggle('ms-ruht', v.modus !== 'eigen'); });
  $('#ms-vfrei').hidden = $('#ms-vaufl').value !== 'frei';
  const ziele = (msCfg.ziele || []).filter(z => z.an);
  let text;
  if (v.modus === 'obs') {
    text = 'OBS nimmt Encoder, Auflösung und Bitrate aus <i>Einstellungen → Ausgabe → Streaming</i>. Läuft der normale Stream nicht, legt das Plugin einen eigenen Encoder mit denselben Werten an. Steht dort HEVC oder AV1, sendet es trotzdem H.264.';
  } else if (v.modus === 'auto') {
    const grenzen = ziele.map(z => MS_MAX_BITRATE[z.plattform]).filter(Boolean);
    const max = grenzen.length ? Math.min(...grenzen) : 6000;
    const aufl = max >= 4500 ? '1920x1080' : '1280x720';
    text = `Gesendet wird mit <b>${aufl}, 60 fps, ${max} kbit/s</b> (H.264, Keyframe alle 2 s).`
      + '<br>Grenzen: ' + ziele.map(z => `${esc(z.name || z.plattform)} ${MS_MAX_BITRATE[z.plattform] ? MS_MAX_BITRATE[z.plattform] + ' kbit/s' : 'keine'}`).join(' · ')
      + '<br><small>Empfehlungen: Twitch bis 6000, Kick bis 8000, YouTube 1080p60 bis 12000 kbit/s. Die niedrigste gilt, weil alle dasselbe Bild bekommen.</small>';
  } else {
    const hinweis = msAufloesungHinweis(v.aufloesung);
    const zuViel = ziele.filter(z => MS_MAX_BITRATE[z.plattform] && v.bitrate > MS_MAX_BITRATE[z.plattform]);
    text = `Gesendet wird mit <b>${v.aufloesung || 'OBS-Ausgabeauflösung'}, ${v.fps || 'OBS-'} fps, ${v.bitrate} kbit/s</b> (Keyframe alle 2 s).`
      + (hinweis ? `<p class="ms-warn">${hinweis}</p>` : '')
      + (zuViel.length ? `<p class="ms-warn">Mehr als empfohlen für: ${zuViel.map(z => `${esc(z.name || z.plattform)} (max. ${MS_MAX_BITRATE[z.plattform]})`).join(', ')}. Das kann dort ruckeln oder abgewiesen werden.</p>` : '');
  }
  const gesamt = v.modus === 'obs' ? '' : (() => {
    const vb = v.modus === 'auto' ? Math.min(...(ziele.map(z => MS_MAX_BITRATE[z.plattform]).filter(Boolean).concat(6000))) : v.bitrate;
    const spuren = Math.max(1, ...ziele.map(z => Math.max(z.tonspur || 1, z.vodspur || 0)));
    return `<br><small>Upload vom PC zum Server: ca. ${Math.round((vb + spuren * v.abitrate) / 100) / 10} Mbit/s. Vom Server ins Internet: ${ziele.length} × so viel.</small>`;
  })();
  $('#ms-vinfo').innerHTML = text + gesamt + '<br><small>Änderungen gelten ab dem nächsten Start (Speichern, während OBS verbunden ist).</small>';
}
document.querySelectorAll('input[name="ms-vmodus"]').forEach(r => r.addEventListener('change', msVideoInfo));
// Wer einen der Werte ändert, will eigene Werte: Auswahl darüber gleich mit umstellen
MS_EIGENE_FELDER.forEach(id => $(id).addEventListener('input', () => {
  if (msVideoWerte().modus === 'auto') {
    // die übrigen Werte der Automatik übernehmen, damit sich nur das Geänderte ändert
    const grenzen = (msCfg.ziele || []).filter(z => z.an).map(z => MS_MAX_BITRATE[z.plattform]).filter(Boolean);
    const auto = { '#ms-vfps': '60', '#ms-vbitrate': grenzen.length ? Math.min(...grenzen) : 6000, '#ms-venc': 'auto' };
    Object.entries(auto).forEach(([feld, wert]) => { if (feld !== id) $(feld).value = wert; });
    if (!['#ms-vaufl', '#ms-vbreite', '#ms-vhoehe'].includes(id)) msAufloesungZeigen(auto['#ms-vbitrate'] >= 4500 ? '1920x1080' : '1280x720');
  }
  document.querySelector('input[name="ms-vmodus"][value="eigen"]').checked = true;
  msVideoInfo();
}));
$('#ms-abitrate').addEventListener('input', msVideoInfo);

// Standbild vom Eingang jede Sekunde, im Test dazu die Pegel viermal pro Sekunde
let msVorschauTimer = null, msPegelTimer = null;
function msVorschau(an) {
  const img = $('#ms-vorschau');
  if (!img) return;
  if (!an) { clearInterval(msVorschauTimer); clearInterval(msPegelTimer); msVorschauTimer = msPegelTimer = null; img.hidden = true; return; }
  if (msVorschauTimer) return;
  const holen = async () => {
    if (!document.body.contains(img) || img.parentElement.closest('[hidden]')) return;
    try {
      const r = await op('multistream.vorschau');
      if (r.bild) { img.src = r.bild; img.hidden = false; }
    } catch { /* nächster Versuch */ }
  };
  holen();
  msVorschauTimer = setInterval(holen, 1000);
  msPegelTimer = setInterval(async () => {
    const el = document.querySelector('#ms-status .ms-pegel');
    if (!el || img.parentElement.closest('[hidden]')) return;
    try { const st = await op('multistream.status'); if (st.eingang === 'test') el.innerHTML = msPegelHtml(st.pegel); } catch { /* egal */ }
  }, 250);
}

const msKryptMarke = st => st.verschluesselt ? ' · <span>🔒 verschlüsselt</span>' : ' · <span>nicht verschlüsselt</span>';

async function msStatus() {
  const st = await op('multistream.status');
  const seit = st.seit ? new Date(st.seit).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' }) : '';
  let text;
  if (!st.ffmpeg) text = msMarke('fehler', 'FFmpeg fehlt') + (netz.programm ? ' Es gehört zum Programm. Bitte das Programm noch einmal herunterladen und installieren.' : ' Im Docker-Image ist FFmpeg ab diesem Update dabei. Ohne Docker: <code>apt install ffmpeg</code>.');
  else if (st.eingang === 'aus') text = msMarke('aus') + ' Multistream ist aus oder hat keine Ziele.';
  else if (st.eingang === 'wartet') text = msMarke('wartet') + ' Bereit. Starte mit dem Knopf rechts oder in OBS.' + (st.fehler ? `<p class="ms-warn">${esc(st.fehler)}</p>` : '');
  else if (st.eingang === 'test') text = msMarke('test', 'Test von OBS') + ` Kommt an: ${esc(st.video || '?')} · <b>${st.tonspuren}</b> Tonspur${st.tonspuren === 1 ? '' : 'en'}. Es wird nichts an die Plattformen gesendet.` + msKryptMarke(st)
    + '<div class="ms-pegel">' + msPegelHtml(st.pegel) + '</div>';
  else if (st.eingang === 'live') text = msMarke('live') + ` OBS sendet seit ${esc(seit)} · ${esc(st.video || '')} · <b>${st.tonspuren}</b> Tonspur${st.tonspuren === 1 ? '' : 'en'}`
    + (st.fps ? ` · ${Math.round(st.fps * 100) / 100} fps` : '') + (st.bitrate ? ` · ${st.bitrate} kbit/s` : '') + (st.quelle === 'rtmp' ? ' · mit Streamschlüssel' : st.ohnePlugin ? ' · ohne Plugin' : '') + msKryptMarke(st);
  else text = msMarke('fehler') + ' ' + esc(st.fehler);
  const warn = st.eingang === 'live' && msCfg && msCfg.ziele.some(z => z.an && Math.max(z.tonspur, z.plattform === 'twitch' ? z.vodspur || 0 : 0) > st.tonspuren)
    ? st.ohnePlugin ? '<p class="ms-warn">Ohne Plugin kommt nur Tonspur 1 an, ein Ziel will aber eine andere Spur oder eine VOD-Spur. Stelle unter Ziele Spur 1 ein oder nimm das Plugin.</p>'
    : `<p class="ms-warn">OBS schickt nur ${st.tonspuren} Tonspur(en), ein Ziel will eine höhere. Bitte unter Ziele speichern, während OBS verbunden ist, und den Multistream neu starten.</p>` : '';
  const codec = ((st.video || '').split(' ')[1] || '').toLowerCase();
  const falsch = ['hevc', 'av1'].includes(codec)
    ? `<p class="ms-warn">OBS sendet ${codec === 'av1' ? 'AV1' : 'HEVC'}, die Plattformen brauchen H.264. Wähle unter Übertragung „Eigene Werte“ und speichere, oder installiere das neueste OBS-Plugin.</p>` : '';
  const knopf = st.eingang === 'live' ? '<button id="ms-stopp" class="gefahr">■ Multistream stoppen</button>'
    : st.eingang === 'test' ? '<button id="ms-stopp">■ Test beenden</button>'
    : st.eingang === 'wartet' ? `<span><button id="ms-check" title="Was vor dem Livegehen noch zu tun ist">${esc(Startcheck.knopfText())}</button> <button id="ms-test" title="Bild und Ton nur bis zum Server schicken, nicht an die Plattformen">Test</button> <button id="ms-start" class="primaer">▶ Multistream starten</button></span>` : '';
  $('#ms-status').innerHTML = `<div class="ms-zeile"><span><b>Eingang:</b> ${text}</span>${knopf}</div>${warn}${falsch}`;
  msVorschau(st.eingang === 'test' || st.eingang === 'live');
  if ($('#ms-start')) $('#ms-start').onclick = versuch(async () => { if (await Startcheck.darfStarten()) await msStartStopp(true); });
  if ($('#ms-check')) $('#ms-check').onclick = versuch(async () => { if (await Startcheck.fenster()) await msStartStopp(true); else await Startcheck.auffrischen(); });
  Startcheck.auffrischen().catch(() => {});
  if ($('#ms-test')) $('#ms-test').onclick = versuch(async () => { await op('multistream.start', { test: true }); toast('Test startet …'); setTimeout(() => msStatus().catch(() => {}), 2500); });
  if ($('#ms-stopp')) $('#ms-stopp').onclick = versuch(() => msStartStopp(false));
  msPluginZeigen().catch(() => {});
  for (const z of st.ziele || []) {
    const el = document.querySelector(`[data-zstatus="${CSS.escape(z.id)}"]`);
    if (el) el.innerHTML = msMarke(z.zustand) + (z.fehler ? ` <small class="hinweis" title="${esc(z.fehler)}">${esc(z.fehler.slice(0, 60))}</small>` : '');
  }
}

$('#ms-ziel-neu').onclick = () => { msCfg.ziele.push({ id: uuid(), name: '', plattform: 'eigen', url: '', key: '', tonspur: 1, an: true }); msZieleZeigen(); };
$('#ms-speichern').onclick = versuch(async () => {
  const body = { ...msCfg, an: $('#ms-an').checked, port: Number($('#ms-port').value), latenz: Number($('#ms-latenz').value), verschluesseln: $('#ms-krypt').checked, passphrase: $('#ms-krypt').checked ? $('#ms-pass').value : '', obsHost: $('#ms-host').value.trim() || location.hostname, mitStream: $('#ms-mitstream').checked, video: msVideoWerte() };
  if (body.an && body.ziele.some(z => z.an && !z.key && !z.keyGesetzt && !/^srt:/.test(z.url))) {
    if (!confirm('Bei mindestens einem eingeschalteten Ziel fehlt der Stream-Key. Trotzdem speichern?')) return;
  }
  msCfg = await op('multistream.setConfig', body);
  toast(msCfg.plugin === 'eingestellt' ? 'Gespeichert, OBS-Plugin eingestellt' : 'Gespeichert. OBS-Plugin: ' + msCfg.plugin);
  ladeMultistream();
});
$('#ms-neustart').onclick = versuch(async () => { await op('multistream.restart'); toast('Wird neu verbunden'); setTimeout(() => msStatus().catch(() => {}), 1000); });

// ---------- Titel, Spiel, Tags (alle Plattformen) ----------
let siChat = null, siDaten = null, siSuche = null, siYtTimer = null;
const KICK_REDIRECT = 'https://localhost/streambot-kick';
async function siLaden() {
  await ladeNetz();
  [siDaten, siChat] = await Promise.all([op('streaminfo.get'), op('chat.status').catch(() => null)]);
  let { titel, spiel, tags } = siDaten;
  if (!titel) { // noch nie von hier gesetzt; das Spiel kann schon von Steam kommen
    const t = await op('twitch.getChannel').catch(() => null);
    if (t) { titel = t.title || ''; spiel = spiel || t.game || ''; if (!(tags || []).length) tags = t.tags || []; }
  }
  $('#si-titel').value = titel || '';
  $('#si-spiel').value = spiel || '';
  $('#si-tags').value = (tags || []).join(', ');
  siZieleZeigen();
  siKontenZeigen();
  siSteamZeigen();
}
const siErgebnis = r => {
  const namen = { twitch: 'Twitch', youtube: 'YouTube', kick: 'Kick' };
  return '<div class="ms-ergebnis">' + Object.entries(r).map(([k, v]) => `<div>${msMarke(String(v).startsWith('ok') ? 'live' : /beim Start|when the stream starts/.test(v) ? 'wartet' : 'fehler', namen[k] || k)} ${esc(v === 'ok' ? 'übernommen' : String(v).replace(/^ok/, 'übernommen'))}</div>`).join('') + '</div>';
};
// Kategorie automatisch nach dem Steam-Spiel
function siSteamZeigen() {
  const s = siDaten.steam;
  $('#si-steam-an').checked = s.an;
  $('#si-steam-danach').value = s.danach;
  $('#si-steam-zuordnung').value = s.zuordnung;
  $('#si-steam-szkat').value = s.szenenKategorie;
  siSzenen(null);
  op('obs.request', { requestType: 'GetSceneList' }).then(r => siSzenen((r.scenes || []).map(x => x.sceneName).reverse())).catch(() => siSzenen([]));
  siSteamStand();
}
// Häkchen je OBS-Szene; gespeicherte bleiben stehen, auch wenn OBS aus ist. null = Liste kommt noch
function siSzenen(inObs) {
  const an = siDaten.steam.szenen, alle = [...new Set([...(inObs || []), ...an])];
  $('#si-steam-szenen').innerHTML = alle.map(n => `<label><input type="checkbox" value="${esc(n)}" ${an.includes(n) ? 'checked' : ''}> ${esc(n)}</label>`).join('')
    + (inObs && !inObs.length ? '<span class="hinweis">OBS ist nicht verbunden, darum fehlen hier Szenen.</span>' : '');
}
function siSteamStand() {
  const s = siDaten.steam, l = s.letzte;
  $('#si-steam-marke').innerHTML = s.an ? msMarke('live', 'ist an') : msMarke('aus', 'ist aus');
  $('#si-steam-fehlt').hidden = !!((status.modules || {}).steam || {}).verbunden;
  $('#si-steam-letzte').innerHTML = l ? `<p class="hinweis">Zuletzt um ${esc(new Date(l.zeit * 1000).toLocaleTimeString('de-DE'))}: <b>${esc(l.spiel)}</b></p>${siErgebnis(l.ergebnis)}` : '';
}
$('#si-steam-speichern').onclick = versuch(async () => {
  siDaten.steam = await op('streaminfo.steam', { an: $('#si-steam-an').checked, szenenKategorie: $('#si-steam-szkat').value.trim(), szenen: [...document.querySelectorAll('#si-steam-szenen :checked')].map(x => x.value), danach: $('#si-steam-danach').value.trim(), zuordnung: $('#si-steam-zuordnung').value });
  siDaten.spiel = (await op('streaminfo.get')).spiel;
  if (siDaten.spiel) $('#si-spiel').value = siDaten.spiel;
  siSteamZeigen();
  toast('Gespeichert');
});
// Nach einem Spielwechsel nachladen, solange der Tab offen ist. Was gerade eingetippt wird, bleibt.
function siSteamWechsel() {
  setTimeout(async () => {
    if (!siDaten || !siDaten.steam.an || !$('#multistream').classList.contains('aktiv')) return;
    const d = await op('streaminfo.get').catch(() => null);
    if (!d) return;
    if (d.spiel !== siDaten.spiel && document.activeElement !== $('#si-spiel')) $('#si-spiel').value = d.spiel;
    siDaten.spiel = d.spiel; siDaten.steam = d.steam;
    siSteamStand();
  }, 3000);
}
function siZieleZeigen() {
  const yt = siDaten.youtube, k = siDaten.kick;
  const box = (id, name, an, hinweis, ziel = true) => `<label title="${esc(hinweis)}"><input type="checkbox" data-si="${id}" ${an ? (ziel ? 'checked' : '') : 'disabled'}> ${name}${an ? (ziel ? '' : ' <small class="hinweis">(Ziel ist aus)</small>') : ' <small class="hinweis">(nicht verbunden)</small>'}</label>`;
  $('#si-ziele').innerHTML = box('twitch', 'Twitch', true, 'über die Twitch-Anmeldung in der Übersicht')
    + box('youtube', 'YouTube' + (yt.name ? ' (' + esc(yt.name) + ')' : ''), yt.verbunden, 'unten „YouTube und Kick verbinden“', yt.ziel)
    + box('kick', 'Kick' + (k.name ? ' (' + esc(k.name) + ')' : ''), k.verbunden, 'unten „YouTube und Kick verbinden“', k.ziel);
}
// Zeile „Chat“ unter jedem Konto
function siChatZeile(pl) {
  const c = siChat && siChat[pl];
  if (!c || !siDaten[pl].verbunden) return '';
  let marke, text = '';
  if (!c.an) marke = msMarke('aus', 'Chat aus');
  else if (c.neuAnmelden) { marke = msMarke('fehler', 'Chat fehlt noch'); text = 'Für den Chat braucht Kick zwei neue Rechte: in der Kick-App <i>In den Chat schreiben</i> und <i>Ereignisse abonnieren</i> anhaken, dann hier <b>Neu verbinden</b>.'; }
  else if (c.fehler) { marke = msMarke('fehler', pl === 'youtube' ? c.zustand : 'Chat-Fehler'); text = esc(c.fehler); }
  else if (pl === 'youtube') { marke = msMarke(c.liest ? 'live' : 'wartet', c.liest ? 'Chat liest mit' : 'Chat ' + (c.zustand || 'wartet auf den Stream')); text = `Tageskontingent für den Chat: ${c.kontingent} % verbraucht.`; }
  else { marke = msMarke(c.zuletzt ? 'live' : 'wartet', c.zuletzt ? 'Chat kommt an' : 'noch nichts angekommen'); text = c.zuletzt ? 'Zuletzt: ' + new Date(c.zuletzt).toLocaleString('de-DE') : 'Schreib etwas in deinen Kick-Chat. Kommt nichts an, stimmt die Webhook-Adresse in der Kick-App noch nicht.'; }
  return `<p>${marke} <span class="hinweis">${text}</span></p>
    <label class="check"><input type="checkbox" data-si-chat="${pl}" ${c.an ? 'checked' : ''}> Chat mitlesen (Befehle, Punkte, Alerts, Chat-Overlay)</label>
    ${pl === 'kick' ? `<details ${c.zuletzt || !c.an ? '' : 'open'}><summary>Webhook einrichten, damit der Kick-Chat ankommt</summary>
      ${netz.adresse ? '' : '<p>Kick schickt den Chat nur an eine Adresse, die aus dem Internet erreichbar ist. Schalte dafür im Tab <a href="#dienste">Dienste</a> „Adresse für Kick und Ko-fi“ ein (kostenlos, ohne eigene Domain), dann steht sie hier komplett.</p>'}
      <p>In der Kick-App <b>Webhooks einschalten</b> und diese Adresse eintragen${netz.adresse ? '' : ' (vorne deine eigene einsetzen)'}:</p>
      <p><code>${esc(netz.adresse || 'https://<deine-adresse>')}${esc(c.pfad)}</code> <button class="klein" data-si-pfad="${esc((netz.adresse || '') + c.pfad)}">${netz.adresse ? 'Adresse' : 'Pfad'} kopieren</button></p></details>` : ''}`;
}
function siKontenZeigen() {
  const yt = siDaten.youtube, k = siDaten.kick;
  // Kick verlangt eine https-Adresse. Die Seite muss nicht laden: die Adresse mit dem Code wird danach hier eingefügt.
  const redirect = KICK_REDIRECT;
  const status = x => x.verbunden ? msMarke('live', 'verbunden') + (x.name ? ' als <b>' + esc(x.name) + '</b>' : '') : msMarke('aus', 'nicht verbunden');
  let ytAnm = '';
  if (yt.anmeldung && yt.anmeldung.code) ytAnm = `<p>Öffne <a href="${esc(yt.anmeldung.url)}" target="_blank" rel="noopener">${esc(yt.anmeldung.url)}</a> und gib diesen Code ein:</p><p class="ms-code">${esc(yt.anmeldung.code)}</p><p class="hinweis">Diese Seite merkt automatisch, wenn du fertig bist.</p>`;
  else if (yt.anmeldung && yt.anmeldung.fehler) ytAnm = `<p class="ms-warn">${esc(yt.anmeldung.fehler)}</p>`;
  $('#si-konten-inhalt').innerHTML = `
    <div class="ms-konto"><h4>YouTube ${status(yt)}</h4>
      ${yt.clientGesetzt ? `<div class="knoepfe">${yt.verbunden ? '<button data-si-ab="youtube">Trennen</button>' : ''}<button class="primaer" id="si-yt-an">${yt.verbunden ? 'Neu verbinden' : 'Mit YouTube verbinden'}</button></div>${ytAnm}` : ''}
      ${siChatZeile('youtube')}
      <details ${yt.clientGesetzt ? '' : 'open'}><summary>Zugang einrichten (einmalig)</summary>
        <ol>
          <li><a href="https://console.cloud.google.com/projectcreate" target="_blank" rel="noopener">Google Cloud Console</a>: ein Projekt anlegen (Name egal).</li>
          <li><a href="https://console.cloud.google.com/apis/library/youtube.googleapis.com" target="_blank" rel="noopener">YouTube Data API v3</a> aktivieren.</li>
          <li><b>Google Auth Platform</b> einrichten: Zielgruppe <i>Extern</i>, dich selbst als Testnutzer eintragen. Danach auf <b>App veröffentlichen</b> („In Produktion“), sonst läuft die Anmeldung nach 7 Tagen ab. Die Warnung „nicht überprüft“ bei der Anmeldung ist dann normal.</li>
          <li><b>Clients → Client erstellen</b>, Typ <b>Fernseher und Geräte mit begrenzter Eingabe</b>. Client-ID und Client-Secret hier eintragen:</li>
        </ol>
        <div class="sbd-zeile"><label>Client-ID <input id="si-yt-id" value="${esc(yt.clientId || '')}"></label><label>Client-Secret <input type="password" id="si-yt-secret" placeholder="${yt.clientGesetzt ? 'gespeichert' : ''}" autocomplete="new-password"></label></div>
        <button id="si-yt-speichern">Speichern</button>
      </details>
    </div>
    <div class="ms-konto"><h4>Kick ${status(k)}</h4>
      ${k.clientGesetzt ? `<label class="check"><input type="checkbox" id="si-kick-mod" ${siChat && siChat.kick && siChat.kick.moderiert ? 'checked' : ''}> Für den <a href="#schutz">Chat-Schutz</a> auch Nachrichten löschen und Timeouts geben (dafür in der Kick-App beide Rechte zur Moderation anhaken)</label>
        <div class="knoepfe">${k.verbunden ? '<button data-si-ab="kick">Trennen</button>' : ''}<button class="primaer" id="si-kick-an">${k.verbunden ? 'Neu verbinden' : 'Mit Kick verbinden'}</button></div>
        <p class="hinweis">Nach der Anmeldung bei Kick landet der Browser auf einer Seite, die nicht lädt („localhost“). Das ist richtig so: <b>die ganze Adresse oben aus der Adresszeile kopieren</b> und hier einfügen.</p>
        <div class="sbd-zeile"><label>Adresse nach der Anmeldung <input id="si-kick-url" placeholder="${esc(redirect)}?code=…"></label></div><button id="si-kick-fertig">Anmeldung abschließen</button>` : ''}
      ${siChatZeile('kick')}
      <details ${k.clientGesetzt ? '' : 'open'}><summary>Zugang einrichten (einmalig)</summary>
        <ol>
          <li>Auf kick.com: <b>Einstellungen → Developer → Create App</b>.</li>
          <li>Weiterleitungs-URL: <code>${esc(redirect)}</code> <button class="klein" id="si-kick-redirect">kopieren</button></li>
          <li>Scopes: <i>Benutzerinformationen lesen</i>, <i>Kanal-Informationen lesen</i>, <i>Kanal-Informationen aktualisieren</i>, <i>In den Chat schreiben</i> und <i>Ereignisse abonnieren</i>. (Die Namen können leicht abweichen.)</li>
          <li>Client-ID und Client-Secret hier eintragen:</li>
        </ol>
        <div class="sbd-zeile"><label>Client-ID <input id="si-kick-id" value="${esc(k.clientId || '')}"></label><label>Client-Secret <input type="password" id="si-kick-secret" placeholder="${k.clientGesetzt ? 'gespeichert' : ''}" autocomplete="new-password"></label></div>
        <button id="si-kick-speichern">Speichern</button>
      </details>
    </div>
    <p class="hinweis">YouTube: gesetzt werden Titel, Tags und die Kategorie (Gaming bei einem Spiel, sonst „Menschen &amp; Blogs“). Das genaue Spiel lässt YouTube nicht über die Schnittstelle setzen. Gibt es noch keinen YouTube-Stream, übernimmt der Server die Angaben kurz nach dem Start.</p>`;
  const zugang = pl => versuch(async () => {
    siDaten = await op('streaminfo.zugang', { plattform: pl, clientId: $(`#si-${pl === 'youtube' ? 'yt' : 'kick'}-id`).value.trim(), clientSecret: $(`#si-${pl === 'youtube' ? 'yt' : 'kick'}-secret`).value.trim() });
    toast('Gespeichert'); siZieleZeigen(); siKontenZeigen(); $('#si-konten').open = true;
  });
  $('#si-yt-speichern').onclick = zugang('youtube');
  document.querySelectorAll('[data-si-chat]').forEach(c => c.onchange = versuch(async () => {
    siChat = await op('chat.einstellen', { [c.dataset.siChat]: c.checked }); toast('Gespeichert'); siKontenZeigen();
  }));
  document.querySelectorAll('[data-si-pfad]').forEach(b => b.onclick = versuch(async () => { await kopieren(b.dataset.siPfad); toast('Kopiert'); }));
  $('#si-kick-speichern').onclick = zugang('kick');
  $('#si-kick-redirect').onclick = versuch(async () => { await kopieren(redirect); toast('Adresse kopiert'); });
  document.querySelectorAll('[data-si-ab]').forEach(b => b.onclick = versuch(async () => { siDaten = await op('streaminfo.abmelden', { plattform: b.dataset.siAb }); siZieleZeigen(); siKontenZeigen(); }));
  if ($('#si-yt-an')) $('#si-yt-an').onclick = versuch(async () => {
    await op('streaminfo.youtubeAnmelden');
    siDaten = await op('streaminfo.get'); siKontenZeigen();
    clearInterval(siYtTimer);
    siYtTimer = setInterval(async () => {
      const d = await op('streaminfo.get').catch(() => null);
      if (!d) return;
      if (!d.youtube.anmeldung || d.youtube.anmeldung.fehler) {
        clearInterval(siYtTimer);
        siDaten = d; siZieleZeigen(); siKontenZeigen();
        if (d.youtube.verbunden && !d.youtube.anmeldung) toast('YouTube verbunden');
      }
    }, 3000);
  });
  if ($('#si-kick-an')) $('#si-kick-an').onclick = versuch(async () => {
    const r = await op('streaminfo.kickAnmelden', { redirect, moderation: $('#si-kick-mod').checked });
    window.open(r.url, '_blank', 'noopener');
    setTimeout(() => $('#si-kick-url') && $('#si-kick-url').focus(), 300);
  });
  if ($('#si-kick-fertig')) $('#si-kick-fertig').onclick = versuch(async () => {
    const r = await op('streaminfo.kickCode', { url: $('#si-kick-url').value.trim() });
    toast('Kick verbunden' + (r.name ? ' als ' + r.name : ''));
    await siLaden();
  });
}
$('#si-spiel').oninput = () => {
  clearTimeout(siSuche);
  const q = $('#si-spiel').value.trim();
  if (q.length < 2) return;
  siSuche = setTimeout(async () => {
    const namen = await op('twitch.searchCategories', { query: q }).catch(() => []);
    $('#si-spiele').innerHTML = namen.map(n => `<option value="${esc(n)}">`).join('');
  }, 350);
};
$('#si-twitch').onclick = versuch(async () => {
  const t = await op('twitch.getChannel');
  $('#si-titel').value = t.title || ''; $('#si-spiel').value = t.game || ''; $('#si-tags').value = (t.tags || []).join(', ');
  toast('Von Twitch übernommen');
});
$('#si-setzen').onclick = versuch(async () => {
  const plattformen = [...document.querySelectorAll('[data-si]:checked')].map(c => c.dataset.si);
  if (!plattformen.length) return toast('Keine Plattform ausgewählt', true);
  $('#si-ergebnis').innerHTML = '<p class="hinweis">Wird übernommen …</p>';
  const r = await op('streaminfo.setzen', { titel: $('#si-titel').value.trim(), spiel: $('#si-spiel').value.trim(), tags: $('#si-tags').value, plattformen });
  $('#si-ergebnis').innerHTML = siErgebnis(r);
});
// Rückkehr von der Kick-Anmeldung (?code=…&state=…)
(async () => {
  const q = new URLSearchParams(location.search);
  if (!q.get('code') || !q.get('state')) return;
  history.replaceState(null, '', location.pathname + '#multistream');
  try {
    const r = await op('streaminfo.kickCode', { code: q.get('code'), state: q.get('state') });
    toast('Kick verbunden' + (r.name ? ' als ' + r.name : ''));
  } catch (e) { toast('Kick: ' + e.message, true); }
})();

// ---------- Timer ----------
async function ladeTimer() {
  const list = await api('GET', 'timers');
  $('#timer-liste').innerHTML = list.map(t => `<tr>
    <td>${listenSchalter(t)}</td><td>${esc(t.name)}</td><td>${[t.interval ? `alle ${sekunden(t.interval)}` : '', t.cron ? `Cron <code>${esc(t.cron)}</code>` : ''].filter(Boolean).join(', ') || '–'}</td>
    <td class="aktionen"><button class="klein" data-edit="${t.id}">Bearbeiten</button> <button data-del="${t.id}" class="klein gefahr">Löschen</button></td></tr>`).join('') || '<tr><td colspan="4" class="hinweis">Noch keine Timer</td></tr>';
  listenSchalten('#timer-liste', 'timers', list, ladeTimer);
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
  // Namen mit __ am Anfang legt der Server selbst an
  const keys = Object.keys(g).filter(k => $('#global-intern').checked || !k.startsWith('__'));
  $('#global-liste').innerHTML = keys.map(k => `<tr><td>${esc(k)}</td><td class="wert">${esc(JSON.stringify(g[k]))}</td>
    <td class="aktionen"><button class="klein" data-edit="${esc(k)}">Bearbeiten</button> <button data-del="${esc(k)}" class="klein gefahr">Löschen</button></td></tr>`).join('') || '<tr><td colspan="3" class="hinweis">Keine Variablen</td></tr>';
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
$('#global-temp').onchange = $('#global-intern').onchange = versuch(ladeGlobals);

// ---------- Live-Log ----------
function startLog() {
  const es = new EventSource('api/events');
  es.onmessage = m => {
    const e = JSON.parse(m.data);
    merkeEreignis(e);
    document.dispatchEvent(new CustomEvent('ereignis', { detail: e }));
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
    if (/^Steam\.Game(Started|Stopped)$/.test(e.event) || e.event === 'Obs.SceneChanged') siSteamWechsel();
  };
  es.onerror = () => setTimeout(() => { es.close(); startLog(); }, 5000);
}
$('#log-leeren').onclick = () => $('#log-liste').innerHTML = '';

const ladeLog = () => ({ verlauf: ladeVerlauf, queues: ladeQueues, doppelt: ladeDoppelt })[teilVon('log')]?.();

// ---------- Action-Verlauf ----------
const laufDauer = ms => ms < 1000 ? ms + ' ms' : ms < 60000 ? (ms / 1000).toFixed(1).replace('.', ',') + ' s' : Math.floor(ms / 60000) + ' min ' + Math.round(ms % 60000 / 1000) + ' s';
async function ladeVerlauf() {
  const liste = await op('core.history', { limit: 300, errors: $('#verlauf-nur-fehler').checked });
  const such = $('#verlauf-suche').value.trim().toLowerCase();
  const zeilen = liste.filter(r => !such || r.action.toLowerCase().includes(such));
  $('#verlauf-liste').innerHTML = zeilen.map(r => {
    const zeit = new Date(r.started).toLocaleTimeString('de-DE');
    const erg = !r.ok ? '<span class="fehler">✗ Fehler</span>' : r.completed ? '<span class="ok">✓ fertig</span>' : '<span class="abgebrochen">⏹ beendet</span>';
    const quelle = esc(r.source) + (r.user ? ` <span class="hinweis">(${esc(r.user)})</span>` : '');
    const extra = [r.queue ? 'Warteschlange ' + esc(r.queue) : '', r.depth ? 'aufgerufen von einer anderen Action' : ''].filter(Boolean).join(' · ');
    return `<tr><td>${esc(zeit)}</td><td><b>${esc(r.action)}</b>${extra ? `<br><span class="hinweis">${extra}</span>` : ''}</td><td>${quelle}</td><td>${laufDauer(r.durationMs)}</td>
      <td>${erg}${r.error ? `<div class="fehlertext">${esc(r.error)}</div>` : ''}</td></tr>`;
  }).join('') || '<tr><td colspan="5" class="hinweis">Noch keine Action gelaufen.</td></tr>';
  zeigeFehlerZahl(liste);
}
function zeigeFehlerZahl(liste) {
  const n = liste.filter(r => !r.ok).length;
  $('#verlauf-fehler').textContent = n ? String(n) : '';
}
$('#verlauf-neu').onclick = versuch(ladeVerlauf);
$('#verlauf-nur-fehler').onchange = versuch(ladeVerlauf);
$('#verlauf-suche').oninput = versuch(ladeVerlauf);
$('#verlauf-leeren').onclick = versuch(async () => { await op('core.historyClear', {}); ladeVerlauf(); });

// ---------- Warteschlangen ----------
async function ladeQueues() {
  const liste = await op('core.queues', {});
  $('#queues-liste').innerHTML = liste.map(q => `<div class="queue ${q.paused ? 'pausiert' : ''}">
      <h3>${esc(q.name)} <span class="marke">${q.paused ? 'angehalten' : q.running ? 'läuft' : 'bereit'}</span></h3>
      <div class="hinweis">${q.actions.length ? 'Actions: ' + q.actions.map(esc).join(', ') : 'keine Action zugeordnet'} · ${q.done} erledigt</div>
      ${q.running ? `<div>▶ <b>${esc(q.running.action)}</b> <span class="hinweis">seit ${q.running.seconds} s</span></div>` : ''}
      ${q.waiting.length ? `<div>${q.waiting.length} wartend:</div><ul>${q.waiting.slice(0, 10).map(a => `<li>${esc(a)}</li>`).join('')}${q.waiting.length > 10 ? `<li>… und ${q.waiting.length - 10} weitere</li>` : ''}</ul>` : '<div class="hinweis">nichts wartet</div>'}
      <div class="knoepfe">${q.paused ? `<button data-qweiter="${esc(q.name)}" class="primaer">Fortsetzen</button>` : `<button data-qpause="${esc(q.name)}">Anhalten</button>`}
        <button data-qleeren="${esc(q.name)}" ${q.waiting.length ? '' : 'disabled'}>Wartende verwerfen</button></div>
    </div>`).join('') || '<p class="hinweis">Noch keine Warteschlange. Trag bei einer Action unter „Einstellungen“ eine Warteschlange ein, z. B. „Alerts“.</p>';
  const q = s => $('#queues-liste').querySelectorAll(s);
  q('[data-qpause]').forEach(b => b.onclick = versuch(async () => { await op('core.queuePause', { queue: b.dataset.qpause }); ladeQueues(); }));
  q('[data-qweiter]').forEach(b => b.onclick = versuch(async () => { await op('core.queueResume', { queue: b.dataset.qweiter }); ladeQueues(); }));
  q('[data-qleeren]').forEach(b => b.onclick = versuch(async () => {
    const n = await op('core.queueClear', { queue: b.dataset.qleeren }); toast(n + ' wartende Läufe verworfen'); ladeQueues();
  }));
}
$('#queues-neu').onclick = versuch(ladeQueues);
$('#queues-alle-pause').onclick = versuch(async () => { await op('core.queuePause', {}); ladeQueues(); });
$('#queues-alle-weiter').onclick = versuch(async () => { await op('core.queueResume', {}); ladeQueues(); });
// offene Ansicht regelmäßig auffrischen
setInterval(() => {
  if (!$('#log').classList.contains('aktiv')) return;
  if ($('#log-queues').classList.contains('aktiv')) ladeQueues().catch(() => {});
  if ($('#log-verlauf').classList.contains('aktiv')) ladeVerlauf().catch(() => {});
}, 3000);

// ---------- Doppelte Meldungen ----------
async function ladeDoppelt() {
  const r = await op('chat.doppelt', {});
  const ereignis = e => esc(/^[A-Za-z]+\.[A-Za-z]+$/.test(e) ? ActionEditor.triggerName(e) : e);
  const knopf = a => `<button class="klein" data-daction="${esc(a.id)}">${esc(a.name)}</button>`;
  const zeit = t => new Date(t).toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' });
  const kasten = (titel, inhalt) => `<div class="karte doppelt"><b>${titel}</b>${inhalt}</div>`;
  const leer = text => `<p class="hinweis">${text}</p>`;
  const wer = m => m.fremd ? `<b>${esc(m.fremd)}</b> <span class="fehler">nicht von diesem Server</span>`
    : m.actionId ? knopf({ id: m.actionId, name: m.action }) : esc(m.action || 'Von Hand oder aus dem Dock');

  const rat = v => v.meldungen.some(m => m.fremd)
    ? 'Ein anderes Programm schreibt mit, zum Beispiel ein noch laufendes Streamer.bot, ein zweiter Server oder ein Bot wie Nightbot oder StreamElements. Schalte die Meldung dort aus.'
    : new Set(v.meldungen.map(m => m.actionId)).size > 1 ? 'Mehrere Actions antworten auf dasselbe Ereignis. Lass die Meldung nur in einer davon.'
    : 'Dieselbe Action hat mehrmals geschrieben. Schau nach, ob der Schritt doppelt vorkommt oder die Action mehrfach gestartet wird.';
  $('#doppelt-vorfaelle').innerHTML = r.vorfaelle.map(v => kasten(
    `${v.ereignis ? ereignis(v.ereignis) : 'Gleiche Nachricht'}${v.user ? ': ' + esc(v.user) : ''} <span class="hinweis">${zeit(v.zeit)}${v.anzahl > 1 ? ` · ${v.anzahl}-mal passiert` : ''}</span>`,
    `<ul>${v.meldungen.map(m => `<li>${wer(m)} ${esc(m.text)}</li>`).join('')}</ul><p class="hinweis">${rat(v)}</p>`)).join('')
    + (r.vorfaelle.length ? '' : leer('Seit dem Start des Servers kam nichts doppelt. Am besten nach dem nächsten Stream noch einmal nachsehen.'))
    + r.verhindert.map(x => leer(`${x.art === 'werbung' ? 'Werbung' : 'Shoutout'}: ${x.anzahl} doppelte Meldungen verhindert, zuletzt ${zeit(x.zeit)}. Das Overlay ist mehrfach offen, zum Beispiel in mehreren OBS-Quellen oder als Vorschau im Browser.`)).join('');

  $('#doppelt-actions').innerHTML = r.actions.map(f => kasten(f.ereignisse.map(ereignis).join(', '),
    `<div class="knoepfe">${f.actions.map(knopf).join('')}</div>${f.sicher ? '' : leer('Nur vielleicht doppelt: Mindestens eine dieser Actions schreibt nur unter einer Bedingung.')}`)).join('')
    || leer('Keine Überschneidungen gefunden.');

  $('#doppelt-befehle').innerHTML = r.befehle.map(f => kasten(esc(f.wort),
    `<div>Befehle: ${f.befehle.map(esc).join(', ')}${f.eingebaut ? ` und der eingebaute Befehl unter ${f.eingebaut === 'Zitate' ? 'Befehle → Zitate' : 'Community → Punkte'}` : ''}</div><div class="knoepfe">${f.actions.map(knopf).join('')}</div>`)).join('')
    || leer('Keine Überschneidungen gefunden.');

  $('#log-doppelt').querySelectorAll('[data-daction]').forEach(b => b.onclick = versuch(async () => {
    zumTab('actions');
    await ladeActions();
    const a = actions.find(x => x.id === b.dataset.daction);
    if (!a) throw new Error('Diese Action gibt es nicht mehr');
    zeigeAction(a);
  }));
}
$('#doppelt-neu').onclick = versuch(async () => { await ladeDoppelt(); toast('Geprüft'); });

// ---------- Schlüssel für die gespeicherten Zugänge ----------
async function schluesselLaden() {
  const r = await formDialog('Schlüssel herunterladen', [
    { name: 'passwort', type: 'password', label: 'Dein Login-Passwort' },
    { name: 'dateiPasswort', type: 'password', label: 'Neues Passwort für die Datei (mindestens 12 Zeichen, gut merken: ohne es ist die Datei wertlos)' },
    { name: 'nochmal', type: 'password', label: 'Passwort für die Datei wiederholen' },
  ], {});
  if (!r) return;
  if (r.dateiPasswort !== r.nochmal) throw new Error('Die beiden Passwörter für die Datei sind verschieden');
  const text = await api('POST', 'schluessel', { passwort: r.passwort, dateiPasswort: r.dateiPasswort });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }));
  a.download = 'streambot-schluessel.txt';
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
  toast('Schlüssel heruntergeladen');
}

// ---------- Tägliche Sicherungen ----------
$('#sicherungen-knopf').onclick = versuch(async () => {
  const liste = await op('core.backups', {});
  let ziel = await op('core.backupZiel', {});
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog';
  const zeilen = () => liste.map(b => `<tr><td>${esc(b.name.replace(/^streambot-|\.db$/g, ''))}</td><td>${groesse(b.size)}</td><td><a class="knopf" href="api/backups/${encodeURIComponent(b.name)}" download>Herunterladen</a></td></tr>`).join('')
    || '<tr><td colspan="3" class="hinweis">Noch keine Sicherung vorhanden.</td></tr>';
  dlg.innerHTML = `<h2>Tägliche Sicherungen</h2>
    <p class="hinweis">Der Server sichert deine komplette Datenbank (Actions, Befehle, Timer, Variablen, Zuschauer, Zitate, Verbindungen) einmal am Tag in den Datenordner unter <code>backups/</code> und hebt die letzten 7 Tage auf. Stream-Keys, Tokens und Passwörter sind darin verschlüsselt, der Schlüssel dazu liegt getrennt in <code>schluessel/</code>.</p>
    ${ich.admin ? `<div class="knoepfe"><button id="sich-schluessel">Schlüssel herunterladen</button></div>
    <p class="hinweis">Einmal herunterladen und an einem anderen Ort als die Sicherungen aufbewahren. Ohne ihn lassen sich die Zugänge aus einer Sicherung nicht mehr lesen.</p>` : ''}
    <table class="tabelle"><thead><tr><th>Tag</th><th>Größe</th><th></th></tr></thead><tbody id="sich-liste">${zeilen()}</tbody></table>
    <h3>Zweiter Ort</h3>
    <p class="hinweis" id="sich-ziel"></p>
    <p class="hinweis" id="sich-nc-ort" hidden>Nextcloud: <span></span></p>
    <div class="knoepfe"><button id="sich-nc">Mit Nextcloud verbinden</button><button id="sich-ort">Anderen Ort einstellen (WebDAV)</button><button id="sich-nc-weg">Nextcloud trennen</button></div>
    <div class="knoepfe"><button id="sich-jetzt" class="primaer">Jetzt sichern</button><button id="sich-zu">Schließen</button></div>`;
  const zielZeigen = () => {
    dlg.querySelector('#sich-ziel').textContent = !ziel.url ? 'Geht die Festplatte des Servers kaputt, sind auch die Sicherungen weg. Der Server kann jede Sicherung zusätzlich auf ein NAS oder in eine Cloud legen (z. B. Nextcloud).'
      : ziel.fehler ? 'Letzter Versuch fehlgeschlagen: ' + ziel.fehler
      : ziel.zeit ? 'Zuletzt übertragen: ' + new Date(ziel.zeit).toLocaleString(document.documentElement.lang) : 'Eingestellt, die nächste Sicherung wird übertragen.';
    const nc = dlg.querySelector('#sich-nc-ort');
    nc.hidden = !ziel.nextcloud;
    nc.querySelector('span').textContent = `${(ziel.nextcloud || '').replace(/^https:\/\//, '')} / ${ziel.ordner} (${ziel.benutzer})`;
    dlg.querySelector('#sich-nc').hidden = dlg.querySelector('#sich-ort').hidden = !!ziel.nextcloud;
    dlg.querySelector('#sich-nc-weg').hidden = !ziel.nextcloud;
  };
  zielZeigen();
  document.body.appendChild(dlg);
  dlg.showModal();
  dlg.addEventListener('close', () => dlg.remove());
  dlg.querySelector('#sich-zu').onclick = () => dlg.close();
  if (ich.admin) dlg.querySelector('#sich-schluessel').onclick = versuch(schluesselLaden);
  dlg.querySelector('#sich-ort').onclick = versuch(async () => {
    const r = await formDialog('Zweiter Ort für Sicherungen', [
      { name: 'url', label: 'WebDAV-Adresse des Ordners (leer = aus), z. B. https://cloud.example.de/remote.php/dav/files/anna/Sicherungen' },
      { name: 'benutzer', label: 'Benutzername' },
      { name: 'passwort', type: 'password', label: 'Passwort (leer lassen für unverändert)' },
    ], { url: ziel.url || '', benutzer: ziel.benutzer || '' });
    if (!r) return;
    ziel = await op('core.backupZielSetzen', r);
    zielZeigen();
    toast(ziel.url ? 'Gespeichert. Mit „Jetzt sichern“ kannst du es ausprobieren.' : 'Der zweite Ort ist ausgeschaltet');
  });
  dlg.querySelector('#sich-nc').onclick = versuch(async () => {
    const r = await formDialog('Mit Nextcloud verbinden', [
      { name: 'adresse', label: 'Adresse deiner Nextcloud', placeholder: 'https://cloud.example.de' },
      { name: 'ordner', label: 'Ordner für die Sicherungen (wird angelegt)' },
    ], { ordner: 'Simulat-Streamer' });
    if (!r) return;
    const neu = await nextcloudAnmelden(r);
    if (!neu) return;
    ziel = neu;
    zielZeigen();
    toast('Nextcloud verbunden, die erste Sicherung läuft …');
    await jetztSichern();
  });
  dlg.querySelector('#sich-nc-weg').onclick = versuch(async () => {
    if (!confirm('Nextcloud trennen? Die Sicherungen dort bleiben liegen, es kommen nur keine neuen dazu.')) return;
    const r = await op('core.nextcloudTrennen', {});
    ziel = await op('core.backupZiel', {});
    zielZeigen();
    if (r.geloescht) toast('Nextcloud getrennt');
    else toast('Getrennt. Der Zugang „Simulat-Streamer“ ließ sich in der Nextcloud nicht löschen, bitte dort unter Einstellungen → Sicherheit entfernen.', true);
  });
  const jetztSichern = async () => {
    const name = await op('core.backupNow', {});
    ziel = await op('core.backupZiel', {});
    zielZeigen();
    if (ziel.fehler) toast('Gesichert, aber nicht am zweiten Ort: ' + ziel.fehler, true);
    else toast('Gesichert: ' + name);
    liste.splice(0, liste.length, ...(await op('core.backups', {})));
    dlg.querySelector('#sich-liste').innerHTML = zeilen();
  };
  dlg.querySelector('#sich-jetzt').onclick = versuch(jetztSichern);
});
// Der Benutzer bestätigt den Zugang auf der Seite seiner Nextcloud, hier wird darauf gewartet.
async function nextcloudAnmelden(werte) {
  const { url } = await op('core.nextcloudStart', werte);
  const d = document.createElement('dialog');
  d.className = 'dialog';
  d.innerHTML = `<h2>Mit Nextcloud verbinden</h2>
    <p>Melde dich in dem neuen Fenster an deiner Nextcloud an und klicke dort auf „Zugriff gewähren“. Danach geht es hier von selbst weiter.</p>
    <p class="hinweis">Dein Nextcloud-Passwort sieht der Server dabei nicht. Er bekommt einen eigenen Zugang, den du jederzeit wieder löschen kannst.</p>
    <div class="knoepfe"><a class="knopf" href="${esc(url)}" target="_blank" rel="noopener">Seite noch einmal öffnen</a><button>Abbrechen</button></div>`;
  document.body.appendChild(d);
  d.querySelector('button').onclick = () => d.close();
  d.showModal();
  window.open(url, '_blank', 'noopener');
  try {
    while (d.open) {
      await new Promise(r => setTimeout(r, 2000));
      if (!d.open) break;
      const r = await op('core.nextcloudWarten', {});
      if (!r.wartet) return r;
    }
    return null;
  } finally {
    d.close();
    d.remove();
  }
}

// ---------- Hilfe ----------
// ---------- Overlays ----------
const groesse = n => n < 1024 ? n + ' B' : n < 1048576 ? (n / 1024).toFixed(0) + ' KB' : (n / 1048576).toFixed(1) + ' MB';
// Die Overlays laufen auf einem anderen Port, für den Browser getrennt von dieser Oberfläche
const overlayBasis = () => (ich.overlayPort ? `${location.protocol}//${location.hostname}:${ich.overlayPort}` : location.origin) + ich.overlayPath;
// Fertige OBS-Adresse: Verbindung, Benutzerpfad und ggf. Passwort stehen schon drin
function overlayUrl(pfad) {
  const ws = (status.modules && status.modules.websocket) || {};
  const q = new URLSearchParams({ host: location.hostname, port: ws.port || 8080, endpoint: '/u/' + ich.name });
  if (ich.wsPassword) q.set('passwort', ich.wsPassword);
  // Overlays richten sich nach ihrer Adresse, damit sich ein laufender Stream nie von selbst umstellt
  if (document.documentElement.lang === 'en') q.set('sprache', 'en');
  // Ebenen können eine Auswahl mitbringen, z. B. zaehler.html?gruppe=z2
  const [datei, auswahl] = pfad.split('?');
  return overlayBasis() + pfadUrl(datei) + '?' + (auswahl ? auswahl + '&' : '') + q.toString().replace(/%2F/g, '/');
}
// Abspann: Texte, Tempo, Farben, Abschnitte, Start (abspann-overlay/einstellungen.json)
async function abspannEinstellungen() {
  const EINST = 'abspann-overlay/einstellungen.json';
  const ABSCHNITTE = [['raided', 'Raids'], ['giftbomb', 'Sub-Bomben'], ['giftsub', 'Verschenkte Subs'], ['sub', 'Neue Abos'], ['resub', 'Wieder-Abos'],
    ['cheer', 'Bits'], ['donation', 'Spenden'], ['follow', 'Neue Follower'], ['hypeTrain', 'Hype-Train'], ['moderators', 'Moderatoren'], ['vips', 'VIPs'],
    ['chatters', 'Im Chat dabei'], ['subscribers', 'Abonnenten im Chat']];
  const STD = { titel: 'Danke fürs Zuschauen', untertitel: '', schluss: 'Bis zum nächsten Stream!', tempo: 70, farbe: '#05d9e8', farbe2: '#ff2a6d',
    groesse: 34, breite: 1200, start: 'szene', szene: 'Abspann', wiederholen: false, zahlen: true, abschnitte: [] };
  let einst = Object.assign({}, STD);
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  // Abschnitte: gespeicherte Reihenfolge, fehlende hinten an (aus)
  const abschnitte = (Array.isArray(einst.abschnitte) ? einst.abschnitte : []).filter(a => a && ABSCHNITTE.some(([id]) => id === a.id)).map(a => Object.assign({}, a));
  for (const [id, titel] of ABSCHNITTE) if (!abschnitte.some(a => a.id === id)) abschnitte.push({ id, titel, an: !einst.abschnitte.length && id !== 'subscribers' });

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Abspann</h2>
    <p class="hinweis">Der Server sammelt ab Streamstart, wer gefolgt, abonniert, gecheert, gespendet, geraidet oder geschrieben hat. Bei jedem neuen Stream beginnt die Liste von vorn. Das Overlay ist durchsichtig und liegt über deiner Szene.</p>
    <form id="ab-form" class="vip-form">
      <label>Überschrift<input name="titel"></label>
      <label>Untertitel (optional)<input name="untertitel"></label>
      <label class="vip-voll">Schlusstext am Ende (leer = keiner)<input name="schluss"></label>
      <label>Wann starten?<select name="start">
        <option value="szene">Wenn die OBS-Szene aktiv wird</option>
        <option value="laden">Sofort beim Laden der Browserquelle</option>
        <option value="knopf">Nur per Test-Knopf oder Action</option></select></label>
      <label>OBS-Szene<select name="szene"></select><input name="szeneFrei" placeholder="Szenenname genau wie in OBS" autocomplete="off" hidden><span class="hinweis" id="ab-szenen-info"></span></label>
      <label>Tempo (Pixel pro Sekunde)<input name="tempo" type="number" min="10" max="400" step="5"></label>
      <label>Schriftgröße (px)<input name="groesse" type="number" min="14" max="80"></label>
      <label>Breite (px)<input name="breite" type="number" min="400" max="1900" step="10"></label>
      <label>Farbe Überschriften<input name="farbe" type="color"></label>
      <label>Farbe Linien und Zahlen<input name="farbe2" type="color"></label>
      <label class="check"><input name="zahlen" type="checkbox"> Zahlen zeigen (Bits, Monate, Raid-Zuschauer …)</label>
      <label class="check"><input name="wiederholen" type="checkbox"> endlos wiederholen</label>
      <div class="vip-voll ab-ende"><b>Stream-Ende</b> <span class="hinweis">gilt, wenn du in die OBS-Szene oben wechselst</span></div>
      <label class="check vip-voll"><input name="raidFenster" type="checkbox"> Raid-Fenster in OBS öffnen <span class="hinweis">(zeigt deine bekannten Streamer aus der Shoutout-Liste, die gerade live sind; Name auch frei eingeben)</span></label>
      <div class="vip-voll"><button type="button" id="ab-raidtest" class="klein">Raid-Fenster jetzt in OBS testen</button> <span class="hinweis">öffnet das Fenster sofort, ohne zu raiden</span></div>
      <label>Stream beenden<select name="beenden">
        <option value="nie">nicht automatisch</option>
        <option value="raid">nach dem Raid (ohne Raid: nach dem Abspann)</option>
        <option value="abspann">nach dem Abspann</option></select></label>
      <label>Nachlauf vor dem Beenden (Sekunden)<input name="nachlauf" type="number" min="0" max="600" step="5"></label>
      <p class="hinweis vip-voll">Beendet werden der Multistream und, falls er läuft, auch „Stream starten“ in OBS. Wechselst du vorher aus der Szene raus, wird nichts beendet. Der Raid läuft bei Twitch bis zu 90 Sekunden Countdown. Mit „Sofort raiden“ im Raid-Fenster öffnet sich dazu dein Twitch-Chat im Browser, dort startet „Jetzt raiden“ ihn ohne Warten.</p>
      <label class="check vip-voll"><input name="mikroStumm" type="checkbox"> Mikrofon stummschalten, solange die Abspann-Szene läuft <span class="hinweis">(beim Verlassen der Szene geht es wieder an)</span></label>
      <label>Mikrofon<select name="mikro"></select></label>
      <div class="vip-voll"><b>Abschnitte</b> <span class="hinweis">Haken = anzeigen, Reihenfolge mit ▲▼</span><div id="ab-liste" class="ab-liste"></div></div>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button> <button type="button" id="ab-test">Speichern und in OBS testen</button> <button type="button" id="ab-leeren" class="gefahr">Gesammelte Liste leeren</button></div>
    </form>
    <div class="knoepfe" style="margin-top:12px"><button type="button" id="ab-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const q = sel => dlg.querySelector(sel);
  const f = q('#ab-form');
  for (const k of ['titel', 'untertitel', 'schluss', 'start', 'tempo', 'groesse', 'breite', 'farbe', 'farbe2']) f.elements[k].value = einst[k] ?? '';
  f.elements.zahlen.checked = einst.zahlen !== false;
  f.elements.wiederholen.checked = !!einst.wiederholen;
  f.elements.raidFenster.checked = !!einst.raidFenster;
  f.elements.beenden.value = einst.beenden || 'nie';
  f.elements.mikroStumm.checked = !!einst.mikroStumm;
  // Mikrofon: alle oder eine bestimmte Audioquelle aus OBS
  const mikroListe = namen => {
    const jetzt = f.elements.mikro.options.length ? f.elements.mikro.value : (einst.mikro || '');
    if (jetzt && !namen.includes(jetzt)) namen = [jetzt, ...namen];
    f.elements.mikro.innerHTML = '<option value="">alle Mikrofone</option>' + namen.map(n => `<option value="${esc(n)}">${esc(n)}</option>`).join('');
    f.elements.mikro.value = jetzt;
  };
  mikroListe([]);
  op('obs.request', { requestType: 'GetInputList' }).then(r => {
    const quellen = (r && (r.inputs || (r.responseData || {}).inputs)) || [];
    mikroListe(quellen.filter(x => /input_capture$/.test(x.unversionedInputKind || '')).map(x => x.inputName));
  }).catch(() => {});
  f.elements.nachlauf.value = einst.nachlauf ?? 10;
  // Szene als Auswahlliste: Szenen aus OBS, die gespeicherte Szene und eigene Eingabe
  const FREI = '\u0001frei';
  const szenenListe = (szenen, gewaehlt) => {
    const namen = [...szenen];
    if (gewaehlt && !namen.includes(gewaehlt)) namen.unshift(gewaehlt);
    f.elements.szene.innerHTML = (namen.length ? '' : '<option value="">– keine Szene –</option>')
      + namen.map(n => `<option value="${esc(n)}">${esc(n)}${szenen.includes(n) || !szenen.length ? '' : ' (nicht in OBS gefunden)'}</option>`).join('')
      + `<option value="${FREI}">Andere Szene eingeben …</option>`;
    f.elements.szene.value = gewaehlt || (namen.length ? namen[0] : '');
    f.elements.szeneFrei.hidden = true;
  };
  szenenListe([], einst.szene || 'Abspann');
  f.elements.szene.addEventListener('change', () => {
    const frei = f.elements.szene.value === FREI;
    f.elements.szeneFrei.hidden = !frei;
    if (frei) f.elements.szeneFrei.focus();
  });
  const gewaehlteSzene = () => (f.elements.szene.value === FREI ? f.elements.szeneFrei.value : f.elements.szene.value).trim();
  const szeneAn = () => { f.elements.szene.disabled = f.elements.szeneFrei.disabled = f.elements.start.value !== 'szene' && !f.elements.raidFenster.checked && f.elements.beenden.value === 'nie' && !f.elements.mikroStumm.checked; };
  q('#ab-raidtest').onclick = versuch(async () => {
    const r = await op('streamende.raidFensterTest');
    toast(`Raid-Fenster ist in OBS offen (${r.vorschlaege} Vorschläge live)`);
  });
  f.elements.start.onchange = szeneAn; f.elements.raidFenster.onchange = szeneAn; f.elements.beenden.onchange = szeneAn; f.elements.mikroStumm.onchange = szeneAn; szeneAn();
  op('obs.request', { requestType: 'GetSceneList' }).then(r => {
    const szenen = ((r && (r.scenes || (r.responseData || {}).scenes)) || []).map(x => x.sceneName).filter(Boolean);
    const jetzt = f.elements.szene.value === FREI ? '' : f.elements.szene.value;
    szenenListe(szenen, jetzt || einst.szene || '');
    q('#ab-szenen-info').textContent = szenen.length ? '' : 'OBS meldet keine Szenen.';
  }).catch(() => { q('#ab-szenen-info').textContent = 'OBS ist nicht verbunden, deshalb fehlen die Szenen. Mit „Andere Szene eingeben …“ trägst du den Namen selbst ein.'; });

  const liste = () => {
    q('#ab-liste').innerHTML = abschnitte.map((a, i) => `<div class="ab-zeile">
      <input type="checkbox" data-an="${i}" ${a.an !== false ? 'checked' : ''} title="anzeigen">
      <input data-titel="${i}" value="${esc(a.titel || '')}" placeholder="${esc(ABSCHNITTE.find(([id]) => id === a.id)[1])}">
      <button type="button" class="klein" data-hoch="${i}" ${i ? '' : 'disabled'}>▲</button>
      <button type="button" class="klein" data-runter="${i}" ${i < abschnitte.length - 1 ? '' : 'disabled'}>▼</button></div>`).join('');
    q('#ab-liste').querySelectorAll('[data-an]').forEach(c => c.onchange = () => { abschnitte[+c.dataset.an].an = c.checked; });
    q('#ab-liste').querySelectorAll('[data-titel]').forEach(c => c.oninput = () => { abschnitte[+c.dataset.titel].titel = c.value; });
    const tausch = (i, j) => { [abschnitte[i], abschnitte[j]] = [abschnitte[j], abschnitte[i]]; liste(); };
    q('#ab-liste').querySelectorAll('[data-hoch]').forEach(b => b.onclick = () => tausch(+b.dataset.hoch, +b.dataset.hoch - 1));
    q('#ab-liste').querySelectorAll('[data-runter]').forEach(b => b.onclick = () => tausch(+b.dataset.runter, +b.dataset.runter + 1));
  };
  liste();

  const zahl = (k, min, max, std) => Math.min(max, Math.max(min, Number(f.elements[k].value) || std));
  const speichern = async () => {
    await jsonSchreiben(EINST, {
      titel: f.elements.titel.value.trim(), untertitel: f.elements.untertitel.value.trim(), schluss: f.elements.schluss.value.trim(),
      start: f.elements.start.value, szene: gewaehlteSzene(),
      tempo: zahl('tempo', 10, 400, 70), groesse: zahl('groesse', 14, 80, 34), breite: zahl('breite', 400, 1900, 1200),
      farbe: f.elements.farbe.value, farbe2: f.elements.farbe2.value,
      zahlen: f.elements.zahlen.checked, wiederholen: f.elements.wiederholen.checked,
      raidFenster: f.elements.raidFenster.checked, beenden: f.elements.beenden.value, nachlauf: Math.min(600, Math.max(0, Math.round(Number(f.elements.nachlauf.value) || 0))),
      mikroStumm: f.elements.mikroStumm.checked, mikro: f.elements.mikro.value,
      abschnitte: abschnitte.map(a => ({ id: a.id, titel: (a.titel || '').trim() || ABSCHNITTE.find(([id]) => id === a.id)[1], an: a.an !== false })),
    });
  };
  f.onsubmit = versuch(async e => { e.preventDefault(); await speichern(); toast('Abspann gespeichert'); });
  q('#ab-test').onclick = versuch(async () => { await speichern(); await overlayTesten('abspann-overlay'); });
  q('#ab-leeren').onclick = versuch(async () => {
    if (!confirm('Die bisher gesammelten Namen löschen? Beim nächsten Streamstart passiert das sowieso automatisch.')) return;
    await op('credits.clear', {}); toast('Liste geleert');
  });
  q('#ab-zu').onclick = () => dlg.close();
  dlg.showModal();
}
const pfadUrl = p => p.split('/').map(encodeURIComponent).join('/');

// Einstellungen der mitgelieferten Overlays: Einstellseite öffnen (verbindet sich mit diesem Server)
const EINSTELLUNGEN = {
  'alert-overlay': () => window.open(overlayUrl('alert-overlay/alerts-einstellungen.html'), '_blank'),
  'werbe-overlay': () => window.open(overlayUrl('werbe-overlay/einstellungen.html'), '_blank'),
  'shoutout-overlay': bekannteBearbeiten,
  'vip-overlay': vipEinstellungen,
  'abspann-overlay': abspannEinstellungen,
  'subathon-overlay': () => window.open(overlayUrl('subathon-overlay/subathon-dock.html'), '_blank'),
  'soundboard-overlay': () => zumTab('soundboard'),
  'roulette-overlay': rouletteEinstellungen,
  'spielautomat-overlay': spielautomatEinstellungen,
  'zaehler-overlay': zaehlerEinstellungen,
  'chat-overlay': chatEinstellungen,
  'maskottchen-overlay': maskottchenEinstellungen,
  'eve-overlay': eveEinstellungen,
  'steam-overlay': steamEinstellungen,
  'musik-overlay': musikEinstellungen,
};
const EINST_TEXT = { 'subathon-overlay': '⏱ Steuerung', 'soundboard-overlay': '🔊 Einträge' };

// Shoutout: bekannte Streamer mit eigenem Text und Sound.
// Gespeichert in shoutout-overlay/bekannte.json ({login: text}) und shoutout-overlay/sounds/<login>.mp3
async function bekannteBearbeiten() {
  const ORDNER = 'shoutout-overlay/';
  const DATEI = ORDNER + 'bekannte.json';
  const soundPfad = login => ORDNER + 'sounds/' + login + '.mp3';
  const normLogin = t => t.trim().replace(/^@/, '').replace(/^https?:\/\/(www\.)?twitch\.tv\//i, '').replace(/\/.*$/, '').toLowerCase();
  let liste = {}, sounds = new Set(), bearbeite = null;

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Shoutout-Einstellungen</h2>
    <form id="so-anzeige" class="so-anzeige">
      <h3>Anzeige</h3>
      <label>Szene in OBS<select name="szene"></select><input name="szeneFrei" placeholder="Szenenname genau wie in OBS" autocomplete="off" hidden></label>
      <label>Überschrift<input name="titel" placeholder="Schaut mal vorbei!"></label>
      <label>Dauer (Sek.)<input name="dauer" type="number" min="2" max="120"></label>
      <label>Lautstärke %<input name="lautstaerke" type="number" min="0" max="100" step="5"></label>
      <small class="hinweis so-voll" id="so-szenen-info"></small>
      <div class="so-form-knoepfe"><button class="primaer">Anzeige speichern</button><small class="hinweis">Shoutouts in anderen Szenen warten, bis du zurück in dieser Szene bist. Die Dauer gilt, wenn es keinen Sound gibt. Änderungen kommen nach spätestens 30 Sekunden im Overlay an.</small></div>
    </form>
    <h3>Bekannte Streamer</h3>
    <p class="hinweis">Diese Streamer bekommen beim ersten Chatten im Stream automatisch einen Shoutout, mit deinem Text auf der Karte und ihrem eigenen Sound. Über <code>!so</code> zeigt die Karte Text und Sound ebenfalls.</p>
    <form id="so-form" class="so-form">
      <label>Streamername<input name="login" placeholder="z. B. beispielkanal" autocomplete="off" required></label>
      <label>Text auf der Karte<input name="text" placeholder="z. B. Mein Lieblings-Streamer!" autocomplete="off"></label>
      <label>Sound (MP3)<input name="sound" type="file" accept=".mp3,audio/mpeg"></label>
      <small id="so-sound-info" class="hinweis so-voll"></small>
      <div class="so-form-knoepfe"><button class="primaer" id="so-speichern">Hinzufügen</button><button type="button" id="so-abbrechen" hidden>Abbrechen</button></div>
    </form>
    <div class="so-tabelle"><table class="tabelle"><thead><tr><th>Streamer</th><th>Text</th><th>Sound</th><th></th></tr></thead><tbody id="so-liste"></tbody></table></div>
    <div class="so-standard"><b>Standard-Sound</b> für alle ohne eigenen Sound:
      <span id="so-standard-info"></span>
      <label class="knopf">Hochladen <input type="file" id="so-standard-datei" accept=".mp3,audio/mpeg" hidden></label>
      <button type="button" id="so-standard-weg" class="gefahr" hidden>Entfernen</button></div>
    <div class="knoepfe" style="margin-top:12px"><button type="button" id="so-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const q = sel => dlg.querySelector(sel);
  const f = q('#so-form');
  const hochladen = async (pfad, datei) => {
    if (!/\.mp3$/i.test(datei.name) && datei.type !== 'audio/mpeg') throw new Error('Bitte eine MP3-Datei wählen');
    await dateiSchreiben(pfad, datei);
  };
  const loeschen = pfad => api('DELETE', 'files?path=' + encodeURIComponent(pfad)).catch(() => {});
  const speichereListe = async () => {
    const sortiert = Object.fromEntries(Object.entries(liste).sort(([a], [b]) => a.localeCompare(b)));
    await jsonSchreiben(DATEI, sortiert);
  };

  async function laden() {
    try { liste = await (await fetch(overlayBasis() + DATEI + '?v=' + Date.now())).json() || {}; } catch { liste = {}; }
    const dateien = await api('GET', 'files');
    sounds = new Set(dateien.map(d => d.path).filter(p => p.startsWith(ORDNER + 'sounds/')));
    zeichnen();
  }
  function zeichnen() {
    const logins = Object.keys(liste).sort((a, b) => a.localeCompare(b));
    q('#so-liste').innerHTML = logins.map(l => `<tr class="${l === bearbeite ? 'aktiv' : ''}">
        <td><b>${esc(l)}</b><br><a class="hinweis" href="https://twitch.tv/${encodeURIComponent(l)}" target="_blank" rel="noopener">twitch.tv/${esc(l)}</a></td>
        <td>${liste[l] ? esc(liste[l]) : '<span class="hinweis">kein Text</span>'}</td>
        <td>${sounds.has(soundPfad(l)) ? `<button type="button" data-hoeren="${esc(l)}" title="Anhören">▶ ${esc(l)}.mp3</button>` : '<span class="hinweis">Standard-Sound</span>'}</td>
        <td class="so-aktionen"><button type="button" data-bearb="${esc(l)}">Bearbeiten</button> <button type="button" class="gefahr" data-weg="${esc(l)}">Löschen</button></td></tr>`).join('')
      || '<tr><td colspan="4" class="hinweis">Noch keine Streamer eingetragen.</td></tr>';
    const std = ORDNER + 'sounds/standard.mp3';
    q('#so-standard-info').innerHTML = sounds.has(std) ? `<button type="button" data-hoeren="standard">▶ standard.mp3</button>` : '<span class="hinweis">keiner, Karte ohne Ton</span>';
    q('#so-standard-weg').hidden = !sounds.has(std);
    dlg.querySelectorAll('[data-hoeren]').forEach(b => b.onclick = () => anhoeren(soundPfad(b.dataset.hoeren)));
    dlg.querySelectorAll('[data-bearb]').forEach(b => b.onclick = () => starteBearbeiten(b.dataset.bearb));
    dlg.querySelectorAll('[data-weg]').forEach(b => b.onclick = versuch(async () => {
      const l = b.dataset.weg;
      if (!confirm(`„${l}“ aus der Liste löschen?` + (sounds.has(soundPfad(l)) ? ' Der Sound wird auch gelöscht.' : ''))) return;
      delete liste[l];
      await speichereListe();
      if (sounds.has(soundPfad(l))) await loeschen(soundPfad(l));
      if (bearbeite === l) formLeeren();
      toast(l + ' gelöscht');
      await laden();
    }));
  }
  function formLeeren() {
    bearbeite = null; f.reset();
    q('#so-speichern').textContent = 'Hinzufügen';
    q('#so-abbrechen').hidden = true;
    q('#so-sound-info').textContent = '';
    zeichnen();
  }
  function starteBearbeiten(l) {
    bearbeite = l;
    f.elements.login.value = l;
    f.elements.text.value = liste[l] || '';
    f.elements.sound.value = '';
    q('#so-sound-info').textContent = sounds.has(soundPfad(l)) ? 'Vorhanden: ' + l + '.mp3 (leer lassen = behalten)' : 'noch kein eigener Sound';
    q('#so-speichern').textContent = 'Änderungen speichern';
    q('#so-abbrechen').hidden = false;
    zeichnen();
    f.elements.login.focus();
  }
  q('#so-abbrechen').onclick = formLeeren;
  f.onsubmit = versuch(async e => {
    e.preventDefault();
    const login = normLogin(f.elements.login.value);
    if (!/^[a-z0-9_]{2,25}$/.test(login)) throw new Error('Bitte einen gültigen Twitch-Namen eingeben (Buchstaben, Zahlen, _)');
    if (login !== bearbeite && login in liste) throw new Error(login + ' steht schon in der Liste. Zum Ändern auf „Bearbeiten“ klicken.');
    const datei = f.elements.sound.files[0];
    if (datei) await hochladen(soundPfad(login), datei);
    // umbenannt: alten Eintrag entfernen, Sound mitnehmen
    if (bearbeite && bearbeite !== login) {
      delete liste[bearbeite];
      if (sounds.has(soundPfad(bearbeite))) {
        if (!datei) {
          const alt = await (await fetch(overlayBasis() + pfadUrl(soundPfad(bearbeite)) + '?v=' + Date.now())).blob();
          await hochladen(soundPfad(login), new File([alt], login + '.mp3', { type: 'audio/mpeg' }));
        }
        await loeschen(soundPfad(bearbeite));
      }
    }
    liste[login] = f.elements.text.value.trim();
    await speichereListe();
    toast(bearbeite ? login + ' gespeichert' : login + ' hinzugefügt');
    bearbeite = null;
    await laden();
    formLeeren();
  });
  q('#so-standard-datei').onchange = versuch(async e => {
    const d = e.target.files[0]; if (!d) return;
    await hochladen(ORDNER + 'sounds/standard.mp3', d); e.target.value = '';
    toast('Standard-Sound gespeichert'); await laden();
  });
  q('#so-standard-weg').onclick = versuch(async () => {
    if (!confirm('Standard-Sound löschen?')) return;
    await loeschen(ORDNER + 'sounds/standard.mp3'); await laden();
  });
  q('#so-zu').onclick = () => { anhoeren(null); dlg.close(); };

  // Anzeige: Szene, Überschrift, Dauer, Lautstärke (shoutout-overlay/einstellungen.json)
  const EINST = ORDNER + 'einstellungen.json';
  const fa = q('#so-anzeige');
  let einst = { szene: 'Game', titel: 'Schaut mal vorbei!', dauer: 12, lautstaerke: 0.8 };
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now()); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  // Auswahlliste: immer anzeigen, Szenen aus OBS, gespeicherte Szene, eigene Eingabe
  const FREI = '\u0001frei';
  const szenenListe = (szenen, gewaehlt) => {
    const namen = [...szenen];
    if (gewaehlt && !namen.includes(gewaehlt)) namen.unshift(gewaehlt);
    fa.elements.szene.innerHTML = `<option value="">Immer anzeigen (jede Szene)</option>`
      + namen.map(n => `<option value="${esc(n)}">${esc(n)}${szenen.includes(n) || !szenen.length ? '' : ' (nicht in OBS gefunden)'}</option>`).join('')
      + `<option value="${FREI}">Andere Szene eingeben …</option>`;
    fa.elements.szene.value = gewaehlt || '';
    fa.elements.szeneFrei.hidden = true;
  };
  fa.elements.szene.onchange = () => {
    const frei = fa.elements.szene.value === FREI;
    fa.elements.szeneFrei.hidden = !frei;
    if (frei) fa.elements.szeneFrei.focus();
  };
  szenenListe([], einst.szene || '');
  fa.elements.titel.value = einst.titel || '';
  fa.elements.dauer.value = einst.dauer;
  fa.elements.lautstaerke.value = Math.round((einst.lautstaerke ?? 0.8) * 100);
  op('obs.request', { requestType: 'GetSceneList' }).then(r => {
    const szenen = ((r && (r.scenes || (r.responseData || {}).scenes)) || []).map(x => x.sceneName).filter(Boolean);
    const jetzt = fa.elements.szene.value === FREI ? '' : fa.elements.szene.value;
    szenenListe(szenen, jetzt);
    q('#so-szenen-info').textContent = szenen.length ? '' : 'OBS meldet keine Szenen.';
  }).catch(() => { q('#so-szenen-info').textContent = 'OBS ist nicht verbunden, deshalb fehlen die Szenen in der Liste. Mit „Andere Szene eingeben …“ kannst du den Namen selbst eintragen.'; });
  fa.onsubmit = versuch(async e => {
    e.preventDefault();
    const neu = {
      szene: (fa.elements.szene.value === FREI ? fa.elements.szeneFrei.value : fa.elements.szene.value).trim(),
      titel: fa.elements.titel.value.trim() || 'Schaut mal vorbei!',
      dauer: Math.min(120, Math.max(2, Number(fa.elements.dauer.value) || 12)),
      lautstaerke: Math.min(100, Math.max(0, Number(fa.elements.lautstaerke.value) || 0)) / 100,
    };
    await jsonSchreiben(EINST, neu);
    szenenListe([...fa.elements.szene.options].map(o => o.value).filter(v => v && v !== FREI && v !== neu.szene).concat(neu.szene ? [neu.szene] : []).filter((v, i, a) => a.indexOf(v) === i), neu.szene);
    toast(neu.szene ? `Gespeichert: Shoutouts erscheinen in der Szene „${neu.szene}“` : 'Gespeichert: Shoutouts erscheinen immer, wenn die Quelle sichtbar ist');
  });
  await laden();
  dlg.showModal();
  f.elements.login.focus();
}

// VIP-Begrüßung: Texte, wer begrüßt wird, Chatnachricht, Farbe, Sounds (vip-overlay/einstellungen.json, vip-overlay/sounds/)
async function vipEinstellungen() {
  const ORDNER = 'vip-overlay/';
  const EINST = ORDNER + 'einstellungen.json';
  const STD = { wer: 'vip', zusaetzlich: '', titel: 'VIP im Chat', text: 'ist jetzt da – Platz machen!', nachricht: true, chat: '', dauer: 8, lautstaerke: 0.8, farbe: '#ffd34d' };
  let einst = Object.assign({}, STD);
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  if (Array.isArray(einst.zusaetzlich)) einst.zusaetzlich = einst.zusaetzlich.join(', ');

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>VIP-Begrüßung</h2>
    <p class="hinweis">Wer zum ersten Mal im Stream schreibt und zur gewählten Gruppe gehört, bekommt im VIP-Overlay eine Karte mit Profilbild. Platzhalter: <code>{name}</code>.</p>
    <form id="vip-form" class="vip-form">
      <label>Wer wird begrüßt?<select name="wer">
        <option value="vip">VIPs</option><option value="vip_mod">VIPs und Moderatoren</option><option value="vip_mod_abo">VIPs, Moderatoren und Abonnenten</option></select></label>
      <label>Zusätzlich diese Zuschauer<input name="zusaetzlich" placeholder="login1, login2" autocomplete="off"></label>
      <label>Überschrift<input name="titel"></label>
      <label>Text unter dem Namen<input name="text"></label>
      <label class="vip-voll">Chatnachricht (leer = keine)<input name="chat" placeholder="z. B. 💎 Willkommen, @{name}!"></label>
      <label>Dauer ohne Sound (Sek.)<input name="dauer" type="number" min="2" max="60"></label>
      <label>Lautstärke %<input name="lautstaerke" type="number" min="0" max="100" step="5"></label>
      <label>Farbe<input name="farbe" type="color"></label>
      <label class="check"><input name="nachricht" type="checkbox"> erste Chatnachricht auf der Karte zeigen</label>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button></div>
    </form>
    <h3>Sounds</h3>
    <p class="hinweis">Jeder VIP kann einen eigenen Sound bekommen, sonst spielt der Standard-Sound. Mit Sound bleibt die Karte so lange, wie er läuft.</p>
    <div class="so-tabelle"><table class="tabelle"><thead><tr><th>Für</th><th>Sound</th><th></th></tr></thead><tbody id="vip-sounds"></tbody></table></div>
    <form id="vip-sound-form" class="vip-sound-form">
      <label>Für<select name="wer"><option value="standard">Standard-Sound (alle VIPs)</option></select>
        <input name="login" placeholder="Twitch-Name" autocomplete="off" hidden></label>
      <label>MP3<input name="datei" type="file" accept=".mp3,audio/mpeg" required></label>
      <button class="primaer">Hochladen</button>
    </form>
    <h3>Testen</h3>
    <form id="vip-test" class="vip-sound-form">
      <label>Twitch-Name<input name="login" placeholder="z. B. ein VIP aus deinem Chat" autocomplete="off" required></label>
      <button class="primaer">Mit echtem Profilbild zeigen</button>
      <small class="hinweis">Speichere vorher. Der Test zeigt nur die Karte, ohne Chatnachricht.</small>
    </form>
    <div class="knoepfe" style="margin-top:12px"><button type="button" id="vip-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => { anhoeren(null); dlg.remove(); });
  const q = sel => dlg.querySelector(sel);
  const f = q('#vip-form');
  for (const k of ['wer', 'zusaetzlich', 'titel', 'text', 'chat', 'dauer', 'farbe']) f.elements[k].value = einst[k] ?? '';
  f.elements.lautstaerke.value = Math.round((einst.lautstaerke ?? 0.8) * 100);
  f.elements.nachricht.checked = einst.nachricht !== false;
  f.onsubmit = versuch(async e => {
    e.preventDefault();
    const neu = {
      wer: f.elements.wer.value,
      zusaetzlich: f.elements.zusaetzlich.value.split(/[\s,;]+/).map(n => n.replace(/^@/, '').toLowerCase()).filter(Boolean),
      titel: f.elements.titel.value.trim(),
      text: f.elements.text.value.trim(),
      nachricht: f.elements.nachricht.checked,
      chat: f.elements.chat.value.trim(),
      dauer: Math.min(60, Math.max(2, Number(f.elements.dauer.value) || 8)),
      lautstaerke: Math.min(100, Math.max(0, Number(f.elements.lautstaerke.value) || 0)) / 100,
      farbe: f.elements.farbe.value,
    };
    await jsonSchreiben(EINST, neu);
    toast('VIP-Begrüßung gespeichert');
  });

  async function sounds() {
    const liste = (await api('GET', 'files')).map(d => d.path).filter(x => x.startsWith(ORDNER + 'sounds/') && /\.mp3$/i.test(x));
    q('#vip-sounds').innerHTML = liste.map(x => {
      const datei = x.split('/').pop(), name = datei.replace(/\.mp3$/i, '');
      return `<tr><td>${name === 'standard' ? '<b>Standard</b> (alle VIPs)' : esc(name)}</td><td>${esc(datei)}</td>
        <td class="so-aktionen"><button type="button" data-hoeren="${esc(x)}">▶ Anhören</button> <button type="button" class="gefahr" data-weg="${esc(x)}">Löschen</button></td></tr>`;
    }).join('') || '<tr><td colspan="3" class="hinweis">Noch keine Sounds, die Karte kommt ohne Ton.</td></tr>';
    dlg.querySelectorAll('[data-hoeren]').forEach(b => b.onclick = () => anhoeren(b.dataset.hoeren));
    dlg.querySelectorAll('[data-weg]').forEach(b => b.onclick = versuch(async () => {
      if (!confirm('Sound „' + b.dataset.weg.split('/').pop() + '“ löschen?')) return;
      await api('DELETE', 'files?path=' + encodeURIComponent(b.dataset.weg));
      await sounds();
    }));
  }
  q('#vip-sound-form').onsubmit = versuch(async e => {
    e.preventDefault();
    const sf = e.target, datei = sf.elements.datei.files[0];
    const login = (sf.elements.wer.value === FREI ? sf.elements.login.value : sf.elements.wer.value).trim().replace(/^@/, '').toLowerCase();
    if (!/^[a-z0-9_]{2,25}$/.test(login)) throw new Error('Bitte einen gültigen Twitch-Namen eingeben (Buchstaben, Zahlen, _)');
    if (!datei || (!/\.mp3$/i.test(datei.name) && datei.type !== 'audio/mpeg')) throw new Error('Bitte eine MP3-Datei wählen');
    await dateiSchreiben(ORDNER + 'sounds/' + login + '.mp3', datei);
    sf.reset(); sf.elements.login.hidden = true; toast('Sound gespeichert'); await sounds();
  });
  // Auswahl: Standard, VIPs von Twitch, zusätzliche Namen, eigene Eingabe
  const FREI = '\u0001frei';
  const wer = q('#vip-sound-form').elements.wer;
  wer.onchange = () => {
    const frei = wer.value === FREI;
    q('#vip-sound-form').elements.login.hidden = !frei;
    if (frei) q('#vip-sound-form').elements.login.focus();
  };
  const werListe = (vips, info) => {
    const extra = String(einst.zusaetzlich || '').split(/[\s,;]+/).map(n => n.replace(/^@/, '').toLowerCase()).filter(Boolean)
      .filter(n => !vips.some(v => v.login === n));
    wer.innerHTML = `<option value="standard">Standard-Sound (alle VIPs)</option>`
      + (vips.length ? `<optgroup label="VIPs">${vips.map(v => `<option value="${esc(v.login)}">${esc(v.name || v.login)}</option>`).join('')}</optgroup>` : '')
      + (extra.length ? `<optgroup label="Zusätzlich">${extra.map(n => `<option value="${esc(n)}">${esc(n)}</option>`).join('')}</optgroup>` : '')
      + `<option value="${FREI}">${esc(info || 'Anderer Name …')}</option>`;
  };
  werListe([]);
  op('twitch.getVips', {}).then(v => werListe(Array.isArray(v) ? v.filter(x => x && x.login) : []))
    .catch(() => werListe([], 'Anderer Name … (VIP-Liste von Twitch nicht abrufbar)'));
  q('#vip-test').onsubmit = versuch(async e => {
    e.preventDefault();
    const login = e.target.elements.login.value.trim().replace(/^@/, '').toLowerCase();
    await api('POST', 'actions/' + encodeURIComponent('VIP Begrüßung') + '/run', { wait: true, args: { vipLogin: login } });
    toast('Test gesendet, schau in OBS');
  });
  q('#vip-zu').onclick = () => dlg.close();
  await sounds();
  dlg.showModal();
}

// Zähler: Auswahl, Reihenfolge, Beschriftung und Aussehen (zaehler-overlay/einstellungen.json).
// Welche Zähler es gibt, steht in zaehler-overlay/arten.js.
async function zaehlerEinstellungen() {
  const ORDNER = 'zaehler-overlay/', EINST = ORDNER + 'einstellungen.json';
  if (!window.ZAEHLER_ARTEN) await new Promise((ok, f) => {
    const s = document.createElement('script');
    s.src = overlayBasis() + ORDNER + 'arten.js?v=' + Date.now();
    s.onload = ok;
    s.onerror = () => f(new Error('Liste der Zähler nicht gefunden, bitte bei Zähler im Menü ⋯ auf „Aktualisieren“ klicken'));
    document.head.appendChild(s);
  });
  const englisch = document.documentElement.lang === 'en';
  const arten = window.ZAEHLER_ARTEN.map(a => englisch && a.en ? { ...a, name: a.en, info: a.infoEn || a.info } : a);
  const STD = { darstellung: 'leiste', position: 'unten-mitte', groesse: 100, farbe: '#00e5ff', hintergrund: true, wechsel: 6 };
  let einst = {};
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  // gespeicherte Reihenfolge zuerst, danach alle übrigen Zähler ausgeschaltet
  const listeAus = z0 => {
    const l = z0.filter(z => z && arten.some(a => a.id === z.id)).map(z => ({ id: z.id, an: z.an !== false, name: z.name || '' }));
    for (const a of arten) if (!l.some(z => z.id === a.id)) l.push({ id: a.id, an: false, name: '' });
    return l;
  };
  const neueId = () => 'z' + Date.now().toString(36);
  // ältere Einstellungen kennen nur eine Gruppe, deren Werte direkt in der Datei stehen
  const gruppen = (Array.isArray(einst.gruppen) && einst.gruppen.length ? einst.gruppen : [einst]).map((g, i) => Object.assign({ id: 'z' + (i + 1), name: `Zähler ${i + 1}` }, STD, g,
    { zaehler: listeAus(Array.isArray(g.zaehler) ? g.zaehler : arten.filter(a => a.an).map(a => ({ id: a.id }))) }));
  let gruppe = gruppen[0], liste = gruppe.zaehler;
  // aktuelle Zahlen daneben zeigen; ohne Verbindung bleibt die Spalte leer
  let jetzt = {};

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Zähler</h2>
    <p class="hinweis">Jeder Zähler hat seine eigene Auswahl, Position und sein eigenes Aussehen.</p>
    <div class="rl-raeder" id="zl-gruppen"></div>
    <form id="zl-form" class="vip-form">
      <label>Name<input name="name" maxlength="40"></label>
      <label>Darstellung<select name="darstellung">
        <option value="leiste">Leiste nebeneinander</option><option value="liste">Liste untereinander</option><option value="wechsel">Einer nach dem anderen</option></select></label>
      <label data-nur-wechsel>Wechsel alle (Sek.)<input name="wechsel" type="number" min="2" max="120"></label>
      <label>Position<select name="position">${[['oben', 'Oben'], ['mitte', 'Mitte'], ['unten', 'Unten']].map(([v, n]) => [['links', 'links'], ['mitte', 'mittig'], ['rechts', 'rechts']].map(([w, m]) => `<option value="${v}-${w}">${n} ${m}</option>`).join('')).join('')}</select></label>
      <label>Größe %<input name="groesse" type="number" min="40" max="300" step="5"></label>
      <label>Farbe<input name="farbe" type="color"></label>
      <label class="check"><input name="hintergrund" type="checkbox"> dunkler Hintergrund hinter den Zahlen</label>
      <h3 class="vip-voll">Was wird gezeigt?</h3>
      <p class="hinweis vip-voll">Zähler ohne Zahl werden im Stream ausgeblendet, z. B. Kick, solange es nicht verbunden ist. YouTube und Kick verbindest du im Tab Multistream.</p>
      <div class="so-tabelle zl-rahmen vip-voll"><table class="tabelle zl-tabelle"><thead><tr><th></th><th>Zähler</th><th>Beschriftung</th><th>Jetzt</th><th></th></tr></thead><tbody id="zl-liste"></tbody></table></div>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button><button type="button" id="zl-vorschau">Speichern und Vorschau</button><button type="button" id="zl-adresse" title="Für eine eigene Browserquelle in OBS, die nur diesen Zähler zeigt">Adresse nur für diesen Zähler</button><button type="button" class="gefahr" id="zl-weg">Diesen Zähler löschen</button></div>
    </form>
    <div class="knoepfe"><button type="button" id="zl-null" title="Für die Zähler seit Streamstart, z. B. nach einem Test">Zähler seit Streamstart auf 0</button><button type="button" id="zl-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const q = sel => dlg.querySelector(sel);
  const f = q('#zl-form').elements;
  const form = () => { q('[data-nur-wechsel]').hidden = f.darstellung.value !== 'wechsel'; };
  f.darstellung.onchange = form;
  const grenze = (n, min, max, std) => Math.min(max, Math.max(min, Number(n) || std));
  const uebernehmen = () => Object.assign(gruppe, {
    name: f.name.value.trim(), darstellung: f.darstellung.value, position: f.position.value,
    groesse: grenze(f.groesse.value, 40, 300, 100), farbe: f.farbe.value,
    hintergrund: f.hintergrund.checked, wechsel: grenze(f.wechsel.value, 2, 120, 6),
  });
  const zeigeGruppe = g => {
    gruppe = g; liste = g.zaehler;
    for (const k of ['name', 'darstellung', 'wechsel', 'position', 'groesse', 'farbe']) f[k].value = g[k];
    f.hintergrund.checked = g.hintergrund !== false;
    form();
    q('#zl-weg').hidden = gruppen.length < 2;
    q('#zl-gruppen').innerHTML = gruppen.map((x, i) => `<button type="button" data-gruppe="${i}" class="${x === g ? 'aktiv' : ''}" aria-pressed="${x === g}">${esc(x.name || 'Ohne Namen')}</button>`).join('') + '<button type="button" id="zl-neu">+ Zähler</button>';
    q('#zl-gruppen').querySelectorAll('[data-gruppe]').forEach(b => b.onclick = () => { uebernehmen(); zeigeGruppe(gruppen[b.dataset.gruppe]); });
    q('#zl-neu').onclick = () => {
      uebernehmen();
      // Aussehen übernehmen, aber eine freie Position nehmen
      const frei = [...f.position.options].map(o => o.value).reverse().find(o => !gruppen.some(x => x.position === o)) || STD.position;
      let n = gruppen.length + 1;
      while (gruppen.some(x => x.name === `Zähler ${n}`)) n++;
      const neu = Object.assign({}, gruppe, { id: neueId(), name: `Zähler ${n}`, position: frei, zaehler: listeAus([]) });
      gruppen.push(neu);
      zeigeGruppe(neu);
    };
    zeichnen();
  };
  f.name.oninput = () => { const b = q('#zl-gruppen .aktiv'); if (b) b.textContent = f.name.value.trim() || 'Ohne Namen'; };

  const wert = id => {
    const n = jetzt[id];
    if (typeof n !== 'number') return '–';
    if (id === 'laufzeit') return `${Math.floor(n / 3600)}:${String(Math.floor(n / 60) % 60).padStart(2, '0')} h`;
    return n.toLocaleString('de-DE', id === 'spenden' ? { minimumFractionDigits: 2, maximumFractionDigits: 2 } : { maximumFractionDigits: 0 });
  };
  const zeichnen = () => {
    q('#zl-liste').innerHTML = liste.map((z, i) => {
      const a = arten.find(x => x.id === z.id);
      return `<tr><td><input type="checkbox" data-an="${i}" id="zl-an-${i}" ${z.an ? 'checked' : ''}></td>
        <td><label for="zl-an-${i}"><b>${esc(a.name)}</b><br><span class="hinweis">${esc(a.info)}</span></label></td>
        <td><input data-name="${i}" value="${esc(z.name)}" placeholder="${esc(a.name)}" maxlength="30" aria-label="Beschriftung für ${esc(a.name)}"></td>
        <td class="zl-wert">${esc(wert(z.id))}</td>
        <td class="so-aktionen"><button type="button" class="klein" data-hoch="${i}" ${i ? '' : 'disabled'} aria-label="nach oben" title="nach oben">↑</button> <button type="button" class="klein" data-runter="${i}" ${i < liste.length - 1 ? '' : 'disabled'} aria-label="nach unten" title="nach unten">↓</button></td></tr>`;
    }).join('');
    dlg.querySelectorAll('[data-an]').forEach(c => c.onchange = () => { liste[c.dataset.an].an = c.checked; });
    dlg.querySelectorAll('[data-name]').forEach(c => c.oninput = () => { liste[c.dataset.name].name = c.value; });
    const tausche = (i, j) => { [liste[i], liste[j]] = [liste[j], liste[i]]; zeichnen(); };
    dlg.querySelectorAll('[data-hoch]').forEach(b => b.onclick = () => tausche(+b.dataset.hoch, b.dataset.hoch - 1));
    dlg.querySelectorAll('[data-runter]').forEach(b => b.onclick = () => tausche(+b.dataset.runter, +b.dataset.runter + 1));
  };
  const zahlenHolen = async () => {
    jetzt = (await op('zaehler.get')).werte || {};
    dlg.querySelectorAll('.zl-wert').forEach((td, i) => { td.textContent = wert(liste[i].id); });
  };
  const speichern = async () => {
    uebernehmen();
    const leer = [gruppe, ...gruppen].find(g => !g.zaehler.some(z => z.an));
    if (leer) { zeigeGruppe(leer); throw new Error(`Bei „${leer.name || 'Ohne Namen'}“ ist noch nichts angehakt`); }
    await jsonSchreiben(EINST, { gruppen: gruppen.map(g => Object.assign({}, g, {
      zaehler: g.zaehler.map(z => Object.assign({ id: z.id, an: z.an }, z.name.trim() ? { name: z.name.trim() } : {})),
    })) });
    toast('Zähler gespeichert, OBS übernimmt es nach ein paar Sekunden');
    await ladeOverlays();   // Ebenen in „Alle Overlays zusammen“ anpassen
  };
  q('#zl-form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); });
  q('#zl-vorschau').onclick = versuch(async () => { await speichern(); overlayVorschau(ORDNER + 'zaehler.html', 'Zähler'); });
  q('#zl-adresse').onclick = versuch(async () => {
    await speichern();
    await kopieren(overlayUrl(ORDNER + 'zaehler.html') + '&gruppe=' + encodeURIComponent(gruppe.id));
    toast('Gespeichert und Adresse kopiert');
  });
  q('#zl-weg').onclick = () => {
    if (!confirm(`„${f.name.value.trim() || 'Ohne Namen'}“ löschen? Endgültig weg ist er erst mit „Speichern“.`)) return;
    const i = gruppen.indexOf(gruppe);
    gruppen.splice(i, 1);
    zeigeGruppe(gruppen[Math.max(0, i - 1)]);
  };
  q('#zl-null').onclick = versuch(async () => {
    if (!confirm('Alle Zähler seit Streamstart auf 0 setzen?')) return;
    await op('zaehler.nullen'); await zahlenHolen(); toast('Zähler stehen auf 0');
  });
  q('#zl-zu').onclick = () => dlg.close();
  zeigeGruppe(gruppe);
  dlg.showModal();
  zahlenHolen().catch(() => {});
}

// Chat-Overlay: Position, Aussehen und was gezeigt wird (chat-overlay/einstellungen.json)
async function chatEinstellungen() {
  const ORDNER = 'chat-overlay/', EINST = ORDNER + 'einstellungen.json';
  let einst = { position: 'unten-links', breite: 560, hoehe: 760, schrift: 26, farbe: '#00e5ff', hintergrund: 'karte', anzahl: 15, zeit: 0,
    twitch: true, youtube: true, kick: true, plattform: true, abzeichen: true, emotes: true, befehle: false, verstecken: '' };
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  const ZAHLEN = { breite: [200, 1860], hoehe: [100, 1020], schrift: [12, 80], anzahl: [1, 100], zeit: [0, 3600] };
  const HAKEN = { twitch: 'Twitch', youtube: 'YouTube', kick: 'Kick', plattform: 'Plattform-Zeichen vor dem Namen', abzeichen: 'Abzeichen für Mods, VIPs und Abos',
    emotes: 'Emotes von 7TV, BetterTTV und FrankerFaceZ', befehle: 'Befehle zeigen (Nachrichten mit ! am Anfang)' };
  const zahl = (k, name) => `<label>${name}<input name="${k}" type="number" min="${ZAHLEN[k][0]}" max="${ZAHLEN[k][1]}"></label>`;
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Chat</h2>
    <form id="ch-form" class="vip-form">
      <label>Position<select name="position">${[['oben', 'Oben'], ['mitte', 'Mitte'], ['unten', 'Unten']].map(([v, n]) => [['links', 'links'], ['mitte', 'mittig'], ['rechts', 'rechts']].map(([w, m]) => `<option value="${v}-${w}">${n} ${m}</option>`).join('')).join('')}</select></label>
      ${zahl('breite', 'Breite (Pixel)')}${zahl('hoehe', 'Höhe (Pixel)')}${zahl('schrift', 'Schriftgröße')}
      <label>Hintergrund<select name="hintergrund"><option value="karte">dunkle Karte pro Nachricht</option><option value="ohne">ohne, Text mit Schatten</option></select></label>
      <label>Farbe für Super Chats<input name="farbe" type="color"></label>
      ${zahl('anzahl', 'Höchstens so viele Nachrichten')}${zahl('zeit', 'Ausblenden nach (Sek., 0 = nie)')}
      <h3 class="vip-voll">Was wird gezeigt?</h3>
      ${Object.entries(HAKEN).map(([k, n]) => `<label class="check"><input name="${k}" type="checkbox"> ${n}</label>`).join('')}
      <label class="vip-voll">Diese Namen nicht zeigen (mit Komma getrennt)<input name="verstecken" placeholder="streamelements, nightbot"></label>
      <p class="hinweis vip-voll">YouTube und Kick verbindest du im Tab Multistream.</p>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button><button type="button" id="ch-vorschau">Speichern und Vorschau</button></div>
    </form>
    <div class="knoepfe"><button type="button" id="ch-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const f = dlg.querySelector('#ch-form').elements;
  for (const k of ['position', 'hintergrund', 'farbe', 'verstecken', ...Object.keys(ZAHLEN)]) f[k].value = einst[k];
  for (const k of Object.keys(HAKEN)) f[k].checked = !!einst[k];
  const speichern = async () => {
    const neu = Object.assign({}, einst);
    for (const k of ['position', 'hintergrund', 'farbe', 'verstecken']) neu[k] = f[k].value.trim();
    for (const [k, [min, max]] of Object.entries(ZAHLEN)) neu[k] = Math.min(max, Math.max(min, Number(f[k].value) || min));
    for (const k of Object.keys(HAKEN)) neu[k] = f[k].checked;
    await jsonSchreiben(EINST, neu);
    toast('Chat gespeichert, OBS übernimmt es nach ein paar Sekunden');
  };
  dlg.querySelector('#ch-form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); });
  dlg.querySelector('#ch-vorschau').onclick = versuch(async () => { await speichern(); overlayVorschau(ORDNER + 'chat.html', 'Chat'); });
  dlg.querySelector('#ch-zu').onclick = () => dlg.close();
  dlg.showModal();
}

// Befehle und Reaktionen des installierten Maskottchens (maskottchen-overlay/reaktionen.js)
async function maskottchenListe() {
  if (!window.MASKOTTCHEN) await new Promise((ok, f) => {
    const s = document.createElement('script');
    s.src = overlayBasis() + 'maskottchen-overlay/reaktionen.js?v=' + Date.now();
    s.onload = ok;
    s.onerror = () => f(new Error('Liste der Reaktionen nicht gefunden, bitte bei Maskottchen im Menü ⋯ auf „Aktualisieren“ klicken'));
    document.head.appendChild(s);
  });
  return window.MASKOTTCHEN;
}
// Maskottchen: Platz, Größe, Reaktionen und Texte (maskottchen-overlay/einstellungen.json).
// Welche Reaktionen es gibt, steht in maskottchen-overlay/reaktionen.js.
async function maskottchenEinstellungen() {
  const ORDNER = 'maskottchen-overlay/', EINST = ORDNER + 'einstellungen.json';
  const { befehle, reaktionen } = await maskottchenListe();
  const EREIGNISSE = { follow: 'Neuer Follower', sub: 'Neues Abo', resub: 'Wieder-Abo', giftsub: 'Verschenktes Abo', giftbomb: 'Mehrere verschenkte Abos', cheer: 'Bits', spende: 'Spende', raid: 'Raid' };
  const zeilen = Object.entries(EREIGNISSE).map(([id, name]) => ({ id, name }));
  for (const id of new Set(Object.values(befehle))) zeilen.push({ id, name: Object.keys(befehle).filter(b => befehle[b] === id).join(', ') });
  let einst = { an: true, groesse: 100, halt: 50, bleiben: false, schlaf: 10, aus: [], texte: {} };
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  const aus = Array.isArray(einst.aus) ? einst.aus : [], texte = einst.texte || {};

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Maskottchen</h2>
    <p class="hinweis">Brummbyte fliegt bei jedem Ereignis von rechts herein, reagiert und fliegt nach links wieder hinaus.</p>
    <form id="mk-form" class="vip-form">
      <label class="check"><input name="an" type="checkbox"> Maskottchen ist aktiv</label>
      <label class="check"><input name="bleiben" type="checkbox"> bleibt immer im Bild, statt wegzufliegen</label>
      <label>Größe %<input name="groesse" type="number" min="30" max="220" step="5"></label>
      <label>Haltepunkt % (0 = links, 50 = Mitte, 100 = rechts)<input name="halt" type="number" min="0" max="100" step="1"></label>
      <label data-nur-bleiben>Schläft ein nach (Min. ohne Chat)<input name="schlaf" type="number" min="1" max="600"></label>
      <h3 class="vip-voll">Worauf reagiert er?</h3>
      <p class="hinweis vip-voll">Eigene Texte: einer pro Zeile, bei mehreren wählt er zufällig. Leer = der graue Text. Platzhalter: <code>{name}</code>, <code>{anzahl}</code>, <code>{empfaenger}</code>.</p>
      <div class="so-tabelle zl-rahmen vip-voll"><table class="tabelle zl-tabelle mk-tabelle"><thead><tr><th></th><th>Reaktion</th><th>Text in der Sprechblase</th><th></th></tr></thead><tbody>${zeilen.map(z => `<tr>
        <td><input type="checkbox" id="mk-an-${z.id}" data-an="${z.id}" ${aus.includes(z.id) ? '' : 'checked'}></td>
        <td><label for="mk-an-${z.id}"><b>${esc(z.name)}</b></label></td>
        <td><textarea data-text="${z.id}" rows="${Math.max(2, reaktionen[z.id].texte.length)}" placeholder="${esc(reaktionen[z.id].texte.join('\n'))}" aria-label="Texte für ${esc(z.name)}">${esc((texte[z.id] || []).join('\n'))}</textarea></td>
        <td><button type="button" class="klein" data-zeig="${z.id}" title="Zeigt diese Reaktion in OBS, mit den gespeicherten Texten">▶ Zeigen</button></td></tr>`).join('')}</tbody></table></div>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button><button type="button" id="mk-vorschau">Speichern und Vorschau</button></div>
    </form>
    <div class="knoepfe"><button type="button" id="mk-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const f = dlg.querySelector('#mk-form').elements;
  const ZAHLEN = { groesse: [30, 220, 100], halt: [0, 100, 50], schlaf: [1, 600, 10] };
  for (const k in ZAHLEN) f[k].value = einst[k];
  f.an.checked = einst.an !== false;
  f.bleiben.checked = einst.bleiben === true;
  const form = () => { dlg.querySelector('[data-nur-bleiben]').hidden = !f.bleiben.checked; };
  f.bleiben.onchange = form; form();
  const speichern = async () => {
    const neu = Object.assign({}, einst, { an: f.an.checked, bleiben: f.bleiben.checked, aus: [], texte: {} });
    for (const [k, [min, max, std]] of Object.entries(ZAHLEN)) neu[k] = f[k].value === '' ? std : Math.min(max, Math.max(min, Number(f[k].value)));
    dlg.querySelectorAll('[data-an]').forEach(c => { if (!c.checked) neu.aus.push(c.dataset.an); });
    dlg.querySelectorAll('[data-text]').forEach(t => {
      const liste = t.value.split('\n').map(z => z.trim()).filter(Boolean);
      if (liste.length) neu.texte[t.dataset.text] = liste;
    });
    await jsonSchreiben(EINST, neu);
    toast('Maskottchen gespeichert, OBS übernimmt es nach ein paar Sekunden');
  };
  dlg.querySelector('#mk-form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); });
  dlg.querySelector('#mk-vorschau').onclick = versuch(async () => { await speichern(); overlayVorschau(ORDNER + 'maskottchen.html', 'Maskottchen'); });
  dlg.querySelectorAll('[data-zeig]').forEach(b => b.onclick = versuch(async () => {
    await op('core.broadcastJson', { json: JSON.stringify({ areadox: 'maskottchen', aktion: b.dataset.zeig, name: (ich && ich.name) || 'Testzuschauer', anzahl: 5, empfaenger: 'Glitch_Queen' }) });
    toast('Test gesendet, schau in OBS');
  }));
  dlg.querySelector('#mk-zu').onclick = () => dlg.close();
  dlg.showModal();
}

// EVE-Charakter: welche Charaktere mit welchem Schiff gezeigt werden (eve-overlay/einstellungen.json).
// Gespeichert werden Name, Corporation und Allianz gleich mit, damit das Overlay sofort etwas zeigt.
async function eveEinstellungen() {
  const ORDNER = 'eve-overlay/', EINST = ORDNER + 'einstellungen.json';
  let einst = { charaktere: [], darstellung: 'untereinander', position: 'unten-links', groesse: 100, farbe: '#00e5ff', wechsel: 10, corp: true, allianz: true, sicherheit: true, schiff: true };
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  const liste = Array.isArray(einst.charaktere) ? einst.charaktere : [];
  const HAKEN = { corp: 'Corporation', allianz: 'Allianz', sicherheit: 'Sicherheitsstatus', schiff: 'Schiff' };

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>EVE-Charakter</h2>
    <p class="hinweis">Zeigt deinen Charakter mit Porträt, Corporation und Allianz. Mehrere gehen auch, z. B. alle, die gerade mitfliegen. Das Schiff wählst du selbst, es wechselt nicht automatisch mit dem Spiel.</p>
    <p class="hinweis">Verdiente ISK seit Streamstart zeigt das Overlay <i>Zähler</i>. Dafür meldest du dich im Tab <i>Dienste</i> bei <i>EVE Online</i> an.</p>
    <form id="ev-form" class="vip-form">
      <div class="so-tabelle vip-voll"><table class="tabelle"><thead><tr><th>Charakter</th><th>Schiff</th><th>Eigene Zeile (optional)</th><th></th></tr></thead><tbody id="ev-liste"></tbody></table></div>
      <div class="vip-voll"><button type="button" id="ev-neu">+ Charakter</button></div>
      <label>Darstellung<select name="darstellung"><option value="untereinander">Untereinander</option><option value="nebeneinander">Nebeneinander</option><option value="wechsel">Einer nach dem anderen</option></select></label>
      <label data-nur-wechsel>Wechsel alle (Sek.)<input name="wechsel" type="number" min="2" max="600"></label>
      <label>Position<select name="position">${[['oben', 'Oben'], ['mitte', 'Mitte'], ['unten', 'Unten']].map(([v, n]) => [['links', 'links'], ['mitte', 'mittig'], ['rechts', 'rechts']].map(([w, m]) => `<option value="${v}-${w}">${n} ${m}</option>`).join('')).join('')}</select></label>
      <label>Größe %<input name="groesse" type="number" min="40" max="300" step="5"></label>
      <label>Farbe<input name="farbe" type="color"></label>
      <h3 class="vip-voll">Was wird gezeigt?</h3>
      ${Object.entries(HAKEN).map(([k, n]) => `<label class="check"><input name="${k}" type="checkbox"> ${n}</label>`).join('')}
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button><button type="button" id="ev-vorschau">Speichern und Vorschau</button></div>
    </form>
    <div class="knoepfe"><button type="button" id="ev-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const q = sel => dlg.querySelector(sel), f = q('#ev-form').elements;
  for (const k of ['darstellung', 'wechsel', 'position', 'groesse', 'farbe']) f[k].value = einst[k];
  for (const k in HAKEN) f[k].checked = einst[k] !== false;
  const form = () => { q('[data-nur-wechsel]').hidden = f.darstellung.value !== 'wechsel'; };
  f.darstellung.onchange = form; form();

  const zeichnen = () => {
    q('#ev-liste').innerHTML = liste.map((c, i) => `<tr>
      <td><b>${esc(c.name)}</b><br><span class="hinweis">${esc([c.corp, c.allianz].filter(Boolean).map(x => x.name).join(' · '))}</span></td>
      <td><button type="button" class="klein" data-schiff="${i}">${c.schiff ? esc(c.schiff.name) : 'Schiff wählen'}</button>${c.schiff ? ` <button type="button" class="klein gefahr" data-schiff-weg="${i}" title="Schiff entfernen" aria-label="Schiff entfernen">✕</button>` : ''}</td>
      <td><input data-text="${i}" value="${esc(c.text || '')}" maxlength="60" placeholder="z. B. Pilot im Wurmloch" aria-label="Eigene Zeile (optional)"></td>
      <td class="so-aktionen"><button type="button" class="klein" data-hoch="${i}" ${i ? '' : 'disabled'} aria-label="nach oben" title="nach oben">↑</button> <button type="button" class="klein gefahr" data-weg="${i}">Entfernen</button></td></tr>`).join('')
      || '<tr><td colspan="4" class="hinweis">Noch kein Charakter eingetragen.</td></tr>';
    const je = (attr, fn) => q('#ev-liste').querySelectorAll(`[data-${attr}]`).forEach(b => b.onclick = versuch(() => fn(Number(b.getAttribute('data-' + attr)))));
    je('schiff', async i => {
      const r = await eveSuche('', { nur: 'types', ohneDatei: true });
      if (r) { liste[i].schiff = { id: r.id, name: r.name, bild: r.bild }; zeichnen(); }
    });
    je('schiff-weg', i => { delete liste[i].schiff; zeichnen(); });
    je('hoch', i => { liste.splice(i - 1, 0, liste.splice(i, 1)[0]); zeichnen(); });
    je('weg', i => { liste.splice(i, 1); zeichnen(); });
    q('#ev-liste').querySelectorAll('[data-text]').forEach(t => t.oninput = () => { liste[t.dataset.text].text = t.value; });
  };
  q('#ev-neu').onclick = versuch(async () => {
    const r = await eveSuche('', { nur: 'characters', ohneDatei: true });
    if (!r) return;
    if (liste.some(c => c.id === r.id)) throw new Error(`${r.name} steht schon in der Liste`);
    liste.push(await op('eve.charakter', { id: r.id }));
    zeichnen();
  });
  const speichern = async () => {
    const grenze = (n, min, max, std) => Math.min(max, Math.max(min, Number(n) || std));
    const neu = { charaktere: liste.map(c => Object.assign({}, c, { text: (c.text || '').trim() })), darstellung: f.darstellung.value, position: f.position.value,
      groesse: grenze(f.groesse.value, 40, 300, 100), farbe: f.farbe.value, wechsel: grenze(f.wechsel.value, 2, 600, 10) };
    for (const k in HAKEN) neu[k] = f[k].checked;
    await jsonSchreiben(EINST, neu);
    toast('EVE-Charakter gespeichert, OBS übernimmt es nach ein paar Sekunden');
  };
  q('#ev-form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); });
  q('#ev-vorschau').onclick = versuch(async () => { await speichern(); overlayVorschau(ORDNER + 'eve.html', 'EVE-Charakter'); });
  q('#ev-zu').onclick = () => dlg.close();
  zeichnen();
  dlg.showModal();
}

// Steam: was wann gezeigt wird (steam-overlay/einstellungen.json).
async function steamEinstellungen() {
  const ORDNER = 'steam-overlay/', EINST = ORDNER + 'einstellungen.json';
  let einst = { spiel: 'immer', spielzeit: true, erfolge: true, position: 'unten-links', dauer: 20, meldung: true, meldungPosition: 'oben-mitte', meldungDauer: 8, lautstaerke: 40, groesse: 100, farbe: '#66c0f4', sprache: 'de' };
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  const LAGEN = [['oben', 'Oben'], ['mitte', 'Mitte'], ['unten', 'Unten']].map(([v, n]) => [['links', 'links'], ['mitte', 'mittig'], ['rechts', 'rechts']].map(([w, m]) => `<option value="${v}-${w}">${n} ${m}</option>`).join('')).join('');

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Steam</h2>
    ${((status.modules || {}).steam || {}).verbunden ? '' : '<p class="dn-warn">Steam ist noch nicht verbunden. Das machst du im Tab <i>Dienste</i>.</p>'}
    <form id="st-form" class="vip-form">
      <h3 class="vip-voll">Aktuelles Spiel</h3>
      <label>Anzeigen<select name="spiel"><option value="immer">Die ganze Zeit</option><option value="wechsel">Nur kurz nach dem Start</option><option value="aus">Gar nicht</option></select></label>
      <label data-nur-wechsel>Dauer (Sek.)<input name="dauer" type="number" min="3" max="600"></label>
      <label data-nur-spiel>Position<select name="position">${LAGEN}</select></label>
      <label class="check" data-nur-spiel><input name="spielzeit" type="checkbox"> Spielzeit</label>
      <label class="check" data-nur-spiel><input name="erfolge" type="checkbox"> Zahl der Erfolge</label>
      <h3 class="vip-voll">Neuer Erfolg</h3>
      <label class="check vip-voll"><input name="meldung" type="checkbox"> Neue Erfolge einblenden</label>
      <label data-nur-meldung>Position<select name="meldungPosition">${LAGEN}</select></label>
      <label data-nur-meldung>Dauer (Sek.)<input name="meldungDauer" type="number" min="3" max="60"></label>
      <label data-nur-meldung>Lautstärke %<input name="lautstaerke" type="number" min="0" max="100" step="5"></label>
      <h3 class="vip-voll">Aussehen</h3>
      <label>Größe %<input name="groesse" type="number" min="40" max="300" step="5"></label>
      <label>Farbe<input name="farbe" type="color"></label>
      <label>Sprache im Overlay<select name="sprache"><option value="de">Deutsch</option><option value="en">English</option></select></label>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button><button type="button" id="st-vorschau">Speichern und Vorschau</button></div>
    </form>
    <div class="knoepfe"><a class="knopf" id="st-spiele" href="#obs/spiele">Spiele und Quellen in OBS</a><button type="button" id="st-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const q = sel => dlg.querySelector(sel), f = q('#st-form').elements;
  const HAKEN = ['spielzeit', 'erfolge', 'meldung'], WERTE = ['spiel', 'position', 'dauer', 'meldungPosition', 'meldungDauer', 'lautstaerke', 'groesse', 'farbe', 'sprache'];
  for (const k of WERTE) f[k].value = einst[k];
  for (const k of HAKEN) f[k].checked = einst[k] !== false;
  const form = () => {
    const zeige = (sel, an) => dlg.querySelectorAll(sel).forEach(x => x.hidden = !an);
    zeige('[data-nur-wechsel]', f.spiel.value === 'wechsel');
    zeige('[data-nur-spiel]', f.spiel.value !== 'aus');
    zeige('[data-nur-meldung]', f.meldung.checked);
  };
  f.spiel.onchange = f.meldung.onchange = form; form();
  const speichern = async () => {
    const neu = {};
    for (const k of HAKEN) neu[k] = f[k].checked;
    for (const k of WERTE) neu[k] = f[k].type === 'number' ? Math.min(Number(f[k].max), Math.max(Number(f[k].min), Number(f[k].value) || 0)) : f[k].value;
    await jsonSchreiben(EINST, Object.assign({}, einst, neu));
    toast('Steam gespeichert, OBS übernimmt es nach ein paar Sekunden');
  };
  q('#st-form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); });
  q('#st-vorschau').onclick = versuch(async () => { await speichern(); overlayVorschau(ORDNER + 'steam.html', 'Steam'); });
  q('#st-spiele').onclick = () => dlg.close();
  q('#st-zu').onclick = () => dlg.close();
  dlg.showModal();
}

// Roulette: Räder mit Feldern, Zeiten, Auslösern (roulette-overlay/einstellungen.json).
// Dazu gehören der Befehl „Roulette“ (ein Auslöser pro Rad) und je Rad ein Timer „Roulette: <Name>“.
async function rouletteEinstellungen() {
  const EINST = 'roulette-overlay/einstellungen.json', NAME = 'Roulette';
  const ACTION_ID = '11111111-0000-4000-8000-000000000009', BEFEHL_ID = '33333333-0000-4000-8000-000000000002';
  const FARBEN = ['#b026ff', '#00b8d4', '#ff2d78', '#1fa35c', '#ff9f1c', '#2f6bff', '#d62828', '#3a3350'];
  const STD = { titel: '', felder: [], vorlauf: 5, drehdauer: 8, anzeigedauer: 8, chat: '', rewardId: '', rewardTitle: '', lautstaerke: 0.5, farbe: '#ffd34d', befehl: '', timerId: '' };
  const r0 = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' });
  if (!r0.ok) throw new Error('Einstellungen nicht gefunden, bitte bei Roulette im Menü ⋯ auf „Aktualisieren“ klicken');
  const daten = await r0.json();
  const [acts, timers, befehle] = await Promise.all([api('GET', 'actions'), api('GET', 'timers'), api('GET', 'commands')]);
  // ältere Einstellungen kennen nur ein Rad, dessen Werte direkt in der Datei stehen
  const raeder = (Array.isArray(daten.raeder) && daten.raeder.length ? daten.raeder : [Object.assign({ id: 'rad1', name: NAME, befehl: '!roulette' }, daten)])
    .map(r => Object.assign({}, STD, r, { felder: (r.felder || []).map((f, i) => Object.assign({ text: '', farbe: FARBEN[i % FARBEN.length], bild: '', gewicht: 1, anzahl: 1, action: '' }, f)) }));
  for (const r of raeder) {
    const t = timers.find(x => x.id === r.timerId) || (r === raeder[0] && timers.find(x => x.name === NAME));
    r.timerId = t ? t.id : '';
    r.auto = t && t.enabled ? Math.round(t.interval / 60) : 0;
    for (const f of r.felder) if (f.action === NAME) f.action = 'rad:' + r.id;
  }
  const alteBefehle = raeder.map(r => r.befehl.toLowerCase()), alteTimer = raeder.map(r => r.timerId).filter(Boolean);
  let rad = raeder[0];
  const ORDNER = 'roulette-overlay/', felderAlle = () => raeder.flatMap(r => r.felder);
  const alteBilder = new Set(felderAlle().map(x => x.bild).filter(Boolean));
  // neu gewählte Bilder (x.datei) werden erst beim Speichern hochgeladen
  const bildUrls = new Map();
  const bildUrl = x => {
    if (!x.datei) return x.bild ? overlayBasis() + ORDNER + pfadUrl(x.bild) : '';
    if (!bildUrls.has(x.datei)) bildUrls.set(x.datei, URL.createObjectURL(x.datei));
    return bildUrls.get(x.datei);
  };

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst rl-einst';
  dlg.innerHTML = `<h2>Roulette</h2>
    <div class="rl-raeder" id="rl-raeder"></div>
    <form id="rl-form">
      <div class="vip-form rl-kopf">
        <label>Name des Rads<input name="name" maxlength="40" autocomplete="off"></label>
        <label>Chatbefehl (leer = keiner)<input name="befehl" placeholder="z. B. !strafe" autocomplete="off"></label>
      </div>
      <h3>Felder</h3>
      <p class="hinweis"><b>Größe</b> macht ein Feld breiter, <b>Anzahl</b> setzt es mehrfach auf das Rad, verteilt zwischen die anderen. Beides erhöht die Chance.</p>
      <div class="so-tabelle"><table class="tabelle rl-felder"><thead><tr><th>Text</th><th>Bild</th><th>Farbe</th><th>Größe</th><th>Anzahl</th><th>Chance</th><th>Danach</th><th></th></tr></thead><tbody id="rl-felder"></tbody></table></div>
      <button type="button" id="rl-neu" style="margin-top:8px">+ Feld</button>
      <input type="file" id="rl-datei" accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml" hidden>
      <div class="vip-form">
        <label>Überschrift (leer = keine)<input name="titel"></label>
        <label>Chatnachricht (leer = keine, {feld} {name} {rad})<input name="chat"></label>
        <label>Countdown vor dem Drehen (Sek.)<input name="vorlauf" type="number" min="0" max="15"></label>
        <label>Drehdauer (Sek.)<input name="drehdauer" type="number" min="2" max="20"></label>
        <label>Ergebnis zeigen (Sek.)<input name="anzeigedauer" type="number" min="2" max="15"></label>
        <label>Lautstärke %<input name="lautstaerke" type="number" min="0" max="100" step="5"></label>
        <label>Farbe von Rahmen und Zeiger<input name="farbe" type="color"></label>
        <label>Automatisch alle … Minuten (0 = aus)<input name="auto" type="number" min="0" max="1440"></label>
        <label class="vip-voll">Kanalpunkte-Belohnung, die dieses Rad dreht<select name="reward"></select></label>
        <p class="hinweis vip-voll">Automatisch dreht das Rad auch, wenn du nicht live bist. Wer die Chatbefehle nutzen darf und die Abklingzeit stellst du für alle Räder zusammen im Tab Befehle bei „Roulette“ ein.</p>
        <div class="so-form-knoepfe vip-voll"><button class="primaer">Alles speichern</button> <button type="button" id="rl-los">Speichern und dieses Rad drehen</button> <button type="button" id="rl-kopie">Rad kopieren</button> <button type="button" id="rl-weg" class="gefahr">Rad löschen</button></div>
      </div>
    </form>
    <div class="knoepfe" style="margin-top:12px"><button type="button" id="rl-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => { bildUrls.forEach(u => URL.revokeObjectURL(u)); dlg.remove(); });
  const q = sel => dlg.querySelector(sel);
  const f = q('#rl-form').elements;
  let rewards = [], rewardInfo = '', bildFeld = null;
  q('#rl-datei').onchange = versuch(async e => {
    const d = e.target.files[0];
    if (!d || !bildFeld) return;
    if (!/\.(png|jpe?g|webp|gif|svg)$/i.test(d.name)) throw new Error('Bitte ein Bild wählen (PNG, JPG, WebP, GIF oder SVG)');
    if (d.size > 10 * 1024 * 1024) throw new Error('Das Bild ist zu groß (höchstens 10 MB)');
    bildFeld.datei = d;
    zeichneFelder();
  });

  // Formular → aktuelles Rad (vor jedem Wechsel und beim Speichern)
  const uebernehmen = () => {
    const zahl = (k, std, min, max) => Math.min(max, Math.max(min, f[k].value === '' ? std : Number(f[k].value)));
    const befehl = f.befehl.value.trim().toLowerCase().split(/\s+/)[0];
    Object.assign(rad, {
      name: f.name.value.trim(), befehl: befehl && !/^\W/.test(befehl) ? '!' + befehl : befehl,
      titel: f.titel.value.trim(), chat: f.chat.value.trim(), farbe: f.farbe.value,
      vorlauf: zahl('vorlauf', 5, 0, 15), drehdauer: zahl('drehdauer', 8, 2, 20), anzeigedauer: zahl('anzeigedauer', 8, 2, 15),
      lautstaerke: zahl('lautstaerke', 50, 0, 100) / 100, auto: zahl('auto', 0, 0, 1440),
      rewardId: f.reward.value, rewardTitle: f.reward.value ? f.reward.selectedOptions[0].dataset.titel : '',
    });
  };
  const chancen = () => {
    const summe = rad.felder.filter(x => x.text.trim()).reduce((s, x) => s + x.gewicht * x.anzahl, 0);
    q('#rl-felder').querySelectorAll('[data-chance]').forEach((td, i) => {
      td.textContent = rad.felder[i].text.trim() ? (rad.felder[i].gewicht * rad.felder[i].anzahl / summe * 100).toFixed(1).replace('.', ',') + ' %' : '–';
    });
  };
  const zeichneReiter = () => {
    q('#rl-raeder').innerHTML = raeder.map((r, i) => `<button type="button" data-rad="${i}" class="${r === rad ? 'aktiv' : ''}" aria-pressed="${r === rad}">${esc(r.name || 'Ohne Namen')}</button>`).join('') + '<button type="button" id="rl-rad-neu">+ Rad</button>';
    q('#rl-raeder').querySelectorAll('[data-rad]').forEach(b => b.onclick = () => { uebernehmen(); rad = raeder[b.dataset.rad]; zeichnen(); });
    q('#rl-rad-neu').onclick = () => {
      uebernehmen();
      dazu({ name: freierName('Rad ' + (raeder.length + 1)), titel: '', felder: [0, 1, 2, 3].map(i => ({ text: 'Feld ' + (i + 1), farbe: FARBEN[i], bild: '', gewicht: 1, anzahl: 1, action: '' })) });
    };
    q('#rl-weg').disabled = raeder.length < 2;
  };
  const freierName = n => { let x = n, i = 2; while (raeder.some(r => r.name.toLowerCase() === x.toLowerCase())) x = `${n} (${i++})`; return x; };
  // neues Rad: Zeiten, Farbe und Ton wie beim aktuellen, aber eigene Auslöser
  const dazu = werte => {
    rad = Object.assign({}, rad, { id: 'rad' + Date.now().toString(36), befehl: '', rewardId: '', rewardTitle: '', timerId: '', auto: 0 }, werte);
    raeder.push(rad);
    zeichnen();
    f.name.focus(); f.name.select();
  };
  const zeichneFelder = () => {
    const namen = acts.filter(a => a.id !== ACTION_ID).map(a => a.name).sort((a, b) => a.localeCompare(b));
    const wahl = (wert, text, x) => `<option value="${esc(wert)}" ${wert === x.action ? 'selected' : ''}>${esc(text)}</option>`;
    q('#rl-felder').innerHTML = rad.felder.map((x, i) => `<tr data-i="${i}">
      <td><input data-k="text" value="${esc(x.text)}" placeholder="z. B. 10 Liegestütze" maxlength="60" aria-label="Text"></td>
      <td><div class="rl-bild"><button type="button" data-bild="${i}" title="${bildUrl(x) ? 'Bild ändern' : 'Bild wählen'}" aria-label="${bildUrl(x) ? 'Bild ändern' : 'Bild wählen'}">${bildUrl(x) ? `<img src="${esc(bildUrl(x))}" alt="">` : '+'}</button>${bildUrl(x) ? `<button type="button" class="gefahr klein" data-bild-weg="${i}" title="Bild entfernen" aria-label="Bild entfernen">✕</button>` : ''}<button type="button" class="klein" data-bild-eve="${i}" title="EVE-Bilder suchen" aria-label="EVE-Bilder suchen">🚀</button></div></td>
      <td><input data-k="farbe" type="color" value="${esc(x.farbe || FARBEN[i % FARBEN.length])}" aria-label="Farbe"></td>
      <td><input data-k="gewicht" type="number" min="0.1" max="100" step="any" value="${esc(x.gewicht)}" aria-label="Größe"></td>
      <td><input data-k="anzahl" type="number" min="1" max="20" step="1" value="${esc(x.anzahl)}" aria-label="Anzahl"></td>
      <td data-chance></td>
      <td><select data-k="action" aria-label="Danach"><option value="">– nichts –</option>
        <optgroup label="Rad drehen">${raeder.map(r => wahl('rad:' + r.id, r === rad ? 'Nochmal drehen' : 'Rad: ' + r.name, x)).join('')}</optgroup>
        <optgroup label="Action starten">${(x.action && !x.action.startsWith('rad:') && !namen.includes(x.action) ? [x.action, ...namen] : namen).map(n => wahl(n, n, x)).join('')}</optgroup></select></td>
      <td><button type="button" class="gefahr klein" data-weg="${i}">Löschen</button></td></tr>`).join('');
    q('#rl-felder').querySelectorAll('[data-k]').forEach(el => el.oninput = () => {
      const x = rad.felder[el.closest('tr').dataset.i];
      x[el.dataset.k] = el.dataset.k === 'gewicht' ? Math.min(100, Math.max(0.1, Number(el.value) || 1))
        : el.dataset.k === 'anzahl' ? Math.min(20, Math.max(1, Math.round(Number(el.value) || 1))) : el.value;
      chancen();
    });
    q('#rl-felder').querySelectorAll('[data-bild]').forEach(b => b.onclick = () => { bildFeld = rad.felder[b.dataset.bild]; q('#rl-datei').value = ''; q('#rl-datei').click(); });
    q('#rl-felder').querySelectorAll('[data-bild-eve]').forEach(b => b.onclick = versuch(async () => {
      const x = rad.felder[b.dataset.bildEve];
      const r = await eveSuche(x.text.trim());
      if (!r) return;
      x.datei = r.datei;
      if (!x.text.trim()) x.text = r.name.slice(0, 60);
      zeichneFelder();
    }));
    q('#rl-felder').querySelectorAll('[data-bild-weg]').forEach(b => b.onclick = () => { const x = rad.felder[b.dataset.bildWeg]; x.bild = ''; delete x.datei; zeichneFelder(); });
    q('#rl-felder').querySelectorAll('[data-weg]').forEach(b => b.onclick = () => { rad.felder.splice(Number(b.dataset.weg), 1); zeichneFelder(); });
    chancen();
  };
  const zeichneBelohnungen = () => {
    const alt = rad.rewardId && !rewards.some(x => x.id === rad.rewardId) ? [{ id: rad.rewardId, title: rad.rewardTitle || rad.rewardId }] : [];
    f.reward.innerHTML = `<option value="">– keine –${esc(rewardInfo)}</option>` + [...alt, ...rewards].map(x => `<option value="${esc(x.id)}" data-titel="${esc(x.title)}" ${x.id === rad.rewardId ? 'selected' : ''}>${esc(x.title)}${x.cost ? ` (${x.cost})` : ''}</option>`).join('');
  };
  const zeichnen = () => {
    for (const k of ['name', 'befehl', 'titel', 'chat', 'vorlauf', 'drehdauer', 'anzeigedauer', 'farbe', 'auto']) f[k].value = rad[k] ?? '';
    f.lautstaerke.value = Math.round((rad.lautstaerke ?? 0.5) * 100);
    zeichneReiter(); zeichneFelder(); zeichneBelohnungen();
  };
  zeichnen();
  f.name.oninput = () => { rad.name = f.name.value; const b = q('#rl-raeder .aktiv'); if (b) b.textContent = rad.name || 'Ohne Namen'; };
  q('#rl-neu').onclick = () => {
    rad.felder.push({ text: '', farbe: FARBEN[rad.felder.length % FARBEN.length], bild: '', gewicht: 1, anzahl: 1, action: '' });
    zeichneFelder();
    q('#rl-felder tr:last-child input').focus();
  };
  q('#rl-kopie').onclick = () => {
    uebernehmen();
    const alt = 'rad:' + rad.id, id = 'rad' + Date.now().toString(36);
    dazu({ id, name: freierName(rad.name + ' Kopie'), felder: rad.felder.map(x => Object.assign({}, x, x.action === alt ? { action: 'rad:' + id } : {})) });
  };
  q('#rl-weg').onclick = () => {
    if (raeder.length < 2 || !confirm(`Rad „${rad.name}“ löschen? Endgültig weg ist es erst mit „Alles speichern“.`)) return;
    const i = raeder.indexOf(rad), ziel = 'rad:' + rad.id;
    raeder.splice(i, 1);
    for (const r of raeder) for (const x of r.felder) if (x.action === ziel) x.action = '';
    rad = raeder[Math.max(0, i - 1)];
    zeichnen();
  };
  op('twitch.rewards').then(r => { rewards = Array.isArray(r) ? r : []; })
    .catch(() => { rewardInfo = ' (Belohnungen von Twitch nicht abrufbar)'; })
    .then(() => { const jetzt = f.reward.value; rad.rewardId = jetzt; zeichneBelohnungen(); });

  const speichern = async () => {
    uebernehmen();
    // erst alles prüfen, dann schreiben
    const fehler = (r, text) => { rad = r; zeichnen(); throw new Error(text); };
    const doppelt = (r, k) => r[k] && raeder.some(x => x !== r && x[k].toLowerCase() === r[k].toLowerCase());
    const eigener = befehle.find(b => b.id === BEFEHL_ID) || befehle.find(b => b.name === NAME);
    for (const r of [rad, ...raeder.filter(x => x !== rad)]) {   // offenes Rad zuerst, damit man bei ihm bleibt
      if (!r.name) fehler(r, 'Jedes Rad braucht einen Namen');
      if (doppelt(r, 'name')) fehler(r, `Den Namen „${r.name}“ gibt es zweimal`);
      if (r.felder.filter(x => x.text.trim()).length < 2) fehler(r, `Das Rad „${r.name}“ braucht mindestens zwei Felder`);
      if (r.felder.filter(x => x.text.trim()).reduce((s, x) => s + x.anzahl, 0) > 100) fehler(r, `Auf dem Rad „${r.name}“ sind zu viele Felder (höchstens 100, Anzahl mitgezählt)`);
      if (r.felder.some(x => !x.text.trim() && (x.datei || x.bild))) fehler(r, `Auf dem Rad „${r.name}“ hat ein Feld mit Bild noch keinen Text`);
      if (doppelt(r, 'befehl')) fehler(r, `Den Befehl ${r.befehl} haben zwei Räder`);
      const fremd = r.befehl && befehle.find(b => b !== eigener && b.commands.some(c => c.trim().toLowerCase() === r.befehl));
      if (fremd) fehler(r, `${r.befehl} gehört schon zum Befehl „${fremd.name}“`);
      if (doppelt(r, 'rewardId')) fehler(r, `Die Belohnung „${r.rewardTitle}“ ist bei zwei Rädern eingetragen`);
    }

    // neue Bilder hochladen; dieselbe Datei (kopiertes Rad) nur einmal
    const hochgeladen = new Map();
    for (const x of felderAlle()) {
      if (!x.datei) continue;
      if (!hochgeladen.has(x.datei)) {
        const pfad = 'bilder/' + uuid() + '.' + x.datei.name.split('.').pop().toLowerCase();
        await dateiSchreiben(ORDNER + pfad, x.datei);
        hochgeladen.set(x.datei, pfad);
      }
      x.bild = hochgeladen.get(x.datei);
      delete x.datei;
    }

    // Action: Timer-Bedingung älterer Versionen auf alle Roulette-Timer erweitern
    const action = acts.find(a => a.id === ACTION_ID);
    if (action) {
      let neu = false;
      for (const t of action.triggers || []) if (t.type === 'Timer.Elapsed' && t.filter && t.filter.timerName === NAME) { t.filter.timerName = 're:^Roulette'; neu = true; }
      if (neu) await api('PUT', 'actions/' + action.id, action);
    }
    // Automatik: je Rad ein Timer (steht auch im Tab Timer)
    for (const r of raeder) {
      const alt = timers.find(t => t.id === r.timerId);
      if (!alt && !r.auto) continue;
      const t = Object.assign({ id: uuid() }, alt, { name: NAME + ': ' + r.name, enabled: r.auto > 0 });
      if (r.auto) { t.interval = Math.round(r.auto * 60); delete t.cron; }
      await api('PUT', 'timers/' + t.id, t);
      if (alt) Object.assign(alt, t); else timers.push(t);
      r.timerId = t.id;
    }
    for (const id of alteTimer) if (!raeder.some(r => r.timerId === id)) await api('DELETE', 'timers/' + id).catch(() => {});
    alteTimer.splice(0, Infinity, ...raeder.map(r => r.timerId).filter(Boolean));

    await jsonSchreiben(EINST, { raeder: raeder.map(({ auto, ...r }) => Object.assign(r, { felder: r.felder.filter(x => x.text.trim()).map(x => Object.assign({}, x, { text: x.text.trim() })) })) });

    // ersetzte und entfernte Bilder löschen, sobald kein Feld sie mehr nutzt
    const genutzt = new Set(felderAlle().map(x => x.bild).filter(Boolean));
    for (const b of alteBilder) if (!genutzt.has(b)) await api('DELETE', 'files?path=' + encodeURIComponent(ORDNER + b)).catch(() => {});
    alteBilder.clear(); genutzt.forEach(b => alteBilder.add(b));

    // Chatbefehle: ein Eintrag „Roulette“ mit einem Auslöser pro Rad; von Hand ergänzte Auslöser bleiben
    const eigene = raeder.map(r => r.befehl).filter(Boolean);
    const extra = eigener && (eigener.enabled || alteBefehle.some(Boolean)) ? eigener.commands.filter(c => !alteBefehle.includes(c.trim().toLowerCase()) && !eigene.includes(c.trim().toLowerCase())) : [];
    const alle = [...eigene, ...extra];
    if (alle.length || eigener) {
      const b = Object.assign({ id: BEFEHL_ID, name: NAME, enabled: true, mode: 'startsWith', permission: 'moderator', globalCooldown: 30, userCooldown: 0 }, eigener);
      // ganz ohne Auslöser geht nicht, dann den Eintrag ausschalten
      if (alle.length) { if (eigener && !alteBefehle.some(Boolean)) b.enabled = true; b.commands = alle; } else b.enabled = false;
      await api('PUT', 'commands/' + b.id, b);
      if (eigener) Object.assign(eigener, b); else befehle.push(b);
    }
    alteBefehle.splice(0, Infinity, ...raeder.map(r => r.befehl));
    zeichnen();
  };
  q('#rl-form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); toast('Roulette gespeichert'); });
  q('#rl-los').onclick = versuch(async () => {
    await speichern();
    await api('POST', 'actions/' + ACTION_ID + '/run', { args: { rad: rad.id } });
    toast(`„${rad.name}“ startet, schau in OBS`);
  });
  q('#rl-zu').onclick = () => dlg.close();
  dlg.showModal();
}

// Test pro Overlay: schickt nur dem Overlay eine Beispiel-Nachricht, ohne Actions auszulösen
// (also keine Chat-Nachricht, keine Punkte, kein Subathon-Timer).
const OV_TEST = {
  'alert-overlay': async () => ({ areadox: 'alert', type: 'follow', user: (ich && ich.name) || 'Testzuschauer', test: true }),
  'shoutout-overlay': async () => ({ typ: 'areadox-so', login: 'beispielkanal', name: 'Beispielkanal', avatar: '', spiel: 'Just Chatting', notiz: 'Test vom Simulat-Streamer', test: true }),
  'werbe-overlay': async () => ({ areadox: 'werbung', test: true }),
  'vip-overlay': async () => ({ areadox: 'vip', login: 'glitch_queen', name: 'Glitch_Queen', avatar: '', nachricht: 'Test vom Simulat-Streamer', test: true }),
  'abspann-overlay': async () => ({ areadox: 'abspann', aktion: 'start', test: true }),
  'roulette-overlay': async () => ({ areadox: 'roulette', test: true }),
  'spielautomat-overlay': async () => ({ areadox: 'spielautomat', test: true }),
  'maskottchen-overlay': async () => ({ areadox: 'maskottchen', aktion: 'follow', name: (ich && ich.name) || 'Testzuschauer' }),
  'steam-overlay': async () => ({ areadox: 'steam', test: true }),
  'musik-overlay': async () => ({ areadox: 'musik', test: true }),
  'soundboard-overlay': async () => {
    const e = (await sbdLaden()).eintraege.find(x => x.sound || x.bild || x.text);
    if (!e) throw new Error('Im Soundboard ist noch kein Eintrag');
    return JSON.parse(sbdNachricht(e));
  },
  'sound-overlay': async () => {
    const d = (await api('GET', 'files')).find(x => /^sound-overlay\/sounds\/.+\.(mp3|wav|ogg|m4a)$/i.test(x.path));
    if (!d) throw new Error('In sound-overlay/sounds liegt noch kein Sound');
    await op('sound.play', { file: d.path });
    return null;
  },
};
async function overlayTesten(name) {
  const msg = await OV_TEST[name]();
  if (msg) await op('core.broadcastJson', { json: JSON.stringify(msg) });
  toast('Test gesendet, schau in OBS');
}

// Wo die Overlays der Gesamtvorschau etwas zeigen: Fenster → [links, oben, rechts, unten]
const ovInhalt = new WeakMap();
addEventListener('message', e => {
  const d = e.data;
  if (d && d.typ === 'simulat-inhalt' && e.source) ovInhalt.set(e.source, Array.isArray(d.box) && d.box.length === 4 && d.box.every(Number.isFinite) ? d.box : null);
});
setInterval(() => {
  const b = $('#ov-buehne');
  if (b && b.offsetParent) b.querySelectorAll('iframe').forEach(f => f.contentWindow.postMessage('simulat-inhalt?', '*'));
}, 700);

// Vorschau eines einzelnen Overlays: Testmodus (sonst ist die Seite leer, bis etwas passiert)
// auf dunklem Grund und auf Fenstergröße verkleinert
function overlayVorschau(pfad, name) {
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog ov-vorschau';
  dlg.innerHTML = `<h2>Vorschau: ${esc(name)}</h2>
    <div class="ov-buehne"><iframe title="${esc(name)}" allow="autoplay"></iframe></div>
    <p class="hinweis">Beispiel mit Testdaten, nur hier im Browser. In OBS erscheint davon nichts.</p>
    <div class="knoepfe"><button class="primaer" data-neu>↻ Neu starten</button><button data-zu>Schließen</button></div>`;
  document.body.appendChild(dlg);
  const buehne = dlg.querySelector('.ov-buehne'), f = dlg.querySelector('iframe');
  const anpassen = new ResizeObserver(() => { f.style.transform = `scale(${buehne.clientWidth / 1920})`; });
  const starten = () => { f.src = overlayUrl(pfad) + '&test=1&neu=' + Date.now(); };
  // iframe mit entfernen, damit kein Ton weiterläuft
  dlg.addEventListener('close', () => { anpassen.disconnect(); dlg.remove(); });
  dlg.querySelector('[data-neu]').onclick = starten;
  dlg.querySelector('[data-zu]').onclick = () => dlg.close();
  dlg.showModal();
  anpassen.observe(buehne);
  starten();
}

// Rückfrage vor dem Entfernen eines mitgelieferten Overlays. Ergebnis: null, 'behalten' oder 'alles'
function overlayEntfernenFrage(name, actions, medien) {
  return new Promise(fertig => {
    const dlg = document.createElement('dialog');
    dlg.className = 'dialog ov-entfernen';
    const liste = actions.map(esc).join(', ');
    dlg.innerHTML = `<h2>${esc(name)} entfernen?</h2>
      <p>Das Overlay verschwindet aus OBS und aus „Alle Overlays zusammen“. Es kommt auch nach einem Update nicht von selbst wieder.</p>
      <label><input type="radio" name="wie" value="behalten" checked><span><b>Einstellungen behalten</b><small>Einstellungen und eigene Dateien bleiben gespeichert. Installierst du es später wieder, ist alles wie vorher.</small>
        ${liste ? `<small>Diese Actions werden ausgeschaltet: ${liste}</small>` : ''}</span></label>
      <label><input type="radio" name="wie" value="alles"><span><b>Alles löschen</b><small>Einstellungen und eigene Dateien werden endgültig gelöscht.</small>
        ${medien ? `<small>Sounds, Bilder und Videos in diesem Overlay: ${medien}</small>` : ''}
        ${liste ? `<small>Diese Actions werden gelöscht, auch deine Änderungen daran: ${liste}</small>` : ''}</span></label>
      <div class="knoepfe"><button class="gefahr" data-weg>Entfernen</button><button data-zu>Abbrechen</button></div>`;
    document.body.appendChild(dlg);
    let wahl = null;
    dlg.addEventListener('close', () => { dlg.remove(); fertig(wahl); });
    dlg.querySelector('[data-weg]').onclick = () => { wahl = dlg.querySelector('[name=wie]:checked').value; dlg.close(); };
    dlg.querySelector('[data-zu]').onclick = () => dlg.close();
    dlg.showModal();
  });
}

// Mitgelieferte Overlays in der Reihenfolge der Karten
const OV_INFO = {
  'alert-overlay': { symbol: '🔔', name: 'Alerts', kurz: 'Follows, Subs, Bits, Raids und Spenden' },
  'chat-overlay': { symbol: '💬', name: 'Chat', kurz: 'Chat von Twitch, YouTube und Kick in einem Fenster' },
  'shoutout-overlay': { symbol: '📣', name: 'Shoutout', kurz: 'Karte mit Profilbild und Spiel bei einem Shoutout' },
  'vip-overlay': { symbol: '👑', name: 'VIP-Begrüßung', kurz: 'Goldene Karte bei der ersten Nachricht eines VIPs' },
  'maskottchen-overlay': { symbol: '🐻', name: 'Maskottchen', kurz: 'Brummbyte fliegt durchs Bild und reagiert auf Ereignisse' },
  'eve-overlay': { symbol: '🚀', name: 'EVE-Charakter', kurz: 'Porträt, Corporation, Allianz und Schiff aus EVE Online' },
  'steam-overlay': { symbol: '🏆', name: 'Steam', kurz: 'Aktuelles Spiel, Spielzeit und neue Erfolge' },
  'musik-overlay': { symbol: '🎵', name: 'Musik', kurz: 'Laufendes Lied mit Cover aus Jellyfin Stream Music' },
  'soundboard-overlay': { symbol: '🎛️', name: 'Soundboard', kurz: 'Sounds mit Bild, GIF oder Video auf Knopfdruck' },
  'sound-overlay': { symbol: '🔊', name: 'Sounds', kurz: 'Spielt Sounds aus deinen Actions ab, ohne Bild' },
  'roulette-overlay': { symbol: '🎡', name: 'Roulette', kurz: 'Glücksrad mit eigenen Feldern' },
  'spielautomat-overlay': { symbol: '🎰', name: 'Spielautomat', kurz: 'Zuschauer setzen ihre Punkte, die Walzen drehen' },
  'zaehler-overlay': { symbol: '📊', name: 'Zähler', kurz: 'Zuschauer, Follower, Subs und mehr als Zahlen' },
  'subathon-overlay': { symbol: '⏱️', name: 'Subathon', kurz: 'Timer mit Feuerwerk, Legende und Steuer-Dock' },
  'werbe-overlay': { symbol: '📢', name: 'Werbung', kurz: 'Blendet deine Kanäle und Projekte ein' },
  'abspann-overlay': { symbol: '🎬', name: 'Abspann', kurz: 'Rolltext am Ende mit allen, die dabei waren' },
};

// Aufklappmenüs der Karten: Klick daneben, auf einen Eintrag oder Esc schließt sie
document.addEventListener('click', ev => document.querySelectorAll('.ov-menue[open]').forEach(d => {
  if (!d.contains(ev.target) || ev.target.closest('.ov-menue > div button')) d.open = false;
}));
document.addEventListener('keydown', ev => {
  const d = ev.key === 'Escape' && document.querySelector('.ov-menue[open]');
  if (d) { d.open = false; d.querySelector('summary').focus(); }
});

async function ladeOverlays() {
  if (!ich) await ladeIch();
  if (!status.modules || !status.modules.websocket) await ladeStatus();
  const [pakete, dateien] = await Promise.all([api('GET', 'overlays'), api('GET', 'files')]);
  const NAMEN = Object.fromEntries(Object.entries(OV_INFO).map(([k, v]) => [k, v.name]));
  const istEinst = pfad => /einstellungen|-dock\.html$/i.test(pfad);
  const seitenName = pfad => pfad.split('/').pop().replace(/\.html?$/i, '');
  const reihe = Object.keys(OV_INFO);
  const rang = p => { const i = reihe.indexOf(p.name); return i < 0 ? reihe.length : i; };
  const sortiert = [...pakete].sort((a, b) => rang(a) - rang(b));
  const da = sortiert.filter(p => p.installed), fehlt = sortiert.filter(p => !p.installed);
  const kopf = p => {
    const info = OV_INFO[p.name] || { symbol: '🧩', name: p.title || p.name, kurz: p.description };
    return `<span class="ov-symbol" aria-hidden="true">${info.symbol}</span>
      <div class="ov-kopf"><h3>${esc(info.name)}</h3><p class="ov-text">${esc(info.kurz)}</p></div>`;
  };
  const ebenenName = pfad => (SEITEN_NAMEN[pfad] || seitenName(pfad)).replace(/^Subathon-/, '');
  // Ein Knopf je Aktion; hat das Overlay mehrere Ebenen, klappt er die Auswahl auf
  const jeSeite = (text, seiten, knopf) => seiten.length === 1 ? knopf(seiten[0], text)
    : `<details class="ov-menue"><summary class="knopf klein">${text} ▾</summary><div>${seiten.map(x => knopf(x, esc(ebenenName(x)))).join('')}</div></details>`;
  const karte = p => {
    const seiten = (p.pages || []).filter(x => !istEinst(x)).map(x => p.name + '/' + x)
      .sort((a, b) => a.length - b.length); // Hauptseite zuerst (subathon.html vor subathon-legende.html)
    const einstSeite = (p.pages || []).find(istEinst);
    const titel = esc(NAMEN[p.name] || p.title || p.name);
    const neu = p.update ? '<i class="ov-neu"></i>' : '';
    return `<div class="ov-karte">
      ${kopf(p)}
      <details class="ov-menue rechts"><summary class="knopf klein leise" title="${p.update ? 'Update verfügbar' : 'Mehr'}" aria-label="${p.update ? `Mehr zu ${titel}, Update verfügbar` : `Mehr zu ${titel}`}">⋯${neu}</summary><div>
        ${OV_TEST[p.name] ? `<button class="klein" data-ovtest="${esc(p.name)}" title="Zeigt in OBS ein Beispiel, ohne Chat-Nachricht oder andere Actions">▶ In OBS testen</button>` : ''}
        ${p.name === 'subathon-overlay' ? `<button class="klein" data-kopie="${esc(overlayUrl('subathon-overlay/subathon-dock.html'))}" title="In OBS: Docks → Benutzerdefinierte Browser-Docks">Dock-Adresse für OBS</button>` : ''}
        ${p.update === 'server' ? `<button class="klein" data-serverupdate title="Die neue Version kommt mit dem nächsten Server-Update">Zum Server-Update${neu}</button>` : ''}
        <button class="klein" data-install="${esc(p.name)}" title="Holt die neueste Version, deine Einstellungen bleiben">Aktualisieren${p.update === 'overlay' ? neu : ''}</button>
        <button class="klein gefahr" data-ovweg="${esc(p.name)}">Entfernen …</button>
      </div></details>
      <div class="ov-knoepfe">
        ${EINSTELLUNGEN[p.name] || einstSeite ? `<button class="klein" data-einst="${esc(p.name)}" data-seite="${esc(einstSeite || '')}">${EINST_TEXT[p.name] || '⚙ Einstellungen'}</button>` : ''}
        ${p.name === 'sound-overlay'
          ? `<a class="knopf klein" href="${esc(overlayUrl(seiten[0]))}" target="_blank" rel="noopener" title="Nur Ton, darum gibt es kein Bild: zeigt den Verbindungsstatus">Öffnen</a>`
          : jeSeite('Vorschau', seiten, (x, t) => `<button class="klein" data-vorschau="${esc(x)}">${t}</button>`)}
        ${jeSeite('Adresse kopieren', seiten, (x, t) => `<button class="klein" data-kopie="${esc(overlayUrl(x))}">${t}</button>`)}
      </div>
    </div>`;
  };
  $('#overlay-paket-liste').innerHTML = !pakete.length ? '<p class="hinweis">Keine mitgelieferten Overlays gefunden.</p>'
    : (da.length ? `<div class="ov-karten">${da.map(karte).join('')}</div>` : '')
    + (fehlt.length ? `<h3 class="ov-unter">Noch nicht installiert</h3>
      <div class="ov-karten">${fehlt.map(p => `<div class="ov-karte fehlt">${kopf(p)}<button class="primaer klein" data-install="${esc(p.name)}">Installieren</button></div>`).join('')}</div>` : '');
  // Die Anleitung ist nur offen, solange noch nichts installiert ist
  if (!da.length) $('#ov-anleitung').open = true;
  $('#overlay-paket-liste').querySelectorAll('[data-vorschau]').forEach(b => b.onclick = () => {
    const pfad = b.dataset.vorschau;
    overlayVorschau(pfad, SEITEN_NAMEN[pfad] || NAMEN[pfad.split('/')[0]] || seitenName(pfad));
  });
  $('#overlay-paket-liste').querySelectorAll('[data-einst]').forEach(b => b.onclick = versuch(() => {
    const f = EINSTELLUNGEN[b.dataset.einst];
    if (f) return f();
    window.open(overlayUrl(b.dataset.einst + '/' + b.dataset.seite), '_blank');
  }));
  $('#overlay-paket-liste').querySelectorAll('[data-serverupdate]').forEach(b => b.onclick = () => zumTab('benutzer'));
  $('#overlay-paket-liste').querySelectorAll('[data-ovtest]').forEach(b => b.onclick = versuch(() => overlayTesten(b.dataset.ovtest)));
  $('#overlay-paket-liste').querySelectorAll('[data-install]').forEach(b => b.onclick = versuch(async () => {
    b.disabled = true;
    try {
      const r = await api('POST', 'overlays/' + encodeURIComponent(b.dataset.install) + '/install');
      toast(`${NAMEN[b.dataset.install] || b.dataset.install}: ${r.copied} Dateien` + (r.actions.length ? `, neu: ${r.actions.join(', ')}` : ''));
    } finally { b.disabled = false; }
    ladeOverlays();
  }));

  $('#overlay-paket-liste').querySelectorAll('[data-ovweg]').forEach(b => b.onclick = versuch(async () => {
    const name = b.dataset.ovweg, p = pakete.find(x => x.name === name);
    const medien = dateien.filter(d => d.path.startsWith(name + '/') && /\.(mp3|wav|ogg|m4a|png|jpe?g|gif|webp|svg|mp4|webm)$/i.test(d.path)).length;
    const wie = await overlayEntfernenFrage(NAMEN[name] || p.title || name, p.actions || [], medien);
    if (!wie) return;
    await api('DELETE', 'overlays/' + encodeURIComponent(name) + (wie === 'alles' ? '?alles=true' : ''));
    toast('Entfernt. Falls es in OBS als eigene Browserquelle eingetragen war, dort auch entfernen.');
    await ladeOverlays();
  }));

  // eigene Seiten: alles außerhalb der mitgelieferten Overlay-Ordner
  const paketOrdner = pakete.map(p => p.name + '/');
  // (und alles, was hochgeladen und noch nicht freigegeben ist)
  const seiten = dateien.filter(d => /\.html?$/i.test(d.path) && (d.frei === false || !paketOrdner.some(o => d.path.startsWith(o)) && d.path !== 'alle-overlays.html' && !dnIstDienst(d.path)));
  // Overlays fremder Dienste (Tab Dienste)
  const dienste = (await dnListe()).filter(x => x.overlay && x.ort !== 'obs').map(x => ({ name: x.name, pfad: dnSeite(x.id) }));

  zeigeGesamtvorschau(pakete, istEinst, NAMEN, seiten.filter(d => !istEinst(d.path)).map(d => d.path), dienste);
  $('#overlay-seiten').innerHTML = seiten.length ? seiten.map(d => {
    const url = overlayUrl(d.path);
    const einst = istEinst(d.path);
    return `<tr><td><b>${esc(d.path)}</b>${einst ? '<br><span class="hinweis">Einstellseite: im Browser öffnen, nicht in OBS</span>' : ''}<br><span class="hinweis">${d.frei === false ? '🔒 Darf nur anzeigen' : 'Darf alles'}</span></td>
      <td class="ov-aktionen"><button class="klein" data-freigabe="${esc(d.path)}" data-frei="${d.frei === false}">${d.frei === false ? 'Freigeben …' : 'Einschränken …'}</button> ${einst ? '' : `<button class="primaer klein" data-kopie="${esc(url)}">Adresse kopieren</button> `}<a class="knopf klein" href="${esc(url)}" target="_blank" rel="noopener">${einst ? 'Öffnen' : 'Vorschau'}</a> <button class="gefahr klein" data-seite-weg="${esc(d.path)}">Löschen</button></td></tr>`;
  }).join('') : '<tr><td colspan="2" class="hinweis">Noch keine eigenen Overlays. Unten kannst du welche hochladen.</td></tr>';
  $('#ov-ohne-passwort').hidden = !!ich.wsPassword || !seiten.some(d => d.frei === false);
  $('#overlay-seiten').querySelectorAll('[data-freigabe]').forEach(b => b.onclick = versuch(async () => {
    const pfad = b.dataset.freigabe, frei = b.dataset.frei === 'true';
    if (!confirm(frei
      ? `„${pfad}“ freigeben?\n\nEs bekommt dein WebSocket-Passwort und darf dann Actions starten, in den Chat schreiben und Variablen lesen. Gib nur Overlays frei, denen du vertraust.`
      : `„${pfad}“ einschränken?\n\nEs darf dann nur noch anzeigen: keine Actions starten, nicht in den Chat schreiben und im Browser nichts speichern.`)) return;
    await api('PUT', 'files/freigabe', { path: pfad, frei });
    toast(frei ? 'Freigegeben. In OBS lädt es sich gleich von selbst neu.' : 'Eingeschränkt. Dein bisheriges Passwort kennt es schon: Traust du ihm nicht, oben „Adressen in OBS erneuern“ wählen und ein neues Passwort erzeugen.');
    await ladeOverlays();
  }));
  // Eigene Seite löschen: liegt sie allein in einem Ordner, geht der ganze Ordner (Bilder, Sounds …) mit
  $('#overlay-seiten').querySelectorAll('[data-seite-weg]').forEach(b => b.onclick = versuch(async () => {
    const pfad = b.dataset.seiteWeg;
    const ordner = pfad.includes('/') ? pfad.slice(0, pfad.lastIndexOf('/') + 1) : '';
    const allein = ordner && !seiten.some(d => d.path !== pfad && d.path.startsWith(ordner));
    const inhalt = allein ? dateien.filter(d => d.path.startsWith(ordner)).length : 1;
    const frage = allein
      ? `Overlay „${pfad}“ löschen?\n\nDer Ordner „${ordner.slice(0, -1)}“ mit ${inhalt} ${inhalt === 1 ? 'Datei' : 'Dateien'} wird mitgelöscht.`
      : `Overlay „${pfad}“ löschen?`;
    if (!confirm(frage)) return;
    await api('DELETE', 'files?path=' + encodeURIComponent(allein ? ordner.slice(0, -1) : pfad));
    toast('Gelöscht. Falls es in OBS als eigene Browserquelle eingetragen war, dort auch entfernen.');
    await ladeOverlays();
  }));
  document.querySelectorAll('#overlays [data-kopie]').forEach(b => b.onclick = versuch(async () => {
    await kopieren(b.dataset.kopie); toast('Adresse kopiert, jetzt in OBS als Browserquelle einfügen');
  }));

  $('#datei-liste').innerHTML = dateien.map(d => `<tr><td>${esc(d.path)}</td><td>${groesse(d.size)}</td>
    <td><button class="gefahr" data-loesch="${esc(d.path)}">Löschen</button></td></tr>`).join('');
  $('#datei-liste').querySelectorAll('[data-loesch]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm(`„${b.dataset.loesch}“ löschen?`)) return;
    await api('DELETE', 'files?path=' + encodeURIComponent(b.dataset.loesch)); ladeOverlays();
  }));
}

// Alle Overlays zusammen: Vorschau, Position/Größe pro Overlay und ein gemeinsamer OBS-Link.
// Gespeichert in overlay-szene.json (liest alle-overlays.html).
// Overlays mit mehreren Ebenen: Namen je Seite
const SEITEN_NAMEN = { 'subathon-overlay/subathon.html': 'Subathon-Timer', 'subathon-overlay/subathon-feuerwerk.html': 'Subathon-Feuerwerk', 'subathon-overlay/subathon-legende.html': 'Subathon-Legende' };
// Mehrere Zähler: jeder bekommt seine eigene Ebene (zaehler.html?gruppe=<id>), damit man ihn verschieben kann
const ZAEHLER_SEITE = 'zaehler-overlay/zaehler.html';
async function zaehlerEbenen() {
  try {
    const r = await fetch(overlayBasis() + 'zaehler-overlay/einstellungen.json?v=' + Date.now(), { cache: 'no-store' });
    const gruppen = r.ok ? (await r.json()).gruppen || [] : [];
    if (gruppen.length < 2) return [];
    return gruppen.map((g, i) => {
      const name = g.name || `Zähler ${i + 1}`;
      return { name: /^(Zähler|Counter)/i.test(name) ? name : `Zähler: ${name}`, pfad: ZAEHLER_SEITE + '?gruppe=' + encodeURIComponent(g.id), gruppe: g };
    });
  } catch { return []; }
}
// Bisher standen Zähler an derselben Position untereinander. Als eigene Ebenen lägen sie
// aufeinander, darum beim Anlegen ungefähr um die Höhe der anderen versetzen.
function zaehlerVersatz(v, alle) {
  const lage = g => g.position || 'unten-mitte';
  const hoehe = g => (g.darstellung === 'liste' ? 60 * g.zaehler.filter(z => z.an !== false).length : 92) * (Number(g.groesse) || 100) / 100;
  const i = alle.indexOf(v), unten = lage(v.gruppe).startsWith('unten');
  const andere = (unten ? alle.slice(i + 1) : alle.slice(0, i)).filter(x => lage(x.gruppe) === lage(v.gruppe));
  return Math.round(andere.reduce((s, x) => s + hoehe(x.gruppe), 0)) * (unten ? -1 : 1);
}
// Seiten mit unabhängigen Teilen: jeder Teil ist immer eine eigene Ebene
const SEITEN_TEILE = { 'steam-overlay/steam.html': [['Steam: Spiel', 'nur=spiel'], ['Steam: Neuer Erfolg', 'nur=erfolg']] };
async function zeigeGesamtvorschau(pakete, istEinst, NAMEN, eigene = [], dienste = []) {
  const verfuegbar = [];
  for (const p of pakete) {
    if (!p.installed) continue;
    for (const x of (p.pages || []).filter(x => !istEinst(x)))
      if (SEITEN_TEILE[p.name + '/' + x]) for (const [name, teil] of SEITEN_TEILE[p.name + '/' + x]) verfuegbar.push({ name, pfad: p.name + '/' + x + '?' + teil });
      else verfuegbar.push({ name: SEITEN_NAMEN[p.name + '/' + x] || NAMEN[p.name] || p.title || p.name, pfad: p.name + '/' + x, unsichtbar: p.name === 'sound-overlay' });
  }
  const zaehler = verfuegbar.some(v => v.pfad === ZAEHLER_SEITE) ? await zaehlerEbenen() : [];
  if (zaehler.length) verfuegbar.splice(verfuegbar.findIndex(v => v.pfad === ZAEHLER_SEITE), 1, ...zaehler);
  // eigene hochgeladene Seiten (oft ganze Szenen mit Hintergrund) – darum anfangs ausgeschaltet
  for (const pfad of eigene)
    verfuegbar.push({ name: pfad.replace(/\.html?$/i, '').split('/').pop(), pfad, eigen: true });
  verfuegbar.push(...dienste);
  const box = $('#ov-gesamt');
  box.hidden = !verfuegbar.length;
  $('#ov-gesamt-leer').hidden = !box.hidden;
  if (!verfuegbar.length) return;

  // gespeicherte Szene laden, neue Overlays hinten anhängen
  let gespeichert = [];
  try {
    const r = await fetch(overlayBasis() + 'overlay-szene.json?v=' + Date.now(), { cache: 'no-store' });
    if (r.ok) gespeichert = (await r.json()).ebenen || [];
  } catch {}
  // Wechsel zwischen einer gemeinsamen Ebene und einer je Zähler: Lage und Aussehen mitnehmen
  const istZaehler = e => e.pfad.split('?')[0] === ZAEHLER_SEITE;
  const alteSzene = gespeichert;
  const bisher = gespeichert.findIndex(istZaehler);
  const zaehlerLage = (o, v) => Object.assign({}, o, { y: (Number(o.y) || 0) + zaehlerVersatz(v, zaehler) * (Number(o.groesse) || 100) / 100 });
  if (bisher >= 0 && zaehler.length && gespeichert[bisher].pfad === ZAEHLER_SEITE)
    gespeichert = gespeichert.flatMap((e, i) => i === bisher ? zaehler.map(v => Object.assign(zaehlerLage(e, v), { pfad: v.pfad }, e.lageJeSzene && { lageJeSzene: Object.fromEntries(Object.entries(e.lageJeSzene).map(([s, o]) => [s, zaehlerLage(o, v)])) })) : [e]);
  else if (bisher >= 0 && !zaehler.length)
    gespeichert = gespeichert.flatMap((e, i) => i === bisher ? [Object.assign({}, e, { pfad: ZAEHLER_SEITE })] : istZaehler(e) ? [] : [e]);
  // früher eine gemeinsame Ebene: jeder Teil übernimmt Lage und Aussehen, im Bild ändert sich nichts
  gespeichert = gespeichert.flatMap(e => SEITEN_TEILE[e.pfad] ? SEITEN_TEILE[e.pfad].map(([, teil]) => Object.assign({}, e, { pfad: e.pfad + '?' + teil })) : [e]);
  const ebenen = [];
  for (const e of gespeichert) {
    const v = verfuegbar.find(x => x.pfad === e.pfad);
    if (v) ebenen.push(Object.assign({}, v, { an: e.an !== false, x: Number(e.x) || 0, y: Number(e.y) || 0, groesse: Number(e.groesse) || 100 }, ovExtras(e), { name: v.name }));
  }
  for (const v of verfuegbar) if (!ebenen.some(e => e.pfad === v.pfad)) ebenen.push(Object.assign({}, v, { an: !v.eigen, x: 0, y: v.gruppe && !gespeichert.some(istZaehler) ? zaehlerVersatz(v, zaehler) : 0, groesse: 100 }));
  // eigene Overlays (oft Szenen mit Hintergrund) liegen immer hinter allen anderen; genauso in alle-overlays.html
  ebenen.sort((a, b) => !!b.eigen - !!a.eigen);
  // neu dazugekommen, gelöscht oder umsortiert: gespeicherte Szene gleich anpassen
  const neuDazu = ebenen.some(e => !alteSzene.some(g => g.pfad === e.pfad && (!e.gruppe || g.name === e.name))) || alteSzene.some((g, i) => !ebenen[i] || ebenen[i].pfad !== g.pfad);

  const buehne = $('#ov-buehne');
  const wahl = $('#ov-gesamt-wahl');
  // laufende Vorschau gehört zu einer anderen Ebenen-Liste (Overlay dazu oder weg): neu starten lassen
  const stand = JSON.stringify(ebenen.map(e => e.pfad));
  if (buehne.dataset.stand !== stand && buehne.querySelector('iframe')) {
    buehne.innerHTML = '<p class="hinweis">Die Overlays haben sich geändert. Auf „Vorschau starten“ klicken.</p>';
    $('#ov-gesamt-los').textContent = '▶ Vorschau starten';
  }
  let gewaehlt = ebenen.findIndex(e => !e.unsichtbar);
  const obsUrl = overlayUrl('alle-overlays.html');
  $('#ov-gesamt-link').innerHTML = `<button class="primaer" id="ov-alle-kopie">Adresse für OBS kopieren</button>
    <a class="knopf" href="${esc(obsUrl)}" target="_blank" rel="noopener">Öffnen</a>
    <span class="hinweis">Eine einzige Browserquelle (1920 × 1080) für alle Overlays. Die einzelnen Overlay-Quellen in OBS kannst du danach löschen.</span>`;
  $('#ov-alle-kopie').onclick = versuch(async () => { await kopieren(obsUrl); toast('Adresse kopiert, in OBS als Browserquelle einfügen (1920 × 1080)'); });

  let speichernTimer;
  const speichern = () => {
    clearTimeout(speichernTimer);
    speichernTimer = setTimeout(versuch(async () => {
      const daten = { ebenen: ebenen.map(e => Object.assign({ pfad: e.pfad, an: e.an, x: e.x, y: e.y, groesse: e.groesse }, ovExtras(e))) };
      await jsonSchreiben('overlay-szene.json', daten);
      $('#ov-gesamt-stand').textContent = 'gespeichert ✔ (OBS übernimmt es nach ein paar Sekunden)';
    }), 500);
    $('#ov-gesamt-stand').textContent = 'wird gespeichert …';
  };
  // ---- OBS-Szenen: „Alle Szenen“ bearbeitet den Standard, eine einzelne Szene nur Sichtbarkeit und Lage dort ----
  const Z = zeigeGesamtvorschau;
  Z.szenen = Z.szenen || null;   // Szenen aus OBS, null = nicht bekannt
  Z.szene = Z.szene || '';       // '' = alle Szenen
  const szenenNamen = () => [...new Set([...(Z.szenen || []), ...ebenen.flatMap(e => [...(e.szenen || []), ...Object.keys(e.lageJeSzene || {})])])];
  const inSzene = (e, s) => !e.szenen || e.szenen.includes(s);
  const zeigt = e => e.an && (!Z.szene || inSzene(e, Z.szene));
  const eigeneLage = e => Z.szene && e.lageJeSzene && e.lageJeSzene[Z.szene];
  const ort = e => eigeneLage(e) || e;
  const ortAendern = (e, neu) => {
    if (Z.szene && !eigeneLage(e)) e.lageJeSzene = Object.assign({}, e.lageJeSzene, { [Z.szene]: { x: e.x, y: e.y, groesse: e.groesse } });
    Object.assign(ort(e), neu);
  };
  const obsFehlt = () => toast('OBS ist nicht verbunden, deshalb sind deine Szenen nicht bekannt.', true);
  // Overlay in einer Szene zeigen oder nicht; keine Szene übrig = ausgeschaltet, alle Szenen = keine Beschränkung
  const szeneSetzen = (e, s, an) => {
    if (!e.szenen && !Z.szenen) return obsFehlt();
    ovNurIn(e, s, an, Z.szenen);
  };
  const anSetzen = (e, an) => {
    if (!Z.szene) e.an = an;
    else if (!e.szenen && !Z.szenen) obsFehlt();
    else ovInSzene(e, Z.szene, an, Z.szenen);
  };
  const nichtInObs = s => Z.szenen && !Z.szenen.includes(s) ? ' (nicht in OBS gefunden)' : '';
  const zeichneSzenen = () => {
    const namen = szenenNamen(), w = $('#ov-szene');
    if (!namen.includes(Z.szene)) Z.szene = '';
    w.innerHTML = '<option value="">Alle Szenen</option>' + namen.map(s => `<option value="${esc(s)}">${esc(s)}${nichtInObs(s)}</option>`).join('');
    w.value = Z.szene;
    w.disabled = !namen.length;
    $('#ov-szene-info').textContent = Z.szene ? 'Häkchen, Position und Größe gelten jetzt nur für diese Szene.'
      : Z.szenen ? 'Wähle eine OBS-Szene, um dort andere Overlays zu zeigen oder sie anders anzuordnen.'
      : 'Um nach Szenen zu unterscheiden, muss OBS verbunden sein.';
  };
  $('#ov-szene').onchange = () => { Z.szene = $('#ov-szene').value; zeichneSzenen(); zeichneWahl(); zeichneLage(); };
  // Auswahl „Erscheint in“ für das gewählte Overlay
  const szenenMenue = e => {
    const namen = szenenNamen();
    if (!namen.length) return '';
    return `<details class="ov-menue ov-szenen"><summary class="knopf klein">${e.szenen ? `Erscheint in: ${esc(e.szenen.join(', '))}` : 'Erscheint in: allen Szenen'} ▾</summary><div>
      ${namen.map(s => `<label><input type="checkbox" data-szene="${esc(s)}" ${inSzene(e, s) ? 'checked' : ''}> ${esc(s)}${nichtInObs(s)}</label>`).join('')}
      ${e.szenen ? '<button class="klein" id="ov-szenen-alle">In allen Szenen zeigen</button>' : ''}</div></details>`;
  };

  // neu installierte Overlays gleich in overlay-szene.json eintragen, damit OBS sie auch zeigt
  if (neuDazu && alteSzene.length) speichern();

  // Bühne pixelgenau 16:9: Breite ein Vielfaches von 16, Höhe genau 9/16 davon.
  const groesseSetzen = () => {
    const eltern = buehne.parentElement, cs = getComputedStyle(eltern);
    const platz = eltern.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) - 2;
    // auf großen Bildschirmen nur so hoch, dass auch Reiter und Felder ins Fenster passen
    const leiste = document.querySelector('header');
    const kopf = leiste.offsetWidth >= innerWidth - 20 ? leiste.offsetHeight : 0; // nur wenn sie oben liegt
    const maxB = Math.max(360, innerHeight - kopf - 330) / 9 * 16;
    const b = Math.max(240, Math.floor(Math.min(platz, maxB) / 16) * 16);
    if (buehne.clientWidth !== b) { buehne.style.width = b + 'px'; buehne.style.height = (b / 16 * 9) + 'px'; }
  };
  groesseSetzen();
  const k = () => buehne.clientWidth / 1920;
  // Raster: Einstellungen bleiben im Browser gespeichert
  const raster = Object.assign({ an: false, abstand: 40, snap: true }, JSON.parse(localStorage.getItem('ovRaster') || '{}'));
  const rasterAn = $('#ov-raster-an'), rasterAbstand = $('#ov-raster-abstand'), rasterSnap = $('#ov-raster-snap');
  rasterAn.checked = raster.an; rasterAbstand.value = String(raster.abstand); rasterSnap.checked = raster.snap;
  const zeichneRaster = () => {
    let r = $('#ov-raster');
    if (!r) { r = document.createElement('div'); r.id = 'ov-raster'; buehne.appendChild(r); }
    r.hidden = !raster.an;
    const s = raster.abstand * k();
    r.style.backgroundSize = `${s}px ${s}px, ${s}px ${s}px, 100% 100%, 100% 100%`;
    // Karomuster im Hintergrund: ein Kästchen = eine Rasterzelle
    buehne.style.backgroundSize = raster.an ? `${2 * s}px ${2 * s}px` : '';
  };
  [rasterAn, rasterAbstand, rasterSnap].forEach(el => el.onchange = () => {
    raster.an = rasterAn.checked; raster.abstand = Number(rasterAbstand.value) || 40; raster.snap = rasterSnap.checked;
    localStorage.setItem('ovRaster', JSON.stringify(raster));
    zeichneRaster();
  });
  const einrasten = (v, ev) => raster.an && raster.snap && !(ev && ev.altKey) ? Math.round(v / raster.abstand) * raster.abstand : Math.round(v);

  // Sichtbarer Inhalt eines Overlays (in Overlay-Koordinaten 1920×1080), wie es ihn zuletzt gemeldet
  // hat (siehe INJECT in overlays.rs). Sonst: ganze Fläche.
  const inhaltBox = i => {
    const f = buehne.querySelector(`iframe[data-ov="${i}"]`), box = f && ovInhalt.get(f.contentWindow);
    if (!box) return { l: 0, t: 0, r: 1920, b: 1080 };
    return { l: Math.max(0, box[0]), t: Math.max(0, box[1]), r: Math.min(1920, box[2]), b: Math.min(1080, box[3]) };
  };
  // Position so wählen, dass eine Kante oder die Mitte des Inhalts auf einer Rasterlinie oder
  // auf der Bildmitte liegt – die nächstliegende gewinnt. Bildmitte zieht immer leicht an.
  const ausrichten = (roh, a, z, g, mitte, ev) => {
    if (ev && ev.altKey) return Math.round(roh);
    const versatz = [a * g, (a + z) / 2 * g, z * g];
    const kandidaten = [];
    const fang = 10 / k();
    if (Math.abs(roh + versatz[1] - mitte) < fang) kandidaten.push(mitte - versatz[1]);
    if (raster.an && raster.snap) for (const o of versatz) kandidaten.push(Math.round((roh + o) / raster.abstand) * raster.abstand - o);
    if (!kandidaten.length) return Math.round(roh);
    // Bildmitte hat Vorrang, wenn sie im Fangbereich liegt
    if (Math.abs(roh + versatz[1] - mitte) < fang) return Math.round(mitte - versatz[1]);
    return Math.round(kandidaten.reduce((best, c) => Math.abs(c - roh) < Math.abs(best - roh) ? c : best));
  };
  const mittig = achse => {
    const e = ebenen[gewaehlt], q = inhaltBox(gewaehlt), g = ort(e).groesse / 100;
    ortAendern(e, achse === 'x' ? { x: Math.round(960 - (q.l + q.r) / 2 * g) } : { y: Math.round(540 - (q.t + q.b) / 2 * g) });
    zeichneLage(); felderAktualisieren(); speichern();
  };
  const lage = (f, e) => {
    f.style.transform = `scale(${k()}) ` + ovVerwandlung(e, ort(e));
    f.hidden = !zeigt(e);
    f.style.opacity = String(ovDeckkraft(e));
    f.style.zIndex = String(Number(f.dataset.ov) + 1);
  };
  const zeichneLage = () => {
    zeichneRaster();
    buehne.querySelectorAll('iframe').forEach(f => lage(f, ebenen[Number(f.dataset.ov)]));
    const r = $('#ov-auswahl'), e = ebenen[gewaehlt];
    if (r && e) {
      r.hidden = !zeigt(e) || e.unsichtbar;
      r.style.transform = `scale(${k()}) ` + ovVerwandlung(e, ort(e));
    }
    const g = $('#ov-ecke');
    if (g && e) {
      const o = ort(e);
      g.hidden = !zeigt(e) || e.unsichtbar;
      // Liegt die Ecke außerhalb der Vorschau, bleibt der Anfasser am Rand greifbar.
      g.style.left = Math.max(8, Math.min(buehne.clientWidth - 8, (o.x + 1920 * o.groesse / 100) * k())) + 'px';
      g.style.top = Math.max(8, Math.min(buehne.clientHeight - 8, (o.y + 1080 * o.groesse / 100) * k())) + 'px';
    }
  };
  // eigene Overlays bleiben hinter den anderen, getauscht wird nur innerhalb der Gruppe
  const tauschbar = d => { const n = ebenen[gewaehlt + d]; return !!n && !!n.eigen === !!ebenen[gewaehlt].eigen; };
  const zeichneWahl = () => {
    wahl.innerHTML = ebenen.map((e, i) => `<div class="ov-chip ${i === gewaehlt ? 'gewaehlt' : ''}" data-wahl="${i}">
        <input type="checkbox" data-an="${i}" ${zeigt(e) ? 'checked' : ''} title="anzeigen">
        <span>${esc(e.name)}${!Z.szene && e.szenen ? ` <small title="${esc(e.szenen.join(', '))}">🎬 ${e.szenen.length}</small>` : ''}${e.eigen ? " <small>(eigene)</small>" : ""}${e.unsichtbar ? ' <small>(nur Ton)</small>' : ''}</span></div>`).join('');
    const e = ebenen[gewaehlt], o = e && ort(e);
    $('#ov-gesamt-felder').innerHTML = e && !e.unsichtbar ? `<b>${esc(e.name)}</b>
      <label>X <input type="number" step="10" data-feld="x" value="${o.x}"></label>
      <label>Y <input type="number" step="10" data-feld="y" value="${o.y}"></label>
      <label>Größe % <input type="number" min="20" max="300" step="1" data-feld="groesse" value="${o.groesse}"></label>
      <button class="klein" id="ov-mitte-x" title="Sichtbaren Inhalt waagerecht in die Bildmitte">↔ mittig</button>
      <button class="klein" id="ov-mitte-y" title="Sichtbaren Inhalt senkrecht in die Bildmitte">↕ mittig</button>
      ${Z.szene ? (eigeneLage(e) ? '<button class="klein" id="ov-lage-weg">Position wie in allen Szenen</button>' : '') : `${szenenMenue(e)}
      <label>Deckkraft % <input type="number" min="0" max="100" step="5" data-feld="deckkraft" value="${e.deckkraft ?? 100}"></label>
      <label>Drehung ° <input type="number" min="-180" max="180" step="1" data-feld="drehung" value="${e.drehung || 0}"></label>
      <label title="Weiches Ein- und Ausblenden, z. B. per Stream Deck">Überblenden s <input type="number" min="0" max="10" step="0.5" data-feld="uebergang" value="${e.uebergang || 0}"></label>
      <label><input type="checkbox" id="ov-spiegeln" ${e.spiegeln ? 'checked' : ''}> spiegeln</label>
      <button class="klein" id="ov-vor" title="Vor die anderen Overlays legen" ${tauschbar(1) ? '' : 'disabled'}>▲ nach vorn</button>
      <button class="klein" id="ov-hinter" title="Hinter die anderen Overlays legen" ${tauschbar(-1) ? '' : 'disabled'}>▼ nach hinten</button>
      <button class="klein" id="ov-zurueck">Zurücksetzen</button>`}
      ${OV_TEST[e.pfad.split('/')[0]] ? '<button class="klein" id="ov-test-obs" title="Zeigt in OBS ein Beispiel, ohne Chat-Nachricht oder andere Actions">▶ In OBS testen</button>' : ''}
      <span class="hinweis">In der Vorschau ziehen = verschieben, Ecke unten rechts ziehen = Größe</span>` : '';
    wahl.querySelectorAll('[data-wahl]').forEach(c => c.onclick = ev => {
      if (ev.target.matches('input')) return;
      if (ebenen[Number(c.dataset.wahl)].unsichtbar) return;
      gewaehlt = Number(c.dataset.wahl); zeichneWahl(); zeichneLage();
    });
    wahl.querySelectorAll('[data-an]').forEach(c => c.onchange = () => {
      anSetzen(ebenen[Number(c.dataset.an)], c.checked);
      zeichneSzenen(); zeichneWahl(); zeichneLage(); speichern();
    });
    const szenenGeaendert = () => {
      const offen = $('.ov-szenen[open]');
      zeichneSzenen(); zeichneWahl(); zeichneLage(); speichern();
      if (offen && $('.ov-szenen')) $('.ov-szenen').open = true;
    };
    $('#ov-gesamt-felder').querySelectorAll('[data-szene]').forEach(c => c.onchange = () => { szeneSetzen(ebenen[gewaehlt], c.dataset.szene, c.checked); szenenGeaendert(); });
    if ($('#ov-szenen-alle')) $('#ov-szenen-alle').onclick = () => { delete ebenen[gewaehlt].szenen; szenenGeaendert(); };
    if ($('#ov-lage-weg')) $('#ov-lage-weg').onclick = () => {
      const e = ebenen[gewaehlt];
      delete e.lageJeSzene[Z.szene];
      zeichneSzenen(); zeichneWahl(); zeichneLage(); speichern();
    };
    $('#ov-gesamt-felder').querySelectorAll('[data-feld]').forEach(inp => inp.oninput = () => {
      const v = Number(inp.value);
      if (inp.value === '' || isNaN(v)) return;
      const feld = inp.dataset.feld, e = ebenen[gewaehlt];
      const grenzen = { groesse: [20, 300], deckkraft: [0, 100], drehung: [-180, 180], uebergang: [0, 10] }[feld];
      const wert = grenzen ? Math.max(grenzen[0], Math.min(grenzen[1], v)) : Math.round(v);
      if (['x', 'y', 'groesse'].includes(feld)) ortAendern(e, { [feld]: wert }); else e[feld] = wert;
      if (feld === 'drehung') ovMitteMerken(e, inhaltBox(gewaehlt));
      zeichneLage(); speichern();
    });
    if ($('#ov-spiegeln')) $('#ov-spiegeln').onchange = () => {
      const e = ebenen[gewaehlt];
      e.spiegeln = $('#ov-spiegeln').checked;
      ovMitteMerken(e, inhaltBox(gewaehlt));
      zeichneLage(); speichern();
    };
    // Reihenfolge: weiter hinten in der Liste = weiter vorn im Bild
    const tauschen = d => {
      const j = gewaehlt + d;
      if (!tauschbar(d)) return;
      [ebenen[gewaehlt], ebenen[j]] = [ebenen[j], ebenen[gewaehlt]];
      const a = buehne.querySelector(`iframe[data-ov="${gewaehlt}"]`), b = buehne.querySelector(`iframe[data-ov="${j}"]`);
      if (a) a.dataset.ov = j;
      if (b) b.dataset.ov = gewaehlt;
      gewaehlt = j;
      zeichneWahl(); zeichneLage(); speichern();
    };
    if ($('#ov-vor')) { $('#ov-vor').onclick = () => tauschen(1); $('#ov-hinter').onclick = () => tauschen(-1); }
    if ($('#ov-test-obs')) $('#ov-test-obs').onclick = versuch(() => overlayTesten(ebenen[gewaehlt].pfad.split('/')[0]));
    if ($('#ov-mitte-x')) { $('#ov-mitte-x').onclick = () => mittig('x'); $('#ov-mitte-y').onclick = () => mittig('y'); }
    const z = $('#ov-zurueck');
    if (z) z.onclick = () => {
      const e = ebenen[gewaehlt];
      Object.assign(e, { x: 0, y: 0, groesse: 100 });
      for (const f of ['deckkraft', 'drehung', 'spiegeln', 'uebergang', 'mitte']) delete e[f];
      zeichneWahl(); zeichneLage(); speichern();
    };
  };
  const felderAktualisieren = () => {
    const e = ebenen[gewaehlt];
    for (const f of ['x', 'y', 'groesse']) { const inp = $(`#ov-gesamt-felder [data-feld="${f}"]`); if (inp) inp.value = ort(e)[f]; }
  };

  const starten = () => {
    buehne.innerHTML = '';
    buehne.dataset.stand = JSON.stringify(ebenen.map(e => e.pfad));
    ebenen.forEach((e, i) => {
      if (e.unsichtbar) return;
      const f = document.createElement('iframe');
      f.src = overlayUrl(e.pfad) + '&test=1&sound=0';
      f.title = e.name;
      f.dataset.ov = i;
      f.hidden = !zeigt(e);
      buehne.appendChild(f);
    });
    const r = document.createElement('div');
    r.id = 'ov-auswahl';
    buehne.appendChild(r);
    zeichneRaster();
    const ecke = document.createElement('div');
    ecke.id = 'ov-ecke';
    ecke.title = 'Ziehen, um die Größe zu ändern';
    buehne.appendChild(ecke);
    zeichneLage();
    $('#ov-gesamt-los').textContent = '↻ Neu starten';
  };

  // Ziehen verschiebt das gewählte Overlay, Ziehen an der Ecke ändert die Größe
  let zug = null;
  buehne.onpointerdown = ev => {
    const e = ebenen[gewaehlt];
    if (!e || !buehne.querySelector('iframe')) return;
    zug = { x0: ev.clientX, y0: ev.clientY, x: ort(e).x, y: ort(e).y, ecke: ev.target.id === 'ov-ecke', box: inhaltBox(gewaehlt) };
    buehne.setPointerCapture(ev.pointerId);
    ev.preventDefault();
  };
  buehne.onpointermove = ev => {
    if (!zug) return;
    const e = ebenen[gewaehlt], o = ort(e);
    if (zug.ecke) {
      // Größe so, dass die Ecke unter der Maus liegt (Seitenverhältnis bleibt)
      const r = buehne.getBoundingClientRect();
      const bx = (ev.clientX - r.left - buehne.clientLeft) / k() - o.x;
      const by = (ev.clientY - r.top - buehne.clientTop) / k() - o.y;
      let g = Math.max(bx / 1920, by / 1080) * 100;
      if (raster.an && raster.snap && !ev.altKey) {
        // Rechte bzw. untere Kante aufs Raster legen, je nachdem welche bestimmt
        g = bx / 1920 >= by / 1080
          ? (einrasten(o.x + bx, ev) - o.x) / 1920 * 100
          : (einrasten(o.y + by, ev) - o.y) / 1080 * 100;
      }
      ortAendern(e, { groesse: Math.round(Math.max(20, Math.min(300, g)) * 100) / 100 });
    } else {
      const g = o.groesse / 100, q = zug.box;
      ortAendern(e, {
        x: ausrichten(zug.x + (ev.clientX - zug.x0) / k(), q.l, q.r, g, 960, ev),
        y: ausrichten(zug.y + (ev.clientY - zug.y0) / k(), q.t, q.b, g, 540, ev),
      });
    }
    zeichneLage(); felderAktualisieren();
  };
  buehne.onpointerup = buehne.onpointercancel = () => { if (zug) { zug = null; if (Z.szene) zeichneWahl(); speichern(); } };

  if (!zeigeGesamtvorschau.beobachter) {
    zeigeGesamtvorschau.beobachter = new ResizeObserver(() => zeigeGesamtvorschau.neu && zeigeGesamtvorschau.neu());
    zeigeGesamtvorschau.beobachter.observe(buehne.parentElement);
    addEventListener('resize', () => zeigeGesamtvorschau.neu && zeigeGesamtvorschau.neu());
  }
  zeigeGesamtvorschau.neu = () => { groesseSetzen(); zeichneLage(); };
  $('#ov-gesamt-los').onclick = starten;
  zeichneSzenen();
  zeichneWahl();
  zeichneLage();
  const lauf = Z.lauf = (Z.lauf || 0) + 1;
  op('obs.request', { requestType: 'GetSceneList' })
    .then(r => (r.scenes || []).map(x => x.sceneName).filter(Boolean).reverse(), () => null)   // OBS liefert sie von unten nach oben
    .then(l => {
      if (lauf !== Z.lauf || JSON.stringify(l) === JSON.stringify(Z.szenen)) return;   // Editor inzwischen neu aufgebaut oder nichts neu
      Z.szenen = l;
      zeichneSzenen(); zeichneWahl(); zeichneLage();
    });
}

// Ebene in einer Szene zeigen oder nicht; keine Szene übrig = ausgeschaltet, alle Szenen = keine Beschränkung
function ovNurIn(e, szene, an, alle) {
  const l = (e.szenen || alle).filter(x => x !== szene).concat(an ? [szene] : []);
  if (!l.length) e.an = false;
  if (!l.length || (alle && alle.every(x => l.includes(x)))) delete e.szenen;
  else e.szenen = l;
}
function ovInSzene(e, szene, an, alle) {
  if (an && e.an === false) { e.an = true; e.szenen = [szene]; }   // war überall aus: nur hier an
  else ovNurIn(e, szene, an, alle);
}
// Zusatz-Einstellungen einer Ebene in „Alle Overlays zusammen“ (nur was vom Standard abweicht).
// Dieselbe Darstellung steht in alle-overlays.html (verwandlung) – beide gleich halten.
function ovExtras(e) {
  const x = {};
  if ((dnIstDienst(e.pfad) || e.pfad.includes('?')) && e.name) x.name = e.name;   // für Stream Deck
  if (e.deckkraft != null && Number(e.deckkraft) !== 100) x.deckkraft = Number(e.deckkraft);
  if (Number(e.drehung)) x.drehung = Number(e.drehung);
  if (e.spiegeln) x.spiegeln = true;
  if (Number(e.uebergang)) x.uebergang = Number(e.uebergang);
  if (Array.isArray(e.szenen)) x.szenen = e.szenen;                                          // nur in diesen OBS-Szenen
  if (e.lageJeSzene && Object.keys(e.lageJeSzene).length) x.lageJeSzene = e.lageJeSzene;   // {Szene: {x, y, groesse}}
  if ((x.drehung || x.spiegeln) && Array.isArray(e.mitte)) x.mitte = e.mitte.map(Number);
  return x;
}
const ovDeckkraft = e => e.deckkraft == null ? 1 : Math.max(0, Math.min(1, Number(e.deckkraft) / 100));
function ovVerwandlung(e, o = e) {
  let t = `translate(${o.x}px, ${o.y}px) scale(${o.groesse / 100})`;
  const dreh = Number(e.drehung) || 0;
  if (dreh || e.spiegeln) {
    const [mx, my] = Array.isArray(e.mitte) ? e.mitte : [960, 540];
    t += ` translate(${mx}px, ${my}px) rotate(${dreh}deg)${e.spiegeln ? ' scaleX(-1)' : ''} translate(${-mx}px, ${-my}px)`;
  }
  return t;
}
// Drehpunkt = Mitte des sichtbaren Inhalts, damit sich das Overlay auf der Stelle dreht
function ovMitteMerken(e, box) {
  e.mitte = [Math.round((box.l + box.r) / 2), Math.round((box.t + box.b) / 2)];
}

async function kopieren(text) {
  try { await navigator.clipboard.writeText(text); }
  catch {
    // ohne HTTPS gibt es keine Zwischenablage-API: Umweg über ein Textfeld. Ist ein Dialog offen,
    // muss es darin liegen, alles dahinter lässt sich nicht markieren.
    const vorher = document.activeElement;
    const offen = (vorher && vorher.closest('dialog:modal')) || [...document.querySelectorAll('dialog:modal')].pop();
    const t = document.createElement('textarea');
    t.value = text;
    t.style.cssText = 'position:fixed;top:0;opacity:0';
    (offen || document.body).append(t);
    t.select();
    const ok = document.activeElement === t && document.execCommand('copy');
    t.remove();
    if (vorher) vorher.focus();
    if (!ok) throw new Error('Kopieren hat nicht geklappt');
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

// ---------- Tools (Downloads) ----------
const groesseText = b => b > 1048576 ? (b / 1048576).toFixed(1).replace('.', ',') + ' MB' : Math.max(1, Math.round(b / 1024)) + ' KB';
async function ladeTools(neu) {
  const box = $('#tools-liste');
  if (!box.children.length) box.innerHTML = '<p class="hinweis">Lade …</p>';
  const l = await op('tools.liste', { neu });
  box.innerHTML = l.map(t => {
    const r = t.release;
    const dl = r && r.assets.length ? r.assets.map((a, i) => `<a class="knopf${i === 0 ? ' primaer' : ''}" href="${esc(a.url)}" rel="noopener">⬇ ${esc(a.name)} <small>(${groesseText(a.groesse)})</small></a>`).join('') : '';
    return `<div class="tool-karte${t.update ? ' neu' : ''}">
      <div class="tool-kopf"><h3>${esc(t.name)}</h3><span class="tool-art">${esc(t.art || '')}</span></div>
      <p>${esc(t.beschreibung || '')}</p>
      ${t.server ? `<p class="tool-server">🔗 ${esc(t.server)}</p>` : ''}
      ${r ? `${t.update ? `<p><b>Neue Version verfügbar.</b> Du hast ${esc(t.installiert)}.</p>` : ''}<p class="hinweis">Version <b>${esc(r.version || r.tag)}</b>${r.datum ? ' vom ' + esc(datum(r.datum)) : ''}${r.vorabversion ? ' (Vorabversion)' : ''}</p>` : `<p class="hinweis">${esc(t.fehler || '')}</p>`}
      <div class="knoepfe">${dl}<a class="knopf" href="${esc(r ? r.seite : t.github)}" target="_blank" rel="noopener">${r ? 'Was ist neu?' : 'Auf GitHub'}</a><a class="knopf" href="${esc(t.github)}" target="_blank" rel="noopener">Anleitung</a></div>
    </div>`;
  }).join('');
}
$('#tools-neu').onclick = versuch(() => ladeTools(true));

// ---------- Server-Update (Admin) ----------
let updateTimer = null;
const zeitText = t => t ? new Date(t).toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' }) : '';
// Commits lesbar: Zusammenführungen weglassen (außer es gibt nur solche)
const updateNeues = liste => { const ohne = liste.filter(c => !/^Merge /.test(c.text)); return ohne.length ? ohne : liste; };
const updateListe = liste => `<ul class="update-liste">${updateNeues(liste).map(c => `<li title="${esc(c.hash)}">${esc(c.text)}</li>`).join('')}</ul>`;
const dauerText = sek => sek < 60 ? `${Math.max(0, Math.round(sek))} s` : `${Math.floor(sek / 60)} min ${String(Math.round(sek) % 60).padStart(2, '0')} s`;
// Die Schritte aus update.sh (Überschriften „==> …“) als Liste mit Haken
function updateSchritte(u, zustand) {
  const da = re => (u.schritte || []).some(x => re.test(x));
  const plan = netz.programm ? [['Neuen Stand laden', /^Neuen Stand holen/], ['Installieren und neu starten', /^Neu starten/]]
    : [['Neuen Stand holen', /^Neuen Stand holen/], ['Server bauen und neu starten', /^Neu bauen/], ['Aufräumen', /^Alte Images/]];
  const letzter = u.wartet.starten ? -1 : plan.reduce((n, p, i) => da(p[1]) ? i : n, -1);
  return `<ol class="up-schritte">${plan.map(([name], i) => {
    const art = i < letzter || (i === letzter && zustand === 'fertig') ? 'fertig' : i > letzter ? 'offen' : zustand === 'fehler' ? 'fehler' : 'laeuft';
    const mehr = !netz.programm && i === 1 && art === 'laeuft' ? (u.kompiliert ? `${u.kompiliert} Pakete übersetzt` : 'dauert ein paar Minuten') : '';
    return `<li class="${art}"><span class="up-zeichen">${{ fertig: '✓', fehler: '✕', offen: '', laeuft: '' }[art]}</span>${name}${mehr ? ` <span class="hinweis">${mehr}</span>` : ''}</li>`;
  }).join('')}</ol>`;
}
let updateLief = false;   // lief ein Update, während diese Seite offen war?
async function ladeUpdate() {
  clearTimeout(updateTimer);
  const nochmal = ms => { updateTimer = setTimeout(() => { if ($('#benutzer').classList.contains('aktiv')) ladeUpdate().catch(() => {}); }, ms); };
  const box = $('#update-box');
  let u;
  try { u = await api('GET', 'update'); } catch (e) {
    if (!updateLief) throw e;
    // mitten im Update: der neue Container startet gerade
    const t = box.querySelector('.up-titel');
    if (t) t.textContent = 'Server startet neu …';
    nochmal(3000);
    return null;
  }
  if (!u.eingerichtet) {
    box.innerHTML = `<p class="hinweis">Damit das Update von hier aus geht, einmal auf der VM <code>update</code> ausführen. Dabei richtet sich ein kleiner Dienst ein,
      der nur auf einen Auftrag von hier wartet und dann <code>update</code> startet. Der Server bekommt dadurch keine weiteren Rechte auf der VM.</p>`;
    return u;
  }
  updateVersionen(u.vorab);
  updateAutomatik(u.automatik);
  const s = u.stand, l = s.update || {};
  const laeuft = u.wartet.starten || l.zustand === 'laeuft';
  if (laeuft) updateLief = true;
  const neu = s.neu || [];
  const offen = box.querySelector('details')?.open;
  // was das letzte Update gebracht hat, steht im Protokoll unter „==> Fertig“
  const gebracht = ((u.log || '').split('==> Fertig')[1] || '').split('\n').map(z => z.match(/^ {4}([0-9a-f]{7,}) (.+)$/)).filter(Boolean).map(m => ({ hash: m[1], text: m[2] }));

  let karte;
  if (laeuft) {
    const seit = !u.wartet.starten && l.zeit ? (Date.now() - new Date(l.zeit)) / 1000 : 0;
    karte = `<div class="up-karte laeuft"><div class="up-kopf"><b class="up-titel">Update läuft</b><span class="hinweis">${seit > 0 ? 'seit ' + dauerText(seit) : 'startet gleich'}</span></div>
      <div class="up-balken"><i></i></div>${updateSchritte(u, 'laeuft')}
      <p class="hinweis">Du kannst die Seite offen lassen. Kurz vor Schluss startet der Server neu, danach geht es hier von selbst weiter.</p></div>`;
  } else if (l.zustand === 'fehler') {
    karte = `<div class="up-karte fehler"><div class="up-kopf"><b class="up-titel">Update fehlgeschlagen</b><span class="hinweis">${esc(zeitText(l.zeit))}</span></div>
      ${updateSchritte(u, 'fehler')}<p>${esc(l.meldung)}</p></div>`;
  } else if (l.zustand === 'fertig' || l.zustand === 'aktuell') {
    const fertig = l.zustand === 'fertig';
    karte = `<div class="up-karte ok"><div class="up-kopf"><b class="up-titel">${fertig ? '✓ Update fertig' : '✓ War schon aktuell'}</b><span class="hinweis">${esc(zeitText(l.zeit))}${l.dauer ? ', hat ' + dauerText(l.dauer) + ' gedauert' : ''}</span></div>
      ${fertig && gebracht.length ? `<p>Neu dabei:</p>${updateListe(gebracht)}` : ''}
      ${fertig && updateLief ? '<button class="primaer" id="update-neuladen">Seite neu laden</button> <span class="hinweis">damit auch die Oberfläche die neue ist</span>' : ''}</div>`;
  }
  box.innerHTML = `<div class="up-box">
    <p>${neu.length ? `<b>${updateNeues(neu).length} Neuerung${updateNeues(neu).length === 1 ? '' : 'en'} verfügbar</b>` : '<b class="ok">✓ Der Server ist aktuell</b>'}
      <span class="hinweis">nachgesehen ${esc(zeitText(s.geprueft))}${u.wartet.pruefen ? ', sehe gerade nach …' : ''}</span></p>
    ${neu.length && !laeuft ? updateListe(neu) : ''}
    <div class="knoepfe">
      <button id="update-starten" ${neu.length ? 'class="primaer"' : ''} ${laeuft ? 'disabled' : ''}>${laeuft ? 'Update läuft …' : 'Jetzt updaten'}</button>
      <button id="update-pruefen" ${laeuft || u.wartet.pruefen ? 'disabled' : ''}>Nach Neuerungen sehen</button>
    </div>
    ${karte || ''}
    <p class="hinweis">Installiert: ${esc(s.aktuellText)} (<code>${esc(s.aktuell)}</code>, ${esc(zeitText(s.aktuellZeit))})</p>
    ${s.voraus ? `<p class="hinweis">Das ist eine Vorabversion.${u.vorab ? '' : ' Sie bleibt installiert, bis es eine neuere stabile Version gibt.'}</p>` : ''}
    ${u.log ? `<details${offen ?? l.zustand === 'fehler' ? ' open' : ''}><summary>Technisches Protokoll</summary><pre class="update-log">${esc(u.log)}</pre></details>` : ''}</div>`;
  const log = box.querySelector('.update-log');
  if (log) { log.scrollTop = log.scrollHeight; log.parentElement.ontoggle = () => { log.scrollTop = log.scrollHeight; }; }
  if ($('#update-neuladen')) $('#update-neuladen').onclick = () => location.reload();
  $('#update-pruefen').onclick = versuch(async () => { await api('POST', 'update', { aktion: 'pruefen' }); toast('Sehe nach …'); setTimeout(() => versuch(ladeUpdate)(), 4000); });
  $('#update-starten').onclick = versuch(async () => {
    if (!confirm(`Jetzt updaten? ${netz.programm ? 'Das Programm lädt die neue Version und startet kurz neu. Läuft gerade ein Multistream, bricht er dabei ab.' : 'Der Server wird neu gebaut und startet am Ende kurz neu.'} Overlays verbinden sich danach von selbst wieder.`)) return;
    await api('POST', 'update', { aktion: 'starten' }); updateLief = true; ladeUpdate();
  });
  if (laeuft || u.wartet.pruefen) nochmal(3000);
  return u;
}
// Nur stabile Versionen oder alle. Gilt auch für die Hinweise auf neue Tools und Plugins.
function updateVersionen(vorab) {
  const box = $('#update-versionen');
  if (!box.childElementCount) {
    box.innerHTML = `<div class="up-box up-auto"><h4>Welche Versionen</h4>
      <label><input type="radio" name="up-vorab" value="nein"> <span><b>Nur stabile Versionen</b><small>Neues kommt erst, wenn es ausprobiert und als stabile Version freigegeben ist.</small></span></label>
      <label><input type="radio" name="up-vorab" value="ja"> <span><b>Alle, auch Vorabversionen</b><small>Neues früher bekommen, zum Ausprobieren. Dabei kann auch mal etwas nicht funktionieren.</small></span></label></div>`;
    box.onchange = versuch(async () => {
      const an = box.querySelector('[name=up-vorab]:checked').value === 'ja';
      try { await api('PUT', 'update/versionen', { vorab: an }); } catch (e) { ladeUpdate().catch(() => {}); throw e; }
      status.vorab = an;
      toast('Gespeichert, sehe nach …');
      setTimeout(() => versuch(ladeUpdate)(), 4000);
    });
  }
  box.querySelector(`[name=up-vorab][value=${vorab ? 'ja' : 'nein'}]`).checked = true;
}
// Einstellung „Automatische Updates“. Nur einmal zeichnen, damit eine Eingabe nicht verloren geht,
// während der Stand darüber neu geladen wird.
function updateAutomatik(a) {
  const box = $('#update-automatik');
  if (box.childElementCount) return;
  box.innerHTML = `<div class="up-box up-auto"><h4>Automatische Updates</h4>
    <label><input type="radio" name="up-modus" value="aus"> <span><b>Aus</b><small>Nachgesehen wird nur, wenn du auf „Nach Neuerungen sehen“ klickst.</small></span></label>
    <label><input type="radio" name="up-modus" value="melden"> <span><b>Nur Bescheid sagen</b><small>Alle 6 Stunden nachsehen und Neuerungen auf der Übersicht anzeigen. Installiert wird per Knopf.</small></span></label>
    <label><input type="radio" name="up-modus" value="automatisch"> <span><b>Automatisch installieren</b><small>Wartet, solange jemand streamt oder mit OBS aufnimmt.</small></span></label>
    <div class="up-wann">
      <label>Wann <select id="up-wann"><option value="jederzeit">zu jeder Uhrzeit</option><option value="fenster">nur zu bestimmter Uhrzeit</option></select></label>
      <span class="up-fenster"><label>von <input type="time" id="up-von"></label> <label>bis <input type="time" id="up-bis"></label></span>
      <p class="hinweis">${netz.programm ? 'Das Programm startet dabei kurz neu. Es muss zu dieser Zeit laufen.' : 'Der Server wird dabei neu gebaut und startet am Ende kurz neu.'}</p>
    </div>
    <button id="up-speichern">Speichern</button></div>`;
  const modus = () => box.querySelector('[name=up-modus]:checked').value;
  const zeigen = () => {
    box.querySelector('.up-wann').hidden = modus() !== 'automatisch';
    box.querySelector('.up-fenster').hidden = $('#up-wann').value !== 'fenster';
  };
  box.querySelector(`[name=up-modus][value=${a.modus}]`).checked = true;
  $('#up-wann').value = a.jederzeit ? 'jederzeit' : 'fenster';
  $('#up-von').value = a.von; $('#up-bis').value = a.bis;
  box.onchange = zeigen;
  zeigen();
  $('#up-speichern').onclick = versuch(async () => {
    await api('PUT', 'update/automatik', { modus: modus(), jederzeit: $('#up-wann').value === 'jederzeit', von: $('#up-von').value, bis: $('#up-bis').value });
    toast('Gespeichert');
  });
}
// Hinweis auf der Übersicht, wenn es Neuerungen gibt (nur Admins)
async function updateHinweis() {
  if (!ich || !ich.admin) return;
  const u = await api('GET', 'update').catch(() => null);
  const n = u && u.eingerichtet ? updateNeues(u.stand.neu || []).length : 0;
  $('#ue-update').innerHTML = n ? `<div class="ue-hinweis">Für den Server gibt es ${n} Neuerung${n === 1 ? '' : 'en'}. <button id="ue-update-knopf">Ansehen und updaten</button></div>` : '';
  if (n) $('#ue-update-knopf').onclick = () => zumTab('benutzer');
}

// Hinweis auf der Übersicht, wenn ein eigenes Tool oder Plugin älter ist als sein neuestes Release.
// „Ausblenden“ gilt in diesem Browser, bis es wieder etwas Neueres gibt.
async function toolHinweis() {
  const l = (await op('tools.liste', { nurGemeldete: true }).catch(() => [])).filter(t => t.update);
  const stand = l.map(t => `${t.id} ${t.release.version}`).join(', ');
  const zeigen = l.length && localStorage.getItem('toolHinweisAus') !== stand;
  $('#ue-tools').innerHTML = zeigen ? `<div class="ue-hinweis"><span>Neue Version für ${l.map(t => `<b>${esc(t.name)}</b> ${esc(t.release.version)} <span class="hinweis">(du hast ${esc(t.installiert)})</span>`).join(', ')}</span>
    <button id="ue-tools-knopf">Zum Download</button><button id="ue-tools-aus">Ausblenden</button></div>` : '';
  if (!zeigen) return;
  $('#ue-tools-knopf').onclick = () => zumTab('tools');
  $('#ue-tools-aus').onclick = () => { localStorage.setItem('toolHinweisAus', stand); $('#ue-tools').innerHTML = ''; };
}

// ---------- Benutzer (Admin) ----------
async function ladeBenutzer() {
  versuch(ladeUpdate)();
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
    ? [{ name: 'name', label: 'Benutzername (a–z, 0–9, - und _)' }, { name: 'display', label: 'Anzeigename' }, { name: 'password', label: `Passwort (mindestens ${netz.standort === 'internet' ? 12 : 6} Zeichen)`, type: 'password' }, { name: 'admin', label: 'Admin (darf Benutzer verwalten)', type: 'checkbox' }]
    : [{ name: 'display', label: 'Anzeigename' }, { name: 'password', label: 'Neues Passwort (leer = unverändert)', type: 'password' }, { name: 'filesDir', label: 'Dateiordner (relativ zum Hauptordner)' }, { name: 'heimnetz', label: 'Darf Geräte im Heimnetz ansprechen (z. B. Lampen, NAS); Admins immer', type: 'checkbox' }, { name: 'admin', label: 'Admin', type: 'checkbox' }];
  const r = await formDialog(neu ? 'Neuer Benutzer' : `Benutzer ${u.name}`, felder, neu ? { admin: false } : { display: u.display, filesDir: u.filesDir, heimnetz: u.heimnetz, admin: u.admin, password: '' });
  if (!r) return;
  if (neu) await api('POST', 'users', r);
  else {
    if (!r.password) delete r.password;
    await api('PUT', 'users/' + encodeURIComponent(u.name), r);
  }
  ladeBenutzer();
});
$('#benutzer-neu').onclick = () => benutzerBearbeiten(null);

// ---------- Community: Punkte, Zitate (Seite „Befehle“), Discord, Nutzergruppen ----------
let community = null;
const ROLLEN = [[1, 'Alle'], [2, 'VIPs'], [3, 'Moderatoren'], [4, 'Nur Kanal']];
const datum = s => { if (!s) return ''; const d = new Date(s); return isNaN(d) ? '' : d.toLocaleDateString('de-DE'); };
const dauer = min => min >= 60 ? `${Math.floor(min / 60)} Std. ${min % 60} Min.` : `${min} Min.`;
async function ladeCommunity() {
  community = await op('community.config');
  ({ punkte: ladePunkte, discord: ladeDiscord, meldungen: ladeMeldungen, gruppen: ladeGruppen })[teilVon('community')]();
}
async function communitySpeichern(teil, werte) {
  community = await op('community.setConfig', { [teil]: werte });
  toast('Gespeichert');
}

// Punkte
async function ladePunkte() {
  const pc = community.points;
  $('#punkte-info').innerHTML = pc.enabled
    ? `Zuschauer sammeln <b>${esc(pc.name)}</b>${pc.onlyLive ? ' während des Streams' : ''}: ${pc.perMessage} pro Nachricht, ${pc.perInterval} alle ${pc.intervalMinutes} Min. Dabeisein. Chat: <code>${esc(pc.commandPoints)}</code>, <code>${esc(pc.commandTop)}</code>`
    : 'Punkte sind ausgeschaltet. Unter „Einstellungen“ einschalten.';
  if (pc.enabled && community.geldBoniAus) $('#punkte-info').innerHTML += '<br>Für Abos, Bits und Spenden gibt es keine Punkte, solange der Spielautomat eingeschaltet ist.';
  const liste = await op('points.top', { count: 200, sort: $('#punkte-sort').value, search: $('#punkte-suche').value });
  $('#punkte-liste').innerHTML = liste.length ? liste.map((v, i) => `<tr>
      <td>${i + 1}</td><td>${esc(v.display || v.login)}${v.display && v.display.toLowerCase() !== v.login ? ` <small class="hinweis">${esc(v.login)}</small>` : ''}</td>
      <td><b>${v.points}</b></td><td>${dauer(v.minutes)}</td><td>${v.messages}</td><td>${datum(v.lastSeen)}</td>
      <td class="knoepfe" style="margin:0;flex-wrap:nowrap"><button data-pset="${esc(v.login)}" data-p="${v.points}">Ändern</button><button data-pdel="${esc(v.login)}" class="gefahr">✕</button></td></tr>`).join('')
    : '<tr><td colspan="7" class="hinweis">Noch keine Zuschauer. Sie erscheinen, sobald jemand im Chat schreibt.</td></tr>';
  $('#punkte-liste').querySelectorAll('[data-pset]').forEach(b => b.onclick = versuch(async () => {
    const r = await formDialog('Punkte von ' + b.dataset.pset, [{ name: 'amount', type: 'number', label: community.points.name }], { amount: Number(b.dataset.p) });
    if (!r) return;
    await op('points.set', { user: b.dataset.pset, amount: r.amount }); ladePunkte();
  }));
  $('#punkte-liste').querySelectorAll('[data-pdel]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm(b.dataset.pdel + ' aus der Liste löschen?')) return;
    await op('points.delete', { user: b.dataset.pdel }); ladePunkte();
  }));
}
let suchTimer;
$('#punkte-suche').oninput = () => { clearTimeout(suchTimer); suchTimer = setTimeout(versuch(ladePunkte), 250); };
$('#punkte-sort').onchange = versuch(ladePunkte);
$('#punkte-reset').onclick = versuch(async () => {
  if (!confirm('Wirklich die Punkte ALLER Zuschauer auf 0 setzen? Zuschauzeit und Nachrichten bleiben.')) return;
  const n = await op('points.reset'); toast(`${n} Zuschauer zurückgesetzt`); ladePunkte();
});
$('#punkte-geben').onclick = versuch(async () => {
  const r = await formDialog('Punkte geben', [
    { name: 'user', label: 'Zuschauer (Login-Name)' },
    { name: 'amount', type: 'number', label: 'Wie viele (negativ = abziehen)' },
  ], { amount: 100 });
  if (!r || !r.user.trim()) return;
  const v = await op('points.add', { user: r.user, amount: r.amount });
  toast(`${v.display || v.login} hat jetzt ${v.points}`); ladePunkte();
});
$('#punkte-einst').onclick = versuch(async () => {
  community = await op('community.config');
  const pc = community.points, GELD = ['bonusSub', 'bonusGiftSub', 'bonusCheerPer100', 'bonusDonationPerUnit'];
  const r = await formDialog('Punkte: Einstellungen', [
    { name: 'enabled', type: 'checkbox', label: 'Punkte sammeln' },
    { name: 'name', label: 'Name der Punkte (z. B. Punkte, Kekse, Taler)' },
    { name: 'onlyLive', type: 'checkbox', label: 'Nur während des Streams sammeln' },
    { name: 'perMessage', type: 'number', label: 'Punkte pro Chatnachricht' },
    { name: 'messageCooldown', type: 'number', label: 'Sekunden, bis eine Nachricht wieder zählt' },
    { name: 'perInterval', type: 'number', label: 'Punkte fürs Zuschauen' },
    { name: 'intervalMinutes', type: 'number', label: '… alle wie viele Minuten' },
    { name: 'activeMinutes', type: 'number', label: 'Falls Twitch keine Zuschauerliste liefert: als anwesend gilt, wer in den letzten X Minuten geschrieben hat' },
    { name: 'bonusFollow', type: 'number', label: 'Bonus für Follow' },
    { name: 'bonusSub', type: 'number', label: 'Bonus für Abo / Resub' },
    { name: 'bonusGiftSub', type: 'number', label: 'Bonus pro verschenktem Abo' },
    { name: 'bonusCheerPer100', type: 'number', label: 'Bonus pro 100 Bits' },
    { name: 'bonusRaid', type: 'number', label: 'Bonus für Raid (an den Raider)' },
    { name: 'bonusDonationPerUnit', type: 'number', label: 'Bonus pro 1 € Spende (StreamElements, Streamlabs, Ko-fi, PayPal; Spendername muss zum Twitch-Namen passen; 0 = aus)' },
    { name: 'commandPoints', label: 'Chatbefehl für eigene Punkte (leer = aus)' },
    { name: 'replyPoints', label: 'Antwort ({user} {punkte} {name} {platz} {stunden})' },
    { name: 'commandTop', label: 'Chatbefehl für die Bestenliste (leer = aus)' },
    { name: 'topCount', type: 'number', label: 'Plätze in der Bestenliste' },
    { name: 'replyTop', label: 'Antwort ({anzahl} {liste} {name})' },
  ].filter(x => !community.geldBoniAus || !GELD.includes(x.name)), pc);
  if (!r) return;
  await communitySpeichern('points', r); ladePunkte();
});

// Zitate
async function ladeZitate() {
  if (!community) community = await op('community.config');
  const qc = community.quotes;
  $('#zitat-info').innerHTML = qc.enabled
    ? `Chat: <code>${esc(qc.command)}</code> (zufällig), <code>${esc(qc.command)} 5</code>, <code>${esc(qc.command)} Suchwort</code>, <code>${esc(qc.command)} add Text - Person</code>, <code>${esc(qc.command)} del 5</code> (hinzufügen/löschen ab: ${ROLLEN.find(x => x[0] === qc.editRole)?.[1] || '?'})`
    : 'Der Chatbefehl für Zitate ist ausgeschaltet.';
  const q = $('#zitat-suche').value.toLowerCase();
  const liste = (await op('quotes.list')).filter(z => !q || (z.text + ' ' + z.author + ' ' + z.game).toLowerCase().includes(q));
  $('#zitat-liste').innerHTML = liste.length ? liste.map(z => `<tr><td>${z.id}</td><td>${esc(z.text)}</td><td>${esc(z.author)}</td><td>${esc(z.game)}</td><td>${datum(z.created)}</td>
      <td class="knoepfe" style="margin:0;flex-wrap:nowrap"><button data-zed="${z.id}">Ändern</button><button data-zdel="${z.id}" class="gefahr">✕</button></td></tr>`).join('')
    : '<tr><td colspan="6" class="hinweis">Noch keine Zitate.</td></tr>';
  $('#zitat-liste').querySelectorAll('[data-zed]').forEach(b => b.onclick = versuch(async () => {
    const z = liste.find(x => x.id === Number(b.dataset.zed));
    const r = await formDialog('Zitat #' + z.id, ZITAT_FELDER, z);
    if (!r) return;
    await op('quotes.update', { id: z.id, ...r }); ladeZitate();
  }));
  $('#zitat-liste').querySelectorAll('[data-zdel]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Zitat #' + b.dataset.zdel + ' löschen?')) return;
    await op('quotes.delete', { id: Number(b.dataset.zdel) }); ladeZitate();
  }));
}
const ZITAT_FELDER = [
  { name: 'text', type: 'textarea', label: 'Text' },
  { name: 'author', label: 'Wer hat es gesagt? (leer = du)' },
  { name: 'game', label: 'Spiel / Kategorie (optional)' },
];
$('#zitat-suche').oninput = versuch(ladeZitate);
$('#zitat-neu').onclick = versuch(async () => {
  const r = await formDialog('Neues Zitat', ZITAT_FELDER, {});
  if (!r) return;
  const z = await op('quotes.add', r); toast('Zitat #' + z.id + ' gespeichert'); ladeZitate();
});
$('#zitat-einst').onclick = versuch(async () => {
  const r = await formDialog('Zitate: Einstellungen', [
    { name: 'enabled', type: 'checkbox', label: 'Chatbefehl einschalten' },
    { name: 'command', label: 'Chatbefehl' },
    { name: 'editRole', type: 'select', label: 'Wer darf Zitate hinzufügen und löschen?', options: ROLLEN.map(([k, v]) => [String(k), v]) },
    { name: 'cooldown', type: 'number', label: 'Cooldown in Sekunden' },
    { name: 'replyQuote', label: 'Antwort ({id} {text} {autor} {datum} {spiel})' },
    { name: 'replyAdded', label: 'Antwort beim Hinzufügen ({id} {text})' },
  ], { ...community.quotes, editRole: String(community.quotes.editRole) });
  if (!r) return;
  r.editRole = Number(r.editRole);
  await communitySpeichern('quotes', r); ladeZitate();
});

// Discord
function ladeDiscord() {
  const d = community.discord;
  $('#hook-liste').innerHTML = d.webhooks.length ? d.webhooks.map((h, i) => `<tr><td>${esc(h.name)}</td><td><small class="hinweis">${esc(h.url.replace(/\/[^/]{20,}$/, '/…'))}</small></td>
      <td class="knoepfe" style="margin:0;flex-wrap:nowrap"><button data-htest="${i}">Test</button><button data-hed="${i}">Ändern</button><button data-hdel="${i}" class="gefahr">✕</button></td></tr>`).join('')
    : '<tr><td colspan="3" class="hinweis">Noch kein Webhook eingetragen.</td></tr>';
  $('#hook-liste').querySelectorAll('[data-htest]').forEach(b => b.onclick = versuch(async () => {
    await op('discord.send', { webhook: d.webhooks[b.dataset.htest].name, content: 'Test vom Simulat-Streamer ✔' }); toast('Testnachricht gesendet');
  }));
  $('#hook-liste').querySelectorAll('[data-hed]').forEach(b => b.onclick = versuch(() => webhookBearbeiten(Number(b.dataset.hed))));
  $('#hook-liste').querySelectorAll('[data-hdel]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Webhook „' + d.webhooks[b.dataset.hdel].name + '“ entfernen?')) return;
    await communitySpeichern('discord', { webhooks: d.webhooks.filter((_, i) => i !== Number(b.dataset.hdel)) }); ladeDiscord();
  }));
  const f = $('#live-form');
  f.enabled.checked = d.live.enabled;
  f.embed.checked = d.live.embed;
  f.message.value = d.live.message;
  f.endeAendern.checked = d.live.endeAendern;
  f.endeText.value = d.live.endeText;
  f.webhook.innerHTML = '<option value="">(erster Webhook)</option>' + d.webhooks.map(h => `<option ${h.name === d.live.webhook ? 'selected' : ''}>${esc(h.name)}</option>`).join('');
  ladeBot();
}
let botDaten = null;
async function ladeBot() {
  const b = botDaten = await op('discordBot.status');
  const st = $('#bot-status');
  st.textContent = !b.enabled ? 'Bot ist ausgeschaltet.' : !b.hasToken ? 'Token fehlt.' : (b.connected ? '✓ ' : '') + (b.info || '')
    + (b.connected && !b.guilds.length ? ' · noch auf keinem Server: „Bot einladen“ drücken' : '')
    + (b.ohneInhalt ? ' · ohne Nachrichtentext und Mitglieder (Intents im Developer Portal einschalten, dann hier neu speichern)' : '');
  st.className = b.connected && !b.ohneInhalt ? 'ok' : 'hinweis';
  const f = $('#bot-form');
  f.enabled.checked = b.enabled;
  f.ohneBots.checked = b.ohneBots;
  f.token.value = '';
  const gs = b.guilds || [];
  f.guildId.innerHTML = '<option value="">' + (gs.length ? '(erster Server des Bots)' : '(Bot ist noch auf keinem Server)') + '</option>'
    + gs.map(g => `<option value="${esc(g.id)}" ${g.id === b.guildIdSetting ? 'selected' : ''}>${esc(g.name || g.id)}</option>`).join('');
  $('#bot-befehle').innerHTML = b.befehle.length ? b.befehle.map((x, i) => `<tr><td><code>/${esc(x.name)}</code>${x.eingabe ? ' <small class="hinweis">+ Eingabe</small>' : ''}</td><td>${esc(x.beschreibung)}</td><td>${esc(x.antwort || '✓')}</td>
      <td class="knoepfe" style="margin:0;flex-wrap:nowrap"><button data-bed="${i}">Ändern</button><button data-bdel="${i}" class="gefahr">✕</button></td></tr>`).join('')
    : '<tr><td colspan="4" class="hinweis">Noch keine Slash-Befehle.</td></tr>';
  $('#bot-befehle').querySelectorAll('[data-bed]').forEach(x => x.onclick = versuch(() => botBefehl(Number(x.dataset.bed))));
  $('#bot-befehle').querySelectorAll('[data-bdel]').forEach(x => x.onclick = versuch(async () => {
    if (!confirm('Slash-Befehl /' + b.befehle[x.dataset.bdel].name + ' entfernen?')) return;
    await botBefehleSpeichern(b.befehle.filter((_, i) => i !== Number(x.dataset.bdel)));
  }));
}
async function botBefehleSpeichern(befehle) {
  const r = await op('discordBot.configure', { befehle });
  toast(r.hinweis || 'Gespeichert');
  ladeBot();
}
async function botBefehl(i) {
  const l = [...botDaten.befehle];
  const r = await formDialog(i === null ? 'Slash-Befehl hinzufügen' : 'Slash-Befehl ändern', [
    { name: 'name', label: 'Befehl (klein, ohne Leerzeichen, z. B. „clip“)' },
    { name: 'beschreibung', label: 'Beschreibung (zeigt Discord bei der Eingabe)' },
    { name: 'antwort', label: 'Antwort ({user} {eingabe}), leer = ✓' },
    { name: 'eingabe', type: 'checkbox', label: 'Mit Textfeld „eingabe“' },
  ], i === null ? { name: '', beschreibung: '', antwort: '', eingabe: false } : l[i]);
  if (!r) return;
  const name = r.name.trim().replace(/^\//, '').toLowerCase().replace(/\s+/g, '-');
  if (!/^[\p{L}\p{N}_-]{1,32}$/u.test(name)) throw new Error('Befehlsname: 1–32 Zeichen, nur Buchstaben, Zahlen, - und _');
  const x = { name, beschreibung: r.beschreibung.trim(), antwort: r.antwort, eingabe: !!r.eingabe };
  if (i === null) l.push(x); else l[i] = x;
  await botBefehleSpeichern(l);
}
$('#bot-befehl-neu').onclick = versuch(() => botBefehl(null));
$('#bot-form').onsubmit = versuch(async e => {
  e.preventDefault();
  const f = e.target, w = { enabled: f.enabled.checked, guildId: f.guildId.value, ohneBots: f.ohneBots.checked };
  if (f.token.value.trim()) w.token = f.token.value.trim();
  await op('discordBot.configure', w);
  toast('Gespeichert, Bot verbindet sich …');
  ladeBot();
  setTimeout(() => { if ($('#bot-form').offsetParent) ladeBot(); }, 4000);
});
$('#bot-einladen').onclick = versuch(async () => {
  const r = await op('discordBot.invite');
  window.open(r.url, '_blank', 'noopener');
});
async function webhookBearbeiten(i) {
  const hooks = [...community.discord.webhooks];
  const r = await formDialog(i === null ? 'Webhook hinzufügen' : 'Webhook ändern', [
    { name: 'name', label: 'Name (frei wählbar, z. B. „Ankündigungen“)' },
    { name: 'url', label: 'Webhook-URL aus Discord', placeholder: 'https://discord.com/api/webhooks/…' },
  ], i === null ? { name: hooks.length ? '' : 'Ankündigungen' } : hooks[i]);
  if (!r) return;
  if (!r.name.trim() || !/^https:\/\/(\w+\.)?discord(app)?\.com\/api\/webhooks\//.test(r.url.trim())) throw new Error('Bitte Name und eine Discord-Webhook-URL angeben');
  const h = { name: r.name.trim(), url: r.url.trim() };
  if (i === null) hooks.push(h); else hooks[i] = h;
  await communitySpeichern('discord', { webhooks: hooks }); ladeDiscord();
}
$('#hook-neu').onclick = versuch(() => webhookBearbeiten(null));
$('#live-form').onsubmit = versuch(async e => {
  e.preventDefault();
  const f = e.target;
  await communitySpeichern('discord', { live: { enabled: f.enabled.checked, embed: f.embed.checked, message: f.message.value, webhook: f.webhook.value,
    endeAendern: f.endeAendern.checked, endeText: f.endeText.value } });
});
$('#live-ende-test').onclick = versuch(async () => {
  await op('discord.testLiveEnde'); toast('Live-Meldung geändert');
});
$('#live-test').onclick = versuch(async () => {
  if (!community.discord.webhooks.length) throw new Error('Zuerst einen Webhook hinzufügen');
  await op('discord.testLive'); toast('Live-Meldung gesendet');
});

// Meldungen
let meldDaten = { vorlagen: [], geplant: [], verlauf: [] }, meldZiele = [];
const meldKurz = m => esc((m.text || m.titel || m.beschreibung || '(nur Bild)').slice(0, 120));
const zielName = id => { const z = meldZiele.find(x => x.id === id); return z ? `${z.plattform} ${z.name}` : id; };
function meldWerte() {
  const f = $('#meld-form');
  const meldung = { text: f.text.value, titel: f.titel.value, beschreibung: f.beschreibung.value, link: f.link.value, bild: f.bild.value, datei: f.datei.value,
    farbe: (f.titel.value || f.beschreibung.value || f.bild.value) ? f.farbe.value : '' };
  const ziele = [...document.querySelectorAll('#meld-ziele input:checked')].map(x => x.value);
  return { meldung, ziele };
}
function meldSetzen(meldung, ziele) {
  const f = $('#meld-form'), m = meldung || {};
  for (const k of ['text', 'titel', 'beschreibung', 'link', 'bild', 'datei']) f[k].value = m[k] || '';
  f.farbe.value = m.farbe || '#9146ff';
  f.querySelector('details').open = !!(m.titel || m.beschreibung || m.bild);
  if (ziele) document.querySelectorAll('#meld-ziele input').forEach(x => x.checked = ziele.includes(x.value));
  meldVorschau();
}
function meldVorschau() {
  const { meldung: m } = meldWerte();
  const karte = m.titel || m.beschreibung || m.bild;
  const text = karte || !m.link ? m.text : (m.text + '\n' + m.link).trim();
  const dateiUrl = m.datei ? overlayBasis() + pfadUrl(m.datei) : '';
  $('#meld-datei-name').textContent = m.datei ? m.datei.split('/').pop() : 'kein Bild (höchstens 10 MB)';
  $('#meld-datei-weg').hidden = !m.datei;
  // Karte ohne eigenes Bild zeigt das hochgeladene Bild darin, sonst steht es unter dem Text
  const imKarte = dateiUrl && karte && !m.bild;
  $('#meld-vorschau').innerHTML = !(text || karte || dateiUrl) ? '<p class="hinweis">Noch leer.</p>' : `
    ${text ? `<div class="mv-text">${esc(text)}</div>` : ''}
    ${karte ? `<div class="mv-karte" style="border-color:${esc(m.farbe || '#9146ff')}">
      ${m.titel ? `<div class="mv-titel">${m.link ? `<a href="${esc(m.link)}" target="_blank" rel="noopener">${esc(m.titel)}</a>` : esc(m.titel)}</div>` : ''}
      ${m.beschreibung ? `<div class="mv-beschr">${esc(m.beschreibung)}</div>` : ''}
      ${/^https:\/\//.test(m.bild) ? `<img src="${esc(m.bild)}" alt="">` : m.bild ? '<p class="hinweis">Bild-Adresse muss mit https:// beginnen</p>' : ''}
      ${imKarte ? `<img src="${esc(dateiUrl)}" alt="">` : ''}
    </div>` : ''}
    ${dateiUrl && !imKarte ? `<img class="mv-anhang" src="${esc(dateiUrl)}" alt="">` : ''}`;
}
async function ladeMeldungen() {
  const vorher = meldWerte().ziele;
  [meldDaten, meldZiele] = await Promise.all([op('meldungen.get'), op('meldungen.ziele')]);
  const zz = $('#meld-ziele');
  const gruppen = {};
  for (const z of meldZiele) (gruppen[`${z.plattform} (${z.art})`] ||= []).push(z);
  zz.innerHTML = meldZiele.length ? Object.entries(gruppen).map(([g, l]) => `<div class="meld-gruppe"><span class="hinweis">${esc(g)}</span>${l.map(z =>
    `<label><input type="checkbox" value="${esc(z.id)}" ${vorher.includes(z.id) ? 'checked' : ''}> ${esc(z.name)}</label>`).join('')}</div>`).join('')
    : '<p class="hinweis">Noch kein Ziel: unter Community → Discord einen Webhook eintragen oder den Bot verbinden.</p>';
  const f = $('#meld-form');
  f.vorlage.innerHTML = '<option value="">(keine Vorlage)</option>' + meldDaten.vorlagen.map(v => `<option value="${esc(v.id)}">${esc(v.name)}</option>`).join('');
  $('#meld-geplant').innerHTML = meldDaten.geplant.length ? meldDaten.geplant.map(g => `<tr><td>${esc(zeitText(g.zeit))}</td><td>${meldKurz(g.meldung)}</td>
      <td>${g.ziele.map(z => esc(zielName(z))).join(', ')}</td><td class="knoepfe" style="margin:0;flex-wrap:nowrap"><button data-gdel="${esc(g.id)}" class="gefahr">✕</button></td></tr>`).join('')
    : '<tr><td colspan="4" class="hinweis">Nichts geplant.</td></tr>';
  $('#meld-geplant').querySelectorAll('[data-gdel]').forEach(b => b.onclick = versuch(async () => {
    if (!confirm('Geplante Meldung löschen?')) return;
    await op('meldungen.geplantLoeschen', { id: b.dataset.gdel }); ladeMeldungen();
  }));
  $('#meld-verlauf').innerHTML = meldDaten.verlauf.length ? meldDaten.verlauf.map((g, i) => `<tr><td>${esc(zeitText(g.zeit))}${g.geplant ? ' <small class="hinweis">geplant</small>' : ''}</td><td>${meldKurz(g.meldung)}</td>
      <td>${g.ergebnisse.map(r => `<span class="${r.ok ? 'ok' : 'fehler'}" title="${esc(r.fehler || '')}">${r.ok ? '✓' : '✕'} ${esc(r.name)}</span>`).join('<br>')}</td>
      <td class="knoepfe" style="margin:0;flex-wrap:nowrap"><button data-wieder="${i}">Wieder verwenden</button></td></tr>`).join('')
    : '<tr><td colspan="4" class="hinweis">Noch nichts gesendet.</td></tr>';
  $('#meld-verlauf').querySelectorAll('[data-wieder]').forEach(b => b.onclick = () => {
    const g = meldDaten.verlauf[b.dataset.wieder];
    meldSetzen(g.meldung, g.ergebnisse.map(r => r.ziel)); window.scrollTo({ top: 0, behavior: 'smooth' });
  });
  meldVorschau();
}
$('#meld-form').oninput = e => { if (e.target.name !== 'vorlage') meldVorschau(); };
$('#meld-form').vorlage.onchange = e => {
  const v = meldDaten.vorlagen.find(x => x.id === e.target.value);
  if (v) meldSetzen(v.meldung, v.ziele);
};
$('#meld-form').onsubmit = versuch(async e => {
  e.preventDefault();
  const w = meldWerte();
  const r = await op('meldungen.senden', w);
  const fehler = r.ergebnisse.filter(x => !x.ok);
  if (fehler.length) toast('Nicht gesendet an: ' + fehler.map(x => `${x.name} (${x.fehler})`).join(', '), true);
  else toast(`Gesendet an ${r.ergebnisse.length} Ziel${r.ergebnisse.length === 1 ? '' : 'e'}`);
  ladeMeldungen();
});
$('#meld-planen').onclick = versuch(async () => {
  const f = $('#meld-form');
  if (!f.zeit.value) throw new Error('Bitte daneben Datum und Uhrzeit wählen');
  await op('meldungen.planen', { ...meldWerte(), zeit: new Date(f.zeit.value).toISOString() });
  toast('Geplant für ' + zeitText(new Date(f.zeit.value).toISOString())); f.zeit.value = ''; ladeMeldungen();
});
$('#meld-vorlage').onclick = versuch(async () => {
  const f = $('#meld-form');
  const alt = meldDaten.vorlagen.find(x => x.id === f.vorlage.value);
  const name = prompt('Name der Vorlage (gleicher Name überschreibt):', alt ? alt.name : '');
  if (!name || !name.trim()) return;
  const gleich = meldDaten.vorlagen.find(x => x.name.toLowerCase() === name.trim().toLowerCase());
  await op('meldungen.vorlageSpeichern', { id: gleich ? gleich.id : '', name: name.trim(), ...meldWerte() });
  toast('Vorlage gespeichert'); ladeMeldungen();
});
$('#meld-datei').onchange = versuch(async e => {
  const d = e.target.files[0]; e.target.value = '';
  if (!d) return;
  if (d.size > 10 * 1024 * 1024) throw new Error('Das Bild ist größer als 10 MB, das nimmt Discord nicht an');
  const name = d.name.toLowerCase().replace(/[^a-z0-9._-]+/g, '-').replace(/^-+|-+$/g, '') || 'bild.png';
  const pfad = `meldungen/${new Date().toISOString().slice(0, 10)}-${Date.now().toString(36)}-${name}`;
  await dateiSchreiben(pfad, d);
  $('#meld-form').datei.value = pfad;
  meldVorschau(); toast('Bild hochgeladen');
});
$('#meld-datei-weg').onclick = () => { $('#meld-form').datei.value = ''; meldVorschau(); };
$('#meld-leeren').onclick = () => { $('#meld-form').vorlage.value = ''; meldSetzen({}, null); };
$('#meld-verlauf-leeren').onclick = versuch(async () => {
  if (!confirm('Verlauf leeren?')) return;
  await op('meldungen.verlaufLeeren'); ladeMeldungen();
});

// Nutzergruppen
let aktuelleGruppe = null;
async function ladeGruppen() {
  const gruppen = await op('groups.list');
  if (aktuelleGruppe && !gruppen.some(g => g.name === aktuelleGruppe)) gruppen.push({ name: aktuelleGruppe, count: 0 });
  $('#gruppe-liste').innerHTML = gruppen.length ? gruppen.map(g => `<li data-g="${esc(g.name)}" class="${g.name === aktuelleGruppe ? 'aktiv' : ''}"><span>${esc(g.name)}</span><span class="hinweis">${g.count}</span></li>`).join('')
    : '<li class="hinweis">Noch keine Gruppen</li>';
  $('#gruppe-liste').querySelectorAll('[data-g]').forEach(li => li.onclick = versuch(() => { aktuelleGruppe = li.dataset.g; ladeGruppen(); }));
  const box = $('#gruppe-inhalt');
  if (!aktuelleGruppe) { box.className = 'editor leer'; box.innerHTML = '<p>Links eine Gruppe auswählen oder eine neue anlegen.</p>'; return; }
  const mitglieder = await op('groups.members', { group: aktuelleGruppe });
  box.className = 'editor';
  box.innerHTML = `<h2>${esc(aktuelleGruppe)}</h2>
    <form id="gruppe-add" class="knoepfe"><div class="zs-feld"><input name="user" autocomplete="off" placeholder="Zuschauer suchen oder Login eintippen (mehrere mit Komma)"><ul class="zs-liste" hidden></ul></div><button class="primaer">Hinzufügen</button>
      <button type="button" id="gruppe-del" class="gefahr">Gruppe löschen</button></form>
    <ul class="liste">${mitglieder.map(m => `<li><span>${esc(m)}</span><button data-mdel="${esc(m)}" class="gefahr">✕</button></li>`).join('') || '<li class="hinweis">Noch niemand in dieser Gruppe</li>'}</ul>`;
  zuschauerSuche($('#gruppe-add [name=user]'), mitglieder, versuch(async login => {
    await op('groups.add', { group: aktuelleGruppe, user: login });
    toast(`${login} ist jetzt in „${aktuelleGruppe}“`);
    ladeGruppen();
  }));
  $('#gruppe-add').onsubmit = versuch(async e => {
    e.preventDefault();
    for (const u of e.target.user.value.split(/[,\s]+/).filter(Boolean)) await op('groups.add', { group: aktuelleGruppe, user: u });
    ladeGruppen();
  });
  $('#gruppe-del').onclick = versuch(async () => {
    if (!confirm('Gruppe „' + aktuelleGruppe + '“ mit allen Mitgliedern löschen?')) return;
    await op('groups.delete', { group: aktuelleGruppe }); aktuelleGruppe = null; ladeGruppen();
  });
  box.querySelectorAll('[data-mdel]').forEach(b => b.onclick = versuch(async () => {
    await op('groups.remove', { group: aktuelleGruppe, user: b.dataset.mdel }); ladeGruppen();
  }));
}
// Auswahlliste mit Suche über die Zuschauer, die der Server schon kennt (aus dem Chat)
function zuschauerSuche(inp, ausser, waehle) {
  const liste = inp.parentElement.querySelector('.zs-liste');
  const schon = new Set((ausser || []).map(x => String(x).toLowerCase()));
  let treffer = [], aktiv = -1, timer, lauf = 0;
  const zeige = () => {
    liste.hidden = !treffer.length;
    liste.innerHTML = treffer.map((v, i) => `<li data-i="${i}" class="${i === aktiv ? 'aktiv' : ''}"><span>${esc(v.display || v.login)}${v.display && v.display.toLowerCase() !== v.login ? ` <small class="hinweis">${esc(v.login)}</small>` : ''}</span><small class="hinweis">${v.lastSeen ? 'zuletzt ' + datum(v.lastSeen) : ''}</small></li>`).join('');
    liste.querySelectorAll('li').forEach(li => li.onmousedown = ev => { ev.preventDefault(); nimm(treffer[Number(li.dataset.i)]); });
  };
  const nimm = v => { if (!v) return; inp.value = ''; treffer = []; zeige(); waehle(v.login); };
  const suche = async () => {
    const q = inp.value.split(',').pop().trim();
    const n = ++lauf;
    const r = await op('points.top', { count: 30, sort: 'last_seen', search: q }).catch(() => []);
    if (n !== lauf) return;
    treffer = r.filter(v => !schon.has(String(v.login).toLowerCase())).slice(0, 12);
    aktiv = treffer.length ? 0 : -1;
    if (!treffer.length && q && document.activeElement === inp) {
      liste.hidden = false;
      liste.innerHTML = '<li class="hinweis leer">Kein bekannter Zuschauer. Mit Enter trotzdem hinzufügen.</li>';
      return;
    }
    zeige();
  };
  inp.oninput = () => { clearTimeout(timer); timer = setTimeout(suche, 150); };
  inp.onfocus = suche;
  inp.onblur = () => setTimeout(() => { liste.hidden = true; }, 150);
  inp.onkeydown = ev => {
    if (liste.hidden || !treffer.length) return;
    if (ev.key === 'ArrowDown') { ev.preventDefault(); aktiv = (aktiv + 1) % treffer.length; zeige(); }
    else if (ev.key === 'ArrowUp') { ev.preventDefault(); aktiv = (aktiv - 1 + treffer.length) % treffer.length; zeige(); }
    else if (ev.key === 'Enter' && aktiv >= 0 && !inp.value.includes(',')) { ev.preventDefault(); nimm(treffer[aktiv]); }
    else if (ev.key === 'Escape') { liste.hidden = true; }
  };
}

$('#gruppe-neu').onclick = versuch(async () => {
  const r = await formDialog('Neue Gruppe', [{ name: 'name', label: 'Name der Gruppe (z. B. Stammzuschauer)' }], {});
  if (!r || !r.name.trim()) return;
  aktuelleGruppe = r.name.trim(); ladeGruppen();
});

// ---------- Stream Together ----------
const ST_REGELN = [
  ['anzeigen', 'Im Chat anzeigen', 'Im Chat-Overlay, im OBS-Dock und im Dashboard. Hinter dem Namen steht der Kanal.'],
  ['befehle', 'Befehle benutzen', 'Eigene Befehle, Community, Soundboard, Alerts und Offline-Tools. Rechte wie VIP oder Moderator gelten nur, wenn jemand sie in deinem Kanal hat.'],
  ['punkte', 'Punkte sammeln', 'Punkte und Nachrichten im Tab Community.'],
  ['begruessen', 'Begrüßt werden', 'Alles mit dem Trigger „Erste Nachricht im Stream“, z. B. Shoutouts und VIP-Begrüßung.'],
  ['ausloeser', 'Actions und Maskottchen auslösen', 'Gilt für normale Nachrichten, die kein Befehl sind.'],
  ['zaehlen', 'In Zahlen und Abspann aufnehmen', 'Zähler, Auswertung und die Liste der Chatter im Abspann.'],
  ['schutz', 'Vom Chat-Schutz prüfen lassen', 'Fremde Nachrichten werden nur gelöscht, und nur in deinem Chat. Hinweise und Timeouts gibt es dafür nicht.'],
];
async function ladeTogether() {
  const [regeln, tw] = await Promise.all([op('chat.gemeinsam'), op('twitch.status')]);
  $('#st-stand').textContent = !tw?.eventsub ? 'Twitch ist nicht verbunden.'
    : !tw.gemeinsam ? 'Gerade ist dein Chat nicht mit anderen verbunden.'
    : tw.gemeinsam.length ? `Gerade verbunden mit: ${tw.gemeinsam.join(', ')}` : 'Gerade ist dein Chat mit anderen verbunden.';
  $('#st-regeln').innerHTML = ST_REGELN.map(([id, name, text]) => `<label class="st-regel">
    <span class="schalter"><input type="checkbox" data-regel="${id}" ${regeln[id] ? 'checked' : ''}><i></i></span>
    <span><b>${esc(name)}</b><small>${esc(text)}</small></span></label>`).join('');
  $('#st-regeln').querySelectorAll('input').forEach(x => x.onchange = versuch(async () => {
    try { await op('chat.gemeinsamEinstellen', { [x.dataset.regel]: x.checked }); } catch (e) { x.checked = !x.checked; throw e; }
    toast('Gespeichert');
  }));
}
$('#st-test').onsubmit = versuch(async e => {
  e.preventDefault();
  const text = e.target.elements.text.value.trim();
  if (!text) return;
  await op('twitch.testEvent', { type: 'chat', user: 'Testzuschauer', recipient: text, chatVon: 'Mitstreamer' });
  toast('Testnachricht ausgelöst');
});

const befehleTeil = () => ({ zitate: ladeZitate, panel: ladeBefehlePanel, together: ladeTogether }[teilVon('befehle')] || ladeBefehle)();
const teilLaden = { obs: () => ladeObs(), befehle: befehleTeil, log: ladeLog, community: ladeCommunity };
const laden = { obs: () => ladeObs(), log: ladeLog, tools: () => { dnReiter().catch(() => {}); return ladeTools(false); }, overlays: ladeOverlays, benutzer: ladeBenutzer, uebersicht: ladeStatus, dashboard: () => ladeDashboard(), dienste: () => ladeDienste(), aktivitaeten: () => ladeAktivitaeten(), auswertung: () => ladeAuswertung(), vorlesen: () => ladeVorlesen(), streamplan: () => ladeStreamplan(), actions: ladeActions, befehle: befehleTeil, kanalpunkte: ladeKanalpunkte, soundboard: ladeSoundboard, checkliste: () => Startcheck.zeigen(), multistream: ladeMultistream, timer: ladeTimer, community: ladeCommunity, globals: ladeGlobals, schutz: () => ladeSchutz(), offline: () => ladeOffline(), hilfe: async () => { await ladeStatus(); await Wiki.laden(); }, ueber: () => ladeUeber() };

// Der Tab aus der Adresse braucht Konto und Status, darum erst danach öffnen
umziehen();
const start = location.hash.slice(1).split('/')[0];
versuch(async () => { await ladeIch(); await ladeStatus(); })().then(() => {
  const b = tabKnopf(start || 'uebersicht') || tabKnopf('uebersicht');
  (b.hidden ? tabKnopf('uebersicht') : b).click();
  versuch(asPruefen)();
});
startLog();
setInterval(() => { if ($('#uebersicht').classList.contains('aktiv')) ladeStatus().catch(() => {}); }, 15000);
