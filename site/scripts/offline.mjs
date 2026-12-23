// Packs the built site into files that open from the disk with a double click: node scripts/offline.mjs
// Each page becomes one HTML file in offline/, the other languages in folders of their own (offline/ru/), with everything inside: styles, scripts, fonts, pictures, icons, the awards that move and the
// windows that are drawn late. A page from the disk may not fetch anything, so `fetch` and `img.src` look into the page first.
import { build } from 'esbuild';
import { existsSync } from 'node:fs';
import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { langs } from '../src/i18n/langs.ts';

const dist = path.resolve('dist'), out = path.resolve('offline');
if (!existsSync(path.join(dist, 'index.html'))) { console.error('No dist/ yet: npm run build first'); process.exit(1); }

const others = Object.keys(langs).filter((l) => l !== 'en');
const sheets = (await readdir(dist, { withFileTypes: true })).filter((d) => d.isDirectory() && !others.includes(d.name) && existsSync(path.join(dist, d.name, 'index.html'))).map((d) => d.name);
/** The address on the site → its file in offline/ */
const files = { '/': 'index.html', '/404.html': '404.html', ...Object.fromEntries(sheets.map((s) => [`/${s}/`, `${s}.html`])) };
for (const l of others) Object.assign(files, { [`/${l}/`]: `${l}/index.html`, [`/${l}/404/`]: `${l}/404.html`, ...Object.fromEntries(sheets.map((s) => [`/${l}/${s}/`, `${l}/${s}.html`])) });
/** The same, as a page in this folder writes it: the files beside it by name, the others over the folder above */
const from = (folder) => Object.fromEntries(Object.entries(files).map(([url, to]) => [url, path.posix.relative(folder, to)]));
const source = (url) => path.join(dist, url.endsWith('/') ? `${url}index.html` : url);

const types = { '.woff2': 'font/woff2', '.webp': 'image/webp', '.png': 'image/png', '.svg': 'image/svg+xml', '.ico': 'image/x-icon', '.tgs': 'application/gzip' };
const kept = new Map();
const data = async (url) => {
  if (!kept.has(url)) kept.set(url, `data:${types[path.extname(url)]};base64,${(await readFile(path.join(dist, url))).toString('base64')}`);
  return kept.get(url);
};
const replaceAll = async (text, re, fn) => {
  const parts = await Promise.all([...text.matchAll(re)].map((m) => fn(...m)));
  return text.replace(re, () => parts.shift());
};
const icons = (html) => html.replaceAll('/window/icons.svg#', '#');
/** The window of /window/<view>/ alone, without the head of its page. `root` is the language: '' or '/ru'. */
const view = async (root, name) => icons(await readFile(path.join(dist, root, 'window', name, 'index.html'), 'utf8')).replace(/^[\s\S]*?<body[^>]*>/, '').replace(/<script[\s\S]*?<\/script>|<\/body>[\s\S]*$/g, '');

/** The page's module scripts with everything they import, as one script without imports. The page still believes it stands at its address. */
const bundle = async (code, url, canonical) => {
  const { outputFiles } = await build({
    stdin: { contents: code, resolveDir: dist, loader: 'js' }, bundle: true, write: false, format: 'iife', minify: true, logLevel: 'error',
    define: { 'location.pathname': JSON.stringify(url), 'location.href': JSON.stringify(canonical) },
    plugins: [{
      name: 'dist', setup: (b) => {
        b.onResolve({ filter: /^\// }, (a) => (a.path.startsWith('/_astro/') ? { path: path.join(dist, a.path) } : undefined));
        // nothing to load ahead, and the icons are in the page already
        b.onLoad({ filter: /preload-helper\.[^/\\]*\.js$/ }, () => ({ contents: 'const t = (f) => f(); export { t };', loader: 'js' }));
        b.onLoad({ filter: /_astro[/\\].*\.js$/ }, async (a) => ({ contents: (await readFile(a.path, 'utf8')).replace(/at:[^,;]*?\/window\/icons\.svg[`'"]/, 'at:""'), loader: 'js' }));
      },
    }],
  });
  return outputFiles[0].text;
};
/** Runs in the page, before its own script. `files` holds what the site would fetch. */
const shim = (files, beside) => {
  const get = window.fetch, src = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src');
  window.fetch = (url, ...rest) => (url in files && !files[url].startsWith('data:') ? Promise.resolve(new Response(files[url])) : get(files[url] ?? url, ...rest));
  const packed = (url) => files[url] ?? (url.startsWith('/') ? document.querySelector(`img[data-was="${url}"]`)?.src : undefined) ?? url;
  Object.defineProperty(HTMLImageElement.prototype, 'src', { ...src, set(url) { src.set.call(this, packed(String(url))); } });
  // links that a script writes
  const link = (a) => { const [, to, hash] = /^([^#]*)(.*)$/.exec(a.getAttribute('href') ?? ''); if (to in beside) a.setAttribute('href', beside[to] + hash); };
  new MutationObserver((all) => { for (const m of all) for (const n of m.type === 'attributes' ? [m.target] : m.addedNodes) if (n instanceof Element) { if (n.matches('a[href^="/"]')) link(n); n.querySelectorAll('a[href^="/"]').forEach(link); } })
    .observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['href'] });
};
/** So that a script can stand inside the page */
const safe = (js) => js.replace(/<\/(script)/gi, '<\\/$1').replace(/<!--/g, '<\\!--');

await mkdir(out, { recursive: true });
let sum = 0;
for (const [url, to] of Object.entries(files)) {
  const folder = path.posix.dirname(to), lang = folder === '.' ? 'en' : folder, beside = from(folder);
  let html = await readFile(source(url), 'utf8');
  const canonical = /<link rel="canonical" href="([^"]+)"/.exec(html)?.[1] ?? 'https://bolttorrent.example/';

  html = await replaceAll(html, /<link rel="stylesheet" href="(\/[^"]+)"[^>]*>/g, async (_m, href) => `<style>${await readFile(path.join(dist, href), 'utf8')}</style>`);
  html = await replaceAll(html, /url\(["']?(\/[^"')]+)["']?\)/g, async (_m, file) => `url(${await data(file)})`);
  html = html.replace(/<link rel="(?:preload|modulepreload|sitemap|canonical|alternate)"[^>]*>/g, '');

  const modules = [], late = {};
  html = html.replace(/<script type="module"(?: src="([^"]+)")?[^>]*>([\s\S]*?)<\/script>/g, (_m, src, code) => { modules.push(src ? `import ${JSON.stringify(src)};` : code); return ''; });
  const js = await bundle([...new Set(modules)].join('\n'), url, canonical);

  // what comes later: windows, and the awards of a page that plays them
  const root = lang === 'ru' ? '/ru' : '';
  for (const [, name] of html.matchAll(/data-view="([^"]+)"/g)) late[`${root}/window/${name}/`] = await view(root, name);
  if (lang !== 'en') late[`/words/${lang}.json`] = await readFile(path.join(dist, 'words', `${lang}.json`), 'utf8');
  if (js.includes('.tgs')) for (const [, id] of html.matchAll(/\/trophies\/([a-z0-9_]+)\.webp/g)) if (existsSync(path.join(dist, 'trophies', `${id}.tgs`))) late[`/trophies/${id}.tgs`] = await data(`/trophies/${id}.tgs`);
  let sprite = '';
  if (html.includes('/window/icons.svg#') || Object.keys(late).some((f) => f.includes('/window/'))) {
    sprite = `<div hidden>${(await readFile(path.join(dist, 'window/icons.svg'), 'utf8')).replace(/^[\s\S]*?(?=<svg)/, '')}</div>`;
    late['/window/icons.svg'] = '<svg xmlns="http://www.w3.org/2000/svg"></svg>'; html = icons(html);
  }

  html = html.replace(/\ssrcset="[^"]*"/g, '');
  html = await replaceAll(html, /href="(\/[^"]+\.(?:webp|png|svg|ico))" download(?:="")?(?=[\s>])/g, async (_m, file) => `href="${await data(file)}" download="${path.basename(file)}"`);
  html = await replaceAll(html, /<img ([^>]*?)src="(\/[^"]+)"/g, async (_m, before, file) => `<img ${before}data-was="${file}" src="${await data(file)}"`);
  html = await replaceAll(html, /\s(href|poster|data-reel|data-svg)="(\/[^"]+\.(?:webp|png|svg|ico))"/g, async (_m, attr, file) => ` ${attr}="${await data(file)}"`);
  html = html.replace(/(<a\s[^>]*?href=")([^"#]*)(#[^"]*)?"/g, (m, a, href, hash = '') => (href in beside ? `${a}${beside[href]}${hash}"` : m));
  html = html.replace('</body>', () => `${sprite}<script>${safe(`(${shim})(${JSON.stringify(late)},${JSON.stringify(beside)});`)}</script><script>${safe(js)}</script></body>`);

  const left = [...html.replace(/<script[\s\S]*?<\/script>/g, '').matchAll(/\s(?:src|href|poster|data-reel|data-svg)="(\/[^"]*)"|url\((\/[^)]*)\)/g)].map((m) => m[1] ?? m[2]);
  if (left.length) console.warn(`${to}: still points at ${[...new Set(left)].join(', ')}`);
  await mkdir(path.join(out, folder), { recursive: true }); await writeFile(path.join(out, to), html);
  sum += Buffer.byteLength(html); console.log(to.padEnd(24), `${(Buffer.byteLength(html) / 1048576).toFixed(1)} MB`);
}
console.log('all'.padEnd(24), `${(sum / 1048576).toFixed(1)} MB in ${out}`);
