// The first screen answers a press; the drawings of the two warnings can be practised on; one switch for both systems.
import { stack } from '../../draw/download';
import { t, to } from '../../i18n/t';
import { $, $$, copy, run, still, wipe } from '../util';

const html = document.documentElement, page = $('.p-get'), radios = $$<HTMLInputElement>('input[name="g-os"]', page);
function system(os: string) { html.dataset.os = os; radios.forEach((r) => { r.checked = r.value === os; }); }
radios.forEach((r) => r.addEventListener('change', () => system(r.value))); system(html.dataset.os ?? 'windows');

/* A Mac with Chrome knows which chip it has. Safari and Firefox do not tell; there the two names in About This Mac do. */
type Data = { getHighEntropyValues?: (k: string[]) => Promise<{ architecture?: string }>; platform?: string };
const data = (navigator as Navigator & { userAgentData?: Data }).userAgentData;
if (data?.platform === 'macOS') data.getHighEntropyValues?.(['architecture']).then(({ architecture: a }) => {
  if (a !== 'arm' && a !== 'x86') return;
  html.dataset.chip = a === 'arm' ? 'arm' : 'intel'; $('#g-chip').textContent = a === 'arm' ? t('Your browser says it is Apple silicon.') : t('Your browser says it is an Intel.');
}).catch(() => {});

/* Press a file: its cubes go, and what to do next takes the place of the files */
const row = $('#g-row'), nows = $$('.g-now', page), size = $('.g-size', page);
function empty(a: HTMLElement, done: () => void) {
  const n = Number(a.dataset.n), paths = (['top', 'left', 'right', 'thin', 'thick'] as const).map((k) => [k, $(`.f-${k}`, a)] as const); let was = n;
  const set = (m: number) => { const s = stack(m); for (const [k, p] of paths) p.setAttribute('d', s[k] || 'M0 0'); };
  run(still.matches ? 0 : 700, (k) => { const m = Math.round(n * (1 - k)); if (m !== was) set(was = m); }, () => { done(); set(n); });
}
function next(id: string, href: string, focus: boolean) {
  const os = id === 'setup' || id === 'portable' ? 'windows' : id === 'arm' || id === 'intel' ? 'mac' : 'linux'; system(os);
  const fresh = !row.hidden; row.hidden = size.hidden = true;
  nows.forEach((n) => { n.hidden = n.id !== `g-now-${os}`; });
  const now = $(`#g-now-${os}`), zip = id === 'portable'; $('[data-file]', now).textContent = href.split('/').pop()!; $<HTMLAnchorElement>('[data-again]', now).href = href;
  if (os === 'windows') {
    const li = $('ol li', now); $('b', li).textContent = zip ? t('Unpack it, run bolttorrent.exe') : t('Open it');
    $('p', li).textContent = zip ? t('Nothing is installed. The files stay where you unpack them.') : t('It installs for your user only and puts a shortcut into the Start menu.');
  }
  if (os === 'linux') {
    const pack = id === 'deb' ? 'sudo apt install' : id === 'rpm' ? 'sudo dnf install' : '', [a, b, c] = $$('ol li', now), say = (li: HTMLElement, h: string, p: string) => { $('b', li).textContent = h; $('p', li).textContent = p; };
    if (pack) { say(a, t('Install it'), `${pack} ./${href.split('/').pop()!}`); say(b, t('Open it from the menu'), t('BoltTorrent stands there with its icon.')); say(c, t('A new version'), t('BoltTorrent tells you when one is out. Then you install its package over this one.')); }
    else { $('b', a).textContent = t('Allow it to run'); $('p', a).innerHTML = t('In its properties: Executable as a program. <a>See it drawn</a>').replace('<a>', '<a href="#start">'); say(b, t('Open it'), t('Leave the file where it can stay. It updates itself in that place.')); say(c, t('Put it into the menu'), t('Settings, General: let it open .torrent files. Then it stands in the menu with its icon.')); }
  }
  if (fresh) $$('.g-now-h, ol li', now).forEach((e, i) => void wipe(e, { wait: i * 45 }));
  if (focus) $('.g-now-h', now).focus({ preventScroll: true });
}
$$<HTMLAnchorElement>('a[data-build]', page).forEach((a) => a.addEventListener('click', (e) => {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
  const id = a.dataset.build!;
  if (row.hidden) next(id, a.href, e.detail === 0); else empty($(`a[data-build="${id}"]`, row), () => next(id, a.href, e.detail === 0));
}));
$$('[data-back]', page).forEach((b) => b.addEventListener('click', () => { nows.forEach((n) => { n.hidden = true; }); row.hidden = size.hidden = false; $$('li', row).forEach((e, i) => void wipe(e, { wait: i * 45 })); $('a', row).focus({ preventScroll: true }); }));

/* On a phone: hand the link on, with the phone's own sheet where it has one */
const share = $('#g-share'), word = $('b', share), more = $('span', share), here = new URL(to('/download/'), location.href).href, canShare = 'share' in navigator;
if (canShare) { word.textContent = t('Share the link'); more.textContent = t('Your phone asks where it should go'); }
share.addEventListener('click', async () => {
  if (canShare) { try { await navigator.share({ title: 'BoltTorrent', url: here }); return; } catch (e) { if ((e as Error).name === 'AbortError') return; } }
  await copy(here); word.textContent = t('Copied'); more.textContent = t('Now paste it where your computer will find it');
});

$$('button[data-copy]', page).forEach((b) => { const was = b.textContent; let wait = 0; b.addEventListener('click', () => { copy(b.dataset.copy!); b.textContent = t('Copied'); clearTimeout(wait); wait = window.setTimeout(() => { b.textContent = was; }, 1600); }); });

/* The warnings. Each has its steps; the list beside the drawing shows which one you are at. */
const lit: Record<string, number[]> = { windows: [1, 1, 2, -1], mac: [2, 2, 3], linux: [1, 2, 3] };
$$('.g-dlg', page).forEach((d) => {
  const os = d.dataset.dlg!, steps = $$(`.g-steps .for-${os} li`, page);
  const go = (n: number, focus = true) => {
    d.dataset.step = String(n);
    $$('[data-on]', d).forEach((e) => e.classList.toggle('now', e.dataset.on!.split(' ').includes(String(n))));
    steps.forEach((s, i) => s.classList.toggle('at', i === lit[os][n]));
    if (focus) ($$('.g-press', d).find((b) => b.offsetParent && b.dataset.go !== String(n)) ?? $$('button', d).find((b) => b.offsetParent))?.focus({ preventScroll: true });
  };
  d.addEventListener('click', (e) => { const b = (e.target as Element).closest<HTMLElement>('[data-go]'); if (b) go(Number(b.dataset.go)); });
  go(0, false);
});
