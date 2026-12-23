// The languages. Astro builds /ru/help/ and the others out of the English page (i18n.fallback in astro.config.mjs), and this turns its words.
// Astro comes through here twice for such a page: on the outside with the address /ru/help/, and inside with /help/ and the finished HTML.
import { defineMiddleware } from 'astro:middleware';
import path from 'node:path';
import { own, say } from './app/russian';
import { sheets } from './data/site';
import { books } from './i18n/books';
import { isLang } from './i18n/langs';
import { translate } from './i18n/page';
import { wordsFor } from './i18n/words';

const pages = new Set(sheets.map((s) => s.href)), src = path.resolve('src');
const told = new Set<string>();

export const onRequest = defineMiddleware(async (context, next) => {
  const page = await next(), lang = context.currentLocale;
  if (!isLang(lang) || lang === 'en' || !page.headers.get('content-type')?.startsWith('text/html')) return page;
  const at = context.url.pathname, name = at.replace(/^\/|\/$/g, '') || 'index', book = books[lang];
  const missing = (key: string) => { if (!told.has(lang + key)) { told.add(lang + key); console.warn(`[${lang}] ${at} has no translation of: ${key.slice(0, 160)}`); } };
  let html = translate(await page.text(), lang, at, book, pages, missing, lang === 'ru' ? { own, say } : undefined);
  if (!name.startsWith('window/')) {
    const words = wordsFor([path.join(src, 'pages', `${name}.astro`)], lang, book, missing);
    if (Object.keys(words).length) html = html.replace('</body>', () => `<script type="application/json" id="page-words">${JSON.stringify(words).replace(/</g, '\\u003c')}</script></body>`);
  }
  return new Response(html, { status: page.status, headers: page.headers });
});
