// The window in four looks that meet in one point. The visitor holds the point.
import { $, $$, Glide, clamp, mover, wake } from '../util';
const HOME: [number, number] = [0.5642, 0.5621]; // between two tiles of Tablo, and between two rows

export function looks(root: HTMLElement) {
  const pane = $('.pane', root), grip = $('.grip', root), tabs = $$<HTMLButtonElement>('[data-to]', root);
  const x = new Glide(1, 5.5), y = new Glide(1, 5.5);
  let seen = false;
  const go = (a: number, b: number) => { seen = true; x.to = a; y.to = b; for (const t of tabs) t.setAttribute('aria-pressed', String(t.dataset.to === `${a},${b}`)); wake(); };
  for (const b of tabs) b.addEventListener('click', () => { const [a, c] = b.dataset.to!.split(',').map(Number); if (x.to === a && y.to === c) go(...HOME); else go(a, c); });
  const point = (e: PointerEvent): [number, number] => { const r = pane.getBoundingClientRect(); return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height].map((v) => (v < 0.03 ? 0 : v > 0.97 ? 1 : v)) as [number, number]; };
  pane.addEventListener('pointerdown', (e) => {
    if (e.button || (e.pointerType === 'touch' && !grip.contains(e.target as Node))) return; // a finger scrolls the page, and drags only the handle
    e.preventDefault(); pane.setPointerCapture(e.pointerId); pane.classList.add('held'); grip.focus({ preventScroll: true }); go(...point(e));
  });
  pane.addEventListener('pointermove', (e) => { if (!pane.hasPointerCapture(e.pointerId)) return; x.w = y.w = 22; go(...point(e)); });
  const end = () => { pane.classList.remove('held'); x.w = y.w = 5.5; };
  pane.addEventListener('pointerup', end); pane.addEventListener('pointercancel', end);
  grip.addEventListener('keydown', (e) => {
    const d = ({ ArrowLeft: [-0.05, 0], ArrowRight: [0.05, 0], ArrowUp: [0, -0.05], ArrowDown: [0, 0.05] } as Record<string, number[]>)[e.key];
    if (d) { e.preventDefault(); go(clamp(x.to + d[0]), clamp(y.to + d[1])); }
  });
  // It opens by itself once, when half of the window is on the screen: until then it is the window from the tour above.
  new IntersectionObserver(([e], o) => { if (e.isIntersecting) { o.disconnect(); if (!seen) go(...HOME); } }, { threshold: 0.5 }).observe(pane);
  const show = () => { pane.style.setProperty('--x', x.v * 100 + '%'); pane.style.setProperty('--y', y.v * 100 + '%'); };
  mover((dt) => { const a = x.step(dt), b = y.step(dt); show(); return a || b; }); show();
}
