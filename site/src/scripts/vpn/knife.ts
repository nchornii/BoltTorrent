// Three wires through one switch with three blades. The lever is the VPN's adapter. The fourth wire never meets it.
// What happens is what the program does: a socket tied to an adapter is dead the moment the adapter goes, and the
// program itself looks at the adapter once a second.
import { drawBolt } from '../../draw/bolt';
import { ISO, at, bar, box, draw, el, line, poly, proj, type Drawn, type P3, type Shape } from '../../draw/iso';
import { join, num, t, w } from '../../i18n/t';
import { $, narrow, onScreen, still } from '../util';

const POLES = [40, 112, 184], FREE = 332, SRC = -66, IN = 60, HINGE: [number, number] = [112, 36], LEN = 226, OUT = 404, OPEN = 0.98, GRIP = 0.17;
const STEP = 62, SPEED = 130, HALF = 7; // between two parcels, units a second, half a wire
type Pack = { b: number; g: Drawn; far: boolean };

export function knife(root: HTMLElement) {
  const fig = $('.kn-fig', root), button = $<HTMLButtonElement>('.kn-do', root), word = $('.kn-word', root), text = $('.kn-line', root), loud = $('.kn-loud', root);
  const counts = { via: $('.kn-via', root), free: $('.kn-free', root) }, marks = { via: $('.hl.via', root), none: $('.hl.none', root) };
  const near = narrow.matches, END = near ? 486 : 636, FREE_END = near ? 340 : 520;
  fig.replaceChildren();
  const svg = el('svg', { class: 'd', viewBox: near ? '-172 -374 862 650' : '-182 -472 1018 744', preserveAspectRatio: 'xMidYMid meet', role: 'group', 'aria-label': t('Three wires lead from BoltTorrent through one switch to trackers, peers and DNS. A fourth one, the regular network, goes past it.') }, fig);

  const flat = (a0: number, a1: number, b0: number, b1: number, z: number): P3[] => [[a0, b0, z], [a1, b0, z], [a1, b1, z], [a0, b1, z]];
  const wire = (parent: Element, a: number, b0: number, b1: number, z: number) => {
    el('path', { class: 'kn-wire', d: poly(flat(a - HALF, a + HALF, b0, b1, z)) }, parent);
    const on = el('path', { class: 'kn-on', d: 'M0 0' }, parent);
    el('path', { class: 'ln', d: line([[a - HALF, b0, z], [a - HALF, b1, z]]) + line([[a + HALF, b0, z], [a + HALF, b1, z]]) }, parent);
    return (from: number, to: number) => { const f = Math.max(from, b0), t = Math.min(to, b1); on.setAttribute('d', t > f ? poly(flat(a - HALF, a + HALF, f, t, z)) : 'M0 0'); };
  };
  const tag = (p: P3, name: string, dx: number, dy: number, end = false) => {
    const [x, y] = proj(p), g = el('g', {}, svg);
    el('path', { class: 'ln', d: `M${x} ${y}l${dx} ${dy}` }, g); el('text', { x: x + dx + (end ? -7 : 7), y: y + dy + (dy ? (dy > 0 ? 6 : near ? 20 : 9) : near ? 10 : 5), 'text-anchor': end ? 'end' : 'start' }, g).textContent = t(name);
  };
  const face = (b: number, d: P3[][], parent: Element = svg) => el('path', { class: 'ln', d: d.map((l) => line(l.map(([a, , z]) => [a, b, z]))).join('') }, parent);

  /* The far ends */
  const far = POLES.map((a) => wire(svg, a, OUT, END, 0));
  { // trackers: a rack; peers: three machines; DNS: a book of names
    const [t, p, d] = POLES, e = END;
    draw(svg, box(t - 23, e, 0, t + 23, e + 42, 104));
    face(e, [0, 1, 2, 3].flatMap((k) => [[[t - 17, 0, 14 + k * 24], [t + 17, 0, 14 + k * 24]], [[t - 17, 0, 24 + k * 24], [t + 6, 0, 24 + k * 24]]] as P3[][]));
    for (const [a, b, z] of [[p - 25, e + 26, 30], [p + 5, e + 26, 38], [p - 10, e, 26]] as P3[]) { draw(svg, box(a, b, 0, a + 21, b + 18, z)); face(b, [[[a + 4, 0, z - 5], [a + 17, 0, z - 5], [a + 17, 0, z - 17], [a + 4, 0, z - 17], [a + 4, 0, z - 5]]]); }
    draw(svg, box(d - 25, e, 0, d + 25, e + 42, 4)); draw(svg, box(d - 22, e + 2, 4, d + 21, e + 40, 19)); face(e + 2, [7, 10, 13, 16].map((z) => [[d - 21, 0, z], [d + 20, 0, z]] as P3[])); draw(svg, box(d - 25, e, 19, d + 25, e + 42, 23));
    tag([t - 23, e + 21, 92], w('Trackers'), -34, 0, true); tag([p + 6, e + 34, 38], w('Peers'), 0, -44); tag([d + 6, e + 30, 23], w('DNS'), 0, -44);
  }
  const layerFar = el('g', {}, svg);

  /* The switch */
  const sw = el('g', {}, svg);
  draw(sw, box(-8, IN, 0, 232, OUT, 14));
  for (const [a, b] of [[4, IN + 12], [220, IN + 12], [4, OUT - 12], [220, OUT - 12]]) { draw(sw, bar(a, b, 5.5, 14, 17)); el('path', { class: 'ln', d: line([[a - 3.5, b - 3.5, 17], [a + 3.5, b + 3.5, 17]]) }, sw); }
  const baseNear = POLES.map((a) => wire(sw, a, IN, HINGE[0] - 14, 14)), baseFar = POLES.map((a) => wire(sw, a, HINGE[0] + LEN + 8, OUT, 14));
  const shade = el('path', { class: 'shade' }, sw);
  const jaw = (a: number, b: number, z: number) => [box(a - 13, b - 14, 14, a - 6, b + 14, z), box(a + 6, b - 14, 14, a + 13, b + 14, z)];
  const poles = POLES.map((a) => {
    const [f0, f1] = jaw(a, HINGE[0] + LEN - 18, 58), [n0, n1] = jaw(a, HINGE[0], 54);
    draw(sw, f0); draw(sw, n0); const blade = draw(sw, box(0, 0, 0, 1, 1, 1)); draw(sw, f1); draw(sw, n1);
    return { a, blade };
  });
  const grip = el('g', { class: 'kn-grip', role: 'switch', tabindex: 0, 'aria-label': t('The VPN’s adapter'), 'aria-checked': 'false' }, sw), one = box(0, 0, 0, 1, 1, 1);
  const cross = draw(grip, one, 'dark'), post = draw(grip, one), knob = draw(grip, one, 'lemon'), hit = el('path', { class: 'kn-hit' }, grip);
  const name = el('g', {}, grip); el('path', { class: 'ln', d: 'M0 0l-20 -20' }, name); el('text', { x: -26, y: near ? -14 : -18, 'text-anchor': 'end' }, name).textContent = t('VPN adapter');

  /* The near ends: the wires from the program, the free one in front of all */
  const nearOn = POLES.map((a) => wire(svg, a, SRC, IN, 0)), layerNear = el('g', {}, svg);
  { const r = FREE, e = FREE_END; wire(svg, r, SRC, e, 0); draw(svg, box(r - 30, e, 0, r + 30, e + 36, 16)); face(e, [[[r - 22, 0, 8], [r - 10, 0, 8]], [[r - 4, 0, 8], [r + 2, 0, 8]]]); for (const a of [r - 22, r + 22]) draw(svg, bar(a, e + 27, 2.6, 16, 74, undefined, 12)); }
  tag([FREE + 30, FREE_END + 10, 4], w('Regular network'), 0, near ? 138 : 40, near);
  const layerFree = el('g', {}, svg);
  draw(svg, box(-26, SRC - 96, 0, 370, SRC, 46));
  const lamp = draw(svg, box(-8, SRC - 26, 46, 14, SRC - 12, 53)), bolt = el('g', { class: 'kn-bolt' }, svg);
  drawBolt(bolt, { a: 296, b0: -56, b1: -46, z: SRC - 27, k: 0.86, cam: { a: ISO.a, b: [0, 1], z: ISO.b } }); // it lies on the lid
  const slot = el('path', { class: 'ln' }); slot.setAttribute('d', line([[60, SRC - 96, 14], [340, SRC - 96, 14]])); svg.append(slot);
  tag([-10, SRC - 96, 12], 'BoltTorrent', 0, near ? 148 : 84);

  /* The lever */
  let theta = OPEN;
  const turned = (t: number) => { const c = Math.cos(t), s = Math.sin(t); return ([a, u, w]: P3): P3 => [a, HINGE[0] + u * c - w * s, HINGE[1] + u * s + w * c]; };
  const head = (t: number) => proj(turned(t)([POLES[1], LEN - 22, 92]));
  function pose(t: number) {
    theta = t; const turn = turned(t), mid = POLES[1], c = Math.cos(t);
    for (const { a, blade } of poles) draw(null, box(a - 4, -8, -11, a + 4, LEN, 11, turn), '', blade);
    draw(null, box(POLES[0] - 24, LEN - 36, 11, POLES[2] + 24, LEN - 8, 25, turn), '', cross);
    draw(null, bar(mid, LEN - 22, 6.5, 25, 58, turn), '', post); draw(null, bar(mid, LEN - 22, 15, 58, 118, turn, 28, 17), '', knob);
    hit.setAttribute('d', poly(([[POLES[0] - 30, LEN - 22, 8], [POLES[2] + 30, LEN - 22, 8], [mid + 40, LEN - 22, 130], [mid - 40, LEN - 22, 130]] as P3[]).map(turn)));
    const tip = (u: number) => HINGE[0] + u * c, far = Math.min(OUT - 2, tip(LEN)), n = tip(LEN - 36) - 11 * Math.sin(t), m = Math.min(OUT - 2, tip(LEN - 8) - 11 * Math.sin(t));
    shade.setAttribute('d', t < 0.02 ? 'M0 0' : POLES.map((a) => poly(flat(a - 4, a + 4, HINGE[0], far, 14.2))).join('') + poly(flat(POLES[0] - 24, POLES[2] + 24, n, m, 14.2)));
    const [x, y] = proj(turn([mid - 4, LEN - 22, 118])); name.setAttribute('transform', `translate(${x} ${y})`);
  }

  /* What goes along the wires */
  let there = false, session = false, begun = false, clock = 0, via = 0, free = 0, shown = 0;
  let headAt = SRC, tail = SRC, left = OUT; // the lemon goes from the program outwards; what is already past the switch leaves
  const shape: Shape = box(-9, -9, 0, 9, 9, 13), make = (layer: Element, cls: string): Drawn => draw(layer, shape, cls);
  const spare: Drawn[] = [], wires: Pack[][] = POLES.map(() => []), wait = [0, 0.4, 0.75];
  const stream: Drawn[] = Array.from({ length: Math.ceil((FREE_END - SRC - 10) / STEP) }, () => make(layerFree, '')); let flow = 20;
  const pack = (b: number): Pack => { const g = spare.pop() ?? make(layerNear, 'dark'); g.style.display = ''; layerNear.append(g); return { b, g, far: false }; };
  const drop = (list: Pack[], p: Pack) => { p.g.style.display = 'none'; spare.push(p.g); list.splice(list.indexOf(p), 1); };

  function lights() {
    POLES.forEach((_, k) => { nearOn[k](tail, headAt); baseNear[k](tail, headAt); const to = there && session ? headAt : left < END ? END : 0, from = there && session ? OUT - 80 : left; baseFar[k](from, to); far[k](from, to); });
    const on = there && session && headAt > HINGE[0] + 40; for (const { blade } of poles) blade.classList.toggle('lemon', on);
  }
  function put() {
    wires.forEach((list, k) => { for (const p of list) { const hidden = p.b > IN - 10 && p.b < OUT + 10; p.g.style.display = hidden ? 'none' : ''; if (!hidden) { if (p.b > OUT && !p.far) { p.far = true; layerFar.append(p.g); } at(p.g, POLES[k], p.b); } } });
    const span = stream.length * STEP; stream.forEach((g, i) => { const b = SRC + ((((i * STEP - flow) % span) + span) % span); g.style.display = b < SRC + 9 || b > FREE_END - 9 ? 'none' : ''; at(g, FREE, b); });
  }
  function move(dt: number) {
    if (!begun) return false;
    // once a second it looks at the adapter
    const before = Math.floor(clock); clock += dt; if (Math.floor(clock) > before) look();
    lamp.classList.toggle('lemon', clock % 1 < 0.16);
    if (session) headAt = there || headAt < IN ? Math.min(END, headAt + 620 * dt) : Math.min(headAt, IN); else headAt = Math.max(SRC, Math.min(headAt, IN) - 520 * dt);
    if (!there || !session) left = Math.min(END, left + 620 * dt);
    wires.forEach((list, k) => {
      if (session && headAt > SRC + 30) { wait[k] -= dt; if (wait[k] <= 0 && !(list[list.length - 1]?.b < SRC + 34)) { list.push(pack(SRC + 9)); wait[k] = STEP / SPEED; } }
      for (const p of [...list]) {
        if (p.b >= OUT - 10) { p.b += (session && there ? SPEED : 300) * dt; if (p.b > END - 9) drop(list, p); }
        else if (!session) { p.b -= 420 * dt; if (p.b < SRC + 9) drop(list, p); }
        else if (there) { p.b += SPEED * (p.b > IN - 10 ? 2.2 : 1) * dt; if (p.b >= OUT - 10) via++; }
        else if (p.b > IN - 10) drop(list, p); // it was under the blade
        else { const i = list.indexOf(p), stop = IN - 12 - 19 * i; if (p.b < stop) p.b = Math.min(stop, p.b + SPEED * dt); }
      }
    });
    const was = Math.floor(flow / STEP); flow += SPEED * dt; if (Math.floor(flow / STEP) > was) free++;
    if (via + free !== shown) { shown = via + free; counts.via.textContent = num(via); counts.free.textContent = num(free); }
    lights(); put(); return true;
  }
  function look() {
    if (there === session) return;
    session = there;
    if (session) { left = OUT; wait[0] = 0; wait[1] = 0.22; wait[2] = 0.44; }
    word.dataset.on = String(session); word.querySelectorAll('span').forEach((s, i) => s.setAttribute('aria-hidden', String((i === 0) !== session)));
    marks.via.classList.toggle('lit', session); marks.none.classList.toggle('lit', !session);
    tell(session ? t('The adapter is there, so your files go out. Through it, and through nothing else.') : t('Stopped, and no tracker is told anything. It goes on by itself when the adapter is back.'), session ? t('Seeding.') : t('Stopped.'));
  }
  function tell(words: string, first = '') { text.textContent = words; loud.textContent = join(first, words); }
  /** The adapter comes or goes: the blades touch the jaws or they do not. */
  function adapter(on: boolean) {
    if (on === there) return;
    there = on; grip.setAttribute('aria-checked', String(on)); button.textContent = on ? t('Turn the VPN off') : t('Turn the VPN on');
    if (!begun) { begun = true; clock = 0.35; }
    if (!on) { left = OUT; if (session) tell(t('The adapter is gone. From this moment nothing gets out.')); }
    else if (!session) tell(t('The adapter is back. BoltTorrent looks at it once a second.'));
    lights(); go();
    if (still.matches) { session = !on; look(); headAt = on ? END : SRC; if (!on) left = END; wires.forEach((l) => [...l].forEach((p) => drop(l, p))); if (on) wires.forEach((l, k) => { via += 4; for (let b = END - 30 - k * 20; b > SRC + 20; b -= STEP) l.unshift(pack(b)); }); free += 12; counts.via.textContent = num(via); counts.free.textContent = num(free); lights(); put(); }
  }

  /* The swing. Closing falls: slow, then fast, then the jaws stop it. Opening has to pull the blades out first. */
  let swing = 0;
  function throwTo(on: boolean) {
    cancelAnimationFrame(swing); const from = theta, t0 = performance.now();
    if (still.matches) { pose(on ? 0 : OPEN); adapter(on); return; }
    const fall = 150 + 240 * Math.sqrt(from / OPEN), pull = from < GRIP ? 130 : 0, fly = 330;
    const step = (now: number) => {
      const t = Math.max(0, now - t0); let next = true;
      if (on) {
        if (t < fall) pose(from * (1 - (t / fall) ** 2.4)); else { adapter(true); const u = (t - fall) / 150; if (u < 1) pose(0.034 * Math.sin(Math.PI * u) * (1 - u)); else { pose(0); next = false; } }
      } else if (t < pull) pose(from + (0.07 - Math.min(from, 0.07)) * (t / pull) ** 2);
      else {
        adapter(false); const u = Math.min(1, (t - pull) / fly), start = pull ? Math.max(from, 0.07) : from, back = 1.9;
        pose(start + (OPEN - start) * (1 + (back + 1) * (u - 1) ** 3 + back * (u - 1) ** 2)); if (u >= 1) next = false;
      }
      if (next) swing = requestAnimationFrame(step);
    };
    swing = requestAnimationFrame(step);
  }
  button.addEventListener('click', () => throwTo(!there));
  grip.addEventListener('keydown', (e) => { const on = e.key === 'ArrowDown' ? true : e.key === 'ArrowUp' ? false : e.key === 'Enter' || e.key === ' ' ? !there : null; if (on === null) return; e.preventDefault(); if (on !== there) throwTo(on); });
  grip.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    e.preventDefault(); grip.setPointerCapture(e.pointerId); cancelAnimationFrame(swing); grip.classList.add('held');
    const m = svg.getScreenCTM()!, spot = (v: PointerEvent) => [(v.clientX - m.e) / m.a, (v.clientY - m.f) / m.d], [x0, y0] = spot(e), [hx, hy] = head(theta), was = there, x1 = e.clientX, y1 = e.clientY; let moved = false, caught = theta < 0.03;
    const go = (v: PointerEvent) => {
      if (Math.hypot(v.clientX - x1, v.clientY - y1) > 4) moved = true; if (!moved) return;
      const [x, y] = spot(v), px = hx + x - x0, py = hy + y - y0; let best = 0, near = 1e9; // the place on its way that is nearest to the hand
      for (let k = 0; k <= 60; k++) { const t = (k / 60) * OPEN, [qx, qy] = head(t), d = (qx - px) ** 2 + (qy - py) ** 2; if (d < near) { near = d; best = t; } }
      if (caught && best < GRIP) best *= 0.3; else if (caught) caught = false; // the jaws hold on, then let go
      if (!caught && best < 0.05) { best = 0; caught = true; }
      pose(best); adapter(caught);
    };
    const end = () => { grip.classList.remove('held'); grip.removeEventListener('pointermove', go); grip.removeEventListener('pointerup', end); grip.removeEventListener('pointercancel', end); throwTo(!moved ? !was : caught || theta < OPEN * (was ? 0.3 : 0.72)); };
    grip.addEventListener('pointermove', go); grip.addEventListener('pointerup', end); grip.addEventListener('pointercancel', end);
  });

  /* It runs once the visitor has thrown it, and only on the screen. */
  let raf = 0, last = 0, seen = false;
  const frame = (t: number) => { raf = 0; const dt = Math.min(0.05, (t - last) / 1000); last = t; if (move(dt)) go(); };
  function go() { if (!raf && seen && begun && !still.matches) { if (performance.now() - last > 100) last = performance.now(); raf = requestAnimationFrame(frame); } }
  onScreen(fig, (v) => { seen = v; if (v) go(); else { cancelAnimationFrame(raf); raf = 0; } });
  left = END; pose(OPEN); lights(); put();
}
