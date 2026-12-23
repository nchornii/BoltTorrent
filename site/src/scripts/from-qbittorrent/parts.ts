// One torrent of the list, taken apart: a block for each line of the table beside it. The line you point at lifts its block.
import { box, draw, el, line, poly, proj } from '../../draw/iso';
import { Glide, mover, onScreen, wake } from '../util';

const A = 46, GAP = 9, B = 92, H = 30, UP = 58;
export function parts(root: HTMLElement, lines: HTMLElement[]) {
  const n = lines.length, w = n * (A + GAP) - GAP, [rx] = proj([w, B, 0]), [, ty] = proj([0, B, H + UP]), [, by] = proj([w, 0, 0]);
  const svg = el('svg', { class: 'd', viewBox: `-14 ${ty - 6} ${rx + 28} ${by - ty + 24}`, 'aria-hidden': 'true' });
  root.append(svg);
  el('path', { class: 'shade', d: poly([[5, -6, 0], [w + 6, -6, 0], [w + 6, B - 5, 0], [5, B - 5, 0]]) }, svg);
  const post = el('path', { class: 'axis' }, svg);
  let now = -1, touched = false;
  // the last block is the nearest one
  const all = lines.map((e, i) => {
    const a = i * (A + GAP), g = el('g', {}, svg), body = draw(g, box(a, 0, 0, a + A, B, H));
    g.addEventListener('pointerenter', () => lift(i));
    return { g, body, a, z: new Glide(0, 13), e };
  });
  mover((dt) => {
    let go = false;
    for (const o of all) { go = o.z.step(dt) || go; o.g.setAttribute('transform', `translate(0 ${(-o.z.v * UP).toFixed(2)})`); }
    const o = all[now], m = o ? o.a + A / 2 : 0;
    post.setAttribute('d', o && o.z.v > 0.05 ? line([[m, 0, 0], [m, 0, o.z.v * UP]]) : 'M0 0');
    return go;
  });
  function lift(i: number) {
    if (i === now) return;
    now = i; all.forEach((o, k) => { o.z.to = +(k === i); o.body.classList.toggle('lemon', k === i); o.e.classList.toggle('on', k === i); }); wake();
  }
  lines.forEach((e, i) => { e.addEventListener('pointerenter', () => { touched = true; lift(i); }); e.addEventListener('click', () => lift(i)); });
  onScreen(root, (v) => { if (v && !touched && now < 0) lift(0); }, '-15% 0px');
}
