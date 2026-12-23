// The films of a version: a still until somebody points at one or presses its button, a still again when they leave or it is off the screen.
import { $, $$, onScreen, still } from '../util';

export function reels(root: ParentNode) {
  let now: (() => void) | null = null;
  for (const e of $$('[data-reel]', root)) {
    const button = $<HTMLButtonElement>('.rel-play', e), ms = +e.dataset.ms!; let file: Promise<Blob> | null = null, on = false, kept = false, url = '';
    const stop = () => { if (!on) return; on = kept = false; e.classList.remove('live'); button.setAttribute('aria-pressed', 'false'); $('.moving', e)?.remove(); $('.rel-run', e)?.remove(); URL.revokeObjectURL(url); if (now === stop) now = null; };
    const play = async () => {
      if (on) return;
      now?.(); now = stop; on = true; button.setAttribute('aria-pressed', 'true');
      file ??= fetch(e.dataset.reel!).then((r) => r.blob());
      const blob = await file; if (!on) return;
      // an address of its own for each showing: a film the browser knows would go on from where it was
      const film = new Image(); film.className = 'moving'; film.alt = ''; film.src = url = URL.createObjectURL(blob);
      await film.decode().catch(() => {}); if (!on) return;
      const run = document.createElement('i'); run.className = 'rel-run'; run.style.animationDuration = `${ms}ms`;
      e.append(film, run); e.classList.add('live');
    };
    e.addEventListener('pointerenter', (v) => { if (v.pointerType === 'mouse' && !still.matches) play(); });
    e.addEventListener('pointerleave', (v) => { if (v.pointerType === 'mouse' && !kept) stop(); });
    button.addEventListener('click', () => { if (on && (kept || still.matches || !matchMedia('(hover: hover)').matches)) stop(); else { play(); kept = true; } });
    onScreen(e, (v) => { if (!v) stop(); });
  }
}
