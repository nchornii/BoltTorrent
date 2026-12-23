// Isometric line drawing. World axes: a runs right and down the sheet, b right and up, z up. Units are the drawing's own.
// The rule of technical illustration: an edge with one visible face is thick, an edge between two visible faces is thin.
export type P3 = [number, number, number];
export type V2 = [number, number];
/** Where one unit of each axis goes on the sheet (y runs down). */
export interface Cam { a: V2; b: V2; z: V2 }

const C = Math.cos(Math.PI / 6), S = 0.5;
export const ISO: Cam = { a: [C, S], b: [C, -S], z: [0, -1] };
/** Straight from above: a to the right, b up, no height. */
export const TOP: Cam = { a: [1, 0], b: [0, -1], z: [0, 0] };
const mix2 = (p: V2, q: V2, t: number): V2 => [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
export const between = (p: Cam, q: Cam, t: number): Cam => ({ a: mix2(p.a, q.a, t), b: mix2(p.b, q.b, t), z: mix2(p.z, q.z, t) });

export const proj = ([a, b, z]: P3, c: Cam = ISO): V2 => [a * c.a[0] + b * c.b[0] + z * c.z[0], a * c.a[1] + b * c.b[1] + z * c.z[1]];
/** The way to the eye. */
const eye = (c: Cam): P3 => [-(c.b[0] * c.z[1] - c.z[0] * c.b[1]), -(c.z[0] * c.a[1] - c.a[0] * c.z[1]), -(c.a[0] * c.b[1] - c.b[0] * c.a[1])];

const n2 = (v: number) => Math.round(v * 100) / 100;
export const pt = (p: P3, c: Cam = ISO) => { const q = proj(p, c); return n2(q[0]) + ' ' + n2(q[1]); };
export const poly = (ps: P3[], c: Cam = ISO) => 'M' + ps.map((p) => pt(p, c)).join('L') + 'Z';
export const line = (ps: P3[], c: Cam = ISO) => 'M' + ps.map((p) => pt(p, c)).join('L');

const NS = 'http://www.w3.org/2000/svg';
type Attrs = Record<string, string | number | undefined>;
export function el<K extends keyof SVGElementTagNameMap>(name: K, attrs: Attrs = {}, parent?: Element): SVGElementTagNameMap[K] {
  const e = document.createElementNS(NS, name);
  for (const k in attrs) if (attrs[k] != null) e.setAttribute(k, String(attrs[k]));
  parent?.appendChild(e);
  return e;
}
export const at = (e: Element, a: number, b: number, z = 0, c: Cam = ISO) => { const p = proj([a, b, z], c); e.setAttribute('transform', `translate(${n2(p[0])} ${n2(p[1])})`); };

const sub = (p: P3, q: P3): P3 => [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
const cross = (p: P3, q: P3): P3 => [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
export const dot = (p: P3, q: P3) => p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
const norm = (p: P3): P3 => { const l = Math.hypot(...p) || 1; return [p[0] / l, p[1] / l, p[2] / l]; };

export interface Shape { top: string; left: string; right: string; thin: string; thick: string }
type Side = keyof Shape;
const sideOf = (n: P3): Side => (n[2] > 0.6 ? 'top' : -n[1] >= n[0] ? 'left' : 'right');

/** A convex body: its visible faces by the way they look, its contour and its inner edges. */
export function body(v: P3[], faces: number[][], cam: Cam = ISO, smooth = 0.93): Shape {
  const mid: P3 = [0, 1, 2].map((k) => v.reduce((s, p) => s + p[k], 0) / v.length) as P3, to = eye(cam);
  const info = faces.map((f) => {
    let n = norm(cross(sub(v[f[1]], v[f[0]]), sub(v[f[2]], v[f[0]])));
    if (dot(n, sub(v[f[0]], mid)) < 0) n = [-n[0], -n[1], -n[2]];
    return { f, n, seen: dot(n, to) > 1e-4 };
  });
  const edges = new Map<string, [number, number, typeof info]>(), out: Shape = { top: '', left: '', right: '', thick: '', thin: '' };
  for (const i of info) {
    i.f.forEach((p, k) => { const q = i.f[(k + 1) % i.f.length], key = p < q ? p + '_' + q : q + '_' + p; if (!edges.has(key)) edges.set(key, [p, q, []]); edges.get(key)![2].push(i); });
    if (i.seen) out[sideOf(i.n)] += poly(i.f.map((p) => v[p]), cam);
  }
  for (const [p, q, side] of edges.values()) {
    const seen = side.filter((s) => s.seen);
    if (seen.length === 1) out.thick += line([v[p], v[q]], cam);
    else if (seen.length === 2 && dot(seen[0].n, seen[1].n) < smooth) out.thin += line([v[p], v[q]], cam);
  }
  return out;
}
type Turn = (p: P3) => P3;
const same: Turn = (p) => p;
/** Things here have soft corners, as the program's window has: a fifth of the narrower side, and never more than this */
const soft = (w: number, d: number) => Math.min(12, Math.min(Math.abs(w), Math.abs(d)) * 0.2);
/** A rectangle lying at the height z, with its corners rounded. */
export function tile(a0: number, b0: number, a1: number, b1: number, z = 0, r = soft(a1 - a0, b1 - b0)): P3[] {
  if (r < 0.4) return [[a0, b0, z], [a1, b0, z], [a1, b1, z], [a0, b1, z]];
  const n = r > 7 ? 5 : r > 3 ? 3 : 2, out: P3[] = [], at: [number, number, number][] = [[a0 + r, b0 + r, 2], [a1 - r, b0 + r, 3], [a1 - r, b1 - r, 0], [a0 + r, b1 - r, 1]];
  for (const [a, b, q] of at) for (let i = 0; i <= n; i++) { const t = (q + i / n) * (Math.PI / 2); out.push([a + r * Math.cos(t), b + r * Math.sin(t), z]); }
  return out;
}
/** A box from corner to corner. turn moves each corner, so a box can be part of a lever. r rounds its upright edges. */
export function box(a0: number, b0: number, z0: number, a1: number, b1: number, z1: number, turn: Turn = same, cam: Cam = ISO, r?: number): Shape {
  const low = tile(a0, b0, a1, b1, z0, r), n = low.length, f = [low.map((_, i) => i), low.map((_, i) => n + i)];
  for (let i = 0; i < n; i++) f.push([i, (i + 1) % n, n + ((i + 1) % n), n + i]);
  return body([...low, ...low.map(([a, b]): P3 => [a, b, z1])].map(turn), f, cam, n > 4 ? 0.6 : 0.93);
}
/** A round bar along z: centre a, b, radius r below and r1 above (0 makes a cone). */
export function bar(a: number, b: number, r: number, z0: number, z1: number, turn: Turn = same, sides = 20, r1 = r): Shape {
  const ring = (z: number, q: number): P3[] => Array.from({ length: sides }, (_, i) => [a + q * Math.cos((i / sides) * 2 * Math.PI), b + q * Math.sin((i / sides) * 2 * Math.PI), z]);
  const f = [Array.from({ length: sides }, (_, i) => i), Array.from({ length: sides }, (_, i) => sides + i)];
  for (let i = 0; i < sides; i++) f.push([i, (i + 1) % sides, sides + ((i + 1) % sides), sides + i]);
  return body([...ring(z0, r), ...ring(z1, Math.max(r1, 0.01))].map(turn), f, ISO, 0.9);
}
const SIDES: Side[] = ['right', 'left', 'top', 'thin', 'thick'];
export type Drawn = SVGGElement & { parts: Record<Side, SVGPathElement> };
/** Puts a body into the drawing, or draws a moved one into the same paths. cls: lemon, dark or nothing. */
export function draw(parent: Element | null, shape: Shape, cls = '', old?: Drawn): Drawn {
  const g = old ?? (el('g', { class: 'body ' + cls }, parent!) as Drawn);
  if (!old) g.parts = Object.fromEntries(SIDES.map((k) => [k, el('path', { class: 'f-' + k }, g)])) as Drawn['parts'];
  for (const k of SIDES) g.parts[k].setAttribute('d', shape[k] || 'M0 0');
  return g;
}

/** A flat outline in the plane of a and z, given a thickness along b: the front face looks to the lower left. */
export function prism(ring: V2[], b0: number, b1: number, cam: Cam = ISO): { cls: Side; d: string }[] {
  const to = eye(cam), n = ring.length, area = ring.reduce((s, p, i) => { const q = ring[(i + 1) % n]; return s + p[0] * q[1] - q[0] * p[1]; }, 0), way = area > 0 ? 1 : -1;
  const sides = ring.map((p, i) => {
    const q = ring[(i + 1) % n], w = norm([way * (q[1] - p[1]), 0, -way * (q[0] - p[0])]);
    return { p, q, w, seen: dot(w, to) > 1e-4, near: dot([(p[0] + q[0]) / 2, (b0 + b1) / 2, (p[1] + q[1]) / 2], to) };
  });
  const out: { cls: Side; d: string; near: number }[] = [];
  sides.forEach((s, i) => {
    if (!s.seen) return;
    const { p, q } = s, before = sides[(i + n - 1) % n], after = sides[(i + 1) % n], sharp = (o: typeof s) => !o.seen || dot(o.w, s.w) < 0.9;
    out.push({ cls: sideOf(s.w), near: s.near, d: poly([[p[0], b0, p[1]], [q[0], b0, q[1]], [q[0], b1, q[1]], [p[0], b1, p[1]]], cam) });
    let edge = line([[p[0], b1, p[1]], [q[0], b1, q[1]]], cam);
    if (sharp(before)) edge += line([[p[0], b0, p[1]], [p[0], b1, p[1]]], cam);
    if (sharp(after)) edge += line([[q[0], b0, q[1]], [q[0], b1, q[1]]], cam);
    out.push({ cls: 'thick', near: s.near + 1e-3, d: edge });
  });
  out.sort((x, y) => x.near - y.near);
  const front: P3[] = ring.map(([a, z]) => [a, b0, z]);
  if (dot([0, -1, 0], to) > 1e-4) out.push({ cls: 'left', near: 0, d: poly(front, cam) }, { cls: 'thick', near: 0, d: poly(front, cam) });
  return out;
}

/** The same random numbers on every visit: a drawing must not change between two looks. */
export function dice(seed: number) {
  return () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}

/** The file of every drawing: 333 pieces, 24 by 14 less the last three, because a file ends where it ends. */
export const COLS = 24, ROWS = 14, PIECES = 333;
export const cells: V2[] = Array.from({ length: PIECES }, (_, i) => [i % COLS, Math.floor(i / COLS)]);
/** A set with this share of the pieces, in runs, like the map of pieces in the program's window. */
export function some(share: number, seed: number): Set<number> {
  const r = dice(seed), want = Math.round(cells.length * share), have = new Set<number>();
  let on = r() < share;
  for (let i = 0; i < cells.length;) { const n = 1 + Math.floor(r() * (on ? 9 * share + 1 : 7 * (1 - share) + 1)); for (let k = 0; k < n && i < cells.length; k++, i++) if (on) have.add(i); on = !on; }
  while (have.size > want) have.delete([...have][Math.floor(r() * have.size)]);
  while (have.size < want) have.add(Math.floor(r() * cells.length));
  return have;
}
