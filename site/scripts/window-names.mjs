// A drawn window stands in a page that has styles of its own. This tells which class names of the window a sheet's css also speaks of:
//   node scripts/window-names.mjs      (nothing printed = no clash)
import { readdir, readFile } from 'node:fs/promises';
import path from 'node:path';
const files = async (dir, ext) => (await readdir(dir, { recursive: true })).filter((f) => f.endsWith(ext)).map((f) => path.join(dir, f));
const selectors = async (f) => [...(await readFile(f, 'utf8')).replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{/g)].flatMap((m) => m[1].split(','));
// a rule of a sheet reaches the window when its last part is a class alone and what stands before it can stand around the window
const site = new Map(), used = new Map();
for (const f of await files('src/styles', '.css')) for (const one of await selectors(f)) {
  const own = one.trim().split(/[\s>+~]+/).filter(Boolean); if (own.length > 1 && !/^(\[data-theme|\.js|html)/.test(own[0])) continue;
  for (const c of (own.at(-1) ?? '').matchAll(/^\.([a-z][\w-]*)(?=:|$)/gi)) if (!site.has(c[1])) site.set(c[1], `${path.basename(f)}: ${one.trim().slice(0, 60)}`);
}
for (const f of await files('src/app', '.css')) for (const one of await selectors(f)) for (const c of one.matchAll(/\.([a-z][\w-]*)/gi)) used.set(c[1], path.basename(f));
for (const f of await files('src/app', '.ts')) for (const m of (await readFile(f, 'utf8')).matchAll(/class="([^"$]*)/g)) for (const c of m[1].split(/\s+/)) if (/^[a-z][\w-]*$/i.test(c)) used.set(c, path.basename(f));
let n = 0;
for (const [c, f] of [...used].sort()) if (site.has(c) && c !== 'win' && c !== 'app') { console.log(`.${c}  (${f})  is also in ${site.get(c)}`); n++; }
process.exitCode = n ? 1 : 0;
