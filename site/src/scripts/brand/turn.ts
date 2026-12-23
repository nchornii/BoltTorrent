// The bolt on its sheet. Seen from the front it is the logo with its measures; turned, it is a solid 20 units thick.
import { el, type V2 } from '../../draw/iso';
import { HEAD, SHANK, solid } from '../../draw/brand';
import { num, t } from '../../i18n/t';
import { $, $$, Glide, clamp, mover, narrow, run, still, unit, wake } from '../util';

const RAD = Math.PI / 180, THICK = 20, ISO: V2 = [45, 35.264];
const views: Record<string, V2> = { front: [0, 0], above: [0, 90], solid: ISO };
const [x0, x1, y0, y1, cut] = HEAD, [top, a, w, m1, m2, step, tipY, lean] = SHANK;
const left = a - lean * (m2 - top), right = a + w - lean * (m1 - top), tip = left + step - lean * (tipY - m2);
const say = {
  front: () => t('This is the logo. It is flat. The depth is something this page adds, so that you can walk round it.'),
  above: () => t('From above it is a bolt like any other. The lightning hides under the head.'),
  solid: () => t('The same view as in every other drawing here. This is how it stands on the cover.'),
  behind: () => t('From behind it is the wrong way round. Nobody else will ever look at it from here.'),
  below: () => t('The underside. It is as tidy as the rest.'),
  side: () => t('Edge on, 20 thick. The logo itself has no edge.'),
  free: () => t('Let go near the front, the top or the corner view, and it settles there.'),
};

export function turn(root: HTMLElement) {
  const fig = $('.b-fig', root), words = $('.b-desk', root), note = $('#turn-say', root), seen = $('#turn-at', root), radios = $$<HTMLInputElement>('input', root);
  const svg = el('svg', { class: 'd', tabindex: 0, role: 'slider', 'aria-label': t('The bolt. Turn it with the arrow keys'), 'aria-valuemin': -180, 'aria-valuemax': 180, 'aria-valuenow': 0 });
  const plan = el('g', { class: 'b-plan-lines' }, svg), body = el('g', { class: 'lemon b-solid' }, svg), front = el('g', { class: 'b-dims' }, svg), above = el('g', { class: 'b-dims' }, svg);
  fig.replaceChildren(svg);
  const yaw = new Glide(0, 10), pitch = new Glide(0, 10);
  let k = 7, cx = 0, cy = 0, u = 1, small = false;

  /* Lines of measure, in units of the field; o moves a text by pixels. */
  const P = (x: number, y: number): V2 => [cx + (x - 50) * k, cy + (y - 50) * k];
  const n1 = (v: number) => v.toFixed(1), M = (...ps: V2[]) => 'M' + ps.map(([x, y]) => `${n1(x)} ${n1(y)}`).join('L');
  const head = ([x, y]: V2, dx: number, dy: number) => { const l = 10 * u, h = 3 * u; return `M${n1(x)} ${n1(y)}L${n1(x - dx * l - dy * h)} ${n1(y - dy * l + dx * h)}L${n1(x - dx * l + dy * h)} ${n1(y - dy * l - dx * h)}Z`; };
  const put = (g: Element, d: string, cls = 'm') => el('path', { d, class: cls }, g);
  const word = (g: Element, [x, y]: V2, t: string, anchor = 'middle', cls = '') => { el('text', { x: n1(x), y: n1(y), 'text-anchor': anchor, class: cls }, g).textContent = t; };
  function between(g: Element, p: V2, q: V2, t: string, o: { from?: [V2, V2]; at?: V2; anchor?: string; cls?: string } = {}) {
    const d = Math.hypot(q[0] - p[0], q[1] - p[1]), dx = (q[0] - p[0]) / d, dy = (q[1] - p[1]) / d, cls = o.cls ?? '';
    put(g, M(p, q), 'm ' + cls); put(g, head(q, dx, dy) + head(p, -dx, -dy), 'tipped ' + cls);
    if (o.from) put(g, M(o.from[0], p) + M(o.from[1], q), 'ext');
    const [ox, oy] = o.at ?? (dx ? [0, -8] : [10, 5]);
    word(g, [(p[0] + q[0]) / 2 + ox * u, (p[1] + q[1]) / 2 + oy * u], t, o.anchor ?? (dx ? 'middle' : 'start'), cls);
  }
  const arc = (g: Element, [x, y]: V2, r: number, from: number, to: number, cls = '') => {
    const c = r * k, at = (d: number): V2 => { const [px, py] = P(x, y); return [px + c * Math.cos(d * RAD), py + c * Math.sin(d * RAD)]; }, p = at(from), q = at(to), ca = Math.min(6, Math.abs(to - from) / 3) * Math.sign(to - from);
    const ta = (d: number, way: number): V2 => [-Math.sin((d + ca * 0) * RAD) * way, Math.cos(d * RAD) * way], s = Math.sign(to - from);
    put(g, `M${n1(p[0])} ${n1(p[1])}A${n1(c)} ${n1(c)} 0 0 ${s > 0 ? 1 : 0} ${n1(q[0])} ${n1(q[1])}`, 'm ' + cls);
    put(g, head(q, ...ta(to, s)) + head(p, ...ta(from, -s)), 'tipped ' + cls);
  };

  function dims() {
    plan.replaceChildren(); front.replaceChildren(); above.replaceChildren();
    const f = 100 * k, [fx, fy] = P(0, 0), t = 6 * u;
    put(plan, `M${n1(fx)} ${n1(fy)}h${n1(f)}v${n1(f)}h${n1(-f)}z`, 'field');
    put(plan, Array.from({ length: 9 }, (_, i) => { const c = (i + 1) * 10 * k, l = i === 4 ? t * 1.8 : t; return `M${n1(fx + c)} ${n1(fy)}v${n1(l)}M${n1(fx + c)} ${n1(fy + f)}v${n1(-l)}M${n1(fx)} ${n1(fy + c)}h${n1(l)}M${n1(fx + f)} ${n1(fy + c)}h${n1(-l)}`; }).join(''), 'ticks');
    put(plan, M(P(50, -5), P(50, 104)), 'axis');
    // the edges run on until they meet: there the numbers are counted from
    if (!small) put(front, M(P(left + 0.3 * 9, m2 - 9), P(left - 0.3 * 5, m2 + 5)) + M(P(tip - 0.3 * 3, tipY + 3), P(tip + 0.3 * 8, tipY - 8)) + M(P(tip - 5 * 1.139, tipY + 5), P(tip + 9, tipY - 7.9)), 'ext');

    // across the top: the head and its cut corner
    const y76 = small ? -4 : -6.4;
    between(front, P(x0, y76), P(x1, y76), num(x1 - x0), { from: [P(x0, y0 + cut), P(x1, y0 + cut)] });
    if (!small) between(front, P(x1 - cut, -1.4), P(x1, -1.4), `${num(8.5)} × 45°`, { from: [P(x1 - cut, y0), P(x1, -1.4)], at: [38, 5], anchor: 'start' });
    // down the right side: the levels
    const cx1 = small ? 103 : 104.5, start: [number, number][] = [[y0, x1 - cut], [y1, x1], [top, a + w], [m1, right + step], [m2, 64.6], [tipY, tip]];
    start.forEach(([y, x], i) => { put(front, M(P(x + 1, y), P(cx1 + 1.4, y)), 'ext'); if (i) between(front, P(cx1, start[i - 1][0]), P(cx1, y), num(+(y - start[i - 1][0]).toFixed(1))); });
    // the whole height on the left
    between(front, P(small ? -3 : -4.5, y0), P(small ? -3 : -4.5, tipY), num(tipY - y0), { from: [P(x0 + cut - 1, y0), P(tip - 1, tipY)], at: small ? [8, 5] : [-10, 5], anchor: small ? 'start' : 'end' });
    if (small) return;
    // on the lightning
    between(front, P(a, top + 6), P(a + w, top + 6), num(w), { cls: 'on' });
    between(front, P(right, m1 - 4.5), P(right + step, m1 - 4.5), num(step), { from: [P(right, m1), P(right + step, m1)] });
    between(front, P(left, m2 + 5), P(left + step, m2 + 5), num(step), { from: [P(left, m2), P(left + step, m2)], at: [0, 20] });
    put(front, M(P(tip, tipY), P(tip, tipY - 23)), 'ext'); arc(front, [tip, tipY], 19, -90, -90 + Math.atan(lean) / RAD);
    word(front, [P(tip, 0)[0] - 8 * u, P(0, tipY - 17.5)[1]], `${num(16.7)}°`, 'end');
    const long = Math.atan2(tipY - m1, right + step - tip) / RAD;
    arc(front, [tip, tipY], 27, 0, -long); word(front, [P(tip + 27.6, 0)[0], P(0, tipY - 9.5)[1]], `${num(long, 1)}°`, 'start');
    arc(front, [tip, tipY], 24, -long, -90 + Math.atan(lean) / RAD, 'on'); word(front, P(tip + 16, tipY - 24), `${(90 - Math.atan(lean) / RAD - long).toFixed(0)}°`, 'middle', 'on');

    // from above: the head alone, the lightning in hidden lines
    const h = THICK / 2, Q = (x: number, b: number) => P(x, 50 + b);
    between(above, Q(x0, -h - 5), Q(x1, -h - 5), num(x1 - x0), { from: [Q(x0, -h), Q(x1, -h)] });
    between(above, Q(x1 + 5, -h), Q(x1 + 5, h), `${THICK}`, { from: [Q(x1, -h), Q(x1, h)] });
    put(above, M(Q(left, -h), Q(left, h)) + M(Q(right + step, -h), Q(right + step, h)) + M(Q(tip, -h), Q(tip, h)), 'hid');
    between(above, Q(left, h + 5), Q(right + step, h + 5), num(right + step - left, 1), { from: [Q(left, h), Q(right + step, h)], at: [0, 21] });
  }

  function layout() {
    u = Math.max(unit(), 0.93); small = narrow.matches;
    const W = fig.clientWidth, H = fig.clientHeight, m = parseFloat(getComputedStyle(root).getPropertyValue('--m')) * 16 * unit();
    if (small) { k = Math.min((W - 74) / 107, (H - 40) / 104); cx = 34 + 54 * k; cy = 24 + 54 * k; } else {
      const from = words.offsetLeft + words.offsetWidth + 20 * u, to = W - m - 40 * u;
      k = Math.min((H - 134 * u) / 100, (to - from) / 111); cx = to - 54.5 * k; cy = 82 * u + 50 * k + (H - 134 * u - 100 * k) / 2;
    }
    dims(); drawn = '';
  }
  let drawn = '', word0 = '';
  const near = (p: V2) => { const d = (((yaw.v - p[0]) % 360) + 540) % 360 - 180; return Math.hypot(p[1] === 90 ? d * 0.4 : d, pitch.v - p[1]); };
  function pose() {
    const key = `${yaw.v.toFixed(2)}|${pitch.v.toFixed(2)}`; if (key === drawn) return; drawn = key;
    solid(body, yaw.v * RAD, pitch.v * RAD, THICK);
    body.setAttribute('transform', `translate(${n1(cx)} ${n1(cy)}) scale(${k.toFixed(3)})`);
    const f = clamp(1 - near(views.front) / 9), over = clamp(1 - near(views.above) / 9), y = (((yaw.v % 360) + 540) % 360) - 180;
    front.style.opacity = String(f); plan.style.opacity = String(0.25 + 0.75 * f); above.style.opacity = String(over);
    front.style.display = f ? '' : 'none'; above.style.display = over ? '' : 'none';
    const at = near(views.front) < 1 ? 'front' : near(views.above) < 1 ? 'above' : near(ISO) < 1 ? 'solid' : pitch.v < -8 ? 'below' : Math.abs(y) > 95 ? 'behind' : Math.abs(Math.abs(y) - 90) < 6 && pitch.v < 20 ? 'side' : 'free';
    const how = { turn: Math.round(Math.abs(y)), tilt: Math.round(Math.abs(pitch.v)) };
    const where = at === 'front' ? t('from the front') : at === 'above' ? t('from above') : pitch.v < 0 ? t('turned {turn}°, from {tilt}° below', how) : t('turned {turn}°, from {tilt}° above', how);
    seen.textContent = where; svg.setAttribute('aria-valuenow', String(Math.round(y))); svg.setAttribute('aria-valuetext', where);
    if (at !== word0) { word0 = at; radios.forEach((r) => { r.checked = r.value === at; }); clearTimeout(late); late = window.setTimeout(() => { note.textContent = say[at](); }, still.matches ? 0 : 420); }
  }
  let late = 0, stop = () => {};
  mover((dt) => { const p = yaw.step(dt, 0.01), q = pitch.step(dt, 0.01); if (p || q || !still.matches) pose(); return p || q; });
  const go = (v: V2) => { stop(); yaw.to = v[0] + 360 * Math.round((yaw.v - v[0]) / 360); pitch.to = v[1]; wake(); if (still.matches) { yaw.jump(yaw.to); pitch.jump(pitch.to); pose(); } };
  const settle = () => { const v = Object.values(views).find((p) => near(p) < 13); if (v) go(v); };
  radios.forEach((r) => r.addEventListener('change', () => go(views[r.value])));

  svg.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    stop(); svg.setPointerCapture(e.pointerId); svg.classList.add('held');
    const ax = e.clientX, ay = e.clientY, from: V2 = [yaw.v, pitch.v], touch = e.pointerType === 'touch', per = 220 / Math.min(700, innerWidth);
    const move = (v: PointerEvent) => { yaw.jump(from[0] - (v.clientX - ax) * per); if (!touch) pitch.jump(clamp(from[1] + (v.clientY - ay) * per, -60, 90)); pose(); };
    const end = () => { svg.classList.remove('held'); svg.removeEventListener('pointermove', move); svg.removeEventListener('pointerup', end); svg.removeEventListener('pointercancel', end); settle(); };
    svg.addEventListener('pointermove', move); svg.addEventListener('pointerup', end); svg.addEventListener('pointercancel', end);
  });
  svg.addEventListener('keydown', (e) => {
    const d = ({ ArrowLeft: [15, 0], ArrowRight: [-15, 0], ArrowUp: [0, -15], ArrowDown: [0, 15] } as Record<string, V2>)[e.key];
    if (e.key === 'Home') go(views.front); else if (!d) return; else { stop(); yaw.to = Math.round((yaw.to + d[0]) / 15) * 15; pitch.to = clamp(Math.round((pitch.to + d[1]) / 15) * 15, -60, 90); if (still.matches) { yaw.jump(yaw.to); pitch.jump(pitch.to); pose(); } wake(); }
    e.preventDefault();
  });

  layout();
  // it arrives as it stands on the cover, and turns to face you
  if (!still.matches && scrollY < 40) { yaw.jump(ISO[0]); pitch.jump(ISO[1]); pose(); let live = true; const t = setTimeout(() => { const s = run(950, (q) => { yaw.jump(ISO[0] * (1 - q)); pitch.jump(ISO[1] * (1 - q)); pose(); }); stop = () => { live = false; s(); }; }, 450); stop = () => { if (live) clearTimeout(t); }; }
  pose();
  const again = () => { layout(); pose(); };
  addEventListener('resize', again); document.fonts.ready.then(again);
}
