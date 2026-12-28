// Musik aus dem Programm „Jellyfin Stream Music“: Songwünsche und Chatbefehle (Tab Dienste) und das
// Overlay „Musik“. Wird vor app.js geladen: hier oben nichts ausführen, was app.js braucht.
'use strict';

// Zusatz auf der Karte unter „Meine Tools“
function dnMusikInhalt(x) {
  const s = (status.modules || {}).musik || {};
  return x && s.song && s.spielt ? `<p class="hinweis">Läuft gerade: ${esc(s.song)}</p>` : '';
}

// Songwünsche über Chat und Kanalpunkte, Befehl für den laufenden Titel
async function dnMusik() {
  const [e, s, belohnungen] = await Promise.all([op('musik.einstellungen'), op('musik.stand'), op('twitch.rewards').catch(() => null)]);
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  const ROLLEN = [['everyone', 'Alle'], ['subscriber', 'Abonnenten, VIPs und Mods'], ['vip', 'VIPs und Mods'], ['moderator', 'Nur Mods']];
  const auswahl = () => {
    const l = (belohnungen || []).slice();
    // gewählte Belohnung behalten, auch wenn Twitch gerade nicht antwortet
    if (e.belohnungId && !l.some(b => b.id === e.belohnungId)) l.push({ id: e.belohnungId, title: e.belohnungName || e.belohnungId, manageable: true });
    return '<option value="">Keine</option>' + l.map(b => `<option value="${esc(b.id)}" ${b.id === e.belohnungId ? 'selected' : ''}>${esc(b.title)}</option>`).join('');
  };
  dlg.innerHTML = `<h2>Jellyfin Stream Music</h2>
    ${s.verbunden ? (s.wuensche ? '' : '<p class="dn-warn">Songwünsche sind im Programm gerade ausgeschaltet, oder es läuft Musik aus einer anderen App.</p>')
      : '<p class="dn-warn">Das Programm ist gerade nicht verbunden. Solange antwortet der Server nicht auf die Chatbefehle.</p>'}
    <form class="vip-form">
      <h3 class="vip-voll">Songwünsche im Chat</h3>
      <label class="check vip-voll"><input name="wunsch" type="checkbox"> Zuschauer dürfen sich im Chat Lieder wünschen</label>
      <label>Befehl<input name="wunschBefehl" autocomplete="off" placeholder="!sr"></label>
      <label>Wer darf das?<select name="wunschRecht">${ROLLEN.map(([v, n]) => `<option value="${v}">${n}</option>`).join('')}</select></label>
      <h3 class="vip-voll">Songwünsche mit Kanalpunkten</h3>
      <label>Belohnung bei Twitch<select name="belohnungId">${auswahl()}</select></label>
      <div class="knoepfe" style="align-self:end"><button type="button" data-neu>„Songwunsch“ neu anlegen</button></div>
      <label class="check vip-voll"><input name="erstatten" type="checkbox"> Punkte zurückgeben, wenn der Wunsch nicht klappt</label>
      <p class="dn-warn vip-voll" data-fremd hidden>Diese Belohnung wurde im Twitch-Dashboard angelegt. Der Server darf dafür keine Punkte zurückgeben. Mit einer hier angelegten geht das.</p>
      ${belohnungen ? '' : '<p class="hinweis vip-voll">Die Belohnungen konnten gerade nicht von Twitch geladen werden. Kanalpunkte gibt es nur für Affiliates und Partner.</p>'}
      <h3 class="vip-voll">Laufender Titel</h3>
      <label class="check vip-voll"><input name="titel" type="checkbox"> Auf Nachfrage im Chat sagen, welches Lied läuft</label>
      <label>Befehl<input name="titelBefehl" autocomplete="off" placeholder="!song"></label>
      <p class="hinweis vip-voll">Wie viele Wünsche jeder offen haben darf, die längste Laufzeit und gesperrte Lieder stellst du im Programm unter „Songwünsche“ ein. Nutzt du dort noch eine Action aus Streamer.bot für Wünsche, schalte sie aus, sonst wird jeder Wunsch doppelt eingereiht.</p>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button><button type="button" data-zu>Schließen</button></div>
    </form>`;
  document.body.appendChild(dlg);
  const fertig = new Promise(ok => dlg.addEventListener('close', () => { dlg.remove(); ok(); }));
  const q = x => dlg.querySelector(x), f = q('form').elements;
  const HAKEN = ['wunsch', 'titel', 'erstatten'], WERTE = ['wunschBefehl', 'wunschRecht', 'titelBefehl'];
  for (const k of HAKEN) f[k].checked = e[k];
  for (const k of WERTE) f[k].value = e[k];
  const pruefen = () => {
    const b = (belohnungen || []).find(x => x.id === f.belohnungId.value);
    q('[data-fremd]').hidden = !b || b.manageable || !f.erstatten.checked;
  };
  f.belohnungId.onchange = f.erstatten.onchange = pruefen;
  pruefen();
  q('[data-neu]').onclick = versuch(async () => {
    const b = await op('twitch.createReward', { title: 'Songwunsch', cost: 500, prompt: 'Titel und Interpret, z. B. Africa - Toto', inputRequired: true });
    if (belohnungen) belohnungen.push(b);
    f.belohnungId.add(new Option(b.title, b.id, true, true));
    pruefen();
    toast('Belohnung angelegt, sie kostet 500 Punkte. Ändern kannst du sie im Tab Kanalpunkte. Jetzt noch speichern.');
  });
  q('[data-zu]').onclick = () => dlg.close();
  q('form').onsubmit = versuch(async ev => {
    ev.preventDefault();
    const neu = { belohnungId: f.belohnungId.value, belohnungName: f.belohnungId.value ? f.belohnungId.selectedOptions[0].text : '' };
    for (const k of HAKEN) neu[k] = f[k].checked;
    for (const k of WERTE) neu[k] = f[k].value.trim();
    await op('musik.einstellungen', neu);
    toast('Musik gespeichert');
    dlg.close();
  });
  dlg.showModal();
  await fertig;
}

// Aussehen des Overlays (musik-overlay/einstellungen.json)
async function musikEinstellungen() {
  const ORDNER = 'musik-overlay/', EINST = ORDNER + 'einstellungen.json';
  let einst = { anzeigen: 'immer', dauer: 15, position: 'unten-links', cover: true, fortschritt: true, wunsch: true, naechster: false, groesse: 100, farbe: '#9146ff', hintergrund: 75, sprache: 'de' };
  try { const r = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' }); if (r.ok) einst = Object.assign(einst, await r.json()); } catch {}
  const LAGEN = [['oben', 'Oben'], ['mitte', 'Mitte'], ['unten', 'Unten']].map(([v, n]) => [['links', 'links'], ['mitte', 'mittig'], ['rechts', 'rechts']].map(([w, m]) => `<option value="${v}-${w}">${n} ${m}</option>`).join('')).join('');
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Musik</h2>
    ${((status.modules || {}).musik || {}).verbunden ? '' : '<p class="dn-warn">Jellyfin Stream Music ist gerade nicht verbunden. Wie das geht, steht im Tab <i>Dienste</i>.</p>'}
    <form class="vip-form">
      <label>Anzeigen<select name="anzeigen"><option value="immer">Solange Musik läuft</option><option value="wechsel">Nur kurz bei jedem neuen Lied</option></select></label>
      <label data-nur-wechsel>Dauer (Sek.)<input name="dauer" type="number" min="3" max="600"></label>
      <label>Position<select name="position">${LAGEN}</select></label>
      <label class="check"><input name="cover" type="checkbox"> Cover</label>
      <label class="check"><input name="fortschritt" type="checkbox"> Fortschritt</label>
      <label class="check"><input name="wunsch" type="checkbox"> „Wunsch von …“</label>
      <label class="check"><input name="naechster" type="checkbox"> Nächstes Lied</label>
      <label>Größe %<input name="groesse" type="number" min="40" max="300" step="5"></label>
      <label>Farbe<input name="farbe" type="color"></label>
      <label>Hintergrund %<input name="hintergrund" type="number" min="0" max="100" step="5"></label>
      <label>Sprache im Overlay<select name="sprache"><option value="de">Deutsch</option><option value="en">English</option></select></label>
      <p class="hinweis vip-voll">Das Programm bringt ein eigenes Overlay mit. Nimm in OBS nur eines von beiden, sonst steht das Lied doppelt im Bild.</p>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Speichern</button><button type="button" data-vorschau>Speichern und Vorschau</button></div>
    </form>
    <div class="knoepfe"><button type="button" data-zu>Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => dlg.remove());
  const q = x => dlg.querySelector(x), f = q('form').elements;
  const HAKEN = ['cover', 'fortschritt', 'wunsch', 'naechster'], WERTE = ['anzeigen', 'dauer', 'position', 'groesse', 'farbe', 'hintergrund', 'sprache'];
  for (const k of WERTE) f[k].value = einst[k];
  for (const k of HAKEN) f[k].checked = !!einst[k];
  const form = () => { q('[data-nur-wechsel]').hidden = f.anzeigen.value !== 'wechsel'; };
  f.anzeigen.onchange = form; form();
  const speichern = async () => {
    const neu = {};
    for (const k of HAKEN) neu[k] = f[k].checked;
    for (const k of WERTE) neu[k] = f[k].type === 'number' ? Math.min(Number(f[k].max), Math.max(Number(f[k].min), Number(f[k].value) || 0)) : f[k].value;
    await jsonSchreiben(EINST, Object.assign({}, einst, neu));
    toast('Musik gespeichert, OBS übernimmt es nach ein paar Sekunden');
  };
  q('form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); });
  q('[data-vorschau]').onclick = versuch(async () => { await speichern(); overlayVorschau(ORDNER + 'musik.html', 'Musik'); });
  q('[data-zu]').onclick = () => dlg.close();
  dlg.showModal();
}
