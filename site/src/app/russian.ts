// The drawn window in Russian: the program's own words (russian.json, from its t("English", "Русский") pairs) and, for lines with numbers in them,
// the rules by which the program makes such lines (present.rs, format.rs, views/). A name, a path, a version stays as it is.
import exact from './russian.json';

const words = exact as Record<string, string>;
const UNIT: Record<string, string> = { B: 'Б', KB: 'КБ', MB: 'МБ', GB: 'ГБ', TB: 'ТБ', 'KB/s': 'КБ/с', 'MB/s': 'МБ/с', 'GB/s': 'ГБ/с' };
const MONTH: Record<string, string> = { Jan: 'янв', Feb: 'фев', Mar: 'мар', Apr: 'апр', May: 'мая', Jun: 'июн', Jul: 'июл', Aug: 'авг', Sep: 'сен', Oct: 'окт', Nov: 'ноя', Dec: 'дек' };
const DAY: Record<string, string> = { Mon: 'пн', Tue: 'вт', Wed: 'ср', Thu: 'чт', Fri: 'пт', Sat: 'сб', Sun: 'вс' };
const plural = (n: string, one: string, few: string, many: string) => { const x = +n % 100, y = +n % 10; return `${n} ${y === 1 && x !== 11 ? one : y > 1 && y < 5 && (x < 12 || x > 14) ? few : many}`; };
const one = (n: string) => +n % 10 === 1 && +n % 100 !== 11, copies = (n: string) => plural(n, 'копия', 'копии', 'копий');
const peers = (n: string) => plural(n, 'пир', 'пира', 'пиров'), files = (n: string) => plural(n, 'файл', 'файла', 'файлов'), days = (n: string) => plural(n, 'день', 'дня', 'дней');
const date = String.raw`\d{1,2} (?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)`;

/** Sizes, speeds, times and dates inside a line */
const small = (s: string) => s
  .replace(/(\d+)\.(\d+)(?= ?(?:[KMGT]?B\b|×|%))/g, '$1,$2')
  .replace(/(\d) ((?:[KMGT]B\/s)|[KMGT]?B)\b/g, (_, n, u) => `${n}\u00a0${UNIT[u]}`)
  .replace(/(\d)%/g, '$1\u00a0%').replace(/(\d) d\b/g, '$1 дн').replace(/(\d) h (\d+) min\b/g, '$1 ч $2 мин').replace(/(\d) min\b/g, '$1 мин').replace(/(\d) h\b/g, '$1 ч')
  .replace(/\b(\d{1,2}) (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\b/g, (_, n, m) => `${n} ${MONTH[m]}`)
  .replace(/\b(\d{1,2})–(\d{1,2}) (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\b/g, (_, a, b, m) => `${a}–${b} ${MONTH[m]}`)
  .replace(/\b(Mon|Tue|Wed|Thu|Fri|Sat|Sun)(?=,|$| at )/g, (d) => DAY[d]).replace(/^(пн|вт|ср|чт|пт|сб|вс) at /, '$1 в ');

const rules: [RegExp, (...m: string[]) => string][] = [
  [/^(\d+)\.(\d+)$/, (a, b) => `${a},${b}`], [/^(.+) of (.+?) verified$/, (a, b) => `сверено ${small(a)} из ${small(b)}`],
  [/^(\d+)(?:st|nd|rd|th) in line$/, (n) => `${n}-я в очереди`], [/^(.+), not started yet$/, (s) => `${small(s)}, ещё не начата`], [/^Waiting in the queue, (\d+) before it\. 3 download at once\.$/, (n) => `Ждёт в очереди, перед ней ${n}. Одновременно качаются 3.`],
  [/^(\d+) waiting$/, (n) => `${+n === 1 ? 'ждёт' : 'ждут'} ${n}`],
  [/^(\d+) seeding$/, (n) => `${one(n) ? 'раздаётся' : 'раздаются'} ${n}`], [/^(\d+) downloading$/, (n) => `${one(n) ? 'качается' : 'качаются'} ${n}`],
  [/^(\d+) peers?$/, peers], [/^(\d+) files?(?:, (.+))?$/, (n, s) => files(n) + (s ? `, ${small(s)}` : '')], [/^(\d+) days$/, days], [/^(\d+) results$/, (n) => plural(n, 'результат', 'результата', 'результатов')],
  [/^(\d+) feeds?$/, (n) => plural(n, 'лента', 'ленты', 'лент')], [/^(\d+) items?$/, (n) => plural(n, 'запись', 'записи', 'записей')], [/^(\d+) new$/, (n) => plural(n, 'новая', 'новые', 'новых')],
  [/^([\d.]+ (?:[KMGT]?B)) of ([\d.]+ [KMGT]?B)$/, (a, b) => `${small(a)} из ${small(b)}`], [/^(\d+) of (\d+)$/, (a, b) => `${a} из ${b}`], [/^(\d+) \(of (\d+)\)$/, (a, b) => `${a} (из ${b})`], [/^of (.+)$/, (a) => `из ${small(a)}`],
  [/^(\d+) of (\d+) pieces$/, (a, b) => `${a} из ${b} кусков`], [/^the peers have (\d+) copies of each$/, (n) => `у пиров ${copies(n)} каждого`], [/^Connected (\d+)$/, (n) => `На связи ${n}`], [/^(All|Active) (\d+)$/, (a, n) => `${words[a]} ${n}`], [/^(\d+) of (\d+) files, (.+)$/, (a, b, s) => `${a} из ${b} ${one(b) ? 'файла' : 'файлов'}, ${small(s)}`],
  [/^((?:\d+ h )?\d+ min) left$/, (d) => `ещё ${small(d)}`], [/^in (\d+ min)$/, (d) => `через ${small(d)}`], [/^replied (.+) ago$/, (d) => `ответил ${small(d)} назад`], [/^refreshed (.+) ago$/, (d) => `обновлена ${small(d)} назад`],
  [/^seed to (.+)$/, (r) => `раздавать до ${r.replace('.', ',')}`], [/^ratio ([\d.]+) of ([\d.]+)$/, (a, b) => `рейтинг ${a.replace('.', ',')} из ${b.replace('.', ',')}`],
  [/^sent (.+?)(?: of (.+))?$/, (a, b) => `отдано ${small(a)}${b ? ` из ${small(b)}` : ''}`], [/^(.+) more to a full copy$/, (n) => `до целой копии ещё ${small(n)}`], [/^(.+) more to (\d+×), once seeding goes on$/, (n, x) => `До ${x} ещё ${small(n)}, если продолжить раздачу`], [/^(.+) more to (\d+×)$/, (n, x) => `до ${x} ещё ${small(n)}`],
  [/^(.+) more to the first full copy, (about|under) an hour$/, (n, h) => `До первой полной копии ещё ${small(n)}, ${h === 'about' ? 'примерно час' : 'меньше часа'}`], [/^(.+ [KMGT]?B) more$/, (n) => `ещё ${small(n)}`],
  [/^(.+) in (\d+) min, (.+) on average$/, (n, m, v) => `За ${m} мин ${small(n)}, в среднем ${small(v)}`], [/^(.+) in the last day, most at ([\d:]+)$/, (n, h) => `За сутки ${small(n)}, больше всего в ${h}`], [/^(.+) in the last 30 minutes, most (.+) min ago$/, (n, m) => `За 30 минут ${small(n)}, больше всего ${m} мин назад`],
  [/^([\d.]+) → goal ([\d.]+)$/, (a, b) => `${a.replace('.', ',')} → цель ${b.replace('.', ',')}`],
  [/^peak (.+)$/, (s) => `пик ${small(s)}`], [/^session (↓.+)$/, (s) => `за сессию ${small(s)}`], [/^Coming in at (.+) now$/, (s) => `Сейчас приходит ${small(s)}`],
  [/^(.+) free on (\w:)$/, (n, d) => `свободно на ${d} ${small(n)}`], [/^(.+) short on (\w:)$/, (n, d) => `на ${d} не хватит ${small(n)}`], [/^(.+) free, enough$/, (n) => `Свободно ${small(n)}, хватит`], [/^(.+) free there$/, (n) => `там свободно ${small(n)}`],
  [/^Sent (.+)$/, (n) => `Отдано ${small(n)}`], [/^received (.+)$/, (n) => `принято ${small(n)}`],
  [/^checking files$/, () => 'проверка файлов'], [/^Fits now: (\d+)$/, (n) => `Подходит сейчас: ${n}`], [/^Running\. On this computer: (.+)$/, (a) => `Работает. На этом компьютере: ${a}`], [/^From a phone on the same network: (.+)$/, (a) => `С телефона в этой же сети: ${a}`],
  [/^(today|yesterday) at ([\d:]+)$/, (d, h) => `${d === 'today' ? 'сегодня' : 'вчера'} в ${h}`], [/^since (.+)$/, (d) => `с ${small(d)}`],
  [/^(.+) since (.+)$/, (a, b) => `${a.replace('.', ',')} с ${small(b)}`], [/^(\d+)% more$/, (n) => `на ${n}\u00a0% больше,`], [/^(.+) lower than in the previous 30 days$/, (x) => `на ${x.replace('.', ',')} ниже, чем за прошлые 30 дней`], [/^(.+), that is (\d+) full copies$/, (n, c) => `${small(n)}, это ${plural(c, 'полная копия', 'полные копии', 'полных копий')}`], [/^busy on (\d+) days of (\d+)$/, (a, b) => `обмен шёл ${days(a)} из ${b}`], [/^(\d+) days? to go$/, (n) => `Ещё ${days(n)}`],
  [/^busiest (.+)$/, (d) => `чаще всего ${small(d)}`], [/^≈ (.+) a day$/, (s) => `≈ ${small(s)} в день`], [/^(.+), the record$/, (d) => `${small(d)}, рекорд`],
  [/^(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)( (?:’26|2026))?$/, (m, y = '') => (m === 'May' ? 'май' : MONTH[m]) + y], [new RegExp(`^${date}(?: – ${date})?(?: \\d{4})?$`), () => ''],
];

/** One text of the window in Russian. undefined: it stays as it is. */
export function say(text: string): string | undefined {
  const t = text.trim(); if (!t) return undefined;
  const part = (s: string): string => {
    if (words[s] !== undefined) return words[s];
    for (const [re, to] of rules) { const m = re.exec(s); if (m) return to(...m.slice(1)) || small(s); }
    return small(s);
  };
  const swarm = /^(\d+) seeding · (\d+) downloading$/.exec(t); // of a swarm it is said the other way round than of the queue
  const out = swarm ? `${plural(swarm[1], 'раздаёт', 'раздают', 'раздают')} · ${plural(swarm[2], 'качает', 'качают', 'качают')}` : words[t] ?? (t.includes('·') ? t.split(/(\s*·\s*)/).map((p) => (/^\s*·?\s*$/.test(p) ? p : part(p))).join('') : part(t));
  return out === t ? undefined : text.replace(t, () => out);
}
/** Words that depend on where they stand. In a button a word is what it does, "Download" is not a speed there; and one torrent is spoken of in the singular. */
const places: [classes: RegExp, Record<string, string>][] = [
  [/(^| )gt-sel( |$)/, { None: 'Без категории' }], [/(^| )(a-dbtn|gt-ways)( |$)/, { Download: 'Скачать', Search: 'Найти' }], [/(^| )rq-find( |$)/, { Search: 'Найти' }],
  [/(^| )(c-row|rq-row|a-row|a-details)( |$)/, { Downloading: 'Качается', Seeding: 'Раздаётся', 'limit reached': 'предел достигнут' }], [/(^| )rq-row( |$)/, { Checking: 'Проверка' }],
  [/(^| )c-row( |$)/, { '1 h 16 min': '1 ч' }], [/(^| )c-head( |$)/, { Ratio: 'Рейт.' }], [/(^| )(c-side|rq-chips)( |$)/, { Stopped: 'Остановлены' }], [/(^| )c-tr hd( |$)/, { 'Next announce': 'Следующий запрос' }],
  [/(^| )wide( |$)/, { 'Find in the list': 'Найти в списке' }], [/(^| )sg-(item|head)( |$)/, { General: 'Общие' }], [/(^| )sg-row( |$)/, { Status: 'Состояние' }], [/(^| )(sg-parts|sts-card)( |$)/, { Torrents: 'Раздачи' }], [/(^| )sg-themes( |$)/, { Dark: 'Тёмные', Light: 'Светлые' }], [/(^| )fi-sort( |$)/, { Name: 'Имя' }], [/(^| )sts-seg( |$)/, { All: 'Всё' }],
  [/(^| )n-one( |$)/, { peer: 'пир', peers: 'пир' }], [/(^| )n-few( |$)/, { peers: 'пира' }], [/(^| )n-many( |$)/, { peers: 'пиров' }],
];
/** What an element of these classes calls the things in it */
export const own = (classes: string): Record<string, string> | undefined => { const all = places.filter(([c]) => c.test(classes)); return all.length ? Object.assign({}, ...all.map((p) => p[1])) : undefined; };

/** The same on a page that lives: whatever live.ts writes is turned before it is painted. */
export function keep(app: HTMLElement) {
  const said = (t: Text) => { const w = t.data.trim(); for (let e = t.parentElement; e && e !== app; e = e.parentElement) { const s = own(e.getAttribute('class') ?? '')?.[w]; if (s) return s; } return say(t.data); };
  const turn = (n: Node) => {
    if (n.nodeType === 3) { const s = said(n as Text); if (s !== undefined && s !== (n as Text).data) (n as Text).data = s; return; }
    if (n.nodeType !== 1) return;
    for (const a of ['title', 'aria-label', 'placeholder']) { const v = (n as Element).getAttribute(a), s = v && say(v); if (s) (n as Element).setAttribute(a, s); }
    n.childNodes.forEach(turn);
  };
  new MutationObserver((all) => all.forEach((m) => (m.type === 'characterData' ? turn(m.target) : m.addedNodes.forEach(turn)))).observe(app, { childList: true, characterData: true, subtree: true });
}
