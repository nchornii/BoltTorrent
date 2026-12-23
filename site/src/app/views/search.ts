// The dialogs that look for torrents (views/search/, rss/): Search, RSS feeds with its items, and one of its rules.
import { btn, check, cx, dialog, each, field, ic, over, pick, when } from '../kit';
import { tablo } from '../tablo';

/** A square button that is only an icon */
const only = (icon: string, box = 28, size = 16) => `<i class="rf-only" style="width:${box}px;height:${box}px">${ic(icon, size)}</i>`;
/** The words of the tabs of both dialogs: a count after the name, then what else stands there */
const tab = (on: boolean, t: string, count = '', more = '') => `<span ${cx('rf-tab', on && 'on')}>${t}${when(count, `<small>${count}</small>`)}${more}</span>`;
const thumb = (top: number, h: number) => `<i class="a-thumb" style="top:${top}px;height:${h}px"></i>`;

const found: [string, string, string, string, string][] = [
  ['ubuntu-24.04.1-desktop-amd64.iso', '6.1 GB', '2140', 'LinuxTracker', '18 Sep'],
  ['Ubuntu 24.04.1 Desktop amd64', '6.1 GB', '1890', 'Jackett · Internet Archive', '16 Dec'],
  ['Ubuntu 24.10 Server amd64', '2.7 GB', '640', 'Jackett · LinuxTracker', '9 Dec'],
  ['ubuntu-24.10-live-server-amd64.iso', '2.7 GB', '512', 'LinuxTracker', '30 Oct'],
  ['kubuntu-24.04.1-desktop-amd64.iso', '4.2 GB', '188', 'LinuxTracker', '19 Sep'],
  ['Ubuntu 24.04 LTS Desktop (a mirror of the<br />university, with the release notes in Russian and…', '6.0 GB', '41', 'Open Films', '25 Aug'],
];
export const search = () => over(tablo(), dialog({
  t: 'Search', w: 1100, cls: 'rf rf-find',
  body: `<div class="rf-ask"><span class="rf-box">${ic('search')}<span>ubuntu</span>${ic('history', 12)}</span>${pick('All categories', 148, 36)}<span class="a-dbtn main tall">${ic('search')}Search</span></div>
<div class="rf-tabs">${tab(false, 'big buck bunny', '1', only('x', 18, 12))}${tab(true, 'ubuntu', '6', only('x', 18, 12))}</div>
<div class="rf-sift">${field('', { ph: 'Filter by name', w: 245, h: 30 })}${btn('Filters', { icon: 'funnel', kind: 'ghost', small: true })}</div>
<div class="rf-table"><div class="hd"><span>Name</span><span>Size</span><span class="by">${ic('chevron-down', 12)}Seeds</span><span>From</span><span>Date</span><span></span></div>${each(found, ([name, size, seeds, from, date]) => `<div><b>${name}</b><span>${size}</span><span><b>${seeds}</b></span><span class="dim">${from}</span><span class="dim">${date}</span><span class="acts">${only('download')}</span></div>`)}</div>`,
  foot: `<span class="sum">6 results</span>${btn('Where to search…', { icon: 'globe', kind: 'ghost' })}`,
}));

/** A line of the tree on the left: how deep it lies, its sign, how many of its items are new */
const line = (depth: number, icon: string, name: string, fresh = '', cls = '') => `<div ${cx('rf-feed', cls)} style="padding-left:${8 + depth * 14}px">${when(icon, ic(icon))}<b>${name}</b>${when(fresh, `<small>${fresh}</small>`)}</div>`;
const feeds = `<div class="rf-side">${line(0, '', 'All feeds', '11', 'all')}${line(0, 'folder', 'Linux', '2')}${line(1, 'rss', 'DistroWatch torrents', '2')}${line(0, 'folder', 'Films', '9')}${line(1, 'folder', 'Series', '7')}${line(2, 'rss', 'Open Movie series', '7')}${line(1, 'rss', 'Internet Archive films', '2')}${line(0, 'triangle-alert', 'Tracker news', '', 'bad')}${line(0, 'plus', 'Add a feed', '', 'plus')}
<div class="rf-every"><span>Every</span>${pick('30 min', 82, 28)}${only('refresh-cw', 28, 12)}<span class="a-space"></span>${only('folder-plus', 28, 12)}</div></div>`;

const items: [string, string, string, string, 'new' | 'read' | 'got'][] = [
  ['Open Movie S01E04 1080p WEB', 'Open Movie series', '1.3 GB', 'today at 09:13', 'new'],
  ['Paper Boats S02E06 1080p WEB-DL<br />NordVoice', 'Open Movie series', '1.6 GB', 'today at 08:13', 'new'],
  ['Fedora Workstation 43 Live x86_64', 'DistroWatch torrents', '2.4 GB', 'today at 07:13', 'got'],
  ['Night of the Living Dead (1968)', 'Internet Archive films', '1.3 GB', 'today at 05:13', 'new'],
  ['Open Movie S01E03 1080p x265', 'Open Movie series', '614 MB', 'today at 03:13', 'new'],
  ['Open Movie S01E03 1080p WEB', 'Open Movie series', '1.2 GB', 'today at 02:13', 'new'],
  ['Debian 12.9 DVD amd64', 'DistroWatch torrents', '3.9 GB', 'yesterday at 23:13', 'new'],
  ['Linux Mint 22.1 Cinnamon', 'DistroWatch torrents', '2.9 GB', 'yesterday at 14:13', 'new'],
  ['Nosferatu (1922), restored', 'Internet Archive films', '922 MB', 'yesterday at 08:13', 'read'],
  ['Paper Boats S02E05 1080p WEB-DL', 'Open Movie series', '1.5 GB', 'yesterday at 08:13', 'new'],
];
const itemList = `<div class="rf-main"><div class="rf-of"><b>All feeds</b><span>18 items</span><span class="a-space"></span>${btn('Mark all as read', { icon: 'check-check', kind: 'ghost', small: true })}${field('', { ph: 'Filter by name', w: 201, h: 30 })}</div>
<div class="rf-table items"><div class="hd"><span>Name</span><span>Size</span><span>Published</span><span></span></div><div class="rf-roll">${each(items, ([name, feed, size, at, is]) => `<div><span ${cx('rf-title', is)}><b>${name}</b><small>${feed}</small></span><span>${size}</span><span>${at}</span><span class="acts">${is === 'got' ? `<span class="got">Downloaded${ic('check', 12)}</span>` : only('download')}</span></div>`)}${thumb(1, 268)}</div></div></div>`;
export const rss = () => over(tablo(), dialog({ t: 'RSS feeds', w: 1100, cls: 'rf rf-news', body: `<div class="rf-tabs">${tab(true, 'Items', '18')}${tab(false, 'Rules', '2')}</div><div class="rf-two">${feeds}${itemList}</div>` }));

const label = (t: string, control: string, hint = '') => `<div class="rf-f"><span>${t}</span>${control}${when(hint, `<small>${hint}</small>`)}</div>`;
const seg = (names: string[], on: number) => `<div class="a-seg">${each(names, (n, i) => `<span ${cx(i === on && 'on')}>${n}</span>`)}</div>`;
export const rules = () => over(tablo(), dialog({
  t: 'RSS feeds', w: 1100, cls: 'rf rf-one',
  body: `<div class="rf-back"><span>${ic('chevron-left')}Rules</span><b>Fedora releases</b></div><div class="rf-two"><div class="rf-edit">${label('Name', field('Fedora releases'))}${label('Words in the name', field('fedora', { mono: true }), 'All of them, in any order. | means “or”, ? any one character, * any text.')}${label('But without', field('beta|rc', { mono: true }), '720p|cam leaves out both.')}
<div class="rf-eps">${label('Episodes', seg(['All', 'Starting from', 'Some of them'], 0))}<div class="rf-on">${check(false, 'Each episode once')}</div></div>${label('From', seg(['All feeds', 'Chosen'], 1))}<div class="rf-boxes">${check(true, 'DistroWatch torrents')}${check(false, 'Internet Archive films')}${check(false, 'Open Movie series')}${check(false, 'Tracker news')}</div>${label('Category', pick('Linux', 123, 32))}${label('Save to', field(''))}</div>
${thumb(37, 326)}<div class="rf-fits"><b>Fits now: 1</b><div><span>Fedora Workstation 43 Live x86_64</span><small>downloaded before</small></div><span class="a-space"></span><p>${ic('refresh-cw')}New ones come by themselves: feeds are checked every 30 min.</p></div></div>`,
  foot: btn('Cancel') + btn('Save', { kind: 'off' }),
}));
