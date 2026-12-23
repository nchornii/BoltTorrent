// Translates a finished page. The pages are written in English; the middleware sends each one through here for the other languages.
//
// A text is cut out of the page by its element: the smallest one that has words of its own. What stands inside it (a link, a <b>, a key) becomes
// a numbered tag, so that the key of `Press <kbd>Esc</kbd> to go <a href="/">home</a>.` is "Press <1>Esc</1> to go <2>home</2>." and the
// translation may put 2 before 1. What is not text (a <br>, a picture, a field) is <3/>. The keys and their translations are in ru.json and the
// others; "@/help/ Open" is the key of a text that means something else on that page. `npm run words` lists what has no translation yet.
import { ELEMENT_NODE, TEXT_NODE, parse, renderSync } from 'ultrahtml';
import { inLang, langs, type Lang } from './langs.ts';
import { auto } from './auto.ts';

type Node = { type: number; name: string; value: string; attributes: Record<string, string>; children: Node[]; parent?: Node };
export type Book = Record<string, string>;
/** The parser ends a tag at the first ">", also inside quotes, and the name of a window's part (app/part.ts) may have one */
const read = (html: string) => parse(html.replace(/ data-part="[^"]*"/g, (a) => a.replaceAll('>', '&gt;'))) as Node;
export type Text = { key: string; at: string; tags: string };

const INLINE = new Set('a abbr b button code del em i ins kbd label mark s small span strong sub sup time tspan u'.split(' '));
const SKIP = new Set(['script', 'style', 'template']);
export const ATTRIBUTES = ['aria-label', 'aria-valuetext', 'title', 'alt', 'placeholder', 'data-t', 'data-more', 'data-kind'];
const letters = /\p{L}|\d,\d{3}/u;
const isApp = (n: Node) => /(^|\s)app(\s|$)/.test(n.attributes.class ?? '');
const quiet = (n: Node) => SKIP.has(n.name) || n.attributes.translate === 'no';

const plain = (s: string) => s.replace(/&#0*39;|&#x27;|&apos;/gi, "'").replace(/&quot;|&#0*34;/g, '"').replace(/&nbsp;|&#160;/g, '\u00a0').replace(/&#38;|&amp;/g, '&');
const html = (s: string) => s.replace(/&(?!(?:lt|gt|#\d+|\w+);)/g, '&amp;');
const attr = (s: string) => html(s).replace(/"/g, '&quot;');
const squeeze = (s: string) => s.replace(/[ \t\r\n]+/g, ' ');

/** The children of an element as one key, and the elements behind its numbers. */
function keyOf(el: Node) {
  const tags: Node[] = []; let key = '';
  const go = (n: Node) => {
    for (const c of n.children) {
      if (c.type === TEXT_NODE) key += squeeze(plain(c.value));
      else if (c.type === ELEMENT_NODE) { const i = tags.push(c); if (INLINE.has(c.name) && !quiet(c)) { key += `<${i}>`; go(c); key += `</${i}>`; } else key += `<${i}/>`; }
    }
  };
  go(el);
  return { key: key.trim(), tags };
}
const text = (value: string): Node => ({ type: TEXT_NODE, value, name: '', attributes: {}, children: [] });
/** Puts a translation in the place of an element's children. */
function put(el: Node, words: string, tags: Node[]) {
  const top: Node[] = []; const stack: { into: Node[]; n: number }[] = [{ into: top, n: 0 }];
  for (const part of words.split(/(<\/?\d+\/?>)/)) {
    const m = /^<(\/?)(\d+)(\/?)>$/.exec(part), last = stack[stack.length - 1];
    if (!m) { if (part) last.into.push(text(html(part))); }
    else if (m[1]) stack.pop();
    else { const e = tags[+m[2] - 1]; last.into.push(e); if (!m[3]) { e.children = []; stack.push({ into: e.children, n: +m[2] }); } }
  }
  const [lead] = /^\s*/.exec(el.children[0]?.type === TEXT_NODE ? el.children[0].value : '')!, end = el.children[el.children.length - 1], [trail] = /\s*$/.exec(end?.type === TEXT_NODE ? end.value : '')!;
  el.children = [...(lead ? [text(lead)] : []), ...top, ...(trail ? [text(trail)] : [])];
}

/** Walks the page and gives each text to `see`; what it answers takes the place of the text. */
function walk(root: Node, see: (key: string, el: Node, tags: Node[], attribute?: string) => string | undefined, app?: (el: Node) => void) {
  const attributes = (n: Node) => {
    for (const a of ATTRIBUTES) if (n.attributes[a] && letters.test(n.attributes[a])) { const s = see(squeeze(plain(n.attributes[a])).trim(), n, [], a); if (s !== undefined) n.attributes[a] = attr(s); }
    if (n.name === 'meta' && /^(description|og:title|og:description|og:image:alt)$/.test(n.attributes.name ?? n.attributes.property ?? '')) { const s = see(plain(n.attributes.content), n, [], 'content'); if (s !== undefined) n.attributes.content = attr(s); }
  };
  const go = (n: Node, inside = false) => {
    if (n.type === ELEMENT_NODE) {
      if (quiet(n) || n.name === 'pre' || n.name === 'code') return;
      if (isApp(n)) return app?.(n);
      attributes(n);
    }
    if (!inside && n.type === ELEMENT_NODE && n.children.some((c) => c.type === TEXT_NODE && letters.test(plain(c.value).replace(/&\w+;/g, '')))) {
      const { key, tags } = keyOf(n), s = see(key, n, tags);
      // what is no part of the text has texts of its own
      for (const t of tags) if (INLINE.has(t.name)) attributes(t); else go(t);
      if (s !== undefined) put(n, s, tags);
      return;
    }
    for (const c of [...(n.children ?? [])]) if (c.type === ELEMENT_NODE) go(c);
  };
  go(root);
}

/** Every text of a page, in its order. */
export function texts(source: string): Text[] {
  const out: Text[] = [];
  walk(read(source), (key, el, tags, attribute) => {
    const short = (n: Node) => n.name + (n.attributes.class ? `.${n.attributes.class.split(' ')[0]}` : '');
    out.push({ key, at: attribute ? `${el.name} ${attribute}` : short(el), tags: tags.map((x, i) => `${i + 1}=${short(x)}`).join(' ') }); return undefined;
  });
  return out;
}

export const find = (book: Book, key: string, lang: Lang, path = ''): string | undefined => {
  const hit = book[`@${path} ${key}`] ?? book[key] ?? auto(key, lang); if (hit !== undefined) return hit;
  const title = / \| BoltTorrent$/.test(key) ? find(book, key.slice(0, -14), lang, path) : undefined;
  return title && `${title} | BoltTorrent`;
};

/** The page in another language. `missing` is told each text that has no translation and stays English; `app` turns the words of the drawn windows. */
export function translate(source: string, lang: Lang, path: string, book: Book, pages: Set<string>, missing: (key: string) => void, app?: { say: (text: string) => string | undefined; own: (classes: string) => Record<string, string> | undefined }) {
  const root = read(source);
  walk(root, (key, _el, tags) => {
    const s = find(book, key, lang, path);
    if (s === undefined) missing(key); else if ((s.match(/<\d+/g) ?? []).length !== tags.length) { missing(`(its tags differ) ${key}`); return undefined; }
    return s;
  }, app && ((el) => {
    const go = (n: Node, here: Record<string, string>) => {
      if (n.type === TEXT_NODE) { const t = plain(n.value), turned = here[t.trim()] ?? app.say(squeeze(t)); if (turned !== undefined) n.value = html(turned); return; }
      for (const a of ['title', 'aria-label', 'placeholder']) if (n.attributes?.[a]) { const turned = app.say(plain(n.attributes[a])); if (turned !== undefined) n.attributes[a] = attr(turned); }
      const more = n.attributes?.class ? app.own(n.attributes.class) : undefined; n.children?.forEach((c) => go(c, more ? { ...here, ...more } : here));
    };
    go(el, {});
  }));
  const links = (n: Node) => {
    if (n.name === 'a' && n.attributes.href?.startsWith('/')) { const [, to, hash] = /^([^#]*)(.*)$/.exec(n.attributes.href)!; if (pages.has(to) && n.attributes.hreflang === undefined) n.attributes.href = inLang(to, lang) + hash; }
    n.children?.forEach(links);
  };
  links(root);
  return renderSync(root as never);
}
/** A text that a script holds as an element with children. Half a tag, such as '</g>', is no text. */
const piece = (source: string): Node | undefined => {
  let children: Node[];
  if (!source.includes('<')) children = [text(source)]; else try { children = (parse(source) as Node).children; } catch { return undefined; }
  return { type: ELEMENT_NODE, name: 'p', attributes: {}, children, value: '' };
};
/** The key of a text that a script holds */
export const pieceKey = (source: string) => { const root = piece(source); if (!root) return undefined; const { key, tags } = keyOf(root); return { key, tags: tags.map((x, i) => `${i + 1}=${x.name}`).join(' ') }; };
/** Its translation, with the spaces and the tags it has: undefined when there is none */
export function translatePiece(source: string, lang: Lang, book: Book, path = ''): string | undefined {
  const root = piece(source); if (!root) return undefined;
  const { key, tags } = keyOf(root), s = find(book, key, lang, path); if (s === undefined) return undefined;
  if (tags.length) { if ((s.match(/<\d+/g) ?? []).length !== tags.length) return undefined; put(root, s, tags); return renderSync({ type: 0, children: root.children } as never); }
  return /^\s*/.exec(source)![0] + s + /\s*$/.exec(source)![0];
}
