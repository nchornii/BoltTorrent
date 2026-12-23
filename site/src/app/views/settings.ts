// Settings over the window (views/settings/): the list of sections, the head of the open one, its page and what is on it.
import { cx, each, ic, meter, name, titleBar, when } from '../kit';
import { torrents } from '../demo';
import { details, frame, list } from '../tablo';

const sections: [string, [string, string][]][] = [
  ['App', [['toggle-right', 'General'], ['palette', 'Appearance'], ['layout-dashboard', 'Layout'], ['bell', 'Notifications']]],
  ['Transfers', [['download', 'Downloads'], ['gauge', 'Speed'], ['arrow-up-down', 'Queue and seeding']]],
  ['Internet', [['network', 'Network'], ['spy', 'Privacy'], ['monitor-smartphone', 'Remote access']]],
  ['More', [['telescope', 'Search'], ['rss', 'RSS'], ['wrench', 'Advanced']]],
];
interface Page { icon: string; t: string; sub: string; body: string; parts?: string[]; aside?: string; thumb: number }
const settings = ({ icon, t, sub, body, parts = [], aside, thumb }: Page) => {
  const item = ([i, label]: [string, string]) => `<span ${cx('sg-item', label === t && 'sg-on')}>${ic(i, 16, label === t)}<span>${label}</span></span>`;
  return `${frame(list(), details(torrents[0]), titleBar({ gear: true }))}<div class="sg-over"><div class="sg-card"><div class="sg-nav"><div class="sg-top"><span class="sg-h">Settings</span>
<span class="sg-find">${ic('search')}Find a setting</span><span class="sg-item changed">${ic('user-pen')}<span>Changed by you</span><b>24</b></span></div>
<div class="sg-list">${each(sections, ([g, of]) => `<span class="sg-caps">${g.toUpperCase()}</span>${each(of, item)}`)}</div><div class="sg-foot">${item(['keyboard', 'Shortcuts'])}</div></div>
<div class="sg-pane"><div class="sg-head"><i>${ic(icon, 20)}</i><span><b>${t}</b><span>${sub}</span></span><i class="x">${ic('close')}</i></div>
<div ${cx('sg-body', aside && 'wide')}><div class="sg-page">${body}</div><div class="sg-aside">${aside ?? `<span class="sg-toc">On this page</span><div class="sg-parts">${each(parts, (p, i) => `<span ${cx(!i && 'sg-on')}>${p}</span>`)}</div>`}</div><i class="sg-thumb" style="height:${thumb}px"></i></div></div></div></div>`;
};

/** A group of a page: its heading over one card of rows */
const group = (icon: string, t: string, about: string, rows: string[]) => `<div class="sg-group"><span class="sg-gh">${ic(icon)}${t}</span>${when(about, `<span class="sg-about">${about}</span>`)}<div class="sg-rows">${rows.join('')}</div></div>`;
/** A row: `sub` hangs on the switch above it, `off` when that switch is off; `low` puts its choice below where the words are long; `changed` has the dot, `help` the question mark */
interface Row { t: string; s?: string; c?: string; lead?: string; under?: string; sub?: boolean; off?: boolean; slim?: boolean; narrow?: boolean; low?: boolean; changed?: boolean; help?: boolean }
const row = (r: Row) => `<div ${cx('sg-row', r.sub && 'sub', r.off && 'off', r.slim && 'slim', r.narrow && 'narrow', r.low && 'sg-low')}>${when(r.lead, r.lead ?? '')}<span class="tx"><span class="t">${r.t}${when(r.changed, '<i></i>')}${when(r.help, ic('circle-question-mark'))}</span>${when(r.s, `<span class="s">${r.s}</span>`)}${when(r.under, r.under ?? '')}</span>${when(r.c, `<span class="c">${r.c}</span>`)}</div>`;
const sw = (on: boolean) => `<i ${cx('sg-switch', on && 'sg-on')}></i>`;
const button = (t: string, icon = '') => `<span class="sg-btn">${when(icon, ic(icon))}${t}</span>`;
const box = (t: string, { w = 156, unit = '', ph = false } = {}) => `<span ${cx('sg-box', ph && 'ph')} style="width:${w}px"><span>${t}</span>${when(unit, `<small>${unit}</small>`)}</span>`;
const folder = (path: string) => `<span class="sg-path"><span ${cx(!path && 'none')}>${ic('folder')}${path || 'Not chosen'}</span>${button('Choose folder…')}</span>`;

const segs = (names: string[], on: string) => `<span class="sg-seg">${each(names, (t) => `<span ${cx(t === on && 'sg-on')}>${t}</span>`)}</span>`;
const note = (t: string) => `<span class="sg-note">${ic('info')}<span>${t}</span></span>`;
export const access = () => settings({
  icon: 'monitor-smartphone', t: 'Remote access', sub: 'Control BoltTorrent from a phone, a browser or other programs', thumb: 144,
  parts: ['Web UI', 'Sign-in', 'Security', 'Programs on this computer', 'Dynamic DNS', 'qBittorrent on another<br />computer'],
  body: group('globe', 'Web UI', 'Control BoltTorrent from a browser, a phone or programs made for qBittorrent: VueTorrent, Sonarr, Radarr', [
    row({ t: 'Turn on the Web UI', s: "The same page and WebAPI as qBittorrent's", changed: true, help: true, c: sw(true) }),
    row({ t: 'Status', s: 'Running. On this computer: http://127.0.0.1:8080/', c: button('Open Web UI', 'external-link'), under: note('From a phone on the same network: http://192.168.1.20:8080/') + `<span class="sg-copy">${button('Copy the address', 'copy')}</span>` + note("The password goes without encryption. That is fine at home, but don't open this port to the internet without HTTPS.") }),
    row({ t: 'Who can connect', s: 'A phone needs “Any device”. One address: only over that network.', c: `<span class="sg-pick">Any device${ic('chevron-down', 12)}</span>`, narrow: true }),
    row({ t: 'Web UI port', s: 'From 1024 to 65535. qBittorrent usually has 8080', c: box('8080') }),
    row({ t: 'Use HTTPS', s: "A certificate and its key in PEM files (for example from Let's Encrypt)", help: true, c: sw(false) }),
    row({ t: 'Certificate', s: 'Path to the .pem or .crt file', sub: true, off: true, c: box('C:\\certs\\fullchain.pem', { w: 334.4, ph: true }) }),
    row({ t: 'Key', s: 'Path to the private key file', sub: true, off: true, c: box('C:\\certs\\privkey.pem', { w: 334.4, ph: true }) }),
  ]),
});

export const downloads = () => settings({
  icon: 'download', t: 'Downloads', sub: 'Save folders, disk space, adding, categories, watch folders', thumb: 122,
  parts: ['Folders and disk space', 'After downloading', 'When adding', 'Categories', 'Watched folders', 'Layout and skipped files', 'While downloading', 'Copies and checks', 'Removing', 'Torrent management'],
  body: group('hard-drive', 'Folders and disk space', 'Where downloads are kept and what happens when the disk fills up', [
    row({ t: 'Download folder', s: 'New downloads are saved here unless their category has a folder of its own', c: folder('D:\\Downloads') }),
    row({ t: 'Remember folder', s: 'A new torrent is offered the folder you chose last time. Off: the download folder.', c: sw(true) }),
    row({ t: 'Move finished downloads to', s: 'Off: files stay where they were downloaded', c: folder('') }),
    row({ t: 'Low disk space guard', s: 'Pauses downloads when their drive has less free space than the minimum', c: sw(true) }),
    row({ t: 'Minimum free space', s: 'Downloads resume by themselves once 1 GB more than the minimum is free', sub: true, c: box('2', { unit: 'GB' }) }),
  ]) + group('power', 'After downloading', 'What the computer and BoltTorrent do once the whole queue is downloaded', [
    row({ t: 'When downloads finish', s: 'Works once, then goes back to “Do nothing”. You get a minute to cancel. Downloads you paused yourself are not waited for.', c: segs(['Do nothing', 'Sleep', 'Shut down', 'Quit BoltTorrent'], 'Do nothing'), low: true }),
  ]) + group('square-plus', 'When adding', '', []),
});

/** Keys as caps: "Ctrl+O / Ctrl+N" is two chords */
const chord = (keys: string) => `<span class="sg-keys">${keys.split(' / ').map((alt) => alt.split('+').map((k) => `<kbd>${k}</kbd>`).join('<i>+</i>')).join('<b>/</b>')}</span>`;
const keys = (rows: [string, string][]) => rows.map(([k, t]) => row({ t, slim: true, c: chord(k) }));
export const shortcuts = () => settings({
  icon: 'keyboard', t: 'Shortcuts', sub: 'Keyboard shortcuts across navigation, queue, and speed chart', thumb: 204,
  parts: ['Windows and search', 'Adding', 'The list', 'Torrents', 'Download queue', 'View and speed chart'],
  body: group('app-window', 'Windows and search', '', keys([['Ctrl+P', 'Command palette'], ['Ctrl+1 / 2', 'Tabs of the window, in their order'], ['Ctrl+F', 'Filter the list'], ['Ctrl+K', 'Find torrents'], ['Ctrl+R', 'RSS feeds and rules'],
    ['Ctrl+L', 'Technical log'], ['Ctrl+Shift+E', 'Event log'], ['Ctrl+,', 'Settings'], ['Ctrl+Shift+M', 'Mini window'], ['Ctrl+Alt+L', 'Lock the window'], ['F1 / ?', 'The shortcuts that work here'], ['Esc', 'Close a panel or a dialog']]))
    + group('square-plus', 'Adding', '', keys([['Ctrl+O / Ctrl+N', 'Add a torrent or a link'], ['Ctrl+V', 'Paste a magnet or http link'], ['Ctrl+Shift+O', 'Add several links'], ['Ctrl+Shift+N', 'Create a .torrent']])),
});

/** The colours of the themes on their tiles (theme.rs), the same by day and by night: window, tile, line, text, quiet text, accent, its ink, and three more */
const themes: [string, string][][] = [
  [['Night', '#0a0a0b #131315 #ffffff1f #f2f2f3 #828289 #e4f21a #151600 #dcdde2 #ffb224 #ff6159'], ['Graphite', '#1b1c1f #222327 #ffffff24 #ececee #909198 #6ee7b7 #05201a #d9dbe2 #ffbd59 #ff7a70'],
    ['Midnight', '#090d17 #0f1522 #c8d7ff24 #e8edf7 #7b859b #7dd3fc #041420 #d6def0 #fbbf5a #ff6b7a'], ['Contrast', '#000000 #0a0a0a #ffffff80 #ffffff #b0b0b8 #fff200 #000000 #ffffff #ffb020 #ff6b6b']],
  [['Paper', '#eeede8 #f7f6f2 #1a170f2b #141414 #6c6a64 #141414 #e8f53a #3a3a3d #9a5300 #c3362c'], ['Sand', '#ece3d4 #f5efe5 #3a28142e #2a2118 #6f6256 #0e7065 #f2fffc #4a3f33 #8f5300 #b42318'],
    ['Chalk', '#eef0f3 #f7f8fa #1a22332b #161a22 #656c7a #3f47d4 #ffffff #343a46 #945500 #c8302b']],
];
const named = ['bg', 'bg-2', 'line-2', 'text', 'text-3', 'k', 'k-ink', 'blue', 'amber', 'red'];
const badge = `<i class="sg-badge">${ic('check', 12)}</i>`;
const tile = ([t, colours]: [string, string], i: number) => `<span ${cx('sg-theme', !i && 'sg-on')}><span class="pic" style="${colours.split(' ').map((c, n) => `--${named[n]}:${c}`).join(';')}"><span class="in"><i></i><i></i><i><b></b></i></span><b>Aa</b><span class="dots"><i></i><i></i><i></i><i></i></span></span><span class="n"><span>${t}</span>${when(!i, badge)}</span></span>`;
const look = (t: string, line: string, on: boolean, pic: string) => `<span ${cx('sg-look', on && 'sg-on')}><span ${cx('pic', !on && 'old')}>${pic}</span><span><b>${t}</b><span>${line}</span></span>${when(on, badge)}</span>`;
/** Blocks of a small drawing: left, top, width, height and what each is */
const blocks = (list: string) => each(list.split(';').map((b) => b.trim().split(' ')), ([x, y, w, h, c]) => `<i class="sg-p-${c}" style="left:${x}px;top:${y}px;width:${w}px;height:${h}px"></i>`);
const theme = (on: string) => segs(['Match Windows', 'Dark', 'Light'], on);
const bySide = (light: string, dark: string) => `<span class="by-light">${light}</span><span class="by-dark">${dark}</span>`;

const small: [name: string, line: string, v: string][] = [['Arch Linux 2026.12.01', '856 MB of 1.3 GB', '↓ 4.4 MB/s'], ['OpenStreetMap, Europe', '880 MB of 3.9 GB', '↓ 1.8 MB/s'], ['Kdenlive lessons', '446 MB of 6.2 GB', '↓ 1.3 MB/s'], ['Godot 4.5, demo projects', 'downloaded', '↑ 270 KB/s'], ['Sintel 4K', 'downloaded', '↑ 802 KB/s'], ['Freesound, nature sounds', '378 MB of 922 MB', '']];
const preview = () => `<div class="sg-mini"><div class="bar">${name()}<span class="tabs"><span class="sg-on">${ic('arrow-up-down', 12)}Torrents <small>3</small></span><span>${ic('chart-column', 12)}</span></span><i></i></div>
<div class="tiles"><span><b>Download</b><span class="f"><b>7.5</b>MB/s</span><span class="bars">${each([5, 7, 6, 9, 8, 6, 7, 10, 9, 7, 6, 8, 9, 7, 5, 6, 8, 9, 10, 8, 7, 6, 7, 9], (h, i) => `<i ${cx(i === 18 && 'sg-on')} style="height:${h * 2}px"></i>`)}</span></span><span><b>Queue</b><span class="f"><b>28</b>min</span>${meter(.16, 4)}</span></div>
<div class="line"><span class="sg-on">All 7</span><span>Active 5</span><b>${ic('plus', 12)}Add</b></div>
<div class="rows">${each(small, ([n, l, v], i) => `<div ${cx(!i && 'sg-on')}>${v ? ic(`circle-arrow-${v[0] === '↓' ? 'down' : 'up'}`, 12, true) : ic('circle-pause', 12)}<span class="n"><b>${n}</b><span>${l}</span></span><span class="v">${v}</span></div>`)}</div></div>`;
export const appearance = () => settings({
  icon: 'palette', t: 'Appearance', sub: 'Window look, themes, accent, fonts, text size and density', thumb: 282,
  body: `<div class="sg-often"><span>Often needed:</span>${each(['Text size', 'Density', 'Font', 'Motion'], (t) => `<b>${t}</b>`)}</div>
<div class="sg-group"><span class="sg-gh">${ic('layout-list')}Window look</span><div class="sg-looks">${look('Tablo', 'Big figures and tiles', true, blocks('7 7 46 22 tile;12 18 18 6 ink;57 7 21 22 tile;82 7 21 22 tile;7 35 96 7 bar;85 37 14 3 k;7 46 96 7 bar;7 57 96 7 bar'))}${look('Classic', 'A table, as in qBittorrent', false, blocks('0 0 110 9 soft;4 12 40 6 ink;0 21 26 47 soft;30 25 74 6 sel;30 25 2 6 k;30 35 74 6 bar;30 45 74 6 bar;30 55 74 6 bar'))}</div></div>
${group('sun-moon', 'Theme', '', [row({ t: 'Light or dark', changed: true, c: bySide(theme('Light'), theme('Dark')) }), `<div class="sg-themes">${each(themes, (of, i) => `<div class="h">${i ? 'Light' : 'Dark'}<span class="${i ? 'by-light' : 'by-dark'}"><i>on screen</i></span></div><div class="g">${each(of, tile)}</div>`)}</div>`])}
${group('droplet', 'Accent', '', ['<div class="sg-row"></div>'])}`,
  aside: `${preview()}<b class="sg-how">How the window looks</b><span class="sg-now">${bySide('Tablo · Paper', 'Tablo · Night')}</span><span class="sg-say">Rest the pointer on a theme or a colour to try it here. A click applies it.</span><span class="sg-do">${button('Export…', 'file-up')}${button('Import…', 'file-down')}</span><u>Reset appearance</u>`,
});
