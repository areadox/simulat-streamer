// Overlay-Passwort (WebSocket-Passwort) erzeugen und die Overlay-Adressen in den Browserquellen
// von OBS erneuern. Vom Passwort hängen in der Adresse `passwort=` und der Ordner /o/<schlüssel>/ ab.
'use strict';

const obsAdressen = (() => {
  const gleicherRechner = (a, b) => {
    const kurz = h => (/^(localhost|127\.0\.0\.1|\[?::1\]?)$/i.test(h) ? 'lokal' : h.toLowerCase());
    return kurz(a) === kurz(b);
  };
  const dekodiert = t => { try { return decodeURIComponent(t); } catch { return t; } };

  // Ordnername wie in Instance::overlay_key: Benutzername, mit Passwort dazu 16 Zeichen.
  // Auch alte Schlüssel zählen, damit sich vergessene Quellen später noch erneuern lassen.
  // „nur-…“ steht in der Adresse hochgeladener Overlays, die nur anzeigen dürfen.
  const meinSchluessel = k => k === ich.name || (k.startsWith(ich.name + '-') && /^([A-Za-z0-9]{16}|nur-[A-Za-z0-9]{32})$/.test(k.slice(ich.name.length + 1)));

  // Gehört die Adresse zu diesem Konto? Liefert den Rechner darin, sonst null.
  function meinRechner(url) {
    let u;
    try { u = new URL(url); } catch { return null; }
    const ordner = u.pathname.match(/^\/o\/([^/]+)\//);
    if (ordner) return meinSchluessel(dekodiert(ordner[1])) ? u.hostname : null;
    // Overlay von woanders (Datei, anderer Webserver), das sich mit diesem Server verbindet
    const host = u.searchParams.get('host'), endpoint = u.searchParams.get('endpoint');
    if (!host) return null;
    const ws = (status.modules && status.modules.websocket) || {};
    const passt = endpoint ? endpoint === '/u/' + ich.name
      : gleicherRechner(host, location.hostname) && u.searchParams.get('port') === String(ws.port || 8080);
    return passt ? host : null;
  }

  // Nur Ordner und Passwort tauschen, alles andere in der Adresse bleibt Zeichen für Zeichen gleich
  function erneuert(url) {
    const [, vorne, anker] = url.match(/^([^#]*)(.*)$/s);
    const frage = vorne.indexOf('?');
    const pfad = (frage < 0 ? vorne : vorne.slice(0, frage)).replace(/^(https?:\/\/[^/]+)\/o\/[^/]+\//i, (_, anfang) => anfang + ich.overlayPath);
    const teile = frage < 0 ? [] : vorne.slice(frage + 1).split('&').filter(t => t && !/^passwort=/.test(t));
    // ohne host= hängt der Server Verbindung und Passwort beim Laden selbst an
    if (ich.wsPassword && teile.some(t => t.startsWith('host='))) teile.push('passwort=' + encodeURIComponent(ich.wsPassword));
    return pfad + (teile.length ? '?' + teile.join('&') : '') + anker;
  }

  async function quellen() {
    const { inputs } = await dnObs('GetInputList', { inputKind: 'browser_source' });
    const alle = await Promise.all(inputs.map(async ({ inputName }) => {
      const { inputSettings: s } = await dnObs('GetInputSettings', { inputName });
      const url = s.is_local_file ? '' : String(s.url || '');
      return { name: inputName, url, rechner: meinRechner(url) };
    }));
    return alle.filter(q => q.rechner !== null);
  }

  // nur Buchstaben und Ziffern, weil es in Adressen steht; Bytes ab 248 fallen weg, damit alle 62 gleich häufig sind
  function zufallspasswort() {
    const zeichen = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
    let p = '';
    while (p.length < 32) for (const b of crypto.getRandomValues(new Uint8Array(32))) if (b < 248 && p.length < 32) p += zeichen[b % 62];
    return p;
  }

  const kopierKnopf = (text, was) => `<button type="button" class="klein" data-kopie="${esc(was)}">${text}</button>`;

  function ergebnis(dlg, fertig, fehler, neuesPasswort) {
    dlg.innerHTML = `<h2>Overlay-Adressen in OBS</h2>
      ${neuesPasswort ? asStandZeile('gut', 'Das neue Overlay-Passwort gilt.') : ''}
      ${fertig.length ? asStandZeile('gut', `In OBS eingetragen: <b>${fertig.map(esc).join(', ')}</b>`) : ''}
      ${fehler.map(f => asStandZeile('schlecht', `<b>${esc(f.name)}</b>: ${esc(f.text)}`)).join('')}
      <h3>Das kann der Server nicht selbst ändern</h3>
      <p>Falls du etwas davon benutzt, trage es einmal von Hand ein:</p>
      <ul>
        <li><b>Browser-Docks</b> (in OBS: Docks → Benutzerdefinierte Browser-Docks):
          ${kopierKnopf('Subathon-Dock kopieren', overlayUrl('subathon-overlay/subathon-dock.html'))} ${kopierKnopf('Multistream-Dock kopieren', overlayUrl('multistream-dock.html'))}</li>
        <li><b>Andere Szenensammlungen:</b> in OBS dorthin wechseln und <b>Adressen in OBS erneuern</b> noch einmal öffnen.</li>
        ${ich.wsPassword ? `<li><b>Andere Programme</b> am WebSocket, z. B. das Giveaway-Tool: ${kopierKnopf('Passwort kopieren', ich.wsPassword)}</li>` : ''}
      </ul>
      <div class="knoepfe"><button type="button" class="primaer" data-zu>Fertig</button></div>`;
    dlg.querySelectorAll('[data-kopie]').forEach(b => b.onclick = versuch(async () => { await kopieren(b.dataset.kopie); toast('Kopiert'); }));
    dlg.querySelector('[data-zu]').onclick = () => dlg.close();
  }

  return async function () {
    await ladeIch();
    status = await api('GET', 'status');
    const dlg = document.createElement('dialog');
    dlg.className = 'dialog';
    document.body.append(dlg);
    dlg.addEventListener('close', () => dlg.remove());

    if (!asModul('obs').connected) {
      dlg.innerHTML = `<h2>Overlay-Adressen in OBS</h2>
        <p>OBS ist gerade nicht verbunden. Öffne OBS und versuche es noch einmal. Bis dahin ändert sich nichts.</p>
        <div class="knoepfe"><button type="button" class="primaer" data-nochmal>Noch einmal versuchen</button> <button type="button" data-obs>OBS-Verbindung einstellen</button> <button type="button" data-zu>Schließen</button></div>`;
      dlg.querySelector('[data-nochmal]').onclick = versuch(async () => { dlg.close(); await obsAdressen(); });
      dlg.querySelector('[data-obs]').onclick = versuch(async () => { dlg.close(); await obsEinstellen(); });
      dlg.querySelector('[data-zu]').onclick = () => dlg.close();
      dlg.showModal();
      return;
    }

    const gefunden = await quellen(), ohne = !ich.wsPassword;
    dlg.innerHTML = `<form><h2>Overlay-Adressen in OBS</h2>
      <p>${ohne ? 'Deine Overlays haben noch kein Passwort. Der Server erzeugt eins und trägt es gleich in OBS ein.' : 'Der Server trägt die aktuellen Adressen mit deinem Overlay-Passwort in OBS ein.'}</p>
      <label class="check"><input type="checkbox" name="neu" ${ohne ? 'checked' : ''}> neues zufälliges Passwort erzeugen</label>
      ${gefunden.length ? `<h3>Diese Browserquellen werden geändert</h3>
        ${gefunden.map((q, i) => { const hier = gleicherRechner(q.rechner, location.hostname); return `<div><label class="check"><input type="checkbox" name="q${i}" ${hier ? 'checked' : ''}> <span>${esc(q.name)}${hier ? '' : ` <span class="hinweis">zeigt auf ${esc(q.rechner)}, nur anhaken, wenn das dieser Server ist</span>`}</span></label></div>`; }).join('')}
        <p class="hinweis">Die Overlays laden dabei kurz neu. Mach das am besten nicht mitten in einem Alert.</p>`
        : '<p>In der geöffneten Szenensammlung von OBS gibt es keine Browserquelle mit deinen Overlays.</p>'}
      <div class="knoepfe"><button class="primaer">In OBS eintragen</button> <button type="button" data-zu>Abbrechen</button></div></form>`;
    const f = dlg.querySelector('form'), los = f.querySelector('.primaer');
    const knopf = () => { los.disabled = !f.elements.neu.checked && !gefunden.some((_, i) => f.elements['q' + i].checked); };
    f.onchange = knopf;
    knopf();
    f.querySelector('[data-zu]').onclick = () => dlg.close();
    f.onsubmit = versuch(async e => {
      e.preventDefault();
      const neu = f.elements.neu.checked, wahl = gefunden.filter((_, i) => f.elements['q' + i].checked);
      los.disabled = true;
      try {
        if (neu) {
          await api('PUT', 'me', { wsPassword: zufallspasswort() });
          await ladeIch();
        }
      } catch (fehler) { los.disabled = false; throw fehler; }
      const fertig = [], fehler = [];
      for (const q of wahl) {
        try {
          await dnObs('SetInputSettings', { inputName: q.name, inputSettings: { url: erneuert(q.url) } });
          fertig.push(q.name);
        } catch (err) { fehler.push({ name: q.name, text: err.message }); }
      }
      ergebnis(dlg, fertig, fehler, neu);
      ladeStatus().catch(() => {});
      // die Knöpfe „Adresse kopieren“ enthalten sonst noch das alte Passwort
      ladeOverlays().catch(() => {});
    });
    dlg.showModal();
  };
})();

$('#ov-obs-adressen').onclick = versuch(obsAdressen);
