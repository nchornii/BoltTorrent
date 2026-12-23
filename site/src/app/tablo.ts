// The Tablo look with a torrent's details beside the list (title_bar.rs, hero/, list/header.rs, list/row.rs, details/panel/).
import { columns, cx, dot, each, help, ic, meter, pieceMap, pieces, statusBar, tag, titleBar, when } from './kit';
import { halfHour, speed, stateIcon, torrents, upHour, week, type Torrent } from './demo';

export const readout = (n: string, unit: string, big = false) => `<span ${cx('a-readout', big && 'big')}><b>${n}</b><span ${cx(/^[%×]$/.test(unit) && 'a-sign')}>${unit}</span></span>`;
const tile = (name: string, head: string, sub: string, body: string) => `<div class="a-tile" data-tile="${name}"><span class="t">${head}</span><span class="s">${sub}</span>${body}</div>`;

/** What the big tiles say; the live window works it out again when something stops. `left`: when the queue will be done; `part`: how much of it is here. */
export interface Sums { down: string; unit: string; up: string; upUnit: string; seeding: number; waiting: number; active: number; last: number; left: [string, string]; part: number }
export const demo: Sums = { down: '7.5', unit: 'MB/s', up: '1.3', upUnit: 'MB/s', seeding: 2, waiting: 1, active: 3, last: 1, left: ['1:16', 'h left'], part: .158 };
/** `chart`: what the wide tile draws, `w` px wide, and where its two ticks stand; `up`: the columns of the upload, `upW` px wide; `wide`: the tiles have room for more words */
export const hero = (s = demo, { v = halfHour as readonly number[], w = 344, marks = [283, 317], up = upHour as readonly number[], upW = 144, wide = false } = {}) => `<div ${cx('a-hero', wide && 'wide')}><div class="a-tile speed" data-tile="speed"><span class="row"><span class="t">Download</span><span class="a-space"></span><span class="span">30 min ${ic('chevron-down', 12)}</span><span class="s">peak ${wide ? '8.8' : '8.5'} MB/s</span></span>
<span class="row now">${readout(s.down, s.unit, true)}</span><span class="chart">${columns([...v.slice(0, -1), s.last], w, 38)}<i style="left:${marks[0]}px">${ic('check', 12)}</i><i class="old" style="left:${marks[1]}px">${ic('check', 12)}</i></span></div>
${tile('upload', 'Upload', `${s.seeding} seeding`, readout(s.up, s.upUnit) + `<span class="up">${columns(up, upW, 38)}</span>`)}
${tile('queue', 'Queue', `<span>${s.active} downloading</span>${when(s.waiting, `<span class="a-more"> · ${s.waiting} waiting</span>`)}`, `${s.active ? readout(...s.left) : `<span class="a-word">${s.waiting ? 'Waiting' : 'All done'}</span>`}<span class="a-space"></span>${meter(s.part)}<span class="then">Then: nothing${ic('chevron-down', 12)}</span>`)}
${tile('today', 'Today', 'received since midnight', readout('18.7', 'GB') + `<span class="days">${each(week, ([d, v], i) => `<span ${cx(i === 6 && 'now')}><i><b style="height:${v ? Math.max(4, v * 100) : 0}%"></b></i>${d}</span>`)}</span>`)}</div>`;

export const row = (t: Torrent, on = false, live = false) => {
  const [icon, solid] = stateIcon[t.state], fast = t.state === 'down' ? t.down : t.up, whole = t.part === 1;
  return `<${live ? 'button type="button"' : 'div'} ${cx('a-row', on && 'on', `is-${t.state}`)} data-id="${t.id}"${when(live, ` aria-pressed="${on}"`)}><span class="a-st">${ic(icon, 16, solid)}</span><span class="n"><span class="nm"><b>${t.name}</b>${when(whole && t.ratio >= 1, ic('shoot', 16, true))}${when(t.cat, tag(t.cat ?? ''))}</span><span class="l">${t.line}</span></span>
<span class="strip">${meter(whole ? t.given : t.part, 6, whole)}</span><span class="p">${whole ? `${t.ratio.toFixed(t.ratio < .1 ? 2 : 1)}×` : `${Math.floor(t.part * 100)}%`}</span><span ${cx('v', !fast && 'off')}>${fast ? `${t.state === 'down' ? '↓' : '↑'} ${speed(fast)}` : t.state === 'queued' ? t.place : t.state === 'paused' ? 'paused' : '—'}</span></${live ? 'button' : 'div'}>`;
};

export const filters: [string, string, (t: Torrent) => boolean][] = [['all', 'All', () => true], ['active', 'Active', (t) => t.state === 'down'], ['stopped', 'Stopped', (t) => t.state === 'paused' || t.state === 'done'], ['completed', 'Completed', (t) => t.part === 1]];
/** The one line over the list: what is shown on the left, its order, the search and the ways to new torrents on the right. `wide` has room for every word. */
export const listHead = (live = false, wide = false) => {
  const chip = live ? 'button type="button"' : 'span', end = live ? 'button' : 'span';
  const view = (icon: string, word: string, on: boolean) => `<span ${cx(on && 'on')}>${ic(icon, 16, on)}${when(wide, word)}</span>`, quiet = (icon: string, word: string, cls = '') => `<span ${cx('a-quiet', !word && 'round', cls)}>${ic(icon)}${when(word, `<span>${word}</span>`)}</span>`;
  return `<div ${cx('a-listhead', wide && 'wide')}><span ${cx('a-seg', !wide && 'glyphs')}>${view('rows', 'Rows', !wide)}${view('table-2', 'Table', wide)}</span><span class="chips">${each(filters, ([id, label, is], i) => `<${chip} ${cx('a-chip', !i && 'on')} data-filter="${id}"${when(live, ` aria-pressed="${!i}"`)}>${label} <small>${torrents.filter(is).length}</small></${end}>`)}</span>${quiet('tag', '')}<span class="a-space"></span>
${quiet('list-filter', '')}<span class="a-search">${ic('search')}${live ? '<input type="text" placeholder="Find in the list" aria-label="Find in the list" autocomplete="off" spellcheck="false" />' : '<span>Find in the list</span>'}${when(wide, '<span class="k">Ctrl+F</span>')}</span>${quiet('telescope', 'Find torrents', 'a-find')}${quiet('rss', wide ? 'RSS' : '')}<span class="a-add">${ic('plus')}Add</span></div>`;
};

const word: Record<Torrent['state'], string> = { down: 'Downloading', queued: 'Queued', paused: 'Paused', up: 'Seeding', done: 'Limit reached' };
/** The tabs of the details. A torrent of many files has them on a tab of their own; without it the rare ones stand under More. In Russian the words are longer, and more of them go there (the end of app.css). */
export const detailTabs = (on: string, files = 0) => `<div ${cx('tabs', files > 0 && 'full')}>${each(files ? ['General', 'Files', 'Log', 'Peers', 'Trackers', 'Options', 'More'] : ['General', 'Log', 'Peers', 'Trackers', 'Options', 'More'], (n) => `<span ${cx(n === on && 'on')} data-t="${n.toLowerCase()}">${n}${n === 'Files' ? `<small>${files}</small>` : n === 'More' ? ic('chevron-down', 12) : ''}</span>`)}</div>`;
const tabsOf = (t: Torrent, on: string) => detailTabs(on, t.files > 1 ? t.files : 0);
export const detailHead = (t: Torrent, tab = 'General') => {
  const whole = t.part === 1, runs = t.state === 'down' || t.state === 'up', side = (v: string, s: string) => `<span ${cx(s.startsWith('peer') && `n-${+v % 10 === 1 && v !== '11' ? 'one' : /(^|[^1])[2-4]$/.test(v) ? 'few' : 'many'}`)}><b>${v}</b>${s}</span>`;
  const rest = t.state === 'down' && t.down ? `· ↓ ${speed(t.down)}` : t.state === 'up' && t.up ? `· ↑ ${speed(t.up)} · ${t.peers} peer${t.peers === 1 ? '' : 's'}` : t.state === 'done' ? '· ratio 2.00 of 2.00' : '';
  return `<div class="top"><span class="eyebrow">DETAILS · ${t.what.toUpperCase()}<span class="a-space"></span><i>${ic('external-link')}</i><i>${ic('close')}</i></span><span class="title">${t.name}</span>
<span ${cx('state', !runs && 'still')}>${dot(runs)}<b>${word[t.state]}</b>${when(rest, `<span>${rest}</span>`)}</span>
<span class="sum">${whole ? readout(t.ratio.toFixed(t.ratio < .1 ? 2 : 1), '×', true) + side(t.sent, 'sent') + side(t.size, 'size') : readout(String(Math.floor(t.part * 100)), '%', true) + when(t.state === 'down', side(t.left, 'left')) + side(t.have, `of ${t.size}`)}${side(String(t.peers), t.peers === 1 ? 'peer' : 'peers')}</span></div>${tabsOf(t, tab)}`;
};
/** The buttons at the foot. One that is complete and stopped opens its folder, and the first round button starts it again; what plays has a clapperboard. */
export const detailFoot = (t: Torrent, live = false) => {
  const stopped = t.state === 'paused' || t.state === 'done', done = stopped && t.part === 1, plays = t.kind === 'film' || t.kind === 'music', v = t.state === 'down' ? t.down : t.up;
  const round = (icon: string, act = false) => (live && act ? `<button type="button" class="a-round" data-act="pause" aria-label="Resume">${ic(icon)}</button>` : `<span ${cx('a-round', icon === 'clapperboard' && 'watch')}>${ic(icon)}</span>`), check = done || !plays ? round('file-check') : '';
  return `<div class="act">${round(done ? 'play' : 'folder-open', done)}${when(plays, round('clapperboard'))}${check}${done ? `<span class="a-wide loud">${ic('folder-open')}Open folder</span>`
    : `<${live ? 'button type="button" data-act="pause"' : 'span'} ${cx('a-wide', stopped && 'resume')}><i>${ic(stopped ? 'play' : 'pause', 16, stopped)}</i>${stopped ? 'Resume' : 'Pause'}<small>${v ? `${t.state === 'down' ? '↓' : '↑'} ${speed(v)}` : ''}</small></${live ? 'button' : 'span'}>`}${round('ellipsis')}</div>`;
};
export const facts = (rows: [string, string, boolean?][]) => `<div class="a-facts">${each(rows, ([a, b, q]) => `<div><span>${a}${when(q, help())}</span><span>${b}</span></div>`)}</div>`;

/** The last half an hour, or the day, of one torrent: 30 or 24 columns, the most of them dark. A download has only the minutes since it was added. */
const past: Record<string, [columns: number[], axis: [string, string, string], says: string]> = {
  arch: [[.67, .78, .91, 1], ['30 min ago', '15', 'now'], '852 MB in 4 min, 3.5 MB/s on average'],
  osm: [[.79, .84, .78, .85, .91, .84, .77, .9, 1], ['30 min ago', '15', 'now'], '879 MB in 9 min, 1.6 MB/s on average'],
  kdenlive: [[.77, .76, .85, .92, .84, .76, .9, 1], ['30 min ago', '15', 'now'], '444 MB in 8 min, 948 KB/s on average'],
  fedora: [[], ['30 min ago', '15', 'now'], 'Nothing received in the last half hour'],
  freesound: [[1, 0], ['12:00', '00:00', 'now'], '378 MB in the last day, most at 10:00'],
  godot: [[.94, .92, .89, .99, 1, .76, .74, .72, .68, .63, .61, .7, .73, .63, .62, .75, .32, .67, .81, .89, .87, .72, .8, .81, .73, .67, .65, .74, .63, .52], ['30 min ago', '15', 'now'], '832 MB in the last 30 minutes, most 25–26 min ago'],
  sintel: [[.94, .92, .89, .99, 1, .76, .74, .72, .68, .63, .61, .7, .73, .63, .62, .75, .32, .67, .81, .89, .87, .72, .8, .81, .73, .67, .65, .74, .63, .52], ['30 min ago', '15', 'now'], '2.3 GB in the last 30 minutes, most 25–26 min ago'],
  bunny: [[.67, .59, .59, .59, .69, .64, .78, .95, .8, 1, .78, .81, .69, .57, 0, 0, 0, 0, 0, 0, .52, .57, .58, .5], ['12:00', '00:00', 'now'], '6.8 MB in the last day, most at 21:00'],
};
const chart = (t: Torrent, first = false) => {
  const [had, axis, says] = past[t.id], day = axis[0] === '12:00', n = day ? 24 : 30, v = [...Array<number>(n - had.length).fill(0), ...had], w = 350.4 / n, most = v.indexOf(1);
  const bars = each(v, (x, i) => { const h = x ? x * 81.6 : .8; return `<rect ${i === most ? 'class="now" ' : x ? '' : 'class="no" '}x="${(i * w).toFixed(2)}" y="${(81.6 - h).toFixed(2)}" width="${(w - 1.6).toFixed(2)}" height="${h.toFixed(2)}"${x ? ' rx="1.6"' : ''}/>`; });
  return `<span ${cx('a-sec', first && 'first')}>${t.part < 1 ? 'Download' : 'Upload'}<span class="a-space"></span><span class="a-seg spans">${each(['30 min', 'Day', 'Week', 'Month'], (s, i) => `<span ${cx(i === (day ? 1 : 0) && 'on')}>${s}</span>`)}</span></span><svg class="pace" viewBox="0 0 350.4 81.6" width="350.4" height="81.6" aria-hidden="true">${bars}</svg>
<span class="a-axis">${each(axis, (a) => `<span>${a}</span>`)}</span><span class="a-cap">${says}</span>`;
};
const place = (t: Torrent, first = false) => `<span ${cx('a-sec', first && 'first')}>Location</span><div class="a-facts tall"><div><span>Folder</span><span class="mono">D:\\Downloads\\${t.name.split(' — ')[0]}${when(t.name.includes(' — '), ` — ${t.name.split(' — ')[1]}`)}</span><i>${ic('folder-open')}</i><i>${ic('copy')}</i></div>
<div><span>${t.file ? 'File' : 'Files'}</span>${t.file ? `<span class="file"><span>${t.file}</span><small>${t.size}</small></span>` : `<span>${t.files} files</span><i>${ic('chevron-right')}</i>`}</div></div>`;
const about = (t: Torrent) => `<span class="a-sec">Torrent</span>${facts([['Swarm', `${t.swarm[0]} seeding · ${t.swarm[1]} downloading`, true], ['Tracker', `tracker.opentrackr.org<small>${t.replied}</small>`], ['Added', t.day], ['Seed up to', `<span class="a-seg goal">${each(['1×', '2×', '3×', '∞'], (n) => `<span ${cx(n === '2×' && 'on')}>${n}</span>`)}</span>`]])}`;
/** How many copies of itself a torrent gave away: the way to the next milestone, and what comes after it */
const copies = (t: Torrent) => {
  const next = (n: string, what: string, more: string) => `<span class="mile"><b>${n}</b><span>${what}</span><small>${more}</small></span>`, sprout = t.ratio >= 1;
  return `<span class="a-sec">Copies ${help()}<span class="a-space"></span>${when(sprout, `<span class="rank">${ic('shoot', 16, true)}Sprout</span>`)}</span>${sprout ? '<span class="road"><i class="was"></i><i></i><i></i></span><span class="ticks"><span>2×</span><b>5×</b><span>10×</span></span>' : `${meter(t.ratio)}<span class="ticks"><span>${ic('shoot', 12)}Sprout <b>1×</b></span></span>`}
<span class="a-cap">${sprout ? '2.6 GB more to 5×, once seeding goes on' : t.id === 'sintel' ? '1.3 GB more to the first full copy, about an hour' : '1.6 GB more to the first full copy, under an hour'}</span><span class="next">What comes next</span>${sprout ? next('10×', `${ic('tree')}Tree`, '6.8 GB more') + next('20×', '', '15.3 GB more') : next('2×', '', t.id === 'sintel' ? '5.7 GB more' : '3.3 GB more')}`;
};
/** The map of pieces stands below what is seen of the panel: part.ts rolls the panel to it when somebody asks for it */
const map = (t: Torrent) => `<div class="a-map"><span class="a-sec first">Pieces ${help()}</span>${pieceMap(pieces(t.id, 330, t.part), 350.4, 5, 8, 5)}<span class="a-cap">${t.done} of ${t.pieces} pieces${when(t.state === 'down', ` · the peers have ${Math.floor(+t.avail)} copies of each`)}</span></div>`;
const why = (t: Torrent) => `<div class="a-why">${ic('clock')}<span>${t.place === '1st in line' ? 'Next in the queue. 3 download at once.' : `Waiting in the queue, ${parseInt(t.place ?? '2') - 1} before it. 3 download at once.`}<span class="a-dbtn sm">Force start</span></span></div>`;
export const overview = (t: Torrent) => `<div class="body" data-roll><div>${t.state === 'queued' ? why(t) + place(t, true) + about(t) : t.part < 1 ? chart(t, true) + place(t) + about(t) + map(t) : place(t, true) + chart(t) + copies(t) + about(t)}</div></div>`;
export const details = (t: Torrent, live = false) => `<div class="a-details" data-of="${t.id}">${detailHead(t)}${overview(t)}<i class="a-scroll" style="top:189px;height:254px;--per:.34"></i>${detailFoot(t, live)}</div>`;

/** The frame of every view that keeps Tablo's list on the left: `list` and `side` are what stands in the two columns */
export const frame = (list: string, side: string, bar = titleBar(), status = statusBar()) => `${bar}<div class="a-body"><div class="a-main">${list}</div>${side}</div>${status}`;
export const list = (on = 'arch', live = false) => `${hero()}${listHead(live)}<div class="a-list">${each(torrents, (t) => row(t, t.id === on, live))}</div>`;
export const tablo = (live = false) => frame(list('arch', live), details(torrents[0], live));
