// The swarm as a rack: a rail for each computer, a place on it for each piece. A piece keeps its column on every rail,
// so whatever travels goes straight along that column, and a column without blocks is a piece that nobody has.
import { ISO, box, draw, el, line, poly, tile, proj, type Cam, type Drawn, type P3 } from '../../draw/iso';
import { dot, join, t } from '../../i18n/t';
import { Glide, clamp, still } from '../util';
import { NAMES, PIECES, type Peer, type Swarm, type Trip } from './sim';

const c = 11, w = 8.8, L = c * PIECES, pitch = 38, deep = 30, d0 = 3, d1 = 27, h = 12; // a place, a piece, the rail, the gap to the next one
const SEATS = NAMES.length + 2, R = (SEATS - 1) * pitch + deep, OUT = 46;
/** On a phone the rack stands upright: the rails side by side, the pieces from top to bottom. */
const TALL: Cam = { a: [0, 0.52], b: [0.9, 0], z: [-0.26, -0.3] };
type Kind = 'dark' | 'lemon' | 'plain';
const KINDS: Kind[] = ['plain', 'dark', 'lemon'], SIDES = ['right', 'left', 'top'] as const;
type Rail = { g: SVGGElement; slab: Drawn; faces: Record<string, SVGPathElement>; label: SVGGElement; name: SVGTextElement; part: SVGTextElement; slide: Glide; come: Glide; wait: number; key: string };
type Fallen = { i: number; t: number; g: SVGGElement };

export interface Table { paint(): void; move(T: number, dt: number): boolean; throwAway(i: number): void; point(i: number): void; swarm: Swarm }

/** opening: the rails run in one after the other. A rail that is added later runs in too. */
export function table(root: HTMLElement, first: Swarm, tall: boolean, opening: boolean, on: { name(p: Peer): void; seed(out: boolean): void; point(i: number): void; wake(): void }): Table {
  const cam = tall ? TALL : ISO, at = (e: Element, p: P3) => { const q = proj(p, cam); e.setAttribute('transform', `translate(${q[0].toFixed(2)} ${q[1].toFixed(2)})`); };
  root.replaceChildren();
  const svg = el('svg', { class: 'd', viewBox: tall ? '-44 -66 390 530' : '-148 -218 1246 712', role: 'group', 'aria-label': t('A rack with a rail for each computer of the swarm and a place on it for each of the 80 pieces') }, root);
  const hatch = el('pattern', { id: 'sw-hatch', width: 6, height: 6, patternUnits: 'userSpaceOnUse' }, el('defs', {}, svg)); el('rect', { width: 6, height: 6 }, hatch); el('path', { d: 'M3 -1V7' }, hatch);
  const flat = (a0: number, a1: number, b0: number, b1: number, z = 0): P3[] => tile(a0, b0, a1, b1, z);
  const blocks = Array.from({ length: PIECES }, (_, i) => box(i * c + 1.1, d0, 0, i * c + 1.1 + w, d1, h, undefined, cam));

  // two rods that carry the rails; the seed slides out along them
  for (const a of [86, L - 98]) draw(svg, box(a, -4, -20, a + 12, R + OUT + 22, -9, undefined, cam));
  const RUN = tall ? 90 : 150; let laid = false; // how far a rail comes from, and whether the rack stands
  const rails = new Map<string, Rail>(), floor = el('g', {}, svg);
  const empty = el('path', { class: 'sw-empty' }, floor), stack = el('g', {}, svg);

  function rail(p: Peer): Rail {
    const g = el('g', { class: 'rail' + (p.seed ? ' rail-seed' : p.you ? ' rail-you' : '') }), slab = draw(g, box(0, 0, -9, L, deep, 0, undefined, cam));
    el('path', { class: 'sock', d: Array.from({ length: PIECES }, (_, i) => poly(flat(i * c + 1.1, i * c + 1.1 + w, d0, d1), cam)).join('') }, g);
    const faces: Rail['faces'] = {};
    for (const s of SIDES) for (const k of KINDS) faces[k + s] = el('path', { class: `f-${s}` }, el('g', { class: k }, g));
    const label = el('g', { class: 'sw-name', tabindex: 0, role: 'button' }, g), [x, y] = proj(tall ? [-20, deep / 2 + 3, 0] : [-13, deep / 2, -4], cam);
    const turn = tall ? ` rotate(-58 ${x} ${y})` : '';
    const wide = tall ? (p.you ? 40 : 62) : p.seed ? 82 : p.you ? 76 : 100, high = tall ? 25 : 22;
    el('rect', { x: tall ? x - 5 : x - wide + 6, y: y - high / 2, width: wide, height: high, transform: turn }, label);
    const name = el('text', { x: tall ? x : x - 40, y: y + 5, 'text-anchor': tall ? 'start' : 'end', transform: turn }, label), part = el('text', { class: 'sw-part', x, y: y + 5, 'text-anchor': 'end' }, label);
    name.textContent = t(p.name); if (tall) part.remove(); else part.before(' ');
    label.addEventListener('click', () => on.name(now(p)!));
    label.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); on.name(now(p)!); } });
    const r: Rail = { g, slab, faces, label, name, part, slide: new Glide(0, 9), come: new Glide(1, 8), wait: 0, key: '' };
    if (laid) r.come.to = 0; else if (opening) { r.come.to = 0; r.wait = 0.1 + (SEATS - p.seat) * 0.045; } else r.come.jump(0);
    if (p.seed) {
      // the seed can be taken by hand and pulled out along the rods
      g.addEventListener('pointerdown', (e) => {
        if ((e.target as Element).closest('.sw-name') || e.button) return;
        e.preventDefault(); g.setPointerCapture(e.pointerId); g.classList.add('held');
        const k = svg.getScreenCTM()!.a, [bx, by] = cam.b, len = Math.hypot(bx, by), from = r.slide.to; let far = 0;
        const go = (v: PointerEvent) => { const s = ((v.clientX - e.clientX) * bx + (v.clientY - e.clientY) * by) / (k * len * len); far = Math.max(far, Math.abs(s)); r.slide.jump(clamp(from + s, 0, OUT + 14)); on.wake(); };
        const end = () => {
          g.classList.remove('held'); g.removeEventListener('pointermove', go); g.removeEventListener('pointerup', end); g.removeEventListener('pointercancel', end);
          const out = far < 4 ? from < OUT / 2 : r.slide.v > OUT / 2; r.slide.to = out ? OUT : 0; on.seed(out);
        };
        g.addEventListener('pointermove', go); g.addEventListener('pointerup', end); g.addEventListener('pointercancel', end);
      });
    }
    return r;
  }
  const now = (p: Peer) => self.swarm.peers.find((x) => x.name === p.name);

  // the board in front counts the copies
  const board = el('g', { class: 'sw-board' }, svg);
  const V0 = -52, up = tall ? 3 : 4.5;
  if (!tall) draw(board, box(0, -10, -54, L, -5, -10));
  const cell = (i: number, v0: number, v1: number) => { const a0 = i * c + 1.6, a1 = i * c + 9.4; return tall ? poly([[a0, -16 - v0, 0], [a1, -16 - v0, 0], [a1, -16 - v1, 0], [a0, -16 - v1, 0]], cam) : poly([[a0, -10, V0 + v0], [a1, -10, V0 + v0], [a1, -10, V0 + v1], [a0, -10, V0 + v1]]); };
  if (tall) el('path', { class: 'ln', d: line([[0, -16, 0], [L, -16, 0]], cam) }, board);
  const none = el('path', { class: 'sw-none' }, board), bars = el('path', { class: 'sw-bars' }, board);
  const high = Array.from({ length: PIECES }, () => new Glide(0, 15)); let redraw = true; // the bars grow and sink to their counts
  if (!tall) { const [x, y] = proj([-13, -10, -36]); el('text', { x: x + 4, y: y + 5, 'text-anchor': 'end' }, board).textContent = t('Copies of each piece'); }

  const holes = el('path', { class: 'sw-hole' }, svg), frame = el('path', { class: 'sw-frame' }, svg), shades = el('g', { 'pointer-events': 'none' }, svg), sky = el('g', { 'pointer-events': 'none' }, svg);
  const shape = box(0, 0, 0, w, d1 - d0, h, undefined, cam), half = box(0, 0, 0, w, (d1 - d0) / 2 - 1.5, h, undefined, cam);
  const body = (parent: Element, s = shape) => { const g = el('g', { class: 'fly' }, parent); for (const k of SIDES) el('path', { class: 'f-' + k, d: s[k] }, g); el('path', { class: 'f-thin', d: s.thick + s.thin }, g); return g; };
  const pool: { g: SVGGElement; sh: SVGPathElement }[] = [];
  const one = (n: number) => (pool[n] ??= { g: body(sky), sh: el('path', { class: 'shade', d: poly(flat(0, w, 0, d1 - d0), cam) }, shades) });
  const fallen: Fallen[] = [];

  const row = (p: Peer) => p.seat * pitch + (rails.get(p.name)?.slide.v ?? 0);
  svg.addEventListener('pointermove', (e) => {
    if (e.pointerType === 'touch') return;
    const m = svg.getScreenCTM()!, x = (e.clientX - m.e) / m.a, y = (e.clientY - m.f) / m.d, det = cam.a[0] * cam.b[1] - cam.b[0] * cam.a[1], a = (x * cam.b[1] - y * cam.b[0]) / det, b = (y * cam.a[0] - x * cam.a[1]) / det;
    on.point(b > -70 && b < R + OUT && a >= 0 && a < L ? Math.floor(a / c) : -1);
  });
  svg.addEventListener('pointerleave', () => on.point(-1));

  const self: Table = {
    swarm: first,
    /** Puts every block where it belongs now. Only rails that changed are drawn again. */
    paint() {
      const s = self.swarm;
      for (const [n, r] of rails) if (!s.peers.some((p) => p.name === n)) { r.g.remove(); rails.delete(n); }
      for (const p of [...s.peers].reverse()) {
        let r = rails.get(p.name);
        if (!r) { r = rail(p); rails.set(p.name, r); }
        if (p.seed && !r.g.classList.contains('held')) r.slide.to = p.on ? 0 : OUT;
        const key = `${p.on}${p.has.join('')}`;
        if (key !== r.key) {
          r.key = key;
          const d: Record<string, string> = {};
          for (let i = 0; i < PIECES; i++) if (p.has[i]) { const k: Kind = !p.on ? 'plain' : p.you || p.has[i] === 2 ? 'lemon' : 'dark'; for (const f of SIDES) d[k + f] = (d[k + f] ?? '') + blocks[i][f]; if (k === 'plain') d.lines = (d.lines ?? '') + blocks[i].thick; }
          for (const f in r.faces) r.faces[f].setAttribute('d', d[f] ?? 'M0 0');
          r.g.classList.toggle('away', !p.on);
          const share = Math.floor((p.n / PIECES) * 100);
          r.part.textContent = p.on ? `${share}%` : t('out');
          r.label.setAttribute('aria-label', join(dot(`${t(p.name)} ${r.part.textContent}`), p.seed ? (p.on ? t('Take it out') : t('Bring it back')) : p.you ? t('{n} of 80 pieces', { n: p.n }) : p.on ? t('{n} of 80 pieces. Send it away', { n: p.n }) : t('Call it back')));
          if (!p.you) r.label.setAttribute('aria-pressed', String(!p.on));
        }
      }
      // far rails first
      [...s.peers].sort((x, y) => y.seat - x.seat).forEach((p, k) => { const g = rails.get(p.name)!.g; if (stack.children[k] !== g) stack.insertBefore(g, stack.children[k] ?? null); });
      empty.setAttribute('d', NAMES.map((n, k) => (s.peers.some((p) => p.name === n) ? '' : poly(flat(0, L, (k + 1) * pitch, (k + 1) * pitch + deep, -9), cam))).join('') || 'M0 0');
      const back = Math.max(...s.peers.filter((p) => !p.seed).map((p) => p.seat)) * pitch + deep + 2;
      let lost = '', hole = '';
      for (let i = 0; i < PIECES; i++) { const n = s.copies[i]; high[i].to = n * up; if (!laid) high[i].jump(n * up); if (!n) { lost += cell(i, 0, tall ? 27 : 38); hole += poly(flat(i * c, i * c + c + 0.2, -2, back, 0.5), cam); } }
      redraw = laid = true; none.setAttribute('d', lost || 'M0 0'); holes.setAttribute('d', hole || 'M0 0');
    },
    /** Moves what is on its way. Answers whether anything of the drawing itself still moves. */
    move(T, dt) {
      let busy = false, n = 0;
      for (const p of self.swarm.peers) {
        const r = rails.get(p.name); if (!r) continue;
        if (!r.g.classList.contains('held')) busy = r.slide.step(dt) || busy;
        if (r.wait > 0 && !still.matches) { r.wait -= dt; busy = true; } else busy = r.come.step(dt, 2e-3) || busy;
        at(r.g, [r.come.v * RUN, p.seat * pitch + r.slide.v, 0]); r.g.style.opacity = r.come.v ? String(clamp(1.15 - r.come.v * 1.15)) : '';
      }
      let grows = false; for (const h of high) grows = h.step(dt, 0.05) || grows;
      if (grows || redraw) { let d = ''; high.forEach((h, i) => { if (h.v > 0.05) d += cell(i, 0, h.v); }); bars.setAttribute('d', d || 'M0 0'); redraw = false; }
      busy = grows || busy;
      const fly = (t: Trip) => {
        const u = clamp((T - t.t0) / t.dur), b0 = row(t.from), b1 = row(t.to), k = clamp((u - 0.12) / 0.74), e = k * k * (3 - 2 * k), b = b0 + (b1 - b0) * e, z = 26 * Math.min(1, u / 0.16, (1 - u) / 0.16);
        const o = one(n++), a = t.i * c + 1.1; o.g.style.display = o.sh.style.display = '';
        o.g.setAttribute('class', 'fly ' + (t.to.you || t.from.you ? 'lemon' : 'dark') + (t.bad ? ' bad' : '')); at(o.g, [a, b + d0, z]); at(o.sh, [a, b + d0, 0]);
        const far = Math.max(rails.get(t.from.name)?.come.v ?? 0, rails.get(t.to.name)?.come.v ?? 0); o.g.style.opacity = o.sh.style.opacity = far > 0.002 ? String(clamp(1 - far * 4)) : '';
      };
      if (!still.matches) self.swarm.trips.forEach(fly);
      for (; n < pool.length; n++) pool[n].g.style.display = pool[n].sh.style.display = 'none';
      for (const f of [...fallen]) { // a damaged piece comes apart and drops off the front
        f.t += dt; const u = f.t / 0.75;
        if (u >= 1 || still.matches) { f.g.remove(); fallen.splice(fallen.indexOf(f), 1); continue; }
        busy = true;
        const a = f.i * c + 1.1, s = 70 * u, z = 14 - 190 * u * u;
        at(f.g.children[0], [a - 5 * u, d1 - 12 - s, z + 8 * u]); at(f.g.children[1], [a + 9 * u, d0 - s * 1.25, z]);
      }
      return busy;
    },
    throwAway(i) { if (still.matches) return; const g = el('g', { class: 'broken' }, sky); body(g, half).classList.add('lemon'); body(g, half).classList.add('lemon'); fallen.push({ i, t: 0, g }); },
    point(i) { frame.setAttribute('d', i < 0 ? 'M0 0' : poly(flat(i * c, i * c + 11, tall ? -58 : -8, R + 2, 1), cam)); },
  };
  return self;
}
