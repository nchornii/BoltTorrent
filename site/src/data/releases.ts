// What /releases/ knows, in the shape scripts/releases.mjs wrote it, and a few words made from it.
import data from './releases.json';

export type Feature = { t: string; d: string; alt?: string; own?: string; src?: string; w?: number; h?: number; film?: string; ms?: number };
export type Group = { t: string; items: string[] };
export type Story = { title: string; lead: string; also: string; people: string[]; features: Feature[]; cover: { src: string; w: number; h: number; alt: string } };
export type Version = { v: string; date: string; intro: string[]; groups: Group[]; changes: number; fixed: number; story?: Story };

/** The oldest first. */
export const versions = data.versions as unknown as Version[];
export const changes = data.changes;
export const short = (v: string) => v.replace(/\.0$/, '');

const small = ['no', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve'];
export const word = (n: number) => small[n] ?? String(n);
export const day = (date: string, year = true) => new Date(date + 'T00:00:00Z').toLocaleDateString('en-GB', { day: 'numeric', month: 'long', ...(year && { year: 'numeric' }), timeZone: 'UTC' });
/** How long after the version before it. */
export const after = (i: number) => {
  if (!i) return 'The first one';
  const d = Math.round((Date.parse(versions[i].date) - Date.parse(versions[i - 1].date)) / 864e5);
  return d === 0 ? 'The same day' : d === 1 ? 'A day later' : `${word(d)[0].toUpperCase() + word(d).slice(1)} days later`;
};
const pairs = [['(', ')'], ['“', '”'], ['<b>', '</b>'], ['<code>', '</code>']];
const whole = (t: string) => pairs.every(([x, y]) => t.split(x).length === t.split(y).length);
/** The first sentence of a change, and the rest of it. A full stop inside brackets, quotes or bold words ends nothing, and a very long sentence is cut at its colon. */
export const cut = (html: string): [string, string] => {
  const at = (r: RegExp, most: number) => { for (const m of html.matchAll(r)) { const end = m.index + m[0].length, a = html.slice(0, end).trimEnd(); if (a.length > most) break; if (whole(a)) return end; } return 0; };
  const stop = at(/[^\s.]{3}[.!?]\s+(?=[A-Z“<\d])/g, 1e4) || html.length, end = (stop > 190 && at(/[^\s:]{3}[:;]\s+/g, 170)) || stop;
  return [html.slice(0, end).trimEnd(), html.slice(end)];
};
export const plain = (html: string) => html.replace(/<[^>]+>/g, '');
/** How long the film of a feature runs. */
export const secs = (f: Feature) => `${Math.round((f.ms ?? 0) / 1000)} s`;
/** The ten open awards that came with 2.4.0. The site's own trophies stand for them. */
export const newAwards = ['ratio_50', 'ratio_100', 'copies_10000', 'up_100t', 'down_10t', 'downloads_1000', 'rescuer_10', 'veteran_2', 'veteran_3', 'night_100'];
