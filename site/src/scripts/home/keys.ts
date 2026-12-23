// Seven keys that lock each other, as on a tape deck. The pressed one shows its job in the real window. 1 to 7 on the keyboard press them too.
import { fill, get } from '../../app/lazy';
import { boxOf, drop, find, lift } from '../../app/part';
import { $, $$, narrow, onScreen, wipe } from '../util';

export function keys(root: HTMLElement) {
  const all = $$<HTMLButtonElement>('.key', root), panes = $$('.job', root), pics = $$('.job-pic', root);
  let now = 0, here = false;
  const win = (i: number) => $('.win', pics[i]);
  // A phone looks closer, at the part itself, but never cuts it
  const near = (i: number) => {
    const place = narrow.matches && find(win(i), pics[i].dataset.part!), inner = $('.job-in', pics[i]); if (!place) { inner.style.scale = inner.style.transformOrigin = ''; return; }
    const [x, y, w, h] = boxOf(place); inner.style.transformOrigin = `${((x + w / 2) / 1682) * 100}% ${((y + h / 2) / 1054) * 100}%`; inner.style.scale = String(Math.max(1, Math.min(1.5, (+pics[i].dataset.wide! * .9) / w)));
  };
  const light = (i: number) => { if (now === i) lift(win(i), pics[i].dataset.part!); };
  function press(i: number, focus = false) {
    if (i !== now) {
      const old = pics[now], pic = pics[i];
      all.forEach((b, k) => { b.setAttribute('aria-selected', String(k === i)); b.tabIndex = k === i ? 0 : -1; });
      panes.forEach((p, k) => { p.hidden = k !== i; }); void wipe(panes[i], { ms: 260 });
      pics.forEach((p) => p.classList.remove('under'));
      old.classList.remove('on'); old.classList.add('under'); pic.classList.add('on'); drop(win(i)); const last = now; now = i;
      const land = () => { drop(win(last)); light(i); };
      void fill(win(i)).catch(() => {}).then(() => near(i)).then(() => wipe(pic, { ms: 260, tight: true })).then(land, land);
    }
    if (focus) all[i].focus();
  }
  all.forEach((b, i) => {
    b.addEventListener('click', () => press(i));
    b.addEventListener('pointerenter', () => { void get(win(i).dataset.view!).catch(() => {}); });
    b.addEventListener('keydown', (e) => { const d = ({ ArrowRight: 1, ArrowLeft: -1 } as Record<string, number>)[e.key]; if (d) { e.preventDefault(); press((i + d + all.length) % all.length, true); } });
  });
  onScreen($('.job-pics', root), (v) => { if (v) { const i = now; fill(win(i)).then(() => near(i)).catch(() => {}); } }, '80% 0px');
  onScreen($('.job-pics', root), (v) => { here = v; if (v) setTimeout(() => { const i = now; fill(win(i)).then(() => light(i)).catch(() => {}); }, 300); }, '0px 0px -30% 0px');
  narrow.addEventListener('change', () => { pics.forEach((_, i) => near(i)); drop(win(now)); light(now); });
  addEventListener('keydown', (e) => {
    if (!here || e.ctrlKey || e.metaKey || e.altKey || (e.target as Element).closest?.('input, textarea, select, dialog')) return;
    const n = +e.key; if (n >= 1 && n <= all.length) { press(n - 1); all[n - 1].classList.add('down'); setTimeout(() => all[n - 1].classList.remove('down'), 160); }
  });
}
