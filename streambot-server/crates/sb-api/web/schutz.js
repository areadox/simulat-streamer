// Seite „Chat-Schutz“: Filter gegen Spam, Links und Geschrei. Geprüft wird auf dem Server
// (sb-community/src/schutz.rs), hier nur eingestellt.
'use strict';

const ladeSchutz = (() => {
  // wert/wert2: Beschriftung, Minimum, Maximum. Die Grenzen prüft der Server noch einmal.
  const FILTER = {
    werbung: { name: 'Werbe-Bots', text: 'Typische Werbung wie „Best viewers on …“.' },
    woerter: { name: 'Gesperrte Wörter', text: 'Wörter und Sätze, die du nicht im Chat haben willst.', liste: 'Ein Eintrag je Zeile. Mit * am Ende zählen auch längere Wörter, zum Beispiel doof*' },
    links: { name: 'Links', text: 'Adressen aller Art, auch getarnte wie „seite (dot) com“.', liste: 'Erlaubte Seiten, eine je Zeile' },
    gross: { name: 'Großbuchstaben', text: 'Nachrichten, die fast nur aus Großbuchstaben bestehen.', wert: ['Erst ab so vielen Buchstaben', 4, 500], wert2: ['Ab so viel Prozent Großbuchstaben', 30, 100] },
    zeichen: { name: 'Zeichen-Spam', text: 'Dasselbe Zeichen sehr oft hintereinander, Bilder aus Zeichen und aufgetürmte Zeichen.', wert: ['Ab so vielen gleichen Zeichen hintereinander', 4, 500] },
    emotes: { name: 'Zu viele Emotes', text: 'Emotes und Emojis zählen zusammen.', wert: ['So viele sind erlaubt', 1, 500] },
    laenge: { name: 'Zu lange Nachrichten', text: 'Ganze Textwände auf einmal.', wert: ['So viele Zeichen sind erlaubt', 20, 500] },
    wiederholung: { name: 'Wiederholungen', text: 'Derselbe Zuschauer schreibt immer wieder denselben Text.', wert: ['Ab dem wievielten Mal', 2, 59], wert2: ['Innerhalb von Sekunden', 5, 3600] },
    flut: { name: 'Zu viele Nachrichten', text: 'Ein Zuschauer schreibt sehr viele Nachrichten hintereinander.', wert: ['So viele sind erlaubt', 2, 59], wert2: ['Innerhalb von Sekunden', 1, 3600] },
  };
  const PLATTFORM = { twitch: 'Twitch', youtube: 'YouTube', kick: 'Kick' };
  let daten = null, chat = null, rechte = [];

  const zahl = (name, [text, min, max], wert) => `<label>${text} <input type="number" name="${name}" min="${min}" max="${max}" required value="${wert}"></label>`;
  const haken = (name, an, text) => `<label class="check"><input type="checkbox" name="${name}" ${an ? 'checked' : ''}> ${text}</label>`;
  const liste = (name, l, text) => `<label>${text} <textarea name="${name}" rows="${Math.min(8, Math.max(3, l.length + 1))}">${esc(l.join('\n'))}</textarea></label>`;

  function filterFormular(id) {
    const d = FILTER[id], f = daten.einst.filter[id], n = feld => `${id}.${feld}`;
    return `<div class="cs-filter ${f.an ? '' : 'cs-aus'}" data-filter="${id}">
      <div class="cs-kopf"><label class="schalter"><input type="checkbox" name="${n('an')}" aria-label="${d.name} an oder aus" ${f.an ? 'checked' : ''}><i></i></label>
        <div><h3>${d.name}</h3><p class="hinweis">${d.text}</p></div></div>
      <details class="cs-felder"><summary>Einstellungen</summary><div class="formular">
        ${d.wert ? `<div class="cs-paar">${zahl(n('wert'), d.wert, f.wert)}${d.wert2 ? zahl(n('wert2'), d.wert2, f.wert2) : ''}</div>` : ''}
        ${d.liste ? liste(n('liste'), f.liste, d.liste) : ''}
        ${id === 'links' ? `<div class="cs-paar"><label>Befehl für Moderatoren, um einem Zuschauer Links zu erlauben <input name="erlauben" maxlength="30" value="${esc(daten.einst.erlauben)}" placeholder="!permit"></label>${zahl('erlaubenSekunden', ['Erlaubt für Sekunden', 10, 3600], daten.einst.erlaubenSekunden)}</div>` : ''}
        <label>Hinweis im Chat <input name="${n('hinweis')}" maxlength="300" value="${esc(f.hinweis)}" placeholder="leer = kein Hinweis"></label>
        ${haken(n('sofort'), f.sofort, 'Gleich beim ersten Mal Timeout geben')}
      </div></details></div>`;
  }

  function formular() {
    const e = daten.einst;
    // nach dem Speichern bleibt offen, was offen war
    const offen = [...document.querySelectorAll('#cs-form details[open]')].map(d => d.closest('[data-filter]').dataset.filter);
    $('#cs-form').innerHTML = `
      <div class="karte"><h2>Filter</h2><p class="hinweis">In den Hinweisen steht <code>{user}</code> für den Namen des Zuschauers.</p>
        <div class="cs-raster">${daten.reihenfolge.map(filterFormular).join('')}</div></div>
      <div class="cs-spalten"><div class="karte formular"><h2>Was dann passiert</h2>
        <p class="hinweis">Die Nachricht wird immer gelöscht.</p>
        ${haken('hinweise', e.hinweise, 'Den Zuschauer im Chat darauf hinweisen (höchstens alle 5 Sekunden ein Hinweis)')}
        <div class="cs-paar">${zahl('timeoutAb', ['Timeout ab dem wievielten Verstoß (0 = nie)', 0, 20], e.timeoutAb)}
        ${zahl('merkenMinuten', ['Verstöße zählen zusammen innerhalb von Minuten', 1, 1440], e.merkenMinuten)}
        ${zahl('timeoutSekunden', ['Dauer des Timeouts in Sekunden', 1, 1209600], e.timeoutSekunden)}</div></div>
      <div class="karte formular"><h2>Wer ausgenommen ist</h2>
        ${haken('vips', e.vips, 'VIPs')}
        ${haken('abos', e.abos, 'Abonnenten und Kanalmitglieder')}
        ${liste('ausnahmen', e.ausnahmen, 'Diese Zuschauer und Bots, ein Name je Zeile')}</div></div>
      <div class="knoepfe" style="margin-bottom:14px"><button class="primaer">Speichern</button></div>`;
    $('#cs-form').querySelectorAll('[data-filter]').forEach(k => {
      const mehr = k.querySelector('details');
      mehr.open = offen.includes(k.dataset.filter);
      k.querySelector('.schalter input').onchange = e => k.classList.toggle('cs-aus', !e.target.checked);
      // ein ungültiges Feld muss sichtbar sein, sonst zeigt der Browser seine Meldung nicht
      k.addEventListener('invalid', () => { mehr.open = true; }, true);
    });
  }

  function kopf() {
    $('#cs-an').checked = daten.einst.an;
    $('#cs-stand').textContent = daten.einst.an ? 'Der Chat-Schutz ist an' : 'Der Chat-Schutz ist aus';
    const l = [];
    if (rechte.some(r => ['moderator:manage:chat_messages', 'moderator:manage:banned_users'].includes(r))) l.push('Twitch: Zum Löschen fehlt noch ein Recht. Melde deinen Kanal in der <a href="#uebersicht">Übersicht</a> einmal neu an.');
    if (chat && chat.kick.verbunden && !chat.kick.moderiert) l.push('Kick: Der Bot darf dort noch nichts löschen. Hake in der Kick-App unter Scopes die beiden Rechte zur Moderation an (Nachrichten löschen, Nutzer sperren). Verbinde dann im Tab <a href="#multistream">Multistream</a> Kick neu, mit dem Haken beim Chat-Schutz.');
    $('#cs-rechte').innerHTML = l.map(t => `<p class="karte">${t}</p>`).join('');
  }

  function verlauf() {
    $('#cs-verlauf').innerHTML = `<div class="karte-kopf"><h2>Zuletzt entfernt</h2><button type="button" class="klein" id="cs-neu">Aktualisieren</button></div>
      <p class="hinweis">Die letzten 100 Nachrichten. Nach einem Neustart des Servers ist die Liste leer.</p>
      ${daten.verlauf.length ? `<table class="tabelle"><thead><tr><th>Zeit</th><th>Zuschauer</th><th>Nachricht</th><th>Grund</th><th></th></tr></thead><tbody>${daten.verlauf.map(v => `<tr>
        <td>${esc(new Date(v.zeit).toLocaleTimeString('de-DE'))}</td><td>${esc(v.user)}<br><span class="hinweis">${esc(PLATTFORM[v.plattform] || v.plattform)}</span></td>
        <td class="cs-text">${esc(v.text)}${v.fehler ? `<br><span class="dn-warn">Hat nicht geklappt: ${esc(v.fehler)}</span>` : ''}</td>
        <td>${esc((FILTER[v.filter] || {}).name || v.filter)}${v.timeout ? '<br><span class="hinweis">mit Timeout</span>' : ''}</td>
        <td class="aktionen">${v.timeout && v.plattform === 'twitch' ? `<button type="button" class="klein" data-frei="${esc(v.login)}">Timeout aufheben</button> ` : ''}<button type="button" class="klein" data-ausnehmen="${esc(v.login)}">Ausnehmen</button></td></tr>`).join('')}</tbody></table>` : '<p>Noch nichts.</p>'}`;
    $('#cs-neu').onclick = versuch(async () => { daten = await op('schutz.liste'); verlauf(); });
    document.querySelectorAll('[data-frei]').forEach(b => b.onclick = versuch(async () => { await op('twitch.unban', { user: b.dataset.frei }); b.remove(); toast('Timeout aufgehoben'); }));
    document.querySelectorAll('[data-ausnehmen]').forEach(b => b.onclick = versuch(async () => {
      const name = b.dataset.ausnehmen, feld = $('#cs-form').elements.ausnahmen;
      daten = await op('schutz.speichern', { ausnahmen: [...daten.einst.ausnahmen, name] });
      // nur diese Zeile nachtragen, ungespeicherte Eingaben bleiben stehen
      if (!zeilen(feld.value).includes(name)) feld.value = [...zeilen(feld.value), name].join('\n');
      toast(`${name} wird nicht mehr geprüft`);
    }));
  }

  const zeilen = t => t.split('\n').map(z => z.trim()).filter(Boolean);

  $('#cs-an').onchange = versuch(async e => {
    const x = e.target;
    try { daten = await op('schutz.speichern', { an: x.checked }); } catch (f) { x.checked = !x.checked; throw f; }
    kopf();
  });

  $('#cs-form').onsubmit = versuch(async e => {
    e.preventDefault();
    const neu = { filter: {} };
    for (const i of e.target.elements) {
      if (!i.name) continue;
      const wert = i.type === 'checkbox' ? i.checked : i.type === 'number' ? Math.round(Number(i.value)) : i.tagName === 'TEXTAREA' ? zeilen(i.value) : i.value.trim();
      const [id, feld] = i.name.split('.');
      if (feld) (neu.filter[id] = neu.filter[id] || {})[feld] = wert; else neu[id] = wert;
    }
    daten = await op('schutz.speichern', neu);
    formular();
    toast('Gespeichert');
  });

  $('#cs-probe').onsubmit = async e => {
    e.preventDefault();
    const text = $('#cs-text').value, aus = $('#cs-antwort');
    if (!text.trim()) return;
    try {
      const { filter } = await op('schutz.probe', { text });
      aus.textContent = filter ? `Wird gelöscht, Grund: ${FILTER[filter].name}` : 'Diese Nachricht bleibt stehen.';
    } catch (f) { aus.textContent = f.message; }
  };

  return async () => {
    const [d, c, s] = await Promise.all([op('schutz.liste'), op('chat.status').catch(() => null), op('twitch.status').catch(() => null)]);
    daten = d; chat = c; rechte = (s && s.missingScopes) || [];
    kopf(); formular(); verlauf();
  };
})();
