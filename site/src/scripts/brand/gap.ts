// The head of the bolt lies beside the lightning. Put it on by eye; the drawing says how far off you were.
import { el } from '../../draw/iso';
import { HEAD, SHANK } from '../../draw/brand';
import { join, num, t, w } from '../../i18n/t';
import { $, Glide, clamp, mover, narrow, still, wake } from '../util';

const GAP = SHANK[0] - HEAD[3], FALL = { x: -58, y: 80, r: -11 };
// what the head has come to: in its place, too far left, too far right
const RIGHT = [w('The right gap.'), w('The right gap, and {side} too far left.'), w('The right gap, and {side} too far right.')];
const NONE = [w('No gap at all. That is a hammer.'), w('No gap at all. That is a hammer, and {side} too far left.'), w('No gap at all. That is a hammer, and {side} too far right.')];
const TIGHT = [w('The drawing leaves 7.5, so it is {gap} too tight.'), w('The drawing leaves 7.5, so it is {gap} too tight, and {side} too far left.'), w('The drawing leaves 7.5, so it is {gap} too tight, and {side} too far right.')];
const WIDE = [w('The drawing leaves 7.5, so it is {gap} too wide.'), w('The drawing leaves 7.5, so it is {gap} too wide, and {side} too far left.'), w('The drawing leaves 7.5, so it is {gap} too wide, and {side} too far right.')];

export function gap(root: HTMLElement) {
  const svg = $<SVGSVGElement>('.b-gap-fig', root), head = $<SVGGElement>('.b-head', svg), ghost = $('.ghost', svg), dims = $<SVGGElement>('.b-gap-dims', svg);
  const big = $('.b-gap-n', root), text = $('.b-gap-t', root), again = $<HTMLButtonElement>('#gap-again', root);
  const x = new Glide(0, 9), y = new Glide(0, 9), r = new Glide(0, 9); let best = Infinity, tries = 0;
  const down = () => (narrow.matches ? { x: -2, y: 95, r: -8 } : FALL);
  const wide = (): [number, number] => (narrow.matches ? [-14, 14] : [-60, 12]);
  const frame = () => svg.setAttribute('viewBox', narrow.matches ? '0 -13 100 138' : '-46 -12 138 124');
  narrow.addEventListener('change', () => { frame(); go(down(), true); });
  const pose = () => head.setAttribute('transform', `translate(${x.v.toFixed(2)} ${y.v.toFixed(2)}) rotate(${r.v.toFixed(2)} 50 12)`);
  mover((dt) => { const b = [x, y, r].map((g) => g.step(dt, 0.01)).some(Boolean); pose(); return b; });
  const go = (p: { x: number; y: number; r: number }, jump = false) => { for (const [g, v] of [[x, p.x], [y, p.y], [r, p.r]] as const) if (jump || still.matches) g.jump(v); else g.to = v; pose(); wake(); };
  function judge() {
    const dx = x.to, left = GAP - y.to, off = Math.hypot(dx, y.to), one = (v: number) => num(Math.abs(v), 1);
    if (y.to > 34 || Math.abs(dx) > 60) { say(null, t('Not even near. Drag it up, over the lightning.')); return; }
    tries++; best = Math.min(best, off); again.hidden = false; root.classList.add('told');
    dims.replaceChildren(); const edge = Math.min(HEAD[0] + dx, SHANK[1]);
    if (left > 0.4) el('path', { class: 'g', d: `M${edge - 10} ${HEAD[3] + y.to}h8M${edge - 10} ${SHANK[0]}h8M${edge - 6} ${HEAD[3] + y.to}V${SHANK[0]}` }, dims);
    const much = Math.abs(left - GAP) < 0.25 ? RIGHT : left <= 0 ? NONE : left < GAP ? TIGHT : WIDE, side = Math.abs(dx) < 0.25 ? 0 : dx < 0 ? 1 : 2;
    const end = off < 0.35 ? t('You may draw logos.') : off < 1.3 ? t('At a glance nobody would see it.') : left > 0 && left < 4 ? t('On the taskbar the two parts would run together.') : left > 13 ? t('The head is about to leave.') : '';
    say(Math.max(0, left), join(t(much[side], { gap: one(GAP - left), side: one(dx) }), end, tries > 1 && off > 0.35 && t('Your best so far is {best} off.', { best: one(best) })));
  }
  const say = (n: number | null, words: string) => { big.hidden = n == null; if (n != null) big.textContent = num(n, 1); text.textContent = words; };
  const lift = () => { root.classList.remove('told'); dims.replaceChildren(); };
  head.addEventListener('pointerdown', (e) => {
    if (e.button) return; e.preventDefault(); head.classList.add('by-hand'); head.focus({ preventScroll: true }); head.setPointerCapture(e.pointerId); head.classList.add('held'); lift(); r.to = 0; wake(); if (still.matches) r.jump(0);
    const k = svg.getScreenCTM()!.a, ax = e.clientX - x.v * k, ay = e.clientY - y.v * k;
    const move = (v: PointerEvent) => { x.jump(clamp((v.clientX - ax) / k, ...wide())); y.jump(clamp((v.clientY - ay) / k, -12, down().y + 2)); pose(); };
    const end = () => { head.classList.remove('held'); head.removeEventListener('pointermove', move); head.removeEventListener('pointerup', end); head.removeEventListener('pointercancel', end); if (y.v > 34 || Math.abs(x.v) > 60) go(down()); judge(); };
    head.addEventListener('pointermove', move); head.addEventListener('pointerup', end); head.addEventListener('pointercancel', end);
  });
  head.addEventListener('blur', () => head.classList.remove('by-hand'));
  head.addEventListener('keydown', (e) => {
    head.classList.remove('by-hand');
    const s = e.shiftKey ? 5 : 0.5, d = ({ ArrowLeft: [-s, 0], ArrowRight: [s, 0], ArrowUp: [0, -s], ArrowDown: [0, s] } as Record<string, [number, number]>)[e.key];
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (r.to) go({ x: 6, y: -9, r: 0 }); else judge(); return; }
    if (!d) return; e.preventDefault(); lift();
    if (r.to) { go({ x: 6, y: -9, r: 0 }); return; } // the first key picks it up
    go({ x: clamp(x.to + d[0], ...wide()), y: clamp(y.to + d[1], -12, down().y + 2), r: 0 });
  });
  again.addEventListener('click', () => { lift(); again.hidden = true; go(down()); say(null, t('Once more, then. It lies where it fell.')); head.focus({ preventScroll: true }); });
  frame(); root.classList.add('ready'); ghost.removeAttribute('hidden'); go(down(), true);
}
