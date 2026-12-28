// Eigene Programme und den Subathon-Timer bedienen: Giveaway-Tool, Jellyfin Stream Music, Chat-Collection.
// Jede Funktion füllt eine Kachel im Dashboard und liefert, wann sie sich auffrischt (siehe dashboard.js):
// `neu` lädt den Stand, `takt` in Sekunden, `ereignis` und `passt` wählen Ereignisse, `sekunde` läuft jede Sekunde.
// Dieselben Teile öffnet der Tab „Dienste“ als Fenster (fsDialog).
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

// Dieselbe Steuerung als Fenster, z. B. von der Karte im Tab „Dienste“
function fsDialog(name, bau) {
  return new Promise(zu => {
    const dlg = document.createElement('dialog');
    dlg.className = 'dn-dialog fs-dialog';
    dlg.innerHTML = `<div class="dn-dialogkopf"><h2>${esc(name)}</h2><button data-zu>Schließen</button></div><p class="db-fehler" role="status"></p><div class="db-inhalt"></div>`;
    document.body.appendChild(dlg);
    const l = bau(dlg.querySelector('.db-inhalt')), fehler = dlg.querySelector('.db-fehler');
    let zuletzt = 0, warten = null;
    const laden = async () => {
      zuletzt = Date.now();
      try { await l.neu(); fehler.textContent = ''; } catch (e) { fehler.textContent = e.message; }
    };
    const uhr = setInterval(() => { if (l.sekunde) l.sekunde(); if (Date.now() - zuletzt >= l.takt * 1000) laden(); }, 1000);
    const hoeren = e => {
      if (warten || !l.ereignis.test(e.detail.event) || l.passt && !l.passt(e.detail)) return;
      warten = setTimeout(() => { warten = null; laden(); }, 250);
    };
    document.addEventListener('ereignis', hoeren);
    dlg.addEventListener('close', () => { clearInterval(uhr); clearTimeout(warten); document.removeEventListener('ereignis', hoeren); dlg.remove(); zu(); });
    dlg.querySelector('[data-zu]').onclick = () => dlg.close();
    dlg.addEventListener('click', e => { if (e.target.closest('a[href^="#"]')) dlg.close(); });
    dlg.showModal();
    laden();
  });
}
