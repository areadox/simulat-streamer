// Quellen in OBS je nach Spiel ein- und ausblenden, Spiele ohne Steam eintragen (sb-medien/src/spiele.rs)
// Diese Programme starten ganz Verschiedenes, da entscheidet erst der Fenstertitel
const SPIELE_SAMMEL = /^(javaw?|applicationframehost|retroarch|dolphin|pcsx2.*|rpcs3|ryujinx|cemu|scummvm|dosbox.*)\.exe$/i;

async function spieleDialog() {
  let d = await op('spiele.einstellung'), w = null;
  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst';
  dlg.innerHTML = `<h2>Spiele und Quellen in OBS</h2>
    <p class="hinweis">Startest du ein Spiel, blendet der Server seine Quelle in OBS ein und die Quellen der anderen Spiele aus. Sonst ändert er in OBS nichts.</p>
    <label class="check"><input type="checkbox" data-an ${d.an ? 'checked' : ''}> Quellen automatisch ein- und ausblenden</label>
    <div data-fehler></div>
    <div data-letzte></div>
    <div data-liste></div>
    <form class="vip-form" data-neu>
      <h3 class="vip-voll">Spiel hinzufügen</h3>
      <label>Name des Spiels <input name="spiel" list="spiele-steam" autocomplete="off" placeholder="wie bei Steam, z. B. Portal 2"></label>
      <label>Quelle in OBS <select name="quelle"></select></label>
      <label class="check vip-voll"><input type="checkbox" name="ohne"> Dieses Spiel gibt es nicht bei Steam</label>
      <p class="hinweis vip-voll" data-ohne data-keine hidden>OBS gibt die offenen Fenster nur unter Windows heraus und nur, wenn es eine Spielaufnahme oder Fensteraufnahme gibt. Ohne sie erkennt der Server das Spiel nicht.</p>
      <label class="vip-voll" data-ohne hidden>Offenes Fenster <select name="fenster"></select></label>
      <label data-ohne hidden>Programm <input name="exe" autocomplete="off" spellcheck="false" placeholder="spiel.exe"></label>
      <label data-ohne hidden>Nur wenn das im Fenstertitel steht (leer = egal) <input name="titel" autocomplete="off"></label>
      <div class="so-form-knoepfe vip-voll"><button class="primaer">Hinzufügen und speichern</button></div>
      <datalist id="spiele-steam"></datalist>
    </form>
    <div class="knoepfe"><button type="button" data-zu>Schließen</button></div>`;
  document.body.appendChild(dlg);
  const q = s => dlg.querySelector(s), f = q('[data-neu]').elements;

  // Eine Quelle, die es gerade nicht gibt, bleibt trotzdem wählbar
  const quellenOptionen = gewaehlt => {
    const l = w ? w.quellen : [], da = l.some(x => x.name === gewaehlt);
    return '<option value="">– keine –</option>' + (gewaehlt && !da ? `<option value="${esc(gewaehlt)}" selected>${esc(gewaehlt)}${w && !w.fehler ? ' ⚠' : ''}</option>` : '')
      + l.map(x => `<option value="${esc(x.name)}" ${x.name === gewaehlt ? 'selected' : ''}>${esc(x.name)} (${esc(x.szenen.join(', '))})</option>`).join('');
  };
  function letzteZeigen() {
    const l = d.letzte;
    q('[data-letzte]').innerHTML = !d.laeuft ? '<p class="hinweis">Gerade läuft kein Spiel.</p>'
      : `<p class="hinweis">Gerade läuft: <b>${esc(d.laeuft)}</b></p>` + (l && l.spiel === d.laeuft ? `<ul>${l.quellen.map(x => `<li><b>${esc(x.quelle)}</b>: ${x.stand === 'ok' ? '✓ eingeblendet' : esc(x.stand)}</li>`).join('')}</ul>` : '');
  }
  function listeZeigen() {
    q('[data-liste]').innerHTML = !d.spiele.length ? '<p class="hinweis">Noch keine Spiele eingetragen.</p>'
      : `<table class="tabelle"><thead><tr><th>Spiel</th><th>Quelle in OBS</th><th>Erkannt an</th><th></th></tr></thead><tbody>${d.spiele.map((s, i) => `<tr><td>${esc(s.spiel)}</td><td><select data-quelle="${i}" aria-label="Quelle in OBS">${quellenOptionen(s.quelle)}</select></td><td>${s.exe ? esc(s.exe) + (s.titel ? ` <small>mit „${esc(s.titel)}“ im Titel</small>` : '') : 'Steam'}</td><td class="aktionen"><button type="button" class="klein" data-weg="${i}">Entfernen</button></td></tr>`).join('')}</tbody></table>`;
    q('[data-liste]').querySelectorAll('[data-quelle]').forEach(x => { x.onchange = versuch(async () => {
      try { await speichern({ spiele: d.spiele.map((s, i) => i === Number(x.dataset.quelle) ? { ...s, quelle: x.value } : s) }); } catch (e) { listeZeigen(); throw e; }
    }); });
    q('[data-liste]').querySelectorAll('[data-weg]').forEach(x => { x.onclick = versuch(async () => {
      const n = Number(x.dataset.weg);
      if (confirm(`Spiel „${d.spiele[n].spiel}“ aus der Liste nehmen?`)) await speichern({ spiele: d.spiele.filter((_, i) => i !== n) });
    }); });
  }
  async function speichern(neu) {
    d = await op('spiele.einstellung', neu);
    letzteZeigen(); listeZeigen();
    toast('Gespeichert');
  }
  const ohneZeigen = () => {
    dlg.querySelectorAll('[data-ohne]').forEach(x => { x.hidden = !f.ohne.checked; });
    if (w && w.fenster) q('[data-keine]').hidden = true;
  };
  async function laden() {
    w = await op('spiele.auswahl');
    q('[data-fehler]').innerHTML = w.fehler ? `<p class="dn-warn">${esc(w.fehler)}</p>` : '';
    q('#spiele-steam').innerHTML = w.steam.map(n => `<option value="${esc(n)}"></option>`).join('');
    f.quelle.innerHTML = quellenOptionen(f.quelle.value);
    f.fenster.innerHTML = `<option value="">Fenster auswählen …</option>${(w.fenster || []).map((x, i) => `<option value="${i}">${esc(x.titel || x.exe)} (${esc(x.exe)})</option>`).join('')}`;
    ohneZeigen(); listeZeigen();
  }
  q('[data-an]').onchange = versuch(() => speichern({ an: q('[data-an]').checked }));
  // Das Spiel wurde vielleicht gerade erst gestartet
  f.ohne.onchange = versuch(async () => { ohneZeigen(); if (f.ohne.checked) await laden(); });
  f.fenster.onchange = () => {
    const x = f.fenster.value !== '' && w.fenster[f.fenster.value];
    if (!x) return;
    f.spiel.value = f.spiel.value.trim() || x.titel.trim();
    f.exe.value = x.exe;
    f.titel.value = SPIELE_SAMMEL.test(x.exe) ? x.titel.trim() : '';
  };
  q('[data-neu]').onsubmit = versuch(async e => {
    e.preventDefault();
    const ohne = f.ohne.checked;
    if (ohne && !f.exe.value.trim()) throw new Error('Bitte das Programm angeben, daran erkennt der Server das Spiel.');
    await speichern({ spiele: [...d.spiele, { spiel: f.spiel.value, quelle: f.quelle.value, exe: ohne ? f.exe.value : '', titel: ohne ? f.titel.value : '' }] });
    q('[data-neu]').reset();
    ohneZeigen();
  });
  q('[data-zu]').onclick = () => dlg.close();
  const uhr = setInterval(async () => { try { d = await op('spiele.einstellung'); letzteZeigen(); } catch {} }, 5000);
  dlg.addEventListener('close', () => { clearInterval(uhr); dlg.remove(); });
  letzteZeigen(); listeZeigen();
  dlg.showModal();
  await laden();
}
