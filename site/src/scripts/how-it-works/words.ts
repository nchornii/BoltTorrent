// A word that can be looked up: point at it, focus it or tap it, and what it means stands beside it. The link still leads to the list.
import { $$ } from '../util';

export function lookUp(root: HTMLElement) {
  const note = document.createElement('div'); note.className = 'word-note'; note.id = 'word-note'; note.setAttribute('role', 'tooltip'); note.hidden = true; root.append(note);
  let of: HTMLElement | null = null, wait = 0;
  const show = (a: HTMLElement) => {
    clearTimeout(wait);
    const w = document.getElementById(`word-${a.dataset.word}`); if (!w) return;
    if (of !== a) { hide(); of = a; }
    note.replaceChildren(); const b = document.createElement('b'); b.textContent = w.querySelector('dt')!.textContent; note.append(b, ' ', w.querySelector('dd')!.textContent!);
    note.hidden = false; a.setAttribute('aria-describedby', 'word-note'); a.classList.add('on');
    const r = [...a.getClientRects()][0], box = note.getBoundingClientRect(), edge = 12;
    const left = Math.max(edge, Math.min(r.left - 10, document.documentElement.clientWidth - box.width - edge)), above = r.top - box.height - 8;
    note.style.left = `${left}px`; note.style.top = `${above > 70 ? above : r.bottom + 8}px`;
  };
  const hide = () => { clearTimeout(wait); note.hidden = true; if (of) { of.removeAttribute('aria-describedby'); of.classList.remove('on'); of = null; } };
  const later = () => { clearTimeout(wait); wait = window.setTimeout(hide, 160); };
  for (const a of $$('[data-word]', root)) {
    let touch = false;
    a.addEventListener('pointerenter', (e) => { if (e.pointerType !== 'touch') show(a); });
    a.addEventListener('pointerleave', (e) => { if (e.pointerType !== 'touch') later(); });
    a.addEventListener('pointerdown', (e) => { touch = e.pointerType === 'touch'; });
    a.addEventListener('focus', () => { if (a.matches(':focus-visible')) show(a); });
    a.addEventListener('blur', hide);
    a.addEventListener('click', (e) => {
      if (touch) { e.preventDefault(); touch = false; if (of === a) hide(); else show(a); return; }
      hide(); const w = document.getElementById(`word-${a.dataset.word}`); $$('.gl .lit', root).forEach((x) => x.classList.remove('lit')); w?.querySelector('dt span')?.classList.add('lit');
    });
  }
  note.addEventListener('pointerenter', () => clearTimeout(wait)); note.addEventListener('pointerleave', later);
  addEventListener('scroll', () => { if (of) hide(); }, { passive: true });
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && of) hide(); });
  document.addEventListener('pointerdown', (e) => { if (of && !(e.target as Element).closest('[data-word], .word-note')) hide(); });
}
