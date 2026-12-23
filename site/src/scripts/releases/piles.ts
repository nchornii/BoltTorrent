// Seven piles of paper on one line: a sheet for every change of a version. The sheet under the pointer slides out of its pile and is read.
import { ISO, box, dice, draw, el, poly, proj, type Drawn } from '../../draw/iso';
import { t } from '../../i18n/t';
import { $$, Glide, clamp, mover, still, unit, wake } from '../util';

export type Change = { li: HTMLElement; group: string; title: string; text: string };
export type Pile = { v: string; sheets: Change[] };
const A = 96, B = 80, OUT = 58; // a sheet, and how far it is pulled out

export function piles(root: HTMLElement, cells: HTMLElement[], data: Pile[], on: { read: (pile: number, sheet: number) => void; rest: () => void; open: (pile: number, sheet: number) => void }) {
  const svg = el('svg', { class: 'd rel-svg', role: 'group', 'aria-label': t('A pile of sheets for each version') });
  root.append(svg);
  const r = dice(5);
  let T = 7, s = 1, held: { p: number; k: number } | null = null, touching = false;

  const all = data.map((d) => {
    const n = d.sheets.length;
    const g = el('g', { class: 'pile', tabindex: 0, role: 'slider', 'aria-orientation': 'vertical', 'aria-label': t('The pile of {v}. Arrow up and down turn its sheets', { v: d.v }), 'aria-valuemin': 1, 'aria-valuemax': n, 'aria-valuenow': 1, 'aria-valuetext': t('{n} change | {n} changes', { n }) }, svg);
    const foot = el('path', { class: 'shade' }, g), stack = el('g', {}, g);
    // the last change of the list lies at the bottom, so the fixes do
    const sheets = Array.from({ length: n }, (_, i) => i).reverse().map((k) => ({ k, g: el('g', { class: 'leaf' + (d.sheets[k].group === 'Fixed' ? ' fix' : '') }, stack), d: null as unknown as Drawn, out: new Glide(0, 16), da: (r() - 0.5) * 3.4, db: (r() - 0.5) * 3.4 })).sort((x, y) => x.k - y.k);
    for (const o of sheets) o.d = draw(o.g, box(0, 0, 0, A, B, 1));
    const name = el('text', { class: 'top', 'text-anchor': 'middle' }, sheets[0].g); name.textContent = d.v.replace(/\.0$/, '');
    const hit = el('path', { class: 'hit', fill: 'transparent' }, g);
    return { g, foot, sheets, hit, n, name, x: 0, y: 0, now: 0, up: new Glide(still.matches ? 1 : 0, 7), wait: 0 };
  });
  const under = el('path', { class: 'rel-lead-line under' }, svg), line = el('path', { class: 'rel-lead-line' }, svg);
  const rule = (d: string) => { under.setAttribute('d', d); line.setAttribute('d', d); };
  type P = (typeof all)[number];

  const put = (p: P) => { for (const o of p.sheets) { const [x, y] = proj([o.da, o.db - o.out.v * OUT, 0]), z = (p.n - 1 - o.k) * T * p.up.v; o.g.setAttribute('transform', `translate(${(x * s).toFixed(2)} ${(y * s - z).toFixed(2)})`); } };
  function lay() {
    const b = root.getBoundingClientRect(), W = b.width, H = b.height, u = unit(), cols = cells.map((c) => c.getBoundingClientRect()), tall = Math.max(...data.map((d) => d.sheets.length));
    s = Math.min(1.02 * u, (cols[0].width - 6) / ((A + B) * ISO.a[0]));
    const base = H - 15 * u, foot = (A + B) * 0.5 * s;
    T = clamp((base - foot - (W < 700 ? root.parentElement!.querySelector('.rel-ask')!.getBoundingClientRect().bottom - b.top + 10 : 26 * u)) / tall, 2.4, 9 * u);
    svg.setAttribute('viewBox', `0 0 ${W} ${H}`);
    all.forEach((p, i) => {
      const mid = cols[i].left - b.left + cols[i].width / 2;
      p.x = mid - ((A + B) * ISO.a[0] * s) / 2; p.y = base - A * 0.5 * s; // the left corner of the lowest sheet
      p.g.setAttribute('transform', `translate(${p.x.toFixed(1)} ${p.y.toFixed(1)})`);
      const one = box(0, 0, 0, A * s, B * s, T);
      for (const o of p.sheets) draw(null, one, '', o.d);
      const size = Math.min(46, 90 / (p.name.textContent!.length * 0.5)) * s, [cx, cy] = proj([(A * s) / 2, (B * s) / 2, T]), [ax, ay] = ISO.a, dn = size * 0.35;
      p.name.setAttribute('transform', `matrix(${ax} ${ay} ${-ISO.b[0]} ${-ISO.b[1]} ${(cx - ISO.b[0] * dn).toFixed(1)} ${(cy - ISO.b[1] * dn).toFixed(1)})`);
      p.name.setAttribute('style', `font-size:${size.toFixed(1)}px`);
      const h = p.n * T, m = 6, [lx, ly] = [-m, m], [bx, by] = proj([A * s, 0, 0]), [rx, ry] = proj([A * s, B * s, 0]), [tx, ty] = proj([0, B * s, 0]);
      p.hit.setAttribute('d', `M${lx} ${ly}L${bx} ${by + m}L${rx + m} ${ry}V${ry - h}L${tx} ${ty - h - m}L${lx} ${-h}Z`);
      p.foot.setAttribute('d', poly([[4 * s, -5 * s, 0], [(A + 5) * s, -5 * s, 0], [(A + 5) * s, (B - 4) * s, 0], [4 * s, (B - 4) * s, 0]]));
      put(p);
    });
    pointer();
  }
  /** A thin line from the sheet that is out to the words about it. */
  function pointer() {
    const q = root.parentElement!.querySelector<HTMLElement>('.rel-read');
    if (!held || !q || q.hidden) { rule('M0 0'); return; }
    const b = root.getBoundingClientRect(), w = q.getBoundingClientRect(), p = all[held.p], o = p.sheets[held.k], [x, y] = proj([o.da, o.db - o.out.v * OUT, 0]);
    const px = p.x + x * s, py = p.y + y * s - (p.n - 1 - o.k) * T - T, ey = w.bottom - b.top + 1, ex = clamp(px, w.left - b.left, w.right - b.left);
    const side = Math.max(w.right, root.parentElement!.querySelector('h1')!.getBoundingClientRect().right) - b.left + 14; // round the words when the sheet lies higher than their line
    rule(py > ey + 4 ? (px > ex + 1 ? `M${w.left - b.left} ${ey}H${px}V${py}` : `M${w.left - b.left} ${ey}H${w.right - b.left}M${px} ${ey}V${py}`) : `M${w.left - b.left} ${ey}H${side}V${py}H${px}`);
  }

  const busy = new Set<P>();
  mover((dt) => {
    for (const p of busy) { if (p.wait > 0) { p.wait -= dt; continue; } let go = p.up.step(dt); for (const o of p.sheets) go = o.out.step(dt) || go; put(p); if (!go) busy.delete(p); }
    pointer(); return busy.size > 0;
  });
  function pull(p: number, k: number) {
    if (held && held.p === p && held.k === k) return;
    if (held) { const o = all[held.p].sheets[held.k]; o.out.to = 0; o.g.classList.remove('out'); busy.add(all[held.p]); }
    const P = all[p], o = P.sheets[k]; held = { p, k }; P.now = k; o.out.to = 1; o.g.classList.add('out'); busy.add(P);
    P.g.setAttribute('aria-valuenow', String(k + 1)); P.g.setAttribute('aria-valuetext', data[p].sheets[k].text);
    on.read(p, k); wake();
  }
  function drop() {
    if (!held) return;
    const o = all[held.p].sheets[held.k]; o.out.to = 0; o.g.classList.remove('out'); busy.add(all[held.p]); held = null; on.rest(); wake();
  }
  /** The sheet at this place of the window: the height above the lower edge of the pile's front. */
  function find(p: P, e: PointerEvent) {
    const b = root.getBoundingClientRect(), x = clamp((e.clientX - b.left - p.x) / (ISO.a[0] * s), 0, A + B), y = e.clientY - b.top - p.y;
    const edge = (x < A ? x * 0.5 : A * 0.5 - (x - A) * 0.5) * s;
    return clamp(p.n - 1 - Math.floor((edge - y) / T), 0, p.n - 1);
  }
  all.forEach((p, i) => {
    p.hit.addEventListener('pointerdown', (e) => { touching = e.pointerType !== 'mouse'; if (touching) { p.hit.releasePointerCapture(e.pointerId); pull(i, find(p, e)); } });
    p.hit.addEventListener('pointermove', (e) => pull(i, find(p, e)));
    p.hit.addEventListener('pointerleave', (e) => { if (e.pointerType === 'mouse') drop(); });
    p.hit.addEventListener('click', () => { if (!touching && held) on.open(held.p, held.k); });
    p.g.addEventListener('focus', () => { if (p.g.matches(':focus-visible')) pull(i, p.now); });
    p.g.addEventListener('blur', drop);
    p.g.addEventListener('keydown', (e) => {
      const up = { ArrowUp: -1, ArrowDown: 1, PageUp: -10, PageDown: 10, Home: -1e3, End: 1e3 }[e.key], side = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
      if (up) pull(i, clamp(p.now + up, 0, p.n - 1)); else if (side) all[clamp(i + side, 0, all.length - 1)].g.focus();
      else if (e.key === 'Enter' && held) on.open(held.p, held.k); else if (e.key === 'Escape') drop(); else return;
      e.preventDefault(); e.stopPropagation();
    });
  });
  document.addEventListener('pointerdown', (e) => { if (touching && !(e.target as Element).closest('.rel-svg, .rel-read')) drop(); });
  new ResizeObserver(lay).observe(root);
  lay(); document.fonts.ready.then(lay);
  all.forEach((p, i) => { p.sheets.forEach((o) => o.g.style.setProperty('--k', String(p.n - 1 - o.k))); p.up.to = 1; p.wait = 0.08 + i * 0.05; busy.add(p); }); wake();
  /** The lemon goes up through a pile sheet by sheet, and only then: a sheet that is pulled out has its colour at once. */
  const light = (lit: (i: number) => boolean) => all.forEach((p, i) => {
    if (p.g.classList.contains('on') === lit(i)) return;
    p.g.classList.add('runs'); p.g.classList.toggle('on', lit(i)); setTimeout(() => p.g.classList.remove('runs'), 200 + p.n * 7);
  });
  return { light, drop, sheets: $$('.leaf', svg).length };
}
