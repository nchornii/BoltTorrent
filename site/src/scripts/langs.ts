// The globe in the head: its list closes like a menu, a chosen language is remembered, and a page in another language than the browser's says once that it could be read.
import { isLang, type Lang } from '../i18n/langs';
import { $, $$ } from './util';

const box = $<HTMLDetailsElement>('.langs details'), hint = $('.langs-hint'), now = document.documentElement.lang.split('-')[0];
const keep = (l: string) => { try { localStorage.setItem('lang', l); } catch { /* a private window keeps nothing */ } };
const kept = () => { try { return localStorage.getItem('lang'); } catch { return 'x'; } };
$$<HTMLAnchorElement>('[data-lang]').forEach((a) => a.addEventListener('click', () => { keep(a.dataset.lang!); if (location.hash) a.hash = location.hash; }));
addEventListener('pointerdown', (e) => { if (!box.contains(e.target as Node)) box.open = false; });
box.addEventListener('keydown', (e) => { if (e.key === 'Escape' && box.open) { e.stopPropagation(); box.open = false; $('summary', box).focus(); } });
box.addEventListener('focusout', (e) => { if (e.relatedTarget && !box.contains(e.relatedTarget as Node)) box.open = false; });

const mine = navigator.languages.map((l) => l.split('-')[0]).find(isLang) as Lang | undefined;
if (!kept() && mine && mine !== now) {
  const a = $<HTMLAnchorElement>('a', hint), to = $<HTMLAnchorElement>(`.langs-list [data-lang=${mine}]`, box);
  a.textContent = JSON.parse(hint.dataset.offer!)[mine]; a.lang = to.lang; a.href = to.getAttribute('href')!; a.addEventListener('click', () => keep(mine));
  $('button', hint).addEventListener('click', () => { keep(now); hint.hidden = true; $('summary', box).focus({ preventScroll: true }); });
  box.addEventListener('toggle', () => { if (box.open) hint.hidden = true; });
  hint.hidden = false;
}
