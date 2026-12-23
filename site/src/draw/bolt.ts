// The bolt of the logo as a solid. Its outline is the master of tools/brand/bolt.py (`flat(sign())`), a field of 100 by 100.
import { ISO, el, prism, type Cam, type V2 } from './iso';

const head: V2[] = [[19.72, 2.78], [20.27, 2.36], [20.91, 2.09], [21.6, 2], [78.4, 2], [79.09, 2.09], [79.73, 2.36], [80.28, 2.78], [87.22, 9.72], [87.64, 10.27], [87.91, 10.91], [88, 11.6], [88, 19.6], [87.75, 20.55], [87.05, 21.25], [86.1, 21.5], [13.9, 21.5], [12.95, 21.25], [12.25, 20.55], [12, 19.6], [12, 11.6], [12.09, 10.91], [12.36, 10.27], [12.78, 9.72]];
const shank: V2[] = [[35.14, 30.21], [35.48, 29.58], [36.06, 29.15], [36.76, 29], [69.72, 29], [70.7, 29.32], [71.32, 30.15], [71.34, 31.19], [64.74, 53.19], [64.76, 53.81], [65.13, 54.31], [65.72, 54.5], [74.84, 54.5], [76.06, 55.02], [76.54, 56.27], [75.96, 57.48], [33.81, 94.48], [32.58, 94.85], [31.51, 94.16], [31.33, 92.89], [38.56, 68.81], [38.54, 68.19], [38.17, 67.69], [37.58, 67.5], [26.23, 67.5], [25.25, 67.18], [24.63, 66.35], [24.61, 65.31]];
/** From the field's top to the lower side of the head, and to the tip. */
export const HEAD = 21.5, TIP = 94.85, WIDE = 76;

/** Keeps what lies above the level z. */
const above = (ring: V2[], z: number) => {
  const out: V2[] = [];
  ring.forEach((p, i) => {
    const q = ring[(i + 1) % ring.length], inP = p[1] >= z, inQ = q[1] >= z;
    if (inP) out.push(p);
    if (inP !== inQ) { const t = (z - p[1]) / (q[1] - p[1]); out.push([p[0] + (q[0] - p[0]) * t, z]); }
  });
  return out;
};

/** Draws the bolt upright into g. a: its middle, b0..b1: its thickness, z: the level of the lower side of the head,
    k: units for one of the field, floor: what is below it is hidden (the plate it goes into). */
export function drawBolt(g: SVGGElement, o: { a: number; b0: number; b1: number; z: number; k: number; floor?: number; cam?: Cam }) {
  const { a, b0, b1, z, k, floor = -1e6, cam = ISO } = o;
  const place = (ring: V2[]): V2[] => ring.map(([x, y]) => [a + (x - 50) * k, z + (HEAD - y) * k]);
  const faces = [shank, head].map((r) => above(place(r), floor)).filter((r) => r.length > 2).flatMap((r) => prism(r, b0, b1, cam));
  while (g.childNodes.length > faces.length) g.lastChild!.remove();
  faces.forEach((f, i) => { const p = (g.childNodes[i] as SVGPathElement) ?? el('path', {}, g); p.setAttribute('class', 'f-' + f.cls); p.setAttribute('d', f.d); });
}
