// The ten accents of Settings, Appearance (theme.rs, SWATCHES), and what the program makes of one (theme.rs, accent_pair, ink_for).
export const accents = [
  { name: 'Lime', hex: '#e4f21a' }, { name: 'Mint', hex: '#34d399' }, { name: 'Teal', hex: '#14b8a6' }, { name: 'Sky', hex: '#38bdf8' }, { name: 'Blue', hex: '#3b82f6' },
  { name: 'Violet', hex: '#8b5cf6' }, { name: 'Pink', hex: '#ec4899' }, { name: 'Orange', hex: '#f97316' }, { name: 'Gold', hex: '#eab308' }, { name: 'Silver', hex: '#c0c4cc' },
];
type C = [number, number, number];
const rgb = (h: string): C => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as C, hex = (c: C) => '#' + c.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
const light = (c: C) => c.map((v) => v / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
const contrast = (a: C, b: C) => { const [x, y] = [light(a), light(b)]; return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
const mix = (a: C, b: C, t: number) => a.map((v, i) => v * t + b[i] * (1 - t)) as C, BLACK: C = [0, 0, 0], WHITE: C = [255, 255, 255];
const readable = (c: C, bg: C, min: number, to: C) => { for (let i = 0; i <= 20; i++) { const m = mix(to, c, i / 20); if (contrast(m, bg) >= min) return m; } return to; };
const inkFor = (c: C) => {
  const deep = mix(c, BLACK, 0.1), pale = mix(c, WHITE, 0.06), best = contrast(deep, c) >= contrast(pale, c) ? deep : pale;
  return contrast(best, c) >= 4.5 ? best : contrast(BLACK, c) >= contrast(WHITE, c) ? BLACK : WHITE;
};
/** The accent of Tablo and the ink on it */
export function pair(colour: string, dark: boolean): { k: string; ink: string } {
  const c = rgb(colour), bg = rgb(dark ? '#0a0a0b' : '#eeede8'), pill = rgb('#141414');
  if (dark) { const k = readable(c, bg, 3, WHITE); return { k: hex(k), ink: hex(inkFor(k)) }; }
  if (contrast(c, bg) < 3) return { k: hex(pill), ink: hex(readable(c, pill, 7, WHITE)) };
  const k = readable(c, bg, 3, BLACK); return { k: hex(k), ink: hex(inkFor(k)) };
}
