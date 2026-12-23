// The 45 awards anybody can see, in the words of the program (English table of bolttorrent_desktop), and where they stand in its gallery.
// 19 more are secret: they are never named here, only shown as the covered cup (hidden.tgs).
// still: the moment of the animation that is drawn as the still picture, 0 to 1.
import { w } from '../i18n/t';

export type Award = { id: string; name: string; how: string; group: string; still?: number };
export const SECRET = 19;

export const awards: Award[] = [
  { id: 'first_copy', name: w('First seed'), how: w('Give away one whole copy of a torrent'), group: 'Sharing' },
  { id: 'copies_10', name: w('Ten copies'), how: w('Give away 10 copies, all torrents together'), group: 'Sharing' },
  { id: 'copies_100', name: w('A hundred copies'), how: w('Give away 100 copies, all torrents together'), group: 'Sharing' },
  { id: 'copies_1000', name: w('A thousand copies'), how: w('Give away 1000 copies, all torrents together'), group: 'Sharing' },
  { id: 'copies_10000', name: w('Ten thousand copies'), how: w('Give away 10,000 copies, all torrents together'), group: 'Sharing' },
  { id: 'ratio_2', name: w('Twice over'), how: w('Reach ratio 2 on one torrent'), group: 'Sharing' },
  { id: 'ratio_5', name: w('Fivefold'), how: w('Reach ratio 5 on one torrent'), group: 'Sharing' },
  { id: 'ratio_10', name: w('Tenfold'), how: w('Reach ratio 10 on one torrent'), group: 'Sharing' },
  { id: 'ratio_50', name: w('Fiftyfold'), how: w('Reach ratio 50 on one torrent'), group: 'Sharing' },
  { id: 'ratio_100', name: w('Hundredfold'), how: w('Reach ratio 100 on one torrent'), group: 'Sharing' },
  { id: 'up_100g', name: w('A hundred gigabytes'), how: w('Upload 100 GB in all'), group: 'Sharing' },
  { id: 'up_1t', name: w('Terabyte'), how: w('Upload 1 TB in all'), group: 'Sharing' },
  { id: 'up_10t', name: w('Ten terabytes'), how: w('Upload 10 TB in all'), group: 'Sharing' },
  { id: 'up_100t', name: w('A hundred terabytes'), how: w('Upload 100\u{a0}TB in all'), group: 'Sharing' },
  { id: 'first_download', name: w('First download'), how: w('Download a torrent to the end'), group: 'Downloads' },
  { id: 'downloads_10', name: w('Ten downloads'), how: w('Download 10 torrents'), group: 'Downloads' },
  { id: 'downloads_100', name: w('A hundred downloads'), how: w('Download 100 torrents'), group: 'Downloads' },
  { id: 'downloads_1000', name: w('A thousand downloads'), how: w('Download 1000 torrents'), group: 'Downloads' },
  { id: 'down_100g', name: w('Stocked up'), how: w('Download 100 GB in all'), group: 'Downloads' },
  { id: 'down_1t', name: w('Full pantry'), how: w('Download 1 TB in all'), group: 'Downloads' },
  { id: 'down_10t', name: w('Dragon’s hoard'), how: w('Download 10\u{a0}TB in all'), group: 'Downloads' },
  { id: 'first_incoming', name: w('Found you'), how: w('A peer connects to your VPN seeding by itself'), group: 'Network' },
  { id: 'air_day', name: w('A day on air'), how: w('Seed through the VPN for 24 hours without a drop'), group: 'Network' },
  { id: 'air_week', name: w('A week on air'), how: w('Seed through the VPN for 7 days without a drop'), group: 'Network' },
  { id: 'air_month', name: w('A month on air'), how: w('Seed through the VPN for 30 days without a drop'), group: 'Network' },
  { id: 'crowd_25', name: w('Company'), how: w('25 peers connected at once'), group: 'Network' },
  { id: 'crowd_100', name: w('Crowd'), how: w('100 peers connected at once'), group: 'Network' },
  { id: 'streak_7', name: w('A week straight'), how: w('Upload 7 days in a row'), group: 'Constancy' },
  { id: 'streak_30', name: w('Marathon'), how: w('Upload 30 days in a row'), group: 'Constancy' },
  { id: 'streak_100', name: w('A hundred days'), how: w('Upload 100 days in a row'), group: 'Constancy' },
  { id: 'streak_365', name: w('A whole year'), how: w('Upload 365 days in a row'), group: 'Constancy' },
  { id: 'veteran', name: w('Old-timer'), how: w('A year since the first day in the history'), group: 'Constancy' },
  { id: 'veteran_2', name: w('Two years'), how: w('Two years since the first day in the history'), group: 'Constancy' },
  { id: 'veteran_3', name: w('Three years'), how: w('Three years since the first day in the history'), group: 'Constancy' },
  { id: 'rescuer', name: w('Rescuer'), how: w('Give a whole copy of a torrent that has one seed at most'), group: 'Rarity' },
  { id: 'rescuer_10', name: w('Rescue service'), how: w('Give whole copies of 10 torrents that have one seed at most'), group: 'Rarity' },
  { id: 'last_seed', name: w('Last seed'), how: w('Seed a torrent for 24 hours as its only seed'), group: 'Rarity' },
  { id: 'feeds', name: w('Subscribed'), how: w('Add an RSS feed and a rule'), group: 'Mastery' },
  { id: 'seeker', name: w('Seeker'), how: w('Connect a search indexer'), group: 'Mastery' },
  { id: 'author', name: w('Author'), how: w('Create a .torrent of your own'), group: 'Mastery' },
  { id: 'timetable', name: w('On schedule'), how: w('Turn on the speed schedule'), group: 'Mastery' },
  { id: 'order', name: w('Tidy'), how: w('Give a torrent a category or a tag'), group: 'Mastery' },
  { id: 'night_shift', name: w('Night shift'), how: w('Upload between 1 and 5 a.m.'), group: 'Night' },
  { id: 'night_owl', name: w('Night owl'), how: w('30 nights with upload'), group: 'Night' },
  { id: 'night_100', name: w('Lighthouse'), how: w('100 nights with upload'), group: 'Night' },
];
/** In the order of the gallery. */
export const awardGroups = [...new Set(awards.map((a) => a.group))];
