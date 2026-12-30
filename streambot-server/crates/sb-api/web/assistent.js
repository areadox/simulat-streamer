// Einrichtungs-Assistent: führt nach der Installation durch Twitch, OBS, Overlays und weitere Dienste.
// - startet von selbst, solange auf dem Konto noch nichts eingerichtet ist, später über die Übersicht
// - der Stand liegt in der Variable __einrichtung ({offen, fertig, schritt}); so geht es nach dem
//   Neuladen (Sprache umgestellt, Programm neu gestartet) am selben Schritt weiter
// Wird vor app.js geladen: hier oben nichts ausführen, was app.js braucht.
'use strict';

const AS_STAND = '__einrichtung';
const AS_QUELLE = 'Simulat-Streamer Overlays';
// Was für den Anfang angekreuzt ist
const AS_EMPFOHLEN = ['alert-overlay', 'chat-overlay', 'shoutout-overlay'];

const asLesen = async () => (await api('GET', 'globals?persisted=true'))[AS_STAND];
const asMerken = value => api('PUT', 'globals/' + AS_STAND, { value, persisted: true });

// Nach dem Laden der Seite: neu beginnen, weitermachen oder in der Übersicht daran erinnern
async function asPruefen() {
  const s = await asLesen();
  if (s) return s.offen ? asStarten() : asHinweis(s);
  const m = status.modules, tw = m.twitch || {}, o = m.obs || {};
  if (tw.broadcaster || tw.bot || o.enabled) return;
  const [pakete, aktionen] = await Promise.all([api('GET', 'overlays'), api('GET', 'actions')]);
  if (!aktionen.length && !pakete.some(p => p.installed)) await asStarten(true);
}

function asHinweis(s) {
  const box = $('#ue-assistent');
  box.innerHTML = s && !s.offen && !s.fertig
    ? '<div class="ue-hinweis">Die Einrichtung ist noch nicht abgeschlossen. <button class="primaer" data-weiter>Fortsetzen</button><button data-weg>Nicht mehr zeigen</button></div>' : '';
  if (!box.innerHTML) return;
  box.querySelector('[data-weiter]').onclick = versuch(() => asStarten());
  box.querySelector('[data-weg]').onclick = versuch(async () => {
    await asMerken({ ...s, fertig: true });
    box.innerHTML = '';
  });
}

let asOffen = false;
async function asStarten(neu) {
  if (asOffen) return;
  asOffen = true;
  try { await asDialog(neu); } finally { asOffen = false; }
}

async function asDialog(neu) {
  if (!ich) await ladeIch();
  status = await api('GET', 'status');
  const alt = await asLesen();
  // Von Hand gestartet gilt die Einrichtung als erledigt, dann erinnert die Übersicht nicht daran
  let fertig = alt ? !!alt.fertig : !neu;
  // Unterbrochen geht es dort weiter, sonst von vorn
  let nr = alt && (alt.offen || !alt.fertig) ? Number(alt.schritt) || 0 : 0;

  const dlg = document.createElement('dialog');
  dlg.className = 'as-dialog';
  dlg.setAttribute('aria-labelledby', 'as-titel');
  dlg.innerHTML = `<ol class="as-leiste">${AS_SCHRITTE.map((s, i) => `<li><button data-zu-schritt="${i}">${esc(s.name)}</button></li>`).join('')}</ol>
    <h2 id="as-titel" tabindex="-1"></h2>
    <div class="as-inhalt"></div>
    <div class="as-fuss"><button data-spaeter>Später weitermachen</button><span></span><button data-zurueck>Zurück</button><button class="primaer" data-vor></button></div>`;
  document.body.appendChild(dlg);
  const q = s => dlg.querySelector(s);
  nr = Math.max(0, Math.min(AS_SCHRITTE.length - 1, nr));
  const merken = offen => asMerken({ offen, fertig, schritt: nr });

  // Knopftext: solange im Schritt nichts eingerichtet ist, heißt weitergehen überspringen
  const knopf = () => {
    const s = AS_SCHRITTE[nr];
    const offen = s.erledigt && !s.erledigt();
    q('[data-vor]').classList.toggle('primaer', !offen);
    q('[data-vor]').textContent = nr === 0 ? 'Einrichtung starten' : nr === AS_SCHRITTE.length - 1 ? 'Fertig' : offen ? 'Überspringen' : 'Weiter';
    dlg.querySelectorAll('.as-leiste li').forEach((li, i) => {
      li.className = i === nr ? 'aktiv' : AS_SCHRITTE[i].erledigt && AS_SCHRITTE[i].erledigt() ? 'da' : '';
      li.firstElementChild.toggleAttribute('aria-current', i === nr);
    });
  };
  const zeichnen = async () => {
    const s = AS_SCHRITTE[nr], box = document.createElement('div');
    box.className = 'as-inhalt';
    q('.as-inhalt').replaceWith(box);
    q('#as-titel').textContent = s.titel;
    q('[data-zurueck]').hidden = nr === 0;
    q('[data-spaeter]').hidden = nr === AS_SCHRITTE.length - 1;
    knopf();
    await s.zeigen(box, { knopf, merken, schliessen: () => dlg.close() });
    knopf();
  };
  const gehe = versuch(async n => {
    nr = n;
    await merken(true);
    await zeichnen();
    dlg.scrollTop = 0;
    q('#as-titel').focus();
  });
  dlg.querySelectorAll('[data-zu-schritt]').forEach(b => b.onclick = () => gehe(Number(b.dataset.zuSchritt)));
  q('[data-zurueck]').onclick = () => gehe(nr - 1);
  q('[data-spaeter]').onclick = () => dlg.close();
  q('[data-vor]').onclick = () => {
    if (nr < AS_SCHRITTE.length - 1) return gehe(nr + 1);
    fertig = true;
    dlg.close();
  };
  // Links in die Hilfe führen aus dem Assistenten heraus, sonst verdeckt er die Seite
  dlg.addEventListener('click', ev => { if (ev.target.closest('a[href^="#"]')) dlg.close(); });

  // Stand der Verbindungen laufend auffrischen; Eingaben bleiben stehen
  const takt = setInterval(async () => {
    if (!AS_SCHRITTE[nr].auffrischen) return;
    const neuerStand = await api('GET', 'status').catch(() => null);
    if (!neuerStand || !dlg.open) return;
    status = neuerStand;
    if (AS_SCHRITTE[nr].auffrischen) AS_SCHRITTE[nr].auffrischen(q('.as-inhalt'));
    knopf();
  }, 2000);

  await merken(true);
  asHinweis(null);
  dlg.showModal();
  await versuch(zeichnen)();
  q('#as-titel').focus();
  await new Promise(zu => dlg.addEventListener('close', ev => { if (ev.target === dlg) zu(); }));
  clearInterval(takt);
  dlg.remove();
  await merken(false);
  asHinweis({ offen: false, fertig, schritt: nr });
  const tab = document.querySelector('.tab.aktiv');
  if (tab && laden[tab.id]) await laden[tab.id]();
}

// ---------- Schritte ----------
const asModul = name => (status.modules || {})[name] || {};
// nur neu schreiben, wenn sich etwas geändert hat: Fokus und Mausziel bleiben
function asSetzen(el, html) {
  if (el.dataset.stand === html) return false;
  el.dataset.stand = html;
  el.innerHTML = html;
  return true;
}
const asStandZeile = (art, text) => `<p class="as-stand ${art}"><span class="punkt ${art === 'gut' ? 'an' : art === 'schlecht' ? '' : 'aus'}"></span><span>${text}</span></p>`;

const AS_SCHRITTE = [
  { name: 'Start', titel: 'Willkommen beim Simulat-Streamer', zeigen: asStart },
  { name: 'Twitch', titel: 'Mit Twitch verbinden', erledigt: () => !!asModul('twitch').broadcaster, zeigen: asTwitch, auffrischen: asTwitchStand },
  { name: 'OBS', titel: 'Mit OBS verbinden', erledigt: () => !!asModul('obs').connected, zeigen: asObs, auffrischen: asObsStand },
  { name: 'Overlays', titel: 'Overlays aussuchen', erledigt: () => asPakete.some(p => p.installed), zeigen: asOverlays },
  { name: 'Weiteres', titel: 'Weitere Dienste', zeigen: asWeiteres },
  { name: 'Fertig', titel: 'So weit bist du', zeigen: asFertig },
];

async function asStart(box, { merken }) {
  box.innerHTML = `<p>In ein paar Minuten ist alles verbunden. Du brauchst dafür:</p>
    <ul><li>dein Twitch-Konto</li><li>OBS, am besten schon geöffnet</li></ul>
    <p>Jeden Schritt kannst du überspringen und später nachholen. Den Assistenten startest du jederzeit wieder in der <b>Übersicht</b>.</p>
    <div class="formular"><label>Sprache / Language <select data-sprache><option value="de">Deutsch</option><option value="en">English</option></select></label></div>
    <p class="hinweis">Du hast schon eine Sicherung von einem anderen Simulat-Streamer? <button class="klein" data-import>Sicherung einspielen</button></p>`;
  const s = box.querySelector('[data-sprache]');
  s.value = document.documentElement.lang === 'en' ? 'en' : 'de';
  s.onchange = versuch(async () => {
    await merken(true);
    $('#sprachwahl').value = s.value;
    $('#sprachwahl').onchange({ target: s });
  });
  box.querySelector('[data-import]').onclick = () => $('#import-datei').click();
}

async function asTwitch(box) {
  box.innerHTML = `<p>Damit kommen Follows, Subs, Bits, Raids und der Chat beim Server an, und er kann im Chat schreiben.</p><div data-stand-twitch></div>`;
  asTwitchStand(box);
}
function asTwitchStand(box) {
  const el = box.querySelector('[data-stand-twitch]');
  if (!el) return;
  const tw = asModul('twitch'), p = tw.pendingLogin;
  if (!tw.configured) {
    const neu = asSetzen(el, netz.programm
      ? '<p>Einmalig fehlt noch die Client-ID deiner Twitch-Anwendung.</p><div class="knoepfe"><button class="primaer" data-client>Client-ID eintragen</button><a class="knopf" href="#hilfe/twitch">Anleitung</a></div>'
      : '<p>Auf dem Server fehlt noch die Client-ID deiner Twitch-Anwendung. Trage sie in der Datei <code>.env</code> bei <code>TWITCH_CLIENT_ID</code> ein und starte den Server neu.</p><div class="knoepfe"><a class="knopf" href="#hilfe/twitch">Anleitung</a></div>');
    if (neu && netz.programm) el.querySelector('[data-client]').onclick = versuch(twitchClientId);
    return;
  }
  const code = p ? `<div class="as-code"><p>Öffne <a href="${esc(p.verificationUri)}" target="_blank" rel="noopener">Twitch</a> und gib dort diesen Code ein. ${p.role === 'bot' ? 'Melde dich dabei mit dem <b>Bot-Konto</b> an, am besten in einem privaten Browserfenster.' : 'Melde dich dabei mit deinem <b>Kanal</b> an.'}</p>
    <div class="code-box">${esc(p.userCode)}</div><p class="hinweis">Diese Seite merkt von selbst, wenn es geklappt hat.</p></div>` : '';
  const kanal = tw.broadcaster ? asStandZeile('gut', `Verbunden mit dem Kanal <b>${esc(tw.broadcaster.name)}</b>`)
    : p ? '' : '<div class="knoepfe"><button class="primaer" data-anmelden="broadcaster">Mit Twitch anmelden</button></div>';
  const bot = !tw.broadcaster ? '' : tw.bot ? asStandZeile('gut', `Im Chat schreibt <b>${esc(tw.bot.name)}</b>`)
    : p ? '' : '<p>Soll im Chat ein eigenes Bot-Konto schreiben? Ohne Bot schreibt der Server mit deinem Kanal.</p><div class="knoepfe"><button data-anmelden="bot">Bot-Konto anmelden</button></div>';
  if (!asSetzen(el, kanal + bot + code)) return;
  el.querySelectorAll('[data-anmelden]').forEach(b => b.onclick = versuch(async () => {
    b.disabled = true;
    try {
      await op('twitch.startLogin', { role: b.dataset.anmelden });
      status = await api('GET', 'status');
      asTwitchStand(box);
    } finally { b.disabled = false; }
  }));
}

async function asObs(box, { knopf }) {
  const o = asModul('obs'), hier = netz.programm;
  // ab Werk steht 127.0.0.1 drin; auf einem eigenen Server wäre das der Server selbst
  const host = hier || o.enabled || o.host !== '127.0.0.1' ? o.host || '127.0.0.1' : '';
  box.innerHTML = `<p>Damit kann der Server Szenen wechseln, Quellen schalten und die Overlays für dich anlegen.</p>
    <ol>
      <li>In OBS <b>Werkzeuge → WebSocket-Servereinstellungen</b> öffnen und <b>WebSocket-Server aktivieren</b> anhaken.</li>
      <li>Auf <b>Verbindungsinformationen anzeigen</b> klicken und das Passwort kopieren.</li>
      <li>Hier eintragen:</li>
    </ol>
    <form class="formular as-obs">
      <label>${hier ? 'IP-Adresse des PCs mit OBS (127.0.0.1 = dieser PC)' : 'IP-Adresse des Streaming-PCs'}<input name="host" autocomplete="off" required placeholder="${hier ? '127.0.0.1' : '192.168.0.20'}" value="${esc(host)}"></label>
      <label>Port<input name="port" type="number" min="1" max="65535" required value="${esc(o.port || 4455)}"></label>
      <label>Passwort<input name="password" type="password" autocomplete="new-password" placeholder="${o.hasPassword ? 'gesetzt – leer lassen für unverändert' : ''}"></label>
      <button class="primaer">Verbinden</button>
    </form>
    <div data-stand-obs></div>`;
  asObsStand(box);
  box.querySelector('form').onsubmit = versuch(async e => {
    e.preventDefault();
    const f = e.target.elements;
    const body = { enabled: true, host: f.host.value.trim(), port: Number(f.port.value) || 4455 };
    if (f.password.value) body.password = f.password.value;
    const b = e.target.querySelector('button');
    b.disabled = true;
    try {
      await op('obs.configure', body);
      asSetzen(box.querySelector('[data-stand-obs]'), asStandZeile('', 'Verbinde …'));
      await new Promise(r => setTimeout(r, 1500));
      status = await api('GET', 'status');
      asObsStand(box);
      knopf();
    } finally { b.disabled = false; }
  });
}
function asObsStand(box) {
  const el = box.querySelector('[data-stand-obs]'), o = asModul('obs');
  if (!el) return;
  asSetzen(el, !o.enabled || !o.host ? '' : o.connected ? asStandZeile('gut', 'OBS ist verbunden')
    : asStandZeile('schlecht', `Noch keine Verbindung${o.info ? ': ' + esc(o.info) : ''}`)
      + `<p class="hinweis">Läuft OBS, und stimmt das Passwort? ${netz.programm ? '' : 'Die Windows-Firewall auf dem Streaming-PC muss den Port 4455 im Heimnetz erlauben. '}Der Server versucht es von selbst weiter.</p>`);
}

let asPakete = [];
async function asOverlays(box, { knopf }) {
  asPakete = await api('GET', 'overlays');
  status = await api('GET', 'status');
  const reihe = Object.keys(OV_INFO);
  const rang = p => { const i = reihe.indexOf(p.name); return i < 0 ? reihe.length : i; };
  const liste = [...asPakete].sort((a, b) => rang(a) - rang(b));
  const da = liste.some(p => p.installed);
  box.innerHTML = `<p>Overlays zeigen im Stream, was gerade passiert. Such dir aus, was du haben möchtest, weitere kannst du jederzeit nachholen.</p>
    <div class="knoepfe"><button class="primaer" data-installieren>Ausgewählte installieren</button><span class="hinweis" data-lauf></span></div>
    <div class="as-wahl">${liste.map(p => {
      const i = OV_INFO[p.name] || { symbol: '🧩', name: p.title || p.name, kurz: p.description };
      return `<label class="${p.installed ? 'da' : ''}"><input type="checkbox" value="${esc(p.name)}" ${p.installed ? 'checked disabled' : !da && AS_EMPFOHLEN.includes(p.name) ? 'checked' : ''}>
        <span class="ov-symbol" aria-hidden="true">${i.symbol}</span><span><b>${esc(i.name)}</b>${p.installed ? ' <small class="ok">Installiert</small>' : ''}<small>${esc(i.kurz)}</small></span></label>`;
    }).join('')}</div>
    <div data-inobs></div>`;
  const los = box.querySelector('[data-installieren]');
  const gewaehlt = () => [...box.querySelectorAll('.as-wahl input:checked:not(:disabled)')].map(c => c.value);
  const zaehlen = () => { los.disabled = !gewaehlt().length; };
  box.querySelectorAll('.as-wahl input').forEach(c => c.onchange = zaehlen);
  zaehlen();
  los.onclick = versuch(async () => {
    const namen = gewaehlt();
    los.disabled = true;
    box.querySelectorAll('.as-wahl input').forEach(c => { c.disabled = true; });
    try {
      for (const [i, n] of namen.entries()) {
        box.querySelector('[data-lauf]').textContent = `${i + 1} von ${namen.length} wird installiert …`;
        await api('POST', 'overlays/' + encodeURIComponent(n) + '/install');
      }
      toast('Overlays installiert');
    } finally {
      if (box.isConnected) {
        await asOverlays(box, { knopf });
        knopf();
        box.querySelector('[data-inobs]').scrollIntoView({ block: 'nearest' });
      }
    }
  });
  if (da) await asInObs(box.querySelector('[data-inobs]'));
}

// Browserquelle in OBS, die schon alle Overlays dieses Kontos zeigt
async function asQuelleSuchen() {
  const { inputs } = await dnObs('GetInputList', { inputKind: 'browser_source' });
  for (const { inputName } of inputs) {
    const { inputSettings } = await dnObs('GetInputSettings', { inputName });
    if (String(inputSettings.url || '').includes(ich.overlayPath + 'alle-overlays.html')) return inputName;
  }
  return null;
}
async function asInObs(el) {
  const url = overlayUrl('alle-overlays.html'), an = !!asModul('obs').connected;
  const quelle = an ? await asQuelleSuchen().catch(() => null) : null;
  el.innerHTML = `<h3>Overlays in OBS anzeigen</h3>`
    + (quelle ? asStandZeile('gut', `In OBS gibt es dafür schon die Quelle <b>${esc(quelle)}</b>`)
      : `<p>Eine einzige Browserquelle (1920 × 1080) zeigt alle deine Overlays. ${an ? 'Der Server legt sie in der Szene an, die in OBS gerade aktiv ist.' : 'Lege sie in OBS an und füge diese Adresse ein. Ist OBS verbunden, macht das der Server für dich.'}</p>
        <div class="knoepfe">${an ? '<button class="primaer" data-anlegen>In OBS anlegen</button>' : ''}<button data-adresse>Adresse kopieren</button></div>`)
    + '<p class="hinweis">Wo jedes Overlay im Bild liegt, stellst du später unter <b>Overlays → Alle Overlays zusammen</b> ein.</p>';
  if (quelle) return;
  el.querySelector('[data-adresse]').onclick = versuch(async () => { await kopieren(url); toast('Adresse kopiert, jetzt in OBS als Browserquelle einfügen'); });
  if (an) el.querySelector('[data-anlegen]').onclick = versuch(async e => {
    e.target.disabled = true;
    try {
      await dnObsAnlegen({ name: AS_QUELLE, quelle: AS_QUELLE, overlay: url });
      toast('Browserquelle in OBS angelegt');
      await asInObs(el);
    } finally { e.target.disabled = false; }
  });
}

async function asWeiteres(box) {
  const leise = name => op(name).catch(() => null);
  const [si, com] = await Promise.all([leise('streaminfo.get'), leise('community.config')]);
  status = await api('GET', 'status');
  const d = asModul('donations'), dienst = id => ((si || {})[id] || {}).verbunden;
  const spende = id => !!(d[id] || {}).enabled;
  const zeilen = [
    ['YouTube und Kick', 'Chat, Titel und Ereignisse von dort', ['youtube', 'kick'].some(dienst), dnKonten],
    ['Discord', 'Meldung, wenn du live gehst', !!(com && com.discord.webhooks.length), dnDiscord],
    ['StreamElements', 'Spenden empfangen', spende('streamelements'), () => spendeEinrichten('streamelements', d)],
    ['Streamlabs', 'Spenden empfangen', spende('streamlabs'), () => spendeEinrichten('streamlabs', d)],
    ['Ko-fi', 'Spenden empfangen', spende('kofi'), () => spendeEinrichten('kofi', d)],
    ['PayPal', 'Spenden direkt auf dein PayPal-Konto', spende('paypal'), () => spendeEinrichten('paypal', d)],
  ];
  box.innerHTML = `<p>Alles hier ist freiwillig. Richte nur ein, was du benutzt.</p>
    <div class="as-dienste">${zeilen.map(([name, kurz, an], i) => `<div><span class="punkt ${an ? 'an' : 'aus'}"></span><span><b>${esc(name)}</b><small>${esc(kurz)}</small></span><button data-dienst="${i}">${an ? 'Einstellen' : 'Einrichten'}</button></div>`).join('')}</div>
    <p class="hinweis">Mehr Dienste findest du im Menü unter <b>Dienste</b>. Gleichzeitig auf mehreren Plattformen streamen geht unter <b>Multistream</b>.</p>`;
  box.querySelectorAll('[data-dienst]').forEach(b => b.onclick = versuch(async () => {
    try { await zeilen[b.dataset.dienst][3](); } finally { if (box.isConnected) await asWeiteres(box); }
  }));
}

async function asFertig(box, { schliessen }) {
  [status, asPakete] = await Promise.all([api('GET', 'status'), api('GET', 'overlays')]);
  const tw = asModul('twitch'), o = asModul('obs'), n = asPakete.filter(p => p.installed).length;
  const alerts = asPakete.some(p => p.name === 'alert-overlay' && p.installed);
  box.innerHTML = asStandZeile(tw.broadcaster ? 'gut' : '', tw.broadcaster ? `Twitch ist verbunden: <b>${esc(tw.broadcaster.name)}</b>` : 'Twitch ist noch nicht verbunden')
    + asStandZeile(o.connected ? 'gut' : '', o.connected ? 'OBS ist verbunden' : 'OBS ist noch nicht verbunden')
    + asStandZeile(n ? 'gut' : '', n ? `Installierte Overlays: ${n}` : 'Noch kein Overlay installiert')
    + (alerts ? `<h3>Gleich ausprobieren</h3><p>Löst einen Follow von „TestUser“ aus, wie ein echter. In OBS erscheint der Alert${tw.broadcaster ? ', und im Chat steht die Nachricht dazu' : ''}.</p>
      <div class="knoepfe"><button data-test>Test-Follow auslösen</button></div>` : '')
    + `<h3>Wie geht es weiter?</h3>
      <div class="as-dienste">
        <div><span><b>Eigene Actions</b><small>Was passieren soll, wenn etwas passiert</small></span><a class="knopf" href="#hilfe/erste-schritte">Erste Schritte</a></div>
        <div><span><b>Umstieg von Streamer.bot</b><small>Vorhandene Actions und Befehle übernehmen</small></span><button data-sb>Importieren</button></div>
      </div>
      <p class="hinweis">Diesen Assistenten findest du unten in der <b>Übersicht</b> wieder.</p>`;
  if (alerts) box.querySelector('[data-test]').onclick = versuch(async () => {
    await op('twitch.testEvent', { type: 'Follow', user: 'TestUser' });
    toast('Test-Follow ausgelöst, schau in OBS');
  });
  box.querySelector('[data-sb]').onclick = () => { schliessen(); $('#sb-import-knopf').click(); };
}
