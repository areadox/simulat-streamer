// Checkliste vor dem Livegehen (eigener Tab): eigene Punkte zum Abhaken und Prüfungen des
// Servers (sb-multistream/src/startcheck.rs). Der Startknopf zeigt sie, solange etwas offen ist.
'use strict';

const Startcheck = (() => {
  let stand = null;

  const holen = async () => stand = await op('startcheck.get');
  const haken = (id, ok) => op('startcheck.haken', { id, ok });
  const geprueft = l => `<ul class="sc-liste">${l.map(p => `<li class="${p.ok ? 'sc-ok' : 'sc-offen'}"><i aria-label="${p.ok ? 'in Ordnung' : 'offen'}">${p.ok ? '✓' : '✗'}</i><span>${esc(p.anzeige)}${p.hinweis ? ` <small class="hinweis">${esc(p.hinweis)}</small>` : ''}</span></li>`).join('')}</ul>`;
  const offene = () => stand.punkte.concat(stand.automatisch).filter(p => !p.ok).length;
  const knopfText = () => !stand || !stand.an ? 'Checkliste' : offene() ? `Checkliste: ${offene()} offen` : 'Checkliste ✓';

  // Fenster mit der Liste; true = der Multistream soll starten
  function fenster() {
    return new Promise(fertig => {
      const d = $('#dialog'), f = $('#dialog-form');
      f.innerHTML = `<h2>Bereit für den Stream?</h2>
        <h3>Das prüft der Server</h3><div data-auto></div>
        ${stand.punkte.length ? `<h3>Zum Abhaken</h3><div class="sc-punkte">${stand.punkte.map(p => `<label><input type="checkbox" data-id="${esc(p.id)}" ${p.ok ? 'checked' : ''}> ${esc(p.anzeige)}</label>`).join('')}</div>` : ''}
        <p class="hinweis">Die Liste änderst du unter <a href="#checkliste">Checkliste</a>.</p>
        <div class="knoepfe"><button type="button" data-los></button><button value="">Schließen</button></div>`;
      const zeigen = () => {
        f.querySelector('[data-auto]').innerHTML = geprueft(stand.automatisch);
        const n = offene(), los = f.querySelector('[data-los]');
        los.textContent = n ? `Trotzdem starten (${n} offen)` : '▶ Multistream starten';
        los.classList.toggle('primaer', !n);
      };
      zeigen();
      // kein Absendeknopf: Enter auf einem Haken soll nicht live gehen
      f.querySelector('[data-los]').onclick = () => d.close('ok');
      f.querySelectorAll('[data-id]').forEach(c => c.onchange = versuch(async () => {
        const p = stand.punkte.find(x => x.id === c.dataset.id);
        p.ok = c.checked;
        zeigen();
        try { await haken(p.id, p.ok); } catch (e) { p.ok = c.checked = !p.ok; zeigen(); throw e; }
      }));
      f.querySelector('a').onclick = () => d.close('');
      // was man gerade in OBS oder bei den Zielen richtet, soll gleich grün werden
      const takt = setInterval(async () => {
        try { stand.automatisch = (await op('startcheck.get')).automatisch; zeigen(); } catch { /* nächster Versuch */ }
      }, 3000);
      d.onclose = () => { clearInterval(takt); fertig(d.returnValue === 'ok'); };
      d.returnValue = '';
      d.showModal();
    });
  }

  // Vor dem Start: nur fragen, wenn noch etwas offen ist. Ein Fehler hier darf den Start nicht verhindern
  async function darfStarten() {
    try { await holen(); } catch (e) { toast(e.message, true); return true; }
    return !stand.an || !offene() || fenster();
  }

  // ---------- Tab „Checkliste“ ----------
  const box = () => $('#checkliste');
  const zeile = p => `<div class="sc-zeile" data-id="${esc(p.id)}"><input type="checkbox" ${p.ok ? 'checked' : ''} aria-label="abgehakt">
    <input data-text maxlength="120" value="${esc(p.anzeige)}" aria-label="Punkt">
    <button type="button" class="klein" data-hoch title="nach oben" aria-label="nach oben">↑</button><button type="button" class="klein" data-runter title="nach unten" aria-label="nach unten">↓</button>
    <button type="button" class="klein gefahr" data-weg title="Punkt entfernen" aria-label="Punkt entfernen">✕</button></div>`;

  function zeichnen() {
    box().innerHTML = `<p class="hinweis">Startest du den Multistream in der Weboberfläche oder im Dock in OBS, erscheint diese Liste, solange noch etwas offen ist. Starten kannst du trotzdem. Sobald der Stream läuft, sind alle Haken für das nächste Mal wieder weg.</p>
      <div class="formular"><label><input type="checkbox" id="sc-an" ${stand.an ? 'checked' : ''}> Vor dem Start zeigen</label></div>
      <h3>Das prüft der Server</h3><div id="sc-auto">${geprueft(stand.automatisch)}</div>
      <h3>Zum Abhaken</h3><div id="sc-punkte">${stand.punkte.map(zeile).join('') || '<p class="hinweis">Noch keine eigenen Punkte.</p>'}</div>
      <form class="sc-neu"><input name="text" maxlength="120" autocomplete="off" placeholder="z. B. Licht an" aria-label="Neuer Punkt"><button class="primaer">+ Punkt</button></form>
      <div class="knoepfe"><button id="sc-leeren">Alle Haken entfernen</button> <a class="knopf" href="#multistream">Zum Multistream</a></div>`;
    const speichern = async daten => { try { stand = await op('startcheck.speichern', daten); } finally { zeichnen(); } };
    const punkte = punkte => speichern({ punkte });
    $('#sc-an').onchange = versuch(e => speichern({ an: e.target.checked }));
    $('#sc-leeren').onclick = versuch(async () => { await op('startcheck.haken', { leeren: true }); await zeigen(); });
    box().querySelector('.sc-neu').onsubmit = versuch(async e => {
      e.preventDefault();
      const anzeige = e.target.elements.text.value.trim();
      if (!anzeige) return;
      await punkte([...stand.punkte, { anzeige }]);
      box().querySelector('.sc-neu input').focus();
    });
    box().querySelectorAll('.sc-zeile').forEach((z, i) => {
      const l = stand.punkte, tausch = j => versuch(async () => {
        if (!l[j]) return;
        const neu = [...l];
        [neu[i], neu[j]] = [neu[j], neu[i]];
        await punkte(neu);
      });
      z.querySelector('[type=checkbox]').onchange = versuch(async e => { await haken(l[i].id, e.target.checked); l[i].ok = e.target.checked; });
      z.querySelector('[data-text]').onchange = versuch(e => punkte(l.map((p, k) => k === i ? { ...p, anzeige: e.target.value } : p)));
      z.querySelector('[data-hoch]').onclick = tausch(i - 1);
      z.querySelector('[data-runter]').onclick = tausch(i + 1);
      z.querySelector('[data-weg]').onclick = versuch(() => punkte(l.filter((_, k) => k !== i)));
    });
  }
  async function zeigen() { await holen(); zeichnen(); }

  // Knopf neben „Multistream starten“ und die Prüfungen im offenen Tab auf dem Stand halten
  async function auffrischen() {
    const k = $('#ms-check'), auto = $('#sc-auto');
    if (!k && !(auto && box().classList.contains('aktiv'))) return;
    await holen();
    if ($('#ms-check')) $('#ms-check').textContent = knopfText();
    if (auto) auto.innerHTML = geprueft(stand.automatisch);
    // Haken aus dem Dock übernehmen
    if (auto) for (const p of stand.punkte) {
      const c = box().querySelector(`[data-id="${CSS.escape(p.id)}"] [type=checkbox]`);
      if (c) c.checked = p.ok;
    }
  }

  setInterval(() => { if (box().classList.contains('aktiv') && !document.hidden) auffrischen().catch(() => {}); }, 3000);

  return { darfStarten, fenster: async () => { await holen(); return fenster(); }, zeigen, auffrischen, knopfText };
})();
