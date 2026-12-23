// Stills of trophies that come alive while they are pointed at, then finish their turn and rest.
import type { AnimationItem } from 'lottie-web';
import { $, $$, still } from './util';

export function filmsOnPoint(root: ParentNode) {
  for (const e of $$('[data-film]', root)) {
    const box = $('.film', e); let film: Promise<AnimationItem> | null = null, over = false;
    const on = async () => {
      over = true; if (still.matches) return;
      film ??= import('./trophy').then(async ({ trophy }) => {
        const d = document.createElement('div'); d.className = 'moving'; box.append(d);
        const f = await trophy(d, e.dataset.film!, { autoplay: false }); box.classList.add('live'); return f;
      });
      const f = await film; f.loop = true; if (over && f.isPaused) f.goToAndPlay(0, true);
    };
    const off = () => { over = false; film?.then((f) => { if (!over) f.loop = false; }); };
    e.addEventListener('pointerenter', on); e.addEventListener('pointerleave', off); e.addEventListener('focus', on); e.addEventListener('blur', off);
  }
}
