// Seite „OBS“: alles, was der Server in OBS einstellt. Verbindung, Mikrofon je Szene
// (sb-multistream/src/mikrofon.rs), Spiele und ihre Quellen (spiele.js), Overlays je Szene.
'use strict';

const ladeObs = (() => {
  const offen = teil => $('#obs').classList.contains('aktiv') && teilVon('obs') === teil;

  // ---------- Verbindung ----------
  async function verbindung() {
    const o = await op('obs.status') || {};
    const box = $('#obs-verbindung');
    const text = !o.enabled ? '<span class="hinweis">nicht eingerichtet</span>' : esc(o.info || (o.connected ? 'verbunden' : 'getrennt'));
    box.innerHTML = `<div class="karte"><h2>Verbindung zu OBS</h2>
      <p>${o.enabled ? punkt(o.connected) : ''}<span>${text}</span></p>
      ${o.scene ? `<p>Gerade läuft die Szene <b>${esc(o.scene)}</b>.</p>` : ''}
      <div class="knoepfe"><button type="button" class="primaer" data-einst>Einstellen</button>${o.host ? `<button type="button" data-an>${o.enabled ? 'Ausschalten' : 'Einschalten'}</button>` : ''}</div></div>
      <div class="karte"><h2>Woanders eingestellt</h2><ul>
        <li><a href="#multistream/obs">OBS-Plugin und Streamschlüssel</a> für den Multistream</li>
        <li><a href="#overlays">Overlays</a>, auch „Adressen in OBS erneuern“</li>
        <li><a href="#vorlesen">Vorlesen</a> mit der Quelle, die nur du hörst</li></ul></div>`;
    const neu = () => setTimeout(() => { if (offen('verbindung')) verbindung().catch(() => {}); }, 1500);
    box.querySelector('[data-einst]').onclick = versuch(async () => { await ladeStatus(); await obsEinstellen(); neu(); });
    if (o.host) box.querySelector('[data-an]').onclick = versuch(async () => { await op('obs.configure', { enabled: !o.enabled }); neu(); });
  }

  // ---------- Mikrofon ----------
  const REGELN = [['an', 'Zu hören'], ['stumm', 'Stumm'], ['', 'Nicht ändern']];
  function mikrofonStand(d) {
    const o = d.obs;
    $('#obs-mikro-stand').innerHTML = !o ? `<p class="dn-warn">${esc(d.fehler)}</p>`
      : `<p>Gerade läuft die Szene <b>${esc(o.szene)}</b>.</p>` + (o.mikrofone.length
        ? `<ul>${o.mikrofone.map(m => `<li>${punkt(!m.stumm)}<b>${esc(m.name)}</b>: ${m.stumm ? 'stumm' : 'zu hören'}</li>`).join('')}</ul>`
        : '<p class="dn-warn">OBS kennt kein Mikrofon. Richte es in OBS unter Einstellungen → Audio ein.</p>');
  }
  let gezeigt = '';
  async function mikrofon(aendern) {
    const d = await op('obs.mikrofon', aendern), o = d.obs;
    if (aendern) toast('Gespeichert');
    mikrofonStand(d);
    // Auswahl und Knöpfe nur neu aufbauen, wenn sich dort etwas geändert hat
    const neu = JSON.stringify([d.mikro, d.szenen, d.abspann, o && o.alle, o && o.mikrofone.map(m => m.name)]);
    if (neu === gezeigt) return;
    gezeigt = neu;
    const namen = o ? o.mikrofone.map(m => m.name) : [];
    if (d.mikro && !namen.includes(d.mikro)) namen.push(d.mikro);
    const wahl = $('#obs-mikro-wahl');
    wahl.innerHTML = '<option value="">alle Mikrofone</option>' + namen.map(n => `<option value="${esc(n)}">${esc(n)}</option>`).join('');
    wahl.value = d.mikro;
    wahl.onchange = versuch(async () => { try { await mikrofon({ mikro: wahl.value }); } catch (f) { wahl.value = d.mikro; throw f; } });
    const inObs = o ? o.alle : [], szenen = [...new Set([...inObs, ...Object.keys(d.szenen)])];
    const liste = $('#obs-mikro-szenen');
    liste.innerHTML = szenen.map((s, i) => `<div class="obs-szene"><div><b>${esc(s)}</b>${o && !inObs.includes(s) ? ' <small>(nicht in OBS gefunden)</small>' : ''}${d.abspann && s.trim().toLowerCase() === d.abspann ? '<small>Hier schaltet der Abspann stumm. Das änderst du in den Einstellungen des Abspann-Overlays.</small>' : ''}</div>
      <div class="umschalter" role="group" aria-label="${esc(s)}">${REGELN.map(([id, name]) => `<button type="button" data-i="${i}" data-regel="${id}" class="${(d.szenen[s] || '') === id ? 'aktiv' : ''}" aria-pressed="${(d.szenen[s] || '') === id}">${name}</button>`).join('')}</div></div>`).join('')
      || '<p class="hinweis">Sobald OBS verbunden ist, stehen hier deine Szenen.</p>';
    liste.querySelectorAll('button').forEach(b => { b.onclick = versuch(() => mikrofon({ szenen: { [szenen[b.dataset.i]]: b.dataset.regel } })); });
  }

  // ---------- Overlays je Szene ----------
  const overlayName = e => {
    const [seite, teil] = e.pfad.split('?'), fest = (SEITEN_TEILE[seite] || []).find(([, t]) => t === teil);
    return fest ? fest[0] : e.name || SEITEN_NAMEN[seite] || (OV_INFO[seite.split('/')[0]] || {}).name || seite.split('/').pop().replace(/\.html?$/i, '');
  };
  let schreiben = Promise.resolve();   // eine Änderung nach der anderen
  async function overlays() {
    const box = $('#obs-overlays-liste');
    const [pakete, datei, inObs] = await Promise.all([api('GET', 'overlays'), dnLesen('overlay-szene.json', {}),
      op('obs.request', { requestType: 'GetSceneList' }).then(r => r.scenes.map(x => x.sceneName).reverse(), () => null)]);
    const weg = new Set(pakete.filter(p => !p.installed).map(p => p.name));
    const ebenen = (datei.ebenen || []).filter(e => !weg.has(e.pfad.split('/')[0]));
    if (!ebenen.length) { box.innerHTML = '<p class="hinweis">Hier steht noch nichts. Öffne einmal <a href="#overlays">Overlays</a> und ordne sie unter „Alle Overlays zusammen“ an.</p>'; return; }
    if (!inObs) { box.innerHTML = '<p class="dn-warn">OBS ist nicht verbunden, deshalb sind deine Szenen nicht bekannt.</p>'; return; }
    const an = (e, s) => e.an !== false && (!e.szenen || e.szenen.includes(s));
    box.innerHTML = `<div class="fs-matrix"><table class="tabelle"><thead><tr><th>Overlay</th>${inObs.map(s => `<th>${esc(s)}</th>`).join('')}</tr></thead><tbody>${ebenen.map((e, i) => `<tr><th>${esc(overlayName(e))}</th>${inObs.map((s, j) => `<td><input type="checkbox" data-i="${i}" data-j="${j}" aria-label="${esc(overlayName(e))}: ${esc(s)}" ${an(e, s) ? 'checked' : ''}></td>`).join('')}</tr>`).join('')}</tbody></table></div>`;
    box.querySelectorAll('input').forEach(c => { c.onchange = versuch(async () => {
      const soll = c.checked;
      const lauf = schreiben.then(() => dnSzene(l => {
        const e = l.find(x => x.pfad === ebenen[c.dataset.i].pfad);
        if (e) ovInSzene(e, inObs[c.dataset.j], soll, inObs);
      }));
      schreiben = lauf.catch(() => {});
      try { await lauf; } catch (f) { c.checked = !soll; throw f; }
      toast('Gespeichert, OBS übernimmt es nach ein paar Sekunden');
    }); });
  }

  // Was sich in OBS von selbst ändert, nachziehen. Eingaben bleiben stehen.
  setInterval(() => {
    if (offen('mikrofon')) mikrofon().catch(() => {});
    else if (offen('verbindung')) verbindung().catch(() => {});
    else if (offen('spiele')) spieleStand().catch(() => {});
  }, 5000);

  const TEILE = { verbindung, mikrofon: () => mikrofon(), spiele: () => ladeSpiele(), overlays };
  return () => TEILE[teilVon('obs')]();
})();
