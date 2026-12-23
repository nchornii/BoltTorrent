// /awards/: the cabinet, its covered ones, and the rulers that light up what you would hold.
import type { AnimationItem } from 'lottie-web';
import { showSeen } from '../app/part';
import { ahead, ALL, awardOf, deeds, parse, placeOf, refusals, ROPE, round, rulers, SIGN, valueAt, words, type Ruler } from '../data/awards-cabinet';
import { base } from '../i18n/base';
import { t } from '../i18n/t';
import { $, $$, clamp, Glide, mover, onMac, onScreen, run, snap as swift, still, wake, wipe } from './util';

/* One film at a time in the whole sheet: a new one takes the place of the last */
type Playing = { box: HTMLElement; film: AnimationItem };
let playing: Playing | null = null, turn = 0;
async function play(box: HTMLElement, id: string, loop: () => boolean) {
  const mine = ++turn, stop = playing;
  const { trophy } = await import('./trophy');
  if (mine !== turn) return;
  const d = document.createElement('div'); d.className = 'moving';
  const film = await trophy(d, id, { autoplay: false });
  if (mine !== turn) { film.destroy(); return; }
  if (stop) end(stop, stop.box === box);
  $('.moving', box)?.remove(); box.append(d); box.classList.add('live');
  playing = { box, film };
  if (still.matches) { film.goToAndStop(film.totalFrames * 0.6, true); return; }
  film.loop = loop(); film.goToAndPlay(0, true);
}
function end(p: Playing, over = false) {
  if (playing === p) playing = null;
  // the still one comes back to its shelf; the large one is only ever replaced
  if (p.box !== big || over) { p.film.destroy(); p.box.classList.remove('live'); $('.moving', p.box)?.remove(); } else p.film.pause();
}

/* The cabinet */
const cab = $('[data-cab]'), cells = $$<HTMLButtonElement>('.aw-cell', cab), stage = $('[data-stage]'), big = $('[data-big]'), name = $('[data-name]'), how = $('[data-how]'), lift = $<HTMLButtonElement>('[data-lift]'), tries = $('[data-tries]');
let now = cells.find((c) => c.ariaSelected === 'true')!, near = false, lent = 0, address = 0;
const isCovered = () => 'covered' in now.dataset;

function show(cell: HTMLButtonElement, first = false) {
  if (cell === now && !first) { if (playing?.box !== big) attend(); return; }
  now.ariaSelected = 'false'; now.tabIndex = -1; now = cell; cell.ariaSelected = 'true'; cell.tabIndex = 0;
  const a = awardOf.get(cell.dataset.id ?? ''), covered = !a;
  name.textContent = a ? t(a.name) : '???';
  how.textContent = a ? t(a.how) : t('Covered. Number {n} of 19.', { n: cell.dataset.covered! });
  lift.hidden = !covered; big.classList.toggle('covered', covered);
  barrier(); tries.textContent = '';
  const img = $<HTMLImageElement>('img', big); if (!first) { big.classList.remove('live'); $('.moving', big)?.remove(); if (playing?.box === big) { playing.film.destroy(); playing = null; } const next = new Image(); next.src = `${base}/trophies/${a ? a.id : 'hidden'}.webp`; void next.decode().catch(() => {}).then(() => { if (now === cell) { img.src = next.src; up(); } }); void wipe(name, { ms: 200 }); void wipe(how, { ms: 200, wait: 40 }); }
  attend();
  clearTimeout(address);
  address = window.setTimeout(() => { try { history.replaceState(history.state, '', a ? `#${a.id}` : location.pathname); } catch { /* the browser has had enough of it for now */ } }, first ? 1e8 : 350);
}
/** What is chosen rises on the stand. */
const up = () => { if (!still.matches) big.animate({ opacity: [0, 1], translate: ['0 1.5rem', '0 0'] }, { duration: 200, easing: swift }); };
const attend = () => play(big, now.dataset.id ?? 'hidden', () => near);
const attended = (on: boolean) => { near = on; if (playing?.box === big && !still.matches) { playing.film.loop = on; if (on && playing.film.isPaused) playing.film.goToAndPlay(0, true); } };

cab.addEventListener('pointerover', (e) => {
  const c = (e.target as Element).closest<HTMLButtonElement>('.aw-cell'); clearTimeout(lent);
  if (c && e.pointerType === 'mouse') lent = window.setTimeout(() => { attended(true); show(c); }, 90);
});
cab.addEventListener('pointerleave', () => { clearTimeout(lent); attended(cab.contains(document.activeElement) && document.activeElement!.matches(':focus-visible')); });
cab.addEventListener('focusin', (e) => { const c = e.target as HTMLButtonElement; if (c.matches(':focus-visible')) near = true; show(c); });
cab.addEventListener('focusout', () => attended(cab.matches(':hover')));
cab.addEventListener('click', (e) => {
  const c = (e.target as Element).closest<HTMLButtonElement>('.aw-cell'); if (!c) return;
  const again = c === now && (!e.detail || performance.now() - picked > 400); show(c);
  if (again) { if (isCovered()) tug(); else attend(); }
});
let picked = 0;
new MutationObserver(() => { picked = performance.now(); }).observe(cab, { subtree: true, attributeFilter: ['aria-selected'] });
cab.addEventListener('keydown', (e) => {
  const c = cells.indexOf(e.target as HTMLButtonElement); if (c < 0 || e.ctrlKey || e.metaKey || e.altKey) return;
  let to: HTMLButtonElement | undefined;
  if (e.key === 'ArrowRight') to = cells[(c + 1) % cells.length]; else if (e.key === 'ArrowLeft') to = cells.at(c - 1);
  else if (e.key === 'Home') to = cells[0]; else if (e.key === 'End') to = cells.at(-1);
  else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    // the nearest one on the next shelf
    const mid = (b: Element) => { const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top]; }, [x, y] = mid(cells[c]), way = e.key === 'ArrowUp' ? -1 : 1;
    const beyond = cells.map((b) => ({ b, m: mid(b) })).filter((o) => (o.m[1] - y) * way > 4), next = Math.min(...beyond.map((o) => (o.m[1] - y) * way));
    to = beyond.filter((o) => (o.m[1] - y) * way < next + 4).sort((p, q) => Math.abs(p.m[0] - x) - Math.abs(q.m[0] - x))[0]?.b;
  } else return;
  e.preventDefault(); to?.focus();
});
big.addEventListener('pointerenter', () => attended(true));
big.addEventListener('pointerleave', () => attended(false));
big.addEventListener('click', () => { if (!isCovered()) attend(); });
onScreen(stage, (on) => { if (playing?.box !== big || still.matches) return; if (on) { if (near) playing.film.play(); } else playing.film.pause(); });
const byHash = () => { const c = cells.find((b) => b.dataset.id === location.hash.slice(1)); if (c) { show(c); if (scrollY > innerHeight) $('#cabinet').scrollIntoView(); } return !!c; };
addEventListener('hashchange', byHash);

/* The cloth. It can be pulled, by hand or by the button, and it does not come off. */
let count = 0;
const lifted = new Glide(0, 16), slant = new Glide(0, 14), rope = $<SVGElement>('[data-rope]'), signs = $$<SVGElement>('[data-sign]'), cordon = $<SVGElement>('[data-cordon]');
const pose = () => { big.style.transform = lifted.v || slant.v ? `translateY(${-lifted.v * 0.35}px) skewX(${-slant.v}deg) scaleY(${1 + lifted.v * 0.0016})` : ''; };
mover((dt) => { const a = lifted.step(dt, 0.05), b = slant.step(dt, 0.02); pose(); return a || b; });
function barrier() {
  const c = isCovered();
  rope.toggleAttribute('hidden', !c || count < ROPE); signs.forEach((s) => s.toggleAttribute('hidden', count < SIGN)); cordon.toggleAttribute('hidden', count < SIGN);
}
function refuse() {
  how.textContent = t(refusals[count % refusals.length]); count++;
  tries.textContent = count < 3 ? '' : t('Tries {n}, lifted 0', { n: count });
  barrier();
  if (count === ALL && !still.matches) {
    // all nineteen have seen it
    const all = cells.filter((c) => 'covered' in c.dataset);
    all.forEach((c, i) => { c.style.setProperty('--hop', i * 45 + 'ms'); c.classList.add('hop'); });
    setTimeout(() => all.forEach((c) => c.classList.remove('hop')), 1600);
  }
}
function tug() { run(170, (k) => { lifted.jump(k * 62); slant.jump(k * (count % 2 ? 2.4 : -2.4)); pose(); }, () => { lifted.to = slant.to = 0; wake(); refuse(); }); }
lift.addEventListener('click', tug);
big.addEventListener('pointerdown', (e) => {
  if (!isCovered() || e.button) return;
  e.preventDefault(); big.setPointerCapture(e.pointerId); big.classList.add('held'); let far = 0;
  const go = (v: PointerEvent) => {
    const dx = v.clientX - e.clientX, dy = e.clientY - v.clientY; far = Math.max(far, Math.hypot(dx, dy));
    lifted.jump(110 * (1 - Math.exp(-Math.max(0, dy) / 170))); slant.jump(clamp(dx / 22, -9, 9)); pose();
  };
  const done = () => {
    big.classList.remove('held'); big.removeEventListener('pointermove', go); big.removeEventListener('pointerup', done); big.removeEventListener('pointercancel', done);
    if (far < 6) return tug();
    lifted.to = slant.to = 0; wake(); refuse();
  };
  big.addEventListener('pointermove', go); big.addEventListener('pointerup', done); big.addEventListener('pointercancel', done);
});

if (!byHash()) show(now, true);

/* Your numbers */
type State = { v: Record<string, number>; done: string[] };
const KEY = 'awards-numbers', rows = new Map($$('[data-ruler]').map((e) => [e.dataset.ruler!, e])), ticksOf = $$<HTMLInputElement>('.aw-deeds input'), sum = $('[data-count]'), kept = $('[data-kept]'), mine = $<HTMLFieldSetElement>('[data-mine]');
const state: State = { v: Object.fromEntries(rulers.map((r) => [r.id, r.start])), done: ['order'] };
let own = false;
try {
  const old = JSON.parse(localStorage.getItem(KEY) ?? 'null') as State | null;
  if (old?.v) { own = true; for (const r of rulers) if (Number.isFinite(old.v[r.id])) state.v[r.id] = clamp(old.v[r.id], 0, r.max); state.done = deeds.map((d) => d[0]).filter((d) => old.done?.includes(d)); }
} catch { /* a private window keeps nothing */ }
const has = new Set<string>(), shown = new Glide(0, 11);
let last = '', saving = 0;
function judge(quiet = false) {
  const before = new Set(has); has.clear();
  for (const r of rulers) for (const [id, v] of r.at) if (state.v[r.id] >= v * 0.9995) has.add(id);
  for (const d of state.done) has.add(d);
  for (const li of $$('.aw-on [data-id], .aw-deeds [data-id]')) li.classList.toggle('has', has.has(li.dataset.id!));
  for (const c of cells) if (c.dataset.id) c.classList.toggle('has', has.has(c.dataset.id));
  shown.to = has.size; wake();
  const fresh = [...has].filter((h) => !before.has(h)).at(-1);
  if (!quiet && fresh && !still.matches) { const box = $(`.aw-rulers [data-id="${fresh}"] .film`); play(box, fresh, () => false).then(() => rest(box)); }
}
/** Once it has had its turn, the still one stands there again. */
function rest(box: HTMLElement) { const p = playing; if (p?.box === box) p.film.addEventListener('complete', () => { if (playing === p) end(p); }); }
mover((dt) => { const on = shown.step(dt, 0.02), t = String(Math.round(shown.v)); if (t !== last) sum.textContent = last = t; return on; });
function keep() {
  if (!own) { own = true; mine.hidden = false; }
  $('[data-mine-count]').textContent = t('Yours, {n}', { n: has.size });
  kept.textContent = t('Kept in this browser, nowhere else.');
  clearTimeout(saving); saving = window.setTimeout(() => { try { localStorage.setItem(KEY, JSON.stringify(state)); } catch { /* the same */ } }, 250);
}
const setters: (() => void)[] = [];
for (const r of rulers) {
  const row = rows.get(r.id)!, range = $<HTMLInputElement>('input[type=range]', row), text = $<HTMLInputElement>('input[type=text]', row), next = $('[data-ahead]', row);
  const put = (v: number, from?: 'range' | 'text') => {
    state.v[r.id] = v; const x = placeOf(r, v);
    row.style.setProperty('--x', x.toFixed(4)); range.setAttribute('aria-valuetext', words(r, v)); next.textContent = ahead(r, v);
    if (from !== 'range') range.value = String(Math.round(x * 1000));
    if (from !== 'text') text.value = words(r, v);
  };
  setters.push(() => put(state.v[r.id]));
  range.addEventListener('input', () => { put(snap(r, +range.value / 1000), 'range'); judge(); keep(); });
  // one press of an arrow key is one honest step
  range.addEventListener('keydown', (e) => {
    const way = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 5, PageDown: -5 }[e.key]; if (!way) return;
    e.preventDefault(); let x = placeOf(r, state.v[r.id]), v = state.v[r.id];
    for (let i = 0; i < 60 && v === state.v[r.id]; i++) { x = clamp(x + way * 0.01); v = snap(r, x); }
    put(v); judge(); keep();
  });
  const typed = () => { const v = parse(r, text.value); if (v === null) text.value = words(r, state.v[r.id]); else { put(v); judge(); keep(); } };
  text.addEventListener('change', typed); text.addEventListener('focus', () => text.select());
  text.addEventListener('keydown', (e) => { if (e.key === 'Enter') { typed(); text.select(); } });
  // a press on a trophy moves the mark to where it is given
  for (const li of $$('.aw-on li', row)) {
    const film = $('.film', li);
    film.addEventListener('click', () => { put(+li.dataset.v!); judge(true); keep(); play(film, li.dataset.id!, () => false).then(() => rest(film)); });
    film.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse' && !still.matches && playing?.box !== film) play(film, li.dataset.id!, () => false).then(() => rest(film)); });
  }
}
function snap(r: Ruler, x: number) {
  for (const [, v] of r.at) if (Math.abs(placeOf(r, v) - x) < 0.009) return v;
  return round(r, valueAt(r, x));
}
const showDeeds = () => ticksOf.forEach((t) => { t.checked = state.done.includes(t.value); });
ticksOf.forEach((t) => t.addEventListener('change', () => { state.done = ticksOf.filter((x) => x.checked).map((x) => x.value); judge(); keep(); }));
$('[data-zero]').addEventListener('click', () => { for (const r of rulers) state.v[r.id] = 0; state.done = []; setters.forEach((s) => s()); showDeeds(); judge(true); keep(); });
$$<HTMLInputElement>('input', mine).forEach((i) => i.addEventListener('change', () => cab.classList.toggle('mine', i.value === 'mine' && i.checked)));
setters.forEach((s) => s()); showDeeds(); judge(true);
if (own) { mine.hidden = false; $('[data-mine-count]').textContent = t('Yours, {n}', { n: has.size }); kept.textContent = t('Kept in this browser, nowhere else.'); }

showSeen($('.aw-shot'), '.sts-two > :first-child', undefined, { veil: 1 });
if (onMac) $$('.aw-rules [data-key]').forEach((k) => { k.textContent = '⌘' + k.dataset.key; });
