// Gemeinsamer Code der Overlays: Jeder Ordner soll auch allein funktionieren, darum steht er in jedem
// noch einmal. Geändert wird er nur in vorlagen/, dieses Skript überträgt ihn dann in alle Dateien,
// zwischen die Zeilen „>>> vorlage <datei>“ und „<<< vorlage <datei>“. Ein Test achtet darauf, dass
// alles auf demselben Stand ist.
// Aufruf: node scripts/vorlagen.mjs
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = join(dirname(fileURLToPath(import.meta.url)), '../..');
const lies = pfad => readFileSync(pfad, 'utf8');
const dateien = readdirSync(repo).filter(n => n.endsWith('-overlay'))
  .flatMap(o => readdirSync(join(repo, o)).filter(n => /\.(html|js)$/.test(n)).map(n => join(repo, o, n)));
dateien.push(join(repo, 'streambot-server/crates/sb-api/src/multistream-dock.html'));

for (const pfad of dateien) {
  const alt = lies(pfad);
  const neu = alt.replace(/^( *)(.*>>> vorlage ([\w.-]+):.*\n)[\s\S]*?^( *\S+ <<< vorlage \3\b)/gm, (_, rand, anfang, name, ende) =>
    rand + anfang + lies(join(repo, 'vorlagen', name)).replace(/^(?=.)/gm, rand) + ende);
  if (neu !== alt) {
    writeFileSync(pfad, neu);
    console.log('geändert:', pfad.slice(repo.length + 1));
  }
}
