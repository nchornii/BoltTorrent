// Windows that are drawn only when they are about to be seen: <Window view="…" lazy /> leaves an empty frame, and this puts the window into it.
// It comes from the view's own page, /window/<view>/, once for each view. The program speaks English and Russian, so /ru/window/<view>/ is the only other one.
import { base } from '../i18n/base';
import { icons } from './kit';

const pages = new Map<string, Promise<HTMLElement>>();
export const get = (view: string) => {
  let page = pages.get(view);
  if (!page) {
    page = fetch(`${base}${document.documentElement.lang === 'ru' ? '/ru' : ''}/window/${view}/`).then((r) => { if (!r.ok) throw new Error(`${r.status} ${view}`); return r.text(); }).then((t) => new DOMParser().parseFromString(t, 'text/html').querySelector<HTMLElement>('.app')!);
    pages.set(view, page);
  }
  return page;
};
/** Draws the window of an empty frame. Calling it again does nothing. */
export async function fill(win: HTMLElement) {
  if (!win.hasAttribute('data-lazy')) return;
  const app = document.importNode(await get(win.dataset.view!), true); if (!win.hasAttribute('data-lazy')) return;
  const live = win.getAttribute('role') === 'group'; // a window that answers, drawn late
  app.classList.toggle('live', live); app.inert = !live; if (win.dataset.side) app.dataset.side = win.dataset.side;
  if (!icons.at) app.querySelectorAll('use').forEach((u) => u.setAttribute('href', u.getAttribute('href')!.replace(/^[^#]+/, '')));
  win.removeAttribute('data-lazy'); win.append(app); if (live) (await import('./live')).wake(win);
}
const near = new IntersectionObserver((seen) => { for (const e of seen) if (e.isIntersecting) { near.unobserve(e.target); void fill(e.target as HTMLElement).catch(() => {}); } }, { rootMargin: '80% 20%' });
/** Fills each frame under root when it comes near the screen. Those marked data-lazy="wait" are filled by hand. */
export const watch = (root: ParentNode = document) => root.querySelectorAll<HTMLElement>('.win[data-lazy=""]').forEach((w) => near.observe(w));
