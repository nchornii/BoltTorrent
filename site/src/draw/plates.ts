// The parts of the program as plates of one size, each drawn with its upper side at the level 0. The bolt goes through all of them.
import { box, bar, body, cells, COLS, ROWS, dice, draw, el, line, poly, some, tile, type P3 } from './iso';

/** The proportions of the window's picture, 1682 by 1054, so that the picture can lie on the first plate. */
export const W = 360, D = (360 * 1054) / 1682, T = 8;
/** Where the bolt goes in: the place of the download speed in the window. */
export const SLOT = { a: 62, b0: 174, b1: 202, k: 1.42 };

const slot = (g: Element) => el('path', { d: poly(tile(SLOT.a - 26 * SLOT.k, SLOT.b0, SLOT.a + 26 * SLOT.k, SLOT.b1)), fill: 'var(--f-slot)' }, g);
export const plate = (g: Element, cls = '') => draw(g, box(0, 0, -T, W, D, 0), cls);

export function keysPlate(g: Element) {
  plate(g); slot(g);
  const rows = 5, u = 27.2, gap = 3.2, a0 = (W - 12 * u) / 2, b0 = 16, lit = new Set(['0-0', '3-3', '2-6', '1-9', '1-0']);
  for (let r = rows - 1; r >= 0; r--) { // the far row first
    const b = b0 + r * u, keys: [number, number][] = r === 0 ? [[0, 1.5], [1.5, 1], [2.5, 1.25], [3.75, 4.5], [8.25, 1.25], [9.5, 1], [10.5, 1.5]] : r === 1 ? [[0, 2.25], ...Array.from({ length: 7 }, (_, i) => [2.25 + i, 1] as [number, number]), [9.25, 2.75]] : Array.from({ length: 12 }, (_, i) => [i, 1] as [number, number]);
    keys.forEach(([x, w], i) => draw(g, box(a0 + x * u + gap / 2, b + gap / 2, 0, a0 + (x + w) * u - gap / 2, b + u - gap / 2, 9), lit.has(`${r}-${i}`) ? 'lemon' : ''));
  }
}
export function piecesPlate(g: Element, share = 219 / 333, seed = 7) {
  plate(g); slot(g);
  const s = 14.2, a0 = (W - s * COLS) / 2, b1 = D - (D - s * ROWS) / 2, q = 1.2, h = 8, have = some(share, seed);
  const spot = (i: number) => { const [x, y] = cells[i]; return [a0 + x * s + q, b1 - (y + 1) * s + q, a0 + (x + 1) * s - q, b1 - y * s - q]; };
  el('path', { class: 'sock', d: cells.map((_, i) => i).filter((i) => !have.has(i)).map((i) => { const [a, b, a1, bb] = spot(i); return poly(tile(a, b, a1, bb)); }).join('') }, g);
  for (const i of [...have].sort((p, r) => cells[p][1] - cells[r][1] || cells[p][0] - cells[r][0])) {
    const s3 = box(...([spot(i)[0], spot(i)[1], 0, spot(i)[2], spot(i)[3], h] as [number, number, number, number, number, number]));
    el('path', { class: 'p-right', d: s3.right }, g); el('path', { class: 'p-left', d: s3.left }, g); el('path', { class: 'p-top', d: s3.top }, g);
  }
}
export function switchPlate(g: Element) {
  plate(g); slot(g);
  for (const a of [150, 215, 280]) {
    draw(g, box(a - 13, 168, 0, a + 13, 194, 22));
    draw(g, box(a - 13, 62, 0, a + 13, 86, 22));
    draw(g, box(a - 4.5, 34, 10, a + 4.5, 184, 26), 'lemon');
  }
  draw(g, box(128, 34, 10, 302, 48, 30), 'dark');
  draw(g, bar(0, 0, 9, -34, 0, ([x, y, z]) => [215 + x, 34 + z, 20 + y]), 'dark');
}

/** A fir of the height h, or a sprout where h is small. */
export function tree(g: Element, a: number, b: number, h: number, cls = 'tree') {
  if (h < 14) {
    const t: P3 = [a, b, h];
    el('path', { class: 'ln', d: line([[a, b, 0], t]) }, g);
    el('path', { class: 'p-top leaf', d: line([[a, b, h * 0.55]]) + `q6.500 -1 7.500 -8q-7 .500 -7.500 8z` + line([t]) + 'q-7 0 -8.500 -7.500q7.500 -.500 8.500 7.500z' }, g);
    return;
  }
  const r = h * 0.24, cone = (z0: number, z1: number, q: number) => {
    const ring: P3[] = [[a - q, b - q, z0], [a + q, b - q, z0], [a + q, b + q, z0], [a - q, b + q, z0]];
    draw(g, body([...ring, [a, b, z1]], [[0, 1, 2, 3], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]]), cls);
  };
  draw(g, box(a - h * 0.035, b - h * 0.035, 0, a + h * 0.035, b + h * 0.035, h * 0.2), 'dark');
  cone(h * 0.16, h * 0.66, r); cone(h * 0.44, h, r * 0.72);
}
export function forestPlate(g: Element) {
  plate(g); slot(g);
  const r = dice(12), spots: [number, number, number][] = [[26, 24, 9], [52, 60, 9], [70, 22, 12], [96, 42, 26], [118, 18, 30]];
  for (let i = 0; i < 200 && spots.length < 34; i++) {
    const a = 135 + r() * 205, b = 14 + r() * 190, h = 26 + ((a - 120) / 230) * 40 + r() * 10;
    if (spots.every(([x, y]) => Math.hypot(x - a, y - b) > 23)) spots.push([a, b, h]);
  }
  for (const [a, b, h] of spots.sort((p, q) => q[1] - q[0] - (p[1] - p[0]))) tree(g, a, b, h);
}
export const plates = [null, plate, keysPlate, piecesPlate, switchPlate, forestPlate] as const;
