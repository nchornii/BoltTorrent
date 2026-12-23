// The cover and what follows it. The program stands taken apart; scrolling puts it together, the bolt goes in, the sheet
// is lifted to face you and is the real window. The head of the bolt, seen from the front, lands on the first part that comes out of the window.
import { ISO, TOP, at, between, box, draw, el, line, proj, type Cam, type Drawn, type V2 } from '../../draw/iso';
import { HEAD, TIP, WIDE, drawBolt } from '../../draw/bolt';
import { D, SLOT, T, W, plates } from '../../draw/plates';
import { fill } from '../../app/lazy';
import { boxOf, drop, find, lift, type Box } from '../../app/part';
import { $, $$, Glide, clamp, ease, mover, narrow, run, still, unit, wake } from '../util';

const PW = 1682, PH = 1054, K = W / PW;
type Step = { view: string; part: string; pos: (w: number, h: number) => [number, number, number] };
/* pos: where the window stands (left, top, scale) in units of the sheet, in the space w by h that the text leaves free.
   part: what comes out of it, a CSS selector (app/part.ts). */
const foot: Step['pos'] = (w, h) => [w - 1722, Math.min(60, h - 1086), 1]; // its lower right corner
const steps: Step[] = [
  { view: 'tablo', part: '[data-tile=speed] .row.now', pos: () => [48, 60, 1] },
  { view: 'tablo', part: '[data-tile=queue] .a-readout', pos: (w) => [w / 2 - 835, 60, 1] },
  { view: 'tablo', part: '.a-details .a-pieces', pos: foot },
  { view: 'files', part: '.act .watch', pos: foot },
  { view: 'rss', part: '.rf-roll > :first-child .rf-title', pos: (w) => [w / 2 - 810, 0, 1] },
];
const FAR = 116, HOVER = (TIP - HEAD) * SLOT.k + 16; // between two plates, and the bolt above the first
const mix = (p: number, q: number, t: number) => p + (q - p) * t;

export function tour(root: HTMLElement) {
  const stage = $('.stage', root), view = $('.view', root), win = $('.tour-win', root), glass = $('.glass', root), col = $('.col', root), cut = $('.cut', root), hero = $('.hero', root), labels = $$<HTMLAnchorElement>('.part', root);
  const links = $$('.say a', root), notes = $$('.notes p', root), stops = $$('.stop', root);
  const pics = $$('.win', glass);
  const under = el('svg', { class: 'd', 'aria-hidden': 'true' }), over = el('svg', { class: 'd', 'aria-hidden': 'true' });
  $('.under', root).append(under); $('.over', root).append(over);
  const world = el('g', {}, under), top = el('g', {}, over);
  const axes = [el('path', { class: 'axis' }, world), el('path', { class: 'axis' }, world), el('path', { class: 'axis' }, world)];
  const parts: SVGGElement[] = [], stack: Drawn[] = [];
  for (let k = 5; k >= 1; k--) { const g = el('g', { class: 'plate', 'data-part': k }, world); plates[k]!(g); parts[k] = g; }
  const pile = el('g', { class: 'pile' }, world);
  for (let k = 5; k >= 1; k--) stack[k] = draw(pile, box(0, 0, -T, W, D, 0));
  const bolt = el('g', { class: 'bolt lemon', 'data-part': 6 }, top);
  win.dataset.part = '1';

  /* Where the parts are. The window must lie flat to be measured, and it must be drawn. */
  const picOf = (i: number) => pics.find((m) => m.dataset.view === steps[i].view)!, places: (ReturnType<typeof find> | undefined)[] = [];
  const place = (i: number) => {
    if (places[i]) return places[i];
    const was = win.style.transform; win.style.transform = 'none'; places[i] = find(picOf(i), steps[i].part) ?? undefined; win.style.transform = was;
    if (!places[i]) fill(picOf(i)).then(() => { if (!places[i] && place(i)) { now = -1; aim(); wake(); } }).catch(() => {});
    return places[i];
  };
  let head = { a: 0, b0: 0, b1: 0, k: 1 }, shown = -1;
  const parted = (i: number) => {
    if (i === shown) return; if (shown >= 0 && (i < 0 || picOf(i) !== picOf(shown))) drop(picOf(shown)); shown = -1;
    const at = i >= 0 && place(i); if (at) { shown = i; lift(picOf(i), steps[i].part, { at, view: [0, 0, PW, PH], wide: PW * gz.to, most: 1.22, veil: .44 }); }
  };

  let u = 1, vw = 0, vh = 0, lead = 0, len = 0, from = 0, start = 0, open = still.matches ? 1 : 0, now = -1, tight = false;
  let s0 = 1, O0: V2 = [0, 0], s1 = 1, O1: V2 = [0, 0];
  const p = new Glide(0, 14), gx = new Glide(0, 6.5), gy = new Glide(0, 6.5), gz = new Glide(1, 6.5);

  function layout() {
    places.length = 0; const [fx, fy, fw, fh]: Box = boxOf(place(0) ?? { x: 22, y: 96, w: 130, h: 53, r: 10 });
    head = { a: (fx + fw / 2) * K, b0: D - (fy + fh) * K, b1: D - fy * K, k: (fw * K) / WIDE };
    u = unit(); tight = narrow.matches; vw = document.documentElement.clientWidth; vh = stage.clientHeight;
    lead = vh * (still.matches ? 0.6 : 1.5); len = vh * 0.62;
    root.style.height = lead + len * (steps.length - 1) + vh * 1.25 + 'px';
    stops.forEach((s, i) => { s.style.top = lead + len * i + 2 + 'px'; });
    start = root.getBoundingClientRect().top + scrollY - parseFloat(getComputedStyle(stage).top || '0');
    from = tight ? 0 : col.offsetLeft + col.offsetWidth + 48 * u;
    cut.style.left = from + 'px';
    // the tower: on the right of the cover, on a phone below the words
    const above = HOVER + HEAD * SLOT.k + (SLOT.b1 - SLOT.a + (WIDE / 2) * SLOT.k) / 2; // from the left corner of the first plate up to the bolt's top
    const below = W * 0.5 + 4 * FAR + T, wide = (W + D) * ISO.a[0];
    if (tight) {
      const y0 = hero.offsetHeight + 14, room = vh - y0 - 16;
      s0 = Math.min(room / (above + below), (vw * 0.7) / wide);
      O0 = [vw - 16 - wide * s0, y0 + above * s0];
      s1 = (vw * 0.82) / wide; O1 = [(vw - wide * s1) / 2, vh * 0.42];
    } else {
      s0 = Math.min((vh - 34 * u) / (above + below), (vw * 0.36) / wide);
      O0 = [vw - 40 * u - 26 * u - wide * s0, 16 * u + above * s0];
      s1 = s0 * 1.3; O1 = [vw * 0.69 - (wide * s1) / 2, vh * 0.56 - ((W - D) * 0.5 * s1) / 2];
    }
    for (const a of labels) {
      const k = +a.dataset.part!;
      if (k === 6) { const [x, y] = proj([SLOT.a + 38 * SLOT.k, SLOT.b1, HOVER + HEAD * SLOT.k * 0.5]); a.style.left = O0[0] + x * s0 + 2 + 'px'; a.style.top = O0[1] + y * s0 + 'px'; } else { a.style.left = O0[0] - 7 * u + 'px'; a.style.top = O0[1] + (k - 1) * FAR * s0 + 'px'; }
    }
    stage.classList.add('laid');
  }
  /** Reads the scroll position and says where everything should be. The loop moves it there. */
  function aim() {
    const s = scrollY - start, i = clamp(Math.round((s - lead) / (len || 1)), 0, steps.length - 1), st = steps[i];
    p.to = clamp(s / lead);
    if (tight) {
      // the marked place in the middle of the upper half of the screen, the window never leaving a gap beside it
      const z = Math.max(0.62, (vw / PW) * 1.02), at = place(i), [mx, my, mw, mh] = at ? boxOf(at) : [PW * .25, PH * .25, PW * .5, PH * .5], H = vh * 0.54, zz = Math.min(z, (vw * 0.86) / mw);
      gz.to = Math.max(zz, H / PH); gx.to = clamp(vw / 2 - (mx + mw / 2) * gz.to, vw - PW * gz.to, 0); gy.to = clamp(H / 2 - (my + mh / 2) * gz.to, H - PH * gz.to, 0);
    } else { const [x, y, z] = st.pos((vw - from) / u, vh / u); gx.to = Math.round(from + x * u); gy.to = Math.round(y * u); gz.to = z * u; }
    if (i !== now) {
      now = i;
      pics.forEach((m) => m.classList.toggle('on', m.dataset.view === st.view));
      links.forEach((a, n) => { a.classList.toggle('lit', n === i); if (n === i) a.setAttribute('aria-current', 'step'); else a.removeAttribute('aria-current'); });
      notes.forEach((n, k) => n.classList.toggle('on', k === i));
    }
  }

  let drawn = '';
  function pose() {
    const q = p.v, shut = ease(clamp(q / 0.46)), turn = ease(clamp((q - 0.5) / 0.46)), t = open * (1 - shut), flat = q >= 1;
    // the plates close first, then the bolt drives home
    const gap = (T + 1) + (FAR - T - 1) * open * (1 - ease(clamp(q / 0.36))), lift = HOVER * open * (1 - ease(clamp((q - 0.2) / 0.26)) ** 1.6);
    const cam: Cam = turn ? between(ISO, TOP, turn) : ISO;
    let s: number, O: V2;
    const anchor = [head.a, (head.b0 + head.b1) / 2, 0] as [number, number, number];
    const s01 = mix(s0, s1, shut), O01: V2 = [mix(O0[0], O1[0], shut), mix(O0[1], O1[1], shut)];
    if (turn) {
      const end = gz.v / K, a0 = proj(anchor), a1: V2 = [gx.v + anchor[0] * end, gy.v + (D - anchor[1]) * end], now3 = proj(anchor, cam);
      s = s01 * (end / s01) ** turn;
      O = [mix(O01[0] + a0[0] * s01, a1[0], turn) - now3[0] * s, mix(O01[1] + a0[1] * s01, a1[1], turn) - now3[1] * s];
    } else { s = s01; O = O01; }

    under.style.display = over.style.display = flat ? 'none' : '';
    if (flat) win.style.transform = `matrix(${gz.v},0,0,${gz.v},${gx.v},${gy.v})`;
    else {
      const e = O[0] + cam.b[0] * D * s, f = O[1] + cam.b[1] * D * s, k = s * K;
      win.style.transform = `matrix(${cam.a[0] * k},${cam.a[1] * k},${-cam.b[0] * k},${-cam.b[1] * k},${e},${f})`;
      const m = `translate(${O[0].toFixed(2)} ${O[1].toFixed(2)}) scale(${s.toFixed(4)})`;
      world.setAttribute('transform', m); top.setAttribute('transform', m);
      const key = `${gap.toFixed(1)}|${turn.toFixed(4)}`;
      if (key !== drawn) {
        drawn = key;
        for (let k = 1; k <= 5; k++) { parts[k].style.display = turn ? 'none' : ''; if (!turn) at(parts[k], 0, 0, -(k - 1) * gap); }
        pile.style.display = turn ? '' : 'none';
        if (turn) for (let k = 1; k <= 5; k++) draw(null, box(0, 0, -T - (k - 1) * (T + 1), W, D, -(k - 1) * (T + 1), undefined, cam), '', stack[k]);
        const ends: [number, number][] = [[0, 0], [W, 0], [W, D]];
        axes.forEach((x, i) => { x.style.display = gap < T + 4 ? 'none' : ''; const [a, b] = ends[i]; let d = ''; for (let k = 0; k < 4; k++) d += line([[a, b, -k * gap - T], [a, b, -(k + 1) * gap]]); x.setAttribute('d', d); });
      }
      drawBolt(bolt, { a: mix(SLOT.a, head.a, turn), b0: mix(SLOT.b0, head.b0, turn), b1: mix(SLOT.b1, head.b1, turn), k: mix(SLOT.k, head.k, turn), z: lift, floor: 0, cam });
      bolt.style.opacity = String(1 - clamp((q - 0.955) / 0.045));
    }
    stage.style.setProperty('--labels', String(clamp((t - 0.8) / 0.17)));
    stage.classList.toggle('apart', q < 0.03 && open === 1);
    stage.classList.toggle('flat', flat);
    const h = 1 - clamp((q - (tight ? 0.04 : 0.5)) / (tight ? 0.14 : 0.1)); hero.style.opacity = String(h); hero.style.visibility = h ? 'visible' : 'hidden';
    const o = clamp((q - (tight ? 0.88 : 0.72)) / (tight ? 0.12 : 0.2));
    col.style.opacity = String(o); col.style.visibility = o ? 'visible' : 'hidden';
    if (tight) view.style.clipPath = q > 0.5 ? `inset(0 0 ${vh * 0.46 * clamp((q - 0.6) / 0.35)}px 0)` : 'none';
    else view.style.clipPath = q > 0.5 ? `inset(0 0 0 ${from * clamp((q - 0.6) / 0.36)}px)` : 'none';
    parted(q > 0.96 ? now : -1);
    cut.classList.toggle('on', q > 0.98 && !tight && gx.v < from - 1);
  }
  const frame = (dt: number) => { let busy = p.step(dt, 1e-4); for (const g of [gx, gy, gz]) busy = g.step(dt, 1e-2) || busy; pose(); return busy; };

  // point at a part: what lies over it turns to glass
  const only = (k?: string) => { if (k) stage.dataset.only = k; else delete stage.dataset.only; labels.forEach((l) => l.classList.toggle('on', l.dataset.part === k)); };
  const hrefs = Object.fromEntries(labels.map((l) => [l.dataset.part!, l.href]));
  for (const e of [...labels, ...parts.filter(Boolean), bolt, win] as (HTMLElement | SVGElement)[]) {
    const k = e.dataset.part!;
    e.addEventListener('pointerenter', () => { if (stage.classList.contains('apart')) only(k); });
    e.addEventListener('pointerleave', () => only());
    if (labels.includes(e as HTMLAnchorElement)) { e.addEventListener('focus', () => only(k)); e.addEventListener('blur', () => only()); } else e.addEventListener('click', () => { if (stage.classList.contains('apart')) location.href = hrefs[k]; });
  }

  mover(frame);
  const relay = () => { layout(); parted(-1); now = -1; aim(); [gx, gy, gz].forEach((g) => g.jump(g.to)); if (still.matches) p.jump(p.to); drawn = ''; pose(); wake(); };
  relay(); p.jump(p.to); pose();
  addEventListener('scroll', () => { aim(); wake(); }, { passive: true });
  addEventListener('resize', relay); document.fonts.ready.then(relay);
  if (p.v > 0.05) open = 1; else run(1200, (k) => { open = k; drawn = ''; pose(); });
  pose();
}
