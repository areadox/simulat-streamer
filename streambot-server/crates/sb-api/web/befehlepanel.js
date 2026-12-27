// Tab „Befehle“ → „Für das Twitch-Panel“: sammelt alle Chatbefehle, die gerade etwas auslösen, und baut
// daraus einen Text zum Einfügen und Bilder zum Hochladen. Twitch hat keine Schnittstelle, um Panels von außen zu ändern.
'use strict';

const ladeBefehlePanel = (() => {
  // Auswahl und eigene Beschreibungen, gespeichert als Variable auf dem Server: {an: {id: bool}, text: {id: '…'}, kurz, hoehe}
  const SPEICHER = '__befehlePanel';
  const GRUPPEN = [['everyone', 'Für alle'], ['subscriber', 'Für Abonnenten'], ['vip', 'Für VIPs'], ['moderator', 'Für Moderatoren'], ['broadcaster', 'Nur für den Kanal']];
  const FUER_ZUSCHAUER = ['everyone', 'subscriber', 'vip'];
  const SBD_RECHT = { alle: 'everyone', abo: 'subscriber', vip: 'vip', mod: 'moderator' };
  const ZITAT_ROLLE = { 1: 'everyone', 2: 'vip', 3: 'moderator', 4: 'broadcaster' };

  let liste = [], merk = { an: {}, text: {}, kurz: false, hoehe: 600 };
  let zeit = null;

  const mitAusrufe = s => '!' + String(s).trim().replace(/^!+/, '');
  const einzeln = s => String(s || '').split(',').map(x => x.trim()).filter(Boolean);

  // Einstellungen eines Overlays; null, wenn es sie noch nicht gibt
  async function overlayJson(pfad) {
    const r = await fetch(overlayBasis() + pfad + '?v=' + Date.now(), { cache: 'no-store' });
    if (r.status === 404) return null;
    if (!r.ok) throw new Error(`${pfad} konnte nicht geladen werden`);
    return r.json();
  }

  async function sammeln() {
    const [befehle, com, pakete, offline] = await Promise.all([api('GET', 'commands'), op('community.config'), api('GET', 'overlays'), op('offline.liste')]);
    const da = name => pakete.some(p => p.name === name && p.installed);
    const neu = [];
    const dazu = (id, namen, text, recht, quelle) => { if (namen.length) neu.push({ id, namen, text, recht, quelle }); };

    for (const c of befehle) {
      if (!c.enabled || (c.plattformen || []).length && !c.plattformen.includes('twitch')) continue;
      const namen = c.commands.map(x => x.trim()).filter(Boolean);
      const wieBefehl = namen.some(n => n.replace(/^!/, '').toLowerCase() === c.name.trim().replace(/^!/, '').toLowerCase());
      dazu('befehl:' + c.id, namen, wieBefehl ? '' : c.name, c.permission, 'Eigene Befehle');
    }
    const pc = com.points, qc = com.quotes;
    if (pc.enabled) {
      dazu('punkte', einzeln(pc.commandPoints), `Zeigt deinen Stand: ${pc.name}`, 'everyone', 'Punkte');
      dazu('top', einzeln(pc.commandTop), 'Zeigt die Bestenliste', 'everyone', 'Punkte');
    }
    if (qc.enabled && qc.command.trim()) {
      const z = qc.command.trim();
      dazu('zitat', [z], 'Zufälliges Zitat, auch mit Nummer oder Suchwort', 'everyone', 'Zitate');
      dazu('zitat-neu', [z + ' add'], 'Zitat speichern: Text - Person', ZITAT_ROLLE[qc.editRole] || 'moderator', 'Zitate');
      dazu('zitat-weg', [z + ' del'], 'Zitat mit dieser Nummer löschen', ZITAT_ROLLE[qc.editRole] || 'moderator', 'Zitate');
    }
    if (offline.infobot && offline.infobot.an) {
      for (const e of offline.infobot.eintraege.filter(x => x.an)) dazu('info:' + e.frage, einzeln(e.frage).filter(f => f.startsWith('!')), 'Nur wenn kein Stream läuft', 'everyone', 'Info-Bot');
    }
    for (const m of offline.module.filter(x => x.einst && x.einst.an)) {
      for (const b of m.befehle.filter(x => !m.einst.aus.includes(x.id))) dazu(`${m.id}:${b.id}`, einzeln(m.einst.befehle[b.id]), `${b.description} (nur wenn kein Stream läuft)`, 'everyone', m.name);
    }
    if (da('soundboard-overlay')) {
      for (const e of (await sbdLaden()).eintraege) {
        if (e.befehl && e.an !== false && (e.sound || e.bild)) dazu('sound:' + e.id, [mitAusrufe(e.befehl)], e.name || '', SBD_RECHT[e.recht] || 'everyone', 'Soundboard');
      }
    }
    if (da('alert-overlay')) {
      for (const [k, a] of Object.entries((await overlayJson('alert-overlay/alerts.json') || {}).alerts || {})) {
        const aus = a && a.ausloeser;
        if (/^eigen_/.test(k) && a.aktiv !== false && aus && aus.art === 'befehl' && String(aus.wert || '').replace(/^!/, '').trim()) dazu('alert:' + k, [mitAusrufe(aus.wert)], a.name || '', 'everyone', 'Alerts');
      }
    }
    if (da('werbe-overlay')) {
      ((await overlayJson('werbe-overlay/werbung.json') || {}).werbungen || []).forEach((w, i) => {
        if (w && w.aktiv !== false) dazu('werbung:' + (w.id || i), einzeln(w.befehl), w.gross || '', 'everyone', 'Werbung');
      });
    }
    if (da('maskottchen-overlay')) {
      const einst = await overlayJson('maskottchen-overlay/einstellungen.json') || {};
      if (einst.an !== false) {
        const { befehle: mk } = await maskottchenListe(), aus = einst.aus || [];
        const TEXTE = { winken: 'Brummbyte winkt dir zu', tanzen: 'Brummbyte tanzt', umarmen: 'Brummbyte umarmt dich', brumm: 'Brummbyte brummt' };
        for (const art of new Set(Object.values(mk))) {
          if (!aus.includes(art)) dazu('maskottchen:' + art, Object.keys(mk).filter(b => mk[b] === art), TEXTE[art] || '', 'everyone', 'Maskottchen');
        }
      }
    }
    if (da('subathon-overlay')) dazu('subathon', ['!sa', '!subathon'], 'Subathon steuern: start, pause, add 10m, minus 5m …', 'moderator', 'Subathon');
    return neu;
  }

  const gewaehlt = b => merk.an[b.id] ?? FUER_ZUSCHAUER.includes(b.recht);
  // Zeichen, die in Markdown etwas bedeuten; eigene Beschreibungen bleiben, damit dort Links gehen
  const roh = s => String(s).replace(/([\\`*_[\]<>~])/g, '\\$1');

  const auswahl = () => GRUPPEN.map(([recht, name]) => [name, liste.filter(b => b.recht === recht && gewaehlt(b))]).filter(([, l]) => l.length);

  function text() {
    const zeilen = [], gruppen = auswahl();
    for (const [name, l] of gruppen) {
      if (zeilen.length) zeilen.push('');
      if (gruppen.length > 1) zeilen.push(`**${name}**`, '');
      if (merk.kurz) { zeilen.push(l.map(b => roh(b.namen[0])).join(' · ')); continue; }
      for (const b of l) {
        const t = merk.text[b.id] || roh(b.text);
        zeilen.push(`- **${b.namen.map(roh).join(', ')}**${t ? ': ' + t : ''}`);
      }
    }
    return zeilen.join('\n');
  }
  // ---------- Bilder ----------
  // Twitch zeigt Panels 320 Pixel breit; breitere Bilder rechnet es herunter, dann wird die Schrift unscharf.
  const BREITE = 320, RAND = 16, INNEN = BREITE - 2 * RAND, KOPF = 50, FUSS = 14, MAX_ZEILEN = 6;
  // Markdown aus eigenen Beschreibungen weglassen, im Bild bleibt nur der Text
  const ohneMarkdown = s => s.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/\*\*|~~|`/g, '').replace(/\\([\\`*_[\]<>~])/g, '$1');

  function umbrechen(g, t, max = MAX_ZEILEN) {
    const zeilen = [];
    let z = '';
    for (let wort of t.split(/\s+/).filter(Boolean)) {
      if (z && g.measureText(z + ' ' + wort).width <= INNEN) { z += ' ' + wort; continue; }
      if (z) zeilen.push(z);
      // zu lange Wörter (Adressen) hart trennen
      while (g.measureText(wort).width > INNEN) {
        const zeichen = [...wort];
        let n = zeichen.length;
        while (n > 1 && g.measureText(zeichen.slice(0, n).join('')).width > INNEN) n--;
        zeilen.push(zeichen.slice(0, n).join(''));
        wort = zeichen.slice(n).join('');
      }
      z = wort;
    }
    if (z) zeilen.push(z);
    return zeilen.length > max ? [...zeilen.slice(0, max - 1), zeilen[max - 1].replace(/.{0,2}$/u, '…')] : zeilen;
  }

  // Ein Bild oder mehrere, wenn die Liste höher wird als erlaubt
  function bilder() {
    const familie = getComputedStyle(document.body).fontFamily;
    const ART = {
      gruppe: { font: `600 12px ${familie}`, farbe: '#ff2bd6', hoch: 17 },
      befehl: { font: `700 15px ${familie}`, farbe: '#00e5ff', hoch: 20 },
      luft: { font: `13px ${familie}`, farbe: '#e6e8ef', hoch: 8 },
      text: { font: `13px ${familie}`, farbe: '#e6e8ef', hoch: 17 },
    };
    const mess = document.createElement('canvas').getContext('2d');
    const teil = (art, t, max) => { mess.font = ART[art].font; return umbrechen(mess, t, max).map(z => ({ art, z })); };
    // Blöcke bleiben beim Aufteilen ganz; eine Überschrift gehört zum ersten Befehl darunter
    const bloecke = [], gruppen = auswahl();
    for (const [name, l] of gruppen) {
      let kopf = gruppen.length > 1 ? teil('gruppe', name) : [];
      // Kurzfassung: Befehle hintereinander, aufgeteilt wird nach jeder Zeile
      const zeilen = merk.kurz ? teil('befehl', l.map(b => b.namen[0]).join(', '), Infinity).map(z => [z])
        : l.map(b => [...teil('befehl', b.namen.join(', ')), ...teil('text', ohneMarkdown(merk.text[b.id] || '') || b.text)]);
      for (const z of zeilen) { bloecke.push([...kopf, ...z]); kopf = []; }
      if (merk.kurz) bloecke.at(-1).push({ art: 'luft', z: '' });
    }
    const abstand = merk.kurz ? 2 : 8, hoch = b => b.reduce((s, x) => s + ART[x.art].hoch, abstand);
    const seiten = [];
    let platz = 0;
    for (const b of bloecke) {
      if (!seiten.length || platz + hoch(b) > merk.hoehe - KOPF - FUSS) { seiten.push([]); platz = 0; }
      seiten.at(-1).push(b);
      platz += hoch(b);
    }
    return seiten.map((s, i) => {
      const c = document.createElement('canvas');
      c.width = BREITE;
      c.height = KOPF + FUSS + s.reduce((sum, b) => sum + hoch(b), 0);
      const g = c.getContext('2d');
      g.fillStyle = '#0d0f17'; g.fillRect(0, 0, c.width, c.height);
      g.fillStyle = '#161a26'; g.fillRect(0, 0, c.width, KOPF - 12);
      g.fillStyle = '#00e5ff'; g.fillRect(0, KOPF - 14, c.width, 2);
      g.textBaseline = 'middle';
      g.font = `700 17px ${familie}`; g.fillStyle = '#e6e8ef';
      g.fillText('Chatbefehle', RAND, 19);
      if (seiten.length > 1) { g.font = ART.text.font; g.textAlign = 'right'; g.fillText(`${i + 1}/${seiten.length}`, BREITE - RAND, 19); g.textAlign = 'left'; }
      let y = KOPF;
      for (const b of s) {
        for (const { art, z } of b) {
          g.font = ART[art].font; g.fillStyle = ART[art].farbe;
          g.fillText(z, RAND, y + ART[art].hoch / 2);
          y += ART[art].hoch;
        }
        y += abstand;
      }
      return c;
    });
  }
  function bilderZeigen() {
    const l = bilder();
    $('#bp-bilder').replaceChildren(...l.map((c, i) => {
      const name = l.length > 1 ? `twitch-panel-${i + 1}.png` : 'twitch-panel.png', box = document.createElement('div');
      box.innerHTML = `<img alt="Panel-Bild ${i + 1}"><a class="knopf primaer" download="${name}">${l.length > 1 ? `Bild ${i + 1} herunterladen` : 'Bild herunterladen'}</a>`;
      box.querySelector('img').src = box.querySelector('a').href = c.toDataURL('image/png');
      return box;
    }));
  }

  function vorschau() {
    bilderZeigen();
    const t = text();
    $('#bp-text').value = t;
    $('#bp-laenge').textContent = `${[...t].length} Zeichen`;
    $('#bp-kopieren').disabled = !t;
  }
  async function speichern() {
    clearTimeout(zeit); zeit = null;
    await api('PUT', 'globals/' + SPEICHER, { value: merk, persisted: true });
  }
  function merken() {
    vorschau();
    clearTimeout(zeit);
    zeit = setTimeout(versuch(speichern), 500);
  }

  function zeichnen() {
    $('#bp-liste').innerHTML = GRUPPEN.map(([recht, name]) => {
      const l = liste.filter(b => b.recht === recht);
      return !l.length ? '' : `<tr class="bp-gruppe"><th colspan="3">${name}</th></tr>` + l.map(b => `<tr>
        <td><input type="checkbox" id="bp-an-${esc(b.id)}" data-bp-an="${esc(b.id)}" ${gewaehlt(b) ? 'checked' : ''}></td>
        <td><label for="bp-an-${esc(b.id)}"><b>${esc(b.namen.join(', '))}</b><br><small class="hinweis">${esc(b.quelle)}</small></label></td>
        <td><input data-bp-text="${esc(b.id)}" value="${esc(merk.text[b.id] || '')}" placeholder="${esc(b.text || 'Beschreibung')}" aria-label="Beschreibung für ${esc(b.namen[0])}"></td></tr>`).join('');
    }).join('') || '<tr><td colspan="3" class="hinweis">Gerade ist kein Chatbefehl eingeschaltet.</td></tr>';
    $('#bp-liste').querySelectorAll('[data-bp-an]').forEach(c => c.onchange = () => { merk.an[c.dataset.bpAn] = c.checked; merken(); });
    $('#bp-liste').querySelectorAll('[data-bp-text]').forEach(i => i.oninput = () => {
      const t = i.value.trim();
      if (t) merk.text[i.dataset.bpText] = t; else delete merk.text[i.dataset.bpText];
      merken();
    });
    $('#bp-kurz').checked = merk.kurz;
    $('#bp-kurz').onchange = e => { merk.kurz = e.target.checked; merken(); };
    $('#bp-hoehe').value = merk.hoehe;
    $('#bp-hoehe').onchange = e => { merk.hoehe = Number(e.target.value); merken(); };
    $('#bp-kopieren').onclick = versuch(async () => { await kopieren(text()); toast('Kopiert, jetzt bei Twitch einfügen'); });
    const kanal = ((status.modules.twitch || {}).broadcaster || {}).login;
    $('#bp-twitch').href = 'https://www.twitch.tv/' + (kanal ? encodeURIComponent(kanal) + '/about' : '');
    vorschau();
  }

  return async () => {
    if (zeit) await speichern();   // letzte Änderung nicht mit dem alten Stand überschreiben
    const [l, g] = await Promise.all([sammeln(), api('GET', 'globals?persisted=true')]);
    const m = g[SPEICHER] || {};
    liste = l;
    merk = { an: { ...m.an }, text: { ...m.text }, kurz: m.kurz === true, hoehe: m.hoehe === 300 ? 300 : 600 };
    await document.fonts.ready;
    zeichnen();
  };
})();
