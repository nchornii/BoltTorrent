// Every view of the window that is drawn: its name, the words for those who do not see it, and what draws it.
import { classic } from './classic';
import { tablo } from './tablo';
import { create, gate, gatevpn } from './views/gate';
import { rss, rules, search } from './views/search';
import { palette } from './views/palette';
import { remote } from './views/remote';
import { files, journal, peers } from './views/side';
import { table } from './views/table';
import { access, appearance, downloads, shortcuts } from './views/settings';
import { stats, year } from './views/stats';
import { fixes } from './views/fixes';

export interface View { t: string; alt: string; classic?: boolean; draw: (live?: boolean) => string }
export const views: Record<string, View> = {
  palette: { t: 'The command palette', alt: 'The command palette over the BoltTorrent window: a line to type in, under it what can be done with the torrent that is picked and what is asked for most, each with its keys', draw: palette },
  remote: { t: 'Another computer', alt: 'The BoltTorrent window with a qBittorrent on another computer in it: a lilac bar with its name on top and a table of its thirteen torrents', draw: remote },
  files: { t: 'Details, Files', alt: 'The BoltTorrent window with a torrent of lessons selected and the tab Files beside the list: files with a tick, their size and how much of each is here', draw: files },
  peers: { t: 'Details, Peers', alt: 'The BoltTorrent window with the tab Peers beside the list: who the torrent is connected to, each with its program, country, share of the torrent and speed', draw: peers },
  journal: { t: 'Details, Log', alt: 'The BoltTorrent window with the tab Log beside the list: the torrent was added today, and its milestones will be written here', draw: journal },
  table: { t: 'The list as a table', alt: 'The BoltTorrent window with its list as a table: eight torrents in the groups Downloading, Seeding and Stopped, a day of uploading as small bars in each line, and a line of totals below', draw: table },
  tablo: { t: 'The window, Tablo', alt: 'The BoltTorrent window in the Tablo look: big tiles with speeds on top, a list of eight torrents below, the details of one on the right', draw: tablo },
  classic: { t: 'The window, Classic', alt: 'The BoltTorrent window in the Classic look: menus and a toolbar on top, filters by status, category and tracker on the left, a table of eight torrents and tabs with the details of one below', classic: true, draw: classic },
  create: { t: 'Create .torrent', alt: 'The dialog that makes a .torrent file over the BoltTorrent window: what to seed, a name, trackers, and two ticks, to make it private and to seed it right away', draw: create },
  gate: { t: 'Adding a torrent', alt: 'The dialog a new torrent opens over the BoltTorrent window: its name and size, the folder it goes to, and its nine files with a tick and a size each', draw: gate },
  gatevpn: { t: 'Adding a torrent, with a VPN', alt: 'The same dialog with a choice first, to download the torrent or to seed files of your own through the VPN, then the folder and its files', draw: gatevpn },
  search: { t: 'Search', alt: 'The search dialog over the BoltTorrent window: a query, tabs with two searches, and six results with their size, seeds, where they were found, the date and a button to download', draw: search },
  rss: { t: 'RSS feeds', alt: 'The RSS dialog over the BoltTorrent window: folders and feeds on the left with how many items are new, the newest items on the right, each with its size, time and a button to download', draw: rss },
  rules: { t: 'RSS feeds, a rule', alt: 'The RSS dialog with one of its rules open: its name, the words a title must and must not have, the episodes, the feeds it watches, and beside them what fits it now', draw: rules },
  access: { t: 'Settings, Remote access', alt: 'Settings over the BoltTorrent window, open on Remote access: the web UI is on, with its address, who can connect, its port and HTTPS', draw: access },
  downloads: { t: 'Settings, Downloads', alt: 'Settings over the BoltTorrent window, open on Downloads: the folder new files go to, where finished ones move, the guard that pauses downloads when the disk fills up, and what the computer does when all is downloaded', draw: downloads },
  appearance: { t: 'Settings, Appearance', alt: 'Settings over the BoltTorrent window, open on Appearance: the looks Tablo and Classic, four dark and three light themes, and a small window that shows the one chosen', draw: appearance },
  shortcuts: { t: 'Settings, Shortcuts', alt: 'Settings over the BoltTorrent window, open on Shortcuts: what the keys do, each with its keys drawn as caps', draw: shortcuts },
  stats: { t: 'Stats, 30 days', alt: 'The Stats tab of the BoltTorrent window over 30 days: 206 GB sent and 112 GB received, a chart of the traffic by day, the latest awards, and below them the records and the ratio over time', draw: stats },
  year: { t: 'Stats, 12 months', alt: 'The Stats tab of the BoltTorrent window over 12 months: 2.0 TB sent and 531 GB received, a chart of the traffic by month, the latest awards, and below them the records and the ratio over time', draw: year },
  fixes: { t: 'What to fix', alt: 'The list of problems hanging from the red number in the title bar of the BoltTorrent window: five of them, each with what happened and the button that mends it', draw: fixes },
};
