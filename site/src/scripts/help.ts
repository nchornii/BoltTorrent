// The help sheet: a chart that is inked as you answer, the field that looks through everything on the sheet, and the lines of the house.
import { macKey } from '../data/keys';
import { capital, dot, lang, list, t, w } from '../i18n/t';
import { begins, fold, known, letter, split } from './search';
import { $, $$, copy, latin, lightMarks, mover, narrow, onMac, still, unfold, wake, wipe } from './util';

const page = $('.p-help');
if (onMac) $$('[data-key]', page).forEach((k) => { k.textContent = macKey(k.textContent!); });
lightMarks(page);
const go = (e: Element, block: ScrollLogicalPosition = 'start') => e.scrollIntoView({ block, behavior: still.matches ? 'instant' : 'smooth' });

/* The chart */
type Answer = 'yes' | 'no';
const chart = $('[data-chart]'), tabs = $$<HTMLAnchorElement>('[role=tab]', chart), panels = $$('.hp-panel', chart), loud = $('[data-loud]');
const back = $<HTMLButtonElement>('[data-back]'), over = $<HTMLButtonElement>('[data-over]');
const [lead, edge, fill] = $$<SVGPathElement>('[data-ink] path', chart);
const given = new Map<Element, Answer[]>(panels.map((p) => [p, []]));
let panel = panels.find((p) => p.classList.contains('on'))!;
const answers = () => given.get(panel)!, forks = (p: Element = panel) => $$('.hp-fork', p);
/** The question whose answer has led to a cure, or -1. */
const cured = () => { const a = answers(), k = a.length - 1; return k >= 0 && forks()[k].dataset.out === a[k] ? k : -1; };
/** Where the way stands now: a cure, the end of the chart, or the next question. */
const here = () => { const k = cured(), n = answers().length, f = forks(); return k >= 0 ? $('.hp-cure', f[k]) : n === f.length ? $('.hp-end', panel) : f[n]; };

type Pt = [number, number];
/** The way from the name of the trouble through the questions answered, as corners in the chart. */
function way(): Pt[] {
  const o = chart.getBoundingClientRect(), box = (e: Element) => { const b = e.getBoundingClientRect(); return { l: b.left - o.left, t: b.top - o.top, b: b.bottom - o.top, x: (b.left + b.right) / 2 - o.left, y: (b.top + b.bottom) / 2 - o.top }; };
  const tab = box(tabs[panels.indexOf(panel)]), f = forks(), n = answers().length, k = cured(), q = box($('.hp-q', f[0]));
  const x = o.width / (narrow.matches ? 2 : 5), under = box($('.hp-tabs', chart)).b, turn = under + (q.t - under) / 2;
  const out: Pt[] = [[tab.x, tab.b], [tab.x, turn], [x, turn]];
  if (k < 0) out.push([x, box(n === f.length ? $('.hp-end', panel) : $('.hp-q', f[n])).t]);
  else if (narrow.matches) out.push([x, box($('.hp-cure', f[k])).t]);
  else { const y = box($('.hp-q', f[k])).y; out.push([x, y], [box($('.hp-cure', f[k])).l, y]); }
  return out;
}
const long = (p: Pt[]) => p.slice(1).reduce((s, [x, y], i) => s + Math.hypot(x - p[i][0], y - p[i][1]), 0);
const text = (p: Pt[]) => 'M' + p.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join('L');
/** How far two ways go together from the start. */
function shared(p: Pt[], q: Pt[]) {
  let s = 0;
  for (let i = 1; i < Math.min(p.length, q.length); i++) {
    const [ax, ay] = p[i - 1], px = p[i][0] - ax, py = p[i][1] - ay, qx = q[i][0] - ax, qy = q[i][1] - ay, a = Math.hypot(px, py), b = Math.hypot(qx, qy);
    if (Math.abs(px * qy - py * qx) > 1 || px * qx + py * qy < 0) break;
    s += Math.min(a, b);
    if (Math.abs(a - b) > 0.5) break;
  }
  return s;
}
// The ink runs on to the new end. If the way has changed, it first runs back to where the two part.
let old: Pt[] = [], next: Pt[] = [], drawn = 0, part = 0, returning = false;
function lay(p: Pt[], n: number) {
  const d = text(p), all = long(p), cut = Math.min(n, all);
  for (const e of [edge, fill]) { e.setAttribute('d', d); e.style.strokeDasharray = `${cut} ${all + 20}`; e.style.visibility = cut < 1 ? 'hidden' : ''; }
}
const reached = () => { $$('.hit', panel).forEach((e) => e.classList.remove('hit')); const h = here(); if (!h.classList.contains('hp-fork')) h.classList.add('hit'); };
mover((dt) => {
  if (!next.length || (old === next && drawn === long(next))) return false;
  const goal = returning ? part : long(next), step = Math.max(innerWidth, 1300) * (returning ? 2 : 1.1) * dt;
  drawn = drawn < goal ? Math.min(goal, drawn + step) : Math.max(goal, drawn - step);
  lay(returning ? old : next, drawn);
  if (drawn !== goal) return true;
  if (returning) { returning = false; return true; }
  old = next; reached();
  return false;
});
function draw(quick = false) {
  next = way(); lead.setAttribute('d', text([...next.slice(0, 3), [next[2][0], next[2][1] * 2 - next[0][1]]]));
  if (quick || still.matches) { old = next; returning = false; drawn = long(next); lay(next, drawn); reached(); return; }
  part = shared(old, next); returning = drawn > part + 0.5;
  wake();
}

function show(quick = false) {
  const a = answers(), k = cured();
  forks().forEach((e, i) => {
    const s = i < a.length ? 'past' : i === a.length && k < 0 ? 'now' : 'later';
    e.classList.remove('past', 'now', 'later'); e.classList.add(s);
    $$<HTMLButtonElement>('button', e).forEach((b) => { b.disabled = s === 'later'; b.setAttribute('aria-pressed', String(a[i] === b.dataset.a)); });
  });
  $$('.hit', panel).forEach((e) => e.classList.remove('hit'));
  if (narrow.matches) reached(); // a phone shows only what is reached, so its place has to be there before the line comes
  back.disabled = over.disabled = !a.length;
  draw(quick);
}
/** The keyboard goes on from where the way now stands, and what was reached is said aloud. */
function arrive() {
  const h = here(), fork = h.classList.contains('hp-fork');
  (fork ? $('button', h) : h).focus({ preventScroll: true });
  loud.textContent = fork ? '' : dot($('b', h).textContent!);
  const r = h.getBoundingClientRect();
  if (r.bottom > innerHeight - 20 || r.top < 80) go(h, 'center');
}
function answer(i: number, a: Answer) {
  if (answers()[i] === a) return;
  given.set(panel, [...answers().slice(0, i), a]); show(); arrive();
}
function undo(all = false) { if (!answers().length) return; given.set(panel, all ? [] : answers().slice(0, -1)); show(); arrive(); }
function pick(p: HTMLElement, quick = false) {
  if (p !== panel) {
    panel = p; old = []; drawn = 0;
    panels.forEach((x) => x.classList.toggle('on', x === p));
    if (!quick) void wipe(p, { ms: 280 });
    tabs.forEach((t, i) => { const on = panels[i] === p; t.setAttribute('aria-selected', String(on)); t.tabIndex = on ? 0 : -1; });
  }
  loud.textContent = ''; show(quick);
}
tabs.forEach((t, i) => {
  t.tabIndex = panels[i] === panel ? 0 : -1;
  t.addEventListener('click', (e) => { e.preventDefault(); if (panels[i] !== panel) pick(panels[i]); history.replaceState(null, '', t.hash); });
  t.addEventListener('keydown', (e) => {
    const to = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1, ' ': i }[e.key];
    if (to === undefined) return;
    e.preventDefault(); const n = tabs[(to + tabs.length) % tabs.length]; n.focus(); n.click();
  });
});
panels.forEach((p) => forks(p).forEach((f, i) => $$<HTMLButtonElement>('button', f).forEach((b) => b.addEventListener('click', () => answer(i, b.dataset.a as Answer)))));
back.addEventListener('click', () => undo());
over.addEventListener('click', () => undo(true));
// Y and N answer while the chart has the keyboard. Elsewhere N still turns the sheet over.
chart.addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  const k = latin(e);
  if (k === 'backspace') undo();
  else if (k === 'y' || k === 'n') { if (cured() < 0 && answers().length < forks().length) answer(answers().length, k === 'y' ? 'yes' : 'no'); }
  else return;
  e.preventDefault();
});
let wide = chart.clientWidth;
new ResizeObserver(() => { if (chart.clientWidth !== wide) { wide = chart.clientWidth; draw(true); } }).observe(chart);

/* The answers */
const details = $$<HTMLDetailsElement>('.hp-list details'), chapters = $$('.hp-chapter'), every = $<HTMLButtonElement>('[data-every]'), tally = $('[data-tally]'), none = $('[data-none]');
const seen = () => details.filter((d) => !d.hidden);
const label = () => { every.textContent = seen().every((d) => d.open) ? t('Close all') : t('Open all'); };
every.addEventListener('click', () => { const open = !seen().every((d) => d.open); seen().forEach((d) => unfold(d, open)); });
details.forEach((d) => d.addEventListener('toggle', () => { label(); if (!d.open) $('.hl', d).classList.remove('lit'); }));

/* The field. It looks through the answers, the charts and the sections of this sheet. */
type Item = { id: string; t: string; kind: string; body: string; also: string; d?: HTMLDetailsElement };
const others = (id: string) => (also[id] ? fold(t(also[id])) : '');
// words people use for a thing its text calls by another name
const also: Record<string, string> = {
  smartscreen: w('virus defender antivirus unknown publisher unsafe warning blocked install'), gatekeeper: w('damaged macos warning blocked unidentified developer'), 'which-mac': w('m1 m2 m3 m4 arm macos'), firewall: w('port incoming block'),
  admin: w('permission root'), where: w('path location appdata uninstall remove'), backup: w('transfer copy'), recover: w('lost missing empty'), 'remove-files': w('space unwanted'), seedless: w('stuck stalled error red'),
  'how-updates': w('upgrade automatic'), signed: w('safe security hacked virus'), 'portable-updates': w('zip usb'), 'need-vpn': w('proxy'), 'my-vpn': w('mullvad proton'), tools: w('prowlarr arr api'), cost: w('price money license'), legal: w('law piracy'), linux: w('ubuntu debian'), 'found-a-bug': w('report crash problem error support'),
  report: w('bug crash support error log'), folder: w('path uninstall delete location'), talks: w('privacy tracking spy connections internet'), 'no-way-in': w('closed upnp nat'), slow: w('throttle'), 'wont-start': w('open launch crash'), 'wont-download': w('stuck stalled zero metadata'), 'list-gone': w('lost empty disappeared'),
};
function plain(e: Element) { const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT), out: string[] = []; while (w.nextNode()) out.push(w.currentNode.textContent!); return out.join(' ').replace(/\s+/g, ' ').trim(); }
const further = { fixes: w('What to fix'), talks: w('Everything it talks to'), folder: w('Where your list lives'), report: w('How to report a problem') };
const items: Item[] = [
  ...details.map((d) => ({ id: d.id, t: plain($('summary', d)), kind: '', body: fold(plain($('.hp-a', d))), also: others(d.id), d })),
  ...panels.map((p) => ({ id: p.id, t: p.dataset.t!, kind: t('Chart'), body: fold($$('.hp-q, .hp-cure, .hp-end', p).map(plain).join(' ')), also: others(p.id) })),
  ...Object.entries(further).map(([id, name]) => ({ id, t: t(name), kind: t('Further down'), body: fold(plain($('#' + id))), also: others(id) })),
];
const field = $<HTMLInputElement>('#hp-words'), said = $('[data-said]'), found = $('[data-found]'), begin = [...found.children], beginSaid = said.textContent!;
/** Every place where a word of the text begins with w. */
function places(hay: string, word: string) { const out: number[] = []; for (let i = hay.indexOf(word); i >= 0; i = hay.indexOf(word, i + 1)) if (begins(hay, i)) out.push(i); return out; }
/** 2 when the text has the word itself, 1 when one of its words begins with it. */
const fits = (hay: string, word: string) => { const at = places(hay, word); return at.some((i) => lang === 'zh' || !letter.test(hay[i + word.length] ?? '')) ? 2 : at.length ? 1 : 0; };
const weight = (e: Item, word: string) => Math.max(4 * fits(fold(e.t), word), 2.5 * fits(e.also, word), (e.d ? 1.5 : 1) * fits(e.body, word));
function paint(words: string[]) {
  if (!('highlights' in CSS) || typeof Highlight !== 'function') return;
  const ranges: Range[] = [];
  const walk = document.createTreeWalker(page, NodeFilter.SHOW_TEXT, (n) => (n.parentElement!.closest('.hp-found a span, .hp-list details:not([hidden])') ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT));
  while (words.length && walk.nextNode()) {
    const n = walk.currentNode, s = fold(n.textContent!);
    for (const word of words) for (const i of places(s, word)) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + word.length); ranges.push(r); }
  }
  if (ranges.length) CSS.highlights.set('found', new Highlight(...ranges)); else CSS.highlights.delete('found');
}
const small = new Set(fold(t(w('a an and are be but can do does for from has have how i if in is it its me my not of on or that the this to was what when where which why will with you your don\'t doesn\'t can\'t won\'t isn\'t'))).split(' '));
let timer = 0, best = '';
function look() {
  const typed = split(field.value, /[^\p{L}\p{N}\p{M}.%'-]+/u).filter((x) => letter.test(x)), sense = typed.filter((x) => !small.has(x));
  const asked = (sense.length ? sense : typed).map((x) => known(x, (y) => items.some((e) => weight(e, y))));
  // a word that stands nowhere is left out, and the field says so
  const there = asked.filter((x) => items.some((e) => weight(e, x))), odd = asked.filter((x) => !there.includes(x)), words = there.length ? there : asked;
  const weigh = (e: Item) => { let s = 0; for (const x of words) { const k = weight(e, x); if (!k) return 0; s += k; } return s; };
  const hits = !words.length ? [] : items.map((e, i) => ({ e, i, s: weigh(e) })).filter((h) => h.s).sort((p, q) => q.s - p.s || p.i - q.i).map((h) => h.e);
  const kept = new Set(hits.map((h) => h.d));
  best = hits[0]?.id ?? '';
  details.forEach((d) => { d.hidden = !!words.length && !kept.has(d); });
  chapters.forEach((c) => { c.hidden = !$$<HTMLDetailsElement>('details', c).some((d) => !d.hidden); c.classList.remove('top'); });
  chapters.find((c) => !c.hidden)?.classList.add('top');
  const n = seen().length;
  tally.textContent = words.length ? t('{n} of {all} have your words.', { n, all: details.length }) : t('All {n} of them.', { n: details.length });
  every.hidden = !n; none.hidden = !!n; label();
  if (!words.length) { found.replaceChildren(...begin); said.textContent = beginSaid; }
  else if (!hits.length) {
    const li = document.createElement('li'); li.className = 'hp-ways'; li.append(...[...$('[data-ways]', none).childNodes].map((x) => x.cloneNode(true)));
    found.replaceChildren(li); said.textContent = t('Nothing on this sheet has these words.');
  } else {
    found.replaceChildren(...hits.slice(0, 5).map((h) => {
      const li = document.createElement('li'), a = document.createElement('a'), name = document.createElement('span'); a.href = '#' + h.id; name.textContent = h.t; a.append(name);
      if (h.kind) { const k = document.createElement('small'); k.textContent = h.kind; a.append(k); }
      li.append(a); return li;
    }));
    const v = { n: hits.length, odd: odd.join(' ') };
    said.textContent = odd.length ? (hits.length > 5 ? t('No place has “{odd}”. Without it: {n} places, these five fit best.', v) : t('No place has “{odd}”. Without it: one place. | No place has “{odd}”. Without it: {n} places.', v))
      : hits.length > 5 ? t('{n} places, these five fit best.', v) : t('One place. | {n} places.', v);
  }
  paint(words);
}
field.addEventListener('input', () => { clearTimeout(timer); timer = window.setTimeout(look, 60); });
field.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && field.value) { field.value = ''; look(); e.preventDefault(); }
  if (e.key === 'Enter' && field.value) { e.preventDefault(); clearTimeout(timer); look(); if (best) to(best); }
});

/* An address opens what it names */
function open(id: string) {
  const e = document.getElementById(id);
  if (!e || !page.contains(e)) return;
  if (panels.includes(e)) { pick(e); go($('#ask')); tabs[panels.indexOf(e)].focus({ preventScroll: true }); return; }
  if (!(e instanceof HTMLDetailsElement)) { go(e); return; }
  if (e.hidden) { field.value = ''; look(); }
  $$('.hp-list .hl.lit').forEach((h) => h.classList.remove('lit'));
  unfold(e); $('summary', e).focus({ preventScroll: true }); go(e);
  setTimeout(() => $('.hl', e).classList.add('lit'), 200);
}
const to = (id: string) => { if (location.hash !== '#' + id) history.pushState(null, '', '#' + id); open(id); };
const named = () => { const id = decodeURIComponent(location.hash.slice(1)); if (id) open(id); };
addEventListener('popstate', named);
page.addEventListener('click', (e) => {
  const a = (e.target as Element).closest<HTMLAnchorElement>('a[href^="#"]:not([role=tab])');
  if (!a || e.ctrlKey || e.metaKey || e.shiftKey) return;
  e.preventDefault(); to(a.hash.slice(1));
});

/* The lines of the house */
const rows = $$('[data-lines] > li'), switches = rows.filter((r) => !r.classList.contains('fixed')), wires = $<SVGSVGElement>('[data-wires]'), home = $<SVGSVGElement>('.hp-home'), left = $('[data-left]'), all = $$<HTMLInputElement>('[name=hp-all]');
const NS = 'http://www.w3.org/2000/svg';
const groups = rows.map(() => {
  const g = document.createElementNS(NS, 'g');
  for (const c of ['wire', 'edge', 'fill']) { const p = document.createElementNS(NS, 'path'); p.setAttribute('class', c); if (c !== 'wire') p.setAttribute('pathLength', '1'); g.append(p); }
  wires.append(g); return g;
});
/** Each line leaves its terminal on the corner of the house, turns in a lane of its own and goes to its switch. No two cross. */
function wire() {
  const o = wires.getBoundingClientRect(), h = home.getBoundingClientRect(), v = home.viewBox.baseVal, k = h.width / v.width, from = Number(home.dataset.from), till = Number(home.dataset.to);
  const x0 = h.left - o.left + (Number(home.dataset.x) - v.x) * k, end = $('[data-lines]').getBoundingClientRect().left - o.left;
  const at = rows.map((r, i) => { const b = r.firstElementChild!.getBoundingClientRect(); return { i, y: b.top + b.height / 2 - o.top, e: end + b.width * (r.classList.contains('fixed') ? 1 : 0.25), t: h.top - o.top + (from + ((till - from) * i) / (rows.length - 1) - v.y) * k }; });
  const put = (i: number, d: string) => groups[i].querySelectorAll('path').forEach((p) => p.setAttribute('d', d));
  if (narrow.matches) { // a phone has no room for lanes: the bundle leaves the house on the right and ends at the edge of the list
    at.forEach((r) => put(r.i, `M${x0.toFixed(1)} ${r.t.toFixed(1)}H${(o.width - r.i * 5 - 4).toFixed(1)}V${o.height.toFixed(1)}`));
    return;
  }
  const up = at.filter((r) => r.y < r.t), down = at.filter((r) => r.y >= r.t).reverse(), lane = (end - x0) / (Math.max(up.length, down.length) + 1);
  for (const list of [up, down]) list.forEach((r, n) => put(r.i, `M${x0.toFixed(1)} ${r.t.toFixed(1)}H${(x0 + lane * (n + 1)).toFixed(1)}V${r.y.toFixed(1)}H${r.e.toFixed(1)}`));
}
// a capital that only begins the line goes, the one of a name such as GitHub or of letters such as RSS stays
const names = (of: HTMLElement[]) => list(of.map((r) => $('[data-t]', r).textContent!).map((x) => (/^\p{Lu}(\p{Ll}|[ -])/u.test(x) && !/^(GitHub|DynDNS)/.test(x) ? x[0].toLowerCase() + x.slice(1) : x)));
function tell() {
  rows.forEach((r, i) => groups[i].classList.toggle('live', r.classList.contains('on')));
  const on = switches.filter((r) => r.classList.contains('on')), set = switches.every((r) => r.classList.contains('on') === (r.dataset.set === 'on'));
  const kind = set ? 'set' : !on.length ? 'off' : on.length === switches.length ? 'on' : '';
  all.forEach((a) => { a.checked = a.value === kind; });
  left.textContent = kind === 'off' ? t('Only the peers and trackers of your torrents are left. Without those it would be very private, and no torrent client.')
    : kind === 'on' ? t('All {n} are live beside your torrents. That is everything there is.', { n: switches.length })
    : set ? t('As installed, {lines} is live beside your torrents. | As installed, {lines} are live beside your torrents.', { n: on.length, lines: names(on) })
    : t('{lines} is live beside your torrents. | {lines} are live beside your torrents.', { n: on.length, lines: capital(names(on)) });
}
const turn = (r: HTMLElement, on: boolean) => { r.classList.toggle('on', on); $('button', r).setAttribute('aria-checked', String(on)); };
switches.forEach((r) => $('button', r).addEventListener('click', () => { turn(r, !r.classList.contains('on')); tell(); }));
all.forEach((a) => a.addEventListener('change', () => { switches.forEach((r) => turn(r, a.value === 'on' || (a.value === 'set' && r.dataset.set === 'on'))); tell(); }));
new ResizeObserver(wire).observe($('[data-lines]'));

$$<HTMLButtonElement>('[data-copy]', page).forEach((b) => {
  const was = b.textContent!; let wait = 0;
  b.addEventListener('click', async () => { await copy(b.dataset.copy!); b.textContent = t('Copied'); clearTimeout(wait); wait = window.setTimeout(() => { b.textContent = was; }, 1600); });
});

wire(); tell(); look();
// The one motion of the opening: the line comes down from the name of the trouble to the first question.
show();
document.fonts.ready.then(() => { wire(); if (old === next) draw(true); else next = way(); });
if (location.hash) named();
