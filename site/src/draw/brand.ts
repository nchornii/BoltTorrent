// The sign of BoltTorrent as numbers: tools/brand/bolt.py of the repository, function by function. The page about the
// logo measures and turns these shapes; it draws none of its own. When bolt.py changes, change this with it.
import { el, line, poly, type Cam, type P3, type V2 } from './iso';

/** A corner: where it would be if it were sharp, and its radius. */
export type Corner = [x: number, y: number, r: number];
export type Outline = Corner[];

/** For each corner: where the edge before it ends, where the edge after it begins, the radius and the turn. */
function* corners(shape: Outline): Generator<[V2, V2, number, boolean]> {
  const k = shape.length;
  for (let i = 0; i < k; i++) {
    const [x0, y0] = shape[(i + k - 1) % k], [x1, y1, r] = shape[i], [x2, y2] = shape[(i + 1) % k];
    const la = Math.hypot(x0 - x1, y0 - y1), lb = Math.hypot(x2 - x1, y2 - y1), ax = (x0 - x1) / la, ay = (y0 - y1) / la, bx = (x2 - x1) / lb, by = (y2 - y1) / lb;
    const half = Math.acos(Math.max(-1, Math.min(1, ax * bx + ay * by))) / 2, cut = Math.min(r / Math.tan(half), la / 2, lb / 2);
    yield [[x1 + ax * cut, y1 + ay * cut], [x1 + bx * cut, y1 + by * cut], cut * Math.tan(half), ax * by - ay * bx < 0];
  }
}
const num = (v: number) => String(+v.toFixed(3));
/** The shapes as the d of one SVG path. */
export const outline = (shapes: Outline[]) =>
  shapes.map((s) => [...corners(s)].map(([p, q, r, cw], i) => `${i ? 'L' : 'M'}${num(p[0])} ${num(p[1])}` + (r > 1e-6 ? `A${num(r)} ${num(r)} 0 0 ${+cw} ${num(q[0])} ${num(q[1])}` : '')).join('') + 'Z').join('');
/** The rounding of each corner: its middle, its radius, and where it begins and ends as angles. */
function* arcs(shape: Outline): Generator<{ p: V2; c: V2; r: number; a0: number; a1: number }> {
  for (const [p, q, r, cw] of corners(shape)) {
    const d = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1, h = Math.sqrt(Math.max(0, r * r - (d * d) / 4)), s = cw ? 1 : -1;
    const c: V2 = [(p[0] + q[0]) / 2 - ((q[1] - p[1]) / d) * h * s, (p[1] + q[1]) / 2 + ((q[0] - p[0]) / d) * h * s];
    const a0 = Math.atan2(p[1] - c[1], p[0] - c[0]); let a1 = Math.atan2(q[1] - c[1], q[0] - c[0]);
    if (cw && a1 < a0) a1 += 2 * Math.PI;
    if (!cw && a1 > a0) a1 -= 2 * Math.PI;
    yield { p, c, r, a0, a1 };
  }
}
/** The shape as a plain polygon, the arcs cut into chords. */
export const flat = (shape: Outline, steps = 10): V2[] =>
  [...arcs(shape)].flatMap(({ p, c, r, a0, a1 }) => (r <= 1e-6 ? [p] : Array.from({ length: steps + 1 }, (_, i): V2 => { const a = a0 + ((a1 - a0) * i) / steps; return [c[0] + r * Math.cos(a), c[1] + r * Math.sin(a)]; })));
/** The circles its corners are rounded with: x, y, radius. */
export const rounds = (shape: Outline) => [...arcs(shape)].map(({ c, r }): Corner => [c[0], c[1], r]);

/** The head from the side: flat below, its upper corners cut as on a hexagonal bolt. */
const head = (x0: number, x1: number, y0: number, y1: number, cut: number, r: number): Outline =>
  [[x0 + cut, y0, r * 1.4], [x1 - cut, y0, r * 1.4], [x1, y0 + cut, r * 1.4], [x1, y1, r], [x0, y1, r], [x0, y0 + cut, r * 1.4]];
/** The lightning: all its edges but the long one lean alike and its two steps are equal. */
function shank(top: number, a: number, w: number, m1: number, m2: number, step: number, bottom: number, lean: number, r: number): Outline {
  const left = a - lean * (m2 - top), right = a + w - lean * (m1 - top), tip = left + step - lean * (bottom - m2);
  return [[a, top, r], [a + w, top, r], [right, m1, r * 0.6], [right + step, m1, r], [tip, bottom, r * 0.9], [left + step, m2, r * 0.6], [left, m2, r]];
}
/** The numbers of the master, in a field of 100 by 100. */
export const HEAD = [12, 88, 2, 21.5, 8.5, 1.9] as const, SHANK = [29, 35.5, 36.5, 54.5, 67.5, 15, 98, 0.3, 1.7] as const;
export const sign = (): [Outline, Outline] => [head(...HEAD), shank(...SHANK)];

/* The icon at the sizes Windows draws most: whole pixels for every level edge. */
type Head = Parameters<typeof head>; type Shank = Parameters<typeof shank>;
type Small = [[Head[0], Head[1], Head[2], Head[3], Head[4]], [Shank[0], Shank[1], Shank[2], Shank[3], Shank[4], Shank[5], Shank[6]]];
export const PIXELS: Record<number, Small> = {
  16: [[3, 13, 3, 5, 0.8], [6, 6.7, 4.2, 9, 10, 2.7, 14]],
  20: [[4, 16, 3, 6, 1.2], [7, 8, 5.4, 11, 13, 3.2, 17.6]],
  24: [[5, 19, 4, 7, 1.3], [8, 9.2, 6.4, 13, 15, 3.6, 20.8]],
  32: [[7, 25, 6, 10, 1.7], [12, 12.2, 8.8, 18, 21, 3.8, 27.6]],
  40: [[9, 31, 7, 12, 2.2], [14, 15.4, 10.8, 21, 25, 4.6, 34]],
  48: [[11, 37, 9, 15, 2.7], [17, 18.6, 12.8, 26, 30, 5.4, 41]],
};
/** The icon at a size, in its own pixels: the tile and the sign. shrunk: the master, also where the size has a drawing of its own. */
export function tile(size: number, shrunk = false): { base: Outline; shapes: Outline[]; own: boolean } {
  const r = size * 0.225, k = size / 100, base: Outline = [[0, 0, r], [size, 0, r], [size, size, r], [0, size, r]];
  if (PIXELS[size] && !shrunk) { const [h, s] = PIXELS[size]; return { base, shapes: [head(...h, 1.4 * k), shank(...s, 0.28, 1.2 * k)], own: true }; }
  const part = size <= 64 ? 0.7 : 0.66;
  return { base, own: false, shapes: sign().map((s) => s.map(([x, y, q]): Corner => [50 * k + (x - 50) * part * k, 50 * k + (y - 50) * part * k, q * part * k])) };
}
/** How much of each pixel the shapes cover, 0 to 1, with 8 by 8 samples a pixel as make.py does. */
export function cover(size: number, shapes: Outline[]): number[] {
  const S = 8, out = new Array<number>(size * size).fill(0);
  for (const ring of shapes.map((s) => flat(s, 24)))
    for (let y = 0; y < size * S; y++) {
      const v = (y + 0.5) / S, xs: number[] = [];
      ring.forEach(([x0, y0], i) => { const [x1, y1] = ring[(i + 1) % ring.length]; if (y0 > v !== y1 > v) xs.push(x0 + ((v - y0) / (y1 - y0)) * (x1 - x0)); });
      xs.sort((a, b) => a - b);
      for (let i = 0; i + 1 < xs.length; i += 2) for (let x = Math.ceil(xs[i] * S - 0.5); (x + 0.5) / S < xs[i + 1]; x++) if (x >= 0 && x < size * S) out[Math.floor(y / S) * size + Math.floor(x / S)] += 1 / (S * S);
    }
  return out;
}

/** The way we look at the solid: yaw turns it round its long axis, pitch lifts the eye. 0, 0 is the front, where one unit is one unit.
    45 degrees and 35.26 are the isometric view of every other drawing here. */
export const turned = (yaw: number, pitch: number): Cam => ({ a: [Math.cos(yaw), Math.sin(yaw) * Math.sin(pitch)], b: [Math.sin(yaw), -Math.cos(yaw) * Math.sin(pitch)], z: [0, -Math.cos(pitch)] });

const rings = sign().map((s) => flat(s, 6).map(([x, y]): V2 => [x - 50, 50 - y]));
/** The sign as a solid, t units thick, seen from any side. The middle of its field stays at 0, 0. */
export function solid(g: SVGGElement, yaw: number, pitch: number, t: number) {
  const back = Math.cos(yaw) < 0, cam = turned(back ? yaw + Math.PI : yaw, pitch), cp = Math.cos(pitch), sp = Math.sin(pitch);
  const y = back ? yaw + Math.PI : yaw, to: P3 = [Math.sin(y) * cp, -Math.cos(y) * cp, sp], b0 = -t / 2, b1 = t / 2;
  const out: { cls: string; d: string }[] = [];
  for (const ring of sp >= 0 ? [rings[1], rings[0]] : rings) {
    // seen from behind it is the mirrored sign seen from the front
    const r = back ? ring.map(([a, z]): V2 => [-a, z]).reverse() : ring, n = r.length, faces: { near: number; cls: string; d: string }[] = [];
    const side = r.map((p, i) => { const q = r[(i + 1) % n], l = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1, w: P3 = [-(q[1] - p[1]) / l, 0, (q[0] - p[0]) / l]; return { p, q, w, seen: w[0] * to[0] + w[2] * to[2] > 1e-3 }; });
    side.forEach((s, i) => {
      if (!s.seen) return;
      const { p, q, w } = s, near = ((p[0] + q[0]) / 2) * to[0] + ((p[1] + q[1]) / 2) * to[2], sharp = (o: typeof s) => !o.seen || o.w[0] * w[0] + o.w[2] * w[2] < 0.88;
      const edge = (a: P3, b: P3) => line([a, b], cam);
      let d = edge([p[0], b0, p[1]], [q[0], b0, q[1]]) + edge([p[0], b1, p[1]], [q[0], b1, q[1]]);
      if (sharp(side[(i + n - 1) % n])) d += edge([p[0], b0, p[1]], [p[0], b1, p[1]]);
      if (sharp(side[(i + 1) % n])) d += edge([q[0], b0, q[1]], [q[0], b1, q[1]]);
      faces.push({ near, cls: w[2] > 0.6 ? 'top' : 'right', d: poly([[p[0], b0, p[1]], [q[0], b0, q[1]], [q[0], b1, q[1]], [p[0], b1, p[1]]], cam) }, { near: near + 1e-3, cls: 'thick', d });
    });
    out.push(...faces.sort((m, o) => m.near - o.near));
    if (-to[1] > 1e-3) { const d = poly(r.map(([a, z]): P3 => [a, b0, z]), cam); out.push({ cls: 'left', d }, { cls: 'thick', d }); }
  }
  while (g.childNodes.length > out.length) g.lastChild!.remove();
  out.forEach((f, i) => { const p = (g.childNodes[i] as SVGPathElement) ?? el('path', {}, g); p.setAttribute('class', 'f-' + f.cls); p.setAttribute('d', f.d); });
}
