// Einstellungen des Spielautomaten (spielautomat-overlay/einstellungen.json) samt Befehl „Spielautomat“.
async function spielautomatEinstellungen() {
  const ORDNER = 'spielautomat-overlay/', EINST = ORDNER + 'einstellungen.json', BEFEHL_ID = '33333333-0000-4000-8000-000000000003';
  const EIGENE = ['11111111-0000-4000-8000-000000000010', '11111111-0000-4000-8000-000000000011'];
  const r0 = await fetch(overlayBasis() + EINST + '?v=' + Date.now(), { cache: 'no-store' });
  if (!r0.ok) throw new Error('Einstellungen nicht gefunden, bitte beim Spielautomaten im Menü ⋯ auf „Aktualisieren“ klicken');
  const einst = await r0.json();
  const [acts, befehle, gemeinschaft] = await Promise.all([api('GET', 'actions'), api('GET', 'commands'), op('community.config')]);
  const symbole = (Array.isArray(einst.symbole) ? einst.symbole : []).map(s => Object.assign({ bild: '', gewicht: 1, mal: 2, jackpot: false, action: '' }, s));
  const toene = Object.assign({ dreh: '', gewinn: '', jackpot: '', niete: '' }, einst.toene), tonDateien = {};
  const befehl = befehle.find(b => b.id === BEFEHL_ID) || befehle.find(b => b.name === 'Spielautomat');
  const alteDateien = [...symbole.map(s => s.bild), ...Object.values(toene)].filter(Boolean);
  // neu gewählte Bilder (s.datei) werden erst beim Speichern hochgeladen
  const urls = new Map();
  const bildUrl = s => {
    if (!s.datei) return s.bild ? overlayBasis() + ORDNER + pfadUrl(s.bild) : '';
    if (!urls.has(s.datei)) urls.set(s.datei, URL.createObjectURL(s.datei));
    return urls.get(s.datei);
  };
  // [Gruppe, Feld, Beschriftung, Vorgabe]
  const FARBEN = [['gehaeuse', 'Gehäuse', '#7a28c4'], ['schild', 'Schild und Hebel', '#ff2a6d'], ['rahmen', 'Rahmen, Lampen und Gewinn', '#f9f002'], ['anzeige', 'Anzeige', '#05d9e8'], ['walzen', 'Walzen', '#ffffff']];
  const TEXTE = [['aufruf', 'Wartet auf Spieler'], ['setzt', 'Einsatz ({name})'], ['spannung', 'Die ersten beiden sind gleich'], ['gewinn', 'Gewinn ({name}, {mal})'], ['jackpot', 'Jackpot (leer = ohne Banner)'], ['zurueck', 'Zwei gleiche'], ['niete', 'Nichts gewonnen']];
  const CHAT = [['gewinn', 'Gewinn'], ['zurueck', 'Zwei gleiche'], ['niete', 'Nichts gewonnen'], ['hilfe', 'Einsatz fehlt oder passt nicht'], ['zuwenig', 'Zu wenig Punkte'], ['voll', 'Zu viele warten']];
  const TOENE = [['dreh', 'Beim Drehen'], ['gewinn', 'Gewinn'], ['jackpot', 'Jackpot'], ['niete', 'Nichts gewonnen']];
  const ZAHLEN = { min: [1, 1e9, 10], max: [1, 1e9, 500], zwei: [0, 100, 1], warteschlange: [1, 100, 10], groesse: [20, 100, 75], halt: [0, 100, 100], hoehe: [0, 100, 100], drehdauer: [1, 10, 2.7], spannung: [0, 6, 1.9], anzeigedauer: [1, 15, 4] };
  const HAKEN = ['bleiben', 'hebel', 'lampen', 'muenzen'];
  const nr = (k, text, schritt = 1) => `<label>${text}<input name="${k}" type="number" min="${ZAHLEN[k][0]}" max="${ZAHLEN[k][1]}" step="${schritt}"></label>`;

  const dlg = document.createElement('dialog');
  dlg.className = 'dialog so-einst rl-einst';
  dlg.innerHTML = `<h2>Spielautomat</h2>
    <p class="hinweis">Zuschauer schreiben <code>!slot 50</code> oder <code>!slot alles</code> und setzen damit ihre Punkte. Der Automat fährt ins Bild, dreht und verschwindet wieder.</p>
    ${gemeinschaft.points.enabled ? '' : '<p class="dn-warn">Die Punkte sind ausgeschaltet, so kann niemand spielen. Einschalten kannst du sie unter <i>Community → Punkte → Einstellungen</i>.</p>'}
    <p class="hinweis">Damit niemand Einsätze mit Geld kaufen kann, gibt es für Abos, Bits und Spenden keine Punkte, solange der Automat eingeschaltet ist.</p>
    <form id="sa-form">
      <h3>Spiel</h3>
      <div class="vip-form">
        <label>Chatbefehl<input name="befehl" placeholder="!slot" autocomplete="off"></label>
        <label>Wer darf spielen?<select name="recht">${RECHTE.map(([v, t]) => `<option value="${v}">${esc(t)}</option>`).join('')}</select></label>
        ${nr('min', 'Kleinster Einsatz')}${nr('max', 'Größter Einsatz')}
        <label>Pause pro Zuschauer (Sek.)<input name="pause" type="number" min="0" max="86400"></label>
        ${nr('warteschlange', 'So viele dürfen höchstens warten')}
      </div>
      <h3>Symbole und Gewinne</h3>
      <p class="hinweis"><b>Häufigkeit</b> bestimmt, wie oft ein Bild auf einer Walze kommt. <b>Gewinn</b> ist das Vielfache des Einsatzes bei drei gleichen.</p>
      <div class="so-tabelle"><table class="tabelle rl-felder"><thead><tr><th>Bild</th><th>Häufigkeit</th><th>Gewinn ×</th><th>Chance</th><th>Jackpot</th><th>Danach</th><th></th></tr></thead><tbody id="sa-symbole"></tbody></table></div>
      <button type="button" id="sa-neu" style="margin-top:8px">+ Symbol</button>
      <input type="file" id="sa-bild" accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml" hidden>
      <div class="vip-form">
        ${nr('zwei', 'Zwei gleiche: Einsatz × (1 = zurück, 0 = nichts)', 0.1)}
        <p id="sa-quote" class="hinweis"></p>
      </div>
      <h3>Aussehen</h3>
      <div class="vip-form">
        <label>Name auf dem Schild (leer = kein Schild)<input name="titel" maxlength="30" autocomplete="off"></label>
        <label>Fährt herein von<select name="seite"><option value="unten">unten</option><option value="oben">oben</option><option value="links">links</option><option value="rechts">rechts</option></select></label>
        ${nr('groesse', 'Größe %')}${nr('halt', 'Platz waagerecht % (0 = links, 100 = rechts)')}${nr('hoehe', 'Platz senkrecht % (0 = oben, 100 = unten)')}
        <label class="check"><input name="bleiben" type="checkbox"> bleibt immer im Bild, statt wegzufahren</label>
        <label class="check"><input name="hebel" type="checkbox"> Hebel</label>
        <label class="check"><input name="lampen" type="checkbox"> Lampen</label>
        <label class="check"><input name="muenzen" type="checkbox"> Fliegende Münzen</label>
        ${FARBEN.map(([k, t]) => `<label>${t}<input name="farbe_${k}" type="color"></label>`).join('')}
      </div>
      <h3>Tempo und Ton</h3>
      <div class="vip-form">
        ${nr('drehdauer', 'Drehdauer (Sek.)', 0.1)}${nr('spannung', 'Dritte Walze länger, wenn die ersten beiden gleich sind (Sek.)', 0.1)}${nr('anzeigedauer', 'Ergebnis zeigen (Sek.)', 0.5)}
        <label>Lautstärke %<input name="lautstaerke" type="number" min="0" max="100" step="5"></label>
        <div class="vip-voll" id="sa-toene"></div>
        <input type="file" id="sa-ton" accept=".mp3,.wav,.ogg,.m4a" hidden>
      </div>
      <h3>Texte auf dem Automaten</h3>
      <div class="vip-form">${TEXTE.map(([k, t]) => `<label>${esc(t)}<input name="text_${k}" maxlength="60" autocomplete="off"></label>`).join('')}</div>
      <h3>Nachrichten im Chat</h3>
      <p class="hinweis">Leer = keine Nachricht. Platzhalter: <code>{name}</code>, <code>{einsatz}</code>, <code>{gewinn}</code>, <code>{mal}</code>, <code>{stand}</code>, <code>{punkte}</code>, bei den letzten drei auch <code>{befehl}</code>, <code>{min}</code>, <code>{max}</code>.</p>
      <div class="vip-form">${CHAT.map(([k, t]) => `<label class="vip-voll">${esc(t)}<input name="chat_${k}" maxlength="300" autocomplete="off"></label>`).join('')}</div>
      <div class="so-form-knoepfe"><button class="primaer">Speichern</button> <button type="button" id="sa-vorschau">Speichern und Vorschau</button> <button type="button" id="sa-probe">Speichern und Proberunde in OBS</button></div>
    </form>
    <div class="knoepfe" style="margin-top:12px"><button type="button" id="sa-zu">Schließen</button></div>`;
  document.body.appendChild(dlg);
  dlg.addEventListener('close', () => { urls.forEach(u => URL.revokeObjectURL(u)); anhoeren(''); dlg.remove(); });
  const q = s => dlg.querySelector(s), f = q('#sa-form').elements;
  const wert = k => { const [min, max, std] = ZAHLEN[k]; return f[k].value === '' ? std : Math.min(max, Math.max(min, Number(f[k].value))); };

  for (const k in ZAHLEN) f[k].value = einst[k] ?? ZAHLEN[k][2];
  for (const k of HAKEN) f[k].checked = k === 'bleiben' ? einst[k] === true : einst[k] !== false;
  f.titel.value = einst.titel ?? '';
  f.seite.value = einst.seite || 'unten';
  f.lautstaerke.value = Math.round((einst.lautstaerke ?? 0.5) * 100);
  for (const [k, , std] of FARBEN) f['farbe_' + k].value = (einst.farben || {})[k] || std;
  for (const [k] of TEXTE) f['text_' + k].value = (einst.texte || {})[k] || '';
  for (const [k] of CHAT) f['chat_' + k].value = (einst.chat || {})[k] || '';
  f.befehl.value = befehl ? befehl.commands[0] || '' : '!slot';
  f.recht.value = befehl ? befehl.permission : 'everyone';
  f.pause.value = befehl ? befehl.userCooldown : 30;

  // Chancen und was auf lange Sicht zurückkommt
  const prozent = x => (x * 100).toLocaleString('de-DE', { maximumFractionDigits: x < 0.001 ? 3 : 1 }) + ' %';
  const rechne = () => {
    const summe = symbole.reduce((s, x) => s + x.gewicht, 0), anteil = symbole.map(x => x.gewicht / summe);
    let zurueck = 0, zwei = 0;
    symbole.forEach((s, i) => { zurueck += anteil[i] ** 3 * s.mal; zwei += 3 * anteil[i] ** 2 * (1 - anteil[i]); });
    zurueck += zwei * wert('zwei');
    q('#sa-symbole').querySelectorAll('[data-chance]').forEach((td, i) => { td.textContent = prozent(anteil[i] ** 3); });
    const rund = Math.round(zurueck * 100);
    q('#sa-quote').innerHTML = `<span>Chance auf zwei gleiche: ${prozent(zwei)}</span><br><span>${zurueck > 1
      ? `Achtung: Auf lange Sicht bekommen die Zuschauer ${rund} % der Einsätze zurück, die Punkte werden also immer mehr.`
      : `Auf lange Sicht bekommen die Zuschauer ${rund} % der Einsätze zurück.`}</span>`;
  };
  let bildFuer = null, tonFuer = '';
  const zeichneSymbole = () => {
    const namen = acts.filter(a => !EIGENE.includes(a.id)).map(a => a.name).sort((a, b) => a.localeCompare(b));
    q('#sa-symbole').innerHTML = symbole.map((s, i) => `<tr data-i="${i}">
      <td><div class="rl-bild"><button type="button" data-bild title="Bild wählen" aria-label="Bild wählen">${bildUrl(s) ? `<img src="${esc(bildUrl(s))}" alt="">` : '+'}</button></div></td>
      <td><input data-k="gewicht" type="number" min="0.1" max="100" step="any" value="${esc(s.gewicht)}" aria-label="Häufigkeit"></td>
      <td><input data-k="mal" type="number" min="0" max="10000" step="any" value="${esc(s.mal)}" aria-label="Gewinn"></td>
      <td data-chance></td>
      <td><input data-k="jackpot" type="checkbox" ${s.jackpot ? 'checked' : ''} aria-label="Jackpot"></td>
      <td><select data-k="action" aria-label="Danach"><option value="">– nichts –</option>${(s.action && !namen.includes(s.action) ? [s.action, ...namen] : namen).map(n => `<option ${n === s.action ? 'selected' : ''}>${esc(n)}</option>`).join('')}</select></td>
      <td><button type="button" class="gefahr klein" data-weg>Löschen</button></td></tr>`).join('');
    q('#sa-symbole').querySelectorAll('tr').forEach(tr => {
      const s = symbole[tr.dataset.i];
      tr.querySelectorAll('[data-k]').forEach(el => el.oninput = () => {
        const k = el.dataset.k;
        s[k] = k === 'jackpot' ? el.checked : k === 'gewicht' ? Math.min(100, Math.max(0.1, Number(el.value) || 1)) : k === 'mal' ? Math.min(10000, Math.max(0, Number(el.value) || 0)) : el.value;
        rechne();
      });
      tr.querySelector('[data-bild]').onclick = () => { bildFuer = s; q('#sa-bild').value = ''; q('#sa-bild').click(); };
      tr.querySelector('[data-weg]').onclick = () => { symbole.splice(symbole.indexOf(s), 1); zeichneSymbole(); };
    });
    rechne();
  };
  const zeichneToene = () => {
    q('#sa-toene').innerHTML = `<table class="tabelle"><tbody>${TOENE.map(([k, t]) => `<tr data-ton="${k}"><td>${esc(t)}</td>
      <td>${tonDateien[k] ? esc(tonDateien[k].name) : toene[k] ? 'eigener Ton' : 'eingebauter Ton'}</td>
      <td class="knoepfe" style="margin:0"><button type="button" class="klein" data-waehlen>Datei wählen</button>${toene[k] && !tonDateien[k] ? '<button type="button" class="klein" data-hoeren>▶ Anhören</button>' : ''}${toene[k] || tonDateien[k] ? '<button type="button" class="klein gefahr" data-ohne>Entfernen</button>' : ''}</td></tr>`).join('')}</tbody></table>`;
    q('#sa-toene').querySelectorAll('tr').forEach(tr => {
      const k = tr.dataset.ton, knopf = (s, fn) => { const b = tr.querySelector(s); if (b) b.onclick = fn; };
      knopf('[data-waehlen]', () => { tonFuer = k; q('#sa-ton').value = ''; q('#sa-ton').click(); });
      knopf('[data-hoeren]', () => anhoeren(ORDNER + toene[k]));
      knopf('[data-ohne]', () => { toene[k] = ''; delete tonDateien[k]; zeichneToene(); });
    });
  };
  zeichneSymbole(); zeichneToene();
  f.zwei.oninput = rechne;
  q('#sa-neu').onclick = () => { symbole.push({ bild: '', gewicht: 3, mal: 10, jackpot: false, action: '' }); zeichneSymbole(); };
  q('#sa-bild').onchange = versuch(async e => {
    const d = e.target.files[0];
    if (!d || !bildFuer) return;
    if (!/\.(png|jpe?g|webp|gif|svg)$/i.test(d.name)) throw new Error('Bitte ein Bild wählen (PNG, JPG, WebP, GIF oder SVG)');
    if (d.size > 10 * 1024 * 1024) throw new Error('Das Bild ist zu groß (höchstens 10 MB)');
    bildFuer.datei = d;
    zeichneSymbole();
  });
  q('#sa-ton').onchange = versuch(async e => {
    const d = e.target.files[0];
    if (!d) return;
    if (!/\.(mp3|wav|ogg|m4a)$/i.test(d.name)) throw new Error('Bitte einen Ton wählen (MP3, WAV, OGG oder M4A)');
    if (d.size > 20 * 1024 * 1024) throw new Error('Der Ton ist zu groß (höchstens 20 MB)');
    tonDateien[tonFuer] = d;
    zeichneToene();
  });

  const speichern = async () => {
    // erst alles prüfen, dann schreiben
    const wort = f.befehl.value.trim().toLowerCase().split(/\s+/)[0], neuerBefehl = wort && !/^\W/.test(wort) ? '!' + wort : wort;
    if (!neuerBefehl) throw new Error('Der Chatbefehl fehlt');
    const fremd = befehle.find(b => b !== befehl && b.commands.some(c => c.trim().toLowerCase() === neuerBefehl));
    if (fremd) throw new Error(`${neuerBefehl} gehört schon zum Befehl „${fremd.name}“`);
    if (symbole.length < 2) throw new Error('Der Automat braucht mindestens zwei Symbole');
    if (symbole.some(s => !s.bild && !s.datei)) throw new Error('Ein Symbol hat noch kein Bild');
    if (wert('min') > wert('max')) throw new Error('Der kleinste Einsatz ist größer als der größte');

    for (const s of symbole) if (s.datei) {
      const pfad = 'bilder/' + uuid() + '.' + s.datei.name.split('.').pop().toLowerCase();
      await dateiSchreiben(ORDNER + pfad, s.datei);
      s.bild = pfad; delete s.datei;
    }
    for (const [k, d] of Object.entries(tonDateien)) {
      const pfad = 'toene/' + uuid() + '.' + d.name.split('.').pop().toLowerCase();
      await dateiSchreiben(ORDNER + pfad, d);
      toene[k] = pfad; delete tonDateien[k];
    }
    const neu = Object.assign({}, einst, { titel: f.titel.value.trim(), seite: f.seite.value, befehl: neuerBefehl, symbole, toene, farben: {}, texte: {}, chat: {},
      lautstaerke: Math.min(100, Math.max(0, Number(f.lautstaerke.value) || 0)) / 100 });
    for (const k in ZAHLEN) neu[k] = wert(k);
    for (const k of HAKEN) neu[k] = f[k].checked;
    for (const [k] of FARBEN) neu.farben[k] = f['farbe_' + k].value;
    for (const [k] of TEXTE) neu.texte[k] = f['text_' + k].value.trim();
    for (const [k] of CHAT) neu.chat[k] = f['chat_' + k].value.trim();
    await jsonSchreiben(EINST, neu);

    // ersetzte eigene Dateien löschen; die mitgelieferten Bilder in symbole/ bleiben
    const genutzt = [...symbole.map(s => s.bild), ...Object.values(toene)].filter(Boolean);
    for (const d of new Set(alteDateien)) if (!genutzt.includes(d) && /^(bilder|toene)\//.test(d)) await api('DELETE', 'files?path=' + encodeURIComponent(ORDNER + d)).catch(() => {});
    alteDateien.splice(0, Infinity, ...genutzt);

    const b = Object.assign({ id: BEFEHL_ID, name: 'Spielautomat', enabled: true, mode: 'startsWith', globalCooldown: 0 }, befehl);
    b.commands = [neuerBefehl, ...(befehl ? befehl.commands.slice(1).filter(c => c.trim().toLowerCase() !== neuerBefehl) : [])];
    b.permission = f.recht.value;
    b.userCooldown = Math.max(0, Math.round(Number(f.pause.value) || 0));
    await api('PUT', 'commands/' + b.id, b);
    if (befehl) Object.assign(befehl, b);
    zeichneSymbole(); zeichneToene();
    toast('Spielautomat gespeichert, OBS übernimmt es nach ein paar Sekunden');
  };
  q('#sa-form').onsubmit = versuch(async e => { e.preventDefault(); await speichern(); });
  q('#sa-vorschau').onclick = versuch(async () => { await speichern(); overlayVorschau(ORDNER + 'spielautomat.html', 'Spielautomat'); });
  q('#sa-probe').onclick = versuch(async () => {
    await speichern();
    await op('module.aktion', { modul: 'spielautomat', aktion: 'probe', user: (ich && ich.name) || '' });
    toast('Proberunde gestartet, schau in OBS');
  });
  q('#sa-zu').onclick = () => dlg.close();
  dlg.showModal();
}
