// Words that a script writes. The key is the English text itself; the page carries the translations its scripts need in #page-words
// (words.ts puts them there), and a page in English carries none.
//   t('Copied')    t('{n} mark | {n} marks', { n })    t('It was {time}.', { time })
// With " | " the text has one form for each kind of number, chosen by n: two in English and Portuguese, three in Russian (1, 2, 5), one in
// Chinese and Hungarian. On the server t() answers in English, because page.ts translates the finished page.
import { base } from './base';
import { inLang, isLang, langs, type Lang } from './langs';

const here = typeof document === 'undefined' ? null : document;
const own = here?.documentElement.lang.split('-')[0];
export const lang: Lang = isLang(own) ? own : 'en';
const words: Record<string, string> = JSON.parse(here?.getElementById('page-words')?.textContent || '{}');

const tag = lang === 'en' ? 'en-US' : langs[lang].tag, plural = new Intl.PluralRules(tag);
const FORM: Partial<Record<Intl.LDMLPluralRule, number>> = lang === 'ru' ? { one: 0, few: 1, many: 2, other: 1 } : { one: 0 };
/** A number as people write it here: 1,234.5 or 1 234,5. `digits` after the point are always shown. */
export const num = (n: number, digits?: number) => n.toLocaleString(tag, digits === undefined ? {} : { minimumFractionDigits: digits, maximumFractionDigits: digits });

export function t(key: string, values?: Record<string, string | number>): string {
  let s = words[key] ?? key;
  if (!values) return s;
  if (s.includes(' | ')) { const forms = s.split(' | '); s = forms[Math.min(FORM[plural.select(Number(values.n))] ?? 1, forms.length - 1)]; }
  return s.replace(/\{(\w+)\}/g, (all, k) => { const v = values[k]; return v === undefined ? all : typeof v === 'number' ? num(v) : v; });
}
/** The words of the finder are a file of their own, fetched when it is first opened. */
export async function more() { if (lang !== 'en') try { Object.assign(words, await (await fetch(`${base}/words/${lang}.json`)).json()); } catch { /* it stays in English */ } }
/** Closes a sentence that ends with a value or with words from the page. */
export const dot = (s = '') => s + (lang === 'zh' ? '。' : '.');
/** Puts sentences one after the other; an empty one is left out. */
export const join = (...sentences: (string | false | 0 | undefined)[]) => sentences.filter(Boolean).join(lang === 'zh' ? '' : ' ');
const SMALL = ['no', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine'];
/** A small number as English writes it, in words. The other languages get digits, because there a word would need a gender or a case. */
export const count = (n: number) => (lang === 'en' ? SMALL[n] : undefined) ?? num(n);
export const capital = (s: string) => s[0].toUpperCase() + s.slice(1);
/** A text of a list that t() is given later, so that `npm run words` finds it. */
export const w = <T extends string>(text: T) => text;
/** The address of a page of this site in the language of the reader */
export const to = (path: string) => base + inLang(path, lang);
/** "a, b and c" */
export const list = (items: string[]) => new Intl.ListFormat(tag === 'en-US' ? 'en-GB' : tag, { type: 'conjunction' }).format(items);
