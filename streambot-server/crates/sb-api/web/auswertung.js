// Tab „Auswertung“: wie läuft der Stream? Zahlen, Verläufe, Titel und Kategorien im Vergleich.
// Die Messwerte sammelt der Server (sb-community/src/auswertung.rs), hier werden sie nur gezeigt.
'use strict';

const ladeAuswertung = (() => {
  // Reihenfolge wie im Server: Twitch, YouTube, Kick
  const FARBEN = ['#a970ff', '#e34948', '#199e70'];
  const CHAT_FARBE = '#3987e5';
  const ARTEN = {
    follow: 'Follow', sub: 'Neuer Sub', resub: 'Resub', geschenkt: 'Verschenkte Subs', bits: 'Bits', raid: 'Raid', spende: 'Spende',
  };
  const MINUTE = 60;
  // ab dieser Lücke (Sekunden) zwischen zwei Messungen wird die Linie unterbrochen
  const LUECKE = 180;

  let gewaehlt = null;     // Start des angezeigten Streams, null = der laufende oder letzte
  let d = null, liste = { streams: [], kategorien: [] }, weg = { liste: [] };
  let gezeigt = '';        // zuletzt gezeichneter Stand, damit nicht ohne Grund neu gezeichnet wird
  let lauf = 0;

  const zahl = (n, stellen = 0) => Number(n || 0).toLocaleString('de-DE', { maximumFractionDigits: stellen });
  const uhr = t => new Date(t * 1000).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
  const wann = t => new Date(t * 1000).toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' });
  const zeitspanne = sek => dauer(Math.max(0, Math.round(sek / 60)));
  const jeMinute = (n, sek) => sek > 0 ? zahl(n / (sek / 60), 1) : '–';
  const strich = (n, stellen) => n === null || n === undefined ? '–' : zahl(n, stellen);
  const summe = p => p.z.reduce((s, x) => s + (x || 0), 0);
  const geld = n => Number(n).toLocaleString('de-DE', { style: 'currency', currency: /^[A-Z]{3}$/.test(d.waehrung) ? d.waehrung : 'EUR' });
  const mittel = l => l.length ? l.reduce((a, b) => a + b, 0) / l.length : null;

  // ---------- Kopf und Kacheln ----------
  function kopf() {
    const a = d.abschnitte[d.abschnitte.length - 1] || {};
    const bis = d.live ? Date.now() / 1000 : d.ende;
    const wahl = liste.streams.map(s => `<option value="${s.start}" ${s.start === d.start ? 'selected' : ''}>${esc(wann(s.start))} ${esc(s.titel || '')}</option>`).join('');
    return `<div class="karte aw-kopf">
      <div class="aw-lage">
        ${d.live ? '<span class="aw-live">● Live</span>' : '<span class="aw-aus">Beendet</span>'}
        <span>${esc(wann(d.start))}</span><span>${zeitspanne(bis - d.start)}</span>
        <label class="aw-wahl">Stream <select id="aw-stream">${wahl}</select></label>
      </div>
      <dl class="aw-info">
        <div><dt>Titel</dt><dd>${esc(a.titel || '–')}</dd></div>
        <div><dt>Kategorie</dt><dd>${esc(a.kategorie || '–')}</dd></div>
      </dl>
      ${d.ab - d.start > 300 ? `<p class="hinweis">Gemessen wird erst seit ${esc(uhr(d.ab))}, vorher lief der Server nicht mit.</p>` : ''}
    </div>`;
  }

  function kacheln() {
    const p = d.punkte, jetzt = p[p.length - 1];
    const k = (titel, wert, zusatz) => `<div class="aw-kachel"><span>${titel}</span><b>${wert}</b><small>${zusatz || ''}</small></div>`;
    const kacheln = [];
    if (d.live) {
      // Trend: die letzten 10 Minuten gegen die 10 davor
      const im = (von, bis) => mittel(p.filter(x => x.t > jetzt.t - von * MINUTE && x.t <= jetzt.t - bis * MINUTE).map(summe));
      const neu = im(10, 0), alt = im(20, 10), diff = neu !== null && alt !== null ? Math.round(neu - alt) : null;
      kacheln.push(k('Zuschauer jetzt', zahl(summe(jetzt)), diff === null || p.length < 15 ? '' : diff > 0 ? `▲ ${zahl(diff)} in 10 Minuten` : diff < 0 ? `▼ ${zahl(-diff)} in 10 Minuten` : 'gleichbleibend'));
    }
    const frueher = mittel(liste.streams.filter(s => s.start < d.start && s.schnitt !== null).slice(0, 5).map(s => s.schnitt));
    const sek = d.ende - d.ab;
    const entfolgt = weg.liste.filter(e => e.konto && e.t >= d.ab && e.t <= d.ende).length;
    kacheln.push(
      k('Im Durchschnitt', strich(d.schnitt, 1), frueher === null ? 'Zuschauer' : `Streams davor: ${zahl(frueher, 1)}`),
      k('Spitze', strich(d.spitze), d.spitzeUm ? `um ${esc(uhr(d.spitzeUm))}` : ''),
      k('Chatnachrichten', zahl(d.nachrichten), `${jeMinute(d.nachrichten, sek)} pro Minute`),
      k('Leute im Chat', zahl(d.chatter), `${zahl(d.neueChatter)} zum ersten Mal`),
      k('Neue Follower', zahl(d.follower), entfolgt ? `${zahl(entfolgt)} entfolgt` : sek >= 600 ? `${zahl(d.follower / (sek / 3600), 1)} pro Stunde` : ''),
      k('Neue Subs', zahl(d.subs), d.geschenkt ? `davon ${zahl(d.geschenkt)} verschenkt` : d.resubs ? `dazu ${zahl(d.resubs)} Resubs` : ''),
    );
    if (d.bits) kacheln.push(k('Bits', zahl(d.bits)));
    if (d.spenden) kacheln.push(k('Spenden', esc(geld(d.spenden))));
    if (d.raids) kacheln.push(k('Raids', zahl(d.raids)));
    return `<div class="aw-kacheln">${kacheln.join('')}</div>`;
  }

  // ---------- Verläufe ----------
  // runde Obergrenze und Schrittweite für die y-Achse
  function skala(max) {
    const roh = Math.max(max, 4) / 4;
    const zehner = 10 ** Math.floor(Math.log10(roh));
    const schritt = Math.max(1, [1, 2, 2.5, 5, 10].map(f => f * zehner).find(s => s >= roh && Number.isInteger(s)) || Math.ceil(roh));
    return { schritt, oben: Math.ceil(Math.max(max, 4) / schritt) * schritt };
  }

  // Gemeinsamer Rahmen beider Verläufe: Achsen, Gitter und Umrechnung in Pixel
  function rahmen(breite, hoehe, max, obenFrei) {
    const li = 44, re = 12, unten = 24;
    const von = d.ab, bis = Math.max(d.ende, von + 5 * MINUTE);
    const { schritt, oben } = skala(max);
    const x = t => li + (t - von) / (bis - von) * (breite - li - re);
    const y = v => hoehe - unten - v / oben * (hoehe - unten - obenFrei);
    let s = '';
    for (let v = 0; v <= oben; v += schritt) s += `<line class="aw-gitter" x1="${li}" x2="${breite - re}" y1="${y(v)}" y2="${y(v)}"/><text x="${li - 8}" y="${y(v) + 4}" text-anchor="end">${zahl(v)}</text>`;
    const platz = Math.max(2, Math.floor((breite - li - re) / 80));
    const takt = [5, 10, 15, 30, 60, 120, 240, 480].find(m => (bis - von) / 60 / m <= platz) || 1440;
    // Striche auf volle Uhrzeiten legen (Ortszeit)
    const versatz = new Date(von * 1000).getTimezoneOffset() * 60;
    for (let t = Math.ceil((von - versatz) / (takt * 60)) * takt * 60 + versatz; t <= bis; t += takt * 60) {
      if (x(t) < li + 14 || x(t) > breite - re - 14) continue;
      s += `<text x="${x(t)}" y="${hoehe - 6}" text-anchor="middle">${esc(uhr(t))}</text>`;
    }
    return { x, y, svg: s, li, re, unten, von, bis };
  }

  const plattformen = () => [0, 1, 2].filter(i => d.punkte.some(p => p.z[i] !== null));

  function zeichneZuschauer(box) {
    const breite = box.clientWidth, hoehe = 260, reihen = plattformen();
    const r = rahmen(breite, hoehe, Math.max(...d.punkte.map(summe)), 26);
    let s = r.svg;
    // Abschnitte: Linie bei jedem Wechsel, darüber Nummer und Kategorie, soweit Platz ist
    d.abschnitte.forEach((a, i) => {
      const x1 = Math.max(r.li, r.x(a.t)), platz = r.x(a.bis) - x1 - 8;
      if (i) s += `<line class="aw-wechsel" x1="${x1}" x2="${x1}" y1="8" y2="${r.y(0)}"/>`;
      const voll = `${i + 1} ${a.kategorie}`, zeichen = Math.floor(platz / 6.6);
      const text = voll.length <= zeichen ? voll : zeichen >= 8 ? voll.slice(0, zeichen - 1) + '…' : zeichen >= 1 ? String(i + 1) : '';
      if (text) s += `<text x="${x1 + 5}" y="17">${esc(text)}</text>`;
    });
    // zusammenhängende Stücke ohne Lücke
    const stuecke = [];
    d.punkte.forEach((p, i) => {
      if (!i || p.t - d.punkte[i - 1].t > LUECKE) stuecke.push([]);
      stuecke[stuecke.length - 1].push(p);
    });
    const bis = (p, n) => reihen.slice(0, n).reduce((a, i) => a + (p.z[i] || 0), 0);
    for (const l of stuecke) {
      const punkte = n => l.map(p => `${r.x(p.t).toFixed(1)},${r.y(bis(p, n)).toFixed(1)}`);
      reihen.forEach((i, n) => {
        s += `<polygon points="${punkte(n + 1).concat(punkte(n).reverse()).join(' ')}" fill="${FARBEN[i]}" fill-opacity=".18"/>`;
        s += l.length > 1 ? `<polyline points="${punkte(n + 1).join(' ')}" fill="none" stroke="${FARBEN[i]}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>`
          : `<circle cx="${r.x(l[0].t)}" cy="${r.y(bis(l[0], n + 1))}" r="4" fill="${FARBEN[i]}"/>`;
      });
    }
    for (const e of d.ereignisse.filter(e => e.art === 'raid' && e.t >= r.von && e.t <= r.bis)) s += `<circle class="aw-raid" cx="${r.x(e.t)}" cy="${r.y(0)}" r="5"/>`;
    svg(box, breite, hoehe, s, r, 'Zuschauer im Verlauf');
  }

  // Nachrichten je Säule, als Durchschnitt pro Minute
  function chatSaeulen(anzahl) {
    const minuten = Math.max(1, (d.ende - d.ab) / 60);
    const breite = ([1, 2, 5, 10, 15, 30, 60].find(m => minuten / m <= anzahl) || 120) * MINUTE;
    const l = [];
    let vorher = { t: d.ab, nachrichten: 0 };
    for (const p of d.punkte) {
      const i = Math.max(0, Math.floor((p.t - 1 - d.ab) / breite));
      l[i] = l[i] || { von: d.ab + i * breite, bis: d.ab + (i + 1) * breite, n: 0 };
      l[i].n += p.nachrichten - vorher.nachrichten;
      vorher = p;
    }
    const saeulen = l.filter(Boolean);
    // die letzte Säule ist meist noch nicht voll
    for (const s of saeulen) s.wert = s.n / Math.max(1, (Math.min(s.bis, d.ende) - s.von) / 60);
    return saeulen;
  }

  function zeichneChat(box) {
    const breite = box.clientWidth, hoehe = 170;
    const l = chatSaeulen(Math.min(90, breite / 9));
    const r = rahmen(breite, hoehe, Math.max(0, ...l.map(b => b.wert)), 10);
    let s = r.svg;
    for (const b of l) {
      if (!b.wert) continue;
      const x1 = r.x(b.von), voll = r.x(Math.min(b.bis, r.bis)) - x1, w = Math.max(1, Math.min(24, voll - 2)), y = r.y(b.wert), h = r.y(0) - y, k = Math.min(4, w / 2, h);
      const x = x1 + (voll - w) / 2;
      s += `<path fill="${CHAT_FARBE}" d="M${x} ${y + h}V${y + k}Q${x} ${y} ${x + k} ${y}H${x + w - k}Q${x + w} ${y} ${x + w} ${y + k}V${y + h}Z"/>`;
    }
    svg(box, breite, hoehe, s, r, 'Chatnachrichten pro Minute');
  }

  // SVG einsetzen, mit Fadenkreuz und Werten unter der Maus (oder mit den Pfeiltasten)
  function svg(box, breite, hoehe, inhalt, r, name) {
    box.innerHTML = `<svg width="${breite}" height="${hoehe}" viewBox="0 0 ${breite} ${hoehe}" role="img" tabindex="0" aria-label="${name}">${inhalt}<line class="aw-faden" y1="8" y2="${hoehe - r.unten}" hidden/></svg><div class="aw-tipp" hidden></div>`;
    const el = box.querySelector('svg'), faden = box.querySelector('.aw-faden'), tipp = box.querySelector('.aw-tipp');
    let stelle = d.punkte.length - 1;
    const zeige = i => {
      stelle = Math.max(0, Math.min(d.punkte.length - 1, i));
      const p = d.punkte[stelle], x = r.x(p.t);
      faden.setAttribute('x1', x); faden.setAttribute('x2', x);
      faden.removeAttribute('hidden');
      tipp.innerHTML = tippText(p, stelle);
      tipp.hidden = false;
      const w = tipp.offsetWidth;
      tipp.style.left = (x + 14 + w > breite ? Math.max(0, x - 14 - w) : x + 14) + 'px';
    };
    const weg = () => { tipp.hidden = true; faden.setAttribute('hidden', ''); };
    el.onpointermove = el.onpointerdown = ev => {
      const t = r.von + (ev.clientX - el.getBoundingClientRect().left - r.li) / (breite - r.li - r.re) * (r.bis - r.von);
      let i = d.punkte.findIndex(p => p.t >= t);
      if (i < 0) i = d.punkte.length - 1;
      if (i && t - d.punkte[i - 1].t < d.punkte[i].t - t) i--;
      zeige(i);
    };
    el.onpointerleave = weg;
    el.onblur = weg;
    el.onkeydown = ev => {
      const s = { ArrowLeft: -1, ArrowRight: 1 }[ev.key];
      if (s) { ev.preventDefault(); zeige(tipp.hidden ? stelle : stelle + s); }
    };
  }

  function tippText(p, i) {
    const reihen = plattformen(), vor = d.punkte[i - 1] || { t: d.ab, nachrichten: 0 };
    const a = d.abschnitte.filter(x => x.t <= p.t).pop();
    const nah = d.ereignisse.filter(e => e.t > vor.t && e.t <= p.t).slice(0, 5);
    return `<b>${esc(uhr(p.t))}</b>
      <div><span>Zuschauer</span><b>${zahl(summe(p))}</b></div>
      ${reihen.length > 1 ? reihen.map(n => `<div><span><i style="background:${FARBEN[n]}"></i>${d.plattformen[n]}</span><b>${strich(p.z[n])}</b></div>`).join('') : ''}
      <div><span>Nachrichten</span><b>${zahl(p.nachrichten - vor.nachrichten)}</b></div>
      ${a ? `<p>${esc(a.kategorie)}</p><p>${esc(a.titel)}</p>` : ''}
      ${nah.map(e => `<p>${ereignisText(e)}</p>`).join('')}`;
  }

  function verlaeufe() {
    const reihen = plattformen(), raids = d.ereignisse.some(e => e.art === 'raid');
    const legende = (reihen.length > 1 ? reihen.map(i => `<span><i style="background:${FARBEN[i]}"></i>${d.plattformen[i]}</span>`).join('') : '')
      + (raids ? '<span><i class="aw-raid-punkt"></i>Raid</span>' : '');
    // dieselben Werte zum Nachlesen, in höchstens etwa 40 Zeilen
    const zeilen = chatSaeulen(40).map(b => {
      const p = d.punkte.filter(x => x.t > b.von && x.t <= b.bis || x.t === d.ab && b.von === d.ab);
      return `<tr><td>${esc(uhr(b.von))}</td><td>${strich(mittel(p.map(summe)), 1)}</td>${reihen.length > 1 ? reihen.map(i => `<td>${strich(mittel(p.map(x => x.z[i] || 0)), 1)}</td>`).join('') : ''}<td>${zahl(b.n)}</td></tr>`;
    }).join('');
    return `<div class="karte">
      <div class="karte-kopf"><h2>Zuschauer</h2><div class="aw-legende">${legende}</div></div>
      <div class="aw-bild" id="aw-zuschauer"></div>
      <h2>Chatnachrichten pro Minute</h2>
      <div class="aw-bild" id="aw-chat"></div>
      <details id="aw-werte"><summary>Werte als Tabelle</summary><div class="aw-rollen"><table class="tabelle aw-zahlen"><thead><tr><th>Ab</th><th>Zuschauer</th>${reihen.length > 1 ? reihen.map(i => `<th>${d.plattformen[i]}</th>`).join('') : ''}<th>Nachrichten</th></tr></thead><tbody>${zeilen}</tbody></table></div></details>
    </div>`;
  }

  // ---------- Titel und Kategorien ----------
  function abschnitte() {
    // hervorheben lohnt erst, wenn es etwas zu vergleichen gibt
    const beste = d.abschnitte.length > 1 ? Math.max(...d.abschnitte.map(a => a.schnitt || 0)) : 0;
    const zeilen = d.abschnitte.map((a, i) => ({ a, i })).reverse().map(({ a, i }) => `<tr>
      <td>${i + 1}</td><td>${esc(uhr(a.t))}</td><td class="aw-text"><b>${esc(a.kategorie || '–')}</b><br>${esc(a.titel)}</td><td>${zeitspanne(a.bis - a.t)}</td>
      <td>${strich(a.schnitt, 1)}${beste && a.schnitt === beste ? ' <span class="aw-beste">am besten</span>' : ''}</td><td>${strich(a.spitze)}</td>
      <td>${jeMinute(a.nachrichten, a.bis - a.t)}</td><td>${zahl(a.follower)}</td><td>${zahl(a.subs)}</td></tr>`).join('');
    return `<div class="karte"><h2>Titel und Kategorie</h2>
      <p class="hinweis">Bei jedem Wechsel beginnt eine neue Zeile. Die Nummern stehen auch oben im Verlauf.</p>
      <div class="aw-rollen"><table class="tabelle aw-zahlen"><thead><tr><th>Nr.</th><th>Ab</th><th class="aw-text">Kategorie und Titel</th><th>Dauer</th><th>Zuschauer im Durchschnitt</th><th>Spitze</th><th>Nachrichten pro Minute</th><th>Neue Follower</th><th>Neue Subs</th></tr></thead>
      <tbody>${zeilen || '<tr><td colspan="9" class="hinweis">Titel und Kategorie sind noch nicht bekannt.</td></tr>'}</tbody></table></div></div>`;
  }

  // ---------- Chat und Ereignisse ----------
  function ereignisText(e) {
    const wert = e.art === 'spende' ? geld(e.wert) : e.art === 'raid' ? `${zahl(e.wert)} Zuschauer` : e.art === 'bits' || e.art === 'geschenkt' ? zahl(e.wert) : e.art === 'resub' && e.wert ? `${zahl(e.wert)} Monate` : '';
    return `${ARTEN[e.art] || esc(e.art)}: ${esc(e.name || 'Anonym')}${wert ? ` (${esc(wert)})` : ''}`;
  }

  function listen() {
    const chat = d.topChatter.map(c => `<li><span>${esc(c.name)}${c.neu ? ' <small class="aw-neu">neu</small>' : ''}</span><b>${zahl(c.nachrichten)}</b></li>`).join('');
    const ereignisse = d.ereignisse.slice(-100).reverse().map(e => `<li><span class="zeit">${esc(uhr(e.t))}</span><span>${ereignisText(e)}</span></li>`).join('');
    return `<div class="aw-spalten">
      <div class="karte"><h2>Am meisten geschrieben</h2><ol class="aw-chatter">${chat || '<li class="hinweis">Noch keine Nachrichten.</li>'}</ol></div>
      <div class="karte"><h2>Follower, Subs, Raids und Spenden</h2><ul class="aw-ereignisse">${ereignisse || '<li class="hinweis">Noch nichts passiert.</li>'}</ul></div>
    </div>`;
  }

  // ---------- Entfolgt ----------
  function entfolgte() {
    const zeilen = weg.liste.slice(0, 100).map(e => `<tr><td>${esc(wann(e.t))}</td><td class="aw-text">${esc(e.name)}</td><td>${e.seit ? esc(datum(e.seit * 1000)) : '–'}</td><td>${e.konto ? 'Hat entfolgt' : '<span class="hinweis">Konto gelöscht oder gesperrt</span>'}</td></tr>`).join('');
    const stand = weg.fehler ? `<p class="fehler">${esc(weg.fehler)}</p>` : weg.geprueft ? `<p class="hinweis">Zuletzt geprüft: ${esc(wann(weg.geprueft))}</p>` : '';
    return `<div class="karte"><div class="karte-kopf"><h2>Entfolgt bei Twitch</h2><button class="klein" id="aw-pruefen">Jetzt prüfen</button></div>
      <p class="hinweis">Der Server vergleicht die Followerliste im Stream alle 10 Minuten, sonst jede Stunde. Die Zeit sagt, wann es ihm aufgefallen ist. Das siehst nur du, im Stream erscheint nichts.</p>${stand}
      <div class="aw-rollen aw-hoch"><table class="tabelle aw-zahlen"><thead><tr><th>Bemerkt</th><th class="aw-text">Name</th><th>Folgte seit</th><th>Grund</th></tr></thead><tbody>${zeilen || '<tr><td colspan="4" class="hinweis">Bisher niemand.</td></tr>'}</tbody></table></div></div>`;
  }

  // ---------- Alle Streams ----------
  function alleStreams() {
    const kat = liste.kategorien.map(k => `<tr><td class="aw-text">${esc(k.kategorie)}</td><td>${zahl(k.streams)}</td><td>${zeitspanne(k.sekunden)}</td><td>${zahl(k.schnitt, 1)}</td><td>${zahl(k.spitze)}</td><td>${jeMinute(k.nachrichten, k.sekunden)}</td><td>${k.sekunden >= 600 ? zahl(k.follower / (k.sekunden / 3600), 1) : '–'}</td></tr>`).join('');
    const streams = liste.streams.map(s => `<tr class="${s.start === d.start ? 'aktiv' : ''}"><td>${esc(wann(s.start))}</td><td class="aw-text">${esc(s.titel || '–')}</td><td>${zeitspanne(s.ende - s.start)}</td><td>${strich(s.schnitt, 1)}</td><td>${strich(s.spitze)}</td><td>${zahl(s.nachrichten)}</td><td>${zahl(s.follower)}</td><td>${zahl(s.subs)}</td>
      <td class="ov-aktionen"><button class="klein" data-awzeig="${s.start}">Ansehen</button> ${s.start === liste.laeuft ? '' : `<button class="klein gefahr" data-awweg="${s.start}">Löschen</button>`}</td></tr>`).join('');
    return `<div class="karte"><h2>Kategorien im Vergleich</h2>
        <p class="hinweis">Über alle gespeicherten Streams.</p>
        <div class="aw-rollen"><table class="tabelle aw-zahlen"><thead><tr><th class="aw-text">Kategorie</th><th>Streams</th><th>Dauer</th><th>Zuschauer im Durchschnitt</th><th>Spitze</th><th>Nachrichten pro Minute</th><th>Follower pro Stunde</th></tr></thead><tbody>${kat || '<tr><td colspan="7" class="hinweis">Noch keine Kategorie erfasst.</td></tr>'}</tbody></table></div></div>
      <div class="karte"><h2>Gespeicherte Streams</h2>
        <div class="aw-rollen"><table class="tabelle aw-zahlen"><thead><tr><th>Start</th><th class="aw-text">Titel</th><th>Dauer</th><th>Zuschauer im Durchschnitt</th><th>Spitze</th><th>Nachrichten</th><th>Neue Follower</th><th>Neue Subs</th><th></th></tr></thead><tbody>${streams}</tbody></table></div></div>`;
  }

  // ---------- Laden und Zeichnen ----------
  function zeichneVerlaeufe() {
    if (!d || !$('#aw-zuschauer') || !$('#aw-zuschauer').clientWidth) return;
    zeichneZuschauer($('#aw-zuschauer'));
    zeichneChat($('#aw-chat'));
  }

  function pruefKnopf() {
    $('#aw-pruefen').onclick = versuch(async e => {
      e.target.disabled = true;
      try { await op('follower.pruefen'); toast('Followerliste verglichen'); } finally { gezeigt = ''; await lade(); }
    });
  }

  function zeichne() {
    const box = $('#aw-inhalt');
    if (!d) {
      box.innerHTML = '<div class="karte"><h2>Noch kein Stream ausgewertet</h2><p>Sobald du live gehst, erscheinen hier nach etwa einer Minute Zuschauer, Chat, Titel und Kategorie. Du musst nichts einschalten.</p><p><a class="knopf" href="#hilfe/auswertung">Hilfe</a></p></div>' + entfolgte();
      pruefKnopf();
      return;
    }
    const offen = $('#aw-werte') && $('#aw-werte').open;
    box.innerHTML = kopf() + kacheln() + verlaeufe() + abschnitte() + listen() + entfolgte() + alleStreams();
    pruefKnopf();
    $('#aw-werte').open = offen;
    zeichneVerlaeufe();
    const zeige = versuch(async start => {
      // der neueste Stream läuft von selbst weiter mit
      gewaehlt = liste.streams[0] && liste.streams[0].start === start ? null : start;
      await lade();
    });
    $('#aw-stream').onchange = e => zeige(Number(e.target.value));
    box.querySelectorAll('[data-awzeig]').forEach(b => b.onclick = async () => { await zeige(Number(b.dataset.awzeig)); window.scrollTo(0, 0); });
    box.querySelectorAll('[data-awweg]').forEach(b => b.onclick = versuch(async () => {
      if (!confirm('Auswertung dieses Streams löschen?')) return;
      const start = Number(b.dataset.awweg);
      await op('auswertung.loeschen', { start });
      if (gewaehlt === start) gewaehlt = null;
      await lade();
    }));
  }

  async function lade() {
    const ich = ++lauf;
    const [stand, l, w] = await Promise.all([op('auswertung.stand', gewaehlt ? { start: gewaehlt } : {}), op('auswertung.liste'), op('follower.entfolgt')]);
    if (ich !== lauf) return;
    d = stand; liste = l; weg = w;
    // jede Minute neu wegen der Laufzeit, sonst nur bei neuen Zahlen
    const neu = JSON.stringify([stand, l, w, stand && stand.live && Math.floor(Date.now() / 60000)]);
    if (neu === gezeigt) return;
    // eine offene Auswahl nicht unter der Maus wegnehmen
    if (document.activeElement && document.activeElement.id === 'aw-stream' && gezeigt && d && Number($('#aw-stream').value) === d.start) return;
    gezeigt = neu;
    zeichne();
  }

  const sichtbar = () => $('#auswertung').classList.contains('aktiv') && !document.hidden;
  setInterval(() => { if (sichtbar()) lade().catch(() => {}); }, 15000);
  let warten;
  window.addEventListener('resize', () => { clearTimeout(warten); warten = setTimeout(() => { if (sichtbar()) zeichneVerlaeufe(); }, 150); });

  return async () => { gezeigt = ''; await lade(); };
})();
