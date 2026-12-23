// A qBittorrent on another computer (views/remote/): a lilac bar instead of the program's own, and a table of what is there.
import { btn, caption, cx, each, ic, key, meter } from '../kit';

/** The words of a state, its icon, whether the icon is solid, whether the line steps back */
const states: Record<string, [string, string, boolean, boolean?]> = {
  down: ['Downloading', 'circle-arrow-down', true], lone: ['No peers yet', 'circle-arrow-down', false], meta: ['Reading link', 'hourglass', false], queued: ['Queued', 'clock', false, true],
  paused: ['Paused', 'circle-pause', false, true], seeds: ['Seeding', 'circle-arrow-up', true], limit: ['Limit reached', 'circle-check', false, true], error: ['Error', 'triangle-alert', false], check: ['Checking', 'scan-search', false],
};
type Line = [no: string, name: string, size: string, part: number, state: string, seeds: string, peers: string, down: string, up: string, left: string, ratio: string, cat: string];
const lines: Line[] = [
  ['1', 'debian-13.2.0-amd64-DVD-1.iso', '4.0 GB', 62, 'down', '14 (40)', '3 (9)', '6.3 MB/s', '420 KB/s', '4 min', '0.2×', 'linux'],
  ['2', 'Sintel (2010) 4K', '11.0 GB', 8, 'down', '17 (57)', '5 (14)', '3.0 MB/s', '96.0 KB/s', '56 min', '0.02×', 'films'],
  ['3', 'OpenStreetMap — Europe extract', '', 0, 'meta', '0 (74)', '0 (19)', '', '', '', '', ''],
  ['4', 'LibreOffice 26.2 for all systems', '2.0 GB', 34, 'queued', '0 (91)', '0 (24)', '', '', '', '0.01×', ''],
  ['5', 'Kdenlive lessons', '6.0 GB', 71, 'lone', '0 (108)', '0 (29)', '', '', '', '0.1×', ''],
  ['', 'Fedora-Workstation-Live-43.iso', '2.3 GB', 100, 'seeds', '0 (125)', '13 (34)', '', '1.2 MB/s', '', '2.4×', 'linux'],
  ['11', 'Blender Studio open files', '38.0 GB', 18, 'paused', '0 (210)', '0 (59)', '', '', '', '', ''],
  ['', 'archlinux-2026.12.01-x86_64.iso', '1.2 GB', 100, 'seeds', '0 (159)', '17 (44)', '', '310 KB/s', '', '14×', 'linux'],
  ['', 'Big Buck Bunny (2008) 4K', '9.0 GB', 100, 'seeds', '0 (142)', '15 (39)', '', '2.8 MB/s', '', '6.8×', 'films'],
  ['12', 'Photo archive 2019–2023', '182 GB', 93, 'error', '0 (227)', '0 (64)', '', '', '', '0.4×', ''],
  ['', 'Tears of Steel (2012)', '7.0 GB', 100, 'limit', '0 (193)', '0 (54)', '', '', '', '2.0×', 'films'],
  ['13', 'Field recordings, winter', '5.0 GB', 43, 'check', '0 (244)', '0 (69)', '', '', '', '0.9×', ''],
  ['', 'Project Gutenberg, the 2025 collection', '61.0 GB', 100, 'seeds', '0 (176)', '0 (49)', '', '', '', '1.1×', 'books'],
];
const cell = (c: string, t: string) => `<span class="${c}">${t}</span>`, qty = (t: string) => t.replace(/^(\S+) (.+)$/, '$1<small>$2</small>');
const line = ([no, name, size, part, state, seeds, peers, down, up, left, ratio, cat]: Line) => {
  const [words, icon, solid, dim] = states[state];
  return `<div ${cx('rq-row', dim && 'rq-dim', state === 'error' && 'rq-bad', `is-${state}`)}>${cell('no', no)}${ic(icon, 16, solid)}<span class="nm">${name}</span>${cell('sz', qty(size))}<span class="pg">${meter(part / 100)}<b>${part}%</b></span>${cell('wo', words)}${cell('sd', seeds)}${cell('pr', peers)}${cell('dl', qty(down))}${cell('ul', qty(up))}${cell('lf', left)}${cell('ra', ratio)}<span class="ct">${cat ? `<i class="rq-${cat}"></i>${cat}` : ''}</span></div>`;
};
const heads: [string, string][] = [['#', 'no'], ['Name', 'nm'], ['Size', 'sz'], ['Progress', 'pg'], ['Status', 'wo'], ['Seeds', 'sd'], ['Peers', 'pr'], ['Down', 'dl'], ['Up', 'ul'], ['Left', 'lf'], ['Ratio', 'ra'], ['Category', 'ct']];
const chips: [string, number][] = [['All', 13], ['Downloading', 6], ['Seeding', 4], ['Active', 5], ['Stopped', 2], ['With errors', 1]];

export const remote = () => `<div class="rq"><div class="rq-bar"><span class="rq-face">${ic('monitor')}Back to this computer</span><i class="rq-sep"></i><span class="rq-dish">${ic('satellite-dish')}</span><span class="rq-face rq-name"><i class="rq-ok"></i><b>Seedbox</b>${ic('chevron-down', 12)}</span><span class="rq-at">seedbox.example/qbittorrent · qBittorrent 5.3.1</span><span class="a-space"></span>${caption()}</div>
<div class="rq-page"><div class="rq-tools">${btn('Add torrent', { icon: 'plus', kind: 'main' })}<i class="rq-cut"></i>${each([['play', 'Resume'], ['pause', 'Pause'], ['trash', 'Remove'], ['ellipsis', 'More']], ([icon, t]) => btn(t, { icon, kind: 'ghost' }))}<span class="a-space"></span><span class="rq-find">${ic('search')}<span>Search</span>${key('Ctrl+F')}</span></div>
<div class="rq-chips">${each(chips, ([t, n], i) => `<span ${cx('a-chip', !i && 'rq-all', t === 'With errors' && 'rq-err')}>${t} <small>${n}</small></span>`)}${each(['Category', 'Tag'], (t) => `<span class="a-chip rq-pick">${t}${ic('chevron-down', 12)}</span>`)}</div>
<div class="rq-panel"><div class="rq-head">${each(heads, ([t, c]) => `<span class="${c}">${t}</span>`)}</div>${each(lines, line)}</div></div>
<div class="rq-status"><span class="rq-lit">${ic('arrow-down', 12)}<b>9.3 MB/s</b></span><span class="rq-lit rq-sent">${ic('arrow-up', 12)}<b>4.9 MB/s</b><small>of 20.0 MB/s</small></span><i class="rq-cut"></i><span>Sent 51.0 GB · received 38.0 GB</span><span class="a-space"></span><span>DHT: 412</span><i class="rq-cut"></i><span>812 GB free there</span><i class="rq-cut"></i><span class="rq-lit"><i class="rq-ok"></i>Reachable from outside</span></div></div>`;
