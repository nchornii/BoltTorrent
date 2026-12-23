// A file of 333 pieces is put together from nine peers while the page scrolls.
import { COLS, PIECES, ROWS, at, box, cells, dice, draw, el, line, poly, tile, proj, some, type P3, type V2 } from '../../draw/iso';
import { t } from '../../i18n/t';
import { $, $$, clamp, onScreen, still } from '../util';

const s = 22, W = COLS * s, D = ROWS * s, q = 2, h = 9; // a cell, the tray, the gap round a piece, its height
const m = 5.2, pw = m * COLS, pd = m * ROWS; // the same file in the tray of a peer
const far = D + 62, near = -62 - pd, left = -66 - pw, right = W + 66;
type SideOf = 'far' | 'left' | 'right' | 'near';
const seats: [SideOf, number, number][] = [['far', 0, far], ['far', (W - pw) / 2, far], ['far', W - pw, far], ['left', left, D - pd - 18], ['right', right, D - pd - 18], ['left', left, 18], ['right', right, 18], ['near', 86, near], ['near', W - pw - 86, near]];
const TIME = 0.8, FLY = 0.085; // pieces leave during TIME, each travels for FLY

export function pieces(section: HTMLElement) {
  const root = $('.pieces-fig', section), count = $('.pieces-n', section), of = $('.pieces-of', section), steps = $$('.pieces-steps li', section), who = $('.pieces-who', section);
  const r = dice(21), svg = el('svg', { class: 'd', viewBox: '-196 -292 1084 672', role: 'group', 'aria-label': t('A tray with room for 333 pieces, and nine peers around it') });
  const peers = seats.map(([side, a, b], k) => ({ side, a, b, had: some(0.34 + r() * 0.3, 60 + k), gave: [] as number[], out: [0, 0] as V2, got: null as unknown as SVGPathElement, late: [] as [number, string][], n: -1, g: null as unknown as SVGGElement, on: false }));
  type Peer = (typeof peers)[number];
  const from: Peer[] = cells.map((_, i) => { const p = peers.filter((x) => x.had.has(i)); if (p.length) return p[Math.floor(r() * p.length)]; const x = peers[Math.floor(r() * 9)]; x.had.add(i); return x; });
  const order = cells.map((_, i) => i);
  for (let i = order.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [order[i], order[j]] = [order[j], order[i]]; }
  const start: number[] = [];
  order.forEach((i, n) => { start[i] = 0.01 + (TIME * n) / PIECES; from[i].gave.push(i); });

  // the ways from each peer to the tray
  const ways = el('g', {}, svg);
  for (const p of peers) {
    const ac = p.a + pw / 2, bc = p.b + pd / 2, o = 11;
    p.out = ({ far: [ac, p.b], near: [ac, p.b + pd], left: [p.a + pw, bc], right: [p.a, bc] } as Record<SideOf, V2>)[p.side];
    const [x, y] = p.out, e = { far: D + 10, near: -10, left: -10, right: W + 10 }[p.side], along = p.side === 'far' || p.side === 'near';
    el('path', { class: 'ln', d: along ? line([[x - o, y, 0], [x - o, e, 0]]) + line([[x + o, y, 0], [x + o, e, 0]]) : line([[x, y - o, 0], [e, y - o, 0]]) + line([[x, y + o, 0], [e, y + o, 0]]) }, ways);
  }
  const tray: SVGGElement[] = [];
  const seat = (p: Peer) => {
    const g = el('g', { class: 'peer', tabindex: 0, role: 'img', 'aria-label': t('A peer that had {n} of the 333 pieces', { n: p.had.size }) }, svg);
    draw(g, box(p.a - 5, p.b - 5, -14, p.a + pw + 5, p.b + pd + 5, 0));
    const cell = (i: number) => { const [x, y] = cells[i], a = p.a + x * m, b = p.b + pd - (y + 1) * m; return poly([[a, b, 0], [a + m - 0.9, b, 0], [a + m - 0.9, b + m - 0.9, 0], [a, b + m - 0.9, 0]]); };
    el('path', { class: 'had', d: [...p.had].map(cell).join('') }, g);
    p.got = el('path', { class: 'got' }, g);
    p.late = cells.map((_, i) => i).filter((i) => !p.had.has(i)).map((i) => [start[i] + FLY + 0.03 + r() * 0.1, cell(i)] as [number, string]).sort((x, y) => x[0] - y[0]);
    p.g = g;
    const on = (v: boolean) => { svg.classList.toggle('only', v); g.classList.toggle('on', v); p.gave.forEach((i) => tray[i].classList.toggle('mine', v)); p.on = v; say(v ? p : null); };
    g.addEventListener('pointerenter', () => on(true)); g.addEventListener('pointerleave', () => on(false));
    g.addEventListener('focus', () => on(true)); g.addEventListener('blur', () => on(false));
  };
  peers.filter((p) => p.side !== 'near' && p.side !== 'right').forEach(seat);

  // the tray: empty places first, then the pieces, the far ones first
  draw(svg, box(-10, -10, -16, W + 10, D + 10, 0));
  const place = ([x, y]: V2): V2 => [x * s + q, D - (y + 1) * s + q], w = s - 2 * q, shape = box(0, 0, 0, w, w, h);
  const flat = (a: number, b: number): P3[] => tile(a, b, a + w, b + w);
  el('path', { class: 'sock', d: cells.map((c) => poly(flat(...place(c)))).join('') }, svg);
  const piece = (parent: Element, cls: string) => { const g = el('g', { class: cls }, parent); for (const k of ['right', 'left', 'top'] as const) el('path', { class: 'p-' + k, d: shape[k] }, g); return g; };
  const bed = el('g', {}, svg);
  cells.map((c, i) => [c, i] as [V2, number]).sort(([p], [t]) => p[0] + p[1] - t[0] - t[1]).forEach(([c, i]) => { tray[i] = piece(bed, 'pc'); tray[i].dataset.i = String(i); at(tray[i], ...place(c)); });
  peers.filter((p) => p.side === 'right' || p.side === 'near').forEach(seat);
  const shades = el('g', { 'pointer-events': 'none' }, svg), sky = el('g', { 'pointer-events': 'none' }, svg);
  const pool = Array.from({ length: 48 }, () => { const g = piece(sky, 'fly'); el('path', { class: 'f-thin', d: shape.thick + shape.thin }, g); return { g, sh: el('path', { class: 'shade', d: poly(flat(0, 0)) }, shades) }; });
  const over = (e: Event, v: boolean) => { const i = ((e.target as Element).parentNode as SVGGElement).dataset.i; if (i && !from[+i].on) from[+i].g.classList.toggle('on', v); };
  bed.addEventListener('pointerover', (e) => over(e, true)); bed.addEventListener('pointerout', (e) => over(e, false));
  root.append(svg);

  let now = 0, last = -1;
  function say(p: Peer | null) { who.textContent = p ? t('This peer had {had} of 333 pieces and gave you {n}.', { had: p.had.size, n: p.gave.filter((i) => start[i] + FLY <= now).length }) : t('Point at a peer to see which pieces it gave you.'); }
  /** Where a piece is on its way: along the peer's line, across above the tray, down into its place. */
  function way(i: number, u: number): [number, number, number, number] {
    const p = from[i], [a, b] = place(cells[i]), x0 = p.out[0] - w / 2, y0 = p.out[1] - w / 2, first = p.side === 'far' || p.side === 'near';
    const l1 = Math.abs(first ? b - y0 : a - x0), l2 = Math.abs(first ? a - x0 : b - y0), t = clamp(u / 0.86) * (l1 + l2), k1 = l1 ? clamp(t / l1) : 1, k2 = l2 ? clamp((t - l1) / l2) : 1;
    const x = x0 + (a - x0) * (first ? k2 : k1), y = y0 + (b - y0) * (first ? k1 : k2), up = clamp(t / 70), down = clamp((u - 0.86) / 0.14);
    return [x, y, 30 * up * up * (3 - 2 * up) * (1 - down * down), clamp(0.3 + u * 9)];
  }
  function show(T: number) {
    now = T;
    let n = 0, f = 0;
    for (let i = 0; i < PIECES; i++) {
      const u = (T - start[i]) / FLY;
      if (u >= 1) n++;
      tray[i].classList.toggle('in', u >= 1);
      if (u > 0 && u < 1 && f < pool.length) {
        const [a, b, z, k] = way(i, u), o = pool[f++], c = (w / 2) * (1 - k), [x, y] = proj([a + c, b + c, z]), [xs, ys] = proj([a + c, b + c, 0]);
        o.g.setAttribute('transform', `translate(${x} ${y}) scale(${k})`); o.sh.setAttribute('transform', `translate(${xs} ${ys}) scale(${k})`);
        o.g.style.display = o.sh.style.display = ''; o.g.classList.toggle('mine', from[i].on);
      }
    }
    for (; f < pool.length; f++) pool[f].g.style.display = pool[f].sh.style.display = 'none';
    for (const p of peers) { let k = 0; while (k < p.late.length && p.late[k][0] <= T) k++; if (k !== p.n) { p.n = k; p.got.setAttribute('d', p.late.slice(0, k).map((x) => x[1]).join('') || 'M0 0'); } }
    if (n !== last) { last = n; count.textContent = String(n); of.textContent = n === PIECES ? t('All 333. The file is whole') : t('Pieces you have, of 333'); }
    const cut = [0, 0.09, 0.62, 1.1], on = T < cut[1] ? 0 : T < cut[2] ? 1 : 2;
    steps.forEach((l, k) => { l.classList.toggle('on', k === on || still.matches); l.style.setProperty('--k', String(clamp((T - cut[k]) / (cut[k + 1] - cut[k])))); });
  }
  if (still.matches) { show(0.6); return; }
  let shown = 0, seen = false, id = 0;
  const goal = () => { const b = section.getBoundingClientRect(); return clamp((-b.top / (b.height - innerHeight) - 0.02) / 0.9) * 1.1; };
  const step = () => { const g = goal(), d = g - shown; shown = Math.abs(d) < 0.0008 ? g : shown + d * 0.16; show(shown); id = seen && shown !== g ? requestAnimationFrame(step) : 0; };
  const go = () => { if (seen && !id) id = requestAnimationFrame(step); };
  onScreen(section, (v) => { seen = v; go(); });
  addEventListener('scroll', go, { passive: true });
  shown = goal(); show(shown);
}
