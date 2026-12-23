// The parts every drawn window is made of. They are functions that return markup, so that the page and the browser draw with the same ones.
// Sizes and colours are the program's own (crates/bolttorrent_desktop/src/theme.rs and views/), at its text size of 110 %.
import { base } from '../i18n/base';
import { wordmark } from '../data/letters';

/** Where the icons are: a file of their own, or this page itself once a live window has taken them in (then a redrawn icon does not blink) */
export const icons = { at: `${base}/window/icons.svg` };
/** An icon of the program's set by the name of its file: 12, 16, 20 or 24 px; `solid` is the one for what is on or at work. */
export const ic = (name: string, size = 16, solid = false) => `<svg class="i" width="${size}" height="${size}" aria-hidden="true"><use href="${icons.at}#${solid ? 'f-' : 'i-'}${name}"/></svg>`;
export const esc = (t: string) => t.replace(/&/g, '&amp;').replace(/</g, '&lt;');
export const when = (on: unknown, t: string) => (on ? t : '');
export const each = <T,>(list: readonly T[], f: (x: T, i: number) => string) => list.map(f).join('');
/** class="a b" out of what is true */
export const cx = (...c: (string | false | undefined | null)[]) => `class="${c.filter(Boolean).join(' ')}"`;

/** The name with its bolt in the colour of the accent */
export const name = () => `<svg class="a-name" viewBox="${wordmark.viewBox}" aria-hidden="true"><path d="${[...wordmark.left, ...wordmark.right].join('')}"/><path class="bolt" d="${wordmark.bolt}"/></svg>`;
export const tick = (on = true, mixed = false) => `<span ${cx('a-tick', (on || mixed) && 'on')}>${on ? ic('check', 12) : mixed ? ic('minus', 12) : ''}</span>`;
export const toggle = (on: boolean) => `<span ${cx('a-switch', on && 'on')}></span>`;
export const dot = (glow = true) => `<span ${cx('a-dot', glow && 'glow')}></span>`;
export const help = () => `<span class="a-help">${ic('circle-question-mark')}</span>`;
export const select = (label: string, width?: number) => `<span class="a-select"${width ? ` style="width:${width}px"` : ''}><span>${label}</span>${ic('chevron-down', 12)}</span>`;
export const tag = (t: string, quiet = false) => `<span ${cx('a-tag', quiet && 'quiet')}>${t}</span>`;
export const key = (t: string) => `<span class="a-key">${t}</span>`;
/** One track lit from the left, 0 to 1. `whole`: all of it is here, so its ground is a full bar itself, softer, and what is lit is what was given back */
export const meter = (part: number, h = 6, whole = false) => `<span ${cx('a-meter', whole && 'whole')} style="height:${h}px"><i style="width:${(part * 100).toFixed(2)}%"></i></span>`;

/** A repeatable stream of numbers from 0 to 1 for a name */
export const dice = (seed: string) => { let a = 2166136261; for (const c of seed) a = Math.imul(a ^ c.charCodeAt(0), 16777619); return () => { a = (a + 0x6d2b79f5) | 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; };
/** The pieces of a torrent that are here: `n` of them, `part` of all, more at the front, in runs as they come */
export const pieces = (seed: string, n: number, part: number) => {
  if (part <= 0) return Array<number>(n).fill(0); if (part >= 1) return Array<number>(n).fill(1);
  const r = dice(seed), have = Array<number>(n).fill(0); let left = Math.round(n * part);
  for (let guard = 0; left > 0 && guard < 9000; guard++) { const at = Math.floor(n * r() ** (1 + part)), run = 1 + Math.floor(r() * r() * n * .045); for (let k = at; k < Math.min(n, at + run) && left > 0; k++) if (!have[k]) { have[k] = 1; left--; } }
  return have;
};
/** Bars of pieces: the cells wrapped into `lines` lines, `h` high, `gap` apart, drawn `w` wide */
export const pieceMap = (cells: readonly number[], w: number, lines = 1, h = 8, gap = 5) => {
  const per = Math.ceil(cells.length / lines), r = Math.min(h / 2, 3);
  return `<span class="a-pieces" style="gap:${gap}px" aria-hidden="true">${Array.from({ length: lines }, (_, l) => {
    const row = cells.slice(l * per, (l + 1) * per); let on = '', half = '';
    for (let i = 0; i < row.length;) { let j = i; while (j < row.length && row[j] === row[i]) j++; if (row[i]) { const d = `M${(i * w / per).toFixed(2)} 0H${(j * w / per).toFixed(2)}V${h}H${(i * w / per).toFixed(2)}z`; if (row[i] < .5) half += d; else on += d; } i = j; }
    return `<svg viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" style="border-radius:${r}px">${half && `<path class="half" d="${half}"/>`}<path d="${on}"/></svg>`;
  }).join('')}</span>`;
};
/** Columns standing on the bottom, 0 to 1 each, with the ghost of their full height behind */
export const columns = (v: readonly number[], w: number, h: number, { gap = 1.6, last = true, r = 1.5 } = {}) => {
  const p = w / v.length, c = (x: number, t: number) => { const a = (x * p).toFixed(2), b = (p - gap).toFixed(2); return `<path d="M${a} ${h}v${(-t + r).toFixed(2)}q0 ${-r} ${r} ${-r}h${(+b - 2 * r).toFixed(2)}q${r} 0 ${r} ${r}v${(t - r).toFixed(2)}z"`; };
  return `<svg class="a-columns" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" aria-hidden="true"><g class="ghost">${v.map((_, i) => c(i, h) + '/>').join('')}</g>${v.map((x, i) => (x > 0 ? c(i, Math.max(2, x * h)) + (last && i === v.length - 1 ? ' class="now"/>' : '/>') : '')).join('')}</svg>`;
};

const caption = () => `<span class="a-caption"><i><svg viewBox="0 0 10 10"><path d="M0 5h10"/></svg></i><i><svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9" rx="1.2"/></svg></i><i><svg viewBox="0 0 10 10"><path d="M.3.3l9.4 9.4M9.7.3L.3 9.7"/></svg></i></span>`;
export { caption };

/** Tablo's title bar. `tab`: the open one; `gear`: Settings is open; `net`: what the network is called; `wrong`: how many things ask to be put right. */
export const titleBar = ({ tab = 'torrents', gear = false, count = 3, net = 'Connected', wrong = 0 }: { tab?: 'torrents' | 'stats' | ''; gear?: boolean; count?: number; net?: string; wrong?: number } = {}) => `<div class="a-title">${name()}
<span class="a-tabs"><span ${cx('a-tab', tab === 'torrents' && 'on')} data-tab="torrents">${ic('arrow-up-down', 16, tab === 'torrents')}Torrents <small data-sum="active">${count}</small></span><span ${cx('a-tab', tab === 'stats' && 'on')} data-tab="stats">${ic('chart-column', 16, tab === 'stats')}Stats</span></span>
<span class="a-commands">${ic('command')}Commands ${key('Ctrl+P')}</span><span class="a-space"></span>
${when(wrong, `<span class="a-wrong">${ic('triangle-alert', 12, true)}${wrong}</span>`)}<span class="a-net">${dot()}${net}</span><span class="a-tool">${ic('satellite-dish')}</span><span class="a-tool">${ic('gauge')}</span><span ${cx('a-tool', gear && 'on')}>${ic('settings', 16, gear)}</span>${caption()}</div>`;
/** Tablo's status bar. The speeds stand in it only where no tile says them (`speeds`); `short`: the disk has less than the downloads need. */
export const statusBar = ({ peers = 42, speeds, disk = '412 GB free on D:', short = false }: { peers?: number; speeds?: [down: string, up: string]; disk?: string; short?: boolean } = {}) => `<div class="a-status">${when(speeds, `<span class="lit">${ic('arrow-down', 12)}${speeds?.[0]}</span><span class="lit">${ic('arrow-up', 12)}${speeds?.[1]}</span>`)}<span>${ic('users', 12)}<span>peers <span data-sum="peers">${peers}</span></span></span><span>session ↓ 9.8 GB ↑ 6.2 GB</span><span class="a-space"></span><span ${cx(short && 'short')}>${when(short, ic('triangle-alert', 12, true))}${disk}</span><span class="log">${ic('scroll-text', 12)}Log</span></div>`;

/** A button of a dialog, 32 high; `small` 28, `big` 36 (the main one of a foot in 2.6). `kind`: the main one in the accent, `tint` in its tint, a quiet one (`ghost`),
 *  the main one that waits (`off`), the plain one that waits (`dim`), or the plain one */
export const btn = (label: string, { icon = '', kind = '', small = false, big = false }: { icon?: string; kind?: '' | 'main' | 'tint' | 'ghost' | 'off' | 'dim'; small?: boolean; big?: boolean } = {}) => `<span ${cx('a-dbtn', kind, small && 'sm', big && 'lg')}>${when(icon, ic(icon))}${label}</span>`;
/** A field to write in, 32 high unless `h` says; `ph` is the grey text of an empty one, `mono` for addresses and masks, `tall` the height of one with many lines */
export const field = (text = '', { ph = '', mono = false, icon = '', w = 0, h = 0, tall = 0, cls = '' } = {}) => `<span ${cx('a-field', mono && 'mono', !text && 'empty', tall > 0 && 'tall', cls)}${w || h || tall ? ` style="${when(w, `width:${w}px;`)}${when(h || tall, `height:${h || tall}px`)}"` : ''}>${when(icon, ic(icon))}<span>${text || ph}</span></span>`;
/** A list of choices in a dialog: at least `w` wide (its longest choice), `h` high */
export const pick = (label: string, w = 0, h = 28) => `<span class="a-pick" style="min-width:${w}px;height:${h}px"><span>${label}</span>${ic('chevron-down', 12)}</span>`;
export const check = (on: boolean, label: string) => `<span class="a-check">${tick(on)}${label}</span>`;
export interface Dialog { t: string; sub?: string; body: string; foot?: string; w: number; h?: number; cls?: string }
/** A dialog (views/dialogs/mod.rs): 14 px corners, a head, a body and a foot with buttons (a `<span class="sum">` first in it takes the free room) */
export const dialog = (d: Dialog) => `<div ${cx('a-dialog', d.cls)} style="width:${d.w}px${when(d.h, `;height:${d.h}px`)}"><div class="dh"><span><span class="t">${d.t}</span>${when(d.sub, `<span class="s">${d.sub}</span>`)}</span><i>${ic('x')}</i></div><div class="db">${d.body}</div>${when(d.foot, `<div class="df">${d.foot}</div>`)}</div>`;
/** Something that stands over the window: the window behind it goes under a smoke */
export const over = (under: string, box: string, cls = '') => `${under}<div ${cx('a-over', cls)}>${box}</div>`;
