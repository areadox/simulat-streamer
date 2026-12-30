// Tab „Aktivitäten“: was Zuschauer tun (folgen, abonnieren, Kanalpunkte einlösen …), mit Filtern.
// Die Liste führt der Server (sb-community/src/aktivitaeten.rs), hier wird sie nur gezeigt.
'use strict';

const ladeAktivitaeten = (() => {
  const ARTEN = [
    { id: 'follow', name: 'Follows', arten: ['follow'] },
    { id: 'subs', name: 'Subs', arten: ['sub', 'resub'] },
    { id: 'geschenkt', name: 'Verschenkte Subs', arten: ['geschenkt'] },
    { id: 'punkte', name: 'Kanalpunkte', arten: ['punkte'] },
    { id: 'bits', name: 'Bits', arten: ['bits'] },
    { id: 'spende', name: 'Spenden', arten: ['spende'] },
    { id: 'raid', name: 'Raids', arten: ['raid'] },
  ];
  const QUELLEN = [
    { id: 'Twitch', name: 'Twitch' }, { id: 'YouTube', name: 'YouTube' }, { id: 'Kick', name: 'Kick' },
    { id: 'Kofi', name: 'Ko-fi' }, { id: 'PayPal', name: 'PayPal' }, { id: 'StreamElements', name: 'StreamElements' }, { id: 'Streamlabs', name: 'Streamlabs' },
  ];
  const SEITE = 100;

  // arten und quellen: leer = alle
  const filter = { arten: [], quellen: [], zeit: 'alles', tests: true };
  try { Object.assign(filter, JSON.parse(localStorage.getItem('aktivitaetenFilter') || '{}')); } catch (e) { /* dann eben alle */ }
  let suche = '', eintraege = [], mehr = false, lauf = 0;

  const zahl = n => Number(n || 0).toLocaleString('de-DE', { maximumFractionDigits: 0 });
  const uhr = t => new Date(t * 1000).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
  const tag = t => new Date(t * 1000).toLocaleDateString('de-DE', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
  const geld = e => /^[A-Z]{3}$/.test(e.waehrung) ? Number(e.wert).toLocaleString('de-DE', { style: 'currency', currency: e.waehrung })
    : Number(e.wert).toLocaleString('de-DE', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  const stufe = t => t === 'prime' ? 'Prime' : /^tier [23]$/.test(t) ? `Stufe ${t.slice(5)}` : t === 'tier 1' ? '' : t;

  // Was ist passiert? Steht hinter dem Namen, dazu eine Einzelheit in Grau
  function satz(e) {
    switch (e.art) {
      case 'follow': return ['folgt dir jetzt'];
      case 'sub': return ['hat abonniert', stufe(e.titel)];
      case 'resub': return [e.wert ? `ist seit ${zahl(e.wert)} Monaten dabei` : 'hat das Abo verlängert', stufe(e.titel)];
      case 'geschenkt': return [e.titel ? `hat ${e.titel} ein Sub geschenkt` : e.wert === 1 ? 'hat ein Sub verschenkt' : `hat ${zahl(e.wert)} Subs verschenkt`];
      case 'bits': return [e.quelle === 'Kick' ? `hat ${zahl(e.wert)} Kicks geschickt` : e.quelle === 'YouTube' ? `hat ${zahl(e.wert)} Juwelen geschickt` : `hat ${zahl(e.wert)} Bits geschickt`, e.titel];
      case 'punkte': return [`hat „${e.titel}“ eingelöst`, `${zahl(e.wert)} Punkte`];
      case 'spende': return [`hat ${geld(e)} gespendet`, e.titel];
      case 'raid': return [e.wert === 1 ? 'raidet dich mit einer Person' : `raidet dich mit ${zahl(e.wert)} Leuten`];
      default: return [e.titel];
    }
  }

  // ---------- Filter ----------
  function seit() {
    if (filter.zeit === 'stream') return 'stream';
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    if (filter.zeit === 'heute') return Math.floor(d / 1000);
    d.setDate(d.getDate() - 6);
    return filter.zeit === 'woche' ? Math.floor(d / 1000) : 0;
  }

  const anfrage = () => ({
    ...(filter.arten.length ? { arten: ARTEN.filter(a => filter.arten.includes(a.id)).flatMap(a => a.arten) } : {}),
    ...(filter.quellen.length ? { quellen: filter.quellen } : {}),
    suche, seit: seit(), ohneTests: !filter.tests,
  });

  function chips(box, liste, feld, anzahl) {
    const gewaehlt = filter[feld];
    const chip = (id, name, an, n) => `<button type="button" class="akt-chip" data-id="${id}" aria-pressed="${an}">${name}${n === undefined ? '' : ` <small>${zahl(n)}</small>`}</button>`;
    const fokus = box.contains(document.activeElement) ? document.activeElement.dataset.id : null;
    box.innerHTML = chip('', 'Alles', !gewaehlt.length) + liste.map(x => chip(x.id, x.name, gewaehlt.includes(x.id), anzahl && x.arten.reduce((s, a) => s + (anzahl[a] || 0), 0))).join('');
    box.querySelectorAll('button').forEach(b => {
      if (b.dataset.id === fokus) b.focus();
      b.onclick = () => {
        const id = b.dataset.id;
        filter[feld] = !id ? [] : gewaehlt.includes(id) ? gewaehlt.filter(x => x !== id) : [...gewaehlt, id];
        geaendert();
      };
    });
  }

  const geaendert = () => versuch(async () => {
    localStorage.setItem('aktivitaetenFilter', JSON.stringify(filter));
    chips($('#akt-quellen'), QUELLEN, 'quellen');
    await neu();
  })();

  // ---------- Liste ----------
  function zeile(e, neu) {
    const [was, dazu] = satz(e);
    const art = ARTEN.find(a => a.arten.includes(e.art)), quelle = QUELLEN.find(q => q.id === e.quelle);
    return `<li class="akt-zeile akt-${esc(e.art)}${neu ? ' akt-neu' : ''}">
        <span class="akt-zeit">${esc(uhr(e.t))}</span>
        <span class="akt-art">${esc(art ? art.name : e.art)}</span>
        <div class="akt-was"><b>${esc(e.name || 'Anonym')}</b> ${esc(was)}${dazu ? ` <span class="hinweis">· ${esc(dazu)}</span>` : ''}${e.test ? ' <span class="akt-test">Test</span>' : ''}${e.text ? `<q>${esc(e.text)}</q>` : ''}</div>
        <span class="akt-quelle">${esc(quelle ? quelle.name : e.quelle)}</span></li>`;
  }
  function zeichne(neuAb) {
    let vorher = '';
    const zeilen = eintraege.map(e => {
      const heute = tag(e.t), kopf = heute === vorher ? '' : `<li class="akt-tag">${esc(heute)}</li>`;
      vorher = heute;
      return kopf + zeile(e, e.nr > neuAb);
    });
    const gefiltert = filter.arten.length || filter.quellen.length || filter.zeit !== 'alles' || !filter.tests || suche;
    $('#akt-liste').innerHTML = zeilen.join('') || (gefiltert
      ? '<li class="hinweis">Zu diesem Filter gibt es keine Einträge.</li>'
      : '<li class="hinweis">Noch nichts passiert. Sobald jemand folgt, abonniert oder Kanalpunkte einlöst, steht es hier.</li>');
    $('#akt-mehr').hidden = !mehr;
  }

  // frisch = Filter geändert, sonst kommen nur neue Einträge oben dazu
  async function hole(frisch) {
    const ich = ++lauf;
    const r = await op('aktivitaeten.liste', { ...anfrage(), anzahl: SEITE });
    if (ich !== lauf) return;
    const oben = !frisch && eintraege.length ? eintraege[0].nr : Infinity;
    const letzte = r.liste.length ? r.liste[r.liste.length - 1].nr : 0;
    const aeltere = !frisch && r.mehr ? eintraege.filter(e => e.nr < letzte) : [];
    // ist inzwischen mehr als eine Seite passiert, fehlte dazwischen etwas: dann von vorn
    const luecke = !aeltere.length || oben < letzte;
    eintraege = luecke ? r.liste : [...r.liste, ...aeltere];
    if (luecke) mehr = r.mehr;
    chips($('#akt-arten'), ARTEN, 'arten', r.anzahl);
    zeichne(oben);
  }
  const neu = () => hole(true);

  // ---------- Bedienung ----------
  // erst beim ersten Öffnen: app.js wird nach dieser Datei geladen
  let eingerichtet = false;
  function einrichten() {
    if (eingerichtet) return;
    eingerichtet = true;
    $('#akt-zeit').value = filter.zeit;
    $('#akt-tests').checked = filter.tests;
    $('#akt-zeit').onchange = e => { filter.zeit = e.target.value; geaendert(); };
    $('#akt-tests').onchange = e => { filter.tests = e.target.checked; geaendert(); };
    let tippen;
    $('#akt-suche').oninput = e => { clearTimeout(tippen); tippen = setTimeout(() => { suche = e.target.value.trim(); versuch(neu)(); }, 200); };
    $('#akt-tests-weg').onclick = versuch(async () => {
      const n = await op('aktivitaeten.leeren', { nurTests: true });
      toast(`${n} Test-Ereignisse gelöscht`);
      await neu();
    });
    $('#akt-leeren').onclick = versuch(async () => {
      if (!confirm('Alle Aktivitäten löschen? Das lässt sich nicht rückgängig machen.')) return;
      await op('aktivitaeten.leeren', {});
      await neu();
    });
    $('#akt-mehr').onclick = versuch(async () => {
      const ich = ++lauf;
      const r = await op('aktivitaeten.liste', { ...anfrage(), anzahl: SEITE, vor: eintraege[eintraege.length - 1].nr });
      if (ich !== lauf) return;
      eintraege.push(...r.liste);
      mehr = r.mehr;
      zeichne(Infinity);
    });
  }

  // Neues sofort zeigen; der Server braucht einen Moment zum Speichern
  const sichtbar = () => $('#aktivitaeten').classList.contains('aktiv') && !document.hidden;
  const nachladen = () => { if (sichtbar()) hole(false).catch(() => {}); };
  let warten;
  document.addEventListener('ereignis', ev => {
    if (warten || !/^(Twitch|YouTube|Kick|Kofi|PayPal|StreamElements|Streamlabs)\./.test(ev.detail.event) || /Message$/.test(ev.detail.event)) return;
    warten = setTimeout(() => { warten = null; nachladen(); }, 400);
  });
  document.addEventListener('visibilitychange', nachladen);

  const laden = async () => { einrichten(); chips($('#akt-quellen'), QUELLEN, 'quellen'); await neu(); };
  // auch für die Kachel im Dashboard
  return Object.assign(laden, { zeile, ARTEN });
})();
