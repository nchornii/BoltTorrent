// On every sheet: the negative print, the finder, the marker, and the bolt of the name at the foot.
import type { Entry } from '../data/find';
import { base } from '../i18n/base';
import { lang, more, t } from '../i18n/t';
import './read';
import { begins, fold, known, opens, letter, split } from './search';
import { $, $$, copy, latin, onMac, still } from './util';

const root = document.documentElement;
const typing = (e: KeyboardEvent) => (e.target as Element)?.closest?.('input, textarea, select, [contenteditable]') || e.ctrlKey || e.metaKey || e.altKey;
const tool = (name: string) => $<HTMLButtonElement>(`[data-tool="${name}"]`);

/* The sheet a visitor is about to open is drawn before the press, scripts and all, where the browser can do that. A phone starts at the touch. */
if (HTMLScriptElement.supports?.('speculationrules')) {
  const ahead = document.createElement('script'); ahead.type = 'speculationrules';
  ahead.textContent = JSON.stringify({ prerender: [{ where: { and: [{ href_matches: `${base}/*` }, { not: { href_matches: `${base}/*.*` } }] }, eagerness: matchMedia('(hover: hover)').matches ? 'moderate' : 'conservative' }] });
  document.head.append(ahead);
}

/* The scroll bar takes a little of the sheet's width */
const bar = () => root.style.setProperty('--bar', innerWidth - root.clientWidth + 'px');
bar(); addEventListener('resize', bar);

/* From here on the marks of the lists slide (motion.css): the fonts are in, and every script has set what it had to */
document.fonts.ready.then(() => requestAnimationFrame(() => requestAnimationFrame(() => root.classList.add('settled'))));

/* The negative */
function night(on = root.dataset.theme !== 'night') {
  if (on) root.dataset.theme = 'night'; else delete root.dataset.theme;
  $<HTMLMetaElement>('meta[name=theme-color]').content = on ? '#0b0b0c' : '#eeede8';
  tool('night').setAttribute('aria-pressed', String(on));
  try { localStorage.setItem('side', on ? 'night' : 'paper'); } catch { /* a private window keeps nothing */ }
  dispatchEvent(new CustomEvent('side'));
}
tool('night').setAttribute('aria-pressed', String(root.dataset.theme === 'night'));
// a sheet that was drawn ahead, or kept for the way back, may have missed the last turn and the last marks
const late = () => { try { const on = localStorage.getItem('side') === 'night'; if (on !== (root.dataset.theme === 'night')) night(on); } catch { /* nothing is kept */ } if (canMark) { marks = load(); paint(); } };
document.addEventListener('prerenderingchange', late); addEventListener('pageshow', (e) => { if (e.persisted) late(); });
tool('night').addEventListener('click', () => {
  // the sheet turns over from the button outwards
  if (!document.startViewTransition || still.matches) return night();
  const r = tool('night').getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2, far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  root.classList.add('turning');
  const turned = document.startViewTransition(() => night());
  turned.ready.then(() => root.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] }, { duration: 420, easing: 'cubic-bezier(.3,0,.1,1)', pseudoElement: '::view-transition-new(root)' })).catch(() => {});
  turned.finished.finally(() => root.classList.remove('turning'));
});

/* The finder */
const find = $<HTMLDialogElement>('#find'), ask = $<HTMLInputElement>('input', find), list = $('#find-list');
let all: Entry[] | null = null, folded: { name: string; more: string }[] | null = null, shown: HTMLElement[] = [], at = 0;
async function openFind(words = '') {
  if (!all) { const [finder] = await Promise.all([import('../data/find'), more()]); all ??= finder.entries(onMac); }
  ask.value = words; look();
  if (!find.open) find.showModal();
  ask.focus();
}
function look() {
  folded ??= all!.map((e) => ({ name: fold(e.t), more: fold(`${e.note ?? ''} ${e.more ?? ''}`) }));
  const words = split(ask.value).map((w) => known(w, (x, cut) => folded!.some((f) => [f.name, f.more].some((text) => (cut ? opens(text, x) : text.includes(x))))));
  const score = (k: number) => {
    const { name, more } = folded![k];
    let s = 0;
    for (const w of words) { const i = name.indexOf(w); if (i === 0) s += 5; else if (i > 0) s += begins(name, i) ? 3 : 1; else if (more.includes(w)) s += 0.5; else return 0; }
    return s;
  };
  const hits = words.length ? all!.map((e, i) => ({ e, i, s: score(i) })).filter((h) => h.s > 0).sort((p, q) => q.s - p.s || p.i - q.i).slice(0, 40).map((h) => h.e) : all!.filter((e) => e.group === 'Sheets' || e.group === 'Do');
  const by = new Map<string, Entry[]>();
  for (const h of hits) by.set(h.group, [...(by.get(h.group) ?? []), h]);
  list.replaceChildren(); shown = [];
  for (const [group, es] of by) {
    const h = document.createElement('h3'); h.textContent = t(group); list.append(h);
    for (const e of es.slice(0, words.length ? 7 : 20)) {
      const row = document.createElement(e.href ? 'a' : 'button'); row.setAttribute('role', 'option'); row.tabIndex = -1; row.id = `find-${shown.length}`;
      if (e.href) (row as HTMLAnchorElement).href = e.href; else (row as HTMLButtonElement).type = 'button';
      const name = document.createElement('span'); name.textContent = e.t; row.append(name);
      if (e.note) { const n = document.createElement('small'); n.textContent = e.note; row.append(n); }
      const k = shown.length;
      row.addEventListener('pointermove', () => point(k, false));
      row.addEventListener('click', () => { find.close(); if (e.act) acts[e.act](); });
      list.append(row); shown.push(row);
    }
  }
  if (!hits.length) { const p = document.createElement('p'); p.className = 'find-none'; p.textContent = t('Nothing on this site has these words. Try fewer of them, or ask on GitHub.'); list.append(p); }
  at = -1; point(0); list.scrollTop = 0;
}
function point(k: number, scroll = true) {
  if (!shown.length || k === at) return;
  shown[at]?.classList.remove('at'); shown[at]?.setAttribute('aria-selected', 'false');
  at = (k + shown.length) % shown.length;
  shown[at].classList.add('at'); shown[at].setAttribute('aria-selected', 'true'); ask.setAttribute('aria-activedescendant', shown[at].id);
  if (scroll) shown[at].scrollIntoView({ block: 'nearest', behavior: 'instant' });
}
ask.addEventListener('input', look);
find.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown') point(at + 1); else if (e.key === 'ArrowUp') point(at - 1); else if (e.key === 'Enter') shown[at]?.click(); else return;
  e.preventDefault();
});
find.addEventListener('click', (e) => { if (e.target === find) find.close(); });
tool('find').addEventListener('click', () => openFind());
tool('menu').addEventListener('click', () => openFind());

/* The marker. What you mark on a sheet stays marked: the place is kept as the letters it covers. */
type Mark = { path: string; s: number; e: number; q: string };
const main = $('#main'), key = 'marks', canMark = 'highlights' in CSS && typeof Highlight === 'function';
const load = (): Mark[] => { try { return JSON.parse(localStorage.getItem(key) ?? '[]'); } catch { return []; } };
const save = (m: Mark[]) => { try { localStorage.setItem(key, JSON.stringify(m)); } catch { /* kept for this sheet only */ } marks = m; paint(); };
let marks = load(), ranges = new Map<Mark, Range>(), pen = false, tip: HTMLElement | null = null;
const texts = () => {
  const w = document.createTreeWalker(main, NodeFilter.SHOW_TEXT, (n) => (n.parentElement!.closest('[data-live], .win, svg, script, style, noscript, button, select') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT)), out: Text[] = [];
  while (w.nextNode()) out.push(w.currentNode as Text);
  return out;
};
function paint() {
  const here = marks.filter((m) => m.path === location.pathname), nodes = texts(), whole = nodes.map((n) => n.data).join('');
  ranges = new Map();
  for (const m of here) {
    let s = m.s;
    if (whole.slice(m.s, m.e) !== m.q) { s = whole.indexOf(m.q); if (s < 0) continue; }
    const e = s + m.q.length, r = document.createRange(); let i = 0, from = false;
    for (const n of nodes) { const j = i + n.length; if (!from && s < j) { r.setStart(n, s - i); from = true; } if (e <= j) { r.setEnd(n, e - i); break; } i = j; }
    ranges.set(m, r);
  }
  CSS.highlights.set('marked', new Highlight(...ranges.values()));
  const c = $('.count', tool('pen')); c.hidden = !marks.length; c.textContent = String(marks.length);
}
function place(node: Node, off: number, nodes: Text[]) { // letters before this point
  let i = 0;
  const r = document.createRange(); r.setStart(node, off); r.collapse(true);
  for (const n of nodes) {
    if (n === node) return i + off;
    if (r.comparePoint(n, 0) > 0) return i;
    i += n.length;
  }
  return i;
}
const BLOCK = 'p, li, h1, h2, h3, h4, dt, dd, td, th, summary, figcaption, label';
const inWord = (c: string) => c === '_' || letter.test(c), whole = lang !== 'zh'; // no spaces, no whole words
function markSelection() {
  const sel = getSelection();
  if (!sel || sel.isCollapsed || !main.contains(sel.anchorNode)) return false;
  const r = sel.getRangeAt(0), nodes = texts(), from = place(r.startContainer, r.startOffset, nodes), to = place(r.endContainer, r.endOffset, nodes);
  // one stroke for each paragraph it went through
  const strokes: { b: Element; s: number; e: number }[] = []; let i = 0, all = '';
  for (const n of nodes) {
    const s = Math.max(from, i), e = Math.min(to, i + n.length), b = n.parentElement!.closest(BLOCK); i += n.length; all += n.data;
    if (s >= e || !b || !b.checkVisibility({ visibilityProperty: true, opacityProperty: true })) continue;
    const last = strokes[strokes.length - 1];
    if (last?.b === b) last.e = e; else strokes.push({ b, s, e });
  }
  const path = location.pathname; let kept = marks, some = false;
  for (let { s, e } of strokes) {
    while (s < e && /\s/.test(all[s])) s++;
    while (e > s && /\s/.test(all[e - 1])) e--;
    if (e <= s) continue;
    while (whole && s > 0 && inWord(all[s - 1]) && inWord(all[s])) s--;
    while (whole && e < all.length && inWord(all[e]) && inWord(all[e - 1])) e++;
    const over = kept.filter((m) => m.path === path && m.s < e && m.e > s);
    for (const m of over) { s = Math.min(s, m.s); e = Math.max(e, m.e); } // two strokes over each other are one
    kept = [...kept.filter((m) => !over.includes(m)), { path, s, e, q: all.slice(s, e) }]; some = true;
  }
  sel.removeAllRanges(); if (some) save(kept);
  return some;
}
const words = () => (marks.length ? t('{n} mark | {n} marks', { n: marks.length }) : t('Drag over any words. They stay marked, also when you come back.'));
function showTip() {
  if (!tip) {
    tip = document.createElement('div'); tip.className = 'tip'; tip.setAttribute('role', 'status'); tip.append(document.createElement('span'));
    const b = (name: string, f: () => void) => { const x = document.createElement('button'); x.type = 'button'; x.textContent = name; x.addEventListener('click', f); tip!.append(x); return x; };
    b(t('Show them'), showMarks).className = 'some'; b(t('Put it back'), () => usePen(false)); document.body.append(tip);
  }
  tip.firstElementChild!.textContent = words(); $('.some', tip).hidden = !marks.length;
}
function usePen(on = !pen) {
  pen = on; root.classList.toggle('marking', on); tool('pen').setAttribute('aria-pressed', String(on));
  if (on) { getSelection()?.removeAllRanges(); showTip(); } else if (tip) { const gone = tip; tip = null; gone.classList.add('leaving'); setTimeout(() => gone.remove(), still.matches ? 0 : 240); }
}
function showMarks() {
  const d = document.createElement('dialog'); d.className = 'find'; d.setAttribute('aria-label', t('Your marks'));
  d.innerHTML = `<div class="find-top"><h2 style="flex:1;font-size:1.5rem;line-height:3.75rem;letter-spacing:-.014em"></h2><button type="button" class="more" data-copy>${t('Copy all')}</button><button type="button" class="more" data-wipe>${t('Wipe them off')}</button><button type="button" class="more" data-close>${t('Close')}</button></div><div class="find-list"></div>`;
  const box = $('.find-list', d), title = $('h2', d);
  const fill = () => {
    title.textContent = marks.length ? t('What you marked') : t('Nothing is marked yet'); box.replaceChildren();
    $$('[data-copy], [data-wipe]', d).forEach((b) => { b.hidden = !marks.length; });
    for (const m of marks) { const a = document.createElement('a'); a.href = `${m.path}#marked-${m.s}`; a.innerHTML = '<span></span><small></small>'; a.children[0].textContent = m.q.replace(/\s+/g, ' '); a.children[1].textContent = m.path.slice(base.length); a.addEventListener('click', () => { d.close(); if (m.path === location.pathname) setTimeout(toMark); }); box.append(a); }
    if (!marks.length) box.innerHTML = `<p class="find-none">${t('Pick up the marker at the top right and drag over any words.')}</p>`;
  };
  $('[data-copy]', d).addEventListener('click', (e) => { copy(marks.map((m) => m.q.replace(/\s+/g, ' ')).join('\n\n')); (e.target as HTMLElement).textContent = t('Copied'); });
  $('[data-wipe]', d).addEventListener('click', () => { save([]); fill(); if (pen) showTip(); });
  $('[data-close]', d).addEventListener('click', () => d.close());
  d.addEventListener('click', (e) => { if (e.target === d) d.close(); });
  d.addEventListener('close', () => setTimeout(() => d.remove(), still.matches ? 0 : 200));
  fill(); document.body.append(d); d.showModal();
}
function toMark() {
  const s = /^#marked-(\d+)$/.exec(location.hash); if (!s) return;
  const r = [...ranges].find(([m]) => m.s === +s[1])?.[1]; if (r) scrollTo({ top: r.getBoundingClientRect().top + scrollY - innerHeight * 0.35 });
}
if (canMark) {
  const nib = encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path d="M22 3l7 7-11 11-7-7zM11 14l-5 9 3.500 3.500 8.500-5.500" fill="#e4f21a" stroke="#131215" stroke-width="1.500" stroke-linejoin="round"/></svg>');
  root.style.setProperty('--pen', `url("data:image/svg+xml,${nib}") 7 26, text`);
  tool('pen').addEventListener('click', () => usePen());
  document.addEventListener('pointerup', (e) => {
    if (!pen || (e.target as Element).closest('.tip, .head, dialog')) return;
    setTimeout(() => {
      if (markSelection()) return showTip();
      // a press on a mark takes it off
      const hit = [...ranges].find(([, r]) => [...r.getClientRects()].some((b) => e.clientX >= b.left && e.clientX <= b.right && e.clientY >= b.top && e.clientY <= b.bottom));
      if (hit) { save(marks.filter((m) => m !== hit[0])); showTip(); }
    });
  });
  document.addEventListener('click', (e) => { if (pen && (e.target as Element).closest('main a')) e.preventDefault(); }, true);
  paint();
  addEventListener('load', () => { paint(); toMark(); });
} else tool('pen').hidden = true;

const acts: Record<string, () => void> = { night: () => night(), pen: () => usePen(true), marks: showMarks };

addEventListener('keydown', (e) => {
  if (document.body.dataset.keys === 'taken' || e.defaultPrevented) return;
  if ((e.ctrlKey || e.metaKey) && latin(e) === 'k') { e.preventDefault(); openFind(); return; }
  if (e.key === 'Escape' && pen && !document.querySelector('dialog[open]')) usePen(false);
  if (typing(e) || document.querySelector('dialog[open]')) return;
  if (e.key === '/') { e.preventDefault(); openFind(); } else if (latin(e) === 'n') tool('night').click(); else if (latin(e) === 'm' && canMark) usePen();
});

/* The name at the foot. Its bolt holds the letters: without it they lean on each other. */
const sign = $('#sign'), pull = $<SVGGElement>('.pull', sign), letters = $$<SVGPathElement>('.letter', sign), said = $('#sign-note');
const lean = [[4, 0, 0], [7, 4, 1], [9, 10, 2], [14, 19, 3], [-15, -16, 4], [-10, -9, 3], [-9, -6, 2], [-6, -3, 1], [-7, -2, 1], [-5, 0, 0]]; // turn, sideways, down
const first = said.innerHTML;
let out = false, x = 0, y = 0, turn = 0;
const pose = (how: string) => { pull.style.transition = how; pull.style.transform = `translate(${x}px, ${y}px) rotate(${turn}deg)`; };
function hold(on: boolean) { // on: the bolt is in
  if (on !== out) return;
  out = !on;
  letters.forEach((l, i) => {
    const near = Math.abs(i - 3.5), [r, dx, dy] = lean[i];
    l.style.transition = still.matches ? 'none' : on ? `transform .32s ${near * 12}ms cubic-bezier(.3,0,.1,1)` : `transform .5s ${near * 38}ms cubic-bezier(.5,0,.4,1.35)`;
    l.style.transform = on ? '' : `translate(${dx}px, ${dy}px) rotate(${r}deg)`;
  });
  pull.setAttribute('aria-pressed', String(out)); pull.setAttribute('aria-label', out ? t('Put the bolt back into the name') : t('The bolt of the name. Pull it out'));
  if (out) said.textContent = t('Told you. Drop it back between the letters, or press it.'); else said.innerHTML = first;
}
const home = () => { x = y = turn = 0; pose(still.matches ? 'none' : 'transform .3s cubic-bezier(.3,0,.1,1)'); setTimeout(() => hold(true), still.matches ? 0 : 210); };
const fall = () => { y = 34; turn = 78; if (Math.abs(x) < 150) x = 0; pose(still.matches ? 'none' : 'transform .42s cubic-bezier(.5,0,.6,1.25)'); };
pull.addEventListener('pointerdown', (e) => {
  e.preventDefault(); pull.setPointerCapture(e.pointerId); pull.classList.add('held');
  const k = (sign.querySelector('svg') as SVGSVGElement).getScreenCTM()!.a, x0 = e.clientX - x * k, y0 = e.clientY - y * k; let far = 0;
  const go = (v: PointerEvent) => { x = (v.clientX - x0) / k; y = Math.min(60, (v.clientY - y0) / k); far = Math.max(far, Math.hypot(v.clientX - e.clientX, v.clientY - e.clientY)); turn = Math.max(-25, Math.min(25, x / 14)); pose('none'); if (Math.hypot(x, y) > 42) hold(false); };
  const end = () => {
    pull.classList.remove('held'); pull.removeEventListener('pointermove', go); pull.removeEventListener('pointerup', end); pull.removeEventListener('pointercancel', end);
    if (far < 5) { if (out) home(); else { y = -70; pose('transform .2s ease-out'); hold(false); setTimeout(fall, 330); } } else if (Math.hypot(x, y) < 75) home(); else fall();
  };
  pull.addEventListener('pointermove', go); pull.addEventListener('pointerup', end); pull.addEventListener('pointercancel', end);
});
pull.addEventListener('keydown', (e) => { if (e.key !== 'Enter' && e.key !== ' ') return; e.preventDefault(); if (out) home(); else { hold(false); fall(); } });
