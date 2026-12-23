// The sheet /from-qbittorrent/. What comes over, what changes on the way and what stays is stated in the README, the CHANGELOG
// and the import itself (crates/bolttorrent_core, qb_import); names of buttons are the program's own.

import { w } from '../i18n/t';

/** The list in the drawing, an example: the top row first. rate: what one tick adds to "sent"; 0 stands at its limit. */
export type Row = { name: string; size: number; sent: number; rate: number; folder: string; trackers: string; category: string; tags: string; limits: string };
export const rows: Row[] = [
  { name: 'Arch Linux', size: 1.3, sent: 14.6, rate: 0.02, folder: 'D:\\Linux', trackers: w('3 trackers'), category: w('Linux'), tags: w('iso'), limits: w('ratio 20') },
  { name: 'Fedora 43', size: 2.4, sent: 9.84, rate: 0.01, folder: 'D:\\Linux', trackers: w('2 trackers'), category: w('Linux'), tags: w('iso'), limits: w('30 days') },
  { name: 'Sintel 4K', size: 4.4, sent: 3.12, rate: 0.03, folder: 'E:\\Films', trackers: w('3 trackers'), category: w('Video'), tags: w('film'), limits: w('2 MB/s') },
  { name: 'Big Buck Bunny', size: 0.87, sent: 1.74, rate: 0, folder: 'E:\\Films', trackers: w('3 trackers'), category: w('Video'), tags: w('film'), limits: w('ratio 2') },
  { name: 'Kdenlive lessons', size: 6.2, sent: 0.31, rate: 0.01, folder: 'E:\\Lessons', trackers: w('1 tracker'), category: w('Video'), tags: w('course'), limits: w('no limit') },
  { name: 'Godot demos', size: 1.7, sent: 0.14, rate: 0.02, folder: 'D:\\Code', trackers: w('2 trackers'), category: w('none'), tags: w('code'), limits: w('no limit') },
];
export const things = [
  { id: 'sent', t: 'Sent and ratio' }, { id: 'folder', t: 'Folder' }, { id: 'trackers', t: 'Trackers' },
  { id: 'category', t: 'Category' }, { id: 'tags', t: 'Tags' }, { id: 'limits', t: 'Limits' },
] as const;

export const comes = [
  { t: 'Folders and files', d: 'The same folder, the names you gave to files, the files you skipped and the ones you put first.' },
  { t: 'Unfinished downloads', d: 'The pieces they have. BoltTorrent checks a sample first, and the whole torrent if something does not match.' },
  { t: 'Trackers', d: 'All of them, and the web seeds.' },
  { t: 'Categories and tags', d: 'With each category’s folder and share limits. A category that is here already keeps what it has.' },
  { t: 'Limits', d: 'Ratio, seeding time, time without upload and speed, as you set them for each torrent.' },
  { t: 'Counters', d: 'Sent and received, seeding time, the day it was added and the day it was finished.' },
  { t: 'Its state', d: 'Stopped, forced or super seeding, sequential order, first and last pieces first, and the place in the queue.' },
];
export const changes = [
  { t: 'Removing at a limit', d: 'If a category or torrent was set to be removed at its share limit, it stops there instead.' },
  { t: 'Automatic management', d: 'It stays on only where it leaves your files where they are.' },
  { t: 'Files that are not on the disk', d: 'The torrent comes over stopped. <b>Use existing folder…</b> points it at the right place.' },
];
export const stays = [
  { t: 'The program’s settings', d: 'Its options, RSS feeds, search plugins and the password of its Web UI. RSS rules have an import of their own: export them there, then choose <b>Import qBittorrent’s rules…</b> in the menu over the rules.' },
  { t: 'Links without a file list', d: 'A magnet link that has not found its files yet, and a torrent with no file chosen.' },
  { t: 'The list itself', d: 'Complete, as it was. BoltTorrent writes nothing there.' },
];

/** What the program can say on the way, and what to do about it. */
export const says = [
  { q: 'Close qBittorrent first (its tray icon → Exit): it saves its list when it quits.', a: 'It is still running. Closing its window can leave it in the tray, so choose Exit there. On a Mac press ⌘Q.' },
  { q: 'Its list is in a database, which BoltTorrent can’t read.', a: 'In qBittorrent open Options, Advanced and set <b>Resume data storage type</b> to <b>Fastresume files</b>. Restart it, then close it.' },
  { q: 'qBittorrent worked only through …, and BoltTorrent goes through your ordinary network.', a: 'You had tied qBittorrent to an adapter, for example a VPN. Choose the adapter in Settings, Network first, or press <b>Bring over stopped</b>.' },
  { q: 'The group is not in Settings at all', a: 'There is no qBittorrent list in your user’s own folders. A portable qBittorrent keeps its list beside itself, and BoltTorrent does not look there.' },
];

export const same = [
  { t: 'The menus', d: 'File, Edit, Torrent, View, Tools and Help.', part: '.menus' },
  { t: 'The filters on the left', d: 'By status, category and tracker, with their counts.', part: '.c-side > :not(.c-pace)' },
  { t: 'The table', d: 'Sort it, group it, choose its columns.', part: '.c-head, .c-row' },
  { t: 'The tabs below', d: 'General, Trackers, Peers, HTTP sources, Files, Speed.', part: '.c-strip' },
];
