// The Stats tab (views/stats.rs, stats/): the switches, four figures, the traffic by day or by month, the awards, a month in review, the torrents,
// every day of the year, the hours, records and the ratio. The page is longer than the window: part.ts rolls it to what somebody asks for.
import { base } from '../../i18n/base';
import { cx, each, ic, meter, statusBar, titleBar, when } from '../kit';

/** A figure: its title, the number, its unit, and a line under it that may open with how much it changed */
type Figure = [t: string, n: string, unit: string, foot: string, more?: string];
interface Period {
  on: string; dates: string; figures: Figure[]; by: string;
  /** Sent and received by day or month as the heights of the columns, the names under them, and one name in how many columns */
  up: number[]; down: number[]; names: string[]; step: number; top: string; low: string;
  /** The ratio as a line 571 wide over a foot at 111, its end, where 1x lies and its marks */
  line: number[]; one: number; since: string; from: string;
  /** The hours of the week, 0 to 4, and what is said of them */
  hours: string[]; over: string; busiest: string; torrents: string;
}
const month: Period = {
  on: '30 days', dates: '24 Nov – 23 Dec 2026', by: 'day', step: 2, top: '36.0 GB', low: '26.3 GB', torrents: 'last 30 days',
  figures: [['Sent', '206', 'GB', 'than in the previous 30 days', '24% more'], ['Received', '112', 'GB', 'as in the previous 30 days', '2.6 times as much'], ['Ratio', '1.8', '×', '2.0× lower than in the previous 30 days'], ['Peak speed', '18.3', 'MB/s', '16 Dec 21:40, the record']],
  up: [0, 20, 33, 34, 140, 35, 0, 26, 11, 16, 32, 20, 40, 7, 20, 26, 25, 17, 39, 17, 17, 32, 23, 8, 31, 22, 20, 7, 13, 72],
  down: [0, 7, 4, 9, 18, 12, 0, 9, 1, 6, 9, 2, 9, 2, 2, 4, 6, 4, 11, 2, 3, 9, 6, 7, 58, 102, 0, 45, 16, 73],
  names: Array.from({ length: 30 }, (_, i) => (i < 7 ? `${i + 24} Nov` : `${i - 6} Dec`)),
  line: [0, 0, 0, 0, 0, -.7, -.3, 0, 0, -.2, 0, 0, 0, 0, 0, 0, -.6, -.4, 0, 0, 0, 0, 0, 0, 3.3, 8, 8, 10.6, 11.3, 13.3], one: 86, since: '−0.5× since 24 Nov', from: '24 Nov',
  hours: ['133333111111111111122332', '132222111111111111233333', '444444333333111111223333', '222222111111222212333333', '244444122222223222344444', '344444333333444444444444', '232222122222333333334333'], over: '30 days', busiest: 'Sat, 21:00–22:00',
};
const twelve: Period = {
  on: '12 months', dates: '1 Jan – 23 Dec 2026', by: 'month', step: 1, top: '202 GB', low: '98.9 GB', torrents: 'all time',
  figures: [['Sent', '2.0', 'TB', '≈ 5.8 GB a day'], ['Received', '531', 'GB', '≈ 1.5 GB a day'], ['Ratio', '3.9', '×', 'sent ÷ received'], ['Peak speed', '18.3', 'MB/s', '16 Dec 21:40, the record']],
  up: [121, 112, 129, 139, 131, 139, 151, 163, 159, 137, 159, 112], down: [26, 25, 25, 28, 33, 36, 35, 39, 34, 31, 38, 79],
  names: ['Jan ’26', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],
  line: [6, 13.8, 3.3, 6, 7.8, 8.4, .9, 1.4, 6, 6.2, 8.6, 9.3, 7.8, 4.9, 4.6, 3.8, 3, 2.2, 1.3, 2.5, 3.1, 3.4, 4.6, 5.4, 6.2, 7.4, 8.6, 9.7, 11, 11.8, 11.8, 11.8, 11.8, 11.9, 11.8, 11.8, 12.6, 12.7, 12.6, 12.6, 13.1, 13, 12.6, 12.6, 11.8, 11.8, 12.3, 12.2, 12, 11.9, 12, 12.6, 12.6, 12.8, 13.4, 13.4, 12.9, 12.6, 12.6, 20.9, 25], one: 89, since: '−0.9× since 1 Jan', from: '1 Jan',
  hours: ['132222111111111111233333', '132222111111111111334443', '343333122222222222334444', '232222111111222222334443', '233333111111222222334444', '343333133333444444444444', '243333132222333333344444'], over: '357 days', busiest: 'Sat, 22:00–23:00',
};
/** What was moved on each day of the year, Monday to Sunday, week by week, 0 to 4 */
const year365 = [
  '00022021200120233011101230333033202130212012302340114', '01312211210131302001232130012300331232244010211203242', '23102322322133011313133330331414321243321323323221224', '21210121112211321213313310022131231143333233213331310',
  '03133202034210323310114232132434114202143011012443140', '24010342304404434311340434433430434430443434324341440', '23240443032420413440134334142222244440443421400444110',
];

const seg = (of: string[], on: string, small = false) => `<span ${cx('sts-seg', small && 'small')}>${each(of, (t) => `<span ${cx(t === on && 'sts-on')}>${t}</span>`)}</span>`;
const head = (t: string, note = '', right = '') => `<div class="sts-head"><b>${t}</b>${note && (note.startsWith('<') ? note : `<span>${note}</span>`)}<span class="a-space"></span>${right}</div>`;
const mark = (c: string, t: string) => `<span class="sts-mark ${c}"><i></i>${t}</span>`;
const records = [['Best day', '40.7 GB', 'Sat, 28 Nov'], ['Best week', '90.9 GB', '23–29 Nov'], ['Best month', '251 GB', 'Aug 2026'], ['Seeding streak now', '23 days', 'in a row'], ['Best streak', '24 days', '11 Aug – 3 Sep'], ['Peers at once', '187', 'Fri, 18 Dec']];

/** The columns: what was sent over the line, what was received under it, 1530 x 245 pixels of the screen */
const traffic = ({ up, down, names, step, top, low }: Period) => {
  const slot = 1530 / up.length, w = slot * (up.length > 12 ? .61 : .41), high = Math.max(...up), px = 245 / (high + Math.max(...down)), zero = high * px;
  const col = (v: number, i: number, y: number, dir: number) => { const h = v * px - 1, r = Math.min(3, h), x = slot * i + (slot - w) / 2; return h > 0 ? `M${x.toFixed(1)} ${y.toFixed(1)}v${(-dir * (h - r)).toFixed(1)}q0 ${-dir * r} ${r} ${-dir * r}h${(w - 2 * r).toFixed(1)}q${r} 0 ${r} ${dir * r}v${(dir * (h - r)).toFixed(1)}z` : dir > 0 ? `M${x.toFixed(1)} ${y.toFixed(1)}h${w.toFixed(1)}v-1.2h${(-w).toFixed(1)}z` : ''; };
  const at = `top:${(zero / 1.25).toFixed(1)}px`;
  return `<div class="sts-chart"><span class="y" style="top:0">↑ ${top}</span><span class="y" style="${at}">0</span><span class="y" style="top:196px">↓ ${low}</span><i style="top:0"></i><i style="${at}"></i><i style="top:196px"></i>
<svg viewBox="0 0 1530 245" aria-hidden="true"><path class="sent" d="${up.map((v, i) => col(v, i, zero - .5, 1)).join('')}"/><path class="got" d="${down.map((v, i) => col(v, i, zero + 1.5, -1)).join('')}"/></svg>
${each(names, (n, i) => when((i + 1) % step === 0, `<span class="x" style="left:${((slot * (i + .5)) / 1.25).toFixed(1)}px">${n}</span>`))}</div>`;
};
/** Only awards anybody can see: the secret ones are not shown on this site. `far`: how much of the way is still to go. */
const cup = (id: string, name: string, line: string, far = 0) => `<div ${cx(far > 0 && 'far')}><img src="${base}/trophies/${id}.webp" alt="" width="320" height="320" loading="lazy" decoding="async"${when(far, ` style="--far:${far}%"`)}><b>${name}</b><span>${line}</span></div>`;
const shelf = () => `<div class="sts-card sts-shelf">${head('Awards', '18 of 59', '<span class="r all">All awards →</span>')}<img class="big" src="${base}/trophies/night_owl.webp" alt="" width="320" height="320" loading="lazy" decoding="async"><div class="newest"><span>Night</span><b>Night owl</b><span>30 nights with upload</span><small>28 Nov 2026</small></div>
<span class="when">Earlier</span><div class="cups">${cup('up_1t', 'Terabyte', '13 Nov 2026')}${cup('crowd_100', 'Crowd', '9 Nov 2026')}${cup('copies_100', 'A hundred copies', '3 Oct 2026')}${cup('crowd_25', 'Company', '25 Aug 2026')}</div><span class="when ahead">Ahead</span><div class="cups ahead">${cup('veteran', 'Old-timer', '1 day to go', 26)}${cup('streak_30', 'Marathon', '7 days to go', 48)}</div></div>`;
const november = [22, 0, 7, 14, 6, 7, 13, 0, 12, 10, 18, 20, 12, 27, 0, 15, 13, 12, 16, 21, 18, 27, 20, 0, 13, 18, 21, 77, 23, 0];
const review = () => { const of = (t: string, b: string, foot: string) => `<div><span>${t}</span>${b}<small>${foot}</small></div>`, n = (v: string) => `<b class="big">${v}<i>GB</i></b>`;
  return `<div class="sts-card">${head('Month in review', `<span class="pickm">November 2026${ic('chevron-down', 12)}</span>`, `<span class="r pic">${ic('image')}Picture</span>`)}<div class="sts-month">${of('Sent', n('198'), '<em>16% more</em> than in October')}${of('Received', n('47.2'), '<strong>24% more</strong> than in October')}${of('Best torrent', '<b>Godot 4.5 — demo projects</b>', '91.0 GB, that is 54 full copies')}${of('Busiest day', '<b>28 November</b>', '↑ 36.0 GB &nbsp; ↓ 4.7 GB')}</div>
<svg class="sts-days" viewBox="0 0 628 62" width="628" height="62" aria-hidden="true">${each(november, (h, i) => `<rect ${h > 70 ? 'class="most" ' : h ? '' : 'class="no" '}x="${(i * 20.92).toFixed(1)}" y="${h ? (62 - h * .8).toFixed(1) : 61}" width="18.4" height="${h ? (h * .8).toFixed(1) : 1}" rx="${h ? 2 : 0}"/>`)}</svg><span class="d1">1</span><span class="d28">28</span></div>`; };
const best: [string, string, number][] = [['Godot 4.5 — demo projects', '97.6 GB', 1], ['Arch Linux 2026.12.01', '52.9 GB', .542], ['Freesound — nature sounds', '29.2 GB', .299], ['Big Buck Bunny 60fps', '14.7 GB', .15], ['Sintel 4K', '10.3 GB', .105], ['OpenStreetMap — Europe extract', '1.0 GB', .01]];
const top = (p: Period) => `<div class="sts-card">${head('Torrents', `<b class="off">Categories</b><span>${p.torrents}</span>`, seg(['Sent', 'Received', 'Ratio', 'Time'], 'Sent', true))}<div class="sts-best">${each(best, ([t, v, part]) => `<div><span>${t}</span><b>${v}</b>${meter(part, 4)}</div>`)}</div></div>`;
/** Small squares, a path for each strength: `w` by `h`, `dx` and `dy` apart */
const squares = (rows: string[], w: number, h: number, dx: number, dy: number, blank = '') => { const d = ['', '', '', '', '']; rows.forEach((r, y) => [...r].forEach((c, x) => { if (!blank.includes(` ${x},${y};`)) d[+c] += `M${+(x * dx + 1.6).toFixed(1)} ${+(y * dy + 1.6).toFixed(1)}h${(w - 3.2).toFixed(1)}v${(h - 3.2).toFixed(1)}h-${(w - 3.2).toFixed(1)}z`; }));
  return `<svg class="sts-sq" width="${(rows[0].length * dx).toFixed(0)}" height="${(rows.length * dy).toFixed(0)}" aria-hidden="true">${each(d, (p, i) => when(p, `<path class="l${i}" d="${p}"/>`))}</svg>`; };
const legend = `<span class="sts-less">less${squares(['01234'], 11.2, 11.2, 17.6, 11.2)}more</span>`;
const days = () => `<div class="sts-card">${head('Every day of the year', 'sent + received')}<div class="sts-year">${squares(year365, 11.2, 11.2, 14.13, 14, ' 0,0; 0,1; 52,3; 52,4; 52,5; 52,6;')}${each([['Jan 2026', 14.4], ['Mar', 127], ['May', 254], ['Jul', 381], ['Sep', 508], ['Nov', 621]] as [string, number][], ([t, x]) => `<span style="left:${x}px">${t}</span>`)}</div><div class="sts-foot">busy on 311 days of 365<span class="a-space"></span>${legend}</div></div>`;
const hours = (p: Period) => `<div class="sts-card">${head('When it moves', `an average day · ${p.over}`)}<div class="sts-week"><div>${each(['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'], (d) => `<span>${d}</span>`)}</div>${squares(p.hours, 17.8, 16, 19.84, 18.5)}<p>${each(['00', '03', '06', '09', '12', '15', '18', '21'], (h) => `<span>${h}</span>`)}</p></div><div class="sts-foot">busiest ${p.busiest}<span class="a-space"></span>${legend}</div></div>`;
const ratio = ({ line, one, since, from }: Period) => { const y = line[line.length - 1], d = line.map((v, i) => `${i ? 'L' : 'M'}${(i * 570.7 / (line.length - 1)).toFixed(1)} ${v}`).join('');
  return `<div class="sts-card">${head('Ratio over time', 'since the first day', `<span class="r">${since}</span>`)}<div class="sts-ratio"><svg viewBox="0 0 570.7 111.4" aria-hidden="true"><path class="base" d="M0 111H570.7"/><path class="one" d="M0 ${one}H570.7"/><path class="line" d="${d}"/><circle cx="570.7" cy="${y}" r="3.4"/></svg><b style="top:${y}px">3.9×</b><span style="top:${one}px">1×</span><span style="top:111px">0</span><span class="from">${from}</span><span class="to">today</span></div></div>`; };

const draw = (p: Period) => `${titleBar({ tab: 'stats' })}<div class="sts-view" data-roll><div class="sts-page">
<div class="sts-bar">${seg(['Today', '7 days', '30 days', '12 months', 'All time'], p.on)}${seg(['All', 'Sent', 'Received'], 'All')}<span class="dates">${p.dates}</span><span class="a-space"></span><span class="csv">${ic('file-up')}Export CSV</span>${ic('external-link')}</div>
<div class="sts-row sts-figures">${each(p.figures, ([t, n, unit, foot, more]) => `<div class="sts-card">${head(t)}<div class="n"><b>${n}</b><span ${cx(unit === '×' && 'x')}>${unit}</span></div><div class="f">${when(more, `<b ${cx(t === 'Sent' && 'good')}>${more}</b> `)}${foot}</div></div>`)}</div>
<div class="sts-card sts-traffic">${head(`Traffic by ${p.by}`, '', mark('sent', 'Sent') + mark('got', 'Received'))}${traffic(p)}</div>
${shelf()}<div class="sts-row sts-tall">${review()}${top(p)}</div><div class="sts-row sts-when">${days()}${hours(p)}</div>
<div class="sts-row sts-two"><div class="sts-card">${head('Records', 'all time · sent + received')}<div class="sts-records">${each(records, ([t, v, at]) => `<div><b>${v}</b><span>${t}</span><span>${at}</span></div>`)}</div></div>${ratio(p)}</div>
</div></div><i class="sts-thumb"></i>${statusBar({ speeds: ['7.5 MB/s', '1.3 MB/s'] })}`;
export const stats = () => draw(month);
export const year = () => draw(twelve);
