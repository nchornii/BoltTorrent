// Three more tabs of the details beside Tablo's list (details/files.rs, peers.rs, journal.rs): what is in a torrent, who it talks to, what has happened to it.
import { cx, each, ic, meter, tick, when } from '../kit';
import { torrents, type Torrent } from '../demo';
import { detailFoot, detailHead, frame, list } from '../tablo';

const [arch, , kdenlive] = torrents;
/** The panel with another body: `thumb` is where the bar of a long list stands and how high it is */
const panel = (cls: string, t: Torrent, tab: string, body: string, thumb = [0, 0]) =>
  frame(list(t.id), `<div ${cx('a-details', cls)}>${detailHead(t, tab)}<div class="body">${body}</div>${when(thumb[1], `<i class="a-scroll" style="top:${thumb[0]}px;height:${thumb[1]}px"></i>`)}${detailFoot(t)}</div>`);
const icon = (name: string, cls = '') => `<i ${cx('si-i', cls)}>${ic(name)}</i>`, choice = (label: string, w: number, cls = '') => `<span ${cx('fi-sort', cls)} style="width:${w}px">${label}${ic('chevron-down', 12)}</span>`;
const two = (on: string, off: string) => `<span class="a-seg si-seg"><span class="si-on">${on}</span><span>${off}</span></span>`;

const parts: [name: string, size: string, part: number][] = [['01 — part 1.mkv', '736 MB', 4], ['02 — part 2.mkv', '649 MB', 6], ['03 — part 3.mkv', '504 MB', 8], ['04 — part 4.mkv', '810 MB', 4], ['05 — part 5.mkv', '908 MB', 6], ['06 — part 6.mkv', '553 MB', 8], ['07 — part 7.mkv', '550 MB', 4], ['08 — part 8.mkv', '1.6 GB', 6]];
/** The second file as it is while the pointer rests on it: only then it shows its pencil, its priority and the player */
export const files = () => panel('fi-side', kdenlive, 'Files', `<span class="fi-bar">${tick()}<span class="n">9 files</span>${choice('Name', 92)}${icon('arrow-up', 'fi-up')}${icon('clapperboard', 'fi-list')}</span>
${each(parts, ([name, size, part], i) => `<div ${cx('fi-file', i === 1 && 'is-hot')}>${tick()}<span class="n"><span class="fi-name"><b>${name}</b>${when(i === 1, icon('pencil', 'fi-pen') + icon('copy'))}</span><span>${size}</span></span>${i === 1 ? `<span class="fi-do">${choice('Normal', 77, 'fi-prio')}${icon('clapperboard', 'fi-play')}</span>` : `${meter(part / 100, 3)}<span class="p">${part}%</span>`}</div>`)}`, [189.5, 416]);

type Peer = [client: string, locked: boolean, country: string, from: string, has: string, gives: string, all: string];
const met: Peer[] = [
  ['Transmission 4.0.6', false, 'FR', '79.116.56.91', '59%', '308 KB/s', '191 MB'], ['', true, 'SE', '2.59.217.60', '56%', '303 KB/s', '145 MB'], ['qBittorrent 5.0.3', true, 'NL', '185.10.16.208', '69%', '291 KB/s', '15.2 MB'],
  ['qBittorrent 5.0.3', true, 'GB', '213.31.170.240', '27%', '286 KB/s', '190 MB'], ['libtorrent 2.0.10', true, 'FR', '79.119.180.178', '82%', '267 KB/s', '264 MB'], ['rqbit 9.1.0', true, 'RU', '46.136.73.80', '6%', '260 KB/s', '7.8 MB'],
  ['Deluge 2.1.1', false, 'NL', '185.248.204.250', '67%', '259 KB/s', '140 MB'], ['µTorrent 3.6.0', false, 'RU', '46.23.48.194', '94%', '255 KB/s', '302 MB'], ['µTorrent 3.6.0', true, 'GB', '213.80.115.229', '6%', '248 KB/s', '186 MB'],
];
export const peers = () => panel('pe-side', arch, 'Peers', `<span class="si-top">${two('Connected 23', 'All 29')}${icon('user-plus')}</span>
<span class="pe-head"><span class="n">Peer</span><span class="has">Has</span><span class="v">Gives ↓</span></span>
${each(met, ([client, locked, country, from, has, gives, all]) => `<div class="pe-peer"><span class="n"><span ${cx(!client && 'none')}>${client || 'no name'}</span><small><i>${when(locked, ic('lock-keyhole', 12))}</i><b>${country}</b>${from}</small></span><span class="has">${has}</span><span class="v">${gives}<small>${all}</small></span></div>`)}`, [189.5, 198]);

export const journal = () => panel('jo-side', arch, 'Log', `<span class="si-top">${two('Highlights', 'Full log')}${icon('trash')}</span>
<span class="jo-day">Today</span><div class="jo-line"><span class="at">09:13</span><i>${ic('circle-plus')}</i><span>Added</span></div>
<span class="jo-note">Milestones, spells of uploading and problems will show<br />up here as they happen.</span>`);
