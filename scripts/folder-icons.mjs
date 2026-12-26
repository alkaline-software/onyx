// The icons a folder may be given (`folder_look.rs`): Kubai's whole set in line,
// in the hand of the window's own (crates/icons), as one file the app carries.
//   npm pack kubai-icons@0.31.1 kubai-icons-static@0.31.1, each unpacked outside the
//   repository, then
//   node scripts/folder-icons.mjs <kubai-icons> <kubai-icons-static>
//
// writes crates/onyx-app/assets/folder-icons/kubai.tsv, a line an icon: its name,
// its category and tags for the search, and its drawing, tab between.
//
// tabler.tsv beside it is what the sheet offered until v1.2.0 (Tabler's outline
// set, 3.31.0, MIT), less every icon Kubai has under the same name or one of
// `SAME` in folder_look.rs. It is read only for a folder that was given one then,
// and is not made again: a run here takes out of it what Kubai has come to have.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { STROKE, taken } from '../crates/icons/draw/own.mjs';

const [lines, still] = process.argv.slice(2, 4).map((p) => resolve(p));
const out = join(dirname(fileURLToPath(import.meta.url)), '../crates/onyx-app/assets/folder-icons');
const { lineStill } = await import(pathToFileURL(`${lines}/dist/line.js`));
const rows = [];
const about = new Map(JSON.parse(readFileSync(`${still}/icons.json`, 'utf8')).map((icon) => [icon.name, icon]));
for (const file of readdirSync(`${lines}/dist/line/icons`).filter((f) => f.endsWith('.js')).sort()) {
  const name = file.slice(0, -3);
  const { category = '', tags = [] } = about.get(name) ?? {};
  const icon = (await import(pathToFileURL(`${lines}/dist/line/icons/${name}.js`))).default;
  const svg = lineStill(taken(icon.line), { s: STROKE, variant: 'outline', id: name });
  rows.push([name, [category, ...tags].join(' ').toLowerCase(), svg.replace(/^<svg[^>]*>|<\/svg>\s*$/g, '')].join('\t'));
}
mkdirSync(out, { recursive: true });
writeFileSync(join(out, 'kubai.tsv'), rows.join('\n') + '\n');
const before = join(out, 'tabler.tsv');
if (existsSync(before)) {
  const have = new Set(rows.map((r) => r.split('\t')[0]));
  const same = [...readFileSync(join(out, '../../src/folder_look.rs'), 'utf8').matchAll(/\("([a-z0-9-]+)", "([a-z0-9-]+)"\), \/\/ same/g)].map((m) => m[1]);
  const kept = readFileSync(before, 'utf8').trim().split('\n').filter((l) => !have.has(l.split('\t')[0]) && !same.includes(l.split('\t')[0]));
  writeFileSync(before, kept.join('\n') + '\n');
  console.log(`${rows.length} icons from Kubai, ${kept.length} from before`);
}
