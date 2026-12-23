// Gemeinsamer Teil aller Einstellungsseiten: Verbindung zur Stream-Deck-App,
// Server-Anmeldung (für alle Tasten gleich) und Felder, die in den Tasten-Einstellungen landen.
let sd = null, uuid = '', aktion = null, einstellungen = {};
const $ = s => document.querySelector(s);

function senden(event, extra) { if (sd && sd.readyState === 1) sd.send(JSON.stringify(Object.assign({ event }, extra))); }
function anPlugin(payload) { senden('sendToPlugin', { action: aktion.action, context: uuid, payload }); }
function speichern() { senden('setSettings', { context: uuid, payload: einstellungen }); }

// Felder mit data-feld="name" werden automatisch mit den Tasten-Einstellungen verbunden
function felderVerbinden() {
  document.querySelectorAll('[data-feld]').forEach(el => {
    const k = el.dataset.feld;
    if (einstellungen[k] !== undefined) el.value = einstellungen[k];
    el.addEventListener(el.tagName === 'SELECT' ? 'change' : 'input', () => {
      einstellungen[k] = el.value;
      if (el.tagName === 'SELECT' && el.selectedOptions[0]) einstellungen[k + 'Name'] = el.selectedOptions[0].dataset.name || el.selectedOptions[0].textContent;
      speichern();
    });
  });
}

function serverBlock() {
  const d = document.createElement('details');
  d.id = 'server-block';
  d.innerHTML = `<summary>Streambot-Server (für alle Tasten)</summary>
    <div class="zeile"><label>Adresse</label><input id="g-server" placeholder="http://192.168.0.65:8091"></div>
    <div class="zeile"><label>Benutzer</label><input id="g-benutzer" placeholder="admin"></div>
    <div class="zeile"><label>Passwort</label><input id="g-passwort" type="password" placeholder="wie in der Weboberfläche"></div>
    <div class="zeile"><label></label><button id="g-speichern">Speichern und prüfen</button></div>
    <div class="hinweis" id="g-status"></div>`;
  document.body.appendChild(d);
  $('#g-speichern').onclick = () => {
    const pw = $('#g-passwort').value;
    anPlugin({ art: 'global', server: $('#g-server').value.trim(), benutzer: $('#g-benutzer').value.trim(), passwort: pw === '' && $('#g-passwort').dataset.gesetzt ? null : pw });
    $('#g-status').textContent = 'Prüfe …';
    $('#g-status').className = 'hinweis';
  };
}

const empfaenger = [];
function beiNachricht(f) { empfaenger.push(f); }

// eslint-disable-next-line no-unused-vars
function connectElgatoStreamDeckSocket(port, piUuid, registerEvent, info, actionInfo) {
  uuid = piUuid;
  aktion = JSON.parse(actionInfo);
  einstellungen = (aktion.payload && aktion.payload.settings) || {};
  serverBlock();
  felderVerbinden();
  sd = new WebSocket('ws://127.0.0.1:' + port);
  sd.onopen = () => {
    senden(registerEvent, { uuid });
    anPlugin({ art: 'globalHolen' });
    anPlugin({ art: 'pruefen' });
    if (window.beimStart) window.beimStart();
  };
  sd.onmessage = e => {
    const m = JSON.parse(e.data);
    if (m.event !== 'sendToPropertyInspector') return;
    const p = m.payload || {};
    if (p.art === 'global') {
      $('#g-server').value = p.server || '';
      $('#g-benutzer').value = p.benutzer || '';
      $('#g-passwort').value = '';
      $('#g-passwort').placeholder = p.passwortGesetzt ? 'gespeichert (leer lassen = behalten)' : 'wie in der Weboberfläche';
      if (p.passwortGesetzt) $('#g-passwort').dataset.gesetzt = '1';
      if (!p.server) $('#server-block').open = true;
    }
    if (p.art === 'verbindung') {
      $('#g-status').textContent = p.text;
      $('#g-status').className = 'hinweis ' + (p.ok ? 'ok' : 'fehler');
      if (!p.ok) $('#server-block').open = true;
    }
    empfaenger.forEach(f => f(p));
  };
}

// Auswahlliste vom Server füllen: op = soundboard.liste / overlays.ebenen / overlays.aktionen
// feld = Tasten-Einstellung (z. B. "eintrag"), wert/name = Schlüssel in den Listeneinträgen
function auswahl(op, selectId, feld, wert, name, leer) {
  const laden = () => anPlugin({ art: 'liste', op });
  beiNachricht(p => {
    if (p.art !== 'liste' || p.op !== op) return;
    const s = document.getElementById(selectId);
    s.innerHTML = '';
    s.appendChild(Object.assign(document.createElement('option'), { value: '', textContent: p.liste.length ? leer : '– nichts gefunden –' }));
    for (const x of p.liste) {
      const o = document.createElement('option');
      o.value = x[wert]; o.textContent = x[name]; o.dataset.name = x[name];
      s.appendChild(o);
    }
    s.value = einstellungen[feld] || '';
    const f = document.getElementById('fehler');
    if (f) { f.textContent = p.fehler || ''; f.className = 'hinweis fehler'; }
  });
  const alt = window.beimStart;
  window.beimStart = () => { if (alt) alt(); laden(); };
  return laden;
}
