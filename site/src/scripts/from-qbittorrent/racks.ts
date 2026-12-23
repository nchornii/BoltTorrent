// Two racks of strips on one line. A strip on the left is a torrent of qBittorrent's; its copy slides out of its end and into the
// same place on the right. The left one is never moved: it is only read.
import { ISO, box, draw, el, line, poly, proj } from '../../draw/iso';
import { Glide, clamp, mover, narrow, onScreen, unit, wake } from '../util';
import { dot, join, num, t } from '../../i18n/t';
import type { Row } from '../../data/from-qbittorrent';

const C = ISO.a[0], S = 0.5, face = `${C} ${S} 0 1`, floor = `${C} ${S} ${-C} ${S}`;
type Thing = 'sent' | 'folder' | 'trackers' | 'category' | 'tags' | 'limits';
type Label = { g: SVGGElement; name: SVGTextElement; value: SVGTextElement; block: SVGRectElement };

export function racks(root: HTMLElement, rows: Row[], on: (what: 'moved' | 'here' | 'landed', row: Row) => void) {
  const svg = el('svg', { class: 'd fq-svg', role: 'group', 'aria-label': t('Two lists. A row of qBittorrent’s, on the left, can be brought over to BoltTorrent’s, on the right') });
  root.append(svg);
  const n = rows.length, defs = el('defs', {}, svg), g = el('g', {}, svg);
  let L = 400, G = 112, D = 24, H = 36, F = 18, k = 1, P = 10, X = 0, Y = 0, thing: Thing = 'sent', running = false;
  const plinth = (cls: string) => draw(g, box(0, 0, 0, 1, 1, 1), cls);
  const words = (parent: Element): Label => { const t = el('g', { class: 'fq-face' }, parent); const name = el('text', {}, t); t.append(' '); return { g: t, name, block: el('rect', {}, t), value: el('text', { 'text-anchor': 'end', class: 'v' }, t) }; };

  // from the back to the front, so that a nearer row covers a farther one
  const all = rows.map((row, i) => {
    const z = n - 1 - i; // the first row of the list stands highest, at the back
    const step = [plinth('dark'), plinth('dark')];
    const axis = el('path', { class: 'axis' }, g), sock = el('path', { class: 'fq-sock' }, g);
    const left = el('g', { class: 'fq-row', tabindex: 0, role: 'button', style: `--i:${i}` }, g);
    const body = draw(left, box(0, 0, 0, 1, 1, 1)), text = words(left);
    const copy = el('g', { class: 'fq-copy', style: `--i:${i}` }, g), cBody = draw(copy, box(0, 0, 0, 1, 1, 1), 'lemon'), clip = el('clipPath', { id: `fq-clip-${i}` }, defs), hole = el('rect', { y: -4 }, clip), inner = el('g', { 'clip-path': `url(#fq-clip-${i})` }, copy), cText = words(inner);
    return { row, z, step, axis, sock, left, body, text, copy, cBody, hole, inner, cText, s: new Glide(0, 9), over: false, landed: false, stopped: false, sent: row.sent, wait: 0 };
  });
  type R = (typeof all)[number];
  const names = ['qBittorrent', 'BoltTorrent'].map((t) => { const e = el('text', { class: 'fq-name' }, g); e.textContent = t; return e; });

  const value = (r: R, sent: number) => (thing === 'sent' ? (narrow.matches ? num(sent / r.row.size, 2) : t('{sent} GB, {ratio}', { sent: num(sent, 2), ratio: num(sent / r.row.size, 2) })) : t(r.row[thing]));
  function write(t: Label, r: R, sent: number) {
    t.name.textContent = r.row.name; t.value.textContent = value(r, sent);
    const w = t.value.getComputedTextLength(), e = 14, p = 7;
    for (const x of [t.name, t.value]) x.setAttribute('style', `font-size:${F}px`);
    t.name.setAttribute('x', '14'); t.name.setAttribute('y', String(H * 0.5 + F * 0.34));
    t.value.setAttribute('x', String(L - e - p)); t.value.setAttribute('y', String(H * 0.5 + F * 0.34));
    const bh = F * 1.42; t.block.setAttribute('x', String(L - e - p * 2 - w)); t.block.setAttribute('y', String((H - bh) / 2)); t.block.setAttribute('width', String(w + p * 2)); t.block.setAttribute('height', String(bh));
  }
  /** What a screen reader says of a row: its words on the strip, and what can be done. */
  const tell = (r: R) => r.left.setAttribute('aria-label', join(dot(`${r.row.name} ${value(r, r.row.sent)}`), r.over ? t('It came over') : t('Bring it over')));
  const shape = (a0: number, a1: number, z: number) => box(a0, z * D, P + z * H, a1, (z + 1) * D, P + (z + 1) * H);
  const faceAt = (a: number, z: number) => { const [x, y] = proj([a, z * D, P + (z + 1) * H]); return `matrix(${face} ${x.toFixed(2)} ${y.toFixed(2)})`; };
  function put(r: R) {
    const far = L + G, a = r.s.v * far, from = Math.max(L, a), seen = a > 0.5;
    r.copy.style.display = seen ? '' : 'none'; if (!seen) return;
    draw(null, shape(from, a + L, r.z), '', r.cBody);
    r.cText.g.setAttribute('transform', faceAt(a, r.z));
    // the clip is measured on the sheet of the face, so it moves with the text
    r.hole.setAttribute('transform', faceAt(a, r.z)); r.hole.setAttribute('x', String(Math.max(0, L - a))); r.hole.setAttribute('width', String(Math.min(L, a))); r.hole.setAttribute('height', String(H + 8));
  }
  function lay() {
    const b = root.getBoundingClientRect(), u = unit(), W = b.width, HH = b.height, small = narrow.matches;
    [L, G, D, H, F, P] = small ? [236, 34, 13, 34, 20, 8] : [404, 108, 24, 36, 18, 10];
    const w = (2 * L + G + n * D) * C, h = (2 * L + G) * S + n * (D * S + H) + P + (small ? 18 : 30), m = small ? 16 : 40 * u;
    const free = root.parentElement!.querySelector('.fq-things')!.getBoundingClientRect().left - b.left - 16 * u - m; // the list of things stands to the right of the racks
    k = small ? (W - 2 * m) / w : Math.min(u, (HH - 40 * u) / h, free / w);
    X = m; Y = (small ? 8 : Math.max(12 * u, (HH - h * k) / 2)) + (n * (D * S + H) + P) * k;
    svg.setAttribute('viewBox', `0 0 ${W} ${HH}`); g.setAttribute('transform', `translate(${X.toFixed(1)} ${Y.toFixed(1)}) scale(${k.toFixed(4)})`);
    const far = L + G;
    for (const r of all) {
      const b0 = r.z * D, z0 = P + r.z * H;
      [0, far].forEach((a, j) => draw(null, box(a, b0, 0, a + L, b0 + D, z0), '', r.step[j]));
      draw(null, shape(0, L, r.z), '', r.body); r.text.g.setAttribute('transform', faceAt(0, r.z));
      r.axis.setAttribute('d', line([[L, b0 + D / 2, z0 + H / 2], [far, b0 + D / 2, z0 + H / 2]]));
      const i = 3; r.sock.setAttribute('d', poly([[far + i, b0 + i, z0], [far + L - i, b0 + i, z0], [far + L - i, b0 + D - i, z0], [far + i, b0 + D - i, z0]]));
      write(r.text, r, r.row.sent); write(r.cText, r, r.sent); tell(r); put(r);
    }
    names.forEach((e, j) => { const size = small ? 30 : 38, [x, y] = proj([j * far + size * 0.86, -size * 0.92, 0]); e.setAttribute('transform', `matrix(${floor} ${x.toFixed(1)} ${y.toFixed(1)})`); e.setAttribute('style', `font-size:${size}px`); });
  }

  mover((dt) => {
    let busy = false;
    for (const r of all) {
      if (r.wait > 0) { r.wait -= dt; busy = true; if (r.wait > 0) continue; r.s.to = 1; }
      const go = r.s.step(dt); if (go) { put(r); busy = true; } else put(r);
      if (r.over && !r.landed && r.s.v > 0.985) { r.landed = true; on('landed', r.row); }
    }
    return busy;
  });
  function bring(r: R, stopped = false, wait = 0) {
    if (r.over) { on('here', r.row); return; }
    r.over = true; r.stopped = stopped; r.wait = wait; if (!wait) r.s.to = 1;
    r.copy.classList.toggle('stopped', stopped); tell(r); r.left.classList.add('done');
    on('moved', r.row); wake();
  }

  // what is here counts on; what is there stands still
  let timer = 0;
  const tick = () => { for (const r of all) if (r.landed && !r.stopped && r.row.rate) { r.sent += r.row.rate; if (thing === 'sent') write(r.cText, r, r.sent); } };
  onScreen(root, (v) => { running = v; clearInterval(timer); if (running) timer = window.setInterval(tick, 900); });

  for (const r of all) {
    let down: { x: number; y: number; far: boolean } | null = null;
    const peek = (v: boolean) => { if (!r.over && !down) { r.s.to = v ? 30 / (L + G) : 0; wake(); } };
    const along = (e: PointerEvent) => ((e.clientX - down!.x) * C + (e.clientY - down!.y) * S) / k / (L + G);
    r.left.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse') peek(true); });
    r.left.addEventListener('pointerleave', (e) => { if (e.pointerType === 'mouse') peek(false); });
    r.left.addEventListener('focus', () => { if (r.left.matches(':focus-visible')) peek(true); }); r.left.addEventListener('blur', () => peek(false));
    r.left.addEventListener('pointerdown', (e) => { if (e.button) return; if (r.over) { on('here', r.row); return; } down = { x: e.clientX, y: e.clientY, far: false }; r.left.setPointerCapture(e.pointerId); });
    r.left.addEventListener('pointermove', (e) => { if (!down) return; const s = along(e); if (Math.abs(s) * (L + G) * k > 6) down.far = true; if (down.far) { r.s.jump(clamp(s, 0, 1)); put(r); } });
    const up = (e: PointerEvent, ok: boolean) => { if (!down) return; const s = along(e), click = !down.far; down = null; if (ok && (click || s > 0.22)) bring(r); else { r.s.to = 0; wake(); } };
    r.left.addEventListener('pointerup', (e) => up(e, true)); r.left.addEventListener('pointercancel', (e) => up(e, false));
    r.left.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); bring(r); } });
  }
  new ResizeObserver(lay).observe(root); lay(); document.fonts.ready.then(lay);
  return {
    here: () => all.filter((r) => r.over).length,
    all(stopped: boolean) { all.filter((r) => !r.over).forEach((r, i) => bring(r, stopped, 0.001 + i * 0.11)); },
    start() { all.forEach((r) => { r.stopped = false; r.copy.classList.remove('stopped'); }); },
    anyStopped: () => all.some((r) => r.over && r.stopped),
    mark(t: Thing) { thing = t; all.forEach((r) => { write(r.text, r, r.row.sent); write(r.cText, r, r.sent); tell(r); }); },
    clear() { all.forEach((r) => { r.over = r.landed = false; r.sent = r.row.sent; r.wait = 0; r.s.to = 0; r.left.classList.remove('done'); tell(r); write(r.cText, r, r.sent); }); wake(); },
  };
}
