// The Classic look: menus, a toolbar, filters, a table and tabs with the details below (views/classic, details/pane.rs).
import { wordmark } from '../data/letters';
import { btn, caption, cx, dice, each, help, ic, key, pieceMap, pieces, when } from './kit';
import { speed, stateIcon, torrents, type Torrent } from './demo';

const kinds: Record<Torrent['kind'], [string, string]> = { disc: ['disc', 'blue'], archive: ['archive', 'violet'], film: ['film', 'pink'], music: ['music', 'amber'], code: ['code', 'cyan'] };
const words: Record<Torrent['state'], string> = { down: 'Downloading', queued: 'Queued', paused: 'Paused', up: 'Seeding', done: 'Limit reached' };
export const kindIcon = (k: Torrent['kind']) => `<span class="c-kind" style="--c:var(--hue-${kinds[k][1]})">${ic(kinds[k][0], 12)}</span>`;
const inf = '∞', no = '<em>—</em>';

/** Classic's title bar with its menus */
export const classicTitle = () => `<div class="c-title"><svg class="c-logo" viewBox="0 0 100 100" aria-hidden="true"><rect width="100" height="100" rx="22" fill="#e4f21a"/><path fill="#0a0a0b" transform="translate(20.4 14) scale(.715) translate(-256.95 0)" d="${wordmark.bolt}"/></svg><b>BoltTorrent</b><span class="menus">${each(['File', 'Edit', 'Torrent', 'View', 'Tools', 'Help'], (m) => `<span>${m}</span>`)}</span><span class="a-space"></span>${caption()}</div>`;
const tool = (icon: string, word = '', cls = '') => `<span ${cx('c-tool', cls, word && 'c-word')}>${ic(icon)}${word}</span>`, sep = '<i class="c-sep"></i>';
export const classicTools = (live = false) => `<div class="c-tools"><span class="c-add">${ic('plus')}Add torrent</span>${sep}${tool('link', 'Link', 'box')}${tool('telescope')}${tool('rss')}${sep}${live ? `<button type="button" class="c-tool c-word off" data-act="start" disabled>${ic('play')}Resume</button><button type="button" class="c-tool c-word" data-act="stop">${ic('pause')}Pause</button>` : tool('play', 'Resume', 'off') + tool('pause', 'Pause')}${tool('trash', 'Remove…')}${sep}${tool('circle-chevron-up', '', 'off')}${tool('circle-chevron-down')}${tool('folder-open')}<span class="a-space"></span>
<span class="c-find">${ic('search')}${live ? '<input type="text" placeholder="Filter torrents" aria-label="Filter torrents" autocomplete="off" spellcheck="false" />' : '<span>Filter torrents</span>'}${key('Ctrl+F')}<i>${ic('list-filter')}</i></span><span class="c-limits">${ic('arrow-down', 12)}<b>${inf}</b>${ic('arrow-up', 12)}<b>${inf}</b></span>${tool('settings')}</div>`;

export const statusFilters: [string, string, string, string, (t: Torrent) => boolean][] = [
  ['all', 'All', 'layers', '', () => true], ['active', 'Active', 'arrow-up-down', 'blue', (t) => t.down + t.up > 0], ['down', 'Downloading', 'circle-arrow-down', 'blue', (t) => t.state === 'down'], ['up', 'Seeding', 'circle-arrow-up', 'green', (t) => t.state === 'up'],
  ['done', 'Completed', 'circle-check', 'green', (t) => t.part === 1], ['stopped', 'Stopped', 'circle-pause', 'grey', (t) => t.state === 'paused' || t.state === 'done'], ['queued', 'Queued', 'clock', 'grey', (t) => t.state === 'queued'],
];
export const catFilters: [string, string, string, (t: Torrent) => boolean][] = [['linux', 'Linux', 'blue', (t) => t.cat === 'Linux'], ['video', 'Video', 'violet', (t) => t.cat === 'Video'], ['none', 'No category', '', (t) => !t.cat]];
const count = (f: (t: Torrent) => boolean) => torrents.filter(f).length;
/** The speeds of the last minutes, each direction in a half of its own with a scale of its own: how far its line is from the edge, every 3.2 px */
const downLine = [14.1, 14.3, 14.4, 14.4, 14.4, 15.1, 15.7, 16.2, 16.2, 15.4, 14.4, 14.4, 14.4, 14.4, 14.4, 13.7, 12.8, 13.2, 14.1, 14.3, 13.6, 12.2, 11.2, 10.5, 10.4, 10.4, 10.4, 9.1, 8, 7.7, 7.2, 6.1, 5.9, 5.8, 5.6, 5.6, 5.6, 5.2, 5.3, 5.1, 4.6, 4, 4, 3.7, 3.2, 2, 1.6, 1.6, 1.6, 1.4, 1.6, 1.9, 1.7, 1.5, 2, 2.4, 2.4, 2.4, 2, 2.1, 3.3, 4.8, 4.8];
const upLine = [23.2, 24.6, 25.2, 25.6, 27.1, 28, 28, 28, 29.2, 30.4, 30.4, 30.4, 30.4, 29.3, 28, 27.2, 27, 26.4, 26.6, 27, 25.8, 24.8, 24.8, 25.3, 24.1, 21.9, 20, 19.2, 18.4, 18.4, 19, 18.4, 17.4, 20.1, 25.2, 21.2, 17.6, 16.8, 15.3, 16.4, 20.4, 18, 14.4, 13.9, 13.6, 13.6, 13.6, 12.8, 12.8, 12.8, 12.8, 12.8, 12.8, 12.8, 12.8, 12, 12, 12.3, 12.8, 13.3, 13.9, 14.4, 14.4];
const curve = (v: readonly number[], up = 0) => v.map((y, i) => `${i ? 'L' : 'M'}${(i * 197.6 / (v.length - 1)).toFixed(1)} ${(y + up).toFixed(1)}`).join('');
export const classicSide = (live = false) => {
  const tag = live ? 'button type="button"' : 'span', end = live ? 'button' : 'span';
  const item = (id: string, mark: string, label: string, n: number, on = false) => `<${tag} ${cx('it', on && 'on')} data-filter="${id}"${when(live, ` aria-pressed="${on}"`)}>${mark}<span>${label}</span><small>${n}</small></${end}>`;
  const head = (t: string, plus = false) => `<span class="c-cap">${ic('chevron-down', 12)}<span>${t}</span>${when(plus, `<i>${ic('plus', 12)}</i>`)}</span>`, down = curve(downLine), up = curve(upLine, 34.4), side = (way: 'down' | 'up', v: string, peak: string) => `<span class="c-${way === 'down' ? 'd' : 'u'}">${ic(`arrow-${way}`, 12)}<b data-sum="${way}">${v}</b><small>peak ${peak}</small></span>`;
  return `<div class="c-side">${head('STATUS')}${each(statusFilters, ([id, t, icon, tone, f], i) => item(id, `<i class="${tone}">${ic(icon, 16, !i)}</i>`, t, count(f), !i))}${head('CATEGORIES', true)}${each(catFilters, ([id, t, c, f]) => item(id, c ? `<i class="sq" style="background:var(--hue-${c})"></i>` : `<i class="grey">${ic('circle-dashed')}</i>`, t, count(f)))}${head('TRACKERS')}${each(['eu.org', 'opentrackr.org', 'stealth.si'], (t) => item(`t-${t}`, `<i class="grey">${ic('globe')}</i>`, t, 8))}
<span class="a-space"></span><span class="c-pace">${side('down', '7.5 MB/s', '8.7 MB/s')}<svg viewBox="0 0 197.6 67.2" width="197.6" height="67.2" aria-hidden="true"><path class="fd" d="${down}V33.2H0z"/><path class="fu" d="${up}V34H0z"/><path class="c-rule" d="M0 .4H197.6M0 33.6H197.6M0 66.8H197.6"/><path class="ld" d="${down}"/><path class="lu" d="${up}"/></svg>${side('up', '1.3 MB/s', '2.4 MB/s')}</span></div>`;
};

const heads: [string, string][] = [['#', 'no'], ['Name', 'nm'], ['Size', 'sz'], ['Progress', 'pr'], ['Status', 'c-st'], ['Seeds', 'c-se'], ['Peers', 'pe'], ['Down', 'dn'], ['Up', 'up'], ['ETA', 'et'], ['Ratio', 'ra']];
const tone = (t: Torrent) => (t.state === 'down' ? 'blue' : t.part === 1 ? 'green' : 'grey');
export const classicRow = (t: Torrent, i: number, on = false, live = false) => {
  const [icon, solid] = stateIcon[t.state], busy = t.state === 'down' || t.state === 'up';
  return `<${live ? 'button type="button"' : 'div'} ${cx('c-row', on && 'on', `is-${t.state}`)} data-id="${t.id}"${when(live, ` aria-pressed="${on}"`)}><span class="no">${i + 1}</span><span class="nm">${kindIcon(t.kind)}<span>${t.name}</span></span><span class="sz">${t.size}</span><span ${cx('pr', tone(t), `s-${t.state}`)}><i><i style="width:${(t.part * 100).toFixed(1)}%"></i></i><b>${t.pct}</b></span><span class="c-st"><i class="${tone(t)}">${ic(icon, 16, solid)}</i>${words[t.state]}</span>
<span class="c-se">${busy ? `0 (${t.swarm[0]})` : no}</span><span class="pe">${busy ? `${t.peers} (${t.swarm[1]})` : no}</span><span class="dn">${t.down ? speed(t.down) : no}</span><span class="up">${t.up ? speed(t.up) : no}</span><span class="et">${t.left === '—' ? no : t.left === inf ? `<em>${inf}</em>` : t.left}</span><span class="ra">${t.ratio.toFixed(2)}</span></${live ? 'button' : 'div'}>`;
};
export const classicTable = (live = false, on = 'arch') => `<div class="c-table"><div class="c-head">${each(heads, ([t, c], i) => `<span class="${c}">${t}${when(!i, ic('chevron-up', 12))}</span>`)}</div>${each(torrents, (t, i) => classicRow(t, i, t.id === on, live))}</div>`;

const tabs: [string, string][] = [['General', 'info'], ['Log', 'notebook'], ['Trackers', 'server'], ['Peers', 'users'], ['HTTP sources', 'cloud'], ['Files', 'files'], ['Speed', 'gauge'], ['Options', 'settings-2']];
export type Tab = 'General' | 'Trackers';
/** The tracker tab is a table: what each of them reports stands in columns of its own */
const trackers = (t: Torrent) => {
  const r = dice(`tr${t.id}`), stands = t.state === 'paused' || t.state === 'done', part = (n: number, k: number) => Math.round(n * k * (.5 + r() * .5)), known: [string, number, number, string][] = [['open.stealth.si', 39, 0, 'in 15 min'], ['tracker.opentrackr.org', 62, 4, 'in 13 min'], ['tracker.torrent.eu.org', 30, 14, 'in 11 min']];
  const all = t.id === 'arch' ? known : known.map(([host], i): [string, number, number, string] => [host, part(t.swarm[0], .3), part(t.swarm[1], .5), i === 1 ? t.next : `in ${5 + Math.floor(r() * 22)} min`]);
  return `<div class="c-trackers"><div class="c-say"><b>All 3 trackers respond.</b>${btn('Announce now', { icon: 'megaphone', small: true })}</div><div class="c-tr hd"><span>Tracker${ic('chevron-up', 12)}</span><span>Status</span><span>Seeds</span><span>Peers</span><span>Next announce</span></div>
${each(all, ([host, seeds, peers, next]) => `<div class="c-tr"><span>${host}</span><span>${ic('circle-check')}Working</span><span>${seeds}</span><span>${peers}</span><span>${stands ? '—' : next}</span><i>${ic('trash', 12)}</i></div>`)}${btn('Add trackers…', { icon: 'plus', small: true })}</div>`;
};
const general = (t: Torrent) => {
  const speeds = [t.down && `↓ ${speed(t.down)}`, t.up && `↑ ${speed(t.up)}`].filter(Boolean).join(' · ') || '—', whole = t.part === 1;
  const facts: [string, string, boolean?][][] = [
    [['Time left', t.left], ['Downloaded', `${t.have} of ${t.size}`], ['Speed', speeds], ['Uploaded', t.sent], ['Ratio', `${t.ratio.toFixed(2)} → goal 2.00`, true], ['Category', t.cat ?? '—']],
    [['Seeds', `0 of ${t.swarm[0]}`, true], ['Peers', `${t.peers} of ${t.swarm[1]}`, true], ['Connections', `${t.peers} (of 128)`], ['Tracker', 'tracker.opentrackr.org · OK'], ['Next announce', t.next], ['Created', 'Sun, 20 Dec 2026']],
    [['Folder', `D:\\Downloads\\${t.name}`], ['Added', t.added], ['Seeding time', t.seeding], ['Pieces', `${t.pieces} × 4.0 MB (${t.done})`, true], ['Hash', t.hash], ['Private', 'no']],
  ];
  return `<div class="c-facts">${when(t.state === 'queued', `<div class="c-why">${ic('clock')}<span>${t.place === '1st in line' ? 'Next in the queue. 3 download at once.' : `Waiting in the queue, ${parseInt(t.place ?? '2') - 1} before it. 3 download at once.`}</span>${btn('Force start', { small: true })}</div>`)}<div class="bar"><span>Done</span><span ${cx('done', whole ? 'green' : t.state === 'paused' ? 'grey' : 'blue')}>${pieceMap(pieces(t.id, 220, t.part), 885, 1, 14, 0)}</span><b>${t.pct}</b></div><div class="bar"><span>Availability ${help()}</span><span ${cx('avail', t.avail === '0.00' && 'none')}></span><b>${t.avail}</b></div>
${when(t.state === 'done', `<span class="c-limit">${ic('circle-check')}Limit reached · ratio 2.00 of 2.00</span>`)}<div class="three">${each(facts, (col) => `<div>${each(col, ([a, b, q]) => `<span><span>${a}${when(q, ` ${help()}`)}</span><b>${b}</b></span>`)}</div>`)}</div><i class="a-scroll" style="top:0;height:158px"></i></div>`;
};
/** The details of one torrent below the table. In the live window General and Trackers can be pressed. */
export const classicPane = (t: Torrent, tab: Tab = 'General', live = false) => {
  const count: Record<string, string> = { Trackers: '3', Peers: t.peers ? String(t.peers) : '', 'HTTP sources': t.id === 'arch' || t.id === 'fedora' ? '2' : '' };
  return `<div class="c-pane" data-of="${t.id}"><div class="c-strip">${each(tabs, ([n, icon]) => { const on = n === tab, b = live && (n === 'General' || n === 'Trackers'); return `<${b ? `button type="button" data-tab="${n}" aria-pressed="${on}"` : 'span'} ${cx('c-t', on && 'on')}>${ic(icon, 16, on)}<span>${n}</span>${when(count[n], `<small>${count[n]}</small>`)}</${b ? 'button' : 'span'}>`; })}<span class="a-space"></span><em>${t.name}</em><i>${ic('panel-right')}</i><i>${ic('external-link')}</i><i>${ic('chevron-down')}</i></div>
${tab === 'Trackers' ? trackers(t) : general(t)}</div>`;
};
export const classicStatus = () => `<div class="c-status"><span>Torrents: <b>8</b> · 21.7 GB</span><i></i><span><i class="ok"></i>Connected · port <b>6881</b></span><i></i><span>DHT: <b>312</b> nodes</span><i></i><span class="c-d">${ic('arrow-down', 12)}<b data-sum="down">7.5 MB/s</b> (9.8 GB)</span><span class="c-u">${ic('arrow-up', 12)}<b data-sum="up">1.3 MB/s</b> (6.2 GB)</span><span class="a-space"></span><span>Free on D: <b>412 GB</b></span></div>`;
export const classicFrame = (body: string) => `${classicTitle()}${body}${classicStatus()}`;
export const classic = (live = false) => classicFrame(`${classicTools(live)}<div class="c-body">${classicSide(live)}<div class="c-main">${classicTable(live)}${classicPane(torrents[0], 'General', live)}</div></div>`);
