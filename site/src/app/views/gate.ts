// The dialogs a torrent comes in through (views/dialogs/create.rs, gate/): Create .torrent and the one that adds a torrent,
// the second also as it is while seeding through a VPN is switched on.
import { btn, check, cx, dialog, each, field, ic, over, statusBar, tick, titleBar, when } from '../kit';
import { torrents } from '../demo';
import { details, frame, list, tablo } from '../tablo';

/** A label over a control */
const under = (label: string, control: string) => `<div class="gt-f"><span>${label}</span>${control}</div>`;
/** The line that opens the rare fields, and what they are set to */
const more = (said: string) => `<div class="gt-more">${ic('chevron-right', 12)}<b>More options</b><span>${said}</span></div>`;
/** The box of a folder: its name, a small line, buttons on the right */
const folder = (line: string, small: string, right: string) => `<div class="gt-folder">${ic('folder', 20)}<span><b>${line}</b>${when(small, `<small>${small}</small>`)}</span>${right}</div>`;

export const create = () => over(tablo(), dialog({
  t: 'Create .torrent', sub: 'From your own file or folder, for example for a new release on a tracker', w: 640, cls: 'gt create',
  body: `<div class="a-seg gt-two"><span>Share by link</span><span ${cx('on')}>For a tracker</span></div>`
    + under('What to seed', folder('Nothing chosen', '', btn('Choose folder…', { small: true }) + btn('Choose file…', { small: true })))
    + under('Name', field('', { ph: 'same as the folder' }))
    + under('Trackers, one per line; an empty line starts the next tier', field('', { ph: 'https://tracker.example.org/announce', mono: true, tall: 62.4 }))
    + `<div class="gt-hint">For a private tracker, use the announce URL from its rules. After posting, still download the .torrent from your post's page: it holds your personal key.</div>`
    + `<div class="gt-checks">${check(false, 'Private torrent: no DHT or peer exchange, tracker only')}${check(true, 'Seed it right away from where the files are')}</div>`
    + more('v1 · automatic piece size'),
  foot: btn('Cancel') + btn('Create .torrent', { icon: 'file-plus', kind: 'main' }),
}));

const files: [string, string, string?][] = [['01 — part 1.iso', '982 MB'], ['02 — part 2.iso', '607 MB'], ['03 — part 3.iso', '824 MB'], ['04 — part 4.iso', '968 MB'], ['05 — part 5.iso', '1.0 GB'], ['06 — part 6.iso', '760 MB'], ['07 — part 7.iso', '723 MB'], ['08 — part 8.iso', '1.4 GB'], ['readme.txt', '2.3 KB', 'excluded by name']];
const dir = (cls: string, pen = false) => `<div class="dir ${cls}"><i>${ic('chevron-down', 12)}</i><span class="a-check">${tick(false, true)}<span>${ic('folder-open')}Fedora-Workstation-Live-43${when(pen, `<i class="gt-pen">${ic('pencil', 12)}</i>`)}</span></span><small>7.1 GB</small></div>`;
/** The first line: the category, which gives the folder under it */
const category = `<div class="gt-cat"><span>Category</span><span class="gt-sel">None${ic('chevron-down', 12)}</span></div>`;
/** Where it goes and which of its files. `find`: the search in the files is open, and the pointer rests on the folder, which then shows its pencil. */
const what = (find = false) => category + folder('D:\\Downloads', '412 GB free, enough', `<span class="a-dbtn sm">Change${ic('chevron-down', 12)}</span>`)
  + more('start now · seed to 2.0×')
  + `<div class="gt-head"><b>Files</b><span>All</span><span>None</span><i ${cx(find && 'on')}>${ic('search')}</i></div>`
  + when(find, `<div class="gt-mask">${field('', { ph: 'part of a name, *.mkv or /regex/' })}${btn('Only these', { kind: 'dim' })}</div>`)
  + `<div class="gt-files">${dir('')}${dir(`in${find ? ' is-hot' : ''}`, find)}${each(files, ([name, size, out]) => `<div><span class="a-check">${tick(!out)}<span ${cx(out && 'out')}>${name}</span></span>${when(out, `<em>${out}</em>`)}<small>${size}</small></div>`)}</div>`;

const way = (on: boolean, icon: string, t: string, s: string) => `<div ${cx(on && 'on')}>${ic(icon, 20, on)}<span><b>${t}</b><small>${s}</small></span></div>`;
/** With a VPN to seed through there is something to choose first */
const ways = `<div class="gt-ways">${way(true, 'inbox', 'Download', 'over the regular internet, not the VPN')}${way(false, 'radio-tower', 'Seed your own files', 'only through TorrentVPN')}</div>`;

const before = (under: string, body: string) => over(under, dialog({
  t: 'Fedora-Workstation-Live-43', sub: '9 files, 7.1 GB', w: 640, cls: 'gt', body,
  foot: `<span class="sum">8 of 9 files, 7.1 GB</span>${btn('Cancel')}${btn('Download', { icon: 'inbox', kind: 'main' })}`,
}));
export const gate = () => before(tablo(), what(true));
export const gatevpn = () => before(frame(list(), details(torrents[0]), titleBar({ count: 10, net: 'Regular network', wrong: 1 }), statusBar({ peers: 57 })), ways + what());
