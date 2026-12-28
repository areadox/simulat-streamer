// Eigene Programme und den Subathon-Timer bedienen: Giveaway-Tool, Jellyfin Stream Music, Chat-Collection.
// Jede Funktion füllt eine Kachel im Dashboard und liefert, wann sie sich auffrischt (siehe dashboard.js):
// `neu` lädt den Stand, `takt` in Sekunden, `ereignis` und `passt` wählen Ereignisse, `sekunde` läuft jede Sekunde.
// Dieselben Teile zeigt der Tab „Dienste“ in seinen Reitern (fsBinden).
// Wird vor app.js geladen: hier oben nichts ausführen, was app.js braucht.
'use strict';

const fsZeit = s => {
  s = Math.max(0, Math.round(s));
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, zwei = n => String(n).padStart(2, '0');
  return h ? `${h}:${zwei(m)}:${zwei(s % 60)}` : `${m}:${zwei(s % 60)}`;
};
const fsNichtDa = name => `<p class="hinweis">${esc(name)} ist nicht verbunden.</p><p><a class="knopf klein" href="#dienste">Zu den Diensten</a></p>`;
// Knopf sperren, solange die Anfrage läuft
const fsKnopf = (b, tun) => {
  b.onclick = versuch(async () => {
    b.disabled = true;
    try { await tun(b); } finally { b.disabled = false; }
  });
};

// ---------- Giveaway-Tool ----------
function fsGiveaway(box) {
  box.innerHTML = `<div class="fs-weg" hidden>${fsNichtDa('Giveaway-Tool')}</div><div class="fs-da" hidden>
    <div class="fs-lauf"></div>
    <form class="db-form fs-start">
      <label>Stichwort <input name="keyword" maxlength="60" autocomplete="off" placeholder="wie im Programm"></label>
      <div class="fs-zeile"><label>Dauer <input name="dauer" autocomplete="off" placeholder="wie im Programm" title="Minuten oder mm:ss, z. B. 5 oder 2:30. 0 = von Hand beenden"></label>
      <label>Gewinner <input name="gewinner" type="number" min="1" max="100" placeholder="wie im Programm"></label></div>
      <button class="primaer">Giveaway starten</button></form>
    <p class="fs-stumm db-fehler" role="status"></p>
    <div class="db-tasten fs-unten"><button data-tun="auslosen">Jetzt auslosen</button><button data-tun="reset">Zurücksetzen</button><button data-tun="autoAn">Auto-Giveaway an</button><button data-tun="autoAus">Auto-Giveaway aus</button></div></div>`;
  const q = s => box.querySelector(s), f = q('form'), lauf = q('.fs-lauf'), stumm = q('.fs-stumm');
  let s = {}, versatz = 0, gezeigt = '';
  const offeneClaims = () => (s.gewinner || []).some(g => g.claim === 'offen');
  const stand = () => JSON.stringify({ ...s, jetzt: 0 });

  async function senden(aktion, daten = {}) {
    await op('giveaway.steuern', { aktion, ...daten });
    stumm.textContent = '';
    if (aktion.startsWith('auto')) return toast(aktion === 'autoAn' ? 'Auto-Giveaway eingeschaltet' : 'Auto-Giveaway ausgeschaltet');
    // Das Programm antwortet nicht direkt, es meldet nur, was sich ändert
    const vorher = stand();
    setTimeout(async () => {
      await neu().catch(() => {});
      if (box.isConnected && s.verbunden && stand() === vorher) stumm.textContent = 'Das Giveaway-Tool hat nichts gemeldet. Prüfe dort in den Einstellungen unter „Streambot-Server“, ob Code-Trigger und Steuerbefehle eingeschaltet sind.';
    }, 4000);
  }
  function zeige() {
    q('.fs-weg').hidden = !!s.verbunden;
    q('.fs-da').hidden = !s.verbunden;
    if (!s.verbunden) return;
    const offen = s.phase === 'offen', zieht = s.phase === 'auslosung';
    f.hidden = offen || zieht;
    q('[data-tun=auslosen]').hidden = s.phase !== 'unbekannt';
    q('[data-tun=reset]').hidden = s.phase === 'bereit';
    let html = '';
    if (s.phase === 'unbekannt') html = '<p class="hinweis">Ob gerade ein Giveaway läuft, weiß der Server erst, wenn das Programm etwas meldet. Ist die Teilnahme dort schon offen, schließt „Giveaway starten“ sie und lost aus.</p>';
    if (offen) html = `<h3>Teilnahme offen</h3><p class="fs-gross"><b>${s.teilnehmer}</b> ${s.teilnehmer === 1 ? 'Teilnehmer' : 'Teilnehmer dabei'}</p>
      <p class="hinweis">${s.keyword ? `Mitmachen mit <code>${esc(s.keyword)}</code>` : ''}${s.preis ? ` · Preis: ${esc(s.preis)}` : ''} <span class="fs-rest"></span></p>
      <button class="primaer" data-schluss>${s.teilnehmer ? 'Schließen und auslosen' : 'Teilnahme schließen'}</button>`;
    if (zieht) html = `<h3>Auslosung läuft</h3><p class="hinweis">${s.teilnehmer} im Lostopf</p>`;
    if (s.phase === 'gezogen') html = `<h3>Gewonnen</h3>${s.gewinner.length ? `<ul class="fs-liste">${s.gewinner.map(g => `<li><span><b>${esc(g.name || g.login)}</b>${g.preis ? ` <small>${esc(g.preis)}</small>` : ''}<small class="fs-claim" data-bis="${Number(g.bis)}">${g.claim === 'ok' ? '✓ hat sich gemeldet' : g.claim === 'offen' ? 'muss sich noch melden' : ''}</small></span>
      ${g.claim === 'offen' ? `<button class="klein" data-claim="${esc(g.login)}">Bestätigen</button>` : ''}<button class="klein" data-neu="${esc(g.login)}">Neu ziehen</button></li>`).join('')}</ul>` : '<p class="hinweis">Niemand hat sich gemeldet.</p>'}`;
    if (html !== gezeigt) {
      lauf.innerHTML = gezeigt = html;
      const schluss = lauf.querySelector('[data-schluss]');
      if (schluss) fsKnopf(schluss, () => senden('umschalten'));
      lauf.querySelectorAll('[data-claim]').forEach(b => fsKnopf(b, () => senden('bestaetigen', { login: b.dataset.claim })));
      lauf.querySelectorAll('[data-neu]').forEach(b => fsKnopf(b, async () => {
        if (confirm(`Für ${b.dataset.neu} jemand anderen ziehen?`)) await senden('neuZiehen', { login: b.dataset.neu });
      }));
    }
    sekunde();
  }
  function sekunde() {
    const jetzt = Date.now() + versatz, r = lauf.querySelector('.fs-rest');
    if (r) r.textContent = s.ende ? `· noch ${fsZeit((s.ende - jetzt) / 1000)}` : '· Ende von Hand';
    lauf.querySelectorAll('.fs-claim').forEach(x => {
      const bis = Number(x.dataset.bis);
      if (bis) x.textContent = `noch ${fsZeit((bis - jetzt) / 1000)} Zeit, sich zu melden`;
    });
  }
  async function neu() {
    s = await op('giveaway.stand');
    if (s.jetzt) versatz = s.jetzt - Date.now();
    zeige();
  }
  f.onsubmit = versuch(async e => {
    e.preventDefault();
    if (offeneClaims() && !confirm('Es haben sich noch nicht alle Gewinner gemeldet. Trotzdem ein neues Giveaway starten?')) return;
    await senden('umschalten', { keyword: f.keyword.value.trim(), dauer: f.dauer.value.trim(), gewinner: Number(f.gewinner.value) || 0 });
  });
  box.querySelectorAll('[data-tun]').forEach(b => fsKnopf(b, async () => {
    const t = b.dataset.tun;
    if (t === 'reset' && !confirm('Giveaway zurücksetzen? Teilnehmer und Gewinner werden geleert.')) return;
    await senden(t);
  }));
  return { takt: 15, ereignis: /^Tools\.Stand$/, sekunde, neu };
}

// ---------- Giveaway-Preise (Liste und EVE-Assets liegen im Giveaway-Tool) ----------
const FS_PREISE_AB = '0.0.20';
function fsPreise(box) {
  box.innerHTML = `<div class="fs-weg" hidden>${fsNichtDa('Giveaway-Tool')}</div>
    <div class="fs-alt" hidden><p class="dn-warn">Um die Preise hier zu bearbeiten, brauchst du mindestens Version ${FS_PREISE_AB} des Giveaway-Tools.</p><p><a class="knopf klein" href="https://github.com/areadox/giveaway_tool/releases" target="_blank" rel="noopener">Programm herunterladen</a></p></div>
    <div class="fs-da" hidden>
      <p class="dn-warn fs-gesperrt" hidden>Im Giveaway-Tool sind die Steuerbefehle ausgeschaltet, darum kannst du hier nur nachsehen. Einschalten kannst du sie dort in den Einstellungen unter „Streambot-Server“.</p>
      <fieldset class="fs-feld">
        <div class="fs-zeile fs-kopf"><label>Was gibt es zu gewinnen? <input name="text" maxlength="300" autocomplete="off" placeholder="leer = aus der Preisliste"></label>
          <label class="fs-schmal">Gewinner <input name="gewinner" type="number" min="1" max="100"></label></div>
        <p class="hinweis fs-passt"></p>
        <ol class="fs-preise"></ol>
        <form class="db-senden"><input name="menge" type="number" min="1" value="1" class="fs-menge" aria-label="Menge"><input name="name" maxlength="200" autocomplete="off" placeholder="Eigener Preis, z. B. 500 Mio. ISK" aria-label="Eigener Preis"><button>Hinzufügen</button></form>
      </fieldset>
      <h3>Aus deinen EVE-Assets</h3>
      <div class="zeile fs-eve"><span class="hinweis"></span><button class="klein" data-laden>Assets laden</button></div>
      <p class="hinweis fs-anleitung" hidden>Dafür ist das Giveaway-Tool bei EVE angemeldet, nicht der Server. Im Programm geht das unter <i>Einstellungen → Preise → Mit EVE verbinden</i>.</p>
      <div class="fs-suche"><input type="search" autocomplete="off" placeholder="Name oder Ort suchen" aria-label="Assets durchsuchen">
        <div class="fs-assets"></div><p class="hinweis fs-mehr"></p></div>
    </div>`;
  const q = s => box.querySelector(s), f = q('form'), liste = q('.fs-preise'), text = q('[name=text]'), gewinner = q('[name=gewinner]'), suche = q('.fs-suche input');
  const zahl = n => Number(n).toLocaleString(document.documentElement.lang || 'de');
  // Ohne Bild (Blaupausen, kein Internet) bleibt der Platz leer
  const bild = id => `<span class="fs-bild">${id ? `<img alt="" loading="lazy" src="https://images.evetech.net/types/${Number(id)}/icon?size=64">` : ''}</span>`;
  const bilder = el => el.querySelectorAll('.fs-bild img').forEach(i => { i.onerror = () => i.remove(); });
  let s = {}, preise = [], gezeigt = null, assets = [], assetsVon = '';
  // Änderungen gelten hier sofort und gehen der Reihe nach ans Programm; solange zählt sein Stand nicht
  let sendet = false, offen = false;

  const zeile = (p, i) => `<li data-i="${i}">${bild(p.type_id)}<input type="number" min="1" class="fs-menge" data-feld="quantity" value="${p.quantity}" aria-label="Menge">
    <span class="fs-name"><input data-feld="name" maxlength="200" value="${esc(p.name)}" aria-label="Preis">${p.location ? `<small>${esc(p.location)}</small>` : ''}</span>
    <button class="klein" data-hoch title="Nach oben (früherer Gewinner)" aria-label="Nach oben" ${i ? '' : 'disabled'}>▲</button><button class="klein" data-runter title="Nach unten (späterer Gewinner)" aria-label="Nach unten" ${i < preise.length - 1 ? '' : 'disabled'}>▼</button><button class="klein gefahr" data-weg title="Entfernen" aria-label="Entfernen">✕</button></li>`;
  const alsHtml = () => preise.map(zeile).join('') || '<li class="hinweis">Noch keine Preise. Nimm unten etwas aus deinen Assets oder trag einen eigenen Preis ein.</li>';
  function zeigeListe() {
    const html = alsHtml();
    if (html !== gezeigt) {
      liste.innerHTML = gezeigt = html;
      bilder(liste);
    }
    const n = preise.length;
    q('.fs-passt').innerHTML = !n ? 'Ohne Preisliste gilt die Beschreibung für alle Gewinner.'
      : n === s.gewinner ? 'Gewinner 1 bekommt den ersten Preis, Gewinner 2 den zweiten und so weiter.'
      : `<span class="dn-warn">Preise in der Liste: ${n}, eingestellte Gewinner: ${s.gewinner}.</span> <button class="klein" data-anpassen>Gewinner auf ${n} stellen</button>`;
    const b = q('[data-anpassen]');
    if (b) b.onclick = versuch(() => gewinnerSetzen(n));
  }
  function zeigeAssets() {
    const drin = new Set(preise.map(p => p.item_id).filter(Boolean));
    const l = assets.assets || [];
    q('.fs-assets').innerHTML = l.map((a, i) => `<div class="fs-asset">${bild(a.type_id)}<span class="fs-name"><b>${esc(a.name)}</b>${a.quantity > 1 ? ` × ${zahl(a.quantity)}` : ''}<small>${esc(a.location)}</small></span>
      ${drin.has(a.item_id) ? '<span class="fs-drin">✓ Preis</span>' : `<button class="klein" data-asset="${i}" ${s.steuerbar ? '' : 'disabled'}>+ Als Preis</button>`}</div>`).join('');
    bilder(q('.fs-assets'));
    q('.fs-mehr').textContent = !s.assets ? '' : !assets.treffer ? 'Nichts gefunden.' : assets.treffer > l.length ? `${zahl(l.length)} von ${zahl(assets.treffer)} Einträgen, grenze die Suche ein.` : '';
  }
  async function ladeAssets(immer) {
    const von = `${s.assetsNr} ${suche.value.trim()}`;
    if (!immer && von === assetsVon) return;
    assetsVon = von;
    const r = s.assets ? await op('giveaway.assets', { suche: suche.value }) : [];
    if (von !== assetsVon) return;   // inzwischen weitergetippt
    assets = r;
    zeigeAssets();
  }
  // Neuen Stand ins Feld, außer dort wird gerade getippt
  function fuellen(feld, wert) {
    if (document.activeElement === feld && feld.value !== feld.dataset.stand) return;
    feld.value = feld.dataset.stand = String(wert);
  }
  function uebernehmen(neu) {
    const vorher = JSON.stringify(preise);
    s = neu;
    preise = (s.preise || []).map(p => ({ ...p }));
    zeigeListe();
    fuellen(text, s.text);
    fuellen(gewinner, s.gewinner);
    if (vorher !== JSON.stringify(preise)) zeigeAssets();
  }
  async function senden() {
    offen = true;
    if (sendet) return;
    sendet = true;
    try {
      while (offen) {
        offen = false;
        const r = await op('giveaway.preiseAendern', { aktion: 'preise', preise, text: text.value, nr: s.nr });
        if (offen) s.nr = r.nr; else uebernehmen(r);
      }
    } catch (e) {
      offen = false;
      sendet = false;
      await neu().catch(() => {});   // zurück auf das, was im Programm steht
      throw e;
    } finally { sendet = false; }
  }
  // Eingaben in der Liste nicht neu zeichnen, sonst verliert das nächste Feld den Fokus
  const aendern = async (tun, stehen) => {
    tun();
    if (stehen) gezeigt = alsHtml();
    zeigeListe();
    zeigeAssets();
    await senden();
  };
  const gewinnerSetzen = async n => {
    const r = await op('giveaway.preiseAendern', { aktion: 'gewinner', gewinner: n });
    s.gewinner = r.gewinner;
    gewinner.value = gewinner.dataset.stand = r.gewinner;
    zeigeListe();
  };
  async function neu() {
    const n = await op('giveaway.preise');
    if (sendet) return;
    q('.fs-weg').hidden = n.verbunden;
    q('.fs-alt').hidden = !n.verbunden || n.bekannt;
    q('.fs-da').hidden = !n.bekannt;
    if (!n.bekannt) { s = n; assetsVon = ''; return; }
    const e = n.eve;
    q('.fs-gesperrt').hidden = n.steuerbar;
    q('.fs-feld').disabled = !n.steuerbar;
    q('.fs-eve span').textContent = e.verbunden ? `${e.charakter}: ${e.stand}` : 'nicht mit EVE verbunden';
    q('.fs-anleitung').hidden = e.verbunden;
    const laden = q('[data-laden]');
    laden.hidden = !e.verbunden;
    laden.disabled = e.laedt || !n.steuerbar;
    q('.fs-suche').hidden = !n.assets;
    const sperre = s.steuerbar !== n.steuerbar;
    uebernehmen(n);
    await ladeAssets(sperre);
  }

  liste.addEventListener('change', versuch(async e => {
    const feld = e.target.dataset.feld, p = preise[e.target.closest('li').dataset.i];
    const wert = feld === 'quantity' ? Math.max(1, Math.floor(Number(e.target.value)) || 1) : e.target.value.trim();
    if (!wert) { e.target.value = p.name; return; }
    e.target.value = wert;
    await aendern(() => { p[feld] = wert; }, true);
  }));
  liste.addEventListener('click', versuch(async e => {
    const b = e.target.closest('button');
    if (!b) return;
    const i = Number(b.closest('li').dataset.i), j = 'hoch' in b.dataset ? i - 1 : i + 1;
    await aendern(() => { if ('weg' in b.dataset) preise.splice(i, 1); else [preise[i], preise[j]] = [preise[j], preise[i]]; });
  }));
  q('.fs-assets').addEventListener('click', versuch(async e => {
    const b = e.target.closest('[data-asset]');
    if (!b) return;
    const { name, quantity, type_id, item_id, location } = assets.assets[b.dataset.asset];
    await aendern(() => preise.push({ name, quantity, type_id, item_id, location }));
  }));
  f.onsubmit = versuch(async e => {
    e.preventDefault();
    const name = f.elements.name.value.trim(), quantity = Math.max(1, Math.floor(Number(f.elements.menge.value)) || 1);
    if (!name) return;
    f.reset();
    await aendern(() => preise.push({ name, quantity }));
  });
  text.onchange = versuch(senden);
  gewinner.onchange = versuch(() => gewinnerSetzen(Number(gewinner.value) || 1));
  let tippt = null;
  suche.oninput = () => { clearTimeout(tippt); tippt = setTimeout(versuch(() => ladeAssets()), 200); };
  fsKnopf(q('[data-laden]'), async () => { await op('giveaway.preiseAendern', { aktion: 'assetsLaden' }); await neu(); });
  return { takt: 15, ereignis: /^Tools\.(Preise|Stand)$/, neu };
}

// ---------- Musik (Jellyfin Stream Music) ----------
function fsMusik(box) {
  box.innerHTML = `<div class="fs-weg" hidden>${fsNichtDa('Jellyfin Stream Music')}</div><div class="fs-da" hidden>
    <div class="fs-lied"><img alt="" hidden><div><b class="fs-titel"></b><span class="fs-von"></span><small class="fs-wunsch"></small></div></div>
    <div class="fs-balken"><i></i></div><p class="hinweis fs-zeit"></p>
    <div class="db-tasten"><button data-tun="zurueck" title="Voriger Titel" aria-label="Voriger Titel">⏮</button><button data-tun="umschalten" class="primaer"></button><button data-tun="weiter" title="Nächster Titel" aria-label="Nächster Titel">⏭</button><button data-tun="leiser" title="Leiser" aria-label="Leiser">🔉</button><button data-tun="lauter" title="Lauter" aria-label="Lauter">🔊</button><button data-wuensche></button></div>
    <p class="hinweis fs-danach"></p>
    <form class="db-senden"><input name="text" maxlength="200" autocomplete="off" placeholder="Lied einreihen, z. B. Africa - Toto" aria-label="Lied einreihen"><button>Einreihen</button></form></div>`;
  const q = s => box.querySelector(s), f = q('form'), bild = q('img');
  let s = {}, seit = 0, bildVon = '';
  const position = () => s.titel ? Math.min(s.titel.position + (s.spielt ? (Date.now() - seit) / 1000 : 0), s.titel.dauer || Infinity) : 0;
  function sekunde() {
    if (!s.titel) return;
    q('.fs-balken i').style.width = s.titel.dauer ? position() / s.titel.dauer * 100 + '%' : '0';
    q('.fs-zeit').textContent = fsZeit(position()) + (s.titel.dauer ? ' / ' + fsZeit(s.titel.dauer) : '');
  }
  async function neu() {
    s = await op('musik.stand');
    seit = Date.now();
    q('.fs-weg').hidden = s.verbunden;
    q('.fs-da').hidden = !s.verbunden;
    if (!s.verbunden) { bildVon = ''; return; }
    const t = s.titel || {};
    q('.fs-titel').textContent = t.titel || 'Gerade ist kein Lied ausgewählt';
    q('.fs-von').textContent = t.interpret || '';
    q('.fs-wunsch').textContent = t.wunschVon ? `Wunsch von ${t.wunschVon}` : '';
    q('.fs-danach').textContent = s.naechster ? `Danach: ${s.naechster}` : '';
    q('.fs-balken').hidden = q('.fs-zeit').hidden = !s.titel;
    q('[data-tun=umschalten]').textContent = s.spielt ? '⏸ Pause' : '▶ Abspielen';
    const w = q('[data-wuensche]');
    w.textContent = s.wuensche ? 'Songwünsche an' : 'Songwünsche aus';
    w.setAttribute('aria-pressed', String(!!s.wuensche));
    f.hidden = !s.wuensche;
    sekunde();
    // Das Cover ist groß und kommt etwas später als der Titel, darum nur holen, solange es fehlt
    if (bildVon !== t.id) {
      bild.hidden = true;
      const m = s.titel ? (await op('musik.stand', { bild: true })).titel || {} : {};
      if (m.id === t.id && m.bild) { bild.src = m.bild; bild.hidden = false; bildVon = t.id; }
    }
  }
  box.querySelectorAll('[data-tun]').forEach(b => fsKnopf(b, () => op('musik.steuern', { aktion: b.dataset.tun })));
  fsKnopf(q('[data-wuensche]'), () => op('musik.steuern', { aktion: s.wuensche ? 'wuenscheAus' : 'wuenscheAn' }));
  f.onsubmit = versuch(async e => {
    e.preventDefault();
    const text = f.text.value.trim();
    if (!text) return;
    const b = f.querySelector('button');
    b.disabled = true;
    try {
      const r = await op('musik.wunsch', { text });
      if (!r.ok) throw new Error(r.text);
      f.reset();
      toast(r.text);
    } finally { b.disabled = false; }
  });
  return { takt: 15, ereignis: /^Musik\.Stand$/, sekunde, neu };
}

// ---------- Chat-Collection ----------
function fsSammlung(box) {
  box.innerHTML = `<div class="fs-weg" hidden>${fsNichtDa('Chat-Collection')}</div><div class="fs-da" hidden>
    <p class="hinweis fs-info"></p>
    <form class="db-senden"><input name="wer" maxlength="60" autocomplete="off" placeholder="Zuschauer" aria-label="Zuschauer"><button class="primaer">Item ziehen</button></form>
    <div class="db-tasten fs-unten"><button data-tun="test">Test-Ziehung</button><button data-tun="entfernen">Karte entfernen</button></div>
    <h3>Letzte Ziehungen</h3><ul class="fs-liste"></ul></div>`;
  const q = s => box.querySelector(s), f = q('form');
  const senden = (aktion, user = '') => op('module.aktion', { modul: 'chatcollection', aktion, user });
  f.onsubmit = versuch(async e => {
    e.preventDefault();
    const wer = f.wer.value.trim().replace(/^@/, '');
    if (!wer) return;
    await senden('ziehen', wer);
    f.reset();
  });
  box.querySelectorAll('[data-tun]').forEach(b => fsKnopf(b, () => senden(b.dataset.tun)));
  return {
    takt: 15, ereignis: /^Tools\.Stand$/,
    async neu() {
      const [s, st] = await Promise.all([op('chatcollection.stand'), api('GET', 'status')]);
      q('.fs-weg').hidden = s.verbunden;
      q('.fs-da').hidden = !s.verbunden;
      q('.fs-info').textContent = ((((st.modules || {}).tools || {}).chat_collection) || {}).stand || '';
      q('ul').innerHTML = s.ziehungen.map(z => `<li><span><b>${esc(z.name)}</b>: ${z.shiny ? '✨ ' : ''}${esc(z.item)} <small>${esc(z.seltenheit)}${z.neu ? ` · neu, ${z.verschiedene} von ${z.alle}` : ''}</small></span><small>${esc(new Date(z.zeit).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' }))}</small></li>`).join('') || '<li class="hinweis">Seit dem Start des Servers noch keine.</li>';
    },
  };
}

// ---------- Subathon-Timer ----------
function fsSubathon(box) {
  const STAND = { idle: 'noch nicht gestartet', running: 'läuft', paused: 'pausiert', ended: 'abgelaufen' };
  box.innerHTML = `<p class="fs-uhr"></p><p class="hinweis fs-info"></p>
    <div class="db-tasten"><button data-tun="umschalten" class="primaer"></button><button data-dazu="1m">+1 min</button><button data-dazu="5m">+5 min</button><button data-dazu="10m">+10 min</button><button data-dazu="30m">+30 min</button></div>
    <form class="db-senden"><input name="dauer" autocomplete="off" placeholder="Dauer, z. B. 5m oder 1h30m" aria-label="Dauer"><button name="was" value="plus">Dazu</button><button name="was" value="minus">Abziehen</button><button name="was" value="setzen">Setzen</button></form>
    <h3>Happy Hour</h3>
    <form class="db-senden"><input name="faktor" type="number" min="1.1" max="100" step="0.1" value="2" aria-label="Faktor"><input name="dauer" autocomplete="off" value="30m" aria-label="Dauer"><button name="was" value="happyAn">Starten</button><button name="was" value="happyAus">Beenden</button></form>
    <div class="db-tasten fs-unten"><button data-tun="platzhalter"></button><button data-tun="sichtbar"></button><button data-tun="reset" class="gefahr">Zurücksetzen</button></div>`;
  const q = s => box.querySelector(s), [zeit, happy] = box.querySelectorAll('form');
  let s = {}, seit = 0;
  const aktion = (a, wert = '') => op('module.aktion', { modul: 'subathon', aktion: a, wert });
  function sekunde() {
    q('.fs-uhr').textContent = s.bekannt ? fsZeit((s.restMs - (s.status === 'running' ? Date.now() - seit : 0)) / 1000) : '–';
  }
  zeit.onsubmit = versuch(async e => {
    e.preventDefault();
    const was = e.submitter ? e.submitter.value : 'plus';
    if (was === 'setzen' && !confirm(`Timer auf ${zeit.dauer.value} setzen?`)) return;
    await aktion(was, zeit.dauer.value.trim());
    zeit.reset();
  });
  happy.onsubmit = versuch(async e => {
    e.preventDefault();
    if (e.submitter && e.submitter.value === 'happyAus') await aktion('happyAus');
    else await aktion('happyAn', `${happy.faktor.value} ${happy.dauer.value.replace(/\s/g, '')}`.trim());
  });
  box.querySelectorAll('[data-dazu]').forEach(b => fsKnopf(b, () => aktion('plus', b.dataset.dazu)));
  box.querySelectorAll('[data-tun]').forEach(b => fsKnopf(b, async () => {
    const t = b.dataset.tun;
    if (t === 'reset' && !confirm('Subathon-Timer zurücksetzen? Die Restzeit geht verloren.')) return;
    await aktion(t === 'platzhalter' && s.platzhalter ? 'zeitZeigen' : t === 'sichtbar' ? (s.unsichtbar ? 'einblenden' : 'ausblenden') : t);
  }));
  return {
    takt: 15, sekunde,
    // Der Timer im Overlay meldet jede Änderung selbst
    ereignis: /^General\.Custom$/, passt: e => e.args.subathon === 1 && e.args.type === 'state',
    async neu() {
      s = await op('subathon.stand');
      seit = Date.now();
      q('.fs-info').textContent = !s.bekannt ? 'Der Timer meldet sich nicht. Er läuft im Overlay „Subathon“, das dafür in OBS geöffnet sein muss.'
        : STAND[s.status] + (s.multiplikator > 1 ? `, Happy Hour ×${s.multiplikator}` : '') + (s.unsichtbar ? ', ausgeblendet' : s.platzhalter ? ', Platzhalter statt Zeit' : '');
      q('[data-tun=umschalten]').textContent = s.bekannt && s.status === 'running' ? '⏸ Pause' : '▶ Start';
      q('[data-tun=platzhalter]').textContent = s.platzhalter ? 'Zeit wieder zeigen' : 'Platzhalter statt Zeit';
      q('[data-tun=sichtbar]').textContent = s.unsichtbar ? 'Wieder einblenden' : 'Ganz ausblenden';
      box.querySelectorAll('button, input').forEach(x => { x.disabled = !s.bekannt; });
      sekunde();
    },
  };
}

// Eine der Funktionen oben in `box` zeigen und aktuell halten, solange sie zu sehen ist. Liefert eine Funktion zum Beenden.
// ---------- Einstellungen eines Programms ----------
// Welche es gibt, beschreibt das Programm selbst (sb-core/src/tooleinstellungen.rs). Geschickt wird
// nur, was hier geändert wurde; alles andere folgt weiter dem Programm.
// Auswahl für ein Feld mit einer OBS-Quelle pro Zeile (`obsQuellen` in DN_TOOLS). Die Werte stehen weiter im
// Textfeld `ta`; ohne Verbindung zu OBS tippt man die Namen dort ein. `neu` = was man anlegen kann.
const FS_OBS_STUMM = /^(image_source|color_source|slideshow|text_|monitor_capture|xshm_input|screen_capture)/;
async function fsObsLesen() {
  if (!((status.modules || {}).obs || {}).connected) return null;
  const [{ inputs }, s] = await Promise.all([dnObs('GetInputList'), dnObs('GetSceneList')]);
  const quellen = new Map(inputs.map(i => [i.inputName, { art: i.unversionedInputKind || i.inputKind || '', szenen: [] }]));
  const szenen = s.scenes.map(x => x.sceneName).reverse();
  const lesen = async (szene, name, gruppe) => {
    const { sceneItems } = await dnObs(gruppe ? 'GetGroupSceneItemList' : 'GetSceneItemList', { sceneName: name });
    await Promise.all(sceneItems.map(i => {
      const q = quellen.get(i.sourceName);
      if (q && !q.szenen.includes(szene)) q.szenen.push(szene);
      return i.isGroup ? lesen(szene, i.sourceName, true) : null;
    }));
  };
  await Promise.all(szenen.map(n => lesen(n, n).catch(() => {})));
  return { quellen, szenen, aktuell: s.currentProgramSceneName };
}
function fsObsFeld(ta, neu, obs, aktualisieren) {
  const alt = ta.parentNode.querySelector('.fs-obs');
  // beim Anlegen nicht stören
  if (alt && obs && !alt.querySelector('.fs-obsneu').hidden) return;
  if (alt) alt.remove();
  ta.hidden = !!obs && !ta.disabled;
  const hilfe = ta.parentNode.querySelector('small');
  if (hilfe) hilfe.hidden = ta.hidden;
  const box = document.createElement('div');
  box.className = 'fs-obs';
  ta.after(box);
  if (ta.disabled) return;
  if (!obs) { box.innerHTML = '<p class="hinweis">OBS ist nicht mit dem Server verbunden. Sobald es verbunden ist, wählst du die Quellen hier aus einer Liste.</p>'; return; }
  const gewaehlt = ta.value.split('\n').map(x => x.trim()).filter(Boolean);
  const setzen = l => { ta.value = l.join('\n'); ta.dispatchEvent(new Event('input', { bubbles: true })); fsObsFeld(ta, neu, obs, aktualisieren); };
  const frei = [...obs.quellen].filter(([n, q]) => !gewaehlt.includes(n) && !FS_OBS_STUMM.test(q.art));
  const option = ([n]) => `<option value="${esc(n)}">${esc(n)}</option>`;
  const gruppen = [...obs.szenen.map(s => [s, frei.filter(([, q]) => q.szenen.includes(s))]), ['', frei.filter(([, q]) => !q.szenen.length)]].filter(([, l]) => l.length);
  const app = neu.art !== 'browser_source';
  box.innerHTML = `<ul>${gewaehlt.map((n, i) => { const q = obs.quellen.get(n); return `<li data-i="${i}"><div><b>${esc(n)}</b> <small>${!q ? '⚠ gibt es in OBS nicht' : q.szenen.length ? `<span>Szene:</span> ${esc(q.szenen.join(', '))}` : 'in keiner Szene'}</small>${q && q.art === 'wasapi_process_output_capture' ? '<label>Programm <select data-app><option value="">wird geladen …</option></select></label>' : ''}</div><button type="button" class="klein" data-weg title="Aus der Liste nehmen, in OBS bleibt die Quelle">Entfernen</button></li>`; }).join('')}</ul>
    <div class="fs-obswahl"><select data-wahl aria-label="Quelle aus OBS auswählen"><option value="">Quelle aus OBS auswählen …</option>${gruppen.map(([s, l]) => `<optgroup label="${s ? esc(s) : 'In keiner Szene'}">${l.map(option).join('')}</optgroup>`).join('')}</select><button type="button" data-neu>+ Neue Quelle anlegen</button></div>
    <div class="fs-obsneu" hidden>
      <label>Name der Quelle <input type="text" data-name autocomplete="off"></label>
      <label>Szene <select data-szene>${obs.szenen.map(s => `<option value="${esc(s)}" ${s === obs.aktuell ? 'selected' : ''}>${esc(s)}</option>`).join('')}</select></label>
      ${app ? '' : `<label>Adresse des Players <input type="text" data-url value="${esc(neu.url)}" autocomplete="off" spellcheck="false"></label>`}
      <p class="hinweis">${app ? 'Legt eine Anwendungsaudioaufnahme an. Danach wählst du das Programm aus, dessen Ton du haben willst.' : 'Legt eine Browserquelle an, deren Ton über OBS läuft. Die Adresse gilt, wenn OBS und das Programm auf demselben PC laufen.'}</p>
      <div><button type="button" class="primaer" data-anlegen>In OBS anlegen</button> <button type="button" data-ab>Abbrechen</button></div>
    </div>`;
  const q = s => box.querySelector(s), feld = q('.fs-obsneu');
  q('[data-wahl]').onchange = e => { if (e.target.value) setzen([...gewaehlt, e.target.value]); };
  box.querySelectorAll('[data-weg]').forEach(b => { b.onclick = () => setzen(gewaehlt.filter((_, i) => i !== Number(b.closest('li').dataset.i))); });
  q('[data-neu]').onclick = () => {
    let name = neu.name;
    for (let n = 2; obs.quellen.has(name); n++) name = `${neu.name} ${n}`;
    feld.hidden = false; q('.fs-obswahl').hidden = true;
    q('[data-name]').value = name; q('[data-name]').focus();
  };
  const zu = () => { feld.hidden = true; q('.fs-obswahl').hidden = false; };
  q('[data-ab]').onclick = zu;
  const anlegen = q('[data-anlegen]');
  anlegen.onclick = versuch(async () => {
    const inputName = q('[data-name]').value.trim(), sceneName = q('[data-szene]').value;
    if (!inputName) throw new Error('Bitte einen Namen für die Quelle eingeben.');
    let inputSettings = {};
    if (!app) {
      const url = q('[data-url]').value.trim();
      if (!/^https?:\/\/\S+$/.test(url)) throw new Error('Die Adresse muss mit http:// oder https:// anfangen.');
      inputSettings = { url, width: 300, height: 100, reroute_audio: true, shutdown: false, restart_when_active: false };
    }
    anlegen.disabled = true;
    try {
      if (app && !(await dnObs('GetInputKindList')).inputKinds.includes(neu.art)) throw new Error('Anwendungsaudioaufnahmen gibt es nur in OBS unter Windows.');
      if ((await dnObs('GetInputList')).inputs.some(i => i.inputName === inputName)) throw new Error(`Eine Quelle „${inputName}“ gibt es in OBS schon.`);
      await dnObs('CreateInput', { sceneName, inputName, inputKind: neu.art, inputSettings, sceneItemEnabled: true });
    } finally { anlegen.disabled = false; }
    zu();
    obs.quellen.set(inputName, { art: neu.art, szenen: [sceneName] });
    setzen([...gewaehlt, inputName]);
    toast('In OBS angelegt. Jetzt noch speichern.');
    aktualisieren();
  });
  // Enter soll hier anlegen und nicht die Einstellungen speichern
  feld.onkeydown = e => { if (e.key === 'Enter' && e.target.matches('input')) { e.preventDefault(); anlegen.click(); } };
  box.querySelectorAll('[data-app]').forEach(async w => {
    const inputName = gewaehlt[w.closest('li').dataset.i];
    try {
      const [{ propertyItems }, { inputSettings }] = await Promise.all([dnObs('GetInputPropertiesListPropertyItems', { inputName, propertyName: 'window' }), dnObs('GetInputSettings', { inputName })]);
      const jetzt = inputSettings.window || '', l = propertyItems.filter(p => p.itemValue);
      // Das gewählte Programm läuft vielleicht gerade nicht
      if (jetzt && !l.some(p => p.itemValue === jetzt)) l.unshift({ itemName: jetzt, itemValue: jetzt });
      w.innerHTML = `<option value="">Programm auswählen …</option>${l.map(p => `<option value="${esc(p.itemValue)}">${esc(p.itemName)}</option>`).join('')}`;
      w.value = jetzt;
      w.onchange = versuch(async () => { if (w.value) { await dnObs('SetInputSettings', { inputName, inputSettings: { window: w.value } }); toast('In OBS übernommen'); } });
    } catch { w.closest('label').remove(); }
  });
}

const fsEinstellungen = t => box => {
  box.innerHTML = `<div class="fs-weg" hidden>${fsNichtDa(t.name)}</div>
    <div class="fs-alt" hidden><p class="dn-warn">Um die Einstellungen hier zu bearbeiten, brauchst du mindestens Version ${esc(t.einstAb)} des Programms und eine bestehende Verbindung.</p><p><a class="knopf klein" href="https://github.com/${esc(t.repo)}/releases" target="_blank" rel="noopener">Programm herunterladen</a></p></div>
    <form class="fs-einst" hidden>
      <p class="dn-warn fs-gesperrt" hidden>Im Programm sind Änderungen über den Server ausgeschaltet, darum kannst du hier nur nachsehen.</p>
      <div class="fs-gruppen"></div>
      <div class="fs-speichern" hidden><span class="fs-anzahl"></span><button type="button" data-verwerfen>Verwerfen</button><button class="primaer">Speichern</button></div>
    </form>`;
  const q = s => box.querySelector(s), form = q('form'), leiste = q('.fs-speichern');
  const englisch = document.documentElement.lang === 'en';
  const text = x => x == null ? '' : typeof x === 'string' ? x : englisch ? x.en : x.de;
  let bauplan = '', felder = new Map(), speichert = false, obs = null;
  const obsFelder = Object.entries(t.obsQuellen || {});
  const neueWerte = new Map();   // hier geändert, noch nicht gespeichert
  const gleich = (a, b) => JSON.stringify(a) === JSON.stringify(b);

  function eingabe(f, id) {
    const a = `id="${id}" data-feld="${esc(f.id)}" ${f.hilfe ? `aria-describedby="${id}-h"` : ''}`;
    const grenze = ['min', 'max'].filter(k => f[k] != null).map(k => `${k}="${Number(f[k])}"`).join(' ');
    switch (f.art) {
      case 'schalter': return `<label class="schalter"><input type="checkbox" ${a}><i></i></label>`;
      case 'zahl': return `<span class="fs-einheit"><input type="number" ${a} ${grenze} step="${f.schritt ? Number(f.schritt) : 'any'}" required>${f.einheit ? ` ${esc(text(f.einheit))}` : ''}</span>`;
      case 'auswahl': return `<select ${a}>${f.optionen.map(o => `<option value="${esc(o.id)}">${esc(text(o.name))}</option>`).join('')}</select>`;
      case 'mehrzeilig': return `<textarea ${a} rows="4"></textarea>`;
      case 'farbe': return `<input type="color" ${a}>`;
      case 'matrix': return !(f.zeilen || []).length ? '<p class="hinweis">Noch keine Einträge.</p>'
        : `<div class="fs-matrix"><table class="tabelle"><thead><tr><th></th>${f.spalten.map(s => `<th>${esc(text(s.name))}</th>`).join('')}</tr></thead><tbody>${f.zeilen.map(z => `<tr><th>${esc(text(z.name))}</th>${f.spalten.map(s =>
          `<td><input type="checkbox" data-feld="${esc(f.id)}" data-zeile="${esc(z.id)}" data-spalte="${esc(s.id)}" aria-label="${esc(text(z.name))}: ${esc(text(s.name))}"></td>`).join('')}</tr>`).join('')}</tbody></table></div>`;
      case 'geheim': return `<span class="hinweis">${f.gesetzt ? 'eingetragen, ändern nur im Programm' : 'nicht eingetragen, geht nur im Programm'}</span>`;
      default: return `<${f.art === 'info' ? 'span' : 'input type="text" autocomplete="off"'} ${a}>${f.art === 'info' ? '</span>' : ''}`;
    }
  }
  function bauen(gruppen) {
    const offen = new Set([...form.querySelectorAll('.fs-gruppen details[open]')].map(d => d.dataset.titel)), erste = !bauplan;
    q('.fs-gruppen').innerHTML = gruppen.map((g, i) => `<details data-titel="${esc(text(g.titel))}" ${(erste ? i === 0 : offen.has(text(g.titel))) ? 'open' : ''}><summary>${esc(text(g.titel))}</summary>
      ${g.hilfe ? `<p class="hinweis">${esc(text(g.hilfe))}</p>` : ''}
      ${g.felder.map((f, j) => { const id = `fe-${t.id}-${i}-${j}`; return `<div class="fs-einstzeile ${['matrix', 'mehrzeilig'].includes(f.art) ? 'breit' : ''}"><div><label for="${id}">${esc(text(f.name))}</label>${f.hilfe ? `<small id="${id}-h">${esc(text(f.hilfe))}</small>` : ''}</div>${eingabe(f, id)}</div>`; }).join('')}</details>`).join('');
  }
  const wertVon = f => neueWerte.has(f.id) ? neueWerte.get(f.id) : f.wert;
  function fuellen() {
    form.querySelectorAll('[data-feld]').forEach(el => {
      const f = felder.get(el.dataset.feld), w = wertVon(f);
      if (f.art === 'matrix') {
        const neu = ((neueWerte.get(f.id) || {})[el.dataset.zeile] || {})[el.dataset.spalte];
        el.checked = neu ?? !!((f.wert || {})[el.dataset.zeile] || {})[el.dataset.spalte];
      } else if (f.art === 'schalter') el.checked = !!w;
      else if (f.art === 'info') el.textContent = w == null || w === '' ? '–' : String(w);
      else if (document.activeElement !== el || !neueWerte.has(f.id)) {
        // Farbwähler brauchen kleine Buchstaben, sonst wirkt das Feld geändert
        const s = f.art === 'farbe' ? String(w || '#000000').toLowerCase() : w ?? '';
        if (el.value !== String(s)) el.value = s;
      }
    });
    const n = neueWerte.size;
    leiste.hidden = !n;
    q('.fs-anzahl').textContent = n === 1 ? '1 Änderung' : `${n} Änderungen`;
  }
  function uebernehmen(s) {
    q('.fs-weg').hidden = s.verbunden;
    q('.fs-alt').hidden = !s.verbunden || s.bekannt;
    form.hidden = !s.bekannt;
    if (!s.bekannt) return;
    q('.fs-gesperrt').hidden = s.aenderbar;
    felder = new Map(s.gruppen.flatMap(g => g.felder).map(f => [f.id, f]));
    for (const [id, w] of neueWerte) {
      const f = felder.get(id);
      if (!f || f.art !== 'matrix' && gleich(f.wert, w)) neueWerte.delete(id);
    }
    // Nur neu zeichnen, wenn sich mehr als die Werte geändert hat, sonst verliert man beim Tippen den Fokus
    const plan = JSON.stringify([s.aenderbar, s.gruppen], (k, v) => k === 'wert' ? undefined : v);
    if (plan !== bauplan) { bauen(s.gruppen); bauplan = plan; }
    form.querySelectorAll('.fs-gruppen :is(input, select, textarea)').forEach(el => { el.disabled = !s.aenderbar; });
    fuellen();
    obsZeigen();
  }
  function obsZeigen() {
    for (const [id, was] of obsFelder) {
      const ta = form.querySelector(`textarea[data-feld="${id}"]`);
      if (ta && document.activeElement !== ta && !(ta.parentNode.contains(document.activeElement) && document.activeElement.closest('.fs-obs'))) fsObsFeld(ta, was, obs, obsLesen);
    }
  }
  async function obsLesen() {
    obs = await fsObsLesen().catch(() => null);
    obsZeigen();
  }
  async function neu() {
    const [s] = await Promise.all([op('tools.einstellungen', { tool: t.id }), obsFelder.length ? fsObsLesen().catch(() => null).then(o => { obs = o; }) : null]);
    if (!speichert) uebernehmen(s);
  }
  form.addEventListener('input', e => {
    const el = e.target, f = felder.get(el.dataset.feld);
    if (!f) return;
    if (f.art === 'matrix') {
      const { zeile, spalte } = el.dataset, alt = !!((f.wert || {})[zeile] || {})[spalte];
      const m = { ...neueWerte.get(f.id) }, z = { ...m[zeile], [spalte]: el.checked };
      if (alt === el.checked) delete z[spalte];
      if (Object.keys(z).length) m[zeile] = z; else delete m[zeile];
      if (Object.keys(m).length) neueWerte.set(f.id, m); else neueWerte.delete(f.id);
    } else {
      const w = f.art === 'schalter' ? el.checked : f.art === 'zahl' ? (el.value === '' ? null : Number(el.value)) : el.value;
      if (gleich(w, f.art === 'farbe' ? String(f.wert).toLowerCase() : f.wert)) neueWerte.delete(f.id); else neueWerte.set(f.id, w);
    }
    fuellen();
  });
  // ungültige Eingaben in einer zugeklappten Gruppe zeigen
  form.addEventListener('invalid', e => { const d = e.target.closest('details'); if (d) d.open = true; }, true);
  q('[data-verwerfen]').onclick = () => { neueWerte.clear(); document.activeElement.blur(); fuellen(); obsZeigen(); };
  form.onsubmit = versuch(async e => {
    e.preventDefault();
    if (speichert || !neueWerte.size) return;
    const knopf = leiste.querySelector('.primaer'), werte = Object.fromEntries(neueWerte);
    speichert = knopf.disabled = true;
    try {
      const r = await op('tools.einstellungenAendern', { tool: t.id, werte });
      if (r.fehler) throw new Error(text(r.fehler));
      // was währenddessen weitergetippt wurde, bleibt offen
      for (const [id, w] of Object.entries(werte)) if (gleich(neueWerte.get(id), w)) neueWerte.delete(id);
      uebernehmen(r);
      toast('Gespeichert');
    } finally { speichert = knopf.disabled = false; }
  });
  return { takt: 30, ereignis: /^Tools\.(Einstellungen|Stand)$/, passt: d => d.event !== 'Tools.Einstellungen' || !d.args || d.args.tool === t.id, neu };
};

function fsBinden(box, bau) {
  box.innerHTML = '<p class="db-fehler" role="status"></p><div class="db-inhalt"></div>';
  const l = bau(box.querySelector('.db-inhalt')), fehler = box.querySelector('.db-fehler');
  let zuletzt = 0, warten = null;
  const sichtbar = () => !document.hidden && box.getClientRects().length > 0;
  const laden = async () => {
    zuletzt = Date.now();
    try { await l.neu(); fehler.textContent = ''; } catch (e) { fehler.textContent = e.message; }
  };
  const uhr = setInterval(() => {
    if (!sichtbar()) return;
    if (l.sekunde) l.sekunde();
    if (Date.now() - zuletzt >= l.takt * 1000) laden();
  }, 1000);
  const hoeren = e => {
    if (warten || !sichtbar() || !l.ereignis.test(e.detail.event) || l.passt && !l.passt(e.detail)) return;
    warten = setTimeout(() => { warten = null; laden(); }, 250);
  };
  document.addEventListener('ereignis', hoeren);
  laden();
  return () => { clearInterval(uhr); clearTimeout(warten); document.removeEventListener('ereignis', hoeren); };
}
