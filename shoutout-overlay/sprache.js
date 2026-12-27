/* Englische Fassung der Seiten in diesem Ordner. Die Seiten selbst sind deutsch, hier steht das Englische dazu
   (deutsch: englisch, `{}` = eingesetzter Wert); übersetzt wird im Browser, auch per file://.
   Einstellseiten und Docks: Wahl unter „Sprache / Language“, sonst Browsersprache.
   Overlays im Stream (data-stream) bleiben deutsch, außer die Adresse enthält sprache=en.
   Copyright (C) 2026 areadox – AGPL-3.0-or-later, siehe LICENSE */
(function () {
  'use strict';
  const EN = {
    "Schaut mal vorbei!": "Go and check them out!",
    "Zuletzt gespielt: {}": "Last played: {}",
    "Verbunden ✔ – warte auf Shoutout": "Connected ✔ – waiting for a shoutout",
    "Szene nicht lesbar – Seitenberechtigungen prüfen": "Scene cannot be read – check the page permissions",
    "Gaming-Szene aktiv ✔": "Gaming scene active ✔",
    "Andere Szene – Shoutouts warten ({})": "Other scene – shoutouts waiting ({})",
    "Empfangen: {}": "Received: {}",
    "Testkarte": "Test card",
    "Verbunden ✔": "Connected ✔",
    "Verbinde mit {} …": "Connecting to {} …",
    "Passwort falsch": "Wrong password",
    "Passwort falsch – ?passwort=… angeben": "Wrong password – add ?passwort=…",
    "Keine Verbindung ✘ – neuer Versuch in 3 s": "No connection ✘ – trying again in 3 s",
  };

  // >>> vorlage sprache.js: nicht hier ändern, sondern in vorlagen/
  const imStream = document.currentScript.hasAttribute('data-stream');
  const adresse = new URLSearchParams(location.search).get('sprache');
  let wahl = (document.cookie.match(/(?:^|; )sprache=(de|en)/) || [])[1] || '';
  if (!wahl) try { wahl = localStorage.getItem('sprache') || ''; } catch (e) {}
  const englisch = imStream ? adresse === 'en' : wahl || adresse ? (wahl || adresse) === 'en' : !/^de/i.test(navigator.language || 'de');

  // Auswahl „Sprache / Language“, falls die Seite eine hat
  document.addEventListener('DOMContentLoaded', () => {
    const s = document.getElementById('sprachwahl');
    if (!s) return;
    s.value = wahl;
    s.onchange = () => {
      document.cookie = `sprache=${s.value}; Path=/; SameSite=Lax; Max-Age=${s.value ? 31536000 : 0}`;
      try { s.value ? localStorage.setItem('sprache', s.value) : localStorage.removeItem('sprache'); } catch (e) {}
      location.reload();
    };
  });
  if (!englisch) return;

  const fest = new Map(), vorlagen = [];
  for (const [de, en] of Object.entries(EN)) {
    if (de.includes('{}')) vorlagen.push([new RegExp('^' + de.split('{}').map(x => x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('([\\s\\S]*?)') + '$'), en]);
    else fest.set(de, en);
  }
  const t = s => {
    const kern = String(s).trim(), k = kern.replace(/[ \t\n]+/g, ' ');
    if (!k) return s;
    let en = fest.get(k);
    if (en === undefined) for (const [re, vorlage] of vorlagen) {
      const m = re.exec(k);
      if (m) { let i = 1; en = vorlage.replace(/\{\}/g, () => t(m[i++])); break; }
    }
    return en === undefined ? s : String(s).replace(kern, () => en);
  };
  const setze = (alt, neu, tun) => { if (neu !== alt) tun(neu); };
  const element = e => {
    for (const a of ['title', 'placeholder', 'aria-label', 'label', 'alt']) {
      const v = e.getAttribute(a);
      if (v) setze(v, t(v), n => e.setAttribute(a, n));
    }
  };
  const gehe = n => {
    if (n.nodeType === 3) {
      const p = n.parentNode && n.parentNode.nodeName;
      if (p !== 'SCRIPT' && p !== 'STYLE' && p !== 'TEXTAREA') setze(n.nodeValue, t(n.nodeValue), x => { n.nodeValue = x; });
    } else if (n.nodeType === 1) {
      element(n);
      n.childNodes.forEach(gehe);
    }
  };
  new MutationObserver(liste => {
    for (const m of liste) {
      if (m.type === 'childList') m.addedNodes.forEach(gehe);
      else if (m.type === 'characterData') gehe(m.target);
      else element(m.target);
    }
  }).observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['title', 'placeholder', 'aria-label', 'label', 'alt'] });
  for (const f of ['confirm', 'alert']) { const alt = window[f].bind(window); window[f] = s => alt(t(s)); }
  document.documentElement.lang = 'en';
  gehe(document.documentElement);
  // <<< vorlage sprache.js
})();
