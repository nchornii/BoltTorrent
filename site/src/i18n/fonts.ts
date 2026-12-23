// The letters of the pages. Everything on them is set in the family "Overused"; which files that is depends on the language:
//   en, pt, hu  Overused Grotesk, which has their accents
//   ru          Inter, as in the program, because Overused Grotesk has no Cyrillic. It is wider and has taller small letters, so it is taken at 92%,
//               and it stands on the same line. The large headings get Inter Display at 97% (family "Large", src/styles/langs.css).
//   zh          Overused Grotesk for Latin letters and digits, the font of the system for the rest
import type { Lang } from './langs';

const own = (weight: number) => `@font-face{font-family:Overused;font-weight:${weight};font-display:swap;src:url(/fonts/overused-grotesk-${weight}.woff2) format("woff2")}`;
const cyrillic = 'U+0400-0491,U+2116,U+201E,U+20BD';
const line = (size: number) => `size-adjust:${size}%;ascent-override:${(100 / size * 100).toFixed(1)}%;descent-override:${(21.97 / size * 100).toFixed(1)}%;line-gap-override:0%`;
const inter = (weight: number) => ['', 'cyr-'].map((part) => `@font-face{font-family:Overused;font-weight:${weight};font-display:swap;src:url(/fonts/inter-${part}${weight}.woff2) format("woff2");${line(92)}${part && `;unicode-range:${cyrillic}`}}`).join('');
const han = (weight: number, names: string[]) => `@font-face{font-family:Overused;font-weight:${weight};src:${names.map((n) => `local("${n}")`).join(',')};unicode-range:U+2014,U+2018-201D,U+2026,U+3000-30FF,U+4E00-9FFF,U+FF00-FFEF}`;

const latin = [400, 500, 600].map(own).join('');
const ru = [400, 500, 600].map(inter).join('') + `@font-face{font-family:Large;font-weight:500;font-display:swap;src:url(/fonts/inter-display-ru-500.woff2) format("woff2");${line(97)}}`;
const zh = latin + han(400, ['PingFangSC-Regular', 'PingFang SC', 'Microsoft YaHei UI', 'Microsoft YaHei', 'Noto Sans CJK SC', 'Noto Sans SC'])
  + han(500, ['PingFangSC-Medium', 'Noto Sans CJK SC Medium', 'Noto Sans SC Medium', 'Microsoft YaHei UI', 'Microsoft YaHei']) + han(600, ['PingFangSC-Semibold', 'Microsoft YaHei UI Bold', 'Microsoft YaHei Bold', 'Noto Sans CJK SC Bold']);

export const faces: Record<Lang, string> = { en: latin, pt: latin, hu: latin, ru, zh };
/** The files the first screen needs */
export const first = (lang: Lang) => (lang === 'ru' ? ['inter-cyr-400', 'inter-400', 'inter-display-ru-500'] : ['overused-grotesk-500', 'overused-grotesk-400']);
