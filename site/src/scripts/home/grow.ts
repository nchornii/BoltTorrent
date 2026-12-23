// A slide rule from 1 to 10,000 copies, a counter with five drums, and the forest in which each tree is one copy.
import { el } from '../../draw/iso';
import { paintForest, type Look } from '../../draw/forest';
import { t, w } from '../../i18n/t';
import { $, clamp, onScreen, say, still } from '../util';

const ranks: [string, number][] = [[w('Sprout'), 1], [w('Tree'), 10], [w('Grove'), 100], [w('Forest'), 1000], [w('Taiga'), 10000]];
const many = (n: number) => t('{n} copy | {n} copies', { n });

export function grow(root: HTMLElement) {
  const drums = $('.drums', root), rankBox = $('.ranks', root), rule = $('.rule', root), canvas = $<HTMLCanvasElement>('canvas', root), word = $('.rank-now', root);
  let v = 0, touched = false, raf = 0, seen = false;
  const wheels = Array.from({ length: 5 }, () => { const d = document.createElement('div'); d.className = 'drum'; d.innerHTML = '<div>' + [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0].map((x) => `<span>${x}</span>`).join('') + '</div>'; drums.append(d); return d; });
  const buttons = ranks.map(([name, n], i) => { const b = document.createElement('button'); b.type = 'button'; b.innerHTML = `<b>${t(name)}</b><span>${many(n)}</span>`; if (i < 4) b.style.left = i * 25 + '%'; else b.style.right = '0'; b.addEventListener('click', () => { touched = true; glide(i * 100, 200 + Math.abs(i * 100 - v) * 5); }); rankBox.append(b); return b; });
  const input = Object.assign(document.createElement('input'), { type: 'range', min: '0', max: '400', step: '1', value: '0' });
  input.setAttribute('aria-label', t('Copies you gave away'));
  const cursor = document.createElement('div'); cursor.className = 'cursor';
  const svg = el('svg', { 'aria-hidden': 'true' }); rule.append(svg, cursor, input);
  let look: Look, u = 1;
  const colours = () => { const c = getComputedStyle(document.documentElement), g = (k: string) => c.getPropertyValue(k).trim(); look = { left: g('--l-left'), right: g('--p-left'), line: g('--f-line'), ground: g('--line') }; };

  function scale() {
    const w = rule.clientWidth, h = rule.clientHeight, k0 = h / 64;
    svg.replaceChildren(); svg.setAttribute('viewBox', `0 0 ${w} ${h}`);
    let big = '', small = '';
    const label = (x: number, y: number, t: string, size: number, weight: number, anchor: string) => { el('text', { x, y, 'text-anchor': anchor, style: `font-size:${size * k0}px;font-weight:${weight}` }, svg).textContent = t; };
    const dense = w / 4 > 220;
    for (let d = 0; d < 4; d++) for (let k = 10; k < 100; k += k < 20 ? 1 : k < 50 ? 2 : 5) {
      const x = ((d + Math.log10(k / 10)) * w) / 4, whole = k % 10 === 0, tick = `M${x.toFixed(1)} ${h}V${h - (k === 10 ? h : whole ? 26 * k0 : k % 5 === 0 ? 17 * k0 : 11 * k0)}`;
      if (whole) big += tick; else if (dense) small += tick;
      if (k === 10) label(x + 5 * k0, 17 * k0, say(10 ** d), 15, 600, 'start');
      else if (whole && k < 60 && dense && (d < 2 || k !== 40)) label(x, h - 31 * k0, say((k / 10) * 10 ** d), 12, 400, 'middle');
    }
    if (dense) label(w - 5 * k0, 17 * k0, say(10000), 15, 600, 'end');
    el('path', { d: big, class: 'big' }, svg); el('path', { d: small, class: 'small' }, svg);
  }
  function show(x: number, rest = true) {
    v = clamp(x, 0, 400);
    const real = 10 ** (v / 100), n = Math.max(1, Math.round(real)), y = rest ? n : real;
    wheels.forEach((d, i) => {
      const p = 10 ** (4 - i), digit = Math.floor(y / p) % 10, roll = p === 1 ? y % 1 : clamp((y % p) - (p - 1));
      (d.firstChild as HTMLElement).style.transform = `translateY(${-(digit + roll) * 100}%)`; d.classList.toggle('idle', n < p);
    });
    const at = ranks.findLastIndex((r) => n >= r[1]);
    buttons.forEach((b, i) => { b.classList.toggle('on', i <= at); b.setAttribute('aria-pressed', String(i === at)); });
    const rank = t(ranks[at][0]); if (word.textContent !== rank) word.textContent = rank;
    cursor.style.left = v / 4 + '%'; input.value = String(Math.round(v));
    input.setAttribute('aria-valuetext', `${many(n)}, ${rank}`);
    if (seen) paintForest(canvas, y, look, u);
  }
  function glide(to: number, ms: number) {
    cancelAnimationFrame(raf);
    if (still.matches) return show(to);
    const from = v; let t0: number | undefined;
    const step = (t: number) => { t0 ??= t; const k = clamp((t - t0) / ms), e = k < 0.5 ? 2 * k * k : 1 - (-2 * k + 2) ** 2 / 2; show(from + (to - from) * e, k === 1); if (k < 1) raf = requestAnimationFrame(step); };
    raf = requestAnimationFrame(step);
  }
  input.addEventListener('input', () => { touched = true; cancelAnimationFrame(raf); show(+input.value); });
  if (still.matches) { v = 300; touched = true; }
  colours(); addEventListener('side', () => { colours(); show(v); });
  new ResizeObserver(() => {
    const dpr = Math.min(2, devicePixelRatio || 1); canvas.width = Math.round(canvas.clientWidth * dpr); canvas.height = Math.round(canvas.clientHeight * dpr);
    u = (parseFloat(getComputedStyle(document.documentElement).fontSize) / 16) * dpr; scale(); show(v);
  }).observe(canvas);
  onScreen(canvas, (on) => { seen = on; if (on) show(v); }, '200px');
  onScreen(rule, (on) => { if (on && !touched) { touched = true; glide(300, 3400); } }, '0px 0px -12% 0px');
}
