// The two networks as two sockets on the back of the window: an open one, and one whose wire goes through the adapter.
import { at, bar, box, draw, el, line, poly, type P3 } from '../../draw/iso';
import { $ } from '../util';

export function two(root: HTMLElement) {
  for (const kind of ['free', 'vpn'] as const) {
    const svg = $<SVGSVGElement>(`[data-net=${kind}]`, root), g = el('g', { transform: 'translate(62 148)' }, svg), vpn = kind === 'vpn';
    const flat = (b0: number, b1: number): P3[] => [[13, b0, 0], [27, b0, 0], [27, b1, 0], [13, b1, 0]];
    draw(g, box(4, 196, 0, 36, 216, 34)); // what is out there
    el('path', { class: 'ln', d: [8, 14, 20, 26].map((z) => line([[9, 196, z], [31, 196, z]])).join('') }, g);
    el('path', { class: 'tw-wire' + (vpn ? ' on' : ''), d: poly(flat(0, 196)) }, g); el('path', { class: 'ln', d: line([[13, 0, 0], [13, 196, 0]]) + line([[27, 0, 0], [27, 196, 0]]) }, g);
    const pack = (b: number) => at(draw(g, box(-9, -9, 0, 9, 9, 13), vpn ? 'dark' : ''), 20, b);
    if (vpn) { pack(172); pack(140); draw(g, box(-8, 74, 0, 48, 112, 40), 'lemon'); draw(g, bar(20, 93, 9, 40, 46)); pack(48); pack(16); } else for (const b of [172, 133, 94, 55, 16]) pack(b);
    draw(g, box(-34, -34, 0, 74, -4, 26));
  }
}
