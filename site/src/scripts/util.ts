import { num } from '../i18n/t';

export const $ = <T extends Element = HTMLElement>(s: string, root: ParentNode = document) => root.querySelector<T>(s)!;
export const $$ = <T extends Element = HTMLElement>(s: string, root: ParentNode = document) => [...root.querySelectorAll<T>(s)];
export const clamp = (v: number, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, v));
export const ease = (t: number) => t * t * (3 - 2 * t);
export const still = matchMedia('(prefers-reduced-motion: reduce)');
export const narrow = matchMedia('(max-width: 860px)');
export const onMac = /Mac|iPhone|iPad/.test(navigator.userAgent);
/** One unit of the sheet in pixels: 1 on 1440x900. */
export const unit = () => parseFloat(getComputedStyle(document.documentElement).fontSize) / 16;
export const say = (n: number) => num(n);

/** A value that glides to its goal and rests there. It can be sent elsewhere on the way without a jerk. */
export class Glide {
  v: number; to: number; d = 0; w: number;
  constructor(v: number, w = 7) { this.v = this.to = v; this.w = w; }
  step(dt: number, near = 1e-3) {
    if (still.matches) { this.v = this.to; this.d = 0; return false; }
    const { w } = this, x = this.v - this.to, e = Math.exp(-w * dt), c = this.d + w * x;
    this.v = this.to + (x + c * dt) * e; this.d = (this.d - w * c * dt) * e;
    if (Math.abs(this.v - this.to) < near && Math.abs(this.d) < near * 10) { this.v = this.to; this.d = 0; return false; }
    return true;
  }
  jump(v: number) { this.v = this.to = v; this.d = 0; }
}

/* One loop for whatever still has to arrive. It stops when everything has. A mover answers whether it is still on its way. */
type Mover = (dt: number) => boolean;
const movers = new Set<Mover>(); let raf = 0, last = 0;
const tick = (now: number) => {
  const dt = clamp((now - last) / 1000, 0, 0.034); last = now;
  let busy = false;
  for (const m of [...movers]) busy = m(dt) || busy;
  raf = busy ? requestAnimationFrame(tick) : 0;
};
export function mover(m: Mover) { movers.add(m); return () => movers.delete(m); }
export function wake() { if (!raf) { last = performance.now(); raf = requestAnimationFrame(tick); } }

/** Calls fn(progress 0..1) for ms milliseconds with an even start and stop. Returns a way to stop it. */
export function run(ms: number, fn: (k: number) => void, done?: () => void) {
  if (still.matches || ms <= 0) { fn(1); done?.(); return () => {}; }
  let id = 0, t0: number | undefined;
  const step = (t: number) => { t0 ??= t; const k = clamp((t - t0) / ms); fn(k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2); if (k < 1) id = requestAnimationFrame(step); else done?.(); };
  id = requestAnimationFrame(step);
  return () => cancelAnimationFrame(id);
}
export const snap = 'cubic-bezier(.3,0,.1,1)';
/** Lays an element on from the top, for whatever takes the place of something else. tight: it fills its frame, so nothing of it hangs over. */
export function wipe(e: Element, { ms = 240, wait = 0, tight = false } = {}) {
  if (still.matches) return Promise.resolve();
  const m = tight ? ['0', '0'] : ['-.5rem', '-1rem'];
  return e.animate({ clipPath: [`inset(${m[0]} ${m[1]} 100%)`, `inset(${m[0]} ${m[1]})`] }, { duration: ms, delay: wait, easing: snap, fill: 'backwards' }).finished.then(() => {}, () => {});
}
/** Tells whether the element is on the screen, each time that changes. */
export function onScreen(e: Element, fn: (on: boolean) => void, margin = '0px') { const o = new IntersectionObserver((r) => fn(r[r.length - 1].isIntersecting), { rootMargin: margin }); o.observe(e); return o; }

/** Opens a fold without its motion, for whoever goes to a place inside it: the place has to stand where it will be. */
export function unfold(d: HTMLDetailsElement, open = true) { d.style.setProperty('--fold', '0s'); d.open = open; void d.offsetHeight; requestAnimationFrame(() => d.style.removeProperty('--fold')); }

export async function copy(text: string) {
  try { await navigator.clipboard.writeText(text); }
  catch { const a = document.createElement('textarea'); a.value = text; document.body.append(a); a.select(); document.execCommand('copy'); a.remove(); }
}
/** The Latin letter of a pressed key, by its place where the layout types something else (a Russian one). */
export const latin = (e: KeyboardEvent) => (/^[a-z]$/i.test(e.key) || !/^Key[A-Z]$/.test(e.code) ? e.key : e.code[3]).toLowerCase();
/** Lights each marker (.hl) once it has been scrolled to. */
export function lightMarks(root: ParentNode = document) {
  const o = new IntersectionObserver((r) => { for (const e of r) if (e.isIntersecting) { o.unobserve(e.target); setTimeout(() => e.target.classList.add('lit'), 250); } }, { rootMargin: '0px 0px -18% 0px' });
  $$('.hl[data-lit]', root).forEach((e) => o.observe(e));
}
