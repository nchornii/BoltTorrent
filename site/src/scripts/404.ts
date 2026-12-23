// The program taken apart with one plate missing, and five spares beside it. None of them helps; the finder does.
import { sheets } from '../data/site';
import { drawBolt } from '../draw/bolt';
import { ISO, bar, box, draw, el, line, poly, proj } from '../draw/iso';
import { D, SLOT, T, W, forestPlate, keysPlate, plate, switchPlate, tree } from '../draw/plates';
import { base } from '../i18n/base';
import { lang, t, to, w } from '../i18n/t';
import { $, Glide, mover, narrow, still, wake } from './util';

const svg = $<SVGSVGElement>('.m-fig svg'), said = $('#m-said'), GAP = 178, MID = SLOT.b0 + 14;
const layer = (down: number, cls = '') => el('g', { transform: `translate(0 ${down})`, class: cls }, svg);
const under = (from: number, to: number) => { const [x, y] = proj([SLOT.a, MID, 0]); el('path', { class: 'axis', d: `M${x} ${y + from}V${y + to}` }, svg); };

/* From the lowest plate up. The missing one is a dashed outline with nothing in it. */
forestPlate(layer(GAP + 250)); under(GAP + 125, GAP + 250 - 4); switchPlate(layer(GAP + 125)); under(GAP, GAP + 125 - 4);
const gap = layer(GAP, 'm-gap'), filled = el('g', {}, gap); filled.style.display = 'none'; plate(filled);
const hole = el('path', { class: 'm-hole', d: poly([[0, 0, 0], [W, 0, 0], [W, D, 0], [0, D, 0]]) + line([[0, 0, 0], [0, 0, -T], [W, 0, -T], [W, 0, 0]]) + line([[W, 0, -T], [W, D, -T], [W, D, 0]]) }, gap);
const spares = el('g', {}, svg); under(0, GAP - 4);
const top = layer(0); top.style.pointerEvents = 'none'; keysPlate(top); under(-70, 0);

type Spare = { id: string; label: string; say: string; a: number; b: number; make: (g: SVGGElement, placed: boolean) => void };
const word = (g: Element, text: string, a: number, b: number, z: number) => { const [x, y] = proj([a, b, z]), { a: p, b: q } = ISO; const e = el('text', { transform: `matrix(${p[0]} ${p[1]} ${-q[0]} ${-q[1]} ${x} ${y})`, class: 'm-esc', 'text-anchor': 'middle' }, g); e.textContent = text; };
const list: Spare[] = [
  { id: 'tree', label: w('A tree'), say: w('A tree. It holds nothing together. It does look better.'), a: 306, b: 52, make: (g) => tree(g, 0, 0, 74) },
  { id: 'key', label: w('A key, Esc'), say: w('Esc. That is a thought.'), a: 226, b: 56, make: (g) => { draw(g, box(-24, -19, 0, 24, 19, 16), 'lemon'); word(g, 'Esc', 0, -6, 16); } },
  { id: 'piece', label: w('A piece'), say: w('One piece of 333. That makes 0.3%.'), a: 262, b: 150, make: (g) => { draw(g, box(-19, -19, 0, 19, 19, 24), 'lemon'); } },
  { id: 'switch', label: w('A switch'), say: w('Switched on. Nothing came.'), a: 158, b: 116, make: (g, on) => {
    draw(g, box(-30, -13, -2, 30, 13, 6)); draw(g, box(-24, -5, 6, -14, 5, 20), 'dark'); draw(g, box(14, -5, 6, 24, 5, 20), 'dark');
    if (on) draw(g, box(-26, -4, 18, 32, 4, 26), 'lemon'); else draw(g, box(-4, -4, 0, 4, 4, 58, ([x, y, z]) => [-19 + x + z * 0.62, y, 18 + z * 0.78]), 'lemon');
    if (on) draw(g, bar(40, 0, 7, 15, 29), 'dark');
  } },
  { id: 'bolt', label: w('A bolt'), say: w('It fits. The sheet is still missing, but now it is missing firmly.'), a: 78, b: 32, make: (g, on) => { const h = el('g', { class: 'lemon' }, g); drawBolt(h, { a: 0, b0: -14, b1: 14, z: on ? 4 : 52, k: on ? 1.42 : 0.86, floor: on ? 0 : -100 }); } },
];
const placed = new Set<string>(); let started = false;
const tray = (i: number): [number, number] => (narrow.matches ? [48 + i * 104, 652] : [626, 28 + i * 138]);
const talk = (words: string) => { said.textContent = words; };

const items = list.map((s, i) => {
  const g = el('g', { class: 'm-spare', role: 'button', tabindex: 0, 'aria-pressed': 'false', 'aria-label': t(s.label) }, spares), hit = el('rect', { x: -52, y: -62, width: 104, height: 104, fill: 'transparent' }, g), body = el('g', {}, g);
  const x = new Glide(0, 9), y = new Glide(0, 9), home = proj([s.a, s.b, 0]);
  const pose = () => g.setAttribute('transform', `translate(${x.v.toFixed(1)} ${y.v.toFixed(1)})`);
  const go = (p: [number, number], jump = false) => { if (jump || still.matches) { x.jump(p[0]); y.jump(p[1]); } else { x.to = p[0]; y.to = p[1]; wake(); } pose(); };
  const look = () => { body.replaceChildren(); s.make(body, placed.has(s.id)); hit.setAttribute('height', placed.has(s.id) ? '72' : '104'); };
  const rest = (jump = false) => go(placed.has(s.id) ? [home[0], home[1] + GAP] : tray(i), jump);
  mover((dt) => { const p = x.step(dt, 0.05), q = y.step(dt, 0.05); pose(); return p || q; });
  const put = (on: boolean) => {
    if (on) placed.add(s.id); else placed.delete(s.id);
    g.setAttribute('aria-pressed', String(on)); look(); rest(); started = true;
    const all = placed.size === list.length; filled.style.display = all ? '' : 'none'; hole.style.display = all ? 'none' : '';
    talk(all ? t('Every spare is in. It does nothing, and does it firmly.') : on ? t(s.say) : t('Back on the table.'));
    // what stands nearer to you is drawn later
    if (document.activeElement !== g) [...items].sort((p, q) => (q.s.b - q.s.a) - (p.s.b - p.s.a)).forEach((it) => spares.append(it.g));
  };
  g.addEventListener('pointerdown', (e) => {
    if (e.button) return; e.preventDefault(); g.setPointerCapture(e.pointerId); g.classList.add('held');
    const k = svg.getScreenCTM()!.a, fx = e.clientX, fy = e.clientY, x0 = x.v, y0 = y.v; let far = false;
    const move = (v: PointerEvent) => { if (Math.hypot(v.clientX - fx, v.clientY - fy) > 5) far = true; if (far) { x.jump(x0 + (v.clientX - fx) / k); y.jump(y0 + (v.clientY - fy) / k); pose(); } };
    const end = (v: PointerEvent) => {
      g.classList.remove('held'); g.removeEventListener('pointermove', move); g.removeEventListener('pointerup', end); g.removeEventListener('pointercancel', end);
      if (v.type === 'pointercancel') return rest();
      if (!far) return put(!placed.has(s.id));
      const was = placed.has(s.id), on = x.v > -20 && x.v < 530 && y.v > GAP - 150 && y.v < GAP + 215; // near the empty place is good enough
      if (was !== on) put(on); else { rest(); if (!on) talk(t('That is the table. The empty place is the dashed one.')); }
    };
    g.addEventListener('pointermove', move); g.addEventListener('pointerup', end); g.addEventListener('pointercancel', end);
  });
  g.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); put(!placed.has(s.id)); } });
  look();
  return { s, g, rest };
});
const frame = () => { svg.setAttribute('viewBox', narrow.matches ? '-10 -150 527 850' : '-10 -150 700 770'); items.forEach((i) => i.rest(true)); };
frame(); narrow.addEventListener('change', frame);
if (!started) talk(t('Perhaps one of the spares fits.'));

/* What was asked for, and the sheet that sounds most like it */
const at = new URLSearchParams(location.search).get('at'); // the page in English sent the reader here
if (at?.startsWith(`${base}/${lang}/`)) history.replaceState(history.state, '', at);
const read = () => { try { return decodeURI(location.pathname); } catch { return location.pathname; } };
const path = read().slice(0, 80), pairs = (words: string) => { const s = words.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ''); return new Set(Array.from({ length: Math.max(0, s.length - 1) }, (_, i) => s.slice(i, i + 2))); };
const inside = path.slice(base.length), bare = lang !== 'en' && inside.startsWith(`/${lang}/`) ? inside.slice(lang.length + 1) : inside; // /ru/hepl/ asks for /hepl/
if (!/^\/404(\.html)?\/?$/.test(bare)) {
  $('#m-path').textContent = path; $('#m-asked').hidden = false;
  const asked = pairs(bare), score = (words: string) => { const p = pairs(words); let n = 0; for (const x of p) if (asked.has(x)) n++; return (2 * n) / (p.size + asked.size || 1); };
  const best = sheets.filter((s) => s.href !== '/').map((s) => ({ s, n: Math.max(score(s.href), score(t(s.t))) })).sort((p, q) => q.n - p.n)[0];
  if (best.n > 0.5) { const a = $<HTMLAnchorElement>('#m-near a'); a.href = to(best.s.href); a.textContent = t(best.s.t); $('#m-near').hidden = false; }
}
$('#m-find').addEventListener('click', () => $('[data-tool="find"]').click());
