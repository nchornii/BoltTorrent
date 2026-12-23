// The shortcuts of the program, as its own page Settings, Shortcuts lists them (views/settings/access.rs, keys.rs).
export type Key = { k: string; d: string };
export const keyGroups: { t: string; keys: Key[] }[] = [
  { t: 'Windows and search', keys: [
    { k: 'Ctrl+P', d: 'Command palette' }, { k: 'Ctrl+1', d: 'Torrents, the first tab' }, { k: 'Ctrl+2', d: 'Statistics, the second tab' }, { k: 'Ctrl+F', d: 'Filter the list' }, { k: 'Ctrl+K', d: 'Search for torrents' },
    { k: 'Ctrl+R', d: 'RSS feeds and rules' }, { k: 'Ctrl+L', d: 'Technical log' }, { k: 'Ctrl+Shift+E', d: 'Event log' }, { k: 'Ctrl+,', d: 'Settings' }, { k: 'Ctrl+Shift+M', d: 'Mini window' },
    { k: 'Ctrl+Alt+L', d: 'Lock the window' }, { k: 'F1', d: 'The shortcuts that work here' }, { k: 'Esc', d: 'Close a panel or a dialog' },
  ] },
  { t: 'Adding', keys: [
    { k: 'Ctrl+O', d: 'Add a torrent or a link' }, { k: 'Ctrl+V', d: 'Paste a magnet or http link' }, { k: 'Ctrl+Shift+O', d: 'Add several links' }, { k: 'Ctrl+Shift+N', d: 'Share a folder or a file' },
  ] },
  { t: 'The list', keys: [
    { k: '↑', d: 'Previous torrent' }, { k: '↓', d: 'Next torrent' }, { k: 'Home', d: 'First torrent' }, { k: 'End', d: 'Last torrent' }, { k: 'Enter', d: 'Open the details' }, { k: 'Shift+↓', d: 'Select several' }, { k: 'Ctrl+A', d: 'Select all' },
    { k: 'Ctrl+Shift+A', d: 'Invert the selection' }, { k: 'Shift+F10', d: 'The torrent’s menu' },
  ] },
  { t: 'Torrents', keys: [
    { k: 'Space', d: 'Pause or resume' }, { k: 'Del', d: 'Remove' }, { k: 'Ctrl+Z', d: 'Bring back what was just removed' }, { k: 'Alt+Enter', d: 'Category, tags, limits' }, { k: 'F2', d: 'Rename the torrent or a file' }, { k: 'Ctrl+Shift+F', d: 'Force start, out of the queue' },
    { k: 'Ctrl+Shift+R', d: 'Check the files' }, { k: 'Ctrl+Shift+U', d: 'Announce to the trackers now' }, { k: 'Ctrl+Alt+P', d: 'Pause every torrent of the tab' }, { k: 'Ctrl+Alt+R', d: 'Resume every torrent of the tab' },
    { k: 'Ctrl+E', d: 'Open the folder' }, { k: 'Ctrl+C', d: 'Copy the name' }, { k: 'Ctrl+Shift+C', d: 'Copy the magnet link' }, { k: 'Ctrl+S', d: 'Save the .torrent file' },
  ] },
  { t: 'Download queue', keys: [
    { k: 'Alt+↑', d: 'Up the queue' }, { k: 'Alt+↓', d: 'Down the queue' }, { k: 'Alt+Home', d: 'To the top of the queue' }, { k: 'Alt+End', d: 'To the bottom of the queue' },
  ] },
  { t: 'View and speed chart', keys: [
    { k: 'Ctrl+H', d: 'Fold or unfold the tiles' }, { k: 'Ctrl+Shift+Q', d: 'Quiet mode' }, { k: 'Ctrl+Shift+T', d: 'Next theme: system, dark, light' }, { k: 'Ctrl+J', d: 'Classic: show or hide the details' }, { k: 'Ctrl+Shift+J', d: 'Classic: details below or on the right' },
    { k: '←', d: 'Speed chart: earlier' }, { k: '→', d: 'Speed chart: later' }, { k: 'Shift+←', d: 'Speed chart: select a stretch of time' },
  ] },
];
// Shortcuts that are another one on a Mac (keys.rs), the rest swap Ctrl for Command, Alt for Option and Del for Backspace.
const other: Record<string, string> = { 'Ctrl+H': '⇧⌘H', 'Ctrl+Shift+Q': '⇧⌘D', 'Alt+Home': '⌥⌘↑', 'Alt+End': '⌥⌘↓', Home: '⌘↑', End: '⌘↓', 'Shift+F10': '⌃↩' };
const sign: Record<string, string> = { Ctrl: '⌘', Alt: '⌥', Shift: '⇧', Del: '⌫', Enter: '↩', Space: 'Space', Esc: 'Esc' };
export const macKey = (k: string) => {
  if (other[k]) return other[k];
  const p = k.split('+').map((x) => sign[x] ?? x), key = p.pop()!, order = ['⌃', '⌥', '⇧', '⌘'];
  return p.sort((x, y) => order.indexOf(x) - order.indexOf(y)).join('') + key;
};
