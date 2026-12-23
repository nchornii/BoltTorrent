// What the page about the logo says of it. The numbers are those of tools/brand/bolt.py, the colours too; the files in
// public/brand are copies of what tools/brand/make.py writes (names changed so that a saved file says what it is).
import { HEAD, SHANK } from '../draw/brand';

export const lemon = '#E4F21A', ink = '#0A0A0B', paper = '#EEEDE8', chalk = '#F4F4F5';
/** How far apart two colours are to the eye, as WCAG counts it: 1 to 21. */
export function contrast(a: string, b: string) {
  const light = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
  const [p, q] = [light(a), light(b)].sort((x, y) => y - x);
  return (p + 0.05) / (q + 0.05);
}

/** The fifteen numbers in their order, each with what it measures. */
const text = {
  head: [
    'Where the head begins, counted from the left side of the field.',
    'Where it ends. That leaves 12 on the right as well, so the head stands in the middle.',
    'The top of the head.',
    'Its lower side. The head is 19.5 high and flat below.',
    'What is cut from its upper corners, at 45 degrees, as on a hexagonal bolt.',
    'The radius of its corners. The four upper ones, left by the cut, take 1.4 times as much.',
  ],
  shank: [
    'The top of the lightning, 7.5 below the head. Close that gap and you have drawn a hammer.',
    'Where the lightning begins.',
    'How wide it is.',
    'The level of its right step.',
    'The level of its left step, 13 lower.',
    'How far a step goes out. Both are the same.',
    'Where the tip would be if it were sharp. Rounded off, it ends at 94.9.',
    'How the lightning leans: .30 across for each 1 down, which is 16.7 degrees. Every slanted edge has it, except the long one.',
    'The radius of its corners. The two inner ones take .6 of it and the tip .9.',
  ],
};
const lines = (v: readonly number[]) => v.map((n) => String(n).replace(/^0\./, '.') + (n === 0.3 ? '0' : ''));
export const code = [
  { name: 'head', args: lines(HEAD).map((n, i) => ({ n, d: text.head[i] })) },
  { name: 'shank', args: lines(SHANK).map((n, i) => ({ n, d: text.shank[i] })) },
];

export type Asset = { file: string; t: string; d: string; dark?: boolean; tall?: boolean };
export const assets: Asset[] = [
  { file: 'bolttorrent-on-light.svg', t: 'The name, for light ground', d: 'All of it in ink' },
  { file: 'bolttorrent-on-dark.svg', t: 'The name, for dark ground', d: 'Chalk letters, a lemon bolt', dark: true },
  { file: 'bolttorrent-icon.svg', t: 'The icon', d: 'The bolt on its lemon tile', tall: true },
  { file: 'bolttorrent-bolt.svg', t: 'The bolt alone', d: 'In ink, with room around it', tall: true },
  { file: 'bolttorrent-icon-256.png', t: 'The icon as a picture', d: '256 by 256 pixels', tall: true },
  { file: 'bolttorrent.ico', t: 'The icon for Windows', d: 'Nine sizes from 16 to 256, six of them drawn apart', tall: true },
];
