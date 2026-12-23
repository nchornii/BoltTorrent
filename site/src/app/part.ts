// A part of the drawn window, taken out of it: the part rises as a plate with a lemon edge, a small one also grows, and the window behind it goes quiet.
// The part is named by a CSS selector inside the window, so it is found in every language and after every change of the window. What rises is a copy
// of the window cut to the part: it is as sharp as the window and has its own colours. The looks are at the end of app.css.
import { fill } from './lazy';

/** left, top, width, height in the units of the window: it is 1682 x 1054 */
export type Box = [number, number, number, number];
interface Found { x: number; y: number; w: number; h: number; r: number }
/** view: the part of the window that is seen, and its width on the screen, when the page is just moving it; most: how much bigger a small part may get; veil: how quiet the rest goes, 0 to 1; at: where the part is, if it cannot be measured now */
export interface Look { view?: Box; wide?: number; most?: number; veil?: number; at?: Found }

const WIDE = 1346, TALL = 844, UNIT = 1682 / 1345.6; // the window is laid out at 1346 x 844 px (app.css) and scaled
const appOf = (win: Element) => win.querySelector<HTMLElement>(':scope > .app');
const clear = (c: string) => c === 'transparent' || /[,/] ?0\)$/.test(c);

/* A panel longer than its place (data-roll) is rolled to the part, as a visitor would do with the wheel. --roll on what the panel stands in says how far. */
const ends = (all: Element[], from: Element, k: number) => (Math.max(...all.map((e) => e.getBoundingClientRect().bottom)) - from.getBoundingClientRect().bottom) / k;
const panel = (app: HTMLElement) => app.querySelector<HTMLElement>('[data-roll]');
const rolled = (body: HTMLElement) => parseFloat(body.parentElement!.style.getPropertyValue('--roll')) || 0;
const turn = (body: HTMLElement, by: number) => { if (by) body.parentElement!.style.setProperty('--roll', `${by.toFixed(1)}px`); else body.parentElement!.style.removeProperty('--roll'); };
/** How far the panel has to be rolled to show all of the part */
function need(app: HTMLElement, what: string) {
  const body = panel(app), all = body ? [...body.querySelectorAll(what)].filter((e) => !e.closest('.lifted')) : []; if (!body || !all.length) return 0;
  const k = app.getBoundingClientRect().width / WIDE, over = ends(all, body, k) - rolled(body), most = ends([body.firstElementChild!], body, k) - rolled(body);
  return over > 0 ? -Math.min(over + 16, Math.max(0, most)) : 0;
}
/** Rolls it there. It stands at its new place at once, so that it can be measured, and only looks as if it still moved. */
function roll(app: HTMLElement, by: number) {
  const body = panel(app); if (!body) return; const was = rolled(body); if (Math.abs(was - by) < .5) return; turn(body, by);
  if (!matchMedia('(prefers-reduced-motion: reduce)').matches) body.firstElementChild!.animate({ transform: [`translateY(${was - by}px)`, 'none'] }, { duration: 260, easing: 'cubic-bezier(.3,0,.1,1)' });
}

/** Where the part is, in pixels of the layout. A part with a face of its own (a button, a tile, a row) keeps its shape; loose words get some room around them. */
export function find(win: Element, what: string): Found | null {
  const app = appOf(win); if (!app) return null;
  const body = panel(app), by = need(app, what), was = body ? rolled(body) : 0; if (body && by !== was) { turn(body, by); try { return measure(app, what); } finally { turn(body, was); } }
  return measure(app, what);
}
function measure(app: HTMLElement, what: string): Found | null {
  const a = app.getBoundingClientRect(), k = a.width / WIDE; if (!k) return null;
  const all = [...app.querySelectorAll(what)].filter((e) => !e.closest('.lifted')), boxes: [l: number, t: number, r: number, b: number][] = []; let own = false, round = 10;
  for (const e of all) {
    let { left: l, top: t, right: r, bottom: b } = e.getBoundingClientRect(); if (r - l < 1 || b - t < 1) continue;
    const s = getComputedStyle(e), faced = !clear(s.backgroundColor) || s.boxShadow !== 'none' || (parseFloat(s.borderTopWidth) > 0 && parseFloat(s.borderLeftWidth) > 0) || parseFloat(s.paddingLeft) >= 8;
    if (all.length === 1 && faced) { own = true; round = parseFloat(s.borderTopLeftRadius) || 0; if (s.borderTopLeftRadius.endsWith('%')) round = 1e3; round = Math.max(round, 8); }
    else if (!faced && e.firstChild) { const w = document.createRange(); w.selectNodeContents(e); const c = w.getBoundingClientRect(); if (c.width > 1) { l = Math.max(l, c.left); r = Math.min(r, c.right); t = Math.min(t, c.top); b = Math.min(b, c.bottom); } }
    boxes.push([(l - a.left) / k, (t - a.top) / k, (r - a.left) / k, (b - a.top) / k]);
  }
  if (!boxes.length) return null;
  const px = own ? 0 : 10, py = own ? 0 : 7, x = Math.max(0, Math.min(...boxes.map((b) => b[0])) - px), y = Math.max(0, Math.min(...boxes.map((b) => b[1])) - py);
  const w = Math.min(WIDE, Math.max(...boxes.map((b) => b[2])) + px) - x, h = Math.min(TALL, Math.max(...boxes.map((b) => b[3])) + py) - y;
  return { x, y, w, h, r: Math.min(round, h / 2, w / 2) };
}
/** The same place in the units of the window, for a page that shows only a part of it */
export const boxOf = ({ x, y, w, h }: Found): Box => [x * UNIT, y * UNIT, w * UNIT, h * UNIT];

/** What is seen of the window: whatever cuts it off on the way up to the page */
function seen(app: Element): Box {
  const a = app.getBoundingClientRect(), k = a.width / WIDE; let { left: l, top: t, right: r, bottom: b } = a;
  for (let p = app.parentElement; p && p !== document.body; p = p.parentElement) { const o = getComputedStyle(p).overflowX; if (o !== 'hidden' && o !== 'clip') continue; const c = p.getBoundingClientRect(); l = Math.max(l, c.left); t = Math.max(t, c.top); r = Math.min(r, c.right); b = Math.min(b, c.bottom); }
  return [(l - a.left) / k, (t - a.top) / k, (r - l) / k, (b - t) / k];
}

/** Leaves only the part in a copy of the window: what stands beside it would look in over the edge. Whatever the part stands in stays, for its face. */
function alone(copy: HTMLElement, what: string) {
  const mine = [...copy.querySelectorAll(what)], kept = new Set<Element>();
  for (const m of mine) for (let e: Element | null = m; e && e !== copy; e = e.parentElement) kept.add(e);
  for (const e of [copy, ...kept]) if (!mine.some((m) => m === e || m.contains(e))) for (const c of e.children) if (!kept.has(c)) (c as HTMLElement).style.visibility = 'hidden';
  return copy;
}

const now = new WeakMap<Element, { box: HTMLElement; app: Element; key: string }>();
/** Is a part of this window out? */
export const isOut = (win: Element) => now.has(win);

/** Puts the parts back */
export function drop(win: Element) {
  const s = now.get(win); if (!s) return; now.delete(win); if (s.app.isConnected) roll(s.app as HTMLElement, 0);
  s.box.classList.remove('on'); s.box.querySelectorAll(':scope > .lifted-part').forEach((p) => p.classList.remove('on')); setTimeout(() => s.box.remove(), 320);
}
/** Takes a part out of the window, or several. What was out before goes back. The window must be drawn (lazy.ts). */
export function lift(win: Element, what: string | string[], look: Look = {}) {
  const app = appOf(win), list = [what].flat(), key = list.join('|') + (look.view ?? ''); if (!app) return;
  let s = now.get(win); if (s?.key === key && s.app === app && s.box.isConnected) return;
  const places = list.map((p) => look.at ?? find(win, p)); if (!places.some(Boolean)) return drop(win);
  if (!s || !s.box.isConnected) {
    const box = document.createElement('div'); box.className = 'lifted'; box.inert = true; box.setAttribute('aria-hidden', 'true'); box.innerHTML = '<i class="lifted-veil"></i>';
    s = { box, app, key }; now.set(win, s);
  }
  s.key = key; s.box.style.setProperty('--veil', String(look.veil ?? .6)); const { box } = s, old = [...box.querySelectorAll('.lifted-part')];
  old.forEach((p) => { p.classList.remove('on'); setTimeout(() => p.remove(), 320); });

  roll(app, Math.min(...list.map((p) => need(app, p))));
  const scale = app.getBoundingClientRect().width / WIDE, [vx, vy, vw, vh] = look.view ? (look.view.map((v) => v / UNIT) as Box) : seen(app), u = look.wide ? look.wide / vw : scale;
  const thick = vw * u < 520 ? 4 : 5.5, edge = (thick + 9) / u, most = look.most ?? 1.55;
  const hold = (mid: number, size: number, from: number, room: number) => (size + 2 * edge > room ? from + room / 2 : Math.min(Math.max(mid, from + edge + size / 2), from + room - edge - size / 2));
  const copy = app.cloneNode(true) as HTMLElement; copy.querySelectorAll('.lifted').forEach((o) => o.remove()); copy.classList.remove('live');
  const parts = places.flatMap((f, i) => {
    if (!f) return [];
    // a small part grows until it fills half of what is seen; a big one only leaves its place
    const k = Math.max(.94, Math.min(most, Math.max(1.03, Math.min((vw * .5) / f.w, (vh * .5) / f.h)), (vw - 2 * edge) / f.w, (vh - 2 * edge) / f.h)), px = 1 / (u * k);
    const cx = f.x + f.w / 2, cy = f.y + f.h / 2, here = cx > vx && cx < vx + vw && cy > vy && cy < vy + vh;
    const dx = here ? hold(cx, f.w * k, vx, vw) - cx : 0, dy = (here ? hold(cy, f.h * k, vy, vh) - cy : 0) - (thick * .6) / u;
    const p = document.createElement('div'), n = (v: number) => `${+v.toFixed(3)}px`; p.className = 'lifted-part'; p.innerHTML = '<i class="lifted-side"></i><div class="lifted-top"></div>';
    p.style.cssText = `left:${n(f.x)};top:${n(f.y)};width:${n(f.w)};height:${n(f.h)};border-radius:${n(f.r)};--to:translate(${n(dx)},${n(dy)}) scale(${k.toFixed(4)});--t:${n(thick * px)};--l:${n(1.25 * px)};--px:${n(px)}`;
    const c = alone(copy.cloneNode(true) as HTMLElement, list[i]); c.style.left = n(-f.x); c.style.top = n(-f.y); p.lastElementChild!.append(c); return [p];
  });
  box.append(...parts); if (!box.isConnected) app.append(box);
  void box.offsetWidth; box.classList.add('on'); parts.forEach((p) => p.classList.add('on'));
}
/** Draws the window if it is not drawn yet, then takes the part out, unless somebody has asked for something else meanwhile */
export async function show(win: HTMLElement, what: string | string[], look?: Look, still = () => true) { await fill(win).catch(() => {}); if (still()) lift(win, what, look); }
/** The same, once the window has been scrolled to */
export function showSeen(frame: Element, what: string | string[], margin = '0px 0px -28% 0px', look?: Look) {
  const win = frame.matches('.win') ? (frame as HTMLElement) : frame.querySelector<HTMLElement>('.win')!;
  new IntersectionObserver((r, o) => { if (!r[r.length - 1].isIntersecting) return; o.disconnect(); setTimeout(() => void show(win, what, look), 250); }, { rootMargin: margin }).observe(frame);
}
