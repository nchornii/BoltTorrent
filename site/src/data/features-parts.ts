// The parts of the two looks, for the plate at the top of the Features sheet. Pixels of a 1682 x 1054 picture; light and dark have the same places.
// part: what comes out of the window, a CSS selector (app/part.ts). from: the side of the window its number stands on. to: where the leader ends, ru: the same where the window speaks Russian and its words stand elsewhere.
export type Side = 'top' | 'left' | 'right' | 'bottom';
export type Part = { t: string; d: string; part: string; from: Side; to: [number, number]; ru?: [number, number] };
export const placed = (p: Part, russian: boolean): Part => (russian && p.ru ? { ...p, to: p.ru } : p);
export type LookId = 'tablo' | 'classic';
export const W = 1682, H = 1054;

export const looks: { id: LookId; t: string; alt: { light: string; dark: string }; parts: Part[] }[] = [
  { id: 'tablo', t: 'Tablo', alt: {
    light: 'BoltTorrent in the Tablo look, light: download speed with its graph, the queue, eight torrents in rows, and the details of one with its map of pieces',
    dark: 'The same window in the Tablo look, dark',
  }, parts: [
    { t: 'Download speed', d: 'The big figure is now, the graph is the last 30 minutes or any span up to a month. Drag across it to see which torrents moved how much.', part: '[data-tile=speed]', from: 'top', to: [236, 122] },
    { t: 'Commands', d: 'Type what you want: a command, a setting or the name of a torrent. If a command has a key, it stands beside it, so you learn it on the way.', part: '.a-commands', from: 'top', to: [632, 14] },
    { t: 'The queue', d: 'When everything will be done, and what the computer does then. It can go to sleep or shut down, with a minute for you to say no.', part: '[data-tile=queue]', from: 'top', to: [835, 84] },
    { t: 'Details of one torrent', d: 'What it does now, its log, peers, trackers, sources and options. The arrow at the top takes the panel out into a window of its own.', part: '.a-details', from: 'top', to: [1447, 84] },
    { t: 'The map of pieces', d: 'Black is what you have, in the order of the file. The words below it say how many copies of each piece your peers have.', part: '.a-map', from: 'right', to: [1651, 850] },
    { t: 'A download', d: 'Size, time left and peers in one line, then how far it is and how fast. Right-click it for everything else.', part: '[data-id=arch]', from: 'left', to: [28, 364] },
    { t: 'A seed', d: 'It is downloaded, so its bar shows how much it has given back, on the way to the limit or the next milestone.', part: '[data-id=godot] > .strip, [data-id=godot] > .p', from: 'bottom', to: [945, 691] },
    { t: 'The bottom line', d: 'Peers, what this session has moved so far, how much room is left on the disk, and the log.', part: '.a-status', from: 'bottom', to: [232, 1037], ru: [240, 1037] },
  ] },
  { id: 'classic', t: 'Classic', alt: {
    light: 'BoltTorrent in the Classic look, light: menus, a toolbar, a sidebar of filters, a dense table and a details pane below',
    dark: 'The same window in the Classic look, dark',
  }, parts: [
    { t: 'Menus', d: 'Where your hand looks for them. File, Remote qBittorrent opens the one on your server or NAS.', part: '.menus', from: 'top', to: [358, 14], ru: [415, 14] },
    { t: 'Speed limits', d: 'Down and up, two presses away. The speeds in the menu are yours to choose, and Quiet mode, which caps upload while you play or call, is there too.', part: '.c-limits', from: 'top', to: [1563, 64] },
    { t: 'The table', d: 'As dense as you like it. Rows can stand in groups by status, category, tracker, folder or day, and a wide table scrolls sideways.', part: '.c-head, .c-row', from: 'right', to: [1674, 275] },
    { t: 'Tabs of details', d: 'General, log, trackers, peers, HTTP sources, files, speed, options. The pane goes below, to the right or into its own window.', part: '.c-strip', from: 'right', to: [1672, 700] },
    { t: 'The map of pieces', d: 'Blue is done. The green line under it shows how many copies there are among your peers, 10.27 in this case.', part: '.c-facts > .bar', from: 'right', to: [1672, 760] },
    { t: 'Filters', d: 'By state, category and tracker. Drag a torrent onto a category to put it there, right-click a line to act on all of it.', part: '.c-side > :not(.c-pace)', from: 'left', to: [16, 420] },
    { t: 'Speed over time', d: 'Down and up over the last minutes, at the foot of the sidebar. A press on it opens Statistics.', part: '.c-pace', from: 'left', to: [16, 990] },
    { t: 'The status bar', d: 'The port, DHT nodes, speed both ways with the totals of this session, and the room left on the disk.', part: '.c-status', from: 'bottom', to: [424, 1037], ru: [436, 1037] },
  ] },
];
