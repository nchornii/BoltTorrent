// Fifteen numbers draw the logo. Point at one, and the drawing shows in lemon what it measures.
import { el, type V2 } from '../../draw/iso';
import { HEAD, SHANK, rounds, sign, type Corner } from '../../draw/brand';
import { $, $$, snap, still, wipe } from '../util';

const [x0, x1, y0, y1, cut] = HEAD, [top, a, w, m1, m2, step, tipY, lean] = SHANK;
const left = a - lean * (m2 - top), right = a + w - lean * (m1 - top), tip = left + step - lean * (tipY - m2), T = 1.5;
const poly = (...ps: V2[]) => 'M' + ps.map((p) => p.join(' ')).join('L') + 'Z';
/** A gauge: a lemon bar laid along what is measured. */
const across = (p: number, q: number, y: number) => poly([p, y - T], [q, y - T], [q, y + T], [p, y + T]);
const down = (p: number, q: number, x: number) => poly([x - T, p], [x + T, p], [x + T, q], [x - T, q]);
const level = (y: number) => `M0 ${y}H100`, upright = (x: number) => `M${x} 0V100`;
const ring = ([x, y, r]: Corner) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`;
const leaning = (p: V2, q: V2) => poly(p, [p[0], q[1]], q);
const [h, s] = sign().map(rounds);

/** gauge: what is laid on in lemon; guide: the lines it stands between. */
const show: Record<string, { gauge: string; guide?: string }[]> = {
  head: [
    { gauge: across(0, x0, 12), guide: upright(x0) },
    { gauge: across(0, x1, 12), guide: upright(x1) },
    { gauge: down(0, y0, 50), guide: level(y0) },
    { gauge: down(0, y1, 50), guide: level(y1) },
    { gauge: poly([x1 - cut, y0], [x1, y0], [x1, y0 + cut]) + poly([x0 + cut, y0], [x0, y0], [x0, y0 + cut]) },
    { gauge: h.map(ring).join('') },
  ],
  shank: [
    { gauge: down(0, top, 50), guide: level(top) + level(y1) },
    { gauge: across(0, a, top), guide: upright(a) },
    { gauge: across(a, a + w, top), guide: upright(a) + upright(a + w) },
    { gauge: down(0, m1, right + step), guide: level(m1) },
    { gauge: down(0, m2, left), guide: level(m2) },
    { gauge: across(right, right + step, m1) + across(left, left + step, m2), guide: upright(right) + upright(right + step) + upright(left) + upright(left + step) },
    { gauge: down(0, tipY, tip), guide: level(tipY) },
    { gauge: leaning([a + w, top], [right, m1]) + leaning([a, top], [left, m2]) + leaning([left + step, m2], [tip, tipY]) },
    { gauge: s.map(ring).join('') },
  ],
};

export function numbers(root: HTMLElement) {
  const keys = $$<HTMLButtonElement>('.b-n', root), what = $$('.b-what > div', root), svg = $<SVGSVGElement>('.b-plan svg', root);
  const guide = el('path', { class: 'guide' }, svg), gauge = el('path', { class: 'gauge' }, svg);
  $('.b-what', root).classList.add('one');
  let kept = 6, now = -1, first = true;
  const look = (i: number) => {
    if (i === now) return; now = i;
    const { part, i: n } = keys[i].dataset, it = show[part!][+n!];
    gauge.setAttribute('d', it.gauge); guide.setAttribute('d', it.guide ?? '');
    if (first) first = false; else if (!still.matches) {
      const { width: w, height: h } = gauge.getBBox(), from = w > h * 3 ? 'scale(0,1)' : h > w * 3 ? 'scale(1,0)' : ''; // a bar grows from the edge it is counted from
      gauge.animate(from ? { transform: [from, 'none'] } : { opacity: [0, 1] }, { duration: 220, easing: snap }); void wipe(what[i], { ms: 200 });
    }
    keys.forEach((b, k) => b.classList.toggle('on', k === i)); what.forEach((d, k) => d.classList.toggle('on', k === i));
  };
  const keep = (i: number, focus = false) => { kept = i; look(i); keys.forEach((b, k) => { b.tabIndex = k === i ? 0 : -1; b.setAttribute('aria-pressed', String(k === i)); }); if (focus) keys[i].focus(); };
  keys.forEach((b, i) => {
    b.addEventListener('pointerenter', (e) => { if (e.pointerType !== 'touch') look(i); });
    b.addEventListener('click', () => keep(i)); b.addEventListener('focus', () => look(i));
    b.addEventListener('keydown', (e) => {
      const to = ({ ArrowRight: i + 1, ArrowDown: i + 1, ArrowLeft: i - 1, ArrowUp: i - 1, Home: 0, End: keys.length - 1 } as Record<string, number>)[e.key];
      if (to == null) return; e.preventDefault(); keep((to + keys.length) % keys.length, true);
    });
  });
  $('.b-code', root).addEventListener('pointerleave', () => look(kept));
  keep(kept);
}
