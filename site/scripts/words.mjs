// The words of the site in other languages (src/i18n/ru.json and the others; how a key is made is told in src/i18n/page.ts).
//   npm run build && npm run words                what has no translation yet, and what is translated and no longer on the site
//   npm run words -- todo ru work/ru              writes those texts, numbered, into a file for each page
//   npm run words -- take ru work/ru              takes "12| words" lines from work/ru/*.done.txt into ru.json
//   npm run words -- numbers                      texts that differ from a translated one only by numbers take its translation: after a release
//   npm run words -- tidy                         throws away what is no longer on the site
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { auto } from '../src/i18n/auto.ts';
import { find, pieceKey, texts } from '../src/i18n/page.ts';
import { strings } from '../src/i18n/words.ts';

const root = path.resolve(import.meta.dirname, '..'), dist = path.join(root, 'dist'), langs = ['ru', 'pt', 'zh', 'hu'];
const pages = ['', 'features', 'how-it-works', 'vpn', 'from-qbittorrent', 'keyboard', 'awards', 'releases', 'help', 'brand', 'download', '404'];
const book = (lang) => path.join(root, 'src/i18n', `${lang}.json`), load = (lang) => JSON.parse(readFileSync(book(lang), 'utf8'));

/** Every text of the site once, under the page that has it first */
function all() {
  const seen = new Map();
  const add = (page, t) => { if (!t.key || !/\p{L}/u.test(t.key)) return; const had = seen.get(t.key); if (had) had.on.add(page); else seen.set(t.key, { ...t, page, on: new Set([page]) }); };
  for (const p of pages) {
    const file = p === '404' ? '404.html' : path.join(p, 'index.html'), name = p || 'home';
    for (const t of texts(readFileSync(path.join(dist, file), 'utf8'))) add(name, t);
    for (const s of strings([path.join(root, 'src/pages', `${p || 'index'}.astro`)]).marked) { const k = pieceKey(s); if (k) add(name, { key: k.key, at: 'script', tags: k.tags }); }
  }
  for (const s of strings([path.join(root, 'src/data/find.ts')]).marked) { const k = pieceKey(s); if (k) add('finder', { key: k.key, at: 'script', tags: k.tags }); }
  return [...seen.values()];
}
const title = (k) => / \| BoltTorrent$/.test(k);
const [what = 'check', lang, dir] = process.argv.slice(2), list = all();

if (what === 'check') {
  for (const l of langs) {
    const b = load(l), left = list.filter((t) => find(b, t.key, l) === undefined), old = Object.keys(b).filter((k) => !list.some((t) => t.key === k.replace(/^@\S+ /, '')));
    console.log(`${l}: ${list.length - left.length} of ${list.length} texts, ${left.length} missing, ${old.length} no longer used`);
    for (const t of left.slice(0, 12)) console.log(`   ${t.page}: ${t.key.slice(0, 120)}`);
  }
} else if (what === 'todo') {
  const b = load(lang), out = path.resolve(dir); mkdirSync(out, { recursive: true });
  const left = list.filter((t) => find(b, t.key, lang) === undefined && !title(t.key)), index = {}; let n = 0;
  for (const p of new Set(left.map((t) => t.page))) {
    const lines = left.filter((t) => t.page === p).map((t) => { index[++n] = t.key; return `${n}| ${t.key}\n     (${t.at}${t.tags ? `; ${t.tags}` : ''})`; });
    writeFileSync(path.join(out, `${p}.todo.txt`), lines.join('\n') + '\n'); console.log(p.padEnd(18), lines.length);
  }
  writeFileSync(path.join(out, 'index.json'), JSON.stringify(index));
} else if (what === 'take') {
  const b = load(lang), index = JSON.parse(readFileSync(path.join(dir, 'index.json'), 'utf8')), tags = (s) => (s.match(/<\d+\/?>|<\/\d+>/g) ?? []).sort().join(), holes = (s) => [...new Set(s.match(/\{\w+\}/g) ?? [])].sort().join(); let n = 0, bad = 0;
  for (const f of readdirSync(dir).filter((f) => f.endsWith('.done.txt'))) for (const line of readFileSync(path.join(dir, f), 'utf8').split(/\r?\n/)) {
    const m = /^(\d+)\| ?(.*)$/.exec(line); if (!m) { if (line.trim()) { bad++; console.log(`${f}: not a line: ${line.slice(0, 100)}`); } continue; }
    const key = index[m[1]], s = m[2].trim();
    if (!key || !s) { bad++; console.log(`${f}: ${m[1]} is ${key ? 'empty' : 'unknown'}`); continue; }
    if (tags(key) !== tags(s) || holes(key) !== holes(s)) { bad++; console.log(`${f}: ${m[1]} has other tags or values\n   ${key}\n   ${s}`); continue; }
    b[key] = s; n++;
  }
  const order = new Map(list.map((t, i) => [t.key, i])), at = (k) => order.get(k.replace(/^@\S+ /, '')) ?? 1e9;
  writeFileSync(book(lang), JSON.stringify(Object.fromEntries(Object.entries(b).sort((x, y) => at(x[0]) - at(y[0]))), null, 1) + '\n');
  const done = new Set(Object.keys(b)), none = Object.values(index).filter((k) => !done.has(k));
  console.log(`${lang}: took ${n}, refused ${bad}, still missing ${none.length}`); for (const [i, k] of Object.entries(index)) if (!done.has(k)) console.log(`   ${i}| ${k.slice(0, 100)}`);
} else if (what === 'numbers') {
  // A text that is new only by its numbers (a version, a date, a size, a count) takes the translation of the old one with the new numbers. Read what it prints: a count may want another form
  const num = /\d+(?:[.,]\d+)*/g, mask = (s) => s.replace(num, '#');
  for (const l of langs) {
    const b = load(l), old = new Map(Object.keys(b).map((k) => [mask(k), k])); let n = 0;
    for (const { key } of list) {
      const was = find(b, key, l) === undefined && !title(key) && old.get(mask(key)); if (!was) continue;
      const from = was.match(num) ?? [], to = key.match(num) ?? [], turn = new Map(from.map((x, i) => [x, to[i]]));
      if (from.some((x, i) => turn.get(x) !== to[i])) { console.log(`${l}: by hand: ${key.slice(0, 120)}`); continue; }
      b[key] = b[was].replace(num, (x) => turn.get(x) ?? turn.get(x.replace(',', '.'))?.replace('.', ',') ?? x); n++; console.log(`${l}: ${b[key].slice(0, 160)}`);
    }
    writeFileSync(book(l), JSON.stringify(b, null, 1) + '\n'); console.log(`${l}: ${n} by their numbers`);
  }
} else if (what === 'tidy') {
  const keys = new Set(list.map((t) => t.key));
  for (const l of langs) { const b = load(l), kept = Object.fromEntries(Object.entries(b).filter(([k]) => keys.has(k.replace(/^@\S+ /, '')))); writeFileSync(book(l), JSON.stringify(kept, null, 1) + '\n'); console.log(l, Object.keys(b).length - Object.keys(kept).length, 'thrown away'); }
}
