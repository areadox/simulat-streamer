// Alert-Baukasten: selbst gestaltete Alerts aus Ebenen (Bild/GIF, Text, Form, Profilbild).
// Wird vom Overlay (follow-alert.html) und vom Editor (alerts-einstellungen.html) benutzt.
// Gespeichert pro Alert-Art in alerts.json: { stil: 'baukasten', baukasten: { ein, aus, ebenen: [...] } }
// Koordinaten in Pixeln auf der 1920×1080-Fläche.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later
(function () {
  const SCHRIFTEN = [
    ['Segoe UI, Arial, sans-serif', 'Standard'],
    ['Impact, Haettenschweiler, sans-serif', 'Impact'],
    ['Arial Black, Arial, sans-serif', 'Arial Black'],
    ['Georgia, serif', 'Georgia'],
    ['Comic Sans MS, Comic Sans, cursive', 'Comic Sans'],
    ['Courier New, monospace', 'Schreibmaschine'],
    ['Trebuchet MS, sans-serif', 'Trebuchet'],
    ['Verdana, sans-serif', 'Verdana'],
  ];
  const EIN = [['blende', 'Einblenden'], ['oben', 'Von oben'], ['unten', 'Von unten'], ['links', 'Von links'],
    ['rechts', 'Von rechts'], ['zoom', 'Heranzoomen'], ['plopp', 'Aufploppen'], ['drehen', 'Hereindrehen']];
  const EFFEKTE = [['', 'Kein Effekt'], ['pulsieren', 'Pulsieren'], ['wackeln', 'Wackeln'], ['schweben', 'Schweben'],
    ['drehen', 'Drehen'], ['leuchten', 'Leuchten'], ['blinken', 'Blinken']];

  const CSS = `
  .bk-buehne { position: absolute; left: 0; top: 0; width: 1920px; height: 1080px; pointer-events: none; overflow: hidden; }
  .bk-alert { position: absolute; inset: 0; opacity: 0; }
  .bk-ebene { position: absolute; box-sizing: border-box; }
  .bk-ebene > .bk-innen { width: 100%; height: 100%; box-sizing: border-box; }
  .bk-ebene img { width: 100%; height: 100%; display: block; }
  .bk-text { display: flex; align-items: center; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.15; }
  .bk-alert.ein-blende   { animation: bkBlende .5s ease-out forwards; }
  .bk-alert.ein-oben     { animation: bkOben .6s cubic-bezier(.2,1.3,.4,1) forwards; }
  .bk-alert.ein-unten    { animation: bkUnten .6s cubic-bezier(.2,1.3,.4,1) forwards; }
  .bk-alert.ein-links    { animation: bkLinks .6s cubic-bezier(.2,1.3,.4,1) forwards; }
  .bk-alert.ein-rechts   { animation: bkRechts .6s cubic-bezier(.2,1.3,.4,1) forwards; }
  .bk-alert.ein-zoom     { animation: bkZoom .6s ease-out forwards; }
  .bk-alert.ein-plopp    { animation: bkPlopp .6s cubic-bezier(.2,1.6,.4,1) forwards; }
  .bk-alert.ein-drehen   { animation: bkDrehen .7s ease-out forwards; }
  .bk-alert.aus-blende   { animation: bkBlende .45s ease-in reverse forwards; }
  .bk-alert.aus-oben     { animation: bkOben .5s ease-in reverse forwards; }
  .bk-alert.aus-unten    { animation: bkUnten .5s ease-in reverse forwards; }
  .bk-alert.aus-links    { animation: bkLinks .5s ease-in reverse forwards; }
  .bk-alert.aus-rechts   { animation: bkRechts .5s ease-in reverse forwards; }
  .bk-alert.aus-zoom     { animation: bkZoom .5s ease-in reverse forwards; }
  .bk-alert.aus-plopp    { animation: bkZoom .4s ease-in reverse forwards; }
  .bk-alert.aus-drehen   { animation: bkDrehen .5s ease-in reverse forwards; }
  .bk-alert.steht { opacity: 1; }
  @keyframes bkBlende { from { opacity: 0; } to { opacity: 1; } }
  @keyframes bkOben   { from { opacity: 0; transform: translateY(-500px); } to { opacity: 1; transform: none; } }
  @keyframes bkUnten  { from { opacity: 0; transform: translateY(500px); } to { opacity: 1; transform: none; } }
  @keyframes bkLinks  { from { opacity: 0; transform: translateX(-900px); } to { opacity: 1; transform: none; } }
  @keyframes bkRechts { from { opacity: 0; transform: translateX(900px); } to { opacity: 1; transform: none; } }
  @keyframes bkZoom   { from { opacity: 0; transform: scale(.3); } to { opacity: 1; transform: none; } }
  @keyframes bkPlopp  { 0% { opacity: 0; transform: scale(0); } 60% { opacity: 1; transform: scale(1.12); } 100% { opacity: 1; transform: none; } }
  @keyframes bkDrehen { from { opacity: 0; transform: rotate(-200deg) scale(.2); } to { opacity: 1; transform: none; } }
  .fx-pulsieren { animation: bkPuls 1.2s ease-in-out infinite; }
  .fx-wackeln   { animation: bkWackeln .5s ease-in-out infinite; }
  .fx-schweben  { animation: bkSchweben 2.4s ease-in-out infinite; }
  .fx-drehen    { animation: bkDreh 4s linear infinite; }
  .fx-leuchten  { animation: bkLeuchten 1.4s ease-in-out infinite; }
  .fx-blinken   { animation: bkBlinken 1s steps(2, start) infinite; }
  @keyframes bkPuls     { 50% { transform: scale(1.08); } }
  @keyframes bkWackeln  { 25% { transform: rotate(-4deg); } 75% { transform: rotate(4deg); } }
  @keyframes bkSchweben { 50% { transform: translateY(-14px); } }
  @keyframes bkDreh     { to { transform: rotate(360deg); } }
  @keyframes bkLeuchten { 50% { filter: brightness(1.5) drop-shadow(0 0 18px currentColor); } }
  @keyframes bkBlinken  { to { visibility: hidden; } }`;

  function stil(doc) {
    if (doc.getElementById('bk-stil')) return;
    const s = doc.createElement('style');
    s.id = 'bk-stil';
    s.textContent = CSS;
    doc.head.appendChild(s);
  }

  const zahl = (v, std) => { const n = Number(v); return v === '' || v == null || isNaN(n) ? std : n; };
  const farbe = (v, std) => /^#[0-9a-f]{6}$/i.test(String(v || '')) ? v : std;
  // nur https-Adressen, Bilder im eigenen Ordner oder eingebettete Bilder (Platzhalter im Editor)
  const sicher = url => /^(https:\/\/|data:image\/|alerts\/[\w-]+\/[\w.-]+$)/.test(String(url || ''));

  // Platzhalter: {name} {anzahl} {empfaenger} {nachricht} {stufe}
  function fuelle(text, w) {
    return String(text || '').replace(/\{(name|anzahl|empfaenger|nachricht|stufe)\}/g, (_, k) => w[k] == null ? '' : String(w[k]));
  }

  // Quelle eines Bilds: hochgeladene Datei (alerts/<art>/<datei>), Profilbild oder Adresse
  function bildQuelle(e, art, w) {
    if (e.quelle === 'avatar') return sicher(w.bild) ? w.bild : (e.datei ? 'alerts/' + art + '/' + e.datei : '');
    if (e.datei) return 'alerts/' + art + '/' + e.datei;
    return sicher(e.url) ? e.url : '';
  }

  function ebene(doc, e, art, w) {
    const el = doc.createElement('div');
    el.className = 'bk-ebene';
    el.dataset.id = e.id;
    const s = el.style;
    s.left = zahl(e.x, 0) + 'px'; s.top = zahl(e.y, 0) + 'px';
    s.width = Math.max(4, zahl(e.b, 200)) + 'px'; s.height = Math.max(4, zahl(e.h, 100)) + 'px';
    s.opacity = zahl(e.deckkraft, 100) / 100;
    if (zahl(e.drehung, 0)) s.transform = 'rotate(' + zahl(e.drehung, 0) + 'deg)';
    const innen = doc.createElement('div');
    innen.className = 'bk-innen' + (e.effekt ? ' fx-' + e.effekt : '');
    if (e.typ === 'bild') {
      const img = doc.createElement('img');
      img.alt = '';
      img.style.objectFit = e.fuellen ? 'cover' : 'contain';
      if (e.rund) img.style.borderRadius = '50%';
      else if (zahl(e.radius, 0)) img.style.borderRadius = zahl(e.radius, 0) + 'px';
      const q = bildQuelle(e, art, w);
      if (q) img.src = q;
      else img.style.visibility = 'hidden';   // ohne Bild kein kaputtes Symbol
      img.addEventListener('error', () => { img.style.visibility = 'hidden'; });
      innen.appendChild(img);
    } else if (e.typ === 'text') {
      innen.classList.add('bk-text');
      innen.textContent = fuelle(e.text, w);
      const t = innen.style;
      t.fontFamily = e.schrift || SCHRIFTEN[0][0];
      t.fontSize = Math.max(6, zahl(e.groesse, 48)) + 'px';
      t.color = farbe(e.farbe, '#ffffff');
      t.fontWeight = e.fett === false ? '400' : '800';
      t.fontStyle = e.kursiv ? 'italic' : 'normal';
      t.textTransform = e.gross ? 'uppercase' : 'none';
      t.justifyContent = { links: 'flex-start', rechts: 'flex-end' }[e.ausrichtung] || 'center';
      t.textAlign = e.ausrichtung === 'links' ? 'left' : e.ausrichtung === 'rechts' ? 'right' : 'center';
      if (zahl(e.kontur, 0)) t.webkitTextStroke = zahl(e.kontur, 0) + 'px ' + farbe(e.konturfarbe, '#000000');
      if (zahl(e.schatten, 0)) t.textShadow = '0 0 ' + zahl(e.schatten, 0) + 'px ' + farbe(e.schattenfarbe, '#000000') + ', 0 2px 4px rgba(0,0,0,.6)';
    } else {
      const f = innen.style;
      const a = farbe(e.farbe, '#05d9e8'), b = farbe(e.farbe2, '');
      f.background = b ? 'linear-gradient(' + zahl(e.verlauf, 135) + 'deg, ' + a + ', ' + b + ')' : a;
      f.borderRadius = e.form === 'kreis' ? '50%' : zahl(e.radius, 0) + 'px';
      if (zahl(e.rand, 0)) f.border = zahl(e.rand, 0) + 'px solid ' + farbe(e.randfarbe, '#ffffff');
      if (zahl(e.leuchten, 0)) f.boxShadow = '0 0 ' + zahl(e.leuchten, 0) + 'px ' + farbe(e.leuchtfarbe || e.farbe, '#05d9e8');
    }
    el.appendChild(innen);
    return el;
  }

  // Alle Ebenen in einen Behälter zeichnen. Untere Ebenen zuerst.
  function zeichne(behaelter, design, art, werte) {
    const doc = behaelter.ownerDocument;
    stil(doc);
    behaelter.innerHTML = '';
    for (const e of (design && design.ebenen) || []) {
      if (e && e.an !== false) behaelter.appendChild(ebene(doc, e, art, werte || {}));
    }
  }

  // Werte für die Platzhalter aus einem Alert
  function werte(a) {
    const t = a.tier;
    return {
      name: a.user || '', anzahl: a.amount == null ? '' : a.amount, empfaenger: a.recipient || '',
      nachricht: a.nachricht || '', stufe: !t ? '' : t === 'prime' ? 'Prime' : 'Tier ' + t, bild: a.bild || '',
    };
  }

  const neueId = () => 'e' + Math.random().toString(36).slice(2, 8);

  // Startpunkt für einen neuen Baukasten-Alert
  function vorlage() {
    return {
      ein: 'plopp', aus: 'blende',
      ebenen: [
        { id: neueId(), typ: 'form', x: 560, y: 120, b: 800, h: 220, farbe: '#14102a', farbe2: '#3a1260', radius: 28, rand: 4, randfarbe: '#ff2a6d', leuchten: 30, leuchtfarbe: '#ff2a6d' },
        { id: neueId(), typ: 'text', x: 600, y: 140, b: 720, h: 60, text: 'NEUER FOLLOWER', groesse: 34, farbe: '#05d9e8', gross: true },
        { id: neueId(), typ: 'text', x: 600, y: 200, b: 720, h: 110, text: '{name}', groesse: 72, farbe: '#ffffff', schatten: 16, schattenfarbe: '#ff2a6d', effekt: 'pulsieren' },
      ],
    };
  }

  window.Baukasten = { SCHRIFTEN, EIN, EFFEKTE, zeichne, werte, fuelle, vorlage, neueId, stil };
})();
