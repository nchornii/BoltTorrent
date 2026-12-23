// The list and the small keyboard beside it. A line shows its keys, a key shows its lines.
import { combos, type Combo } from '../../data/keyboard-board';
import { t } from '../../i18n/t';
import { $, $$, onScreen } from '../util';
import { code, os } from './board';

const small = $('#kb-small'), cap = $('#kb-cap'), rows = $$('.kb-list li'), els = $$('.key', small);
let at = 0, wait = 0;
const modOf = (c: string) => /^(Control|Alt|Shift|Meta)(?:Left|Right)$/.exec(c)?.[1];
const put = <K extends keyof HTMLElementTagNameMap>(tag: K, textContent: string) => Object.assign(document.createElement(tag), { textContent });
const line = (c: Combo) => { const p = document.createElement('span'); c.parts.forEach((k, i) => { if (i && os !== 'mac') p.append('+'); p.append(put('kbd', k)); }); p.append(' ', put('b', t(c.d))); return p; };

function light(on: (c: string) => boolean, ids: Set<number>) {
  els.forEach((e, i) => e.classList.toggle('on', on(code(i)))); rows.forEach((r) => r.classList.toggle('on', ids.has(+r.dataset.id!)));
}
function pick(id: number, scroll = false) {
  at = (id + rows.length) % rows.length;
  const c = combos[os][at];
  light((k) => k === c.code || c.mods.some((m) => k === `${m}Left`), new Set([at])); cap.classList.add('one'); cap.replaceChildren(line(c));
  if (scroll) rows[at].scrollIntoView({ block: 'nearest' });
}
function key(i: number) {
  const k = code(i), mod = modOf(k), hits = combos[os].filter((c) => (mod ? (c.mods as string[]).includes(mod) : c.code === k));
  if (!hits.length) return;
  light((x) => x === k, new Set(hits.map((h) => h.id))); cap.classList.toggle('one', !mod && hits.length === 1);
  if (!mod) return cap.replaceChildren(...hits.map(line));
  const name = $(os === 'mac' ? 'b.m' : 'b.w', els[i]).firstChild!.textContent!, p = document.createElement('span');
  p.append(put('kbd', name), ' ', put('b', t('is part of {n} shortcut. | is part of {n} shortcuts.', { n: hits.length }))); cap.replaceChildren(p);
}
const soon = (f: () => void) => { clearTimeout(wait); wait = window.setTimeout(f, 50); };
rows.forEach((r, i) => { r.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse') soon(() => pick(i)); }); r.addEventListener('click', () => pick(i)); });
els.forEach((e, i) => { e.addEventListener('pointerenter', (v) => { if (v.pointerType === 'mouse') soon(() => key(i)); }); e.addEventListener('click', () => key(i)); });
small.addEventListener('pointerleave', (e) => { if (e.pointerType === 'mouse') soon(() => pick(at)); });
small.addEventListener('keydown', (e) => {
  const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
  if (d && !e.ctrlKey && !e.altKey && !e.metaKey) { e.preventDefault(); pick(at + d, true); }
});
const idle = () => els.forEach((e, i) => { const k = code(i), m = modOf(k); e.classList.toggle('idle', m ? m === 'Meta' && os !== 'mac' : !combos[os].some((c) => c.code === k)); });
addEventListener('kb-os', () => { idle(); pick(at); });
idle();
const byHash = () => { const i = /^#k(\d+)$/.exec(location.hash)?.[1]; if (i && rows[+i]) { pick(+i); rows[at].scrollIntoView({ block: 'center' }); } }; // a line the finder sent the reader to
addEventListener('hashchange', byHash); byHash();
const o = onScreen(small, (on) => { if (on) { pick(at); o.disconnect(); } }, '0px 0px -15% 0px');
