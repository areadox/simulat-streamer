// Schreibt crates/sb-api/web/lizenzen.txt: alle fremden Bestandteile mit ihren Lizenztexten.
// Aufruf nach jeder Änderung an Cargo.lock: node scripts/lizenzen.mjs   (braucht cargo)
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const wurzel = join(dirname(fileURLToPath(import.meta.url)), '..');
// Systeme, für die wir ausliefern oder die sich aus dem Quelltext bauen lassen
const ZIELE = ['x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu', 'x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc', 'x86_64-apple-darwin', 'aarch64-apple-darwin'];

const lies = pfad => readFileSync(pfad, 'utf8').replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').trim();
const vergleiche = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

// Pakete, die ihre Lizenzdatei nicht mitliefern: Urheber aus der LICENSE im Repo des Projekts
const RQUICKJS = 'MIT License\n\nCopyright (c) 2020 Mees Delzenne\nCopyright (c) 2025 Rquickjs Contributors\n\n' + MIT;
const OBJC2 = 'MIT License\n\nCopyright 2026 Mads Marquart\n\n' + MIT;
const OHNE_DATEI = {
  'rquickjs-core': RQUICKJS,
  'rquickjs-sys': RQUICKJS,
  block2: OBJC2,
  cms: 'Copyright (c) 2020-2025 The RustCrypto Project Developers\n\n' + MIT,
  dispatch2: OBJC2,
};
// steht im Repo des Projekts unter der unveränderten Apache-Lizenz; den Text bringt regex mit
const apache = () => lies(join(dirname([...pakete.values()].find(p => p.name === 'regex').manifest_path), 'LICENSE-APACHE'));
const ohneDatei = name => OHNE_DATEI[name] || (/^objc2(-|$)/.test(name) ? OBJC2 : /^sigstore-/.test(name) ? apache() : null);

// Was nicht als Rust-Paket kommt
const WEITERE = [
  {
    name: 'streamerz', url: 'https://github.com/PedroZamecki/streamerz', lizenz: 'MIT',
    wofuer: 'Codes der Trigger und Schritte für den Import aus Streamer.bot (sb-core/src/sb_codes.rs)',
    text: 'MIT License\n\nCopyright (c) 2026 Pedro Zamecki\n\n' + MIT,
  },
  {
    name: 'Rust-Standardbibliothek', url: 'https://github.com/rust-lang/rust', lizenz: 'MIT OR Apache-2.0',
    wofuer: 'in jedem Rust-Programm enthalten',
    text: 'Copyright (c) The Rust Project Contributors\n\n' + MIT,
  },
  {
    name: 'SQLite', url: 'https://www.sqlite.org/copyright.html', lizenz: 'Public Domain',
    wofuer: 'Datenbank, enthalten in libsqlite3-sys',
  },
  {
    name: 'AppImage type2-runtime', url: 'https://github.com/AppImage/type2-runtime', lizenz: 'MIT',
    wofuer: 'Startteil der Linux-Ausgabe (AppImage), enthält libfuse (LGPL-2.1), squashfuse (BSD-2-Clause), zstd, zlib und musl',
    text: 'MIT License\n\nCopyright (c) 2004-23 probonopd\n\n' + MIT,
  },
];

// ---------- Rust-Pakete ----------
const pakete = new Map();
for (const ziel of ZIELE) {
  const m = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', ziel], { cwd: wurzel, maxBuffer: 1 << 28 }));
  const paket = new Map(m.packages.map(p => [p.id, p]));
  const knoten = new Map(m.resolve.nodes.map(n => [n.id, n]));
  const eigene = new Set(m.workspace_members), gesehen = new Set(), offen = [...eigene];
  while (offen.length) {
    const id = offen.pop();
    if (gesehen.has(id)) continue;
    gesehen.add(id);
    if (!eigene.has(id)) { const p = paket.get(id); pakete.set(`${p.name} ${p.version}`, p); }
    // kind null = normale Abhängigkeit; Werkzeuge zum Bauen und Testen landen nicht im Programm
    for (const d of knoten.get(id).deps) if (d.dep_kinds.some(k => k.kind === null)) offen.push(d.pkg);
  }
}

const IST_LIZENZ = /^(licen[sc]e|copying|copyright|notice|unlicense)/i;
function* dateien(ordner) {
  for (const e of readdirSync(ordner, { withFileTypes: true })) {
    const pfad = join(ordner, e.name);
    if (e.isDirectory()) yield* dateien(pfad);
    else if (IST_LIZENZ.test(e.name) && !/\.(rs|c|h|py)$/i.test(e.name)) yield pfad;
  }
}

function lizenztexte(p) {
  const ordner = dirname(p.manifest_path);
  let liste = [...dateien(ordner)].map(pfad => ({ pfad, name: relative(ordner, pfad).split(sep).join('/') }))
    .filter(d => !/(^|\/)(wasi-libc|tests?|examples?|benches)\//.test(d.name))
    .sort((a, b) => vergleiche(a.name, b.name));
  // Bei freier Wahl („MIT OR Apache-2.0“) nehmen wir MIT; andere Texte sind dann nicht nötig
  const wahl = !/\bAND\b/.test(p.license || '') && liste.some(d => /^licen[sc]e.*mit/i.test(d.name));
  if (wahl) liste = liste.filter(d => d.name.includes('/') ? !/apache/i.test(d.name) : /mit|copyright|notice|third/i.test(d.name));
  const texte = liste.map(d => lies(d.pfad)).filter(Boolean);
  if (!texte.length && ohneDatei(p.name)) texte.push(ohneDatei(p.name));
  if (!texte.length) throw new Error(`${p.name} ${p.version} (${p.license}) liefert keine Lizenzdatei mit: in OHNE_DATEI eintragen`);
  return texte;
}

// gleiche Texte nur einmal, mit allen Paketen darüber
const texte = new Map();
const merke = (text, name) => {
  const k = text.replace(/\s+/g, ' ');
  if (!texte.has(k)) texte.set(k, { text, namen: [] });
  if (!texte.get(k).namen.includes(name)) texte.get(k).namen.push(name);
};
const namen = [...pakete.keys()].sort(vergleiche);
for (const w of WEITERE) if (w.text) merke(w.text, w.name);
for (const n of namen) for (const t of lizenztexte(pakete.get(n))) merke(t, n);

// ---------- Cargo.lock vollständig erfassen ----------
const lock = lies(join(wurzel, 'Cargo.lock')).split('[[package]]').slice(1)
  .filter(b => /^source = /m.test(b))
  .map(b => `${b.match(/^name = "(.*)"/m)[1]} ${b.match(/^version = "(.*)"/m)[1]}`);
const nichtDabei = lock.filter(n => !pakete.has(n)).sort(vergleiche);

const strich = '='.repeat(78);
const aus = [
  'Simulat-Streamer: fremde Bestandteile und ihre Lizenzen',
  'Simulat-Streamer: third-party components and their licences',
  strich,
  '',
  'Der Simulat-Streamer selbst: Copyright (C) 2026 areadox, AGPL-3.0-or-later.',
  'Simulat-Streamer itself: Copyright (C) 2026 areadox, AGPL-3.0-or-later.',
  'https://github.com/areadox/simulat-streamer',
  '',
  'Er enthält die folgenden Bestandteile anderer Urheber. Danke an alle, die daran',
  'arbeiten! Die vollständigen Lizenztexte stehen darunter.',
  'It contains the following components by other authors. Thanks to everyone who',
  'works on them! The full licence texts follow below.',
  '',
  'Erzeugt von / generated by streambot-server/scripts/lizenzen.mjs',
  '',
  strich, 'BESTANDTEILE / COMPONENTS', strich, '',
  ...WEITERE.map(w => `${w.name} | ${w.lizenz} | ${w.url}\n    ${w.wofuer}`),
  '',
  ...namen.map(n => { const p = pakete.get(n); return `${n} | ${p.license || 'siehe Text'} | ${p.repository || 'https://crates.io/crates/' + p.name}`; }),
  '',
  strich, 'LIZENZTEXTE / LICENCE TEXTS', strich,
  ...[...texte.values()].flatMap(t => ['', `--- ${t.namen.join(', ')}`, '', t.text, '']),
  strich, 'NICHT ENTHALTEN / NOT INCLUDED', strich, '',
  'Nur zum Bauen oder für andere Systeme nötig:',
  'Only needed for building or for other systems:',
  ...nichtDabei.map(n => `- ${n}`),
  '',
];
const ziel = join(wurzel, 'crates/sb-api/web/lizenzen.txt');
const neu = aus.join('\n');
if (!existsSync(ziel) || readFileSync(ziel, 'utf8') !== neu) writeFileSync(ziel, neu);
console.log(`${namen.length} Rust-Pakete, ${texte.size} Lizenztexte, ${nichtDabei.length} nicht enthalten, ${Math.round(neu.length / 1024)} KB`);
