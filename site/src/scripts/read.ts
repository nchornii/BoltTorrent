// The manual is a torrent of its own: every sheet is cut into 20 pieces, and a piece is yours once it has stood on your screen
// for a moment. The index at the foot shows what you have. It stays in this browser, like the marks.
import { num, t, to } from '../i18n/t';
import { $, $$, copy } from './util';

const PIECES = 20, KEY = 'pieces', main = $('#main');
type Have = Record<string, number>; // a bit for each piece
const load = (): Have => { try { const v = JSON.parse(localStorage.getItem(KEY) ?? '{}'); return v && typeof v === 'object' ? v : {}; } catch { return {}; } };
const store = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* a private window: kept until the page closes */ } };
const write = (e: Element, words: string) => { if (e.textContent !== words) e.textContent = words; };
const bits = (n: number) => { let c = 0; for (let v = n; v; v &= v - 1) c++; return c; };

const have = load(), bars = $$('.foot-index [data-have]'), path = document.body.dataset.sheet ?? '', own = bars.some((b) => b.dataset.have === path);
const sum = $('#foot-have'), pass = $<HTMLButtonElement>('button', sum), all = bars.length * PIECES;
let given = 0;
try { given = Number(localStorage.getItem('given')) || 0; } catch { /* the same */ }

function paint() {
  let got = 0;
  for (const b of bars) {
    const m = have[b.dataset.have!] ?? 0, stops: string[] = []; got += bits(m);
    for (let i = 0; i < PIECES; i++) { const c = m >> i & 1 ? 'var(--lemon)' : 'transparent'; stops.push(`${c} ${i * 100 / PIECES}%`, `${c} ${(i + 1) * 100 / PIECES}%`); }
    b.style.backgroundImage = m ? `linear-gradient(90deg, ${stops.join(', ')})` : '';
  }
  const whole = got >= all;
  sum.classList.toggle('whole', whole);
  write($('b', sum), whole ? t('You have the whole manual') : t('You have {n}% of this manual', { n: Math.floor(got * 100 / all) }));
  write($('span', sum), whole ? `${t('Ratio {ratio}.', { ratio: num(given, 2) })} ` : t('{n} of {all} pieces, kept in this browser', { n: got, all }));
  pass.hidden = !whole;
}
pass.addEventListener('click', async () => {
  await copy(new URL(to('/'), location.href).href); given++; store('given', String(given)); paint();
  write(pass, t('Copied. Now send it')); setTimeout(() => write(pass, t('Pass a copy on')), 2200);
});

if (own) {
  let before = 0, timer = 0;
  // what stands on the screen now and stood there at the last look; a sheet that flies past does not count
  const look = () => {
    const r = main.getBoundingClientRect(), h = r.height / PIECES; let now = 0;
    for (let i = 0; i < PIECES; i++) { const y = r.top + (i + 0.5) * h; if (y > 0 && y < innerHeight) now |= 1 << i; }
    const m = have[path] ?? 0, next = m | (now & before);
    if (next !== m) { have[path] = next; store(KEY, JSON.stringify({ ...load(), [path]: next })); paint(); }
    timer = before === now ? 0 : window.setTimeout(look, 350); before = now;
  };
  const wake = () => { if (!timer) timer = window.setTimeout(look, 350); };
  addEventListener('scroll', wake, { passive: true }); addEventListener('resize', wake); wake();
}
paint();
