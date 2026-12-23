// A file as a stack of cubes, one for each megabyte, four by four on the floor. The last layer is filled from the back,
// so that one can count what stands on it.
import { line, poly, type P3 } from './iso';

export const SIDE = 4;
const key = (p: P3) => p.join();
/** Paths of the visible faces: together they never cover each other, so one path a face is enough. */
export function stack(n: number, u = 20) {
  const high = (a: number, b: number) => (a < 0 || b < 0 || a >= SIDE || b >= SIDE ? 0 : Math.floor(n / SIDE ** 2) + ((SIDE - 1 - b) * SIDE + a < n % SIDE ** 2 ? 1 : 0));
  const out = { top: '', left: '', right: '', thin: '', thick: '' }, edges = new Map<string, [P3, P3, number, string]>();
  const face = (side: 'top' | 'left' | 'right', c: P3[]) => {
    const p = c.map(([a, b, z]): P3 => [a * u, b * u, z * u]); out[side] += poly(p);
    p.forEach((q, i) => { const r = p[(i + 1) % 4], k = [key(q), key(r)].sort().join('_'), old = edges.get(k); if (old) { old[2]++; old[3] += side; } else edges.set(k, [q, r, 1, side]); });
  };
  for (let a = 0; a < SIDE; a++) for (let b = SIDE - 1; b >= 0; b--) {
    const h = high(a, b);
    if (h) face('top', [[a, b, h], [a + 1, b, h], [a + 1, b + 1, h], [a, b + 1, h]]);
    for (let z = high(a, b - 1); z < h; z++) face('left', [[a, b, z], [a + 1, b, z], [a + 1, b, z + 1], [a, b, z + 1]]);
    for (let z = high(a + 1, b); z < h; z++) face('right', [[a + 1, b, z], [a + 1, b + 1, z], [a + 1, b + 1, z + 1], [a + 1, b, z + 1]]);
  }
  for (const [p, q, c] of edges.values()) out[c > 1 ? 'thin' : 'thick'] += line([p, q]);
  return out;
}
/** The square it stands on. */
export const floor = (u = 20) => poly([[0, 0, 0], [SIDE * u, 0, 0], [SIDE * u, SIDE * u, 0], [0, SIDE * u, 0]]);
