// The strip of versions, the piles above it and the stories below it: one version is open at a time.
import { capital, count, dot, join, t, to } from '../../i18n/t';
import { $, $$, clamp, copy, still, unfold } from '../util';
import { filmsOnPoint } from '../films';
import { piles, type Pile } from './piles';
import { reels } from './reels';

export function releases(root: HTMLElement) {
  const strip = $('.rel-strip', root), nav = $('nav', strip), cells = $$<HTMLAnchorElement>('nav a', strip), all = $('.rel-all', root), at = $('.rel-at', strip);
  const steps = $$<HTMLButtonElement>('.rel-step button', strip), have = $<HTMLSelectElement>('#rel-own', root), says = $('#rel-own-says', root);
  const ask = $('.rel-ask', root), read = $('.rel-read', root), where = $('.rel-where', read), what = $('.rel-what', read);
  const names = cells.map((c) => c.dataset.v!), pages = names.map((v) => document.getElementById(v)!), last = names.length - 1;
  const data: Pile[] = pages.map((p, i) => ({ v: names[i], sheets: $$('.rel-list li', p).map((li) => ({ li, group: li.dataset.group!, title: li.dataset.group === 'Fixed' ? t('Fixed') : li.closest('details')?.querySelector('summary b')?.textContent ?? '', text: $('p', li).textContent!.replace(/[:;：；]$/, dot()) })) }));
  // the list below shows the fixes first, a pile has them at its bottom
  for (const d of data) d.sheets = [...d.sheets.filter((s) => s.group !== 'Fixed'), ...d.sheets.filter((s) => s.group === 'Fixed')];
  let now = last, own = -1, pulled: HTMLElement | null = null, since: HTMLElement | null = null;

  const heap = piles($('.rel-fig', root), cells, data, {
    read(p, k) {
      const { v, sheets } = data[p], s = sheets[k]; pulled = s.li;
      const at = t('<b>{v}</b>, change {n} of {all}', { v, n: k + 1, all: sheets.length }); where.innerHTML = s.title ? join(dot(at), s.title) : at; what.textContent = s.text;
      read.hidden = false; ask.classList.add('aside'); cells.forEach((c, i) => c.classList.toggle('near', i === p));
    },
    rest() { read.hidden = true; ask.classList.remove('aside'); cells.forEach((c) => c.classList.remove('near')); },
    open(p, k) { show(p); mark(data[p].sheets[k].li); },
  });
  $('button', read).addEventListener('click', () => { const li = pulled; if (!li) return; heap.drop(); show(data.findIndex((d) => d.sheets.some((s) => s.li === li))); mark(li); });
  const lit = () => { heap.light((i) => (own >= 0 ? i > own : i === now)); cells.forEach((c, i) => c.classList.toggle('new', !!since && !since.hidden && i > own)); };
  const edge = () => { const c = cells[now]; if (since && !since.hidden) { at.style.cssText = `left:${cells[Math.min(own + 1, last)].offsetLeft}px;width:${nav.offsetWidth - cells[Math.min(own + 1, last)].offsetLeft}px`; } else at.style.cssText = `left:${c.offsetLeft}px;width:${c.offsetWidth}px`; };
  const stuck = () => strip.getBoundingClientRect().top <= $('.head').getBoundingClientRect().bottom + 1;
  const toTop = (smooth = false) => scrollTo({ top: all.getBoundingClientRect().top + scrollY - strip.offsetHeight - $('.head').offsetHeight, behavior: smooth && !still.matches ? 'smooth' : 'instant' });

  function turn(page: HTMLElement, way: number) {
    pages.concat(since ?? []).forEach((p) => p.classList.toggle('on', p === page));
    if (way && !still.matches) page.animate({ transform: [`translateX(${way * 9}%)`, 'none'], clipPath: [way > 0 ? 'inset(0 0 0 38%)' : 'inset(0 38% 0 0)', 'inset(0)'] }, { duration: 300, easing: 'cubic-bezier(.3,0,.1,1)' });
  }
  function show(i: number, { hash = true, move = true } = {}) {
    i = clamp(i, 0, last); const was = since && !since.hidden ? last + 1 : now, held = stuck();
    now = i; if (since) since.hidden = true;
    turn(pages[i], move ? Math.sign(i - was) : 0);
    cells.forEach((c, k) => (k === i ? c.setAttribute('aria-current', 'true') : c.removeAttribute('aria-current')));
    steps[0].disabled = i === 0; steps[1].disabled = i === last;
    edge(); lit();
    if (hash) history.replaceState(null, '', `#${names[i]}`);
    if (held) toTop();
  }
  /** Goes to a change in the list and runs the marker over it. */
  function mark(li: HTMLElement) {
    const d = li.closest('details'); if (d && !d.open) unfold(d);
    $$('.rel-list li.lit', root).forEach((x) => x.classList.remove('lit'));
    li.scrollIntoView({ block: 'center', behavior: still.matches ? 'instant' : 'smooth' });
    setTimeout(() => li.classList.add('lit'), still.matches ? 0 : 500);
  }

  cells.forEach((c, i) => c.addEventListener('click', (e) => { if (e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); if (!dragged) { show(i); if (!stuck()) toTop(true); } }));
  steps.forEach((b) => b.addEventListener('click', () => show(now + +b.dataset.by!)));
  // the strip can be dragged across, like the cursor of a slide rule
  let down = -1, dragged = false;
  nav.addEventListener('pointerdown', (e) => { if (e.pointerType === 'mouse' && e.button === 0) { down = e.clientX; dragged = false; } });
  addEventListener('pointermove', (e) => {
    if (down < 0) return;
    if (!dragged && Math.abs(e.clientX - down) > 8) { dragged = true; strip.classList.add('held'); }
    if (dragged) { const i = cells.findIndex((c) => { const b = c.getBoundingClientRect(); return e.clientX >= b.left && e.clientX < b.right; }); if (i >= 0 && i !== now) show(i); }
  });
  addEventListener('pointerup', () => { down = -1; strip.classList.remove('held'); setTimeout(() => { dragged = false; }); });
  nav.addEventListener('dragstart', (e) => e.preventDefault());
  addEventListener('keydown', (e) => {
    const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!d || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.defaultPrevented || (e.target as Element).closest('input, textarea, select, dialog, .foot')) return;
    const r = root.getBoundingClientRect(); if (r.bottom < innerHeight * 0.6) return;
    const inNav = nav.contains(document.activeElement); show(now + d); if (inNav) cells[now].focus({ preventScroll: true });
  });

  /* ---- which version have you got ---- */
  function missed() {
    own = have.value ? names.indexOf(have.value) : -1;
    if (own < 0) { says.textContent = t('Settings, General, Updates says it.'); if (since && !since.hidden) show(now, { move: false }); lit(); return; }
    const later = data.slice(own + 1), n = later.reduce((k, d) => k + d.sheets.length, 0);
    if (!later.length) { says.textContent = t('That is the newest one. You have missed nothing.'); show(last, { hash: false }); own = last; lit(); return; }
    const many = { n: later.length, count: count(later.length), changes: n, v: names[own] };
    says.innerHTML = join(t('{count} version has come out since, with {changes} changes. | {count} versions have come out since, with {changes} changes.', { ...many, count: capital(many.count) }), `<a href="#since">${t('See what you missed')}</a>`);
    since ??= Object.assign(document.createElement('article'), { className: 'rel-one rel-since', id: 'since' });
    since.setAttribute('aria-label', t('What came after {v}', many));
    since.innerHTML = `<header class="rel-bare cols"><h2 class="huge">${n}</h2><div class="ink"><p class="lead">${t('changes since {v}, in {count} version. The main ones are here, the newest first. | changes since {v}, in {count} versions. The main ones are here, the newest first.', many)}</p><p class="rel-meta"><a class="more" href="${to('/download/')}">${t('Get {v}', { v: names[last] })}</a></p></div></header><div class="cols rel-digest"></div>`;
    const box = $('.rel-digest', since);
    for (let i = last; i > own; i--) {
      const feats = $$('.rel-feat h3', pages[i]).map((h) => h.textContent!.replace(/…$/, ''));
      const list = feats.length ? feats : data[i].sheets.map((s) => s.text), d = document.createElement('section');
      d.innerHTML = `<h3 class="ink"><a href="#${names[i]}">${names[i]}</a></h3><ul class="${feats.length ? 'few' : ''}"></ul>`;
      for (const text of list) { const li = document.createElement('li'); li.textContent = text; $('ul', d).append(li); }
      const more = data[i].sheets.length - (feats.length || data[i].sheets.length);
      if (more > 0) { const p = document.createElement('p'); p.className = 'note ink'; p.innerHTML = `<a href="#${names[i]}">${t('All {n} changes', { n: data[i].sheets.length })}</a>`; d.append(p); }
      box.append(d);
    }
    all.append(since); since.hidden = false; cells.forEach((c) => c.removeAttribute('aria-current')); turn(since, 1); edge(); lit();
  }
  have.addEventListener('change', missed);

  /* ---- addresses such as #2.5.0 ---- */
  const go = (first = false) => {
    const h = decodeURIComponent(location.hash.slice(1)), i = names.indexOf(h);
    if (i >= 0) { show(i, { hash: false, move: !first }); requestAnimationFrame(() => toTop(!first)); }
    else if (h === 'since' && since) toTop(true);
  };
  root.addEventListener('click', (e) => { const a = (e.target as Element).closest('a'); if (!a || nav.contains(a) || !a.hash || a.pathname !== location.pathname) return; const h = a.hash.slice(1), i = names.indexOf(h); if (i < 0 && h !== 'since') return; e.preventDefault(); if (i >= 0) { show(i); toTop(true); } else { if (since?.hidden) missed(); toTop(true); } });
  addEventListener('hashchange', () => go());

  show(last, { hash: false, move: false }); if (location.hash) go(true);
  new ResizeObserver(edge).observe(nav);
  reels(root); filmsOnPoint(root);
  $$<HTMLButtonElement>('[data-copy]', root).forEach((b) => b.addEventListener('click', async () => { await copy(b.dataset.copy!); $('span', b).textContent = t('Copied. Now RSS, Add feed'); }));
  setTimeout(() => $('#rel-count').classList.add('lit'), 700);
  // a new load of the page must not start with an old answer in the list
  if (have.value) missed();
}
