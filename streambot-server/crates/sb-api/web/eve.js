// Bilder aus EVE Online suchen und übernehmen. Eigenständige Datei: Die Einstellseite der Alerts
// lädt sie ebenfalls (alert-overlay/alerts-einstellungen.html), darum ohne Hilfen aus app.js.
(() => {
  const basis = new URL('.', document.currentScript.src).href;
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
  async function op(name, params) {
    const r = await fetch(basis + 'api/ops/' + name, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(params) });
    const d = await r.json().catch(() => null);
    if (!r.ok) throw new Error((d && d.error) || r.statusText);
    return d;
  }
  const ARTEN = { characters: 'Spieler', corporations: 'Corporation', alliances: 'Allianz' };
  const BILDER = { render: 'Großes Bild', icon: 'Symbol', bp: 'Blaupause', bpc: 'Blaupausen-Kopie', relic: 'Relikt', reaction: 'Reaktion' };

  const stil = document.createElement('style');
  stil.textContent = `
    .eve-suche { width: min(860px, 95vw); max-height: 92vh; box-sizing: border-box; background: #161a26; color: #e6e8ef; border: 1px solid #2a3047; border-radius: 10px; padding: 20px; font: 15px/1.45 system-ui, "Segoe UI", sans-serif; }
    .eve-suche::backdrop { background: rgba(0, 0, 0, .6); }
    .eve-suche h2 { margin: 0 0 6px; font-size: 18px; color: #00e5ff; }
    .eve-suche p { margin: 6px 0; color: #a4abc0; font-size: 14px; }
    .eve-suche .eve-zeile { display: flex; gap: 8px; margin: 10px 0; }
    .eve-suche input { flex: 1; min-width: 0; background: #0d0f17; color: #e6e8ef; border: 1px solid #2a3047; border-radius: 6px; padding: 8px 10px; font: inherit; }
    .eve-suche button { background: #1e2333; color: #e6e8ef; border: 1px solid #2a3047; border-radius: 6px; padding: 7px 14px; cursor: pointer; font: inherit; }
    .eve-suche button:hover, .eve-suche button:focus-visible { border-color: #00e5ff; }
    .eve-suche .eve-los { background: #00e5ff; border-color: #00e5ff; color: #00131a; font-weight: 600; }
    .eve-treffer { display: grid; grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); gap: 8px; max-height: 52vh; overflow: auto; }
    .eve-treffer.laedt { opacity: .5; pointer-events: none; }
    .eve-suche .eve-bild { display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 8px; text-align: center; }
    .eve-bild img { width: 96px; height: 96px; object-fit: contain; }
    .eve-bild b { font-size: 13px; line-height: 1.25; overflow-wrap: anywhere; font-weight: 600; }
    .eve-bild small { color: #a4abc0; font-size: 12px; }
    .eve-suche .eve-recht { font-size: 12px; }`;
  document.head.appendChild(stil);

  // Öffnet die Suche. Ergebnis: { art, id, name, bild, datei: File } oder null.
  // nur: 'characters' oder 'types'; ohneDatei: nur die Auswahl, das Bild wird nicht geladen
  window.eveSuche = (vorschlag, { nur = '', ohneDatei = false } = {}) => new Promise(fertig => {
    const dlg = document.createElement('dialog');
    dlg.className = 'eve-suche';
    const spieler = nur === 'characters';
    dlg.innerHTML = `<h2>${spieler ? 'EVE-Charakter suchen' : nur ? 'EVE-Schiff suchen' : 'EVE-Bilder suchen'}</h2>
      ${nur === 'types' ? '' : '<p>Spieler, Corporations und Allianzen brauchen den genauen, vollständigen Namen.</p>'}
      ${spieler ? '' : '<p>Bei Schiffen und Gegenständen reicht ein Teil des englischen Namens.</p>'}
      <div class="eve-zeile"><input data-q aria-label="Name" value="${esc(vorschlag || '')}"><button type="button" class="eve-los" data-los>Suchen</button></div>
      <p data-info role="status"></p>
      <div class="eve-treffer"></div>
      <div class="eve-zeile"><button type="button" data-mehr hidden>Mehr laden</button><button type="button" data-zu>Schließen</button></div>
      <p class="eve-recht">EVE Online und alle Bilder daraus gehören CCP hf. © 2014 CCP hf. All rights reserved.</p>`;
    document.body.appendChild(dlg);
    const q = s => dlg.querySelector(s);
    const box = q('.eve-treffer'), info = text => { q('[data-info]').textContent = text; };
    let ergebnis = null, seite = 1, begriff = '', lauf = 0, wieder;
    dlg.addEventListener('close', () => { clearTimeout(wieder); lauf++; dlg.remove(); fertig(ergebnis); });

    const nimm = async t => {
      box.classList.add('laedt');
      try {
        const wahl = { art: t.art, id: t.id, name: t.name, bild: t.bild };
        if (!ohneDatei) {
          const b = await op('eve.bild', wahl);
          const bytes = Uint8Array.from(atob(b.daten), c => c.charCodeAt(0));
          const slug = t.name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'bild';
          wahl.datei = new File([bytes], `eve-${slug}.${b.endung}`, { type: b.typ });
        }
        if (!dlg.open) return;
        ergebnis = wahl;
        dlg.close();
      } catch (e) { info(e.message); }
      finally { box.classList.remove('laedt'); }
    };
    const suche = async neu => {
      clearTimeout(wieder);
      const ich = ++lauf;
      if (neu) { seite = 1; begriff = q('[data-q]').value.trim(); box.textContent = ''; q('[data-mehr]').hidden = true; }
      if (begriff.length < 2) return info('Bitte mindestens zwei Zeichen eingeben.');
      info('Suche …');
      let r;
      try { r = await op('eve.suche', { q: begriff, seite, nur }); }
      catch (e) { if (ich === lauf) info(e.message); return; }
      if (ich !== lauf) return;
      if (neu) box.textContent = '';
      for (const t of r.treffer) {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'eve-bild';
        b.innerHTML = `<img src="${esc(t.vorschau)}" alt="" loading="lazy"><b>${esc(t.name)}</b><small>${esc(ARTEN[t.art] || BILDER[t.bild] || t.bild)}</small>`;
        b.onclick = () => nimm(t);
        box.appendChild(b);
      }
      q('[data-mehr]').hidden = !r.weiter;
      if (r.laedt) {
        info(`Die Liste aller Schiffe und Gegenstände wird einmalig geladen (${r.fortschritt} %). Bis dahin zählt nur der genaue Name.`);
        wieder = setTimeout(() => suche(true), 5000);
      } else if (r.listeFehlt) info(`Die Liste aller Schiffe und Gegenstände fehlt, es zählt nur der genaue Name. Grund: ${r.listeFehlt}`);
      else info(box.children.length ? '' : spieler ? 'Kein Charakter mit genau diesem Namen gefunden.' : 'Nichts gefunden.');
    };
    q('[data-los]').onclick = () => suche(true);
    q('[data-q]').onkeydown = ev => { if (ev.key === 'Enter') { ev.preventDefault(); suche(true); } };
    q('[data-q]').oninput = () => clearTimeout(wieder);
    q('[data-mehr]').onclick = () => { seite++; suche(false); };
    q('[data-zu]').onclick = () => dlg.close();
    dlg.showModal();
    q('[data-q]').focus();
    if (vorschlag) suche(true);
  });
})();
