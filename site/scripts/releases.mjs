// Reads what the repository says about its versions and writes what the sheet /releases/ shows: node scripts/releases.mjs
// Sources: ../CHANGELOG.md, the stories ../docs/releases/*.md and their pictures ../docs/media/releases/<version>/.
// Results: src/data/releases.json and public/releases/<version>/*.webp. A film keeps its frames and gets a still of its first one.
import { mkdir, readFile, readdir, rm, stat, writeFile, copyFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { posix } from 'node:path';
import sharp from 'sharp';

const REPO = 'https://github.com/Piwqust/BoltTorrent';
const DOCS = '../docs', OUT = 'public/releases';
/** Pictures that are not copied. The awards of 2.4 stand on the page as the site's own trophies, so no picture of a cabinet is needed. */
const SKIP = new Set(['2.4.0/awards']);
/** What must never be published: somebody's folder, and two words known here by their SHA-256 only. Nothing is written if one is met. */
const PATHS = /[A-Z]:\\Users\\|\/Users\/\w/i, WORDS = new Set(['00ec54498252c2fd', '0cac8fb539cceb4c']);
const secret = (text) => text.match(PATHS)?.[0] ?? (text.toLowerCase().match(/[a-z]+/g) ?? []).find((w) => WORDS.has(createHash('sha256').update(w).digest('hex').slice(0, 16)));

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
/** Straight quotes and apostrophes become printed ones, a dash between words becomes a colon. */
const print = (s) => s
  .replace(/(^|[\s([{/])"/g, '$1“').replace(/"/g, '”').replace(/(^|[\s([{])'/g, '$1‘').replace(/'/g, '’')
  .replace(/\s+[—–]\s+/g, ': ').replace(/(\d)–(\d)/g, '$1 to $2');
/** The Markdown the two sources use inside a line: bold, code, links; in the cells of a story's table the same as HTML. `at`: the folder its links start from. */
function inline(md, at = '') {
  const kept = [], keep = (html) => `\u0001${kept.push(html) - 1}\u0002`;
  let s = md.replace(/\s+/g, ' ').replace(/<\/?b>/g, '**').replace(/<code>(.*?)<\/code>/g, '`$1`').replace(/<a href="([^"]+)">(.*?)<\/a>/g, '[$2]($1)').trim()
    .replace(/`([^`]+)`/g, (_, c) => keep(`<code>${esc(c)}</code>`))
    .replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, t, u) => keep(`<a href="${/^https?:/.test(u) ? u : `${REPO}/blob/main/${posix.join(at, u)}`}">${esc(print(t))}</a>`));
  s = esc(print(s)).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>')
    .replace(/(^|[\s(])#(\d+)\b/g, `$1<a href="${REPO}/issues/$2">#$2</a>`);
  return s.replace(/\u0001(\d+)\u0002/g, (_, i) => kept[i]);
}

/* ---- the changelog: a version, its date, the words before its list, and its changes under their headings ---- */
function changelog(text) {
  const out = [];
  for (const part of text.split(/^## /m).slice(1)) {
    const head = part.match(/^(\d+\.\d+\.\d+) — (\d{4}-\d{2}-\d{2})/);
    if (!head) continue; // "Next"
    const v = { v: head[1], date: head[2], intro: [], groups: [] };
    let item = null, para = null;
    const group = (t) => { v.groups.push({ t, items: [] }); return v.groups.at(-1); };
    for (const line of part.split('\n').slice(1)) {
      if (/^### /.test(line)) { group(line.slice(4).trim()); item = para = null; }
      else if (/^- /.test(line)) { item = [line.slice(2)]; (v.groups.at(-1) ?? group('')).items.push(item); para = null; }
      else if (item && /^ {2,}\S/.test(line)) item.push(line.trim());
      else if (!line.trim()) { item = para = null; }
      else if (!/^!\[|^\*\*.*\]\(docs\/releases/.test(line)) { if (!para) v.intro.push((para = [])); para.push(line); }
    }
    v.intro = v.intro.map((p) => inline(p.join(' ')));
    v.groups = v.groups.map((g) => ({ t: print(g.t), items: g.items.map((i) => inline(i.join(' '))) }));
    v.changes = v.groups.reduce((n, g) => n + g.items.length, 0);
    v.fixed = v.groups.filter((g) => g.t === 'Fixed').reduce((n, g) => n + g.items.length, 0);
    out.push(v);
  }
  return out.reverse(); // the oldest first, as on the strip
}

/* ---- a story: its title, its first words, the features with their pictures, "Also" and the people it thanks ---- */
function story(text) {
  const words = (md) => inline(md, 'docs/releases');
  const body = text.replace(/<!-- only here -->[\s\S]*?<!-- \/only here -->/g, '');
  const title = body.match(/^# BoltTorrent [\d.]+: (.+)$/m)[1];
  const cover = body.match(/^!\[([^\]]*)\]\(([^)]+)\)/m);
  const lead = body.slice(body.indexOf(cover[0]) + cover[0].length, body.indexOf('<table>')).trim();
  const features = [...body.matchAll(/<td[^>]*><img src="([^"]+)"[^>]*alt="([^"]*)"><br><b>([\s\S]*?)<\/b>([\s\S]*?)<\/td>/g)].map((m) => ({ pic: m[1].match(/([^/]+)\.\w+$/)[1], file: m[1].match(/[^/]+$/)[0].replace(/\.svg$/, '.webp'), alt: print(m[2]), t: words(m[3]).replace(/[.,]$/, ''), d: words(m[4].trim().replace(/^[a-z]/, (c) => c.toUpperCase())) }));
  const rest = body.slice(body.lastIndexOf('</table>') + 8).trim().split(/\n\s*\n/);
  const also = rest.find((p) => p.startsWith('**Also:**'));
  const people = [...new Set(rest.filter((p) => p !== also).join(' ').match(/@[\w-]+/g) ?? [])].map((p) => p.slice(1));
  const alt = print(cover[1]).replace(/^.*?\. /, '');
  return { title: title[0].toUpperCase() + title.slice(1), lead: words(lead), coverAlt: alt, features, also: also ? words(also.replace('**Also:**', '')) : '', people };
}

/* ---- the pictures ---- */
async function pictures(v, s) {
  const from = `${DOCS}/media/releases/${v}`, to = `${OUT}/${v}`;
  await rm(to, { recursive: true, force: true }); await mkdir(to, { recursive: true });
  const still = (name, img) => img.webp({ quality: 88, effort: 6, smartSubsample: true }).toFile(`${to}/${name}.webp`);
  const cover = await still('cover', sharp(`${from}/cover.png`));
  s.cover = { src: `/releases/${v}/cover.webp`, w: cover.width, h: cover.height, alt: s.coverAlt }; delete s.coverAlt;
  for (const f of s.features) {
    const { file, pic } = f; delete f.file; delete f.pic;
    if (SKIP.has(`${v}/${pic}`)) { f.own = pic; delete f.alt; continue; }
    const m = await sharp(`${from}/${file}`, { animated: true }).metadata(), film = (m.pages ?? 1) > 1;
    f.src = `/releases/${v}/${pic}.webp`; f.w = m.width; f.h = m.pageHeight ?? m.height;
    await still(pic, sharp(`${from}/${file}`, { page: 0 }));
    if (film) { f.film = `/releases/${v}/${pic}-film.webp`; f.ms = m.delay.reduce((a, b) => a + b, 0); await copyFile(`${from}/${file}`, `public${f.film}`); }
  }
}

const versions = changelog(await readFile('../CHANGELOG.md', 'utf8'));
for (const v of versions) {
  const file = `${DOCS}/releases/${v.v}.md`;
  if (existsSync(file)) { v.story = story(await readFile(file, 'utf8')); await pictures(v.v, v.story); }
}
const json = JSON.stringify({ changes: versions.reduce((n, v) => n + v.changes, 0), versions }, null, 1) + '\n';
const bad = secret(json);
if (bad) { console.error('Not written: the texts hold something that must stay private', bad); process.exit(1); }
await writeFile('src/data/releases.json', json);

let bytes = 0;
for (const f of await readdir(OUT, { recursive: true })) { const i = await stat(`${OUT}/${f}`); if (i.isFile()) bytes += i.size; }
for (const v of versions) console.log(v.v, v.date, `${v.changes} changes, ${v.fixed} of them under Fixed`, v.story ? `${v.story.features.length} features, ${v.story.features.filter((f) => f.film).length} films` : 'no story');
console.log((bytes / 1e6).toFixed(1), 'MB of pictures');
