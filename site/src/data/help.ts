// The help sheet: the troubleshooting chart, everything the program talks to, its folder, and how to report a problem.
// The names of buttons and words are the program's own (crates/bolttorrent_desktop/src). d: plain HTML.
import { talksTo } from './faq';
import { site } from './site';

/** One question of the chart. The answer named in `out` leads to the cure on the right, the other one goes on down. */
export type Fork = { q: string; hint: string; out: 'yes' | 'no'; t: string; d: string };
export type Trouble = { id: string; t: string; forks: Fork[]; end: { t: string; d: string } };
export const troubles: Trouble[] = [
  { id: 'wont-start', t: 'It does not start', forks: [
    { q: 'Does a warning stand in the way?', hint: 'From SmartScreen, from macOS, or a file that Linux will not run.', out: 'yes', t: 'Let it through once', d: 'Windows: <b>More info</b>, then <b>Run anyway</b>. Mac: System Settings, Privacy &amp; Security, <b>Open Anyway</b>. Linux: <a href="#appimage">allow the file to run</a>. <a href="#smartscreen">Why it warns</a>.' },
    { q: 'Is its icon in the tray, or in the Dock?', hint: 'Closing the window only hides it.', out: 'yes', t: 'It is running already', d: 'Press the icon and the window comes back. To end the program, choose <b>Quit</b> in the menu of the icon.' },
    { q: 'Is the system new enough?', hint: 'Windows 10, 64-bit, with Direct3D 11, macOS 13, or Linux from Ubuntu 20.04 and Debian 12 on.', out: 'no', t: 'There is no build for it', d: 'Older systems lack what the window is drawn with. On an older Linux the <a href="#server">server without a window</a> may still run.' },
    { q: 'On a Mac, is it the build for your chip?', hint: 'Apple menu, About This Mac. On another system, answer yes.', out: 'no', t: 'Fetch the other one', d: 'A chip whose name starts with M takes Apple silicon, an Intel processor takes Intel. <a href="/download/">Both files</a>.' },
  ], end: { t: 'Then we have to look at it', d: '<a href="#report">Write to us</a> with the version of your system and what you see.' } },
  { id: 'wont-download', t: 'It does not download', forks: [
    { q: 'Does its row say Paused?', hint: 'Or All paused, or Session paused.', out: 'yes', t: 'Start it again', d: '<b>Resume</b> in its menu. For all of them, <b>Resume all</b> in the tray menu. For the session, <b>Resume the session</b> under <kbd data-key="P">Ctrl+P</kbd>.' },
    { q: 'Does it say queued?', hint: 'For example: queued, 2nd in line.', out: 'yes', t: 'Wait, or skip the queue', d: '<b>Force start</b> in its menu goes past the others. How many run at once is set in Settings, Queue and seeding.' },
    { q: 'Is there a triangle with a number?', hint: 'In the title bar. In Classic, in the bottom bar.', out: 'yes', t: 'Press it: What to fix', d: 'Each line there has a button that deals with it. <a href="#fixes">See one</a>.' },
    { q: 'Does it have peers?', hint: 'Its row says how many, or no peers yet.', out: 'no', t: 'Go and look for some', d: 'In its menu, under More: <b>Announce now</b> asks the trackers, <b>Search DHT now</b> asks everybody else.' },
    { q: 'Is its Availability under 1?', hint: 'Its details, General, Availability.', out: 'yes', t: 'Nobody there has all of it', d: 'It finishes when somebody with the missing pieces comes back. <a href="/how-it-works/">Why that happens</a>.' },
  ], end: { t: 'Its log knows more', d: 'Open the <b>Log</b> tab of the torrent and take its lines along <a href="#report">when you write</a>.' } },
  { id: 'slow', t: 'It is slow', forks: [
    { q: 'Is the speed button at the top amber?', hint: 'It is a rocket while nothing holds the speed.', out: 'yes', t: 'Take the limit off', d: 'Press it and choose <b>No limit</b>. <kbd data-key="⇧Q">Ctrl+Shift+Q</kbd> ends Quiet mode. A schedule is under <b>Speed settings…</b>' },
    { q: 'Does this torrent have its own limits?', hint: 'Details, Options, Speed.', out: 'yes', t: 'Empty the fields', d: 'Empty means the default. A field saves on Enter or when you leave it.' },
    { q: 'Do only a few people seed it?', hint: 'Its details say how many seeds and peers there are.', out: 'yes', t: 'That is as fast as they give', d: 'Try a torrent with many seeds beside it. If that one is fast, nothing is wrong at your end.' },
    { q: 'Can others connect to you?', hint: 'Not sure? The next chart finds out.', out: 'no', t: 'Open the way in', d: 'Then more peers can reach you, and you have more of them to take pieces from. <a href="#no-way-in">Nobody connects to me</a>.' },
  ], end: { t: 'Check the units', d: 'Your provider counts bits, the list counts bytes. A line of 100 megabits brings 12.5 MB/s at most.' } },
  { id: 'no-way-in', t: 'Nobody connects to me', forks: [
    { q: 'Did you refuse the firewall’s question?', hint: 'It comes once, at the first start.', out: 'yes', t: 'Allow it now', d: 'Windows Security, Firewall, <b>Allow an app through firewall</b>. On a Mac: System Settings, Network, Firewall. On Linux: <code>ufw</code> or <code>firewalld</code>, if you use one.' },
    { q: 'Does Status say Running?', hint: 'Settings, Network, Connection.', out: 'no', t: 'Take a free port', d: '<b>What to fix</b> says why the network did not start and has a button for this. It also keeps trying by itself.' },
    { q: 'Is a proxy set?', hint: 'Settings, Privacy, SOCKS5 proxy.', out: 'yes', t: 'The proxy closes the way in', d: 'While one is set, BoltTorrent does not ask the router for a port. You can still download.' },
    { q: 'Does The router say that the port is open?', hint: 'Settings, Network, Can peers reach you.', out: 'no', t: 'Open the port yourself', d: 'Switch on <b>Open the port on the router (UPnP)</b>. If the router will not listen, forward the port in its own settings.' },
  ], end: { t: 'The way is open', d: 'Still nobody? Your provider may keep many homes behind one address. Ask for one of your own.' } },
  { id: 'list-gone', t: 'My list is gone', forks: [
    { q: 'Does it say Nothing found, or No matches?', hint: 'A filter or a typed word hides the rest.', out: 'yes', t: 'Press Show all', d: 'That clears the search and the filters. Everything is still there.' },
    { q: 'Does it offer to restore the list?', hint: 'The question comes at the start.', out: 'yes', t: 'Look at the date, then Yes', d: 'It says when the copy was made and how many torrents it holds. No closes the program and changes nothing.' },
    { q: 'Do the rows say the files are missing?', hint: 'After you moved a folder or changed a disk.', out: 'yes', t: 'Show it the folder', d: '<b>Use existing folder…</b> in What to fix. BoltTorrent checks what is there and goes on from it.' },
    { q: 'Did you ever export your settings?', hint: 'With Torrents ticked.', out: 'yes', t: 'Import that file', d: 'Settings, General, <b>Import settings…</b> It shows what will change first. The torrents come in stopped.' },
  ], end: { t: 'Touch nothing yet', d: 'Quit, copy the <a href="#folder">data folder</a> somewhere safe and <a href="#report">write to us</a>.' } },
];

/** A line out of the house. on: it is live in a program nobody has set up. */
export type Line = { id: string; t: string; when: string; d: string; off: string; on: boolean };
const known = (t: string) => { const l = talksTo.find((x) => x.t === t); if (!l) throw new Error(`faq.ts has no line ${t}`); return l; };
const line = (id: string, t: string, on = false, own: Partial<Line> = {}): Line => ({ id, on, ...known(t), ...own });
export const lines: Line[] = [
  line('github', 'GitHub', true),
  { id: 'dht', t: 'DHT', when: 'While it runs', on: true, d: 'Asks other clients who has your torrents. It first asks the start nodes of Transmission and libtorrent.', off: 'Settings, Network, Find peers without a tracker' },
  { id: 'router', t: 'Your router', when: 'While it runs', on: true, d: 'Asks it to open the port, so that peers can connect to you.', off: 'Settings, Network, Open the port on the router' },
  { id: 'home', t: 'Your home network', when: 'While it runs', on: true, d: 'Looks for the same torrents on the other computers at home.', off: 'Settings, Network, Peers on your home network' },
  line('rss', 'RSS feeds'),
  line('search', 'Search'),
  line('trackers', 'Tracker lists'),
  { id: 'blocked', t: 'Blocked addresses', when: 'If you give an address', on: false, d: 'Fetches your list of peers to refuse again, once a day.', off: 'Off by default' },
  line('countries', 'Peer countries'),
  { id: 'names', t: 'Peer names', when: 'If you switch it on', on: false, d: 'Asks your system’s DNS what the computers of your peers are called.', off: 'Off by default' },
  line('mail', 'E-mail'),
  line('dyndns', 'DynDNS', false),
  { id: 'remote', t: 'A remote client', when: 'While you look at it', on: false, d: 'Shows the list of a qBittorrent or a BoltTorrent on another computer.', off: 'Off until you add one' },
];

/** What lies in the data folder. */
export const folder: [string, string][] = [
  ['config.toml', 'The few settings that need a restart, with comments'],
  ['seeds.json', 'Your list of torrents'],
  ['seeds.json.bak', 'The list as it was one save earlier'],
  ['window.json', 'What you chose in Settings'],
  ['rss.json', 'Feeds and rules'],
  ['achievements.json', 'The awards you hold'],
  ['torrents', 'A copy of each .torrent'],
  ['logs', 'Only if you let it write the log to a file'],
];
export const paths = { windows: '%APPDATA%\\bolttorrent', mac: '~/Library/Application Support/BoltTorrent', linux: '~/.local/share/bolttorrent' };

/** What a report needs. ask goes into the outline that can be copied. */
export const report: { t: string; d: string; ask: string }[] = [
  { t: 'What happened', d: 'What you did, what you expected, and what BoltTorrent did instead.', ask: 'What I did, what I expected, what happened instead:' },
  { t: 'How to make it happen again', d: 'The steps, if you know them. If it only happens sometimes, say how often.', ask: 'Steps to make it happen again, or how often it does:' },
  { t: 'The version', d: 'Settings, General, Updates. The first line of the log has it too.', ask: 'BoltTorrent version:' },
  { t: 'The system', d: 'Windows: press <kbd>Win+R</kbd> and type <code>winver</code>. Mac: Apple menu, About This Mac. Linux: the distribution, and GNOME, KDE or another desktop.', ask: 'System and its version:' },
  { t: 'The look', d: 'Tablo or Classic, if it is about the window. A picture says more than a description.', ask: 'Tablo or Classic:' },
  { t: 'The log', d: '<kbd data-key="L">Ctrl+L</kbd> opens it, <b>Copy</b> takes the lines. The keys of your trackers are masked. Look for anything else private before you paste.', ask: 'Lines of the log around that moment (Ctrl+L, on a Mac Command+L):' },
];
export const outline = report.map((r) => r.ask + '\n\n').join('\n');
export const write = {
  bug: `${site.repo}/issues/new?template=bug_report.yml`,
  search: `${site.repo}/issues?q=is%3Aissue`,
  ask: `${site.repo}/discussions/new?category=q-a`,
  secret: `${site.repo}/security/advisories/new`,
};
/** The questions that stand under the field before anything is typed. */
export const first = ['smartscreen', 'firewall', 'where', 'seedless', 'how-updates'];
