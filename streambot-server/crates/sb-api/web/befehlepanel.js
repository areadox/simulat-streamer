// Tab „Befehle“ → „Für das Twitch-Panel“: sammelt alle Chatbefehle, die gerade etwas auslösen, und baut
// daraus einen Text zum Einfügen. Twitch hat keine Schnittstelle, um Panels von außen zu ändern.
'use strict';

const ladeBefehlePanel = (() => {
  // Auswahl und eigene Beschreibungen, gespeichert als Variable auf dem Server: {an: {id: bool}, text: {id: '…'}, kurz}
  const SPEICHER = '__befehlePanel';
  const GRUPPEN = [['everyone', 'Für alle'], ['subscriber', 'Für Abonnenten'], ['vip', 'Für VIPs'], ['moderator', 'Für Moderatoren'], ['broadcaster', 'Nur für den Kanal']];
  const FUER_ZUSCHAUER = ['everyone', 'subscriber', 'vip'];
  const SBD_RECHT = { alle: 'everyone', abo: 'subscriber', vip: 'vip', mod: 'moderator' };
  const ZITAT_ROLLE = { 1: 'everyone', 2: 'vip', 3: 'moderator', 4: 'broadcaster' };

  let liste = [], merk = { an: {}, text: {}, kurz: false };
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

  function text() {
    const zeilen = [], gruppen = GRUPPEN.map(([recht, name]) => [name, liste.filter(b => b.recht === recht && gewaehlt(b))]).filter(([, l]) => l.length);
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
  function vorschau() {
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
    merk = { an: { ...m.an }, text: { ...m.text }, kurz: m.kurz === true };
    zeichnen();
  };
})();
