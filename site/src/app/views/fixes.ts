// "What to fix" (views/fixes.rs): everything that went wrong, each with the button that mends it, under the red number in the title bar.
import { cx, each, ic, meter, statusBar, tag, titleBar, when } from '../kit';
import { halfHour, torrents } from '../demo';
import { demo, details, frame, hero, listHead } from '../tablo';

/** The shared parts say what the usual list has; here some of their words are others. A word that is gone stops the build. */
const say = (html: string, words: [string, string][]) => words.reduce((h, [a, b]) => { if (!h.includes(a)) throw new Error(`fixes.ts: "${a}" is not there any more`); return h.replace(a, b); }, html);

interface Line { icon: string; solid?: boolean; name: string; cat?: string; own?: boolean; text: string; bad?: boolean; quiet?: boolean; on?: boolean; grown?: boolean; part: number; whole?: boolean; n: string; v: string }
const lines: Line[] = [
  { icon: 'triangle-alert', solid: true, bad: true, name: 'Kdenlive — editing lessons', cat: 'Video', text: 'error writing to "lesson-02.mkv": There is not enough space on the disk. (os error 112)', part: .07, n: '7%', v: 'Fix' },
  { icon: 'triangle-alert', solid: true, bad: true, name: 'Shareware games', text: 'the files do not match the torrent: 2.0 GB of 2.4 GB verified', part: .2, whole: true, n: '0.2×', v: 'Fix' },
  { icon: 'circle-arrow-down', solid: true, on: true, name: 'Arch Linux 2026.12.01', cat: 'Linux', text: '857 MB of 1.3 GB · 1 min left · 22 peers', part: .643, n: '64%', v: '↓ 5.0 MB/s' },
  { icon: 'circle-arrow-down', solid: true, name: 'OpenStreetMap — Europe extract', text: '881 MB of 3.9 GB · 25 min left · 9 peers', part: .22, n: '22%', v: '↓ 2.1 MB/s' },
  { icon: 'clock', quiet: true, name: 'Fedora Workstation 43 Live', cat: 'Linux', text: '2.4 GB, not started yet', part: 0, n: '0%', v: '1st in line' },
  { icon: 'circle-pause', quiet: true, name: 'Freesound — nature sounds', text: '378 MB of 922 MB', part: .41, n: '41%', v: 'paused' },
  { icon: 'scan-search', solid: true, name: 'Live recordings, 2025', cat: 'private', own: true, text: 'checking files · 42%', part: .42, n: '42%', v: '—' },
  { icon: 'circle-arrow-up', solid: true, grown: true, name: 'Blender Open Movies 4K', text: 'sent 230 GB · 89.6 GB more to 5× · 5 peers', part: .53, whole: true, n: '3.6×', v: '↑ 2.2 MB/s' },
  { icon: 'circle-arrow-up', solid: true, grown: true, name: 'MIT 18.01 Calculus lectures, 2024', cat: 'private', own: true, text: 'sent 32.8 GB · 14.0 GB more to 2× · 3 peers', part: .4, whole: true, n: '1.4×', v: '↑ 815 KB/s' },
  { icon: 'circle-arrow-up', solid: true, name: 'Photo archive 2019–2023 (RAW)', cat: 'private', own: true, text: 'sent 69.2 GB · 113 GB more to a full copy · 2 peers', part: .38, whole: true, n: '0.4×', v: '↑ 553 KB/s' },
];
const row = (l: Line) => `<div ${cx('a-row', l.on && 'on', l.quiet && 'is-queued', l.bad && 'wf-bad')}><span class="a-st">${ic(l.icon, 16, l.solid)}</span><span class="n"><span class="nm"><b>${l.name}</b>${when(l.grown, ic('shoot', 16, true))}${when(l.cat, tag(l.cat ?? '', l.own))}</span><span class="l">${l.text}</span></span><span class="strip">${meter(l.part, 6, l.whole)}</span><span class="p">${l.n}</span><span ${cx('v', !/^[↓↑]/.test(l.v) && !l.bad && 'off')}>${l.bad ? `<span class="wf-do">${l.v}</span>` : l.v}</span></div>`;

interface Fix { icon: string; red?: boolean; t: string; s: string; when: string; acts: [icon: string, label: string, tone?: 'main' | 'quiet'][] }
const groups: [string, Fix[]][] = [
  ['Air · VPN seeding', [
    { icon: 'triangle-alert', red: true, t: 'Shareware games: the files do not match', s: '2.0 GB of 2.4 GB verified. Choose the folder with the\ncomplete original files', when: '10:58', acts: [['folder-search', 'Use existing folder…', 'main'], ['file-check', 'Check again']] },
    { icon: 'router', t: 'Nobody connects to Air', s: '47 min without an incoming connection. Port 51413\nwas busy, and Air listens on 50122. If the VPN\nforwards 51413, go back to it', when: 'since 10:29', acts: [['rotate-ccw', 'Go back to port 51413']] },
    { icon: 'server-off', t: "bt3.example.org: the tracker's address was\nnot found", s: 'On 4 torrents. The other trackers of these torrents\nanswer', when: 'since 06:58', acts: [['trash', 'Remove from all 4'], ['refresh-cw', 'Ask again', 'quiet']] },
    { icon: 'server-off', t: 'bt2.example.org: the tracker did not answer\nin time', s: 'On 2 torrents. The other trackers of these torrents\nanswer', when: 'since 10:41', acts: [['trash', 'Remove from all 2'], ['refresh-cw', 'Ask again', 'quiet']] },
  ]],
  ['Regular network', [
    { icon: 'hard-drive', red: true, t: 'Kdenlive — editing lessons: no room on disk D:', s: '5.8 GB more needed, 307 MB free', when: '11:05', acts: [['hard-drive', 'Free up space…'], ['folder-input', 'Move to another disk…']] },
  ]],
];
const fix = (x: Fix) => `<div class="wf-fix"><i ${cx(x.red && 'wf-red')}>${ic(x.icon)}</i><div><div class="wf-words"><span><b>${x.t}</b><span>${x.s}</span></span><small>${x.when}</small></div>
<div class="wf-acts">${each(x.acts, ([icon, label, tone]) => `<span ${cx(tone && `wf-${tone}`)}>${ic(icon)}${label}</span>`)}</div></div></div>`;
const panel = `<div class="wf-panel"><div class="wf-head"><b>What to fix</b><span>5</span>${ic('close', 12)}</div>${each(groups, ([t, of]) => `<div class="wf-caps">${t.toUpperCase()} <span>${of.length}</span></div>${each(of, fix)}`)}</div>`;

const top = () => say(hero({ ...demo, down: '7.1', up: '4.9', seeding: 8, left: ['26', 'min left'], part: .19 }, { v: [...halfHour.slice(1, 53), .97, 1] }), [
  ['peak 8.5', 'peak 7.3'],
  ['</span><span class="chart">', `<span class="a-space"></span><span class="wf-nets"><i>${ic('inbox', 16, true)}</i><i>${ic('radio-tower')}</i></span></span><span class="chart"><i class="wf-x">${ic('close', 12)}</i>`],
]);
const list = () => `${top()}${say(listHead(), [['All <small>8<', 'All <small>16<'], ['Active <small>3<', 'Active <small>9<'], ['Completed <small>3</small></span>', 'Completed <small>3</small></span><span class="a-chip wf-chip">Errors <small>2</small></span>'], ['a-quiet a-find', 'a-quiet round a-find'], ['<span>Find torrents</span>', '']])}<div class="a-list wf-list">${each(lines, row)}<i class="a-scroll" style="top:2px;height:346px"></i></div>`;
const side = () => details({ ...torrents[0], have: '857 MB', down: 5000 });
export const fixes = () => `${frame(list(), side(), titleBar({ count: 9, wrong: 5, net: 'Regular network' }), statusBar({ peers: 51, disk: '9.9 GB short on D:', short: true }))}${panel}`;
