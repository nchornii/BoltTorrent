// The program's own icons ("with icons", MIT) as one file of symbols: #i-pause is the line, #f-pause the solid one.
// Only those whose names stand in quotes somewhere under src/app are put in.
import type { APIRoute } from 'astro';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';

const icons = path.resolve('../crates/bolttorrent_desktop/assets/icons'), app = path.resolve('src/app');
const files = (dir: string): string[] => readdirSync(dir).flatMap((n) => { const f = path.join(dir, n); return statSync(f).isDirectory() ? files(f) : /\.(ts|astro)$/.test(n) ? [f] : []; });

export const GET: APIRoute = () => {
  const named = new Set(files(app).flatMap((f) => [...readFileSync(f, 'utf8').matchAll(/['"]([a-z][a-z0-9-]*)['"]/g)].map((m) => m[1])));
  const all = readdirSync(icons).filter((n) => n.endsWith('.svg')).map((n) => n.slice(0, -4)).filter((n) => named.has(n));
  const inner = (f: string) => readFileSync(f, 'utf8').replace(/^[\s\S]*?<svg[^>]*>|<\/svg>\s*$/g, '');
  const symbols = all.flatMap((n) => [`<symbol id="i-${n}" viewBox="0 0 24 24">${inner(path.join(icons, `${n}.svg`))}</symbol>`, `<symbol id="f-${n}" viewBox="0 0 24 24">${inner(path.join(icons, 'fill', `${n}.svg`))}</symbol>`]);
  return new Response(`<svg xmlns="http://www.w3.org/2000/svg"><!-- "with icons", MIT licence, github.com/withevergrow/withicons, as changed for BoltTorrent -->${symbols.join('')}</svg>`, { headers: { 'Content-Type': 'image/svg+xml' } });
};
