// Tab „Offline-Tools“: was der Bot im Chat tut, solange kein Stream läuft. Jedes Tool wird einzeln
// installiert. Die Spiele-Module beschreibt der Server (sb-core/src/offline.rs), ein neues Spiel
// braucht hier nichts.
'use strict';

const ladeOffline = (() => {
  const INFOBOT = 'infobot', AUFRAEUMEN = 'aufraeumen';
  let daten = null, befehle = [], offen = '';

  const wahl = (einst, sperre) => `<label>${sperre} <input type="number" name="abstand" min="0" max="3600" value="${einst.abstand}"></label>`;
  // speichert beim Umschalten gleich das ganze Formular
  const schalter = (an, name) => `<label class="schalter" title="${an ? 'ausschalten' : 'einschalten'}"><input type="checkbox" data-wahl aria-label="${esc(name)} an oder aus" ${an ? 'checked' : ''}><i></i></label>`;
  const eintrag = e => `<div class="ot-eintrag">${schalter(e.an !== false, e.frage || 'Frage')}
      <label>Befehle oder Fragen, mit Komma getrennt <input data-frage value="${esc(e.frage)}" placeholder="!discord, wo ist dein discord"></label>
      <label>Antwort <input data-antwort value="${esc(e.antwort)}" maxlength="450" placeholder="@{user} Hier geht es zum Discord: https://…"></label>
      <button type="button" class="klein gefahr" data-zeile-weg aria-label="Frage entfernen" title="Frage entfernen">✕</button></div>`;

  const infobotFormular = i => `
      <h3>Fragen und Antworten</h3>
      <p class="hinweis">Ein Befehl mit ! muss am Anfang der Nachricht stehen. Eine Frage ohne ! erkennt der Bot auch mitten im Satz.</p>
      <div data-eintraege>${i.eintraege.map(eintrag).join('')}</div>
      <div class="knoepfe"><button type="button" data-zeile-neu>+ Frage</button></div>
      <details class="hinweis"><summary>Platzhalter für die Antworten</summary>
        <ul><li><code>{user}</code> wer gefragt hat</li>
        <li><code>{naechster}</code> der nächste Stream aus deinem Zeitplan bei Twitch</li>
        <li><code>{titel}</code> und <code>{spiel}</code> wie zuletzt bei Twitch eingestellt</li>
        <li><code>{kanal}</code> dein Kanalname</li>
        <li><code>{befehle}</code> alle Befehle der Offline-Tools</li></ul></details>
      <label>Wenn im Zeitplan nichts steht <input name="ohnePlan" maxlength="300" value="${esc(i.ohnePlan)}"></label>
      <h3>Begrüßung im Offline-Chat</h3>
      <label class="check"><input type="checkbox" name="gruss" ${i.gruss ? 'checked' : ''}> Zuschauer begrüßen, die schreiben, während kein Stream läuft</label>
      <label>Text <input name="grussText" maxlength="450" value="${esc(i.grussText)}"></label>
      <div class="ot-paar"><label>Denselben Zuschauer erst wieder nach Stunden <input type="number" name="grussStunden" min="1" max="720" value="${i.grussStunden}"></label>
      <label>Nach Streamende so viele Minuten warten <input type="number" name="grussNach" min="0" max="600" value="${i.grussNach}"></label></div>
      <h3>Allgemein</h3>
      ${wahl(i, 'Sekunden, bis dieselbe Frage wieder beantwortet wird')}`;

  const aufraeumenFormular = a => `
      <label>Chat leeren, wenn so viele Minuten niemand geschrieben hat <input type="number" name="minuten" min="1" max="1440" required value="${a.minuten}"></label>
      <p class="hinweis">Nach einem Stream zählt die Zeit ab dem Streamende. Gelöscht werden alle Nachrichten im Twitch-Chat, das lässt sich nicht rückgängig machen. Bei YouTube und Kick geht das nicht.</p>`;

  const befehlAn = (m, id) => !!m.einst.befehle[id] && !m.einst.aus.includes(id);
  const modulFormular = m => `
      <h3>Chatbefehle</h3>
      <p class="hinweis">Mit dem Schalter wählst du aus, welche Befehle es im Chat gibt. Die Wörter kannst du ändern.</p>
      ${m.befehle.map(b => `<div class="ot-befehl">${schalter(befehlAn(m, b.id), m.einst.befehle[b.id])}<input data-befehl="${esc(b.id)}" value="${esc(m.einst.befehle[b.id])}" maxlength="30" aria-label="${esc(b.description)}"><span>${esc(b.description)}</span></div>`).join('')}
      ${m.felder.map(f => `<label>${esc(f.description)} <input data-feld="${esc(f.id)}" value="${esc(m.einst.felder[f.id] || '')}" maxlength="100"></label>`).join('')}
      <h3>Allgemein</h3>
      ${wahl(m.einst, 'Sekunden, bis derselbe Zuschauer einen Befehl wieder benutzen kann')}
      ${Object.keys(m.namen).length ? `<details><summary>Gemerkte Namen (${Object.keys(m.namen).length})</summary>
        ${Object.entries(m.namen).map(([k, n]) => `<p class="zeile"><span>${esc(n.zuschauer)} <span class="hinweis">${esc(k.split(':')[0])}</span>: <b>${esc(n.name)}</b></span><button type="button" class="klein gefahr" data-vergessen="${esc(k)}">Löschen</button></p>`).join('')}</details>` : ''}
      ${m.notes.map(n => `<p class="hinweis">${esc(n)}</p>`).join('')}`;

  const tools = () => [{
    id: INFOBOT, name: 'Info-Bot', symbol: '💬', einst: daten.infobot,
    description: 'Beantwortet Fragen im Chat, zum Beispiel wann der nächste Stream ist, und begrüßt auf Wunsch Zuschauer im Offline-Chat.',
  }, {
    id: AUFRAEUMEN, name: 'Chat aufräumen', symbol: '🧹', einst: daten.aufraeumen, fehler: daten.aufraeumenStand.error,
    description: 'Leert den Twitch-Chat, wenn eine Weile niemand geschrieben hat.',
  }, ...daten.module];

  // Wörter, auf die auch ein eigener Befehl oder ein anderes Tool hört: sonst kommen zwei Antworten
  function doppelte(t) {
    const worte = x => !x.einst || x.id === AUFRAEUMEN ? [] : (x.id === INFOBOT ? x.einst.eintraege.filter(e => e.an).flatMap(e => e.frage.split(',')) : x.befehle.filter(b => befehlAn(x, b.id)).map(b => x.einst.befehle[b.id]))
      .map(w => w.trim().toLowerCase()).filter(w => w.startsWith('!'));
    const fremd = new Set([...befehle.filter(b => b.enabled).flatMap(b => b.commands.map(c => c.trim().toLowerCase())),
      ...tools().filter(x => x.id !== t.id).flatMap(worte)]);
    return worte(t).filter(w => fremd.has(w));
  }

  function karte(t) {
    const da = !!t.einst, auf = da && offen === t.id, doppelt = da ? doppelte(t) : [];
    return `<div class="karte ot-karte" data-tool="${esc(t.id)}">
      <div class="ot-kopf"><span class="ot-symbol" aria-hidden="true">${esc(t.symbol)}</span>
        <div><h2>${esc(t.name)}</h2><p class="hinweis">${esc(t.description)}</p></div>
        ${da ? `<label class="schalter" title="${t.einst.an ? 'ausschalten' : 'einschalten'}"><input type="checkbox" data-an aria-label="${esc(t.name)} an oder aus" ${t.einst.an ? 'checked' : ''}><i></i></label>` : ''}</div>
      ${doppelt.length ? `<p class="dn-warn">Darauf antwortet auch ein anderer Befehl: ${esc(doppelt.join(', '))}</p>` : ''}
      ${da && t.fehler ? `<p class="dn-warn">Der Chat ließ sich nicht leeren: ${esc(t.fehler)}</p>` : ''}
      <div class="knoepfe">${da ? `<button data-einstellen aria-expanded="${auf}">${auf ? 'Zuklappen' : 'Einstellen'}</button><button class="gefahr" data-entfernen>Entfernen</button>` : '<button class="primaer" data-installieren>Installieren</button>'}</div>
      ${auf ? `<form class="formular">${t.id === INFOBOT ? infobotFormular(t.einst) : t.id === AUFRAEUMEN ? aufraeumenFormular(t.einst) : modulFormular(t)}<div class="knoepfe"><button class="primaer">Speichern</button></div></form>` : ''}
    </div>`;
  }

  function zeichnen() {
    const an = tools().some(t => t.einst && t.id !== AUFRAEUMEN);
    $('#ot-stand').textContent = daten.live === null ? 'Ob gerade ein Stream läuft, ist nicht bekannt. Dafür muss Twitch verbunden sein.'
      : daten.live ? 'Gerade läuft ein Stream, die Offline-Tools machen Pause.' : 'Gerade läuft kein Stream, die Offline-Tools sind aktiv.';
    $('#ot-liste').innerHTML = tools().map(karte).join('');
    $('#ot-probe').hidden = !an;
    $('#ot-liste').querySelectorAll('[data-tool]').forEach(k => verdrahten(k, tools().find(t => t.id === k.dataset.tool)));
  }

  function verdrahten(k, t) {
    const q = s => k.querySelector(s), klick = (s, f) => { if (q(s)) q(s).onclick = versuch(f); };
    klick('[data-installieren]', async () => {
      daten = await op('offline.installieren', { id: t.id });
      offen = t.id;
      zeichnen();
      toast(`${t.name} installiert`);
    });
    klick('[data-entfernen]', async () => {
      if (!confirm(`${t.name} entfernen? Die Einstellungen werden dabei gelöscht.`)) return;
      daten = await op('offline.entfernen', { id: t.id });
      zeichnen();
    });
    klick('[data-einstellen]', async () => { offen = offen === t.id ? '' : t.id; zeichnen(); });
    // nur den Schalter speichern, ein offenes Formular bleibt, wie es ist
    if (q('[data-an]')) q('[data-an]').onchange = versuch(async e => {
      const x = e.target;
      try { daten = await op('offline.speichern', { id: t.id, einst: { an: x.checked } }); } catch (f) { x.checked = !x.checked; throw f; }
    });
    const form = q('form');
    if (!form) return;
    form.addEventListener('change', e => { if (e.target.matches('[data-wahl]')) form.requestSubmit(); });
    const zeilen = () => form.querySelectorAll('[data-zeile-weg]').forEach(b => b.onclick = () => b.closest('.ot-eintrag').remove());
    zeilen();
    // nur die Zeile entfernen, damit Eingaben im Formular stehen bleiben
    form.querySelectorAll('[data-vergessen]').forEach(b => b.onclick = versuch(async () => {
      daten = await op('offline.vergessen', { id: t.id, schluessel: b.dataset.vergessen });
      b.closest('p').remove();
    }));
    klick('[data-zeile-neu]', async () => {
      q('[data-eintraege]').insertAdjacentHTML('beforeend', eintrag({ frage: '', antwort: '' }));
      zeilen();
      q('[data-eintraege] > :last-child input').focus();
    });
    form.onsubmit = versuch(async e => {
      e.preventDefault();
      const f = form.elements, zahl = n => Math.max(0, Math.round(Number(f[n].value) || 0));
      const einst = t.id === AUFRAEUMEN ? { minuten: zahl('minuten') } : { abstand: zahl('abstand') };
      if (t.id === INFOBOT) {
        Object.assign(einst, {
          ohnePlan: f.ohnePlan.value.trim(), gruss: f.gruss.checked, grussText: f.grussText.value.trim(),
          grussStunden: Math.max(1, zahl('grussStunden')), grussNach: zahl('grussNach'),
          eintraege: [...form.querySelectorAll('.ot-eintrag')].map(z => ({ an: z.querySelector('[data-wahl]').checked, frage: z.querySelector('[data-frage]').value.trim(), antwort: z.querySelector('[data-antwort]').value.trim() })),
        });
        if (einst.eintraege.some(x => !x.frage !== !x.antwort)) throw new Error('Bitte zu jeder Frage auch eine Antwort eintragen');
        if (einst.gruss && !einst.grussText) throw new Error('Der Text für die Begrüßung fehlt');
      } else if (t.id !== AUFRAEUMEN) {
        const lies = a => Object.fromEntries([...form.querySelectorAll(`[data-${a}]`)].map(i => [i.dataset[a], i.value.trim()]));
        Object.assign(einst, { befehle: lies('befehl'), aus: [...form.querySelectorAll('.ot-befehl')].filter(z => !z.querySelector('[data-wahl]').checked).map(z => z.querySelector('[data-befehl]').dataset.befehl), felder: lies('feld') });
      }
      daten = await op('offline.speichern', { id: t.id, einst });
      zeichnen();
      toast('Gespeichert');
    });
  }

  $('#ot-probe').onsubmit = async e => {
    e.preventDefault();
    const text = $('#ot-text').value.trim(), aus = $('#ot-antwort');
    if (!text) return;
    aus.textContent = 'Einen Moment …';
    try {
      const r = await op('offline.probe', { text });
      aus.textContent = r.antwort || 'Darauf antwortet der Bot nicht.';
    } catch (f) { aus.textContent = f.message; }
  };

  return async () => {
    [daten, befehle] = await Promise.all([op('offline.liste'), api('GET', 'commands')]);
    zeichnen();
  };
})();
