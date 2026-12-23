// A window that answers: pick a torrent, pause it, filter, find. The queue keeps the program's rule:
// three downloads at once, and when one stops, the next in line starts. Nothing moves by itself.
import { classicPane, classicRow, catFilters, statusFilters, type Tab } from './classic';
import { speed, torrents, type Torrent } from './demo';
import { base } from '../i18n/base';
import { icons } from './kit';
import { details, filters, hero, row } from './tablo';

const AT_ONCE = 3;
/** What a torrent does once it downloads: the demo has no such numbers for the two that stand still at first */
const run: Record<string, Partial<Torrent>> = {
  fedora: { line: '0 B of 2.4 GB · 18 min left · 12 peers', down: 2200, peers: 12, left: '18 min', swarm: [167, 19], avail: '7.02' },
  freesound: { line: '378 MB of 922 MB · 14 min left · 4 peers', down: 640, up: 12, peers: 4, left: '14 min', avail: '3.41' },
};
const place = (n: number) => `${n}${['st', 'nd', 'rd'][n - 1] ?? 'th'} in line`;
const still = { down: 0, up: 0, peers: 0 };
const mb = (t: Torrent) => parseFloat(t.size) * (t.size.endsWith('GB') ? 1024 : 1), minutes = (left: string) => { const [, h = '0', m = '0'] = /^(?:(\d+) h )?(\d+) min$/.exec(left) ?? []; return +h * 60 + +m; };
/** When the slowest of the running downloads will be done, as the tile of the queue says it */
const last = (list: Torrent[]): [string, string] => { const m = Math.max(0, ...list.filter((t) => t.state === 'down').map((t) => minutes(t.left))); return m < 60 ? [String(m), 'min left'] : [`${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}`, 'h left']; };

export function start(box: HTMLElement, onPick?: (id: string) => void) {
  const app = box.matches('.app') ? box : box.querySelector<HTMLElement>('.app'); if (!app || app.dataset.on) return; app.dataset.on = '';
  const classic = app.classList.contains('classic'), $ = <E extends Element = HTMLElement>(q: string) => app.querySelector<E>(q);
  const rows = $(classic ? '.c-table' : '.a-list'), field = $<HTMLInputElement>('input'); if (!rows) return;
  let list = torrents.map((t) => ({ ...t })), on = 'arch', filter = 'all', text = '', tab: Tab = 'General';
  // The same torrent in another state
  const as = (t: Torrent, state: Torrent['state']): Torrent => {
    const born = torrents.find((x) => x.id === t.id)!;
    if (state === 'paused') return { ...t, ...still, state, left: t.part === 1 ? '—' : '∞', line: t.part === 1 ? t.line.replace(/ · \d+ peers?$/, '') : t.part ? `${t.have} of ${t.size}` : `${t.size}, not started yet` };
    if (state === 'queued') return { ...t, ...still, state, left: '∞', line: t.part ? `${t.have} of ${t.size}` : `${t.size}, not started yet` };
    return { ...born, ...(state === 'down' ? run[t.id] : {}), state };
  };
  const queue = () => {
    let free = AT_ONCE - list.filter((t) => t.state === 'down').length;
    list = list.map((t) => (t.state === 'queued' && free > 0 ? (free--, as(t, 'down')) : t));
    let n = 0; list = list.map((t) => (t.state === 'queued' ? { ...t, place: place(++n) } : t));
  };
  const is = () => (classic ? (statusFilters.find((f) => f[0] === filter)?.[4] ?? catFilters.find((f) => f[0] === filter)?.[3]) : filters.find((f) => f[0] === filter)?.[2]) ?? (() => true);
  const shown = () => list.filter((t) => is()(t) && t.name.toLowerCase().includes(text.trim().toLowerCase()));

  const draw = () => {
    const was = document.activeElement as HTMLElement | null, key = was && app.contains(was) ? (was.dataset.id ? `[data-id="${was.dataset.id}"]` : was.dataset.act ? `[data-act="${was.dataset.act}"]` : was.dataset.tab ? `[data-tab="${was.dataset.tab}"]` : '') : '';
    const see = shown(), now = list.find((t) => t.id === on)!, sum = (f: (t: Torrent) => number) => list.reduce((a, t) => a + f(t), 0), down = sum((t) => t.down), up = sum((t) => t.up), peers = sum((t) => t.peers);
    const none = `<div class="a-none">Nothing in the list matches</div>`, all = see.map((t) => (classic ? classicRow(t, list.indexOf(t), t.id === on, true) : row(t, t.id === on, true))).join('') || none;
    if (classic) { rows.querySelectorAll('.c-row, .a-none').forEach((r) => r.remove()); rows.insertAdjacentHTML('beforeend', all); $('.c-pane')!.outerHTML = classicPane(now, tab, true); }
    else {
      rows.innerHTML = all; $('.a-details')!.outerHTML = details(now, true);
      const [d, u] = speed(down).split(' '), [a, b] = speed(up).split(' ');
      const rest = list.filter((t) => t.state === 'down' || t.state === 'queued'), whole = rest.reduce((a, t) => a + mb(t), 0);
      $('.a-hero')!.outerHTML = hero({ down: d, unit: u, up: a, upUnit: b, seeding: list.filter((t) => t.state === 'up').length, waiting: list.filter((t) => t.state === 'queued').length, active: list.filter((t) => t.state === 'down').length, last: Math.min(1, down / 7500), left: last(list), part: whole ? rest.reduce((a, t) => a + mb(t) * t.part, 0) / whole : 1 });
    }
    const say: Record<string, string> = { down: speed(down), up: speed(Math.round(up)), peers: String(peers), active: String(list.filter((t) => t.state === 'down').length) };
    app.querySelectorAll<HTMLElement>('[data-sum]').forEach((e) => { const v = say[e.dataset.sum!]; if (v !== undefined) e.textContent = v; });
    app.querySelectorAll<HTMLElement>('[data-filter]').forEach((b) => {
      const f = b.dataset.filter!, test = (classic ? [...statusFilters.map((x) => [x[0], x[4]] as const), ...catFilters.map((x) => [x[0], x[3]] as const)] : filters.map((x) => [x[0], x[2]] as const)).find((x) => x[0] === f)?.[1];
      b.classList.toggle('on', f === filter); b.setAttribute('aria-pressed', String(f === filter)); const n = b.querySelector('small'); if (n && test) n.textContent = String(list.filter(test).length);
    });
    if (classic) { const stopped = now.state === 'paused' || now.state === 'done'; app.querySelectorAll<HTMLButtonElement>('[data-act="start"], [data-act="stop"]').forEach((b) => { b.disabled = (b.dataset.act === 'start') !== stopped; b.classList.toggle('off', b.disabled); }); }
    tabs(); if (key) (app.querySelector<HTMLElement>(key + ':not(:disabled)') ?? app.querySelector<HTMLElement>('[data-act]:not(:disabled)'))?.focus({ preventScroll: true });
  };
  // One stop of the Tab key for the whole list; arrows walk it
  const tabs = () => { const all = [...rows.querySelectorAll<HTMLElement>('[data-id]')], here = all.find((r) => r.dataset.id === on) ?? all[0]; all.forEach((r) => (r.tabIndex = r === here ? 0 : -1)); };
  const pick = (id: string) => { on = id; draw(); onPick?.(id); };

  app.addEventListener('click', (e) => {
    const b = (e.target as Element).closest<HTMLElement>('button'); if (!b) return;
    if (b.dataset.id) return pick(b.dataset.id);
    if (b.dataset.tab) { tab = b.dataset.tab as Tab; return draw(); }
    if (b.dataset.filter) { filter = b.dataset.filter; return draw(); }
    if (b.dataset.act) {
      const t = list.find((x) => x.id === on)!, stopped = t.state === 'paused' || t.state === 'done', next: Torrent['state'] = stopped ? (t.part === 1 ? 'up' : 'queued') : 'paused';
      list = list.map((x) => (x.id === on ? as(x, next) : x)); if (t.id === 'bunny' && next === 'up') list = list.map((x) => (x.id === on ? { ...x, line: 'downloaded · sent 1.7 GB · 1 peer', up: 96, peers: 1 } : x));
      queue(); draw();
    }
  });
  rows.addEventListener('keydown', (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1, Home: -99, End: 99 }[e.key]; if (!step) return; e.preventDefault();
    const all = shown(), i = all.findIndex((t) => t.id === on), to = all[Math.max(0, Math.min(all.length - 1, i + step))]; if (to) { pick(to.id); app.querySelector<HTMLElement>(`[data-id="${to.id}"]`)?.focus({ preventScroll: true }); }
  });
  field?.addEventListener('input', () => { text = field.value; draw(); });
  field?.addEventListener('keydown', (e) => { if (e.key === 'Escape' && field.value) { e.stopPropagation(); field.value = text = ''; draw(); } });
  // The label stands on the whole field, so a press beside the words also reaches it
  field?.parentElement?.addEventListener('click', () => field.focus({ preventScroll: true }));
  tabs();
}
/** Takes the icons into the page: one that is drawn again from the file would blink */
let taken: Promise<void> | undefined;
export const takeIcons = () => (taken ??= fetch(`${base}/window/icons.svg`).then((r) => r.text()).then((t) => {
  const box = document.createElement('div'); box.hidden = true; box.innerHTML = t.slice(t.indexOf('<svg')); document.body.append(box); const from = icons.at; icons.at = '';
  document.querySelectorAll(`use[href^="${from}#"]`).forEach((u) => u.setAttribute('href', u.getAttribute('href')!.slice(from.length)));
}).catch(() => { taken = undefined; }));
export async function wake(root: ParentNode = document) {
  const russian = document.documentElement.lang === 'ru' ? await import('./russian') : undefined;
  root.querySelectorAll<HTMLElement>('.app.live').forEach((a) => { russian?.keep(a); start(a); void takeIcons(); });
}
