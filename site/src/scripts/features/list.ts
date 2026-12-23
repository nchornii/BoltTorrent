// The list: a finder that paints what it found, and one frame that shows the figure of the line you point at.
import { leftOut } from '../../data/features';
import { answers, cropOf, figNo, figures } from '../../data/features-figs';
import { fill } from '../../app/lazy';
import { boxOf, drop, find, lift, type Box } from '../../app/part';
import { lang, t } from '../../i18n/t';
import { fold, known as rooted, split } from '../search';
import { $, $$, narrow, onScreen, still } from '../util';

export function list(root: HTMLElement) {
  const ask = $<HTMLInputElement>('#fx-find', root), count = $('#fx-count', root), wipe = $('#fx-wipe', root), none = $('#fx-none', root), bar = $('#fx-bar', root), body = $('.fx-body', root);
  const groups = $$('.fx-group', root).map((e) => ({ e, h: $('h3', e), a: $(`.fx-index [data-g="${e.id}"]`, root), lines: $$('li', e).map((li) => { const own = $('.t', li); return { li, t: own, text: fold(own.textContent!), more: fold(li.dataset.more ?? '') }; }) }));
  const asks = answers.map((a) => ({ words: `${a.words} ${fold(t(a.words))}`.split(' '), a: t(a.a) }));
  const total = groups.reduce((n, g) => n + g.lines.length, 0), canPaint = 'highlights' in CSS && typeof Highlight === 'function';

  /* ---- the figure ---- */
  const fig = $('#fx-fig', root), side = $('.fx-side', root), views = $$('.fx-in', fig), cap = $('figcaption', fig), home = $('.fx-index', root);
  let now = views.find((v) => v.classList.contains('on'))!, chosen: HTMLElement | null = null, turn = 0;
  // Moves the window so that the part is seen, and tells what is seen. The window must be drawn.
  const lay = (v: HTMLElement, part: string): Box | undefined => {
    const at = find($('.win', v), part); if (!at) return;
    const box = boxOf(at), [mx, my, mw, mh] = box; let [x, y, w] = cropOf(v.dataset.fig!, box);
    if (narrow.matches) { // a small frame takes a closer look
      w = Math.min(w, Math.max(560, mw * 1.12, mh * 1.6 * 1.2));
      x = Math.min(Math.max(mx + mw / 2 - w / 2, 0), 1682 - w); y = Math.min(Math.max(my + mh / 2 - w / 3.2, 0), Math.max(0, 1054 - w / 1.6));
    }
    v.style.transform = `scale(${1682 / w}) translate(${(-x / 1682) * 100}%, ${(-y / 1054) * 100}%)`;
    return [x, y, w, w / 1.6];
  };
  const out = (v: HTMLElement, part: string, view = lay(v, part)) => { if (view) lift($('.win', v), part, { view, wide: v.offsetWidth }); };
  async function show(ref: HTMLElement, mine = true) {
    if (ref === chosen) return;
    const { fig: name, part } = ref.dataset as { fig: string; part: string }, v = views.find((x) => x.dataset.fig === name)!, me = ++turn;
    chosen?.classList.remove('on'); chosen?.closest('li')!.classList.remove('on'); chosen = ref;
    if (mine) { ref.classList.add('on'); ref.closest('li')!.classList.add('on'); }
    cap.innerHTML = '<b></b> <span></span>'; cap.children[0].textContent = t('Fig. {n}', { n: figNo.get(name)! }); cap.children[1].textContent = t(figures[name].t);
    const light = () => { if (me === turn) out(v, part); };
    const drawn = fill($('.win', v)).catch(() => {});
    if (v === now) { await drawn; return light(); }
    const old = now; now = v; v.style.transition = 'none'; drop($('.win', v));
    views.forEach((x) => { x.classList.toggle('on', x === v || x === old); x.classList.remove('over'); });
    v.classList.add('over');
    const land = () => { v.style.transition = ''; if (now !== v) return; views.forEach((x) => { x.classList.toggle('on', x === v); x.classList.remove('over'); if (x !== v) drop($('.win', x)); }); light(); };
    v.style.visibility = 'hidden'; await drawn; v.style.visibility = '';
    if (now !== v) { v.classList.remove('on', 'over'); return; }
    lay(v, part); if (still.matches) return land();
    v.animate({ clipPath: ['inset(0 0 100% 0)', 'inset(0)'] }, { duration: 220, easing: 'cubic-bezier(.3,0,.1,1)' }).finished.then(land, land);
  }
  // On a phone the figure opens under its line, elsewhere it has its own place beside the list
  const place = (li: HTMLElement | null) => { if (narrow.matches && li) li.append(fig); else if (!side.contains(fig)) side.insertBefore(fig, home); fig.classList.toggle('open', narrow.matches && !!li); };
  narrow.addEventListener('change', () => { place(null); chosen?.classList.remove('on'); chosen = null; });
  let wait = 0;
  for (const ref of $$('.ref', root)) {
    ref.addEventListener('focus', () => { if (!narrow.matches && ref.matches(':focus-visible')) show(ref); });
    ref.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse' && !narrow.matches) { clearTimeout(wait); wait = window.setTimeout(() => show(ref), 60); e.stopPropagation(); } });
  }
  for (const li of $$('li.has', root)) {
    li.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse' && !narrow.matches) { clearTimeout(wait); wait = window.setTimeout(() => { if (!li.contains(chosen)) show($('.ref', li)); }, 90); } });
    li.addEventListener('pointerleave', () => clearTimeout(wait));
    li.addEventListener('click', (e) => {
      const t = e.target as Element; if (t.closest('a, .fx-fig')) return;
      if (!getSelection()?.isCollapsed) return;
      const ref = t.closest<HTMLElement>('.ref') ?? $('.ref', li);
      if (narrow.matches && fig.parentElement === li && (chosen === ref || !t.closest('.ref'))) { place(null); chosen?.classList.remove('on'); li.classList.remove('on'); chosen = null; return; }
      show(ref); if (narrow.matches) place(li);
    });
  }
  const start = $('.ref', root);
  const near = onScreen(fig, (on) => { if (on) { near.disconnect(); const v = now; fill($('.win', v)).then(() => { if (!chosen) lay(v, start.dataset.part!); }).catch(() => {}); } }, '100% 0px');
  const seen = onScreen(fig, (on) => { if (on && !narrow.matches) { seen.disconnect(); setTimeout(() => { if (!chosen) void show(start, false); }, 300); } }, '0px 0px -25% 0px');

  /* ---- where you are in the list ---- */
  let here = '';
  const read = () => {
    if (narrow.matches) return;
    const y = bar.getBoundingClientRect().bottom + (root.classList.contains('asked') ? 40 : innerHeight * 0.22); // a filtered list is short: there the group at the top counts
    const g = groups.filter((g) => !g.e.hidden).reduce((p, c) => (c.e.getBoundingClientRect().top <= y ? c : p), groups.find((g) => !g.e.hidden) ?? groups[0]);
    if (g.e.id === here) return;
    const was = here; here = g.e.id;
    groups.forEach((x) => { x.a.toggleAttribute('data-here', x === g && !g.e.hidden); });
    // the figure follows the reader, unless he has picked one in this group
    const ref = $$('.ref', g.e).find((r) => !r.closest('[hidden]')); if (was && ref && !g.e.contains(chosen)) show(ref, false);
  };
  let tick = 0; addEventListener('scroll', () => { tick ||= requestAnimationFrame(() => { tick = 0; read(); }); }, { passive: true }); read();

  /* ---- the finder ---- */
  function look() {
    const q = fold(ask.value).trim(), ranges: Range[] = [];
    const known = asks.find((a) => a.words.includes(q)), own = (text: string, w: string) => (known && lang !== 'zh' ? text.split(/[^\p{L}\p{N}_-]+/u).includes(w) : text.includes(w)); // “ads” is not in “downloads”
    const words = split(ask.value).map((w) => rooted(w, (x) => groups.some((g) => own(fold(g.h.textContent!), x) || g.lines.some((l) => own(l.text, x) || own(l.more, x)))));
    let left = 0;
    for (const g of groups) {
      const title = fold(g.h.textContent!); let n = 0;
      for (const l of g.lines) {
        const hit = words.every((w) => own(l.text, w) || own(l.more, w) || own(title, w));
        l.li.hidden = !hit; if (hit) n++;
        if (hit && canPaint) for (const w of words) paint(l.t, l.text, w, ranges);
      }
      if (n && canPaint) for (const w of words) paint(g.h, title, w, ranges);
      g.e.hidden = !n; left += n; $('small', g.a).textContent = String(n); g.a.classList.toggle('none', !n);
    }
    if (canPaint) CSS.highlights.set('found', new Highlight(...ranges));
    count.textContent = words.length ? t('{n} of {all} lines', { n: left, all: total }) : t('{n} lines', { n: total });
    wipe.hidden = !words.length;
    // what is not in the program is said too
    const out = leftOut.find((o) => q.length > (lang === 'zh' ? 1 : 2) && (fold(o.t).includes(q) || fold(t(o.t)).includes(q) || (q === 'dlna' && /DLNA/.test(o.d)) || (/webrtc/.test(q) && /WebRTC/.test(o.d)) || (/^bep ?6$/.test(q) && /BEP 6/.test(o.d))));
    const p = $('.lead', none);
    none.hidden = !words.length || (!!left && !out && !known);
    if (!none.hidden) p.textContent = known ? known.a : out ? t('Left out: {what}. {why}', { what: t(out.t), why: t(out.d) }) : t('No line has “{ask}”. It is missing, or it goes by another name here.', { ask: ask.value.trim() });
    $('.fx-ask', none).hidden = !!left || !!known;
    root.classList.toggle('asked', !!words.length);
    if (narrow.matches) place(null);
    // the list has become shorter: its start stays under the finder
    const top = body.getBoundingClientRect().top, under = bar.getBoundingClientRect().bottom;
    if (top < under - 4) scrollBy({ top: top - under, behavior: 'instant' });
    here = ''; read();
    // and the figure is the one of the first line that is left
    const ref = words.length && !narrow.matches && $$('.ref', root).find((r) => !r.closest('[hidden]')); if (ref) show(ref, false);
  }
  const paint = (e: HTMLElement, text: string, w: string, out: Range[]) => {
    const n = e.firstChild; if (!(n instanceof Text)) return;
    for (let i = text.indexOf(w); i >= 0; i = text.indexOf(w, i + w.length)) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + w.length); out.push(r); }
  };
  ask.addEventListener('input', look);
  ask.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && ask.value) { e.preventDefault(); ask.value = ''; look(); }
    if (e.key === 'ArrowDown') { const r = $$('.ref', root).find((x) => !x.closest('[hidden]')); if (r) { e.preventDefault(); r.focus(); } }
  });
  // up and down walk through the lines that have a figure
  $('.fx-list', root).addEventListener('keydown', (e) => {
    const t = e.target as HTMLElement, d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0; if (!d || !t.matches('.ref')) return;
    const all = $$('.ref', root).filter((x) => !x.closest('[hidden]')), k = all.indexOf(t) + d; e.preventDefault(); if (k < 0) ask.focus(); else all[k]?.focus();
  });
  wipe.addEventListener('click', () => { ask.value = ''; look(); ask.focus(); });
  addEventListener('hashchange', () => { if (ask.value && groups.some((g) => '#' + g.e.id === location.hash && g.e.hidden)) { ask.value = ''; look(); $(location.hash).scrollIntoView(); } });
  if (ask.value) look(); // the browser keeps what was typed when you come back
}
