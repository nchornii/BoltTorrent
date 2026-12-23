// The house of the help sheet: a gable roof, a door, and on its corner the terminals every line leaves from.
// Drawn once, while the page is built. Units are the drawing's own; HOUSE says where the terminals stand.
import { body, box, poly, proj, type P3, type Shape } from './iso';

const LONG = 84, DEEP = 60, WALL = 52, RIDGE = 88, OUT = 5;
const parts = (s: Shape, cls = '') => `<g class="body ${cls}">${(['right', 'left', 'top', 'thin', 'thick'] as const).map((k) => (s[k] ? `<path class="f-${k}" d="${s[k]}"/>` : '')).join('')}</g>`;
/** A hole in the wall that looks to the lower left. */
const onLeft = (a0: number, z0: number, a1: number, z1: number, b = 0) => poly([[a0, b, z0], [a1, b, z0], [a1, b, z1], [a0, b, z1]]);
const roof: P3[] = [[-OUT, -OUT, WALL], [LONG + OUT, -OUT, WALL], [LONG + OUT, DEEP + OUT, WALL], [-OUT, DEEP + OUT, WALL], [-OUT, DEEP / 2, RIDGE], [LONG + OUT, DEEP / 2, RIDGE]];

const [cornerX, cornerY] = proj([LONG, DEEP, 0]);
/** The corner of the wall in the drawing: x, and the heights between which the terminals stand. */
export const HOUSE = { view: [-10, -108, 146, 154] as const, x: cornerX, from: cornerY - 43, to: cornerY - 4 };
export const house = (n: number) => [
  parts(box(58, 38, 60, 70, 48, 102)),
  parts(box(0, 0, 0, LONG, DEEP, WALL)),
  `<path class="f-slot" d="${onLeft(12, 20, 28, 38)}"/><path class="f-slot" d="${onLeft(56, 20, 72, 38)}"/>`,
  parts(box(35, -1.5, 0, 49, 0, 34), 'lemon'),
  parts(body(roof, [[0, 1, 2, 3], [0, 1, 5, 4], [2, 3, 4, 5], [0, 3, 4], [1, 2, 5]]), 'dark'),
  ...Array.from({ length: n }, (_, i) => { const y = HOUSE.from + ((HOUSE.to - HOUSE.from) * i) / (n - 1); return `<path class="pin" d="M${(cornerX - 3).toFixed(1)} ${y.toFixed(2)}h3.4"/>`; }),
].join('');
