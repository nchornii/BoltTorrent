// The command palette over Tablo (views/palette.rs): one line to type in, what can be done with the torrent that is picked, and what is asked for most.
import { cx, each, ic, over } from '../kit';
import { tablo } from '../tablo';

const groups: [string, [icon: string, words: string, keys: string][]][] = [
  ['Arch Linux 2026.12.01', [['pause', 'Pause', 'Space'], ['folder-open', 'Open folder', 'Ctrl+E'], ['trash', 'Remove…', 'Del']]],
  ['Common', [['plus', 'Add torrent or link…', 'Ctrl+O'], ['telescope', 'Find torrents…', 'Ctrl+K'], ['pause', 'Pause all', 'Ctrl+Alt+P'], ['feather', 'Turn on Quiet mode', 'Ctrl+Shift+Q'], ['settings', 'Open Settings', 'Ctrl+,']]],
];
export const palette = () => over(tablo(), `<div class="pa-box"><div class="pa-ask">${ic('search')}<span>A command, a setting or a torrent</span><kbd>Esc</kbd></div>
<div class="pa-list">${each(groups, ([t, of], g) => `<span class="pa-group">${t}</span>${each(of, ([icon, words, keys], i) => { const at = !g && !i; return `<div ${cx('pa-item', at && 'pa-at')}>${ic(icon, 16, at)}<span>${words}</span><small>${keys}</small></div>`; })}`)}</div></div>`, 'pa-over');
