// The figures of the Features sheet: which view of the window belongs to which line of the list, and the part of it that comes out.
// The lines are those of features.ts, word for word.
import { w } from '../i18n/t';
import type { Box } from '../app/part';
import { groups } from './features';

export const figures: Record<string, { t: string; alt: string }> = {
  gate: { t: w('Adding a torrent'), alt: 'The dialog that adds a torrent: the category, the folder, a search in its files, and nine files with checkboxes' },
  files: { t: w('The files of a torrent'), alt: 'The details of a video torrent at 7 percent, with its files, and under them a button that opens it in a player' },
  fixes: { t: w('What to fix'), alt: 'The What to fix panel with five problems, each with buttons that deal with it' },
  downloads: { t: w('Settings, Downloads'), alt: 'Settings open at Downloads: folders, disk space, and the list On this page' },
  classic: { t: w('The Classic look'), alt: 'The Classic look: menus, a toolbar, a sidebar of filters, a table and a details pane' },
  tablo: { t: w('The Tablo look'), alt: 'The Tablo look: speed, upload, queue and today in tiles, eight torrents in rows, details on the right' },
  create: { t: w('Create .torrent'), alt: 'The dialog Create .torrent: what to seed, name, trackers, private, seed it right away' },
  gatevpn: { t: w('Adding, with VPN seeding on'), alt: 'The add dialog asks first: download, or seed your own files through the VPN' },
  access: { t: w('Settings, Remote access'), alt: 'Settings open at Remote access: the Web UI is on, with its address and port' },
  remote: { t: w('A remote qBittorrent'), alt: 'The list of a remote qBittorrent called Seedbox, under a violet title bar' },
  search: { t: w('Search'), alt: 'Search results for ubuntu from several engines in one table, sorted by seeders' },
  rss: { t: w('RSS, new items'), alt: 'RSS feeds in folders, and their new items with a Download button each' },
  rules: { t: w('RSS, a rule'), alt: 'A download rule for Fedora releases: words it must and must not contain, feeds, an episode filter' },
  stats: { t: w('Statistics, 30 days'), alt: 'Statistics for 30 days: sent, received, ratio, peak speed, a chart of traffic by day, and the latest awards' },
  year: { t: w('Statistics, a year'), alt: 'Statistics for 12 months with a chart by month, the awards, records and the ratio over time' },
  peers: { t: w('Peers of a torrent'), alt: 'The peers of a torrent with their client, country, lock for encryption, progress and speed' },
  table: { t: w('Tablo, as a table'), alt: 'The list as a table grouped by state, with totals' },
  journal: { t: w('The log of a torrent'), alt: 'The log of one torrent, with highlights and the full log' },
  appearance: { t: w('Settings, Appearance'), alt: 'Settings open at Appearance: two looks, seven themes and a live preview' },
  palette: { t: w('The command palette'), alt: 'The command palette with commands and their keys' },
  shortcuts: { t: w('Settings, Shortcuts'), alt: 'Settings open at Shortcuts: a table of commands and keys' },
};

/** see: the figures of a line, and the part of the window it speaks of, as a CSS selector (app/part.ts). more: words people look for that the line does not use. to: another sheet that says more. */
export type Line = { see?: [fig: string, part: string][]; more?: string; to?: { href: string; t: string } };
export const lines: Record<string, Line> = {
  'Add by .torrent file, magnet link or http link: drop it, paste it or open the dialog': { see: [['gate', '.gt .dh > span']], more: 'url open import' },
  'Pick files by checkbox or by mask, such as *.mkv or /regex/': { see: [['gate', '.gt-mask']], more: 'select wildcard regular expression' },
  'High, normal or no priority for each file': { see: [['files', '.fi-prio']], more: 'skip' },
  'Sequential order, or first and last pieces first': { more: 'in order' },
  'Watch video or listen to audio while it downloads, with an .m3u8 playlist for VLC and others': { see: [['files', '.act .watch']], more: 'stream streaming play player preview movie music' },
  'Rename files and folders, even before the start': { see: [['gate', '.gt-files .is-hot .a-check']], more: 'name' },
  'Point a torrent at a folder that already has its files, under any name': { see: [['fixes', '.wf-fix:nth-child(3)']], more: 'existing cross-seed relocate' },
  'Original, subfolder or flat content layout, and file names left out by mask': { see: [['gate', '.gt-files > :last-child']], more: 'exclude skip' },
  'Watch folders, each with its own category and layout': { see: [['downloads', '.sg-parts > :nth-child(5)']], more: 'monitored auto add' },
  'Categories with their own folder, limits and tags, which take new torrents by name': { see: [['classic', '.c-side > :nth-child(n+9):nth-child(-n+12)']], more: 'labels automatic management' },
  'Reserve disk space, keep unfinished files in a folder of their own': { more: 'preallocate incomplete temp' },
  'Several torrents in one window: dropped files and pasted links, one Download button for all': { more: 'batch many bulk multiple' },
  'Download a plain file by its link, beside the torrents and with the same limits': { more: 'http https direct download manager zip' },
  'A folder for the parts of files you did not choose, so that yours holds your files alone': { more: 'unwanted border pieces skipped' },
  'A small window of its own for a link you click while the program is in the tray': { more: 'magnet add dialog popup minimized' },
  'Without a window on a computer that stays on, managed from a browser': { more: 'headless server nas raspberry pi daemon' },
  'An image for Docker, for x86-64 and 64-bit ARM, which runs as an ordinary user': { more: 'container compose ghcr podman' },
  'On Linux without Docker, a program and a service file for systemd': { more: 'service daemon' },
  'On Linux it asks first when another VPN takes the name of yours, such as tun0': { more: 'interface wg0 leak' },
  'Peers that dropped off are called back, after 10 seconds, a minute, 5 minutes and for a day': { more: 'reconnect remember' },
  'A download slower than its share looks for more peers by itself': { more: 'slow dht announce' },
  'Trackers in a table: the seeds and peers each one reports, and when it is asked next': { more: 'columns sort announce' },
  'Your own speeds in the speed menu, one list for downloads, one for uploads, one for a single torrent': { more: 'presets limit custom' },
  'On Linux: the tray, notifications with buttons, and a frame like the other windows have': { more: 'gnome kde wayland x11 appimage' },
  'Check only the files you choose, such as one film of a huge torrent': { more: 'recheck verify hash' },

  'Limits by ratio, by time and by time without upload, for all torrents or for one': { see: [['tablo', '.is-done .nm, .is-done .l']], more: 'share limit seeding goal' },
  'Queues for downloads and for seeds, slow torrents left out of them': { see: [['tablo', '[data-tile=queue]']], more: 'queue at once active' },
  'Share a folder with a friend by link: drop it on the window, press Enter, send the link': { more: 'send files magnet friend' },
  'Create a .torrent, v1, v2 or hybrid, and seed it at once': { see: [['create', '.gt-checks > :nth-child(2)']], more: 'make new publish' },
  'Delete some files of a torrent and go on seeding the rest': { more: 'remove partial' },
  'Copies you gave away, from Sprout to Taiga': { see: [['tablo', '[data-id=bunny] .nm']], more: 'tree grove forest milestone' },
  '64 awards, 19 of them secret': { more: 'achievements trophies', to: { href: '/awards/', t: 'Awards' } },
  'Quiet mode: one switch caps upload so games and calls keep the network': { see: [['tablo', '.a-title > .a-tool:nth-child(7)']], more: 'throttle turtle slow bandwidth' },
  'Alternative speed limits on a schedule': { more: 'throttle bandwidth timer scheduler' },

  'Every socket tied to the adapter you pick: trackers, peers and DNS': { more: 'bind interface kill switch', to: { href: '/vpn/', t: 'VPN seeding' } },
  'Stops within a second when the adapter goes, returns by itself': { more: 'kill switch killswitch leak' },
  'Files opened read-only, and nothing is ever downloaded there': { see: [['gatevpn', '.gt-ways > :nth-child(2)']] },
  'A health page: the adapter, the port, incoming peers, trackers, the last day by the hour': { more: 'status' },

  'Your list comes over from qBittorrent in one go': { more: 'import migrate move switch', to: { href: '/from-qbittorrent/', t: 'From qBittorrent' } },
  'Web UI and WebAPI v2 compatible with qBittorrent, with HTTPS and login': { see: [['access', '.sg-rows > :nth-child(2)']], more: 'browser remote password' },
  'A Web UI with the program’s two looks, at home on a phone too': { more: 'browser mobile remote tablo classic' },
  'Works with VueTorrent, Sonarr, Radarr, Prowlarr and phone apps': { see: [['access', '.sg-group:first-child > .sg-gh, .sg-group:first-child > .sg-about']], more: 'lidarr arr android ios mobile' },
  'A remote qBittorrent on a server, a NAS or a seedbox on a page of its own': { see: [['remote', '.rq-name, .rq-at']], more: 'connect' },
  'Run a program when a torrent is added or finishes': { more: 'script command hook' },
  'A local HTTP API with Prometheus metrics': { see: [['access', '.sg-parts > :nth-child(4)']], more: 'rest scripts grafana' },
  'E-mail when a download finishes': { more: 'mail smtp notification' },

  'Search from the first minute, in the Internet Archive, with nothing to set up': { more: 'old films music books archive.org' },
  'Next episodes that download by themselves after one press on the first': { more: 'series shows season automatic auto download tv' },
  'Search across Jackett and Prowlarr indexers': { see: [['search', '.rf-table > div > :nth-child(4)']], more: 'torznab engine find' },
  'Search plugins in qBittorrent’s format': { see: [['search', '.df > :nth-child(2)']], more: 'python nova engine' },
  'RSS and Atom feeds with download rules, wildcards, regex and episode filters': { see: [['rss', '.rf-tabs > .rf-tab'], ['rules', '.rf-edit > :nth-child(-n+3)']], more: 'series shows automatic auto download' },
  'Import and export of rules in qBittorrent’s format': {},
  'Filters in the list such as size:>1gb, ratio:<1, added:<7d and tag:linux': { see: [['tablo', '.a-search']], more: 'search find query' },

  'BitTorrent v2 and hybrid torrents': { more: 'bep 52 btmh merkle' },
  'DHT, peer exchange, local peer discovery, uTP, UPnP and NAT-PMP': { see: [['classic', '.c-status > :nth-child(5)']], more: 'pex lsd port forwarding router' },
  'Protocol encryption: prefer, require, allow or off': { more: 'mse pe obfuscation' },
  'Web seeds and HTTP seeds': { see: [['classic', '.c-strip > :nth-child(5)']], more: 'bep 17 19 sources' },
  'I2P through i2pd or Java I2P': { more: 'anonymous sam' },
  'SOCKS5 proxy that no torrent traffic goes around': { more: 'tor anonymous' },
  'IP blocklists, and bans by peer, address, block or range': { more: 'ipfilter filter emule' },
  'Private torrents without DHT and peer exchange, tracker keys hidden everywhere': { see: [['create', '.gt-checks > :nth-child(1)']], more: 'passkey pex' },

  'Statistics by hour, day and month, with records and an export to CSV': { see: [['stats', '.csv'], ['year', '.sts-two > :first-child']], more: 'graph chart history traffic excel' },
  'Drag across the speed graph to see which torrents moved how much': { see: [['tablo', '[data-tile=speed] .chart']], more: 'chart' },
  'A map of pieces and of what your peers have': { see: [['tablo', '.a-map']], more: 'availability' },
  'Peers with their client, flags, encryption and, if you like, country': { see: [['peers', '.pe-peer:nth-child(3), .pe-peer:nth-child(4)']], more: 'ip geo' },
  'Why it is slow, in one sentence, with the button that helps': { more: 'speed slow stalled no seeds' },
  'What fills your disk, biggest first, and how much you get back': { more: 'free up space cleanup delete storage' },
  'What a new version brought, in a window with pictures and films': { more: 'changelog release notes news' },
  'What to fix: one list of problems, a button for each': { see: [['fixes', '.wf-panel']], more: 'errors warnings help' },
  'The list says why a torrent stopped: paused, low disk space, limit reached': { see: [['table', '.tb-row.still:nth-child(n+11) > .wo']], more: 'status state' },
  'A log for the program, for each torrent and for each peer': { see: [['journal', '.si-seg']], more: 'debug journal events' },

  'Two looks, each in light and dark, with your own accent, fonts, density and text size': { see: [['appearance', '.sg-looks']], more: 'theme colour color skin night mode customise customize' },
  'English, Russian, Portuguese of Brazil, Hungarian and Chinese, or a language you translate yourself': { more: 'language translation localization brazilian' },
  'Settings and commands found in your own words, such as “at night” or “port closed”': { more: 'search settings ask find option' },
  'A removed torrent comes back with Ctrl+Z, for ten minutes': { more: 'undo restore bring back deleted' },
  'A command palette and a key for every action': { see: [['palette', '.pa-item.pa-at'], ['shortcuts', '.sg-group:first-child .sg-row:first-child']], more: 'shortcuts hotkeys', to: { href: '/keyboard/', t: 'Keyboard' } },
  'A mini window that stays on top': { more: 'small widget compact' },
  'Settings that explain themselves, list what you changed and can be undone': { see: [['downloads', '.sg-item.changed']], more: 'options preferences help undo' },
  'A lock with a password': { more: 'security' },
  'On a Mac: the menu bar, Command shortcuts, progress in the Dock': { more: 'macos apple' },
  'Settings, rules and the list in one backup file': { more: 'export import restore move computer' },
};
// A line that was reworded in features.ts must be reworded here too
const known = new Set(groups.flatMap((g) => g.items));
for (const l in lines) if (!known.has(l)) throw new Error(`features-figs.ts: features.ts has no line "${l}"`);

/** The figures are numbered in the order the list first needs them. */
export const figNo = new Map<string, number>();
for (const g of groups) for (const i of g.items) for (const [f] of lines[i]?.see ?? []) if (!figNo.has(f)) figNo.set(f, figNo.size + 1);

/** What is shown of the window when a part of it comes out: left, top, width in its 1682 x 1054 units. The frame is 1.6 to 1. */
const middle: Record<string, number> = { gate: 841, gatevpn: 841, create: 840, palette: 841, fixes: 855 }; // a dialog is shown whole in its width
export const cropOf = (fig: string, [x, y, w, h]: Box): [number, number, number] => {
  const cw = Math.min(1682, Math.max(940, w * 1.45, h * 1.6 * 1.35)), ch = cw / 1.6;
  const inside = (v: number, hi: number) => Math.round(Math.min(Math.max(v, 0), hi));
  return [inside((middle[fig] ?? x + w / 2) - cw / 2, 1682 - cw), inside(y + h / 2 - ch / 2, Math.max(0, 1054 - ch)), Math.round(cw)];
};

/** What to say when somebody looks for a thing that is not in the list because it is not in the program. Every answer is from the README. */
export const answers: { words: string; a: string }[] = [
  { words: w('ads ad advert adverts advertising banner'), a: w('There are no ads, so there is no line about them.') },
  { words: w('telemetry analytics tracking spyware'), a: w('There is no telemetry. What it does talk to is written down in Help.') },
  { words: w('price premium pro paid pay cost subscription licence license'), a: w('It costs nothing, and there is no bigger version to buy. It is free software under the GPL.') },
  { words: w('account sign-up signup register registration'), a: w('You do not need an account.') },
];
