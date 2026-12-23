// How the finders read what is typed: the same in every language of the site, letters with and without their accents alike.
import { lang } from '../i18n/t';

export const letter = /[\p{L}\p{N}]/u;
/** Text as it is compared. It keeps its length, so that a place in it is a place in the text on the page. */
export const fold = (s: string) => s.toLowerCase().replace(/[’‘`]/g, "'").replace(/[“”]/g, '"').replace(/\u00a0/g, ' ').replace(/[\u00c0-\u024f]/g, (c) => c.normalize('NFD')[0]).replace(/ё/g, 'е');
/** The words of a question. Chinese writes them without spaces between. */
export function split(q: string, by = /\s+/): string[] {
  const words = fold(q).split(by).filter(Boolean);
  if (lang !== 'zh' || typeof Intl.Segmenter !== 'function') return words;
  const cut = new Intl.Segmenter('zh', { granularity: 'word' });
  return words.flatMap((w) => (/\p{Script=Han}/u.test(w) ? [...cut.segment(w)].filter((s) => s.isWordLike).map((s) => s.segment) : [w]));
}
/** Whether a word can begin here. In Chinese it can begin anywhere. */
export const begins = (text: string, i: number) => lang === 'zh' || !i || !letter.test(text[i - 1]);
/** Whether a word of the text begins like this */
export const opens = (text: string, x: string) => { for (let i = text.indexOf(x); i >= 0; i = text.indexOf(x, i + 1)) if (begins(text, i)) return true; return false; };
/** The word as it is found. Russian, Portuguese and Hungarian words change their ends, so there one that is found nowhere is tried without its last letters, four of them at least. */
export const known = (w: string, found: (w: string, cut: boolean) => boolean) => (/^(ru|pt|hu)$/.test(lang) ? [w, w.slice(0, -1), w.slice(0, -2)] : [w]).find((x) => (x === w || x.length > 3) && found(x, x !== w)) ?? w;
