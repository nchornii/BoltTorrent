// Draws the keyboard as HTML: the big one whose keys can be pressed, and the small one beside the list.
import { combos, keys, type Combo } from '../data/keyboard-board';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');
const area = (p: string | undefined, name: string) => { if (!p || p === '-') return ''; const [x, y, w] = p.split('/'); return `--${name}c:${(+x - 1) * 4 + 1}/span ${+w * 4};--${name}r:${y};`; };

/** The keys at rest, as they are printed before any script runs: Ctrl is down on Windows. */
export function board(big: boolean) {
  const lit = new Map(combos.windows.filter((c) => c.mods.join() === 'Control').map((c) => [c.code, c]));
  return keys.map((k) => {
    const mod = /^(Control|Alt|Shift|Meta)/.exec(k.w)?.[0], c = lit.get(k.w), used = mod ? mod !== 'Meta' : combos.windows.some((x) => x.code === k.w);
    const cls = ['key', mod && 'mod', k.u > 1.2 && 'wide', !used && 'idle', big && c && 'on', big && k.w === 'ControlLeft' && 'on down', !k.p && 'np', k.pm ? (k.pm === '-' ? 'nm' : 'pm') : '', k.u === 1 && k.lw.length > 2 && (k.lw.length > 3 ? 'long' : 'three')].filter(Boolean).join(' ');
    const style = `--c:${Math.round(k.x * 4) + 1}/span ${Math.round(k.u * 4)};--r:${k.y ? k.y + 2 : 1};${area(k.p, 'p')}${area(k.pm, 'm')}`;
    const legs = k.lw === k.lm && !k.sub ? `<b>${esc(k.lw)}</b>` : `<b class="w">${esc(k.lw)}</b><b class="m">${esc(k.lm)}${k.sub ? `<small>${k.sub}</small>` : ''}</b>`;
    const tag = big ? 'button type="button" tabindex="-1"' : 'i';
    return `<${tag} class="${cls}" data-w="${k.w}" data-m="${k.m}" style="${style}"><span class="cap">${legs}${big ? ` <em>${c ? esc(c.word) : ''}</em>` : ''}</span></${big ? 'button' : 'i'}>`;
  }).join('');
}
/** The keys of a shortcut as caps in a line of text. */
export const caps = (c: Combo) => c.parts.map((p) => `<kbd>${esc(p)}</kbd>`).join('<span class="plus">+</span>');
