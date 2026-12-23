// Texts that need no translator: sizes, speeds, dates, file names, and names that are the same everywhere.
import { langs, type Lang } from './langs.ts';

/** Written the same in every language */
const SAME = new Set(('BoltTorrent qBittorrent GitHub Windows Mac Linux Intel PowerShell Terminal RSS SHA-256 Rust Sonarr Radarr Prowlarr Jackett VueTorrent WireGuard OpenVPN Tailscale '
  + 'Ctrl Alt Shift Tab Esc Enter Home End Del Backspace Space Win Command Option').split(' '));
const UNITS: Partial<Record<Lang, Record<string, string>>> = { ru: { bytes: 'байт', KB: 'КБ', MB: 'МБ', GB: 'ГБ', TB: 'ТБ', PB: 'ПБ', 'KB/s': 'КБ/с', 'MB/s': 'МБ/с', 'GB/s': 'ГБ/с', s: 'с', min: 'мин', h: 'ч' }, hu: { bytes: 'bájt', s: 'mp', min: 'perc', h: 'óra' }, zh: { bytes: '字节' } };
const MONTHS = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ');

/** 1,234.5 as it is written in the language. Four digits stay together in Hungarian and Portuguese as Intl has it. */
export const number = (n: string, lang: Lang) => { const plain = n.replace(/,/g, ''), digits = plain.split('.')[1]?.length ?? 0; return Number(plain).toLocaleString(lang === 'en' ? 'en-US' : langs[lang].tag, { minimumFractionDigits: digits, maximumFractionDigits: digits }); };

export function auto(key: string, lang: Lang): string | undefined {
  if (SAME.has(key) || /^[\w.*%~\\/-]*\.(exe|zip|dmg|json|toml|txt|bak|log|torrent|mkv|regex)$/i.test(key) || /^(https?:|magnet:|%|~\/|#)\S+$/.test(key) || /^[0-9a-f ]{8,}$/.test(key) || /^F\d+$|^[A-Z]$|^[A-Z]:\\\S*$|^~?\/[\w /]+$|^[\w.-]+\/[\w./-]+$/.test(key)) return key;
  if (/^\d{1,3}(,\d{3})+$/.test(key)) return number(key, lang);
  let m = /^([\d,]+(?:\.\d+)?) ?(bytes|[KMGTP]?B(?:\/s)?|s|min|h)$/.exec(key);
  if (m) return `${number(m[1], lang)}\u00a0${lang === 'ru' && m[2] === 'bytes' && new Intl.PluralRules('ru').select(+m[1].replace(/,/g, '')) === 'few' ? 'байта' : UNITS[lang]?.[m[2]] ?? m[2]}`;
  if ((m = /^(bytes|[KMGTP]B(?:\/s)?)$/.exec(key))) return UNITS[lang]?.[m[1]] ?? m[1];
  if ((m = /^(\d{1,2}) ([A-Z][a-z]{2})([a-z]*)(?: (\d{4}))?$/.exec(key)) && MONTHS.includes(m[2])) {
    const short = !m[3] && m[2] !== 'May', day = new Date(Date.UTC(+(m[4] ?? 2026), MONTHS.indexOf(m[2]), +m[1]));
    return day.toLocaleDateString(langs[lang].tag, { day: 'numeric', month: short ? 'short' : 'long', year: m[4] ? 'numeric' : undefined, timeZone: 'UTC' }).replace(/ г\.$/, short ? '' : ' года').replace(/^(\d+ [а-я]{3})[а-я]*\.$/, '$1');
  }
  // a month whose second half is hidden where there is little room
  if ((m = /^(\d{1,2}) ([A-Z][a-z]{2})<1>([a-z]+)<\/1>$/.exec(key))) {
    const whole = auto(`${m[1]} ${m[2]}${m[3]}`, lang)!, cut = lang === 'ru' ? m[1].length + 4 : lang === 'pt' ? whole.indexOf('de ') + 6 : 0;
    return cut ? `${whole.slice(0, cut)}<1>${whole.slice(cut)}</1>` : `${auto(`${m[1]} ${m[2]}`, lang)}<1></1>`;
  }
  if ((m = /^([Ff])ig\. (\d+)$/.exec(key))) return { en: key, pt: key, ru: `${m[1] === 'F' ? 'Р' : 'р'}ис. ${m[2]}`, zh: `图 ${m[2]}`, hu: `${m[2]}. ábra` }[lang];
  return undefined;
}
