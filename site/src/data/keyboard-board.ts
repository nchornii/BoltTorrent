// The drawn keyboard of the Keyboard sheet: where each key lies, and which shortcuts of keys.ts use it on which system.
import { w } from '../i18n/t';
import { keyGroups, macKey } from './keys';

export type Os = 'windows' | 'mac';
export type Mod = 'Control' | 'Alt' | 'Shift' | 'Meta';
/** w, m: the KeyboardEvent code of the key on a Windows and on a Mac keyboard. lw, lm: what is printed on it. x, y, u: place and width in key widths.
    p: column, row and width on a phone, where only the keys that are needed stay. */
export type BoardKey = { w: string; m: string; lw: string; lm: string; sub?: string; x: number; y: number; u: number; p?: string; pm?: string };

const out: BoardKey[] = [];
type Spec = [code: string, legend: string, u?: number, mac?: [code: string, legend: string, sub?: string]];
const row = (y: number, x: number, specs: (Spec | number)[]) => {
  for (const s of specs) {
    if (typeof s === 'number') { x += s; continue; }
    const [w, lw, u = 1, mac] = s;
    out.push({ w, lw, m: mac?.[0] ?? w, lm: mac?.[1] ?? lw, sub: mac?.[2], x, y, u }); x += u;
  }
};
const letters = (s: string): Spec[] => [...s].map((c) => [`Key${c}`, c]);
const f = (a: number, b: number): Spec[] => Array.from({ length: b - a + 1 }, (_, i) => [`F${a + i}`, `F${a + i}`]);
row(0, 0, [['Escape', 'Esc', 1, ['Escape', 'esc']], 1, ...f(1, 4), 0.5, ...f(5, 8), 0.5, ...f(9, 12), 0.5, ['PrintScreen', 'PrtSc', 1, ['F13', 'F13']], ['ScrollLock', 'ScrLk', 1, ['F14', 'F14']], ['Pause', 'Pause', 1, ['F15', 'F15']]]);
row(1, 0, [['Backquote', '`'], ...[...'1234567890'].map((c): Spec => [`Digit${c}`, c]), ['Minus', '-'], ['Equal', '='], ['Backspace', 'Backspace', 2, ['Backspace', '⌫', 'delete']], 0.5, ['Insert', 'Ins', 1, ['Help', 'fn']], ['Home', 'Home', 1, ['Home', 'home']], ['PageUp', 'PgUp', 1, ['PageUp', 'pg up']]]);
row(2, 0, [['Tab', 'Tab', 1.5, ['Tab', 'tab']], ...letters('QWERTYUIOP'), ['BracketLeft', '['], ['BracketRight', ']'], ['Backslash', '\\', 1.5], 0.5, ['Delete', 'Del', 1, ['Delete', '⌦']], ['End', 'End', 1, ['End', 'end']], ['PageDown', 'PgDn', 1, ['PageDown', 'pg dn']]]);
row(3, 0, [['CapsLock', 'Caps Lock', 1.75, ['CapsLock', 'caps lock']], ...letters('ASDFGHJKL'), ['Semicolon', ';'], ['Quote', '’'], ['Enter', 'Enter', 2.25, ['Enter', '↩', 'return']]]);
row(4, 0, [['ShiftLeft', 'Shift', 2.25, ['ShiftLeft', '⇧', 'shift']], ...letters('ZXCVBNM'), ['Comma', ','], ['Period', '.'], ['Slash', '/'], ['ShiftRight', 'Shift', 2.75, ['ShiftRight', '⇧', 'shift']], 1.5, ['ArrowUp', '↑']]);
row(5, 0, [['ControlLeft', 'Ctrl', 1.5, ['ControlLeft', '⌃', 'control']], ['MetaLeft', 'Win', 1.25, ['AltLeft', '⌥', 'option']], ['AltLeft', 'Alt', 1.5, ['MetaLeft', '⌘', 'command']], ['Space', 'Space', 6.5, ['Space', 'space']],
  ['AltRight', 'Alt', 1.5, ['MetaRight', '⌘', 'command']], ['ContextMenu', 'Menu', 1.25, ['AltRight', '⌥', 'option']], ['ControlRight', 'Ctrl', 1.5, ['ControlRight', '⌃', 'control']], 0.5, ['ArrowLeft', '←'], ['ArrowDown', '↓'], ['ArrowRight', '→']]);

/* A phone gets ten columns and the keys that are on duty */
const phone = (codes: string[], y: number, x = 1) => codes.forEach((c) => { const [code, w = '1'] = c.split(':'); const k = out.find((o) => o.w === code); if (k) k.p = `${x}/${y}/${w}`; x += +w; });
phone(['Escape', 'F2', 'F10', 'Digit1:.75', 'Digit2:.75', 'Home:1.5', 'End', 'ArrowUp', 'ArrowDown', 'Delete'], 1); // in quarters of a key
phone([...'QWERTYUIOP'].map((c) => `Key${c}`), 2);
phone([...'ASDFGHJKL'].map((c) => `Key${c}`), 3); phone(['Comma'], 3, 10);
phone([...'ZXCVBNM'].map((c) => `Key${c}`), 4); phone(['Enter:1.5', 'ArrowLeft:.75', 'ArrowRight:.75'], 4, 8);
phone(['ControlLeft:2', 'AltLeft:2', 'ShiftLeft:2', 'Space:4'], 5);
const mac = (code: string, p: string) => { out.find((o) => o.w === code)!.pm = p; };
mac('Delete', '-'); mac('Backspace', '10/1/1'); mac('ControlLeft', '1/5/1'); mac('MetaLeft', '2/5/2'); mac('AltLeft', '4/5/2'); mac('ShiftLeft', '6/5/2'); mac('Space', '8/5/3');
export const keys = out;

/** The short word a key shows while its modifiers are held. */
const words: Record<string, string> = {
  'Ctrl+P': w('Palette'), 'Ctrl+1': w('Torrents'), 'Ctrl+2': w('Statistics'), 'Ctrl+F': w('Filter'), 'Ctrl+K': w('Search'), 'Ctrl+R': w('RSS'), 'Ctrl+L': w('Log'), 'Ctrl+Shift+E': w('Events'), F1: w('Shortcuts'), 'Ctrl+Z': w('Bring back'), 'Ctrl+,': w('Settings'), 'Ctrl+Shift+M': w('Mini'), 'Ctrl+Alt+L': w('Lock'), Esc: w('Close'),
  'Ctrl+O': w('Add'), 'Ctrl+V': w('Paste'), 'Ctrl+Shift+O': w('Add links'), 'Ctrl+Shift+N': w('Share'),
  '↑': w('Previous'), '↓': w('Next'), Home: w('First'), End: w('Last'), Enter: w('Open the details'), 'Shift+↓': w('Select'), 'Ctrl+A': w('All'), 'Ctrl+Shift+A': w('Invert'), 'Shift+F10': w('Menu'),
  Space: w('Pause or resume'), Del: w('Remove'), 'Alt+Enter': w('Category, tags, limits'), F2: w('Rename'), 'Ctrl+Shift+F': w('Force'), 'Ctrl+Shift+R': w('Check'), 'Ctrl+Shift+U': w('Announce'), 'Ctrl+Alt+P': w('Pause all'), 'Ctrl+Alt+R': w('Resume all'),
  'Ctrl+E': w('Folder'), 'Ctrl+C': w('Name'), 'Ctrl+Shift+C': w('Magnet'), 'Ctrl+S': w('Save'),
  'Alt+↑': w('Up'), 'Alt+↓': w('Down'), 'Alt+Home': w('To the top'), 'Alt+End': w('To the end'),
  'Ctrl+H': w('Tiles'), 'Ctrl+Shift+Q': w('Quiet'), 'Ctrl+Shift+T': w('Theme'), 'Ctrl+J': w('Details'), 'Ctrl+Shift+J': w('Layout'), '←': w('Earlier'), '→': w('Later'), 'Shift+←': w('Select time'),
};
const codes: Record<string, string> = { ',': 'Comma', '↑': 'ArrowUp', '↓': 'ArrowDown', '←': 'ArrowLeft', '→': 'ArrowRight', '↩': 'Enter', '⌫': 'Backspace', Del: 'Delete', Esc: 'Escape' };
const codeOf = (k: string) => codes[k] ?? (/^[A-Z]$/.test(k) ? `Key${k}` : /^\d$/.test(k) ? `Digit${k}` : k);
const signs: Record<string, Mod> = { Ctrl: 'Control', Alt: 'Alt', Shift: 'Shift', '⌃': 'Control', '⌥': 'Alt', '⇧': 'Shift', '⌘': 'Meta' };
const split = (k: string, os: Os) => (os === 'windows' ? k.split('+') : [...(/^[⌃⌥⇧⌘]+/.exec(k)?.[0] ?? ''), k.replace(/^[⌃⌥⇧⌘]+/, '')]);

export type Combo = { id: number; group: string; d: string; word: string; parts: string[]; mods: Mod[]; code: string; win: string };
const table = (os: Os): Combo[] => keyGroups.flatMap((g) => g.keys.map((k) => ({ ...k, g: g.t }))).map(({ k, d, g }, id) => {
  const parts = split(os === 'mac' ? macKey(k) : k, os);
  return { id, group: g, d, word: words[k], parts, mods: parts.slice(0, -1).map((p) => signs[p]), code: codeOf(parts[parts.length - 1]), win: k };
});
export const combos: Record<Os, Combo[]> = { windows: table('windows'), mac: table('mac') };
for (const c of [...combos.windows, ...combos.mac]) if (!c.word || !keys.some((k) => k.w === c.code || k.m === c.code)) throw new Error(`keyboard-board.ts: "${c.win}" has no word or no key`);

/** Shortcuts the browser or the system never hands to a page, or acts on first. The drill leaves them out. */
export const kept: Record<Os, string[]> = {
  windows: ['Ctrl+1', 'Ctrl+2', 'Ctrl+Shift+N', 'Ctrl+Shift+T', 'Ctrl+Shift+Q', 'F1', 'Esc'],
  mac: ['Ctrl+1', 'Ctrl+2', 'Ctrl+,', 'Ctrl+Shift+N', 'Ctrl+Shift+T', 'F1', 'Esc'],
};
/** Bound in the program (views/mod.rs, views/list/mod.rs, views/classic/mod.rs) but not on its list. */
export const twins: Record<string, string> = {
  'Control+KeyN': 'Ctrl+O', 'Control+Shift+KeyP': 'Ctrl+P', 'ContextMenu': 'Shift+F10', 'Shift+ArrowUp': 'Shift+↓', 'Shift+ArrowRight': 'Shift+←',
};
/** What the program binds and the list does not say. The sheet does not call these free. */
export const quiet = ['Control+Digit3', 'Control+Shift+KeyL', 'Control+KeyB', 'Control+KeyX', 'Shift+Home', 'Shift+End', 'Control+Enter'];
/** macOS has these for itself. */
export const system = ['Meta+KeyQ', 'Meta+KeyW', 'Meta+KeyM', 'Meta+Digit0', 'Meta+KeyH', 'Alt+Meta+KeyH', 'Meta+Space', 'Meta+Tab'];
