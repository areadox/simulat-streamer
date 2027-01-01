// Spiele-Quelle in OBS umschalten und Spiele ohne Steam eintragen (sb-medien/src/spiele.rs)
const SPIELE_ARTEN = { game_capture: 'Spielaufnahme', window_capture: 'Fensteraufnahme', wasapi_process_output_capture: 'Anwendungsaudioaufnahme' };
// Diese Programme starten ganz Verschiedenes, da entscheidet erst der Fenstertitel
const SPIELE_SAMMEL = /^(javaw?|applicationframehost|retroarch|dolphin|pcsx2.*|rpcs3|ryujinx|cemu|scummvm|dosbox.*)\.exe$/i;

async function spieleDialog() {
  let d = await op('spiele.einstellung'), obs = null, obsFehler = '';
  const spiele = d.spiele.map(s => ({ ...s })), gewaehlt = new Set(d.quellen);
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Aufnahme in OBS und eigene Spiele</h2>
    <h3>Aufnahme umschalten</h3>
    <p class="hinweis">Startest du ein Spiel, stellt der Server die angehakten Quellen in OBS auf dessen Fenster um.</p>
    <label class="check"><input type="checkbox" data-an ${d.an ? 'checked' : ''}> Automatisch umschalten</label>
    <div data-quellen></div>
    <div data-letzte></div>
    <h3>Spiele ohne Steam</h3>
    <p class="hinweis">Ist das Fenster eines dieser Spiele offen, gilt es als gestartet: für das Overlay, die Aufnahme, die Kategorie und deine Actions. OBS muss dafür laufen.</p>
    <div data-liste></div>
    <form class="vip-form" data-neu>
      <label class="vip-voll">Offenes Fenster <select name="fenster"></select></label>
      <label>Name des Spiels <input name="spiel" autocomplete="off" placeholder="z. B. Fortnite"></label>
      <label>Programm <input name="exe" autocomplete="off" spellcheck="false" placeholder="spiel.exe"></label>
      <label class="vip-voll">Nur wenn das im Fenstertitel steht (leer = egal) <input name="titel" autocomplete="off"></label>
      <div class="so-form-knoepfe vip-voll"><button>Spiel hinzufügen</button><button type="button" data-laden>Fenster neu laden</button></div>
    </form>
    <div class="knoepfe"><button type="button" class="primaer" data-speichern>Speichern</button><button type="button" data-zu>Schließen</button></div>`;
  document.body.appendChild(dlg);
  const q = s => dlg.querySelector(s), f = q('[data-neu]').elements;

  function quellenZeigen() {
    const da = obs ? obs.quellen : [];
    const alle = [...da, ...[...gewaehlt].filter(n => !da.some(x => x.name === n)).map(name => ({ name }))];
    q('[data-quellen]').innerHTML = (obsFehler ? `<p class="dn-warn">${esc(obsFehler)}</p>` : '')
      + (alle.length ? `<div class="ms-info-ziele">${alle.map(x => `<label><input type="checkbox" value="${esc(x.name)}" ${gewaehlt.has(x.name) ? 'checked' : ''}> ${esc(x.name)}${x.art ? ` <small>${SPIELE_ARTEN[x.art]}</small>` : obs ? ' <small>⚠ gibt es in OBS nicht</small>' : ''}</label>`).join('')}</div>`
        : obs ? '<p class="dn-warn">In OBS gibt es noch keine Spielaufnahme und keine Fensteraufnahme. Leg dort eine an und öffne dieses Fenster neu. Unter Mac und Linux geht das Umschalten nicht.</p>' : '');
    q('[data-quellen]').querySelectorAll('input').forEach(i => { i.onchange = () => { gewaehlt[i.checked ? 'add' : 'delete'](i.value); }; });
  }
  function letzteZeigen() {
    const l = d.letzte;
    q('[data-letzte]').innerHTML = (d.laeuft ? `<p class="hinweis">Gerade läuft: <b>${esc(d.laeuft)}</b></p>` : '<p class="hinweis">Gerade läuft kein Spiel.</p>')
      + (l && l.spiel === d.laeuft ? `<ul>${l.quellen.map(x => `<li><b>${esc(x.quelle)}</b>: ${x.stand === 'ok' ? '✓ umgeschaltet' : esc(x.stand) || (l.sucht ? 'sucht noch nach dem Fenster' : '⚠ kein passendes Fenster gefunden. Trag das Spiel unten mit seinem Fenster ein.')}</li>`).join('')}</ul>` : '');
  }
  function listeZeigen() {
    q('[data-liste]').innerHTML = spiele.length ? `<table class="tabelle"><thead><tr><th>Spiel</th><th>Programm</th><th>Im Fenstertitel</th><th></th></tr></thead><tbody>${spiele.map((s, i) => `<tr><td>${esc(s.spiel)}</td><td class="wert">${esc(s.exe)}</td><td>${esc(s.titel) || '–'}</td><td class="aktionen"><button type="button" class="klein" data-weg="${i}">Entfernen</button></td></tr>`).join('')}</tbody></table>`
      : '<p class="hinweis">Noch keine Spiele eingetragen.</p>';
    q('[data-liste]').querySelectorAll('[data-weg]').forEach(b => { b.onclick = () => { spiele.splice(Number(b.dataset.weg), 1); listeZeigen(); }; });
  }
  async function laden() {
    try { obs = await op('spiele.fenster'); obsFehler = ''; } catch (e) { obs = null; obsFehler = e.message; }
    if (!obs) f.fenster.innerHTML = '<option value="">OBS ist nicht verbunden, bitte von Hand eintragen</option>';
    else f.fenster.innerHTML = `<option value="">Fenster auswählen …</option>${obs.fenster.map((w, i) => `<option value="${i}">${esc(w.titel || w.exe)} (${esc(w.exe)})</option>`).join('')}`;
    quellenZeigen();
  }
  f.fenster.onchange = () => {
    const w = obs && obs.fenster[f.fenster.value];
    if (!w || f.fenster.value === '') return;
    f.spiel.value = w.titel.trim();
    f.exe.value = w.exe;
    f.titel.value = SPIELE_SAMMEL.test(w.exe) ? w.titel.trim() : '';
  };
  const hinzu = () => {
    const s = { spiel: f.spiel.value.trim(), exe: f.exe.value.trim(), titel: f.titel.value.trim() };
    if (!s.spiel || !s.exe) throw new Error('Jedes Spiel braucht einen Namen und ein Programm');
    spiele.push(s);
    q('[data-neu]').reset();
    listeZeigen();
  };
  q('[data-neu]').onsubmit = versuch(async e => { e.preventDefault(); hinzu(); toast('Hinzugefügt. Jetzt noch speichern.'); });
  q('[data-laden]').onclick = versuch(laden);
  q('[data-speichern]').onclick = versuch(async () => {
    // ausgefüllt, aber nicht auf „Hinzufügen“ geklickt
    if (f.spiel.value.trim() || f.exe.value.trim()) hinzu();
    if (q('[data-an]').checked && !gewaehlt.size) throw new Error('Hake mindestens eine Quelle an, die umgeschaltet werden soll.');
    d = await op('spiele.einstellung', { an: q('[data-an]').checked, quellen: [...gewaehlt], spiele });
    letzteZeigen();
    toast('Gespeichert');
  });
  q('[data-zu]').onclick = () => dlg.close();
  const uhr = setInterval(async () => { try { d = await op('spiele.einstellung'); letzteZeigen(); } catch {} }, 5000);
  dlg.addEventListener('close', () => { clearInterval(uhr); dlg.remove(); });
  letzteZeigen(); listeZeigen();
  dlg.showModal();
  await laden();
}
